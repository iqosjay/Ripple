package com.roy.android.ripple.modules.about

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.openURL
import com.roy.android.ripple.modules.settings.BaseSettingsActivity

internal class LicensesActivity : BaseSettingsActivity<LicensesPresenter>(RippleRoutes.LICENSES, LicensesPresenter(), R.string.drawer_licenses) {
  override fun rows() = presenter.entries { url -> context.openURL(context.getString(url)) }
}
