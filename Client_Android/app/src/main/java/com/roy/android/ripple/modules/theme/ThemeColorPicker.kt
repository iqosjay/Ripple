package com.roy.android.ripple.modules.theme

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.text.InputFilter
import android.text.InputType
import android.text.method.DigitsKeyListener
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.textfield.TextInputEditText
import com.google.android.material.textfield.TextInputLayout
import com.roy.android.ripple.R
import com.roy.android.ripple.utils.dp
import java.util.Locale
import kotlin.math.roundToInt

internal class ThemeColorPicker(private val context: Context, private val changed: (Int?) -> Unit) {
  private val hsv = FloatArray(3)
  private val hex = TextInputEditText(context)
  private var syncing = false
  private val hue = slider(R.string.theme_hue, 360)
  private val saturation = slider(R.string.theme_saturation, 100)
  private val value = slider(R.string.theme_value, 100)

  val root = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.addView(row(hue), MATCH_PARENT, WRAP_CONTENT)
    this.addView(row(saturation), MATCH_PARENT, WRAP_CONTENT)
    this.addView(row(value), MATCH_PARENT, WRAP_CONTENT)
    val field = TextInputLayout(context).apply {
      this.hint = context.getString(R.string.theme_hex)
      this.addView(hex, MATCH_PARENT, WRAP_CONTENT)
    }
    this.addView(field, MATCH_PARENT, WRAP_CONTENT)
  }

  init {
    hex.apply {
      this.setSingleLine()
      this.keyListener = DigitsKeyListener.getInstance("#0123456789ABCDEFabcdef")
      this.setRawInputType(InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS)
      this.filters = arrayOf(InputFilter.LengthFilter(7))
      this.doAfterTextChanged {
        if (!syncing) {
          val digits = it.toString().removePrefix("#")
          val rgb = if (6 == digits.length) { digits.toIntOrNull(16) } else { null }
          val color = rgb?.or(Color.BLACK)
          if (null != color) {
            setColor(color, false)
          }
          changed(color)
        }
      }
    }
  }

  private fun slider(label: Int, maximum: Int) = SeekBar(context).apply {
    this.contentDescription = context.getString(label)
    this.max = maximum
    this.thumbTintList = ColorStateList.valueOf(context.palette().actionIcon)
    this.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
      override fun onStartTrackingTouch(seekBar: SeekBar) {}
      override fun onStopTrackingTouch(seekBar: SeekBar) {}
      override fun onProgressChanged(seekBar: SeekBar, progress: Int, fromUser: Boolean) {
        if (fromUser) {
          updateFromSliders()
        }
      }
    })
  }

  private fun row(slider: SeekBar): LinearLayout {
    val label = TextView(context).apply {
      this.text = slider.contentDescription
      this.textSize = 14f
      this.setTextColor(context.palette().text)
    }
    return LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(label, context.dp(92), WRAP_CONTENT)
      this.addView(slider, LinearLayout.LayoutParams(0, context.dp(48), 1f))
    }
  }

  fun setColor(color: Int, updateText: Boolean = true) {
    hsv.let {
      Color.colorToHSV(color, it)
      hue.progress = it[0].roundToInt()
      saturation.progress = (100 * it[1]).roundToInt()
      value.progress = (100 * it[2]).roundToInt()
    }
    refresh(color, updateText)
  }

  private fun updateFromSliders() {
    val color = hsv.let {
      it[0] = hue.progress.toFloat()
      it[1] = saturation.progress / 100f
      it[2] = value.progress / 100f
      Color.HSVToColor(it)
    }
    refresh(color, true)
    changed(color)
  }

  private fun refresh(color: Int, updateText: Boolean) {
    if (updateText) {
      syncing = true
      hex.setText(String.format(Locale.ROOT, "#%06X", color and 0xFFFFFF))
      syncing = false
    }
    fun track(vararg colors: Int) = GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, colors).apply {
      this.cornerRadius = context.dp(6).toFloat()
      this.setSize(0, context.dp(12))
    }
    hue.progressDrawable = track(Color.RED, Color.YELLOW, Color.GREEN, Color.CYAN, Color.BLUE, Color.MAGENTA, Color.RED)
    saturation.progressDrawable = track(Color.WHITE, Color.HSVToColor(floatArrayOf(hsv[0], 1f, 1f)))
    value.progressDrawable = track(Color.BLACK, Color.HSVToColor(floatArrayOf(hsv[0], hsv[1], 1f)))
  }
}
