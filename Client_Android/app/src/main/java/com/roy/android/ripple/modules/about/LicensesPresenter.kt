package com.roy.android.ripple.modules.about

import com.roy.android.ripple.modules.settings.SettingsRow

internal class LicensesPresenter {
  fun entries(openLicense: (LicenseNotice) -> Unit) = LicenseNotice.entries.map { notice ->
    SettingsRow(notice.component, notice.license) { openLicense(notice) }
  }
}
