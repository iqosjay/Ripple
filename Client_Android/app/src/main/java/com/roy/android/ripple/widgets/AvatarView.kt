package com.roy.android.ripple.widgets

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.util.TypedValue
import android.view.Gravity
import androidx.appcompat.widget.AppCompatTextView
import com.roy.android.ripple.modules.theme.palette

// Demo profiles have no photo yet. Both endpoints use the same identity and fallback artwork.
internal class AvatarView(context: Context, attrs: AttributeSet?, style: Int) : AppCompatTextView(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  init {
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    gravity = Gravity.CENTER
    includeFontPadding = false
    setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Headline6)
  }

  fun bind(id: Int, nickname: String) {
    val colors = context.palette()
    setTextColor(colors.onAction)
    background = GradientDrawable().apply {
      this.shape = GradientDrawable.OVAL
      this.setColor(colors.action)
    }
    transitionName = "avatar_$id"
    text = nickname.take(1)
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    setTextSize(TypedValue.COMPLEX_UNIT_PX, minOf(w, h) * 20f / 48f)
  }
}
