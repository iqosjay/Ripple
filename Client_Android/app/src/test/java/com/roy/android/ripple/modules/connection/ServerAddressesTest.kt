package com.roy.android.ripple.modules.connection

import android.content.SharedPreferences
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Proxy

class ServerAddressesTest {
  private val values = mutableMapOf(
    "server_ip" to "192.0.2.1",
    "server_port" to "7443",
    "device_id" to "original-device",
    "ca_pem" to "original-ca"
  )

  // Each open gets a fresh store and editor. Only committed preference entries survive a simulated restart.
  private fun openStore(newDevice: () -> String = { error("Unexpected device replacement") }): ServerAddresses {
    val changes = mutableMapOf<String, String?>()
    val interfaces = arrayOf(SharedPreferences::class.java, SharedPreferences.Editor::class.java)
    val preferences = Proxy.newProxyInstance(javaClass.classLoader, interfaces) { proxy, method, arguments ->
      val args = arguments.orEmpty()
      when (method.name) {
        "getAll"                -> values.toMap()
        "getString"             -> values[args[0] as String] ?: args[1]
        "contains"              -> values.containsKey(args[0] as String)
        "edit"                  -> proxy
        "putString", "remove"   -> {
          changes[args[0] as String] = args.getOrNull(1) as? String
          proxy
        }
        "commit", "apply"       -> {
          for ((key, value) in changes) {
            if (null == value) {
              values.remove(key)
            } else {
              values[key] = value
            }
          }
          changes.clear()
          true
        }
        else                    -> error("Unexpected preference method: ${method.name}")
      }
    } as SharedPreferences
    return ServerAddresses(preferences, newDevice)
  }

  private fun assertActive(store: ServerAddresses, ip: String, port: Int) {
    val active = checkNotNull(store.active())
    assertEquals(ip, active.ip)
    assertEquals(port, active.port)
    assertEquals("original-device", active.device)
    assertEquals("original-ca", values["ca_pem"])
  }

  @Test
  fun signedInRestartDisplaysSavedAddressButRetainsTheSessionEndpoint() {
    val store = openStore()
    assertTrue(store.saveAddress("192.0.2.2", 8443, signedIn = true))
    assertActive(store, "192.0.2.1", 7443)
    val restarted = openStore()
    assertEquals(ServerSettings("192.0.2.2", "8443", "fingerprint", pending = true), restarted.load("fingerprint"))
    assertActive(restarted, "192.0.2.1", 7443)
  }

  @Test
  fun logoutActivatesOnlyTheLatestEditIncludingAPortOnlyChange() {
    val store = openStore()
    assertTrue(store.saveAddress("192.0.2.2", 7443, signedIn = true))
    assertTrue(store.saveAddress("192.0.2.1", 9443, signedIn = true))
    assertActive(store, "192.0.2.1", 7443)
    store.activatePending()
    assertActive(store, "192.0.2.1", 9443)
    assertEquals(ServerSettings("192.0.2.1", "9443"), openStore().load(null))
  }

  @Test
  fun signedOutStartupCompletesAnInterruptedLogoutOnlyOnce() {
    assertTrue(openStore().saveAddress("192.0.2.3", 8443, signedIn = true))
    val restarted = openStore()
    restarted.activatePending()
    assertActive(restarted, "192.0.2.3", 8443)
    assertFalse(restarted.load(null).pending)
    val next = openStore()
    next.activatePending()
    assertActive(next, "192.0.2.3", 8443)
  }

  @Test
  fun savingTheOriginalAddressCancelsAPendingSwitch() {
    val original = values.toMap()
    assertTrue(openStore().saveAddress("192.0.2.2", 8443, signedIn = true))
    assertFalse(openStore().saveAddress("192.0.2.1", 7443, signedIn = true))
    assertFalse(openStore().load(null).pending)
    openStore().activatePending()
    assertEquals(original, values)
  }

  @Test
  fun signedOutSaveImmediatelySupersedesPendingSettings() {
    val store = openStore()
    assertTrue(store.saveAddress("192.0.2.2", 8443, signedIn = true))
    assertFalse(store.saveAddress("192.0.2.3", 9443, signedIn = false))
    assertEquals(ServerSettings("192.0.2.3", "9443"), store.load(null))
    openStore().activatePending()
    assertActive(openStore(), "192.0.2.3", 9443)
  }

  @Test
  fun freshInstallCanConnectWithoutSavingAndKeepsItsDeviceAcrossServerChanges() {
    values.clear()
    val store = openStore { "first-device" }
    assertEquals(ServerSettings(DemoServer.IP, DemoServer.PORT.toString()), store.load(null))
    val active = checkNotNull(openStore().active())
    assertEquals(DemoServer.ADDRESS, "${active.ip}:${active.port}")
    assertEquals("first-device", active.device)
    assertFalse(store.saveAddress("192.0.2.1", 7443, signedIn = false))
    assertFalse(openStore().saveAddress("192.0.2.2", 8443, signedIn = false))
    assertEquals("first-device", checkNotNull(openStore().active()).device)
    assertFalse(values.containsKey("ca_pem"))
  }

  @Test
  fun partialConfigurationNeverFallsBackToTheHostedServer() {
    values.remove("server_ip")
    val before = values.toMap()
    assertNull(openStore().active())
    assertEquals(before, values)
  }

  @Test
  fun builtInCertificateIsAvailableOnlyForTheExactDeployment() {
    val settings = ServerSettings(DemoServer.IP, DemoServer.PORT.toString(), bundledFingerprint = "bundled")
    assertEquals("bundled", settings.fingerprint)
    assertNull(settings.copy(ip = "192.0.2.1").fingerprint)
    assertNull(settings.copy(port = "8443").fingerprint)
    assertNull(settings.copy(port = "").fingerprint)
    assertNull(DemoServer.trustedCA("192.0.2.1", DemoServer.PORT, null) { error("Unexpected built-in trust") })
    assertNull(DemoServer.trustedCA(DemoServer.IP, 8443, null) { error("Unexpected built-in trust") })
  }

  @Test
  fun explicitTrustTakesPrecedenceUntilRemoved() {
    val settings = ServerSettings(DemoServer.IP, DemoServer.PORT.toString(), "manual", bundledFingerprint = "bundled")
    assertEquals("manual", settings.fingerprint)
    assertEquals("manual", settings.copy(ip = "192.0.2.1").fingerprint)
    assertEquals("manual", DemoServer.trustedCA(DemoServer.IP, DemoServer.PORT, "manual") { error("Unexpected fallback") })
    assertEquals("bundled", settings.copy(importedFingerprint = null).fingerprint)
    assertNull(settings.copy(ip = "192.0.2.1", importedFingerprint = null).fingerprint)
  }
}
