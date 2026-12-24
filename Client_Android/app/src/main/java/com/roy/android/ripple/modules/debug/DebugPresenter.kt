package com.roy.android.ripple.modules.debug

import android.net.Uri
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleCore
import com.roy.android.ripple.modules.connection.ServerSettings
import com.roy.android.ripple.modules.connection.ServerStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class DebugPresenter(private val store: ServerStore, val signedIn: Boolean) : AutoCloseable {
  interface View {
    fun render(settings: ServerSettings, busy: Boolean, status: Int)
    fun confirmSwitch()
  }

  private val scope = MainScope()
  private var view: View? = null
  private var settings = ServerSettings()
  private var busy = false
  private var status = 0
  private var awaitingChoice = false
  var saving = false
    private set

  init {
    runTask(R.string.server_loading, R.string.server_storage_error) {
      val loaded = withContext(Dispatchers.IO) { store.load() }
      Result(loaded, if (loaded.pending) { R.string.debug_saved_pending } else { 0 })
    }
  }

  fun attach(view: View) {
    this.view = view
    render()
  }

  fun detach() {
    view = null
  }

  override fun close() {
    detach()
    scope.cancel()
  }

  private fun render() {
    view?.let {
      it.render(settings, busy, status)
      if (awaitingChoice) {
        it.confirmSwitch()
      }
    }
  }

  fun choiceHandled() {
    awaitingChoice = false
  }

  fun edit(ip: String, port: String) {
    if (busy || ip == settings.ip && port == settings.port) {
      return
    }
    settings = settings.copy(ip = ip, port = port, pending = false)
    status = 0
    render()
  }

  fun importCA(uri: Uri) {
    if (signedIn) {
      return
    }
    val current = settings
    runTask(R.string.server_loading, R.string.server_ca_invalid) {
      val certificate = withContext(Dispatchers.IO) { store.readCA(uri) }
      save { store.saveCA(certificate) }
      Result(current.copy(importedFingerprint = certificate.fingerprint))
    }
  }

  fun removeCA() {
    if (signedIn) {
      return
    }
    val current = settings
    runTask(R.string.server_loading, R.string.server_storage_error) {
      save { store.removeCA() }
      Result(current.copy(importedFingerprint = null))
    }
  }

  fun permissionDenied() {
    status = R.string.server_permission_denied
    render()
  }

  private fun address(): Pair<String, Int>? {
    if (busy || awaitingChoice) {
      return null
    }
    val current = settings
    val ip = current.ip.trim()
    val port = current.port.toIntOrNull()
    val octets = ip.split('.')
    status = when {
      4 != octets.size || octets.any { !validOctet(it) } -> R.string.server_ip_invalid
      null == port || port !in 1..65535                  -> R.string.server_port_invalid
      null == current.fingerprint                        -> R.string.server_ca_required
      else                                               -> 0
    }
    if (0 != status || null == port) {
      render()
      return null
    }
    return ip to port
  }

  fun saveAddress() {
    val (ip, port) = address() ?: return
    runTask(R.string.debug_saving, R.string.server_storage_error) {
      val pending = save { store.saveAddress(ip, port, signedIn) }
      val saved = settings.copy(ip = ip, port = port.toString(), pending = pending)
      Result(saved, if (pending) { R.string.debug_saved_pending } else { R.string.debug_saved }, pending)
    }
  }

  fun test(requestPermission: () -> Unit, hasPermission: Boolean) {
    val (ip, port) = address() ?: return
    val current = settings
    val octets = ip.split('.')
    if (!hasPermission && localNetwork(octets[0].toInt(), octets[1].toInt())) {
      requestPermission()
      return
    }
    runTask(R.string.server_testing, R.string.server_probe_error) {
      val result = withContext(Dispatchers.IO) { store.probe(ip, port) }
      val message = when (result) {
        RippleCore.OK             -> R.string.server_success
        RippleCore.INVALID_INPUT  -> R.string.server_invalid
        RippleCore.IO_ERROR       -> R.string.server_network_error
        RippleCore.TIMEOUT        -> R.string.server_timeout
        RippleCore.TLS_ERROR      -> R.string.server_tls_error
        RippleCore.PROTOCOL_ERROR -> R.string.server_protocol_error
        else                      -> R.string.server_probe_error
      }
      Result(current.copy(ip = ip, port = port.toString()), message)
    }
  }

  private fun validOctet(text: String): Boolean {
    val value = text.toIntOrNull() ?: return false
    return value in 0..255 && value.toString() == text
  }

  private fun localNetwork(first: Int, second: Int): Boolean =
    10 == first || 172 == first && second in 16..31 || 192 == first && 168 == second ||
      169 == first && 254 == second || 100 == first && second in 64..127

  private data class Result(val settings: ServerSettings, val message: Int = 0, val confirmSwitch: Boolean = false)

  // Leaving the activity cancels unfinished reads and probes. Only the final disk commit is indivisible.
  private suspend fun <T> save(write: () -> T): T {
    saving = true
    return try {
      withContext(Dispatchers.IO) { write() }
    } finally {
      saving = false
    }
  }

  // Captured inputs belong to this request. A recreated activity attaches to the same presenter.
  private fun runTask(progress: Int, error: Int, task: suspend () -> Result) {
    if (busy) {
      return
    }
    busy = true
    status = progress
    render()
    scope.launch {
      try {
        val result = task()
        settings = result.settings
        status = result.message
        awaitingChoice = result.confirmSwitch
      } catch (x: Throwable) {
        if (!isActive) {
          return@launch
        }
        status = error
      }
      busy = false
      render()
    }
  }
}
