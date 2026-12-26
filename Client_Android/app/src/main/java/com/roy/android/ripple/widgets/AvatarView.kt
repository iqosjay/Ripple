package com.roy.android.ripple.widgets

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.util.AttributeSet
import android.util.TypedValue
import android.view.Gravity
import androidx.appcompat.widget.AppCompatTextView
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.drawable.RoundedBitmapDrawableFactory
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette

// Both endpoints of a shared transition render the same crop and fallback initials.
internal class AvatarView(context: Context, attrs: AttributeSet?, style: Int) : AppCompatTextView(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private companion object {
    val swatches = intArrayOf(0xFFCEEDDC.toInt(), 0xFFE7CDFD.toInt(), 0xFFBBDFFA.toInt(), 0xFFFFDACB.toInt())
  }

  init {
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    gravity = Gravity.CENTER
    includeFontPadding = false
    setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Headline6)
  }

  fun bind(id: Int, nickname: String?, photo: Bitmap? = null, openProfile: (() -> Unit)? = null) {
    val colors = context.palette()
    val fill = swatches[id.mod(swatches.size)]
    setTextColor(0xFF344050.toInt())
    val bot = 1 == id
    val disc = if (bot) {
      requireNotNull(androidx.appcompat.content.res.AppCompatResources.getDrawable(context, R.mipmap.ic_ripple))
    } else if (null == photo) {
      GradientDrawable().apply {
        this.shape = GradientDrawable.OVAL
        this.setColor(fill)
      }
    } else {
      RoundedBitmapDrawableFactory.create(resources, photo).apply {
        this.isCircular = true
      }
    }
    transitionName = "avatar_$id"
    text = when {
      bot || null != photo      -> null
      !nickname.isNullOrBlank() -> nickname.substring(0, nickname.offsetByCodePoints(0, 1))
      else                      -> id.toString().takeLast(2)
    }
    if (null == openProfile) {
      clearProfileAction()
      background = disc
    } else {
      val feedback = ColorStateList.valueOf(ColorUtils.setAlphaComponent(colors.onAction, 52))
      background = RippleDrawable(feedback, disc, null)
      importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
      contentDescription = context.getString(R.string.profile_open, nickname ?: id.toString())
      isFocusable = true
      setOnClickListener { openProfile() }
    }
  }

  // Preserve the outgoing image and transition name until the return animation has finished.
  fun clearProfileAction() {
    setOnClickListener(null)
    isClickable = false
    isFocusable = false
    contentDescription = null
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    setTextSize(TypedValue.COMPLEX_UNIT_PX, minOf(w, h) * 20f / 48f)
  }
}
