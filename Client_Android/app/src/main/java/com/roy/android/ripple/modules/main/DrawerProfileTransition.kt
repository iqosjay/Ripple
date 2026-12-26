package com.roy.android.ripple.modules.main

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.drawable.BitmapDrawable
import android.view.View
import androidx.core.view.OneShotPreDrawListener
import androidx.core.view.doOnPreDraw
import androidx.core.view.isInvisible
import androidx.drawerlayout.widget.DrawerLayout
import androidx.interpolator.view.animation.LinearOutSlowInInterpolator
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.ProfileAvatar
import kotlin.math.abs
import kotlin.math.roundToInt

// The drawer clips its content and draws a scrim above it. Keep the moving avatar above both.
internal class DrawerProfileTransition(
  private val root: DrawerLayout,
  private val panel: View,
  private val menu: RecyclerView
) : DrawerLayout.SimpleDrawerListener() {
  private var layout: OneShotPreDrawListener? = null
  private var header: AvatarView? = null
  private var target: ProfileAvatar? = null
  private var overlay: BitmapDrawable? = null
  private val drawerBounds = RectF()
  private val profileBounds = RectF()

  init {
    root.addDrawerListener(this)
  }

  fun start(profile: ProfileAvatar) {
    layout = root.doOnPreDraw {
      layout = null
      val holder = menu.findViewHolderForAdapterPosition(DrawerEntry.HEADER.ordinal) as? MainDrawerAdapter.Holder
      val avatar = holder?.avatar ?: return@doOnPreDraw
      val image = profile.image
      if (avatar.transitionName != image.transitionName || 0 >= avatar.width || 0 >= image.width || 0 >= image.height || 0 >= panel.width) {
        return@doOnPreDraw
      }
      val bounds = profile.bounds() ?: return@doOnPreDraw
      val visible = Rect()
      avatar.getDrawingRect(visible)
      menu.offsetDescendantRectToMyCoords(avatar, visible)
      if (0 > visible.top || menu.height < visible.bottom) {
        return@doOnPreDraw
      }

      // The drawer may have started closing before the profile's first draw.
      val openLeft = if (View.LAYOUT_DIRECTION_RTL == root.layoutDirection) { root.width - panel.width } else { 0 }
      val displacement = openLeft - panel.left
      val offset = 1f - abs(displacement).toFloat() / panel.width
      if (0f >= offset) {
        return@doOnPreDraw
      }
      val origin = IntArray(2)
      root.getLocationInWindow(origin)
      profileBounds.set(bounds)
      profileBounds.offset(-origin[0].toFloat(), -origin[1].toFloat())
      avatar.getDrawingRect(visible)
      root.offsetDescendantRectToMyCoords(avatar, visible)
      drawerBounds.set(visible)
      drawerBounds.offset(displacement.toFloat(), 0f)

      val bitmap = try {
        Bitmap.createBitmap(image.width, image.height, Bitmap.Config.ARGB_8888).also { image.draw(Canvas(it)) }
      } catch (x: Throwable) {
        if (x !is IllegalArgumentException && x !is OutOfMemoryError) {
          throw x
        }
        return@doOnPreDraw
      }
      val moving = BitmapDrawable(root.resources, bitmap).apply { this.isFilterBitmap = true }
      overlay = moving
      header = avatar
      target = profile
      profile.camera?.isInvisible = true
      avatar.alpha = 0f
      image.alpha = 0f
      position(offset)
      root.overlay.add(moving)
    }
  }

  override fun onDrawerSlide(drawerView: View, slideOffset: Float) {
    if (panel === drawerView) {
      position(slideOffset)
    }
  }

  private fun position(offset: Float) {
    val moving = overlay ?: return
    fun interpolate(from: Float, to: Float) = (from + (to - from) * offset).roundToInt()
    moving.setBounds(
      interpolate(profileBounds.left, drawerBounds.left),
      interpolate(profileBounds.top, drawerBounds.top),
      interpolate(profileBounds.right, drawerBounds.right),
      interpolate(profileBounds.bottom, drawerBounds.bottom)
    )
  }

  override fun onDrawerStateChanged(newState: Int) {
    if (DrawerLayout.STATE_IDLE == newState) {
      finish(arrived = !root.isDrawerVisible(panel))
    }
  }

  fun finish(arrived: Boolean = false) {
    layout?.removeListener()
    layout = null
    overlay?.let { root.overlay.remove(it) }
    overlay = null
    header?.alpha = 1f
    header = null
    val profile = target ?: return
    target = null
    profile.image.alpha = 1f
    val camera = profile.camera ?: return
    // A stopped profile has already restored its badge and must not start a new animation.
    if (!camera.isInvisible) {
      return
    }
    camera.isInvisible = false
    if (arrived && camera.isAttachedToWindow) {
      camera.run {
        scaleX = 0f
        scaleY = 0f
        animate().scaleX(1f).scaleY(1f).setDuration(160L).setInterpolator(LinearOutSlowInInterpolator()).start()
      }
    }
  }
}
