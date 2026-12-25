package com.roy.android.ripple.modules.chat

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.text.InputFilter
import android.text.InputType
import android.util.AttributeSet
import android.view.inputmethod.EditorInfo
import androidx.appcompat.widget.AppCompatEditText
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

// Keep one native editor for paste, deletion, accessibility and IME actions. Never draw the code itself.
internal class LoginCodeInput(context: Context, attrs: AttributeSet?, style: Int) : AppCompatEditText(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, androidx.appcompat.R.attr.editTextStyle)
  constructor(context: Context) : this(context, null)

  private val colors = context.palette()
  private val cell = Paint(Paint.ANTI_ALIAS_FLAG)
  private val gap = 8.dpf
  private val radius = 5.dpf
  private val dot = 4.dpf

  init {
    background = null
    isSaveEnabled = false
    setSingleLine()
    inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
    imeOptions = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_EXTRACT_UI
    filters = arrayOf(InputFilter.LengthFilter(6))
    contentDescription = context.getString(R.string.login_code)
    isCursorVisible = false
    minimumHeight = 52.dpi
    setPadding(0, 0, 0, 0)
  }

  override fun onDraw(canvas: Canvas) {
    val count = length()
    val size = minOf(48.dpf, (width - gap * 5f) / 6f, height - 4.dpf)
    if (0f >= size) {
      return
    }
    val top = (height - size) / 2f
    val first = (width - size * 6f - gap * 5f) / 2f
    for (index in 0 until 6) {
      val active = hasFocus() && isEnabled && index == count
      val left = first + index * (size + gap)
      cell.style = Paint.Style.STROKE
      cell.strokeWidth = if (active) { 2.dpf } else { 1.dpf }
      cell.color = if (active) { colors.actionIcon } else { colors.muted }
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
