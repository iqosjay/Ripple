// Adapted from iqosjay/Reader (0bd63052), lib_common/widgets/EmptyView.kt.
package com.roy.android.ripple.widgets

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.view.Gravity
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi

internal class EmptyView(context: Context, attrs: AttributeSet?, style: Int, res: Int) : LinearLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val colors = context.palette()
  private val image = ImageView(context)
  private val title = label(com.google.android.material.R.style.TextAppearance_Material3_TitleMedium, colors.text)
  private val hint = label(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium, colors.muted)
  private var illustration = false

  init {
    orientation = VERTICAL
    gravity = Gravity.CENTER
    setPadding(24.dpi, 0, 24.dpi, 0)
    addView(image)
    addView(title)
    addView(hint)
    hint.setPadding(0, 6.dpi, 0, 0)
  }

  private fun label(appearance: Int, ink: Int) = TextView(context).apply {
    this.gravity = Gravity.CENTER
    this.maxWidth = 300.dpi
    this.setTextAppearance(appearance)
    this.setTextColor(ink)
  }

  fun bind(state: RecyclerListView.EmptyState) {
    illustration = state.illustration
    title.text = state.text
    hint.text = state.hint
    image.let {
      it.setImageResource(state.icon)
      if (illustration) {
        it.background = null
        it.clearColorFilter()
        it.setPadding(0, 0, 0, 0)
      } else {
        it.setColorFilter(colors.onPrimaryContainer)
        it.setPadding(20.dpi, 20.dpi, 20.dpi, 20.dpi)
        it.background = GradientDrawable().apply {
          this.shape = GradientDrawable.OVAL
          this.setColor(this@EmptyView.colors.primaryContainer)
        }
      }
    }
  }

  override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
    val available = MeasureSpec.getSize(heightMeasureSpec)
    val showHint = !hint.text.isNullOrBlank() && available >= title.lineHeight + 3 * hint.lineHeight + 12.dpi
    val caption = title.lineHeight * 2 + if (showHint) { 3 * hint.lineHeight + 6.dpi } else { 0 }
    val height = if (illustration) { 112.dpi } else { 84.dpi }
    val full = available >= caption + height + 32.dpi
    image.isVisible = full || available >= caption + 66.dpi
    image.layoutParams.let {
      it.height = if (full) { height } else { 48.dpi }
      it.width = if (illustration) { it.height * 184 / 112 } else { it.height }
    }
    val inset = when {
      illustration -> 0
      full         -> 20.dpi
      else         -> 10.dpi
    }
    image.setPadding(inset, inset, inset, inset)
    hint.isVisible = showHint
    title.setPadding(0, if (image.isVisible) { 16.dpi } else { 0 }, 0, 0)
    super.onMeasure(widthMeasureSpec, heightMeasureSpec)
  }
}
