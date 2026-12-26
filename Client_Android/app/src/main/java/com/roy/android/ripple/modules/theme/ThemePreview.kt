package com.roy.android.ripple.modules.theme

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import com.google.android.material.R as Material
import com.roy.android.ripple.R
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

// Use ordinary text views so the sample respects font scaling without reading chat history.
internal class ThemePreview(context: Context, attrs: AttributeSet?, style: Int, res: Int) : LinearLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val colors = context.palette()

  init {
    orientation = VERTICAL
    background = rounded(colors.chatBackground, 24)
    setPadding(16.dpi, 16.dpi, 16.dpi, 16.dpi)
    contentDescription = context.getString(R.string.theme_preview)
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
    val header = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(ImageView(context).apply {
        this.background = rounded(colors.brand, 16)
        this.setImageResource(R.drawable.ic_ripple)
        this.setColorFilter(colors.onBrand)
      }, 32.dpi, 32.dpi)
      this.addView(TextView(context).apply {
        this.setPaddingRelative(12.dpi, 0, 0, 0)
        this.setText(R.string.app_brand)
        this.setTextAppearance(Material.style.TextAppearance_Material3_TitleMedium)
        this.setTextColor(colors.text)
        this.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
      })
    }
    addView(header)
    bubble(R.string.theme_sample_one, false)
    bubble(R.string.theme_sample_two, true)
  }

  private fun rounded(fill: Int, radius: Int) = GradientDrawable().apply {
    this.setColor(fill)
    this.cornerRadius = radius.dpf
  }

  private fun bubble(label: Int, outgoing: Boolean) {
    val text = TextView(context).apply {
      this.setTextAppearance(Material.style.TextAppearance_Material3_BodyMedium)
      this.setText(label)
      this.setTextColor(if (outgoing) { colors.onPrimaryContainer } else { colors.text })
      this.background = rounded(if (outgoing) { colors.primaryContainer } else { colors.containerLowest }, 16)
      this.setPadding(14.dpi, 8.dpi, 14.dpi, 8.dpi)
      this.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    addView(text, LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
      this.gravity = if (outgoing) { Gravity.END } else { Gravity.START }
      this.topMargin = if (outgoing) { 8.dpi } else { 16.dpi }
      if (outgoing) {
        this.marginStart = 24.dpi
      } else {
        this.marginEnd = 24.dpi
      }
    })
  }
}
