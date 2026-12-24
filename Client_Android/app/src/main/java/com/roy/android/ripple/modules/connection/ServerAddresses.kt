package com.roy.android.ripple.modules.connection

import android.content.SharedPreferences
import androidx.core.content.edit

internal const val PREF_CA = "ca_pem"

internal object HostedServer {
  const val IP = "139.155.144.91"
  const val DEMO_PORT = 7443
  const val EMAIL_PORT = 7444
  const val DEMO_ADDRESS = "$IP:$DEMO_PORT"
  const val EMAIL_ADDRESS = "$IP:$EMAIL_PORT"

  fun isHosted(ip: String, port: Int?) = IP == ip && (DEMO_PORT == port || EMAIL_PORT == port)

  // An imported CA replaces the default trust root. Never retry a failed TLS check with a second root.
  fun trustedCA(ip: String, port: Int?, imported: String?, bundled: (Int) -> String?): String? {
    if (null != imported) {
      return imported
    }
    return if (null != port && isHosted(ip, port)) { bundled(port) } else { null }
  }
}

internal class ServerAddresses(private val preferences: SharedPreferences, private val newDevice: () -> String) {
  class Active(val ip: String, val port: Int, val device: String)

  private companion object {
    const val PREF_IP = "server_ip"
    const val PREF_PORT = "server_port"
    const val PREF_PENDING_IP = "pending_server_ip"
    const val PREF_PENDING_PORT = "pending_server_port"
    const val PREF_DEVICE = "device_id"
  }

  init {
    // Seed only a fresh installation. Partial manual settings must never silently switch servers.
    if (preferences.all.isEmpty()) {
      preferences.edit {
        putString(PREF_IP, HostedServer.IP)
        putString(PREF_PORT, HostedServer.DEMO_PORT.toString())
        putString(PREF_DEVICE, newDevice())
      }
    }
  }

  private fun pendingAddress(): Pair<String, String>? {
    val snapshot = preferences.all
    val ip = snapshot[PREF_PENDING_IP] as? String ?: return null
    val port = snapshot[PREF_PENDING_PORT] as? String ?: return null
    return ip to port
  }

  fun load(fingerprint: String?): ServerSettings {
    val defaults = ServerSettings()
    val pending = pendingAddress()
    return ServerSettings(
      pending?.first ?: preferences.getString(PREF_IP, null) ?: defaults.ip,
      pending?.second ?: preferences.getString(PREF_PORT, null) ?: defaults.port,
      fingerprint,
      null != pending
    )
  }

  fun active(): Active? {
    val ip = preferences.getString(PREF_IP, null) ?: return null
    val port = preferences.getString(PREF_PORT, null)?.toIntOrNull() ?: return null
    val device = preferences.getString(PREF_DEVICE, null) ?: return null
    return Active(ip, port, device)
  }

  // A manual server or trust root is an explicit deployment choice, even on the same host.
  fun selectHostedServer(demo: Boolean) {
    val current = active() ?: return
    if (!HostedServer.isHosted(current.ip, current.port) || preferences.contains(PREF_CA) || null != pendingAddress()) {
      return
    }
    val port = if (demo) { HostedServer.DEMO_PORT } else { HostedServer.EMAIL_PORT }
    if (port != current.port) {
      saveAddress(current.ip, port, signedIn = false)
    }
  }

  fun saveAddress(ip: String, port: Int, signedIn: Boolean): Boolean {
    val pending = signedIn && (ip != preferences.getString(PREF_IP, null) || port.toString() != preferences.getString(PREF_PORT, null))
    val edit = preferences.edit()
    if (pending) {
      edit.putString(PREF_PENDING_IP, ip).putString(PREF_PENDING_PORT, port.toString())
    } else {
      edit.remove(PREF_PENDING_IP).remove(PREF_PENDING_PORT)
      if (!signedIn) {
        if (!preferences.contains(PREF_DEVICE)) {
          edit.putString(PREF_DEVICE, newDevice())
        }
        edit.putString(PREF_IP, ip).putString(PREF_PORT, port.toString())
      }
    }
    check(edit.commit())
    return pending
  }

  // The vault binds credentials to the active IP and port. Only promote a saved address after the account is cleared.
  fun activatePending() {
    val (ip, port) = pendingAddress() ?: return
    preferences.edit {
      putString(PREF_IP, ip)
      putString(PREF_PORT, port)
      remove(PREF_PENDING_IP)
      remove(PREF_PENDING_PORT)
    }
  }
}
