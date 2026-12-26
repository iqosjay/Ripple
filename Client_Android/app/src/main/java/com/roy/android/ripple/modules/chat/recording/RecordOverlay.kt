package com.roy.android.ripple.modules.chat.recording

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.os.Build
import android.os.SystemClock
import android.util.AttributeSet
import android.util.TypedValue
import android.view.View
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withRotation
import androidx.core.graphics.withSave
import androidx.core.graphics.withTranslation
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.random.Random

internal class RecordOverlay(context: Context, attrs: AttributeSet?, style: Int, res: Int) : View(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private companion object {
    const val DISCARD_MS = 850L
    const val DOT_X = 28f
    const val TIMER_X = 47f
    const val RED = 0xFFE54C48.toInt()
  }

  private val density = resources.displayMetrics.density
  private val colors = context.palette()
  private val accent = if (3.0 <= ColorUtils.calculateContrast(Color.WHITE, colors.action)) {
    colors.action
  } else {
    ColorUtils.blendARGB(colors.action, Color.BLACK, 0.45f)
  }
  private val microphone = icon(R.drawable.ic_chat_mic)
  private val camera = icon(R.drawable.ic_chat_video)
  private val hint = context.getString(R.string.voice_slide)
  private val brush = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.strokeCap = Paint.Cap.ROUND
    this.strokeJoin = Paint.Join.ROUND
  }
  private val timer = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    this.fontFeatureSettings = "tnum"
    this.textSize = this@RecordOverlay.textSize(15f)
    this.color = colors.text
  }
  private val label = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.textSize = this@RecordOverlay.textSize(16f)
    this.color = colors.muted
  }
  private val widthHint = label.measureText(hint) + 14f
  private val widthTime = timer.measureText("0:00,0")
  private val dust = Dust()
  private var video = false
  private var motion = true
  private var shown = 0L
  private var started = 0L
  private var discarded = -1L
  private var lastFrame = 0L
  private var lastTick = -1L
  private var time = ""
  private var slide = 0f
  private var lift = 0f
  private var level = 0f
  private var target = 0f
  private val holding get() = VISIBLE == visibility && 0L > discarded

  init {
    // The composer keeps the original pointer stream throughout the gesture.
    isClickable = false
    isFocusable = false
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    visibility = INVISIBLE
  }

  private fun icon(id: Int) = requireNotNull(AppCompatResources.getDrawable(context, id)).mutate().apply {
    this.setTint(Color.WHITE)
    this.setBounds(-13, -13, 13, 13)
  }

  private fun textSize(sp: Float): Float {
    val pixels = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, sp, resources.displayMetrics)
    return (pixels / density).coerceIn(12f, 21f)
  }

  fun begin(video: Boolean) {
    this.video = video
    motion = Build.VERSION_CODES.O > Build.VERSION.SDK_INT || ValueAnimator.areAnimatorsEnabled()
    shown = SystemClock.elapsedRealtime()
    started = 0L
    lastFrame = shown
    lastTick = -1L
    discarded = -1L
    slide = 0f
    lift = 0f
    level = 0f
    target = 0f
    visibility = VISIBLE
    invalidate()
  }

  fun recordingStarted(time: Long) {
    // Camera startup can outlast a short press. Count only time the recorder actually ran.
    started = time
    invalidate()
  }

  fun drag(left: Float, up: Float) {
    if (holding) {
      slide = left.coerceIn(0f, 1f)
      lift = up.coerceIn(0f, 1f)
      invalidate()
    }
  }

  fun amplitude(value: Float) {
    if (holding && value.isFinite()) {
      target = value.coerceIn(0f, 1f)
    }
  }

  fun discard() {
    if (!holding) {
      return
    }
    if (!motion || !isShown) {
      reset()
      return
    }
    discarded = SystemClock.elapsedRealtime()
    invalidate()
  }

  fun reset() {
    visibility = INVISIBLE
    discarded = -1L
  }

  override fun onDetachedFromWindow() {
    reset()
    super.onDetachedFromWindow()
  }

  override fun onDraw(canvas: Canvas) {
    val now = SystemClock.elapsedRealtime()
    val cancelling = 0L <= discarded
    if (cancelling && DISCARD_MS <= now - discarded) {
      reset()
      return
    }
    val frame = if (cancelling) { discarded } else { now }
    val elapsed = frame - shown
    val recorded = if (0L == started) { 0L } else { frame - started }
    val exit = if (cancelling) { (now - discarded).toFloat() / DISCARD_MS } else { 0f }
    val enter = if (motion) { (elapsed / 180f).coerceAtMost(1f) } else { 1f }
    val pulse = if (motion) { (0.5 + 0.5 * cos(elapsed * PI / 490)).toFloat() } else { 1f }
    val damping = if (target > level) { 60f } else { 180f }
    level += (target - level) * ((now - lastFrame) / damping).coerceAtMost(1f)
    lastFrame = now
    val w = width / density
    val center = w - 34f
    val x = center + (0.6f * w - center) * slide
    val y = -58f * lift
    val radius = (29f - 6f * slide) * (1f - 0.52f * (1f - enter) * (1f - enter))
    // Match the 48 dp touch target and the composer's bottom padding.
    val baseline = height - 32f * density
    canvas.withSave {
      translate(0f, baseline)
      scale(this@RecordOverlay.density, this@RecordOverlay.density)
      drawBar(this, w, recorded / 100, pulse, exit)
      if (cancelling) {
        dust.draw(this, brush, accent, x, y, radius, exit)
        drawTrash(this, exit)
      } else {
        drawLock(this, center, pulse, enter)
        drawButton(this, x, y, radius, pulse)
      }
    }
    // No animator or posted listener retains a detached chat activity.
    if (motion) {
      postInvalidateOnAnimation()
    } else {
      postInvalidateDelayed(100L - elapsed % 100L)
    }
  }

  private fun fill(tint: Int, opacity: Float = 1f) = brush.apply {
    this.style = Paint.Style.FILL
    this.color = tint
    this.alpha = (255f * opacity.coerceIn(0f, 1f)).roundToInt()
  }

  private fun stroke(tint: Int, size: Float, opacity: Float) = fill(tint, opacity).apply {
    this.style = Paint.Style.STROKE
    this.strokeWidth = size
  }

  private fun drawBar(canvas: Canvas, w: Float, tick: Long, pulse: Float, exit: Float) {
    val cover = ((1f - exit) / 0.18f).coerceAtMost(1f)
    val alpha = (1f - exit * 8f).coerceAtLeast(0f)
    canvas.drawRoundRect(9f, -24f, w - 9f, 26f, 14f, 14f, fill(Color.BLACK, 0.07f * cover))
    canvas.drawRoundRect(10f, -24f, w - 10f, 24f, 13f, 13f, fill(colors.surface, cover))
    canvas.drawRoundRect(10f, -24f, w - 10f, 24f, 13f, 13f, stroke(colors.text, 0.75f, 0.08f * cover))
    if (0f >= alpha) {
      return
    }
    canvas.drawCircle(DOT_X, 0f, 5f + 4f * pulse, fill(RED, 0.2f * pulse * alpha))
    canvas.drawCircle(DOT_X, 0f, 4.7f, fill(RED, (0.45f + 0.55f * pulse) * alpha))
    if (lastTick != tick) {
      lastTick = tick
      time = "${tick / 600}:${tick / 100 % 6}${tick / 10 % 10},${tick % 10}"
    }
    timer.alpha = (255 * alpha).roundToInt()
    canvas.drawText(time, TIMER_X, -(timer.ascent() + timer.descent()) / 2, timer)
    val start = TIMER_X + widthTime + 10f
    val end = w - 84f
    val fit = ((end - start) / widthHint).coerceIn(0f, 1f)
    val fade = (1f - 1.1f * slide).coerceAtLeast(0f) * alpha
    if (0.5f > fit || 0f >= fade) {
      return
    }
    val offset = minOf(end - widthHint * fit, (start + end - widthHint * fit) / 2 + 10f) - slide * w * 0.18f
    canvas.withSave {
      clipRect(start - 4f, -24f, end, 24f)
      translate(offset, 0f)
      scale(fit, fit)
      val line = stroke(colors.muted, 1.8f, 0.72f * fade)
      drawLine(7f, -5f, 2.5f, 0f, line)
      drawLine(2.5f, 0f, 7f, 5f, line)
      label.alpha = (175 * fade).roundToInt()
      drawText(hint, 14f, -(label.ascent() + label.descent()) / 2, label)
    }
  }

  private fun drawButton(canvas: Canvas, x: Float, y: Float, radius: Float, pulse: Float) {
    val halo = (1f - 1.65f * slide).coerceAtLeast(0f)
    val wave = if (motion) { 3f * pulse + 10f * level } else { 0f }
    canvas.withTranslation(x, y) {
      drawCircle(0f, 0f, radius + 6f + wave, fill(accent, 0.16f * halo))
      drawCircle(0f, 0f, radius + 3f + wave * 0.6f, fill(accent, 0.23f * halo))
      drawCircle(0f, 0f, radius, fill(accent))
      val icon = if (video) { camera } else { microphone }
      icon.draw(this)
    }
  }

  private fun drawLock(canvas: Canvas, x: Float, pulse: Float, enter: Float) {
    val opacity = (1f - 1.8f * slide).coerceAtLeast(0f) * enter
    if (0f >= opacity) {
      return
    }
    val half = 34f - 12f * lift
    val ink = ColorUtils.blendARGB(colors.muted, colors.actionIcon, lift)
    canvas.withTranslation(x, -100f - 39f * lift + 16f * (1f - enter)) {
      drawRoundRect(-21f, -half, 21f, half + 4f, 21f, 21f, fill(Color.BLACK, 0.055f * opacity))
      drawRoundRect(-19f, -half, 19f, half, 19f, 19f, fill(colors.surface, opacity))
      val line = stroke(ink, 2f, opacity * (1f - lift))
      val top = 14f - 2f * pulse
      drawLine(-5f, top + 4f, 0f, top, line)
      drawLine(0f, top, 5f, top + 4f, line)
      translate(0f, 10f * lift)
      drawArc(-5f, -27f, 5f, -17f, 180f, 180f, false, stroke(ink, 2.1f, opacity))
      drawLine(-5f, -22f, -5f, -19f + 5f * lift, brush)
      drawLine(5f, -22f, 5f, -13f, brush)
      drawRoundRect(-8.5f, -16f, 8.5f, 1f, 3f, 3f, fill(ink, opacity))
      drawCircle(0f, -8f, 1.8f, fill(colors.surface, opacity))
    }
  }

  private fun drawTrash(canvas: Canvas, exit: Float) {
    val pop = (exit * 7f).coerceAtMost(1f)
    val fade = ((1f - exit) * 8f).coerceAtMost(1f)
    val lean = sin(PI * exit).toFloat()
    val size = pop * fade
    val line = stroke(colors.muted, 1.7f, size)
    canvas.withSave {
      translate(DOT_X + 3f * lean, 0f)
      scale(size, size)
      rotate(12f * lean)
      drawRoundRect(-7.5f, -5f, 7.5f, 11f, 2f, 2f, line)
      for (x in -3..3 step 3) {
        drawLine(x.toFloat(), -1.5f, x.toFloat(), 7f, line)
      }
      withRotation(-24f * lean, -9f, -8f) {
        drawLine(-10f, -8f, 10f, -8f, line)
        drawRoundRect(-3.5f, -11.5f, 3.5f, -8f, 1.5f, 1.5f, line)
      }
    }
  }

  private class Dust {
    // A stable scatter and staggered arrival keep the particles continuous across skipped frames.
    private val random = Random(123)
    private val points = FloatArray(1600)
    private val speeds = FloatArray(points.size / 2) { random.nextFloat() }
    private val offsets = FloatArray(points.size)

    init {
      for (index in speeds.indices) {
        val angle = 2 * PI * random.nextFloat()
        val radius = sqrt(random.nextFloat())
        offsets[2 * index] = radius * cos(angle).toFloat()
        offsets[2 * index + 1] = radius * sin(angle).toFloat()
      }
    }

    fun draw(canvas: Canvas, paint: Paint, tint: Int, x: Float, y: Float, radius: Float, progress: Float) {
      val burst = 1f + 0.22f * sin(PI * (progress * 3).coerceAtMost(1f)).toFloat()
      var count = 0
      for (index in speeds.indices) {
        val speed = speeds[index]
        val t = progress / (0.64f + 0.29f * speed)
        if (1f <= t) {
          continue
        }
        val travel = t * (0.36f + 0.64f * t)
        val spread = radius * burst * (1f - t * t)
        val arc = (7f + 4f * speed) * (4f * t * (1f - t))
        points[count] = x + (DOT_X - x) * travel + offsets[2 * index] * spread
        points[count + 1] = y - (y + 7f) * travel - arc + offsets[2 * index + 1] * spread * (1f - t)
        count += 2
      }
      if (0 < count) {
        paint.run {
          color = tint
          alpha = 156
          strokeWidth = 1.2f
        }
        canvas.drawPoints(points, 0, count, paint)
      }
    }
  }
}
