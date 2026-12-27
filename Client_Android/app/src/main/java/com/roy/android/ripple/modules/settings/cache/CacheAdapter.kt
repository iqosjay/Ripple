package com.roy.android.ripple.modules.settings.cache

import android.animation.ValueAnimator
import android.graphics.drawable.GradientDrawable
import android.text.format.Formatter
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.R as Material
import com.google.android.material.checkbox.MaterialCheckBox
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.storage.CacheKind
import com.roy.android.ripple.modules.storage.CacheSize
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import kotlin.math.roundToLong

internal val CacheKind.label: Int
  get() = when (this) {
    CacheKind.AUDIO    -> R.string.cache_audio
    CacheKind.IMAGE    -> R.string.cache_image
    CacheKind.VIDEO    -> R.string.cache_video
    CacheKind.FILE     -> R.string.cache_file
    CacheKind.MESSAGES -> R.string.cache_messages
  }

internal class CacheAdapter(private val list: RecyclerView) : BaseListAdapter<CacheAdapter.Item, RecyclerView.ViewHolder>({ it }) {
  var onToggle: ((CacheKind) -> Unit)? = null

  internal data class Item(val kind: CacheKind? = null, val note: Boolean = false)
  private class Heading(view: View, val total: TextView, val memory: TextView, val bar: CacheBar) : RecyclerView.ViewHolder(view) {
    var displayedTotal = -1L
    var displayedMemory = -1L
  }

  private class Legend(view: View, val amount: TextView, val check: MaterialCheckBox) : RecyclerView.ViewHolder(view) {
    var displayed = Long.MIN_VALUE
  }

  private val context = list.context
  private val palette = context.palette()
  private val colors = mapOf(
    CacheKind.AUDIO to 0xFF3478DC.toInt(), CacheKind.IMAGE to 0xFF159A81.toInt(), CacheKind.VIDEO to 0xFF9662CF.toInt(),
    CacheKind.FILE to 0xFFD15A78.toInt(), CacheKind.MESSAGES to 0xFFE39428.toInt()
  )
  private val measured = mutableMapOf<CacheKind, CacheSize>()
  private val current = LongArray(CacheKind.entries.size)
  private val from = LongArray(current.size)
  private var memory = 0L
  private var startMemory = 0L
  private var selected = emptySet<CacheKind>()
  private var ready = false
  private var scale = 0L
  private val animator = ValueAnimator.ofFloat(0f, 1f).apply {
    this.duration = 560L
    this.interpolator = FastOutSlowInInterpolator()
    this.addUpdateListener {
      val fraction = it.animatedFraction.toDouble()
      for ((kind, size) in measured) {
        val index = kind.ordinal
        current[index] = from[index] + ((size.stored - from[index]) * fraction).roundToLong()
      }
      memory = startMemory + ((measured.values.sumOf { size -> size.memory } - startMemory) * fraction).roundToLong()
      updateVisible()
    }
  }

  init {
    submitList(listOf(Item()) + CacheKind.entries.map { Item(it) } + Item(note = true))
  }

  fun measured(kind: CacheKind, size: CacheSize) {
    animator.cancel()
    current.copyInto(from)
    startMemory = memory
    measured[kind] = size
    val target = measured.values.sumOf { it.stored }
    scale = if (0L == target) { from.sum() } else { target }
    animator.start()
  }

  fun select(kinds: Set<CacheKind>, enabled: Boolean) {
    selected = kinds
    ready = enabled
    updateVisible()
  }

  fun finish() {
    if (animator.isStarted) {
      animator.end()
    }
  }

  private fun updateVisible() {
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index))
      val position = holder.bindingAdapterPosition
      if (RecyclerView.NO_POSITION != position) {
        render(holder, getItem(position))
      }
    }
  }

  private fun text(appearance: Int, color: Int) = TextView(context).apply {
    this.setTextAppearance(appearance)
    this.setTextColor(color)
  }

  private fun row(vertical: Boolean) = LinearLayout(context).apply {
    this.orientation = if (vertical) { LinearLayout.VERTICAL } else { LinearLayout.HORIZONTAL }
    this.gravity = Gravity.CENTER_VERTICAL
    this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
    this.setPaddingRelative(16.dpi, 8.dpi, 16.dpi, 8.dpi)
    this.minimumHeight = 56.dpi
  }

  override fun getItemViewType(position: Int) = when {
    0 == position          -> 0
    getItem(position).note -> 2
    else                   -> 1
  }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): RecyclerView.ViewHolder {
    if (0 == viewType) {
      val total = text(Material.style.TextAppearance_Material3_HeadlineLarge, palette.text)
      val memory = text(Material.style.TextAppearance_Material3_BodyMedium, palette.muted)
      val bar = CacheBar(palette.containerHighest, colors)
      val summary = row(true).apply {
        this.setPadding(16.dpi, 24.dpi, 16.dpi, 12.dpi)
        this.addView(text(Material.style.TextAppearance_Material3_TitleSmall, palette.actionText).apply {
          this.setText(R.string.cache_storage)
          ViewCompat.setAccessibilityHeading(this, true)
        })
        this.addView(total, MATCH_PARENT, WRAP_CONTENT)
        this.addView(View(context).apply { this.background = bar }, LinearLayout.LayoutParams(MATCH_PARENT, 14.dpi).apply {
          this.topMargin = 14.dpi
          this.bottomMargin = 12.dpi
        })
        this.addView(memory, MATCH_PARENT, WRAP_CONTENT)
      }
      return Heading(summary, total, memory, bar)
    }
    if (2 == viewType) {
      val note = text(Material.style.TextAppearance_Material3_BodyMedium, palette.muted).apply {
        this.setText(R.string.cache_note)
        this.setLineSpacing(3.dpi.toFloat(), 1f)
        this.setPadding(16.dpi, 12.dpi, 16.dpi, 20.dpi)
      }
      return object : RecyclerView.ViewHolder(note) {}
    }
    val amount = text(Material.style.TextAppearance_Material3_BodyMedium, palette.muted).apply { this.setPaddingRelative(8.dpi, 0, 6.dpi, 0) }
    val check = MaterialCheckBox(context).apply {
      this.isClickable = false
      this.isFocusable = false
    }
    val entry = row(false).apply {
      val value = TypedValue()
      context.theme.resolveAttribute(android.R.attr.selectableItemBackground, value, true)
      this.setBackgroundResource(value.resourceId)
      this.addView(View(context), 12.dpi, 12.dpi)
      this.addView(text(Material.style.TextAppearance_Material3_BodyLarge, palette.text), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { this.marginStart = 14.dpi })
      this.addView(amount, WRAP_CONTENT, WRAP_CONTENT)
      this.addView(check, WRAP_CONTENT, WRAP_CONTENT)
    }
    return Legend(entry, amount, check)
  }

  override fun onBindViewHolder(holder: RecyclerView.ViewHolder, position: Int) {
    val item = getItem(position)
    val kind = item.kind
    if (null != kind && holder is Legend) {
      val row = holder.itemView as LinearLayout
      row.getChildAt(0).background = GradientDrawable().apply {
        this.shape = GradientDrawable.OVAL
        this.setColor(this@CacheAdapter.colors.getValue(kind))
      }
      (row.getChildAt(1) as TextView).setText(kind.label)
      row.setOnClickListener { onToggle?.invoke(kind) }
      row.isClickable = null != onToggle
    }
    render(holder, item)
  }

  private fun render(holder: RecyclerView.ViewHolder, item: Item) {
    if (holder is Heading) {
      val total = current.sum()
      if (total != holder.displayedTotal) {
        holder.displayedTotal = total
        holder.total.text = Formatter.formatShortFileSize(context, total)
      }
      if (memory != holder.displayedMemory) {
        holder.displayedMemory = memory
        holder.memory.text = context.getString(R.string.cache_memory, Formatter.formatShortFileSize(context, memory))
      }
      holder.bar.update(current, scale)
    } else if (holder is Legend) {
      val kind = checkNotNull(item.kind)
      val size = measured[kind]
      val enabled = ready && null != size && !size.empty
      holder.itemView.isEnabled = enabled
      holder.check.let {
        it.isEnabled = enabled
        it.isChecked = kind in selected
        it.alpha = if (enabled) { 1f } else { 0.35f }
      }
      val bytes = if (null == size) { -1L } else { current[kind.ordinal] }
      if (bytes != holder.displayed) {
        holder.displayed = bytes
        holder.amount.text = if (0L > bytes) {
          context.getString(R.string.cache_measuring)
        } else {
          Formatter.formatShortFileSize(context, bytes)
        }
      }
    }
  }
}
