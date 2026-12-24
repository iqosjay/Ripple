package com.roy.android.ripple.modules.about

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.openURL
import com.roy.android.ripple.modules.settings.BaseSettingsActivity

internal class LicensesActivity : BaseSettingsActivity<LicensesPresenter>() {
  override val route = RippleRoutes.LICENSES
  override val presenter = LicensesPresenter()
  override val titleRes = R.string.drawer_licenses

  override fun rows() = presenter.entries { url -> context.openURL(context.getString(url)) }
}
