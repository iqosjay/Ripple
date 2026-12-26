package com.roy.android.ripple.modules.about

import com.roy.android.ripple.R
import com.roy.android.ripple.modules.settings.SettingsRow

internal class AboutPresenter {
  fun entries(email: () -> Unit, repository: () -> Unit, licenses: () -> Unit) = listOf(
    SettingsRow(R.string.section_developer, heading = true),
    SettingsRow(R.string.contact_developer, R.string.drawer_email, action = email),
    SettingsRow(R.string.section_open_source, heading = true),
    SettingsRow(R.string.repository_label, R.string.drawer_repository_url, action = repository),
    SettingsRow(R.string.drawer_licenses, R.string.license_summary, action = licenses)
  )
}
