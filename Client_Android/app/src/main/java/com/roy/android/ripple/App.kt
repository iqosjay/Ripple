package com.roy.android.ripple

import android.app.Application

class App : Application() {
  override fun onCreate() {
    super.onCreate()
    System.loadLibrary("ripple")
  }
}
