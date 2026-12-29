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
import androidx.appcompat.widget.AppCompatButton
import androidx.core.animation.doOnEnd
import androidx.core.view.OneShotPreDrawListener
import androidx.core.view.doOnPreDraw
import androidx.core.view.isVisible
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.previewMessage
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

internal class ChatMediaPreview(private val context: Context) {
  var onVisibility: ((Boolean) -> Unit)? = null
  var thumbnail: ((Long) -> ImageView?)? = null

  private val scope = MainScope()
  private val backdrop = ColorDrawable(Color.BLACK)
  private val image = MediaPreviewImage(context).apply {
    this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    this.setOnClickListener { tap() }
  }
  private val spinner = ProgressBar(context).apply {
    this.contentDescription = context.getString(R.string.media_loading)
  }
  private var player: VideoPlayer? = null
  private var video = false
  private val retry = AppCompatButton(context).apply {
    this.setText(R.string.media_retry)
    this.isVisible = false
  }
  private var motion: ValueAnimator? = null
  private var load: Job? = null
  private var indicator: Job? = null
  private var closing = false
  private var anchor: View? = null
  private var pending: OneShotPreDrawListener? = null
  private var message: ChatMessage? = null
  private val messageId get() = message?.id

  val root = FrameLayout(context).apply {
    this.visibility = View.INVISIBLE
    this.background = backdrop
    this.setOnClickListener { tap() }
    this.addView(image, MATCH_PARENT, MATCH_PARENT)
    this.addView(spinner, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
    this.addView(retry, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
  }

  private fun tap() {
    if (closing) {
      return
    }
    if (!video) {
      dismiss()
    } else if (!retry.isVisible) {
      player?.toggleControls()
    }
  }

  private fun videoPlayer() = player ?: VideoPlayer(context, ::firstFrame, ::videoFailed).also {
    player = it
    root.addView(it.texture, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    root.addView(it.controls, MATCH_PARENT, MATCH_PARENT)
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
    open(null, "video/mp4" == draft.mimeType, source) { draft.data }
  }

  fun open(row: ChatMessage, download: suspend (ChatMessage) -> ByteArray?) {
    open(row, row.isVideo, null) { message?.let { download(it) } }
  }

  fun updateMessages(rows: List<ChatMessage>) {
    val current = message ?: return
    message = rows.previewMessage(current) ?: return hide()
  }

  private fun open(row: ChatMessage?, video: Boolean, source: ImageView?, download: suspend () -> ByteArray?) {
    hide()
    message = row
    anchor = source
    image.display(null, video)
    if (video) {
      videoPlayer()
    }
    val entered = enter(video, loading = true)
    if (video) {
      retry.setOnClickListener {
        retry.isVisible = false
        spinner.isVisible = true
        load = scope.launch { loadMedia(entered, true, row, download) }
      }
    }
    load = scope.launch { loadMedia(entered, video, row, download) }
  }

  private fun enter(video: Boolean, loading: Boolean = false): CompletableDeferred<Unit> {
    this.video = video
    root.contentDescription = context.getString(if (video) { R.string.video_controls } else { R.string.media_close })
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
          if (loading && !retry.isVisible) {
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

  private suspend fun loadMedia(entered: CompletableDeferred<Unit>, video: Boolean, row: ChatMessage?, download: suspend () -> ByteArray?) {
    try {
      val data = requireNotNull(download())
      currentCoroutineContext().ensureActive()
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
      if (video) {
        videoFailed()
      } else {
        dismiss()
        Toast.makeText(context, R.string.media_failed, Toast.LENGTH_SHORT).show()
      }
    }
  }

  private fun videoFailed() {
    if (closing || !root.isVisible) {
      return
    }
    player?.hide()
    hideSpinner()
    image.isVisible = true
    retry.isVisible = true
    Toast.makeText(context, R.string.video_failed, Toast.LENGTH_SHORT).show()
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
    retry.isVisible = false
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
    retry.let {
      it.isVisible = false
      it.setOnClickListener(null)
    }
    player?.hide()
    anchor?.alpha = 1f
    anchor = null
    messageId?.let { thumbnail?.invoke(it) }?.alpha = 1f
    message = null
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
