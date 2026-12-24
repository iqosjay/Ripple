package com.roy.android.ripple.base

import android.view.View
import androidx.annotation.StringRes
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.MenuDrawable
import lib.roy.android.ktv.base.VirtualActivity

internal abstract class BaseActivity<P>(
  route: String,
  protected val presenter: P,
  @param:StringRes private val title: Int
) : VirtualActivity(route) {
  val actionbar = ActionbarState(R.id.bar_menu)

  protected abstract fun createBody(): View

  protected open fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) { finish() }
  }

  final override fun onCreate(): View {
    actionbar.let {
      it.title = context.getString(title)
      val colors = context.palette()
      it.colors(colors.brand, colors.onBrand, colors.action, colors.onAction)
    }
    configureActionbar()
    return createBody()
  }
}
