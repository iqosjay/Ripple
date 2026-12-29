package com.roy.android.ripple.modules.chat.recording

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.graphics.ColorUtils
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.media.VideoCircle
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

internal class RecordingCamera(private val context: Context) {
  private val colors = context.palette()
  private val circle = VideoCircle(context)
  private var active: RoundVideoRecorder? = null
  private val swap = control(R.drawable.ic_chat_flip, R.string.video_switch) {
    active?.switchCamera()
  }
  private val light = control(R.drawable.ic_chat_flash, R.string.video_flash) {
    active?.torch()
  }
  private val controls = LinearLayout(context).apply {
    this.background = GradientDrawable().apply {
      this.cornerRadius = 24.dpf
      this.setColor(this@RecordingCamera.colors.surface)
    }
    val size = 48.dpi
    this.addView(swap, size, size)
    this.addView(light, size, size)
  }
  val root = FrameLayout(context).apply {
    this.isVisible = false
    this.isClickable = true
    this.setBackgroundColor(ColorUtils.setAlphaComponent(colors.background, 220))
    val margin = 8.dpi
    this.addView(circle, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER).apply {
      this.setMargins(margin, margin, margin, margin)
    })
    val note = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelMedium)
      this.setText(R.string.video_full_frame)
      this.setTextColor(colors.text)
      this.gravity = Gravity.CENTER
      this.setPadding(12.dpi, 6.dpi, 12.dpi, 6.dpi)
      this.background = GradientDrawable().apply {
        this.setColor(this@RecordingCamera.colors.surface)
        this.cornerRadius = 16.dpf
      }
    }
    this.addView(note, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply {
      this.setMargins(margin, margin, margin, 0)
    })
    this.addView(controls, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.START).apply {
      this.marginStart = margin
      this.bottomMargin = margin
    })
  }

  private fun control(icon: Int, description: Int, action: () -> Unit) = AppCompatImageButton(context).apply {
    this.setBackgroundResource(android.R.color.transparent)
    this.setImageResource(icon)
    this.contentDescription = context.getString(description)
    this.setColorFilter(colors.text)
    this.setOnClickListener {
      action()
      ready()
    }
  }

  fun show(recorder: RoundVideoRecorder) {
    active = recorder
    controls.isVisible = false
    circle.let {
      it.progress = 0f
      it.addView(recorder.preview, MATCH_PARENT, MATCH_PARENT)
    }
    root.isVisible = true
  }

  fun ready() {
    val recorder = active ?: return
    swap.isVisible = recorder.canSwitch
    light.let {
      it.isVisible = recorder.hasTorch
      it.isSelected = recorder.torchOn
      it.setColorFilter(if (it.isSelected) { colors.actionIcon } else { colors.text })
    }
    controls.isVisible = swap.isVisible || light.isVisible
  }

  fun progress(elapsed: Long) {
    circle.progress = elapsed / 60_000f
  }

  fun hide() {
    active = null
    root.isVisible = false
    circle.removeAllViews()
  }
}
