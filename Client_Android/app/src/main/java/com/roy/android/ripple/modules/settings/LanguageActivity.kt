package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

internal class LanguageActivity(private val prepareReturn: (String) -> Unit) : BaseSettingsActivity<SettingsPresenter>() {
  override val route = RippleRoutes.LANGUAGE
  override val presenter = SettingsPresenter()
  override val titleRes = R.string.language_title

  override fun rows() = presenter.languages { change ->
    change?.let(prepareReturn)
    finish()
  }
}
