package com.roy.android.ripple.widgets

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Rect
import android.graphics.RectF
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

  internal data class Origin(val id: Int, val nickname: String?, val photo: Bitmap?, val bounds: RectF)

  private var boundName: String? = null
  private var boundPhoto: Bitmap? = null

  // The host hides the source page synchronously. Do not retain a recyclable row during navigation.
  fun origin(id: Int): Origin? {
    // RecyclerView can reattach a measured row without laying out its children again.
    // The layout flag then stays false even though the avatar has valid window bounds.
    if (!isAttachedToWindow || !isShown || 0 >= width || 0 >= height || transitionName != "avatar_$id") {
      return null
    }
    val visible = Rect()
    if (!getLocalVisibleRect(visible) || !visible.contains(0, 0, width, height)) {
      return null
    }
    val location = IntArray(2)
    getLocationInWindow(location)
    val x = location[0].toFloat()
    val y = location[1].toFloat()
    return Origin(id, boundName, boundPhoto, RectF(x, y, x + width, y + height))
  }

  init {
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    gravity = Gravity.CENTER
    includeFontPadding = false
    setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleLarge)
  }

  fun bind(id: Int, nickname: String?, photo: Bitmap? = null, openProfile: (() -> Unit)? = null) {
    boundName = nickname
    boundPhoto = photo
    val colors = context.palette()
    val primary = 0 == id.mod(2)
    val fill = if (primary) { colors.primaryContainer } else { colors.secondaryContainer }
    val ink = if (primary) { colors.onPrimaryContainer } else { colors.onSecondaryContainer }
    setTextColor(ink)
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
      val feedback = ColorStateList.valueOf(ColorUtils.setAlphaComponent(ink, 31))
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
