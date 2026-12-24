package com.roy.android.ripple.modules.chat

import android.content.Context
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import com.google.android.material.button.MaterialButton
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import kotlin.math.roundToInt

internal fun Context.chatDp(size: Int) = (size * resources.displayMetrics.density).roundToInt()

internal fun demoName(userId: Int) = if (1001 == userId) { R.string.demo_alice } else { R.string.demo_bob }

internal fun demoPeer(userId: Int) = if (1001 == userId) { 1002 } else { 1001 }

internal fun ChatMessage.summary(context: Context) = when {
  isImage -> context.getString(R.string.media_image)
  isAudio -> context.getString(R.string.media_audio_time, audioTime(durationMs))
  isVideo -> context.getString(R.string.video_message)
  else    -> text
}

internal class ChatNotice(context: Context, retryConnection: () -> Unit) {
  private val status = TextView(context).apply {
    this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body2)
    this.setPaddingRelative(0, context.chatDp(10), context.chatDp(8), context.chatDp(10))
  }
  private val retry = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
    this.setText(R.string.chat_retry)
    this.setTextColor(context.palette().actionText)
    this.setOnClickListener { retryConnection() }
  }
  val root = LinearLayout(context).apply {
    this.isVisible = false
    this.gravity = Gravity.CENTER_VERTICAL
    this.setPaddingRelative(context.chatDp(16), 0, context.chatDp(8), 0)
    val colors = context.palette()
    this.setBackgroundColor(MaterialColors.layer(colors.surface, colors.action, 0.08f))
    this.addView(status, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(retry, WRAP_CONTENT, WRAP_CONTENT)
  }

  fun render(state: ChatState) {
    val visible = !state.online || 0 != state.status
    root.isVisible = visible
    if (visible) {
      status.setText(if (0 == state.status) { R.string.chat_connecting } else { state.status })
      retry.isVisible = !state.online && 0 != state.status
    }
  }
}
