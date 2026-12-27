package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

internal class LanguageActivity : BaseSettingsActivity<SettingsPresenter>() {
  var onLanguageChanged: ((String) -> Unit)? = null
  override val route = RippleRoutes.LANGUAGE
  override val presenter = SettingsPresenter()
  override val titleRes = R.string.language_title

  override fun rows() = presenter.languages { tag ->
    if (null == tag) {
      finish()
    } else {
      onLanguageChanged?.invoke(tag)
      finishThen { presenter.applyLanguage(tag) }
    }
  }
}
