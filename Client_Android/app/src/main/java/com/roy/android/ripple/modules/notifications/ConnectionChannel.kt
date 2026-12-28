package com.roy.android.ripple.modules.notifications

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.annotation.RequiresApi
import com.roy.android.ripple.R

internal object ConnectionChannel {
  // Keep the ID stable so upgrades and service restarts respect the user's choice.
  const val ID = "connection"

  @RequiresApi(Build.VERSION_CODES.O)
  fun create(context: Context) = NotificationChannel(ID, context.getString(R.string.inbox_connection), NotificationManager.IMPORTANCE_LOW)
}
