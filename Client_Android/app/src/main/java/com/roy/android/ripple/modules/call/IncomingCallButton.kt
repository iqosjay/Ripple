package com.roy.android.ripple.modules.call

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.animation.DecelerateInterpolator
import android.widget.Button
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.core.graphics.ColorUtils
import com.google.android.material.R as Material
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import kotlin.math.abs

// The lane stays stationary so moving the thumb cannot change the gesture coordinates.
internal class IncomingCallButton(context: Context, attrs: AttributeSet?, defStyleAttr: Int, defStyleRes: Int) :
  LinearLayout(context, attrs, defStyleAttr, defStyleRes) {
  constructor(context: Context, attrs: AttributeSet?, defStyleAttr: Int) : this(context, attrs, defStyleAttr, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val size = 56.dpi
  private val drag = IncomingCallDrag(size.toFloat())
  private val easing = DecelerateInterpolator(2f)
  private val thumb = ImageView(context).apply {
    this.elevation = 3.dpf
    this.scaleType = ImageView.ScaleType.CENTER
  }
  private val arrow = ImageView(context).apply {
    this.setImageResource(R.drawable.ic_call_slide_up)
    this.scaleType = ImageView.ScaleType.CENTER
  }
  private val lane = FrameLayout(context).apply {
    this.clipChildren = false
    this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    this.addView(arrow, FrameLayout.LayoutParams(size, size, Gravity.TOP))
    this.addView(thumb, FrameLayout.LayoutParams(size, size, Gravity.BOTTOM))
  }
  private val caption = TextView(context).apply {
    this.setTextAppearance(Material.style.TextAppearance_Material3_LabelLarge)
    this.setTextColor(context.palette().text)
    this.gravity = Gravity.CENTER
    this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
  }

  init {
    orientation = VERTICAL
    gravity = Gravity.CENTER_HORIZONTAL
    isFocusable = true
    clipChildren = false
    addView(lane, size, 2 * size)
    addView(caption, LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.topMargin = 8.dpi })
  }

  fun bind(@StringRes label: Int, @DrawableRes image: Int, fill: Int, ink: Int) {
    contentDescription = context.getString(label)
    caption.setText(label)
    arrow.setColorFilter(fill)
    lane.background = GradientDrawable().apply {
      this.cornerRadius = 28.dpf
      this.setColor(ColorUtils.setAlphaComponent(fill, 30))
    }
    thumb.let {
      it.setImageResource(image)
      it.setColorFilter(ink)
      it.background = GradientDrawable().apply {
        this.shape = GradientDrawable.OVAL
        this.setColor(fill)
      }
    }
  }

  override fun getAccessibilityClassName(): CharSequence = Button::class.java.name

  // The arrow can guide the gesture without moving the hit target or competing with drag alpha.
  fun hint(pulse: Float) {
    if (!drag.tracking) {
      arrow.translationY = -5.dpf * pulse
      arrow.imageAlpha = 255 - (80f * pulse).toInt()
    }
  }

  // Touch must slide. Keyboard and accessibility activation still use the standard click action.
  override fun performClick(): Boolean {
    if (!isEnabled || !isClickable || drag.tracking) {
      return false
    }
    return super.performClick()
  }

  override fun onTouchEvent(event: MotionEvent): Boolean {
    if (!isEnabled || !isClickable) {
      return false
    }
    when (event.actionMasked) {
      MotionEvent.ACTION_DOWN         -> {
        if (abs(event.x - width / 2f) > size / 2f + 8.dpf || event.y < lane.bottom - size - 8.dpf || event.y > lane.bottom + 8.dpf) {
          return false
        }
        hint(0f)
        drag.begin(event.x, event.y)
        isPressed = true
        arrow.animate().cancel()
        thumb.animate().translationY(0f).scaleX(.94f).scaleY(.94f).setDuration(90L).start()
      }
      MotionEvent.ACTION_MOVE         -> {
        if (!drag.tracking) {
          return true
        }
        val ready = drag.ready
        drag.move(event.x, event.y)
        if (!drag.tracking) {
          reset()
          return true
        }
        if (!ready && drag.ready) {
          performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
        }
        thumb.let {
          it.animate().cancel()
          it.translationY = -size * drag.progress
          it.scaleX = .94f + .06f * drag.progress
          it.scaleY = it.scaleX
        }
        arrow.alpha = (1f - 2f * drag.progress).coerceAtLeast(0f)
      }
      MotionEvent.ACTION_UP           -> {
        val confirm = drag.release(event.x, event.y)
        reset()
        if (confirm) {
          performClick()
        }
      }
      MotionEvent.ACTION_CANCEL,
      MotionEvent.ACTION_POINTER_DOWN -> reset()
    }
    return true
  }

  private fun reset() {
    drag.cancel()
    isPressed = false
    thumb.animate().translationY(0f).scaleX(1f).scaleY(1f).setInterpolator(easing).setDuration(180L).start()
    arrow.animate().alpha(1f).setDuration(180L).start()
  }

  override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
    super.onWindowFocusChanged(hasWindowFocus)
    if (!hasWindowFocus && drag.tracking) {
      reset()
    }
  }

  override fun onDetachedFromWindow() {
    drag.cancel()
    isPressed = false
    thumb.animate().cancel()
    arrow.animate().cancel()
    super.onDetachedFromWindow()
  }
}
