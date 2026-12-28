package com.roy.android.ripple.modules.settings

import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import android.widget.Toast
import androidx.annotation.RequiresApi
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.notifications.ConnectionChannel

@RequiresApi(Build.VERSION_CODES.O)
internal object ConnectionSettings {
  fun row(context: Context): SettingsRow {
    val importance = try {
      context.getSystemService(NotificationManager::class.java).getNotificationChannel(ConnectionChannel.ID)?.importance
    } catch (x: Throwable) {
      null
    }
    return SettingsRow(R.string.connection_notice_title, summary(importance)) { open(context) }
  }

  internal fun summary(importance: Int?) = when (importance) {
    NotificationManager.IMPORTANCE_NONE -> R.string.connection_notice_hidden
    else                                -> R.string.connection_notice_manage
  }

  private fun open(context: Context) {
    try {
      val manager = context.getSystemService(NotificationManager::class.java)
      // Settings can be opened before the first service start.
      if (null == manager.getNotificationChannel(ConnectionChannel.ID)) {
        manager.createNotificationChannel(ConnectionChannel.create(context))
      }
      context.startActivity(Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
        .putExtra(Settings.EXTRA_CHANNEL_ID, ConnectionChannel.ID))
      return
    } catch (x: Throwable) {
      // Some vendors expose only the app's notification list.
    }
    try {
      context.startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName))
    } catch (x: Throwable) {
      // The same instructions also work if neither settings activity is available.
    }
    Toast.makeText(context, R.string.connection_notice_help, Toast.LENGTH_LONG).show()
  }
}
