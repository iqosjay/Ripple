package com.roy.android.ripple.modules.about

import android.content.Intent
import android.net.Uri
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.openExternal
import com.roy.android.ripple.base.openURL
import com.roy.android.ripple.modules.settings.BaseSettingsActivity

internal class AboutActivity : BaseSettingsActivity<AboutPresenter>() {
  override val route = RippleRoutes.ABOUT
  override val presenter = AboutPresenter()
  override val titleRes = R.string.drawer_about

  override fun configureActionbar() {
    super.configureActionbar()
    val version = context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
    actionbar.subtitle = context.getString(R.string.drawer_version, context.getString(R.string.app_name), version)
  }

  override fun rows() = presenter.entries(
    email = {
      val address = context.getString(R.string.drawer_email)
      context.openExternal(Intent(Intent.ACTION_SENDTO, Uri.fromParts("mailto", address, null)))
    },
    repository = { context.openURL(context.getString(R.string.drawer_repository_url)) },
    licenses = { presentActivity(LicensesActivity()) }
  )
}
