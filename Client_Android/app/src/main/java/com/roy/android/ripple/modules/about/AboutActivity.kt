package com.roy.android.ripple.modules.about

import android.content.Intent
import android.net.Uri
import com.roy.android.ripple.R
import com.roy.android.ripple.base.openExternal
import com.roy.android.ripple.base.openURL
import com.roy.android.ripple.modules.settings.SettingsPage

internal class AboutActivity : SettingsPage<AboutPresenter>(ROUTE, AboutPresenter(), R.string.drawer_about) {
  companion object {
    const val ROUTE = "about"
  }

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
