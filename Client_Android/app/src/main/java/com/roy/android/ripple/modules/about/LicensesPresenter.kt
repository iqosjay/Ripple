package com.roy.android.ripple.modules.about

import androidx.annotation.StringRes
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.settings.SettingsRow

internal class LicensesPresenter {
  fun entries(openLicense: (Int) -> Unit): List<SettingsRow> {
    fun entry(@StringRes component: Int, @StringRes license: Int, @StringRes url: Int) = SettingsRow(component, license) {
      openLicense(url)
    }
    return listOf(
      entry(R.string.component_ripple, R.string.license_gpl, R.string.license_ripple_url),
      entry(R.string.component_telegram, R.string.license_gpl_telegram, R.string.license_telegram_url),
      entry(R.string.component_androidx, R.string.license_apache, R.string.license_androidx_url),
      entry(R.string.component_material, R.string.license_apache, R.string.license_material_url),
      entry(R.string.component_kotlin, R.string.license_apache, R.string.license_kotlin_url),
      entry(R.string.component_openssl, R.string.license_apache, R.string.license_openssl_url),
      entry(R.string.component_sqlite, R.string.license_sqlite, R.string.license_sqlite_url),
      entry(R.string.component_abseil, R.string.license_apache, R.string.license_abseil_url),
      entry(R.string.component_protobuf, R.string.license_bsd, R.string.license_protobuf_url),
      entry(R.string.component_utf8_range, R.string.license_mit, R.string.license_utf8_range_url)
    )
  }
}
