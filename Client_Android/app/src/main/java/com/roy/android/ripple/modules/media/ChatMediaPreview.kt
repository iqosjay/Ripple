package com.roy.android.ripple.modules.media

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.ProgressBar
import android.widget.Toast
import androidx.core.animation.doOnEnd
import androidx.core.view.OneShotPreDrawListener
import androidx.core.view.doOnPreDraw
import androidx.core.view.isVisible
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.utils.dpi
import kotlin.math.abs
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class ChatMediaPreview(
  private val context: Context,
  private val presenter: ChatPresenter
) {
  var onVisibility: ((Boolean) -> Unit)? = null
  var thumbnail: ((Long) -> ImageView?)? = null

  private val scope = MainScope()
  private val backdrop = ColorDrawable(Color.BLACK)
  private val image = MediaPreviewImage(context).apply {
    this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    this.setOnClickListener { dismiss() }
  }
  private val spinner = ProgressBar(context).apply {
    this.contentDescription = context.getString(R.string.media_loading)
  }
  private var player: RoundVideoPlayer? = null
  private var motion: ValueAnimator? = null
  private var load: Job? = null
  private var indicator: Job? = null
  private var closing = false
  private var anchor: View? = null
  private var pending: OneShotPreDrawListener? = null
  var messageId: Long? = null
    private set

  val root = FrameLayout(context).apply {
    // Keep the viewport measured so the first frame can start exactly at the tapped thumbnail.
    this.visibility = View.INVISIBLE
    this.background = backdrop
    this.setOnClickListener { dismiss() }
    this.addView(image, MATCH_PARENT, MATCH_PARENT)
    this.addView(spinner, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
  }

  private fun videoPlayer() = player ?: RoundVideoPlayer(context, ::firstFrame, ::dismiss).also {
    player = it
    val margin = MediaPreviewImage.VIDEO_MARGIN_DP.dpi
    root.addView(it.circle, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER).apply {
      this.setMargins(margin, margin, margin, margin)
    })
  }

  fun openAvatar(source: View, photo: Bitmap, full: suspend () -> Bitmap?) {
    hide()
    anchor = source
    image.display(photo, false)
    val entered = enter(false)
    load = scope.launch {
      val bitmap = full() ?: return@launch
      entered.await()
      image.display(bitmap, false)
    }
  }

  fun openDraft(draft: ChatAttachment, source: ImageView) {
    open(null, draft, source)
  }

  fun open(row: ChatMessage) {
    open(row, null, null)
  }

  private fun open(row: ChatMessage?, draft: ChatAttachment?, source: ImageView?) {
    hide()
    messageId = row?.id
    anchor = source
    val video = row?.isVideo ?: ("video/mp4" == draft?.mimeType)
    image.display(null, video)
    if (video) {
      videoPlayer()
    }
    val entered = enter(video, loading = true)
    load = scope.launch { loadMedia(entered, video, draft, row) }
  }

  private fun enter(video: Boolean, loading: Boolean = false): CompletableDeferred<Unit> {
    root.contentDescription = context.getString(if (video) { R.string.video_close } else { R.string.media_close })
    root.isVisible = true
    onVisibility?.invoke(true)
    val entered = CompletableDeferred<Unit>()
    // The lazily attached viewer needs its first layout to resolve thumbnail coordinates.
    progress(0f)
    pending = root.doOnPreDraw {
      pending = null
      if (root.isVisible && !closing) {
        val source = anchor ?: messageId?.let { thumbnail?.invoke(it) }
        if (null != source && image.locate(source, anchor is ImageView)) {
          source.alpha = 0f
        } else {
          progress(1f)
        }
        animateTo(1f) {
          if (loading) {
            indicator = scope.launch {
              delay(120.milliseconds)
              spinner.isVisible = true
            }
          }
          entered.complete(Unit)
        }
      }
    }
    return entered
  }

  private suspend fun loadMedia(entered: CompletableDeferred<Unit>, video: Boolean, draft: ChatAttachment?, row: ChatMessage?) {
    try {
      val data = draft?.data ?: requireNotNull(presenter.download(requireNotNull(row)))
      if (video) {
        entered.await()
        videoPlayer().open(data)
      } else {
        val full = withContext(Dispatchers.Default) { ChatAttachment.decode(data, 2048, row) }
        entered.await()
        image.display(full, false)
        hideSpinner()
      }
    } catch (x: Throwable) {
      currentCoroutineContext().ensureActive()
      dismiss()
      Toast.makeText(context, if (video) { R.string.video_failed } else { R.string.media_failed }, Toast.LENGTH_SHORT).show()
    }
  }

  private fun firstFrame() {
    image.visibility = View.INVISIBLE
    hideSpinner()
  }

  private fun hideSpinner() {
    indicator?.cancel()
    indicator = null
    spinner.isVisible = false
  }

  private fun progress(fraction: Float) {
    image.progress = fraction
    backdrop.alpha = (255 * fraction).toInt()
  }

  private fun animateTo(target: Float, complete: () -> Unit) {
    cancelMotion()
    val from = image.progress
    if (target == from || (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT && !ValueAnimator.areAnimatorsEnabled())) {
      progress(target)
      complete()
      return
    }
    val animator = ValueAnimator.ofFloat(from, target)
    motion = animator
    animator.run {
      duration = (280 * abs(target - from)).toLong().coerceAtLeast(1L)
      interpolator = FastOutSlowInInterpolator()
      addUpdateListener { progress(it.animatedValue as Float) }
      doOnEnd {
        if (motion === animator) {
          motion = null
          complete()
        }
      }
      start()
    }
  }

  private fun cancelMotion() {
    val previous = motion
    motion = null
    previous?.cancel()
  }

  fun dismiss() {
    if (closing || !root.isVisible) {
      return
    }
    closing = true
    load?.cancel()
    player?.hide()
    hideSpinner()
    image.isVisible = true
    // Recheck both identity and bounds after scrolling, new messages or keyboard changes.
    val target = anchor ?: messageId?.let { thumbnail?.invoke(it) }
    if (null == target || !image.locate(target, anchor is ImageView)) {
      hide()
      return
    }
    target.alpha = 0f
    animateTo(0f, ::hide)
  }

  fun hide() {
    pending?.removeListener()
    pending = null
    cancelMotion()
    load?.cancel()
    load = null
    player?.hide()
    anchor?.alpha = 1f
    anchor = null
    messageId?.let { thumbnail?.invoke(it) }?.alpha = 1f
    messageId = null
    if (root.isVisible) {
      root.visibility = View.INVISIBLE
      onVisibility?.invoke(false)
    }
    image.isVisible = true
    image.display(null, false)
    hideSpinner()
    closing = false
  }

  fun close() {
    hide()
    player?.close()
    scope.cancel()
  }
}
