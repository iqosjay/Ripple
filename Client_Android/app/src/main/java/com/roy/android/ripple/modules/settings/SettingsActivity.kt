package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R

internal class SettingsActivity : SettingsPage<SettingsPresenter>(ROUTE, SettingsPresenter(), R.string.settings_title) {
  companion object {
    const val ROUTE = "settings"
  }

  override fun rows() = presenter.entries({ presentActivity(LanguageActivity()) }, { presentActivity(HelpActivity()) })
}
