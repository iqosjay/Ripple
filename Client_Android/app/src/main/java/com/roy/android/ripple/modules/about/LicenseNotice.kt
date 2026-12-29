package com.roy.android.ripple.modules.about

import androidx.annotation.StringRes
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

private const val APACHE = "licenses/apache.txt"

internal enum class LicenseNotice(
  key: String,
  @param:StringRes val component: Int,
  @param:StringRes val license: Int,
  vararg val files: String
) {
  RIPPLE("ripple", R.string.component_ripple, R.string.license_gpl, "licenses/ripple.txt"),
  TELEGRAM("telegram", R.string.component_telegram, R.string.license_gpl_telegram, "emoji/NOTICE.txt", "emoji/LICENSE"),
  ANDROIDX("androidx", R.string.component_androidx, R.string.license_apache, APACHE),
  MATERIAL("material", R.string.component_material, R.string.license_apache, APACHE),
  ZXING("zxing", R.string.component_zxing, R.string.license_apache, APACHE),
  COMMONMARK("commonmark", R.string.component_commonmark, R.string.license_bsd, "licenses/commonmark.txt"),
  KOTLIN("kotlin", R.string.component_kotlin, R.string.license_apache, APACHE),
  WEBRTC("webrtc", R.string.component_webrtc, R.string.license_webrtc, "licenses/webrtc.txt"),
  FFMPEG("ffmpeg", R.string.component_ffmpeg, R.string.license_ffmpeg, "licenses/ffmpeg.txt"),
  SQLITE("sqlite", R.string.component_sqlite, R.string.license_sqlite, "licenses/sqlite.txt"),
  RUST("rust", R.string.component_rust, R.string.license_rust, "licenses/rust.txt");

  val route = RippleRoutes.LICENSE_DETAIL + key

  companion object {
    // Saved routes select a known entry. They never become file paths.
    fun fromRoute(route: String) = entries.firstOrNull { it.route == route }
  }
}
