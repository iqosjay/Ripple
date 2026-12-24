package com.roy.android.ripple.modules.connection

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.util.Base64
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleCore
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.util.Locale
import java.util.UUID

internal data class ServerSettings(
  val ip: String = "",
  val port: String = HostedServer.DEMO_PORT.toString(),
  val importedFingerprint: String? = null,
  val pending: Boolean = false,
  val bundledFingerprint: String? = null,
  val emailFingerprint: String? = null
) {
  val fingerprint: String? get() = HostedServer.trustedCA(ip.trim(), port.toIntOrNull(), importedFingerprint) {
    if (HostedServer.EMAIL_PORT == it) { emailFingerprint } else { bundledFingerprint }
  }
}

internal class Endpoint(val ip: String, val port: Int, val ca: ByteArray, val device: ByteArray)

internal class ServerStore(private val context: Context) {
  data class Certificate(val pem: String, val fingerprint: String)

  private companion object {
    const val MAX_CERTIFICATE_SIZE = 64 * 1024
    const val BEGIN = "-----BEGIN CERTIFICATE-----"
    const val END = "-----END CERTIFICATE-----"
  }

  private val preferences by lazy { context.getSharedPreferences("connection", Context.MODE_PRIVATE) }
  private val addresses by lazy {
    ServerAddresses(preferences) { Base64.encodeToString(newDevice(), Base64.NO_WRAP) }
  }
  private val demoCA by lazy { readBundledCA(R.raw.demo_ca) }
  private val emailCA by lazy { readBundledCA(R.raw.email_ca) }

  private fun readBundledCA(resource: Int) = context.resources.openRawResource(resource).bufferedReader(Charsets.US_ASCII).use { it.readText().trim() }

  private fun trustedCA(ip: String, port: Int) = HostedServer.trustedCA(ip, port, preferences.getString(PREF_CA, null)) {
    if (HostedServer.EMAIL_PORT == it) { emailCA } else { demoCA }
  }

  fun selectHostedServer(demo: Boolean) = addresses.selectHostedServer(demo)

  fun load(): ServerSettings {
    val imported = preferences.getString(PREF_CA, null)?.let(::fingerprint)
    return addresses.load(imported).copy(bundledFingerprint = fingerprint(demoCA), emailFingerprint = fingerprint(emailCA))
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

  fun endpoint(): Endpoint? {
    val active = addresses.active() ?: return null
    val pem = trustedCA(active.ip, active.port) ?: return null
    return Endpoint(active.ip, active.port, pem.toByteArray(Charsets.US_ASCII), Base64.decode(active.device, Base64.NO_WRAP))
  }

  private fun newDevice() = UUID.randomUUID().let {
    ByteBuffer.allocate(16).putLong(it.mostSignificantBits).putLong(it.leastSignificantBits).array()
  }

  fun probe(ip: String, port: Int): Int {
    val pem = trustedCA(ip, port) ?: return RippleCore.INVALID_INPUT
    // A temporary target must never receive the signed-in device identifier.
    return RippleCore.probe(ip, port, pem.toByteArray(Charsets.US_ASCII), newDevice())
  }

  fun saveAddress(ip: String, port: Int, signedIn: Boolean): Boolean {
    checkNotNull(trustedCA(ip, port))
    return addresses.saveAddress(ip, port, signedIn)
  }

  fun activatePending() = addresses.activatePending()
}
