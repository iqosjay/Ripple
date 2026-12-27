package com.roy.android.ripple.modules.theme

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Rect
import android.util.AttributeSet
import android.view.View
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.graphics.withSave
import androidx.core.graphics.withScale
import androidx.core.graphics.withTranslation
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.google.android.material.R as Material
import com.google.android.material.button.MaterialButton
import com.google.android.material.button.MaterialButtonToggleGroup
import com.roy.android.ripple.R
import com.roy.android.ripple.utils.dpi

internal class ModeButton(context: Context, attrs: AttributeSet?, style: Int) : MaterialButton(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, Material.attr.materialButtonOutlinedStyle)
  constructor(context: Context) : this(context, null)

  private val mark = requireNotNull(AppCompatResources.getDrawable(context, R.drawable.ic_theme_check)).mutate()
  var fraction = 0f
    set(value) {
      if (field != value) {
        field = value
        invalidate()
      }
    }

  override fun onDraw(canvas: Canvas) {
    // An 18 dp check and its 4 dp gap share the center with the label. Only drawing moves.
    val direction = if (View.LAYOUT_DIRECTION_RTL == layoutDirection) { -1f } else { 1f }
    val center = width / 2f
    val middle = height / 2f
    canvas.withTranslation(direction * 11.dpi * fraction, 0f) {
      super.onDraw(this)
      if (0f < fraction) {
        val half = 9.dpi
        val offset = paint.measureText(text.toString()) / 2f + 13.dpi
        mark.setTint(currentTextColor)
        mark.setBounds(-half, -half, half, half)
        withTranslation(center - direction * offset, middle) {
          withScale(fraction, fraction) { mark.draw(this) }
        }
      }
    }
  }
}

internal class ModeButtons(context: Context, attrs: AttributeSet?, style: Int) : MaterialButtonToggleGroup(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, Material.attr.materialButtonToggleGroupStyle)
  constructor(context: Context) : this(context, null)

  private val easing = FastOutSlowInInterpolator()
  private var motion: ValueAnimator? = null
  private var scales = FloatArray(0)
  private var capturing = false

  private fun target(index: Int) = if (checkedButtonId == getChildAt(index).id) { 1f } else { 0f }

  fun bindChecks() {
    applyScales(FloatArray(childCount, ::target))
    addOnButtonCheckedListener { _, _, checked ->
      if (checked) {
        animateChecks(scales.copyOf())
      }
    }
  }

  private fun animateChecks(start: FloatArray) {
    motion?.cancel()
    val end = FloatArray(childCount, ::target)
    motion = ValueAnimator.ofFloat(0f, 1f).apply {
      this.duration = 200L
      this.interpolator = easing
      this.addUpdateListener {
        val progress = it.animatedFraction
        for (index in scales.indices) {
          scales[index] = start[index] + (end[index] - start[index]) * progress
        }
        applyScales(scales)
      }
      this.start()
    }
  }

  override fun onDetachedFromWindow() {
    motion?.cancel()
    motion = null
    applyScales(FloatArray(childCount, ::target))
    super.onDetachedFromWindow()
  }

  override fun dispatchDraw(canvas: Canvas) {
    if (!capturing) {
      super.dispatchDraw(canvas)
    }
  }

  private fun applyScales(values: FloatArray) {
    scales = values
    for (index in scales.indices) {
      (getChildAt(index) as ModeButton).fraction = scales[index]
    }
  }

  // Both clipped copies share the same positions and scales, including when the labels move.
  fun capture(stage: View, snapshot: () -> Unit): Checks {
    val origin = IntArray(2)
    val offset = IntArray(2)
    getLocationInWindow(origin)
    stage.getLocationInWindow(offset)
    val bounds = Rect()
    getLocalVisibleRect(bounds)
    val checks = Checks(scales.copyOf(), this, origin[0] - offset[0], origin[1] - offset[1], bounds)
    capturing = true
    try {
      snapshot()
    } finally {
      capturing = false
    }
    return checks
  }

  class Checks(
    private val start: FloatArray,
    private val previous: ModeButtons,
    private val x: Int,
    private val y: Int,
    private val bounds: Rect
  ) {
    private var buttons: ModeButtons? = null

    fun attach(stage: View) {
      buttons = stage.findViewById<ModeButtons>(R.id.theme_modes)?.also { it.animateChecks(start) }
    }

    fun draw(canvas: Canvas) {
      canvas.withSave {
        translate(x.toFloat(), y.toFloat())
        clipRect(bounds)
        previous.applyScales(buttons?.scales ?: start)
        previous.draw(this)
      }
    }
  }
}
