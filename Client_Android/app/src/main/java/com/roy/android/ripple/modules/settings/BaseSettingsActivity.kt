package com.roy.android.ripple.modules.settings

import android.view.View
import androidx.recyclerview.widget.LinearLayoutManager
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.widgets.RecyclerListView

internal abstract class BaseSettingsActivity<P> : BaseActivity<P>() {
  protected abstract fun rows(): List<SettingsRow>

  override fun createBody(): View = RecyclerListView(context).apply {
    this.trackBar()
    this.layoutManager = LinearLayoutManager(context)
    this.adapter = SettingsAdapter(rows())
  }
}
