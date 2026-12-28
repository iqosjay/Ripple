package com.roy.android.ripple.modules.settings

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.PowerManager
import android.provider.Settings
import android.widget.Toast
import com.roy.android.ripple.R

internal object BatterySettings {
  fun row(context: Context): SettingsRow {
    val exempt = try {
      context.getSystemService(PowerManager::class.java)?.isIgnoringBatteryOptimizations(context.packageName)
    } catch (x: Throwable) {
      // Keep the settings shortcut usable when a vendor blocks reading the allowlist.
      null
    }
    val summary = when (exempt) {
      true  -> R.string.battery_exempt
      false -> R.string.battery_optimized
      null  -> R.string.battery_check
    }
    return SettingsRow(R.string.battery_title, summary) { open(context) }
  }

  private fun open(context: Context) {
    // App info exposes the per-app background policy on ColorOS as well as Android's battery controls.
    val details = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
    for (intent in listOf(details, Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))) {
      try {
        context.startActivity(intent)
        return
      } catch (x: Throwable) {
        // Some system images omit or restrict one of the settings activities.
      }
    }
    Toast.makeText(context, R.string.battery_unavailable, Toast.LENGTH_LONG).show()
  }
}
