// Adapted from iqosjay/MFA (8e48c547), scanner/ScannerGuideView.kt.
package com.roy.android.ripple.modules.scan

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.os.Build
import android.provider.Settings
import android.util.AttributeSet
import android.view.View
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.graphics.ColorUtils
import android.view.Gravity
import android.widget.TextView
import androidx.core.view.isVisible
import com.google.android.material.textview.MaterialTextView
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import kotlin.math.roundToInt

internal class ScannerGuideView(
  context: Context,
  attrs: AttributeSet?,
  defStyleAttr: Int,
  defStyleRes: Int
) : FrameLayout(context, attrs, defStyleAttr, defStyleRes) {
  constructor(context: Context, attrs: AttributeSet?, defStyleAttr: Int) : this(context, attrs, defStyleAttr, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val density = resources.displayMetrics.density
  private val primary = context.palette().brand
  val message: TextView = MaterialTextView(context).apply {
    this.gravity = Gravity.CENTER
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
    this.setTextColor(Color.WHITE)
    this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
  }
  private val torch = TorchDrawable()
  val light = AppCompatImageButton(context).apply {
    val attrs = context.obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackgroundBorderless))
    try {
      this.background = attrs.getDrawable(0)
    } finally {
      attrs.recycle()
    }
    this.setImageDrawable(torch)
    this.scaleType = android.widget.ImageView.ScaleType.CENTER_INSIDE
    this.setPadding(0, 0, 0, 0)
    this.isVisible = false
    this.isEnabled = false
  }
  private val frame = RectF()
  private val corners = Path()
  private val mask = Path()
  private val maskPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = 0x99000000.toInt() }
  private val cornerPaint = strokePaint(primary, 3f)
  private val beamPaint = strokePaint(primary, 2f)
  private var cameraStreaming = false
  private var visibleToUser = false
  private var sweep = 0.5f
  private val animator = ValueAnimator.ofFloat(0f, 1f).apply {
    this.duration = 1_800L
    this.repeatCount = ValueAnimator.INFINITE
    this.interpolator = LinearInterpolator()
    addUpdateListener {
      sweep = it.animatedFraction
      invalidate()
    }
  }

  init {
    setWillNotDraw(false)
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    addView(message, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply {
      this.marginStart = 24.dpi
      this.marginEnd = 24.dpi
    })
    addView(light, 48.dpi, 48.dpi)
  }

  fun setStreaming(streaming: Boolean) {
    if (cameraStreaming == streaming) {
      return
    }
    cameraStreaming = streaming
    keepScreenOn = streaming
    updateAnimation()
    invalidate()
  }

  override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
    super.onMeasure(widthMeasureSpec, heightMeasureSpec)
    val hint = message.takeIf { it.isVisible } ?: return
    val torch = light.takeIf { it.isVisible } ?: return
    if (measuredHeight >= hint.measuredHeight + torch.measuredHeight) {
      return
    }
    // Keep both controls in view when the window is too short for the scan frame.
    limitChildHeight(torch, maxOf(measuredHeight - hint.measuredHeight, measuredHeight / 2))
    limitChildHeight(hint, (measuredHeight - torch.measuredHeight).coerceAtLeast(0))
  }

  override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
    val hint = message.takeIf { it.isVisible }
    val torch = light.takeIf { it.isVisible }
    val gap = 12f * density
    val edge = 8f * density
    val height = bottom - top
    val width = right - left
    val frameTopLimit = edge + (hint?.measuredHeight?.plus(gap) ?: 0f)
    val frameBottomLimit = height - edge - (torch?.measuredHeight?.plus(gap) ?: 0f)
    val size = minOf(width * 2f / 3f, height * 0.8f, frameBottomLimit - frameTopLimit).coerceAtLeast(0f)
    val frameTop = minOf((height - size) / 2f, frameBottomLimit - size)
      .coerceIn(frameTopLimit.coerceAtMost(height.toFloat()), height.toFloat())
    updateFrame(width, height, size, frameTop)
    hint?.let { child ->
      val hintTop = if (frame.isEmpty) {
        0
      } else {
        (frame.top - gap - child.measuredHeight).roundToInt()
      }
      layoutCentered(child, width, hintTop)
    }
    torch?.let { child ->
      val torchTop = if (frame.isEmpty) {
        height - child.measuredHeight
      } else {
        (frame.bottom + gap).roundToInt()
      }
      layoutCentered(child, width, torchTop)
    }
    invalidate()
  }

  private fun limitChildHeight(child: View, maxHeight: Int) {
    if (maxHeight < child.measuredHeight) {
      child.measure(
        MeasureSpec.makeMeasureSpec(child.measuredWidth, MeasureSpec.EXACTLY),
        MeasureSpec.makeMeasureSpec(maxHeight, MeasureSpec.AT_MOST)
      )
    }
  }

  private fun layoutCentered(child: View, width: Int, top: Int) {
    val left = (width - child.measuredWidth) / 2
    child.layout(left, top, left + child.measuredWidth, top + child.measuredHeight)
  }

  private fun updateFrame(width: Int, height: Int, size: Float, top: Float) {
    val left = (width - size) / 2f
    frame.set(left, top, left + size, top + size)

    mask.apply {
      rewind()
      this.fillType = Path.FillType.EVEN_ODD
      addRect(0f, 0f, width.toFloat(), height.toFloat(), Path.Direction.CW)
      addRect(frame, Path.Direction.CW)
    }

    val length = minOf(20f * density, size / 4f)
    val right = frame.right
    val bottom = frame.bottom
    corners.let {
      it.rewind()
      it.moveTo(left, top + length)
      it.lineTo(left, top)
      it.lineTo(left + length, top)
      it.moveTo(right - length, top)
      it.lineTo(right, top)
      it.lineTo(right, top + length)
      it.moveTo(right, bottom - length)
      it.lineTo(right, bottom)
      it.lineTo(right - length, bottom)
      it.moveTo(left + length, bottom)
      it.lineTo(left, bottom)
      it.lineTo(left, bottom - length)
    }
    if (!frame.isEmpty) {
      beamPaint.shader = beamGradient(primary)
    }
  }

  override fun onDraw(canvas: Canvas) {
    super.onDraw(canvas)
    if (!cameraStreaming) {
      return
    }
    canvas.let {
      it.drawPath(mask, maskPaint)
      if (frame.isEmpty) {
        return
      }
      val beamInset = minOf(5f * density, frame.height() / 4f)
      val y = frame.top + beamInset + (frame.height() - 2f * beamInset) * sweep
      it.drawLine(frame.left, y, frame.right, y, beamPaint)
      it.drawPath(corners, cornerPaint)
    }
  }

  override fun onVisibilityAggregated(isVisible: Boolean) {
    super.onVisibilityAggregated(isVisible)
    visibleToUser = isVisible
    updateAnimation()
  }

  private fun updateAnimation() {
    if (cameraStreaming && visibleToUser && animationsEnabled()) {
      if (!animator.isStarted) {
        animator.start()
      }
    } else {
      animator.cancel()
      sweep = 0.5f
      invalidate()
    }
  }

  fun showTorch(on: Boolean) {
    light.isSelected = on
    torch.show(on, light.isShown && animationsEnabled())
  }

  override fun onDetachedFromWindow() {
    torch.jumpToCurrentState()
    visibleToUser = false
    animator.cancel()
    super.onDetachedFromWindow()
  }

  private fun animationsEnabled(): Boolean {
    if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
      return ValueAnimator.areAnimatorsEnabled()
    }
    return 0f < Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
  }

  private fun strokePaint(color: Int, widthDp: Float): Paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.color = color
    this.style = Paint.Style.STROKE
    this.strokeWidth = widthDp * density
  }

  private fun beamGradient(color: Int): LinearGradient {
    val transparent = ColorUtils.setAlphaComponent(color, 0)
    return LinearGradient(
      frame.left, 0f, frame.right, 0f,
      intArrayOf(transparent, color, color, transparent),
      floatArrayOf(0f, 0.18f, 0.82f, 1f),
      Shader.TileMode.CLAMP
    )
  }
}
