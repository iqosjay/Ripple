package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.RippleRoutes

internal class HelpActivity : BaseSettingsActivity<HelpPresenter>() {
  override val route = RippleRoutes.HELP
  override val presenter = HelpPresenter()
  override val titleRes = HelpCenter.title

  override fun rows() = presenter.topics()
}
