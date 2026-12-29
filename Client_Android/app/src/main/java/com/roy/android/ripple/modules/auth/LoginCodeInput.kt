package com.roy.android.ripple.modules.auth

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.text.InputFilter
import android.text.InputType
import android.util.AttributeSet
import android.view.animation.LinearInterpolator
import android.view.inputmethod.EditorInfo
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.animation.doOnEnd
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.widget.doOnTextChanged
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import kotlin.math.PI
import kotlin.math.floor
import kotlin.math.sin

// Two complete swings with a soft stop. All six cells share the same displacement.
internal fun codeShakeOffset(progress: Float): Float {
  val remaining = 1f - progress
  return -sin(4.0 * PI * progress).toFloat() * remaining * remaining
}

// Keep one native editor for paste, deletion, accessibility and IME actions. Never draw the code itself.
internal class LoginCodeInput(context: Context, attrs: AttributeSet?, style: Int) : AppCompatEditText(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, androidx.appcompat.R.attr.editTextStyle)
  constructor(context: Context) : this(context, null)

  private companion object {
    const val DIGITS = 6
  }

  val complete get() = DIGITS == length()
  private val colors = context.palette()
  private val errorColor = MaterialColors.getColor(this, androidx.appcompat.R.attr.colorError)
  var invalid = false
    set(value) {
      if (value != field) {
        field = value
        if (!value) {
          stopShake()
        }
        invalidate()
      }
    }
  private val cell = Paint(Paint.ANTI_ALIAS_FLAG)
  private val gap = 8.dpf
  private val inset = 2.dpf
  private val radius = 8.dpf
  private val dot = 4.dpf
  private val focusedStroke = 2.dpf
  private var shake: ValueAnimator? = null
  private val gaps = gap * (DIGITS - 1)
  private val cellSize get() = minOf(48.dpf, (width - 2f * inset - gaps) / DIGITS, height - 2f * inset)

  // The editor is taller than the drawn cells, especially on narrow screens.
  val outlineInset get() = floor((height - cellSize - focusedStroke) / 2f).toInt().coerceAtLeast(0)

  init {
    background = null
    isSaveEnabled = false
    setSingleLine()
    inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
    imeOptions = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_EXTRACT_UI
    filters = arrayOf(InputFilter.LengthFilter(DIGITS))
    contentDescription = context.getString(R.string.login_code)
    isCursorVisible = false
    minimumHeight = 52.dpi
    setPadding(0, 0, 0, 0)
    doOnTextChanged { _, _, removed, added ->
      if (added > removed && complete && isFocused && isAttachedToWindow) {
        WindowCompat.getInsetsController(context.themeHost().window, this).hide(WindowInsetsCompat.Type.ime())
      }
    }
  }

  fun shakeError() {
    stopShake()
    if (!isShown || !invalid) {
      return
    }
    val amplitude = 10.dpf
    val motion = ValueAnimator.ofFloat(0f, 1f)
    shake = motion
    motion.run {
      duration = 420L
      interpolator = LinearInterpolator()
      addUpdateListener { translationX = amplitude * codeShakeOffset(it.animatedFraction) }
      doOnEnd {
        translationX = 0f
        shake = null
      }
      start()
    }
  }

  fun stopShake() {
    shake?.cancel()
    shake = null
    translationX = 0f
  }

  override fun onDetachedFromWindow() {
    stopShake()
    super.onDetachedFromWindow()
  }

  override fun onDraw(canvas: Canvas) {
    val count = length()
    // Strokes straddle the path. Reserve the same space for every cell, including the focused one.
    val size = cellSize
    if (0f >= size) {
      return
    }
    val top = (height - size) / 2f
    val first = (width - size * DIGITS - gaps) / 2f
    for (index in 0 until DIGITS) {
      val active = hasFocus() && isEnabled && index == count
      val left = first + index * (size + gap)
      cell.style = Paint.Style.STROKE
      cell.strokeWidth = if (active) { focusedStroke } else { 1.dpf }
      cell.color = when {
        invalid -> errorColor
        active  -> colors.actionIcon
        else    -> colors.outline
      }
      canvas.drawRoundRect(left, top, left + size, top + size, radius, radius, cell)
      if (index < count) {
        cell.style = Paint.Style.FILL
        cell.color = colors.text
        canvas.drawCircle(left + size / 2f, height / 2f, dot, cell)
      }
    }
  }

  override fun onSelectionChanged(start: Int, end: Int) {
    super.onSelectionChanged(start, end)
    // Taps anywhere on the six cells resume input after the last filled cell.
    val size = text?.length ?: return
    if (start == end && 0 <= start && size != start) {
      setSelection(size)
    }
  }
}
