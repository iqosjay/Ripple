package com.roy.android.ripple.modules.chat.emoji

import android.content.Context
import android.util.AttributeSet
import android.util.TypedValue
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.widget.EditText
import android.widget.LinearLayout
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.isVisible
import androidx.recyclerview.widget.GridLayoutManager
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.RecyclerListView

internal class EmojiPanel(context: Context, attrs: AttributeSet?, style: Int, res: Int) : LinearLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private var input: EditText? = null
  private val colors = context.palette()
  private val catalog = EmojiCatalog.get(context)
  private val groups = catalog.groups
  private val names = intArrayOf(
    R.string.emoji_faces, R.string.emoji_nature, R.string.emoji_food, R.string.emoji_sports,
    R.string.emoji_places, R.string.emoji_objects, R.string.emoji_symbols, R.string.emoji_flags
  )
  private val starts = names.indices.map { category -> groups.indexOfFirst { it.category == category } }
  private val gridLayout = GridLayoutManager(context, 8)
  private val sections = EmojiAdapter(grid = false).apply {
    this.categories = names
    this.onChoose = ::jump
  }
  private val alternatives = EmojiAdapter(grid = false).apply { this.onChoose = ::choose }
  private val categories = strip(sections)
  private val variants = strip(alternatives).apply {
    this.isVisible = false
    this.setBackgroundColor(colors.container)
  }
  private var entrance: EmojiEntrance? = null
  private val grid = RecyclerListView(context).apply {
    this.layoutManager = gridLayout
    this.itemAnimator = null
    this.adapter = EmojiAdapter(grid = true).apply {
      this.onChoose = ::choose
      this.onVariants = ::expand
      this.submitList(groups)
    }
    this.addOnScrollListener(object : RecyclerView.OnScrollListener() {
      override fun onScrollStateChanged(recyclerView: RecyclerView, newState: Int) {
        if (RecyclerView.SCROLL_STATE_IDLE != newState) {
          entrance?.finish()
        }
      }

      override fun onScrolled(recyclerView: RecyclerView, dx: Int, dy: Int) {
        val first = gridLayout.findFirstVisibleItemPosition()
        if (0 <= first) {
          // The first row can include the last few items of the preceding section.
          val category = groups[minOf(groups.lastIndex, first + gridLayout.spanCount - 1)].category
          if (category != sections.selectedCategory) {
            selectCategory(category)
          }
        }
      }
    })
  }
  private val backspace = AppCompatImageButton(context).apply {
    this.contentDescription = context.getString(R.string.emoji_delete)
    this.setImageResource(R.drawable.ic_chat_backspace)
    this.setColorFilter(colors.muted)
    this.isFocusable = true
    val ripple = TypedValue()
    context.theme.resolveAttribute(android.R.attr.selectableItemBackground, ripple, true)
    this.setBackgroundResource(ripple.resourceId)
    this.setOnClickListener { edit("") }
  }
  private val repeatDelete = object : Runnable {
    override fun run() {
      if (backspace.isPressed && backspace.isShown) {
        edit("")
        backspace.postDelayed(this, 85L)
      }
    }
  }

  init {
    orientation = VERTICAL
    setBackgroundColor(colors.surface)
    backspace.setOnLongClickListener {
      edit("")
      it.postDelayed(repeatDelete, 85L)
      true
    }
    sections.submitList(starts.map { groups[it] })
    val controls = LinearLayout(context).apply {
      this.addView(categories, LayoutParams(0, MATCH_PARENT, 1f))
      this.addView(backspace, 48.dpi, MATCH_PARENT)
    }
    addView(controls, MATCH_PARENT, 48.dpi)
    addView(variants, MATCH_PARENT, 48.dpi)
    addView(grid, LayoutParams(MATCH_PARENT, 0, 1f))
    entrance = EmojiEntrance(grid).also { it.start() }
  }

  fun bind(input: EditText) {
    this.input = input
  }

  override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
    val columns = (MeasureSpec.getSize(widthMeasureSpec) / 48.dpi).coerceAtLeast(1)
    if (columns != gridLayout.spanCount) {
      gridLayout.spanCount = columns
    }
    super.onMeasure(widthMeasureSpec, heightMeasureSpec)
  }

  private fun strip(adapter: EmojiAdapter) = RecyclerListView(context).apply {
    this.isEmptyViewEnabled = false
    this.layoutManager = LinearLayoutManager(context, RecyclerView.HORIZONTAL, false)
    this.itemAnimator = null
    this.adapter = adapter
  }

  private fun edit(symbol: String) {
    input?.let { EmojiEditing.replace(it, symbol) }
  }

  private fun choose(group: EmojiGroup) {
    edit(group.choices.first())
    variants.isVisible = false
  }

  private fun expand(group: EmojiGroup) {
    alternatives.submitList(group.choices.map { EmojiGroup(group.category, listOf(it)) }) {
      variants.scrollToPosition(0)
    }
    variants.isVisible = true
  }

  private fun selectCategory(category: Int) {
    sections.selectedCategory = category
    categories.scrollToPosition(category)
  }

  private fun jump(group: EmojiGroup) {
    entrance?.finish()
    variants.isVisible = false
    grid.stopScroll()
    selectCategory(group.category)
    gridLayout.scrollToPositionWithOffset(starts[group.category], 0)
  }

  override fun onVisibilityAggregated(isVisible: Boolean) {
    super.onVisibilityAggregated(isVisible)
    if (!isVisible) {
      entrance?.finish()
      backspace.removeCallbacks(repeatDelete)
      variants.isVisible = false
    }
  }

  override fun onDetachedFromWindow() {
    entrance?.finish()
    backspace.removeCallbacks(repeatDelete)
    super.onDetachedFromWindow()
  }
}
