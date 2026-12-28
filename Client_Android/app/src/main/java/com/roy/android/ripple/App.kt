package com.roy.android.ripple

import android.app.Application
import com.roy.android.ripple.modules.notifications.InboxSession

class App : Application() {
  internal val inbox by lazy { InboxSession(this) }

  override fun onCreate() {
    super.onCreate()
    System.loadLibrary("ripple")
  }
}
