package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.RippleRoutes

internal class HelpActivity : BaseSettingsActivity<HelpPresenter>(RippleRoutes.HELP, HelpPresenter(), HelpCenter.title) {
  override fun rows() = presenter.topics()
}
