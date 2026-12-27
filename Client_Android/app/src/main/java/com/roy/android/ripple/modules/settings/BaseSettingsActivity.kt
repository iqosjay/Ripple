package com.roy.android.ripple.modules.settings

import android.content.res.Resources
import android.view.View
import androidx.recyclerview.widget.LinearLayoutManager
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.widgets.MenuDrawable
import com.roy.android.ripple.widgets.RecyclerListView

internal abstract class BaseSettingsActivity<P> : BaseActivity<P>() {
  private lateinit var settingsAdapter: SettingsAdapter
  private lateinit var list: RecyclerListView
  protected abstract fun rows(): List<SettingsRow>

  fun refreshRows() {
    settingsAdapter.submitList(rows())
  }

  protected fun prepareReturn(resources: Resources, items: List<SettingsRow>) {
    actionbar.let {
      it.title = resources.getString(titleRes)
      it.navigation(MenuDrawable.Icon.BACK, resources.getString(R.string.back)) { finish() }
    }
    // Resource IDs stay identical across languages. Bind the hidden list synchronously before pop.
    settingsAdapter = SettingsAdapter(items).apply { this.strings = resources }
    list.swapAdapter(settingsAdapter, true)
  }

  override fun createBody(): View = RecyclerListView(context).apply {
    list = this
    this.layoutManager = LinearLayoutManager(context)
    settingsAdapter = SettingsAdapter(rows())
    this.adapter = settingsAdapter
  }
}
