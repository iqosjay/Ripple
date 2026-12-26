package com.roy.android.ripple.modules.theme

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.util.AttributeSet
import android.view.View
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withScale
import com.roy.android.ripple.R

// Reader's miniature preview is intentionally independent of the user's conversations.
internal class ThemePreview(context: Context, attrs: AttributeSet?, style: Int, res: Int) : View(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
  private val frame = Path()
  private val title = context.getString(R.string.app_brand)
  private val users = listOf(context.getString(R.string.profile_default_name, 1), context.getString(R.string.profile_default_name, 2))
  private val previews = listOf(context.getString(R.string.theme_sample_one), context.getString(R.string.theme_sample_two))
  private val search = AppCompatResources.getDrawable(context, R.drawable.ic_bar_search)?.mutate()
  var palette = context.palette()
    set(value) {
      field = value
      invalidate()
    }

  init {
    contentDescription = context.getString(R.string.theme_preview)
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
  }

  private fun fill(color: Int) = paint.apply {
    this.color = color
    this.style = Paint.Style.FILL
  }

  override fun onDraw(canvas: Canvas) {
    if (0 >= width || 0 >= height) {
      return
    }
    val scale = minOf(height / 180f, width / 222f)
    val w = width / scale
    val colors = palette
    canvas.withScale(scale, scale) {
      frame.run {
        rewind()
        addRoundRect(0f, 0f, w, 180f, 8f, 8f, Path.Direction.CW)
      }
      clipPath(frame)
      drawColor(colors.surface)
      drawRect(0f, 0f, w, 38f, fill(0x22000000))
      drawRect(0f, 0f, w, 36f, fill(colors.brand))
      for (y in 13..23 step 5) {
        drawRect(12f, y.toFloat(), 28f, y + 1.5f, fill(colors.onBrand))
      }
      search?.let {
        it.setTint(colors.onBrand)
        it.setBounds(w.toInt() - 30, 8, w.toInt() - 10, 28)
        it.draw(this)
      }
      paint.run {
        textSize = 14f
        isFakeBoldText = true
        drawText(title, 40f, 23f, fill(colors.onBrand))
        for ((index, user) in users.withIndex()) {
          val y = 75f + index * 62
          drawCircle(34f, y, 20f, fill(ColorUtils.setAlphaComponent(colors.text, 56)))
          drawCircle(34f, y, 19f, fill(if (0 == index) { colors.action } else { colors.brand }))
          isFakeBoldText = true
          textSize = 16f
          textAlign = Paint.Align.CENTER
          drawText(user.take(1), 34f, y + 6, fill(if (0 == index) { colors.onAction } else { colors.onBrand }))
          textAlign = Paint.Align.LEFT
          textSize = 14f
          drawText(user, 66f, y - 3, fill(colors.text))
          isFakeBoldText = false
          textSize = 12f
          drawText(previews[index], 66f, y + 14f, fill(colors.muted))
        }
      }
      drawRect(66f, 105f, w, 106f, fill(ColorUtils.setAlphaComponent(colors.text, 24)))
      drawCircle(w - 30f, 152f, 18f, fill(0x22000000))
      drawCircle(w - 30f, 150f, 18f, fill(colors.action))
      drawRect(w - 38f, 149f, w - 22f, 151f, fill(colors.onAction))
      drawRect(w - 31f, 142f, w - 29f, 158f, fill(colors.onAction))
      paint.let {
        it.color = ColorUtils.setAlphaComponent(colors.text, 44)
        it.style = Paint.Style.STROKE
        it.strokeWidth = 1f
      }
      drawRoundRect(0.5f, 0.5f, w - 0.5f, 179.5f, 8f, 8f, paint)
    }
  }
}
