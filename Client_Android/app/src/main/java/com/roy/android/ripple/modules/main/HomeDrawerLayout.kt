package com.roy.android.ripple.modules.main

import android.content.Context
import android.util.AttributeSet
import android.view.MotionEvent
import android.view.ViewConfiguration
import androidx.core.view.GravityCompat
import androidx.drawerlayout.widget.DrawerLayout

internal class HomeDrawerLayout(context: Context, attrs: AttributeSet?, style: Int) : DrawerLayout(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, androidx.drawerlayout.R.attr.drawerLayoutStyle)
  constructor(context: Context) : this(context, null)

  private val slop = ViewConfiguration.get(context).scaledTouchSlop
  private var tracking = false
  private var originX = 0f
  private var originY = 0f
  private var shift = 0f
  private val unlocked get() = LOCK_MODE_UNLOCKED == getDrawerLockMode(GravityCompat.START)
  private val rtl get() = LAYOUT_DIRECTION_RTL == layoutDirection

  override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
    when (event.actionMasked) {
      MotionEvent.ACTION_DOWN -> {
        shift = 0f
        originX = event.x
        originY = event.y
        tracking = unlocked && !isDrawerVisible(GravityCompat.START)
      }
      MotionEvent.ACTION_MOVE -> if (tracking) {
        val dx = if (rtl) { originX - event.x } else { event.x - originX }
        val gesture = HomeGesture.resolve(dx, event.y - originY, slop)
        if (HomeGesture.WAIT != gesture) {
          tracking = false
          if (HomeGesture.DRAWER == gesture && unlocked && !isDrawerVisible(GravityCompat.START)) {
            return startDrag(event)
          }
        }
      }
      else                    -> tracking = false
    }
    return super.onInterceptTouchEvent(event)
  }

  // Start the native edge drag only after direction is known. The list sees real coordinates
  // and receives a normal CANCEL. DrawerLayout still owns velocity, settling and slide events.
  private fun startDrag(event: MotionEvent): Boolean {
    val edge = if (rtl) { width - 1f } else { 1f }
    val down = MotionEvent.obtainNoHistory(event)
    try {
      down.action = MotionEvent.ACTION_DOWN
      down.setLocation(edge, originY)
      super.onInterceptTouchEvent(down)
    } finally {
      down.recycle()
    }
    shift = edge - originX
    val intercepted = translated(event) { super.onInterceptTouchEvent(event) }
    if (!intercepted) {
      shift = 0f
    }
    return intercepted
  }

  override fun onTouchEvent(event: MotionEvent): Boolean {
    val handled = translated(event) { super.onTouchEvent(event) }
    if (MotionEvent.ACTION_UP == event.actionMasked || MotionEvent.ACTION_CANCEL == event.actionMasked) {
      shift = 0f
    }
    return handled
  }

  private inline fun translated(event: MotionEvent, handle: () -> Boolean): Boolean {
    val dx = shift
    if (0f == dx) {
      return handle()
    }
    event.offsetLocation(dx, 0f)
    return try {
      handle()
    } finally {
      event.offsetLocation(-dx, 0f)
    }
  }
}
