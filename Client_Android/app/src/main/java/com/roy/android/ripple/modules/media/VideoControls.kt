package com.roy.android.ripple.modules.media

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.utils.dpi

internal class VideoControls(
  context: Context,
  toggle: () -> Unit,
  startDrag: () -> Unit,
  seek: (Int) -> Unit
) {
  private val icon = VideoPlaybackDrawable()
  private val button = AppCompatImageButton(context).apply {
    val disk = GradientDrawable().apply {
      this.shape = GradientDrawable.OVAL
      this.setColor(0x99000000.toInt())
    }
    this.background = RippleDrawable(ColorStateList.valueOf(0x4DFFFFFF), disk, null)
    this.setImageDrawable(icon)
    this.setOnClickListener { toggle() }
  }
  private val clock = TextView(context).apply {
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelMedium)
    this.setTextColor(Color.WHITE)
    this.setSingleLine()
    this.fontFeatureSettings = "tnum"
  }
  private val bar = SeekBar(context).apply {
    val white = ColorStateList.valueOf(Color.WHITE)
    this.thumbTintList = white
    this.progressTintList = white
    this.progressBackgroundTintList = ColorStateList.valueOf(0x66FFFFFF)
    this.contentDescription = context.getString(R.string.video_seek)
    this.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
      override fun onStartTrackingTouch(seekBar: SeekBar) {
        tracking = true
        startDrag()
      }

      override fun onProgressChanged(seekBar: SeekBar, position: Int, fromUser: Boolean) {
        if (fromUser) {
          time(position)
          if (!tracking) {
            seek(position)
          }
        }
      }

      override fun onStopTrackingTouch(seekBar: SeekBar) {
        tracking = false
        seek(seekBar.progress)
      }
    })
  }
  private val strip = LinearLayout(context).apply {
    this.gravity = Gravity.CENTER_VERTICAL
    this.background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.TRANSPARENT, 0xCC000000.toInt()))
    this.addView(clock, WRAP_CONTENT, WRAP_CONTENT)
    this.addView(bar, LinearLayout.LayoutParams(0, 48.dpi, 1f))
    ViewCompat.setOnApplyWindowInsetsListener(this) { view, insets ->
      val edges = insets.getInsets(WindowInsetsCompat.Type.navigationBars() or WindowInsetsCompat.Type.displayCutout())
      view.setPadding(20.dpi + edges.left, 16.dpi, 8.dpi + edges.right, 8.dpi + edges.bottom)
      insets
    }
  }
  val root = FrameLayout(context).apply {
    this.visibility = View.INVISIBLE
    this.alpha = 0f
    this.addView(button, FrameLayout.LayoutParams(64.dpi, 64.dpi, Gravity.CENTER))
    this.addView(strip, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
  }
  private val hide = Runnable { display(false) }
  private var visible = false
  private var tracking = false
  private var autoHide = false
  private var seconds = -1
  private var duration = ""

  fun prepare(state: VideoTimeline) {
    bar.max = state.duration
    duration = DateUtils.formatElapsedTime(state.duration / 1000L)
    position(0)
    update(state)
  }

  fun update(state: VideoTimeline) {
    autoHide = state.shouldPlay
    button.contentDescription = button.context.getText(if (state.playing) { R.string.video_pause } else { R.string.video_resume })
    icon.playing(state.playing, visible)
    if (!state.playing) {
      display(true)
    }
    scheduleHide()
  }

  fun position(value: Int) {
    bar.progress = value
    time(value)
  }

  private fun time(position: Int) {
    if (seconds != position / 1000) {
      seconds = position / 1000
      clock.text = clock.context.getString(R.string.video_time, DateUtils.formatElapsedTime(seconds.toLong()), duration)
    }
  }

  fun toggle() {
    display(!visible)
  }

  private fun scheduleHide() {
    root.removeCallbacks(hide)
    if (visible && autoHide && !button.isAccessibilityFocused && !bar.isAccessibilityFocused) {
      root.postDelayed(hide, 3000L)
    }
  }

  private fun display(show: Boolean) {
    if (show == visible) {
      return
    }
    visible = show
    root.run {
      animate().cancel()
      isVisible = true
      animate().alpha(if (show) { 1f } else { 0f }).setDuration(160L).withEndAction {
        if (!visible) {
          visibility = View.INVISIBLE
        }
      }.start()
    }
    scheduleHide()
  }

  fun reset() {
    visible = false
    tracking = false
    autoHide = false
    seconds = -1
    root.run {
      removeCallbacks(hide)
      animate().cancel()
      visibility = View.INVISIBLE
      alpha = 0f
    }
    icon.jumpToCurrentState()
  }
}
