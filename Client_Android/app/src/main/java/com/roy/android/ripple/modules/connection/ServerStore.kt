package com.roy.android.ripple.modules.connection

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.util.Base64
import com.roy.android.ripple.core.RippleCore
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.util.Locale
import java.util.UUID

internal data class ServerSettings(val ip: String = "", val port: String = "7443", val fingerprint: String? = null)

internal class Endpoint(val ip: String, val port: Int, val ca: ByteArray, val device: ByteArray)

internal class ServerStore(private val context: Context) {
  data class Certificate(val pem: String, val fingerprint: String)
  class Probe(val status: Int, val endpoint: Endpoint)

  private companion object {
    const val MAX_CERTIFICATE_SIZE = 64 * 1024
    const val BEGIN = "-----BEGIN CERTIFICATE-----"
    const val END = "-----END CERTIFICATE-----"
    const val PREF_CA = "ca_pem"
    const val PREF_IP = "server_ip"
    const val PREF_PORT = "server_port"
    const val PREF_DEVICE = "device_id"
  }

  private val preferences by lazy { context.getSharedPreferences("connection", Context.MODE_PRIVATE) }

  fun load(): ServerSettings {
    val defaults = ServerSettings()
    return preferences.run {
      ServerSettings(
        getString(PREF_IP, null) ?: defaults.ip,
        getString(PREF_PORT, null) ?: defaults.port,
        getString(PREF_CA, null)?.let(::fingerprint)
      )
    }
  }

  private fun fingerprint(pem: String): String {
    // Accept a single public CA certificate, never a bundle that could also include a private key.
    require(pem.startsWith(BEGIN) && pem.endsWith(END))
    val body = pem.removePrefix(BEGIN).removeSuffix(END).filterNot { it.isWhitespace() }
    val der = Base64.decode(body, Base64.DEFAULT)
    require(body == Base64.encodeToString(der, Base64.NO_WRAP))
    val certificate = CertificateFactory.getInstance("X.509").generateCertificate(der.inputStream()) as X509Certificate
    require(0 <= certificate.basicConstraints && certificate.encoded.contentEquals(der))
    return MessageDigest.getInstance("SHA-256").digest(der).joinToString(":") { String.format(Locale.ROOT, "%02X", it) }
  }

  fun readCA(uri: Uri): Certificate {
    require(ContentResolver.SCHEME_CONTENT == uri.scheme)
    val bytes = ByteArrayOutputStream()
    requireNotNull(context.contentResolver.openInputStream(uri)).use { input ->
      val buffer = ByteArray(4096)
      while (true) {
        val length = input.read(buffer)
        if (0 > length) {
          break
        }
        require(0 < length && MAX_CERTIFICATE_SIZE >= bytes.size() + length)
        bytes.write(buffer, 0, length)
      }
    }
    val pem = bytes.toString(Charsets.US_ASCII.name()).trim()
    return Certificate(pem, fingerprint(pem))
  }

  fun saveCA(certificate: Certificate) {
    check(preferences.edit().putString(PREF_CA, certificate.pem).commit())
  }

  fun removeCA() {
    check(preferences.edit().remove(PREF_CA).commit())
  }

  fun endpoint(): Endpoint? = preferences.run {
    val pem = getString(PREF_CA, null) ?: return@run null
    val ip = getString(PREF_IP, null) ?: return@run null
    val port = getString(PREF_PORT, null)?.toIntOrNull() ?: return@run null
    val device = getString(PREF_DEVICE, null) ?: return@run null
    Endpoint(ip, port, pem.toByteArray(Charsets.US_ASCII), Base64.decode(device, Base64.NO_WRAP))
  }

  fun probe(ip: String, port: Int): Probe {
    val pem = checkNotNull(preferences.getString(PREF_CA, null))
    val device = preferences.getString(PREF_DEVICE, null)?.let { Base64.decode(it, Base64.NO_WRAP) } ?: UUID.randomUUID().let {
      ByteBuffer.allocate(16).putLong(it.mostSignificantBits).putLong(it.leastSignificantBits).array()
    }
    check(16 == device.size)
    val endpoint = Endpoint(ip, port, pem.toByteArray(Charsets.US_ASCII), device)
    return Probe(RippleCore.probe(ip, port, endpoint.ca, device), endpoint)
  }

  fun save(probe: Probe) {
    check(RippleCore.OK == probe.status)
    val endpoint = probe.endpoint
    check(preferences.edit()
      .putString(PREF_DEVICE, Base64.encodeToString(endpoint.device, Base64.NO_WRAP))
      .putString(PREF_IP, endpoint.ip)
      .putString(PREF_PORT, endpoint.port.toString())
      .commit())
  }
}
