package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R

internal class LanguageActivity : SettingsPage<SettingsPresenter>(ROUTE, SettingsPresenter(), R.string.language_title) {
  companion object {
    const val ROUTE = "language"
  }

  override fun rows() = presenter.languages { finish() }
}
