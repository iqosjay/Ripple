package com.roy.android.ripple.modules.about

import android.content.Context
import androidx.core.content.pm.PackageInfoCompat
import com.roy.android.ripple.R

internal class AboutPresenter {
  fun version(context: Context): String {
    val info = context.packageManager.getPackageInfo(context.packageName, 0)
    val name = info.versionName ?: PackageInfoCompat.getLongVersionCode(info).toString()
    return context.getString(R.string.about_version, name)
  }
}
