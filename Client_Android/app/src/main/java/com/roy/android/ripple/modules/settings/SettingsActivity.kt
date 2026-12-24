package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

internal class SettingsActivity : BaseSettingsActivity<SettingsPresenter>() {
  override val route = RippleRoutes.SETTINGS
  override val presenter = SettingsPresenter()
  override val titleRes = R.string.settings_title

  override fun rows() = presenter.entries({ presentActivity(LanguageActivity()) }, { presentActivity(HelpActivity()) })
}
