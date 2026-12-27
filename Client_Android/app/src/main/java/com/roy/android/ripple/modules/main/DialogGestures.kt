package com.roy.android.ripple.modules.main

import android.graphics.Canvas
import android.graphics.Paint
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.animation.DecelerateInterpolator
import android.widget.FrameLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.graphics.withClip
import androidx.core.view.doOnPreDraw
import androidx.core.view.isVisible
import androidx.recyclerview.widget.ItemTouchHelper
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

internal class DialogGestures(
  body: FrameLayout,
  private val list: RecyclerView,
  private val archived: Boolean,
  private val enabled: () -> Boolean,
  private val row: (Int) -> DialogSummary?
) : RecyclerView.SimpleOnItemTouchListener() {
  var onMove: ((DialogSummary) -> Unit)? = null
  var onReveal: ((Boolean) -> Unit)? = null
  var onButtonVisibility: ((Boolean) -> Unit)? = null

  private val colors = list.context.palette()
  private val slop = ViewConfiguration.get(list.context).scaledTouchSlop
  private val pull = ArchivePull(slop, 1.dpf)
  private val buttonDrag = FloatingButtonDrag(slop)
  private val neutral = colors.containerHigh
  private val settle = DecelerateInterpolator(2f)
  private var startX = 0f
  private var startY = 0f
  private var eligible = false
  private var pulling = false
  private var opening = false
  var canReveal = false
  private val indicator = TextView(list.context).apply {
    this.gravity = Gravity.CENTER
    this.isVisible = false
    this.isClickable = false
  }

  init {
    body.addView(indicator, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, 72.dpi))
    list.addOnItemTouchListener(this)
    ItemTouchHelper(Swipe()).attachToRecyclerView(list)
  }

  override fun onInterceptTouchEvent(rv: RecyclerView, event: MotionEvent): Boolean {
    if (!archived && !opening && enabled() && 1 == event.pointerCount) {
      when (event.actionMasked) {
        MotionEvent.ACTION_DOWN -> buttonDrag.begin()
        MotionEvent.ACTION_MOVE -> buttonDrag.move(event.rawX - startX, event.rawY - startY)?.let { onButtonVisibility?.invoke(it) }
        else                    -> buttonDrag.cancel()
      }
    } else {
      buttonDrag.cancel()
    }
    when (event.actionMasked) {
      MotionEvent.ACTION_DOWN -> {
        startX = event.rawX
        startY = event.rawY
        eligible = null != onReveal && !archived && !opening && enabled() && (canReveal || folderVisible())
      }
      MotionEvent.ACTION_MOVE -> if (eligible) {
        val dy = event.rawY - startY
        val direction = HomeGesture.resolve(event.rawX - startX, dy, slop)
        if (HomeGesture.WAIT == direction) {
          return false
        }
        eligible = false
        if (!enabled() || 1 != event.pointerCount) {
          return false
        }
        if (folderVisible() && HomeGesture.SCROLL == direction && dy < -slop) {
          // Also tuck the folder away on a short list that cannot scroll on its own.
          onReveal?.invoke(false)
        } else if (HomeGesture.PULL == direction && canReveal && !rv.canScrollVertically(-1)) {
          rv.animate().cancel()
          indicator.animate().cancel()
          indicator.alpha = 1f
          indicator.isVisible = true
          pulling = true
          prompt(false)
          drag(dy)
          return true
        }
      }
      else                    -> eligible = false
    }
    return false
  }

  private fun folderVisible() = 0 == row(0)?.key

  private fun prompt(ready: Boolean) {
    indicator.run {
      setBackgroundColor(if (ready) { colors.action } else { neutral })
      setTextColor(if (ready) { colors.onAction } else { colors.text })
      setText(if (ready) { R.string.dialogs_release } else { R.string.dialogs_pull })
    }
  }

  private fun drag(dy: Float) {
    val wasReady = pull.ready
    pull.drag(dy)
    list.translationY = pull.offset
    indicator.translationY = pull.offset - pull.height
    indicator.alpha = (.45f + .55f * pull.progress)
    if (wasReady != pull.ready) {
      prompt(pull.ready)
      if (pull.ready) {
        list.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
      }
    }
  }

  override fun onTouchEvent(rv: RecyclerView, event: MotionEvent) {
    if (!pulling) {
      return
    }
    when (event.actionMasked) {
      MotionEvent.ACTION_MOVE -> drag(event.rawY - startY)
      MotionEvent.ACTION_UP   -> {
        // Local y changes with the translated list. Only raw coordinates track the finger.
        drag(event.rawY - startY)
        finishPull(enabled() && canReveal)
      }
      else                    -> finishPull(false)
    }
  }

  private fun finishPull(allowed: Boolean) {
    pulling = false
    opening = pull.release(allowed)
    if (opening) {
      onReveal?.invoke(true)
      return
    }
    list.animate().translationY(0f).setInterpolator(settle).setDuration(180L).start()
    indicator.animate().translationY(-pull.height).setInterpolator(settle).setDuration(180L)
      .withEndAction { indicator.isVisible = false }.start()
  }

  fun committed() {
    if (!opening) {
      return
    }
    opening = false
    if (!folderVisible()) {
      finishPull(false)
      return
    }
    // Exchange the drag offset for a real row in one layout, without moving the other rows twice.
    val animator = list.itemAnimator
    list.itemAnimator = null
    list.scrollToPosition(0)
    val offset = list.translationY
    list.translationY = 0f
    list.doOnPreDraw {
      list.itemAnimator = animator
      val height = list.layoutManager?.findViewByPosition(0)?.height ?: 0
      if (!pulling && 0 < height && folderVisible()) {
        list.translationY = offset - height
        list.animate().translationY(0f).setInterpolator(settle).setDuration(130L).start()
        indicator.animate().alpha(0f).translationY(0f).setDuration(130L)
          .withEndAction { indicator.isVisible = false }.start()
      } else if (!pulling) {
        indicator.isVisible = false
      }
    }
  }

  fun reset() {
    buttonDrag.cancel()
    eligible = false
    pulling = false
    opening = false
    pull.release(false)
    list.animate().cancel()
    list.translationY = 0f
    indicator.animate().cancel()
    indicator.isVisible = false
  }

  private inner class Swipe : ItemTouchHelper.SimpleCallback(0, ItemTouchHelper.LEFT) {
    private val text = list.context.getString(if (archived) { R.string.dialogs_unarchive } else { R.string.dialogs_archive })
    private val icon = checkNotNull(AppCompatResources.getDrawable(list.context, if (archived) { R.drawable.ic_dialog_unarchive } else { R.drawable.ic_dialog_archive })).mutate()
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
      this.color = colors.onAction
      this.textSize = 12.dpf
      this.textAlign = Paint.Align.CENTER
    }

    override fun getSwipeDirs(rv: RecyclerView, holder: RecyclerView.ViewHolder): Int {
      val item = row(holder.bindingAdapterPosition)
      return if (null != onMove && enabled() && null != item && 0 != item.key) { ItemTouchHelper.LEFT } else { 0 }
    }

    override fun getSwipeThreshold(holder: RecyclerView.ViewHolder) = .35f

    override fun onMove(rv: RecyclerView, holder: RecyclerView.ViewHolder, target: RecyclerView.ViewHolder) = false

    override fun onSwiped(holder: RecyclerView.ViewHolder, direction: Int) {
      row(holder.bindingAdapterPosition)?.let { onMove?.invoke(it) }
    }

    override fun onChildDraw(canvas: Canvas, rv: RecyclerView, holder: RecyclerView.ViewHolder, dX: Float, dY: Float, state: Int, active: Boolean) {
      if (0f > dX) {
        val view = holder.itemView
        val x = view.right - maxOf(40.dpf, paint.measureText(text) * .5f + 8.dpf)
        val y = (view.top + view.bottom) / 2
        canvas.withClip(view.right + dX, view.top.toFloat(), view.right.toFloat(), view.bottom.toFloat()) {
          val ready = -dX >= .35f * rv.width
          drawColor(if (ready) { colors.action } else { colors.secondaryContainer })
          paint.color = if (ready) { colors.onAction } else { colors.onSecondaryContainer }
          icon.setTint(paint.color)
          icon.setBounds(x.toInt() - 12.dpi, y - 22.dpi, x.toInt() + 12.dpi, y + 2.dpi)
          icon.draw(this)
          drawText(text, x, y + 18.dpf, paint)
        }
      }
      super.onChildDraw(canvas, rv, holder, dX, dY, state, active)
    }
  }
}
