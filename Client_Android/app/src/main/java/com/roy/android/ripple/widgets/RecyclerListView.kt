// Adapted from iqosjay/Reader (0bd63052), lib_common/widgets/RecyclerListView.kt.
package com.roy.android.ripple.widgets

import android.content.Context
import android.util.AttributeSet
import android.view.accessibility.AccessibilityNodeInfo
import androidx.annotation.DrawableRes
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.utils.dpi

internal class RecyclerListView(context: Context, attrs: AttributeSet?, style: Int) : RecyclerView(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, androidx.recyclerview.R.attr.recyclerViewStyle)
  constructor(context: Context) : this(context, null)

  data class EmptyState(
    @param:DrawableRes val icon: Int,
    val text: CharSequence,
    val hint: CharSequence = "",
    val illustration: Boolean = false
  )

  var emptyState = EmptyState(R.drawable.ic_ripple, context.getText(R.string.list_empty))
    set(value) {
      if (field != value) {
        field = value
        empty?.bind(value)
        layoutEmpty()
      }
    }

  var isEmptyViewEnabled = true
    set(value) {
      if (field != value) {
        field = value
        updateEmpty()
      }
    }

  private var empty: EmptyView? = null
  private var observed: Adapter<*>? = null
  private val observer = object : AdapterDataObserver() {
    override fun onChanged() = updateEmpty()
    override fun onItemRangeInserted(positionStart: Int, itemCount: Int) = updateEmpty()
    override fun onItemRangeRemoved(positionStart: Int, itemCount: Int) = updateEmpty()
  }

  private fun stopObserving() {
    observed?.unregisterAdapterDataObserver(observer)
    observed = null
  }

  private fun observeAdapter() {
    if (isAttachedToWindow && null == observed) {
      observed = adapter
      observed?.registerAdapterDataObserver(observer)
    }
    updateEmpty()
  }

  override fun setAdapter(adapter: Adapter<*>?) {
    stopObserving()
    super.setAdapter(adapter)
    observeAdapter()
  }

  override fun swapAdapter(adapter: Adapter<*>?, removeAndRecycleExistingViews: Boolean) {
    stopObserving()
    super.swapAdapter(adapter, removeAndRecycleExistingViews)
    observeAdapter()
  }

  override fun onAttachedToWindow() {
    super.onAttachedToWindow()
    observeAdapter()
  }

  override fun onDetachedFromWindow() {
    stopObserving()
    updateEmpty()
    super.onDetachedFromWindow()
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    updateEmpty()
  }

  override fun onMeasure(widthSpec: Int, heightSpec: Int) {
    super.onMeasure(widthSpec, heightSpec)
    if (isEmptyViewEnabled && 0 == adapter?.itemCount && MeasureSpec.EXACTLY != MeasureSpec.getMode(heightSpec)) {
      setMeasuredDimension(measuredWidth, resolveSize(maxOf(measuredHeight, 160.dpi), heightSpec))
    }
  }

  private fun updateEmpty() {
    if (!isEmptyViewEnabled || 0 != observed?.itemCount || 0 >= width || 0 >= height) {
      empty?.let { overlay.remove(it) }
      empty = null
      return
    }
    if (null == empty) {
      // The overlay never enters the adapter, scrolling layout, transition IDs or unread accounting.
      empty = EmptyView(context).also {
        it.bind(emptyState)
        overlay.add(it)
      }
    }
    layoutEmpty()
  }

  private fun layoutEmpty() {
    empty?.let {
      it.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY))
      it.layout(0, 0, width, height)
    }
  }

  override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
    super.onInitializeAccessibilityNodeInfo(info)
    if (null != empty && info.contentDescription.isNullOrBlank()) {
      info.contentDescription = listOf(emptyState.text, emptyState.hint).filter { it.isNotBlank() }.joinToString("\n")
    }
  }
}
