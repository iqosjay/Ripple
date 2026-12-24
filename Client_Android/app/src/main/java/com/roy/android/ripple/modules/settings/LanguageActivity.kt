package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

internal class LanguageActivity : BaseSettingsActivity<SettingsPresenter>(RippleRoutes.LANGUAGE, SettingsPresenter(), R.string.language_title) {
  override fun rows() = presenter.languages { finish() }
}
