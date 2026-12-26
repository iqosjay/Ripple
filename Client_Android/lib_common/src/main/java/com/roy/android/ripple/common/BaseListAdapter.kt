package com.roy.android.ripple.common

import androidx.recyclerview.widget.DiffUtil
import androidx.recyclerview.widget.ListAdapter
import androidx.recyclerview.widget.RecyclerView

abstract class BaseListAdapter<T : Any, VH : RecyclerView.ViewHolder>(
  private val key: (T) -> Any
) : ListAdapter<T, VH>(object : DiffUtil.ItemCallback<T>() {
  override fun areItemsTheSame(oldItem: T, newItem: T) = key(oldItem) == key(newItem)
  override fun areContentsTheSame(oldItem: T, newItem: T) = oldItem == newItem
}) {
  private var latest: List<T> = emptyList()

  final override fun submitList(list: List<T>?) = submitList(list, null)

  final override fun submitList(list: List<T>?, commitCallback: Runnable?) {
    latest = list.orEmpty().toList()
    super.submitList(latest, commitCallback)
  }

  fun removeItem(position: Int, committed: Runnable? = null) {
    // A previous diff may still be running. Remove the visible key from the newest snapshot.
    val visible = currentList.getOrNull(position) ?: return
    val id = key(visible)
    val index = latest.indexOfFirst { id == key(it) }
    if (0 <= index) {
      submitList(latest.toMutableList().apply { this.removeAt(index) }, committed)
    }
  }
}
