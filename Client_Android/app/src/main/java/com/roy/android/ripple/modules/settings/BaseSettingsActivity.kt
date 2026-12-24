package com.roy.android.ripple.modules.settings

import android.view.View
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.base.BaseActivity

internal abstract class BaseSettingsActivity<P> : BaseActivity<P>() {
  protected abstract fun rows(): List<SettingsRow>

  override fun createBody(): View = RecyclerView(context).apply {
    this.layoutManager = LinearLayoutManager(context)
    this.adapter = SettingsAdapter(rows())
  }
}
