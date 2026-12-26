package com.roy.android.ripple.modules.main

import android.animation.PropertyValuesHolder
import android.animation.ValueAnimator
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.animation.doOnEnd
import androidx.core.view.isVisible
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.floatingactionbutton.FloatingActionButton
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import kotlin.math.abs

// Adapted from iqosjay/Reader (0bd63052), modules/main/FloatingMenu.kt.


internal class FloatingMenu(
  root: FrameLayout,
  private val list: RecyclerView,
  private val changed: () -> Unit,
  contact: () -> Unit,
  group: () -> Unit,
  scan: () -> Unit
) {
  private val context = root.context
  private val colors = context.palette()
  private val scrim = View(context).apply {
    this.setBackgroundColor(0x99000000.toInt())
    this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    this.setOnClickListener { collapse() }
  }
  private val actions = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.gravity = Gravity.BOTTOM or Gravity.END
    // The travel path under the FAB must stay inside this container during hardware clipping.
    this.setPaddingRelative(0, 0, 0, 78.dpi)
    this.clipChildren = false
    this.clipToPadding = false
    this.addView(button(R.drawable.ic_qr_scan, R.string.qr_scan, scan), 88.dpi, WRAP_CONTENT)
    this.addView(button(R.drawable.ic_contacts, R.string.chat_contacts, contact), 88.dpi, WRAP_CONTENT)
    this.addView(button(R.drawable.ic_group_people, R.string.menu_group_chat, group), 88.dpi, WRAP_CONTENT)
  }
  private val fab = FloatingActionButton(context).apply {
    this.customSize = 56.dpi
    this.backgroundTintList = ColorStateList.valueOf(colors.primaryContainer)
    this.imageTintList = ColorStateList.valueOf(colors.onPrimaryContainer)
    this.setImageResource(R.drawable.ic_theme_add)
    this.setOnClickListener { toggle(!expanded) }
  }
  private var motion: ValueAnimator? = null
  private var fraction = 0f
  var expanded = false
    private set

  init {
    root.run {
      addView(scrim, MATCH_PARENT, MATCH_PARENT)
      addView(actions, MATCH_PARENT, MATCH_PARENT)
      addView(fab, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.END).apply {
        this.marginEnd = 16.dpi
        this.bottomMargin = 16.dpi
      })
    }
    root.addOnLayoutChangeListener { _, left, top, right, bottom, _, _, _, _ ->
      val horizontal = 344.dpi > bottom - top && 288.dpi <= right - left
      val direction = if (horizontal) { LinearLayout.HORIZONTAL } else { LinearLayout.VERTICAL }
      if (actions.orientation != direction) {
        actions.orientation = direction
      }
    }
    actions.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
      if (expanded) {
        position(fraction, actions.getChildAt(0).scaleX)
      }
    }
    reset()
  }

  private fun button(icon: Int, label: Int, execute: () -> Unit) = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.gravity = Gravity.CENTER
    this.setPadding(0, 6.dpi, 0, 6.dpi)
    this.isFocusable = true
    this.contentDescription = context.getString(label)
    this.setOnClickListener {
      if (expanded) {
        reset()
        execute()
      }
    }
    val image = ImageView(context).apply {
      this.isDuplicateParentStateEnabled = true
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      this.scaleType = ImageView.ScaleType.CENTER
      this.setImageResource(icon)
      this.setColorFilter(colors.onSecondaryContainer)
      val disc = GradientDrawable().apply {
        this.cornerRadius = 12.dpf
        this.setColor(this@FloatingMenu.colors.secondaryContainer)
      }
      this.background = RippleDrawable(ColorStateList.valueOf(0x44FFFFFF), disc, null)
    }
    val caption = TextView(context).apply {
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      this.gravity = Gravity.CENTER
      this.includeFontPadding = false
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelMedium)
      this.setTextColor(Color.WHITE)
      this.setText(label)
    }
    this.addView(image, 48.dpi, 48.dpi)
    this.addView(caption, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.topMargin = 4.dpi })
  }

  fun setAvailable(available: Boolean) {
    if (!available && (expanded || null != motion)) {
      reset()
    }
    fab.isVisible = available
  }

  fun collapse(): Boolean {
    if (!expanded) {
      return false
    }
    toggle(false)
    return true
  }

  private fun toggle(open: Boolean) {
    cancelMotion()
    list.stopScroll()
    expanded = open
    changed()
    fab.contentDescription = context.getString(if (open) { R.string.menu_close } else { R.string.chat_new })
    scrim.isVisible = true
    val scale = actions.getChildAt(0).scaleX
    position(fraction, scale)
    actions.isVisible = true
    actions.importantForAccessibility = if (open) {
      View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    } else {
      View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }
    list.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    val target = if (open) { 1f } else { 0f }
    val sizes = if (open) {
      PropertyValuesHolder.ofFloat("scale", scale, 1.2f, 1f)
    } else {
      PropertyValuesHolder.ofFloat("scale", scale, 0f)
    }
    val animator = ValueAnimator.ofPropertyValuesHolder(PropertyValuesHolder.ofFloat("progress", fraction, target), sizes)
    motion = animator
    animator.run {
      duration = (240 * abs(target - fraction)).toLong()
      interpolator = FastOutSlowInInterpolator()
      addUpdateListener {
        position(it.getAnimatedValue("progress") as Float, it.getAnimatedValue("scale") as Float)
      }
      doOnEnd {
        if (motion === animator) {
          motion = null
          if (!open) {
            reset()
          }
        }
      }
      start()
    }
  }

  private fun position(progress: Float, scale: Float) {
    fraction = progress
    fab.rotation = 135f * progress
    scrim.alpha = progress
    val centerX = fab.left + fab.width / 2f - actions.left
    val centerY = fab.top + fab.height / 2f - actions.top
    val horizontal = LinearLayout.HORIZONTAL == actions.orientation
    for (index in 0 until actions.childCount) {
      actions.getChildAt(index).let {
        val offset = centerX - it.left - it.width / 2f
        it.translationX = if (horizontal) { offset * (1f - progress) } else { offset }
        it.translationY = (centerY - it.top - it.height / 2f) * (1f - progress)
        it.scaleX = scale
        it.scaleY = scale
        it.alpha = progress
      }
    }
  }

  private fun cancelMotion() {
    val previous = motion
    motion = null
    previous?.cancel()
  }

  fun reset() {
    cancelMotion()
    val notify = expanded
    expanded = false
    position(0f, 0f)
    fab.contentDescription = context.getString(R.string.chat_new)
    actions.visibility = View.INVISIBLE
    scrim.isVisible = false
    list.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    if (notify) {
      changed()
    }
  }
}
