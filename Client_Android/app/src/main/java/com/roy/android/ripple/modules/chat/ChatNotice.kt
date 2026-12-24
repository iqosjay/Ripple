package com.roy.android.ripple.modules.chat

import android.animation.ValueAnimator
import android.content.Context
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.google.android.material.button.MaterialButton
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import kotlin.math.roundToInt

internal fun demoName(userId: Int) = DemoAccount.forId(userId)?.label ?: R.string.profile_name_unavailable

internal val ChatState.connecting get() = !online && 0 == status

internal fun ChatMessage.summary(context: Context) = when {
  isImage -> context.getString(R.string.media_image)
  isAudio -> context.getString(R.string.media_audio_time, audioTime(durationMs))
  isVideo -> context.getString(R.string.video_message)
  else    -> text
}

internal class ChatNotice(context: Context, retryConnection: () -> Unit) {
  private var message = 0
  private var startHeight = 0
  private var startAlpha = 0f
  private var progress = 1f

  private val status = TextView(context).apply {
    this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body2)
    this.setPaddingRelative(0, 10.dpi, 8.dpi, 10.dpi)
  }
  private val retry = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
    this.setText(R.string.chat_retry)
    this.setTextColor(context.palette().actionText)
    this.setOnClickListener { retryConnection() }
  }
  private val content = LinearLayout(context).apply {
    this.gravity = Gravity.CENTER_VERTICAL
    this.setPaddingRelative(16.dpi, 0, 8.dpi, 0)
    val colors = context.palette()
    this.setBackgroundColor(MaterialColors.layer(colors.surface, colors.action, 0.08f))
    this.addView(status, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(retry, WRAP_CONTENT, WRAP_CONTENT)
  }

  val root: FrameLayout = object : FrameLayout(context) {
    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
      // Measure the full row so text and Retry never reflow as the viewport opens.
      super.onMeasure(widthMeasureSpec, heightMeasureSpec)
      if (1f > progress) {
        val target = if (0 == message) { 0 } else { measuredHeight }
        setMeasuredDimension(measuredWidth, (startHeight + (target - startHeight) * progress).roundToInt())
      }
    }
  }.apply {
    this.isVisible = false
    this.addView(content, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
  }

  private val animation = ValueAnimator.ofFloat(0f, 1f).apply {
    this.duration = 220L
    this.interpolator = FastOutSlowInInterpolator()
    this.addUpdateListener {
      progress = it.animatedFraction
      val target = if (0 == message) { 0f } else { 1f }
      root.alpha = startAlpha + (target - startAlpha) * progress
      if (1f <= progress && 0 == message) {
        root.isVisible = false
      }
      root.requestLayout()
    }
  }

  fun hideImmediately() {
    // An interrupted offline animation must not leave space below the title.
    animation.cancel()
    message = 0
    progress = 1f
    root.isVisible = false
  }

  fun render(state: ChatState) {
    val next = if (state.connecting) { R.string.chat_connecting } else { state.status }
    val canRetry = !state.online && 0 != state.status
    if (message == next && (0 == next || retry.isVisible == canRetry)) {
      return
    }

    // A reconnect can reverse an unfinished transition. Keep the current list offset.
    animation.cancel()
    startHeight = if (root.isVisible) { root.height } else { 0 }
    startAlpha = if (root.isVisible) { root.alpha } else { 0f }
    message = next
    retry.isEnabled = canRetry
    if (0 != message) {
      status.setText(message)
      retry.isVisible = canRetry
    }
    val parent = root.parent as? View
    if (null == parent || !parent.isLaidOut || !parent.isShown) {
      progress = 1f
      root.alpha = 1f
      root.isVisible = 0 != message
      return
    }
    progress = 0f
    root.alpha = startAlpha
    root.isVisible = true
    animation.start()
  }

  fun finishAnimation() {
    if (animation.isStarted) {
      animation.end()
    }
  }
}
