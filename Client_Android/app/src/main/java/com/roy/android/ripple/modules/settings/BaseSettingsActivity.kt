package com.roy.android.ripple.modules.settings

import android.view.View
import androidx.recyclerview.widget.LinearLayoutManager
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.widgets.RecyclerListView

internal abstract class BaseSettingsActivity<P> : BaseActivity<P>() {
  private lateinit var settingsAdapter: SettingsAdapter
  protected abstract fun rows(): List<SettingsRow>

  fun refreshRows() {
    settingsAdapter.submitList(rows())
  }

  override fun createBody(): View = RecyclerListView(context).apply {
    this.trackBar()
    this.layoutManager = LinearLayoutManager(context)
    settingsAdapter = SettingsAdapter(rows())
    this.adapter = settingsAdapter
  }
}
