package com.roy.android.ripple.modules.notifications

import android.app.Application
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.connection.ServerStore
import com.roy.android.ripple.modules.session.SessionVault
import com.roy.android.ripple.modules.storage.ChatHistory

// The activity and foreground service share the account and one authenticated socket.
// All ownership transitions are on the main thread. Never retain a host or its views here.
internal class InboxSession(private val app: Application) {
  val servers = ServerStore(app)
  private val preferences = app.getSharedPreferences("notifications", Context.MODE_PRIVATE)
  private val manager = app.getSystemService(NotificationManager::class.java)
  private var session: ChatPresenter? = null
  private var service: InboxService? = null
  private var hosts = 0
  private var starting = false

  val asked get() = preferences.getBoolean("asked", false)
  val enabled get() = preferences.getBoolean("enabled", true)
  val permitted get() = manager.areNotificationsEnabled()
  val running get() = null != service || starting

  fun acquire(): ChatPresenter {
    ++hosts
    return session ?: ChatPresenter(servers, SessionVault(app), ChatHistory { app.noBackupFilesDir }).also { session = it }
  }

  fun release() {
    --hosts
    releaseUnused()
  }

  private fun releaseUnused() {
    if (0 == hosts && !running) {
      session?.close()
      session = null
    }
  }

  fun markAsked() {
    preferences.edit { putBoolean("asked", true) }
  }

  fun enable(value: Boolean) {
    preferences.edit { putBoolean("enabled", value) }
    refresh()
  }

  // Called only from a visible activity, except when disabling the service.
  fun refresh() {
    if (!enabled || !permitted || true != session?.signedIn) {
      stop()
      return
    }
    if (running) {
      return
    }
    starting = true
    try {
      ContextCompat.startForegroundService(app, Intent(app, InboxService::class.java))
    } catch (x: Throwable) {
      starting = false
      releaseUnused()
    }
  }

  fun started(owner: InboxService): ChatPresenter? {
    starting = false
    val chat = session ?: return null
    if (!enabled || !permitted || !chat.signedIn) {
      return null
    }
    service = owner
    chat.background(owner)
    return chat
  }

  fun stopped(owner: InboxService) {
    if (service === owner) {
      session?.background(null)
      service = null
    }
    starting = false
    releaseUnused()
  }

  fun stop() {
    if (running) {
      app.stopService(Intent(app, InboxService::class.java))
      starting = false
    }
  }

  fun handle(action: String?): Int? {
    val room = service?.handle(action)
    service?.cancelIncoming()
    return room
  }
}
