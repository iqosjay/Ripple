package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

internal class SettingsActivity : BaseSettingsActivity<SettingsPresenter>(RippleRoutes.SETTINGS, SettingsPresenter(), R.string.settings_title) {
  override fun rows() = presenter.entries({ presentActivity(LanguageActivity()) }, { presentActivity(HelpActivity()) })
}
