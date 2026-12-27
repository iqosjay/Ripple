// Adapted from iqosjay/Reader (0bd63052), modules/theme/ThemeReveal.kt.
package com.roy.android.ripple.modules.main

import android.animation.ValueAnimator
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Shader
import android.graphics.drawable.ShapeDrawable
import android.graphics.drawable.shapes.Shape
import android.view.View
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import androidx.core.animation.doOnEnd
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withSave
import androidx.core.graphics.withScale
import androidx.core.view.OneShotPreDrawListener
import androidx.core.view.doOnPreDraw
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.roy.android.ripple.modules.theme.DayNightDrawable
import com.roy.android.ripple.modules.theme.ModeButtons
import com.roy.android.ripple.modules.theme.palette
import kotlin.math.hypot
import kotlin.math.max

private const val EXPAND_MS = 420L
private const val LEAD_MS = 56L
private const val MORPH_MS = 240f

// Reveal the already mounted destination. No window or view swap occurs on the last frame.
internal class ThemeReveal(private val stage: FrameLayout) {
  private var overlay: ShapeDrawable? = null
  private var animation: ValueAnimator? = null
  private var pending: OneShotPreDrawListener? = null

  fun start(source: View, applyTheme: () -> Unit) {
    cancel()
    val width = stage.width
    val height = stage.height
    if (!stage.isHardwareAccelerated || 0 >= width || 0 >= height) {
      applyTheme()
      return
    }
    val origin = IntArray(2)
    val offset = IntArray(2)
    source.getLocationInWindow(origin)
    stage.getLocationInWindow(offset)
    val x = (origin[0] - offset[0] + source.width / 2f).coerceIn(0f, width.toFloat())
    val y = (origin[1] - offset[1] + source.height / 2f).coerceIn(0f, height.toFloat())
    val previous = source.context.palette()
    val buttonId = source.id
    val icon = (source as? ImageView)?.drawable as? DayNightDrawable
    val outgoing = icon?.let {
      DayNightDrawable(previous.dark).apply {
        this.colorFilter = it.colorFilter
        val left = x.toInt() - intrinsicWidth / 2
        val top = y.toInt() - intrinsicHeight / 2
        this.setBounds(left, top, left + intrinsicWidth, top + intrinsicHeight)
      }
    }
    val modes = source.parent as? ModeButtons
    val checks: ModeButtons.Checks?
    val snapshot = try {
      // Keep the button background in the snapshot, but draw the changing crescent separately.
      val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
      val alpha = icon?.alpha
      try {
        icon?.alpha = 0
        val canvas = Canvas(bitmap)
        checks = if (null == modes) {
          stage.draw(canvas)
          null
        } else {
          modes.capture(stage) { stage.draw(canvas) }
        }
      } finally {
        if (null != alpha) {
          icon.alpha = alpha
        }
      }
      bitmap
    } catch (x: Throwable) {
      // A hardware-only bitmap or memory pressure should never prevent changing themes.
      if (x !is IllegalArgumentException && x !is OutOfMemoryError) {
        throw x
      }
      applyTheme()
      return
    }
    applyTheme()
    val colors = stage.getChildAt(0).context.palette()
    val frame = OutgoingFrame(snapshot, x, y, colors.action, previous.dark && !colors.dark).also {
      it.outgoing = outgoing
      it.checks = checks
    }
    val cover = ShapeDrawable(frame).apply {
      this.setBounds(0, 0, width, height)
    }
    stage.overlay.add(cover)
    overlay = cover
    pending = stage.doOnPreDraw {
      pending = null
      checks?.attach(stage)
      if (null != outgoing) {
        frame.let {
          it.incoming = stage.findViewById<ImageView>(buttonId)?.drawable as? DayNightDrawable
          it.advance(0f)
        }
      }
      val motion = ValueAnimator.ofFloat(0f, (EXPAND_MS + LEAD_MS).toFloat())
      animation = motion
      motion.run {
        duration = EXPAND_MS + LEAD_MS
        interpolator = LinearInterpolator()
        addUpdateListener {
          frame.advance(it.animatedValue as Float)
          cover.invalidateSelf()
        }
        doOnEnd {
          if (motion === animation) {
            animation = null
            pending = stage.doOnPreDraw { this@ThemeReveal.cancel() }
            stage.invalidate()
          }
        }
        start()
      }
    }
  }

  fun cancel() {
    pending?.removeListener()
    pending = null
    val running = animation
    animation = null
    running?.cancel()
    (overlay?.shape as? OutgoingFrame)?.advance((EXPAND_MS + LEAD_MS).toFloat())
    overlay?.let { stage.overlay.remove(it) }
    overlay = null
  }
}

private class OutgoingFrame(
  private val snapshot: Bitmap,
  private val x: Float,
  private val y: Float,
  color: Int,
  private val retract: Boolean
) : Shape() {
  private var elapsed = 0f
  var checks: ModeButtons.Checks? = null
  var outgoing: DayNightDrawable? = null
  var incoming: DayNightDrawable? = null
  private val easing = FastOutSlowInInterpolator()
  private val cutout = Path()
  private val radius = hypot(max(x, snapshot.width - x), max(y, snapshot.height - y)) + 1f
  private val tint = ColorUtils.setAlphaComponent(color, 51)
  private val gradient = RadialGradient(
    x, y, radius, intArrayOf(tint, tint, ColorUtils.setAlphaComponent(color, 0)),
    floatArrayOf(0f, .78f, 1f), Shader.TileMode.CLAMP
  )

  fun advance(time: Float) {
    elapsed = time
    // The two copies meet at the moving clip. Reader reverses the easing as well as the shape.
    val progress = (time / MORPH_MS).coerceIn(0f, 1f)
    val sun = easing.getInterpolation(if (retract) { 1f - progress } else { progress })
    outgoing?.sunFraction = sun
    incoming?.sunFraction = sun
  }

  override fun draw(canvas: Canvas, paint: Paint) {
    // The dark layer always occupies the circle. On return, play the two edges backwards.
    val time = if (retract) { EXPAND_MS + LEAD_MS - elapsed } else { elapsed }
    val outer = easing.getInterpolation((time / EXPAND_MS).coerceIn(0f, 1f))
    val inner = easing.getInterpolation(((time - LEAD_MS) / EXPAND_MS).coerceIn(0f, 1f))
    if ((!retract && 1f <= inner) || (retract && 0f >= outer)) {
      return
    }
    cutout.run {
      rewind()
      fillType = Path.FillType.EVEN_ODD
      if (!retract) {
        addRect(0f, 0f, width, height, Path.Direction.CW)
      }
      addCircle(x, y, radius * inner, Path.Direction.CW)
    }
    canvas.withSave {
      clipPath(cutout)
      drawBitmap(snapshot, 0f, 0f, null)
      checks?.draw(this)
      outgoing?.draw(this)
    }
    if (outer > inner) {
      val thickness = radius * (1f - inner / outer)
      paint.let {
        it.shader = gradient
        it.style = Paint.Style.STROKE
        it.strokeWidth = thickness
      }
      canvas.withScale(outer, outer, x, y) {
        drawCircle(x, y, radius - thickness / 2f, paint)
      }
    }
  }
}
