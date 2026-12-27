package com.roy.android.ripple.modules.main

import android.animation.ValueAnimator
import android.graphics.Rect
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import androidx.core.animation.doOnEnd
import androidx.core.graphics.drawable.toDrawable
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.view.updatePadding
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import kotlin.math.roundToInt

internal class FloatingMenu(
  private val stage: FrameLayout,
  private val body: FrameLayout,
  private val list: RecyclerView
) {
  var onChanged: (() -> Unit)? = null
  var onContact: (() -> Unit)? = null
  var onGroup: (() -> Unit)? = null
  var onScan: (() -> Unit)? = null

  private val context = body.context
  private val scrim = context.palette().surface.toDrawable()
  private val layer = FrameLayout(context).apply {
    this.clipToPadding = false
    this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    this.setOnClickListener { collapse() }
    this.isClickable = false
    this.isFocusable = false
  }
  private val controls = FloatingMenuButtons(context) { toggle(!expanded) }
  private val scanner = controls.action(R.drawable.ic_qr_scan, R.string.qr_scan) { onScan?.let(::choose) }
  private val contacts = controls.action(R.drawable.ic_contacts, R.string.chat_contacts) { onContact?.let(::choose) }
  private val groups = controls.action(R.drawable.ic_group_people, R.string.menu_group_chat) { onGroup?.let(::choose) }
  private val actions = ScrollView(context).apply {
    this.isVerticalScrollBarEnabled = false
    this.overScrollMode = View.OVER_SCROLL_NEVER
    this.isFocusable = false
    this.addView(LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.END
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      this.setOnClickListener { collapse() }
      this.isFocusable = false
      this.addView(scanner, WRAP_CONTENT, WRAP_CONTENT)
      for (action in listOf(contacts, groups)) {
        this.addView(action, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.topMargin = 4.dpi })
      }
    }, WRAP_CONTENT, WRAP_CONTENT)
  }

  private var animator: ValueAnimator? = null
  private var pose = FloatingMenuMotion()
  private var expanded = false
  private var buttonVisible = true
  private val buttonEasing = FastOutSlowInInterpolator()
  val showing get() = layer.parent === stage

  init {
    val edge = Gravity.BOTTOM or Gravity.END
    val size = 56.dpi
    val margin = 16.dpi
    list.updatePadding(bottom = size + 2 * margin)
    layer.run {
      addView(actions, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, edge).apply {
        this.marginEnd = margin
        this.marginStart = margin
        this.topMargin = 8.dpi
        this.bottomMargin = size + margin + 8.dpi
      })
      addView(controls.main, FrameLayout.LayoutParams(size, size, edge).apply {
        this.marginEnd = margin
        this.bottomMargin = margin
      })
    }
    body.addView(layer, MATCH_PARENT, MATCH_PARENT)
    body.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
      if (showing) {
        anchor()
      }
    }
    controls.main.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> render(pose) }
    reset()
  }

  // Lift the live controls above the shared app bar. On tablets their anchor is still the list pane.
  private fun anchor() {
    val bounds = Rect()
    body.getDrawingRect(bounds)
    stage.offsetDescendantRectToMyCoords(body, bounds)
    val bars = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
    val top = ViewCompat.getRootWindowInsets(stage)?.getInsets(bars)?.top ?: bounds.top
    layer.setPadding(bounds.left, top, stage.width - bounds.right, stage.height - bounds.bottom)
  }

  private fun choose(action: () -> Unit) {
    if (expanded) {
      reset()
      action()
    }
  }

  fun setAvailable(available: Boolean) {
    if (!available && (showing || layer.isVisible)) {
      reset()
    }
    layer.isVisible = available
  }

  fun showButton(visible: Boolean) {
    if (showing || !layer.isVisible || buttonVisible == visible) {
      return
    }
    buttonVisible = visible
    controls.main.run {
      animate().cancel()
      visibility = View.VISIBLE
      isClickable = visible
      isFocusable = visible
      val scale = if (visible) { 1f } else { 0f }
      animate().alpha(scale).scaleX(scale).scaleY(scale)
        .setInterpolator(buttonEasing)
        .setDuration(if (visible) { 200L } else { 160L })
        .withEndAction {
          if (!buttonVisible) {
            visibility = View.INVISIBLE
          }
        }.start()
    }
  }

  private fun restoreButton() {
    buttonVisible = true
    controls.main.run {
      animate().cancel()
      visibility = View.VISIBLE
      isClickable = true
      isFocusable = true
      alpha = 1f
      scaleX = 1f
      scaleY = 1f
    }
  }

  fun collapse(): Boolean {
    if (!showing) {
      return false
    }
    if (expanded) {
      toggle(false)
    }
    return true
  }

  private fun toggle(open: Boolean) {
    stopMotion()
    restoreButton()
    expanded = open
    if (!showing) {
      list.stopScroll()
      anchor()
      body.removeView(layer)
      layer.run {
        background = scrim
        isClickable = true
      }
      stage.addView(layer, MATCH_PARENT, MATCH_PARENT)
      onChanged?.invoke()
      if (!layer.isInTouchMode) {
        controls.main.requestFocus()
      }
    }
    controls.main.contentDescription = context.getString(if (open) { R.string.menu_close } else { R.string.chat_new })
    actions.visibility = View.VISIBLE
    actions.importantForAccessibility = if (open) {
      View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    } else {
      View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }
    val start = pose
    val motion = ValueAnimator.ofFloat(0f, 1f)
    animator = motion
    motion.run {
      duration = FloatingMenuMotion.duration(open)
      interpolator = LinearInterpolator()
      addUpdateListener { render(start.towards(open, it.animatedFraction)) }
      doOnEnd {
        if (animator === motion) {
          animator = null
          if (!open) {
            reset()
          }
        }
      }
      start()
    }
  }

  private fun render(frame: FloatingMenuMotion) {
    pose = frame
    scrim.alpha = (242 * frame.scrim).roundToInt()
    controls.morph(frame.button)
    controls.reveal(scanner, frame.scan)
    controls.reveal(contacts, frame.contacts)
    controls.reveal(groups, frame.group)
  }

  private fun stopMotion() {
    val previous = animator
    animator = null
    previous?.cancel()
  }

  fun reset() {
    stopMotion()
    restoreButton()
    expanded = false
    render(FloatingMenuMotion())
    controls.main.contentDescription = context.getString(R.string.chat_new)
    actions.visibility = View.INVISIBLE
    actions.scrollTo(0, 0)
    if (showing) {
      stage.removeView(layer)
      layer.run {
        background = null
        isClickable = false
        setPadding(0, 0, 0, 0)
      }
      body.addView(layer, MATCH_PARENT, MATCH_PARENT)
      onChanged?.invoke()
      if (!layer.isInTouchMode) {
        controls.main.requestFocus()
      }
    }
  }
}
