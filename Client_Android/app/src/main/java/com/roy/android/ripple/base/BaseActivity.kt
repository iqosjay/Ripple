package com.roy.android.ripple.base

import android.view.View
import android.widget.ScrollView
import androidx.recyclerview.widget.RecyclerView
import androidx.annotation.StringRes
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.MenuDrawable
import lib.roy.android.ktv.base.VirtualActivity

internal abstract class BaseActivity<P> : VirtualActivity() {
  protected abstract val presenter: P
  @get:StringRes protected abstract val titleRes: Int

  val actionbar = ActionbarState(R.id.bar_menu)

  protected abstract fun createBody(): View

  protected open fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) { finish() }
  }

  // The bar is shared, so a background page must retain its own scroll state.
  protected fun RecyclerView.trackBar() {
    addOnScrollListener(object : RecyclerView.OnScrollListener() {
      override fun onScrolled(recyclerView: RecyclerView, dx: Int, dy: Int) {
        actionbar.scrolled = recyclerView.canScrollVertically(-1)
      }
    })
  }

  protected fun ScrollView.trackBar() {
    setOnScrollChangeListener { _, _, y, _, _ -> actionbar.scrolled = 0 < y }
  }

  final override fun onCreate(): View {
    actionbar.let {
      it.title = context.getString(titleRes)
      it.colors = context.palette()
    }
    configureActionbar()
    return createBody()
  }
}
