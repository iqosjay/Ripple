package com.roy.android.ripple.modules.call

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.os.Build
import android.provider.Settings
import android.util.AttributeSet
import android.view.View
import android.view.animation.LinearInterpolator
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import kotlin.math.cos
import kotlin.math.min

// The avatar and both swipe hints share one clock. Only the decorative layer invalidates each frame.
internal class IncomingCallWaves(context: Context, attrs: AttributeSet?, defStyleAttr: Int, defStyleRes: Int) :
  View(context, attrs, defStyleAttr, defStyleRes) {
  constructor(context: Context, attrs: AttributeSet?, defStyleAttr: Int) : this(context, attrs, defStyleAttr, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  var onPulse: ((Float) -> Unit)? = null
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.color = context.palette().brand
  }
  private val innerRadius = 62.dpf
  private var phase = 0f
  private val clock = ValueAnimator.ofFloat(0f, 1f).apply {
    this.duration = 2_400L
    this.repeatCount = ValueAnimator.INFINITE
    this.interpolator = LinearInterpolator()
    this.addUpdateListener { animation ->
      phase = animation.animatedFraction
      onPulse?.invoke((.5 - .5 * cos(4.0 * Math.PI * phase)).toFloat())
      invalidate()
    }
  }

  init {
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
  }

  override fun onVisibilityAggregated(isVisible: Boolean) {
    super.onVisibilityAggregated(isVisible)
    if (isVisible && animationsEnabled()) {
      if (!clock.isStarted) {
        clock.start()
      }
    } else {
      stop()
    }
  }

  override fun onDetachedFromWindow() {
    stop()
    super.onDetachedFromWindow()
  }

  private fun stop() {
    if (clock.isStarted) {
      clock.cancel()
      onPulse?.invoke(0f)
    }
  }

  private fun animationsEnabled(): Boolean {
    if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
      return ValueAnimator.areAnimatorsEnabled()
    }
    return 0f < Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
  }

  override fun onDraw(canvas: Canvas) {
    super.onDraw(canvas)
    if (!clock.isRunning) {
      return
    }
    val radius = min(width, height) * .5f
    wave(canvas, radius, phase)
    wave(canvas, radius, if (.5f > phase) { phase + .5f } else { phase - .5f })
  }

  private fun wave(canvas: Canvas, radius: Float, progress: Float) {
    val remaining = 1f - progress
    paint.alpha = (68f * remaining * remaining).toInt()
    canvas.drawCircle(width * .5f, height * .5f, innerRadius + (radius - innerRadius) * progress, paint)
  }
}
