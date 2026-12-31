package com.roy.android.ripple.modules.session

import com.roy.android.ripple.modules.connection.fixtureEndpoint
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.storage.StorageCipher
import javax.crypto.BadPaddingException
import javax.crypto.spec.SecretKeySpec
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class HistoryRecordsTest {
  private val key = SecretKeySpec(ByteArray(32) { it.toByte() }, "AES")
  private val endpoint = fixtureEndpoint()
  private val account = 10502
  private val access = ByteArray(32) { 1 }
  private val refresh = ByteArray(32) { 2 }
  private val deviceSecret = ByteArray(32) { 3 }
  private val envelope = SessionEnvelope(key, account, endpoint)
  private val cipher = StorageCipher(key, "positions.v1", account, endpoint)

  @Test
  fun newServiceRejectsBothEarlierCredentialNamespacesAndEnvelopesWithoutHistoryKeys() {
    val payload = access + refresh + newOperationId()
    assertNotEquals("rl", SessionEnvelope.NAMESPACE)
    val current = StorageCipher(key, SessionEnvelope.ALIAS, account, endpoint)
    for (name in listOf("ripple.demo.session.v1", "ripple.rl.session", "ripple.rl1.session", "ripple.rl1e2ee.session")) {
      val previous = StorageCipher(key, name, account, endpoint)
      assertThrows(BadPaddingException::class.java) { envelope.load(previous.seal(payload + key.encoded)) }
    }
    assertThrows(IllegalArgumentException::class.java) { envelope.load(current.seal(payload)) }
    assertThrows(IllegalArgumentException::class.java) { envelope.load(current.seal(payload + key.encoded)) }
    assertThrows(IllegalArgumentException::class.java) { envelope.seal(access, refresh, ByteArray(31)) }
  }

  @Test
  fun refreshPreservesDeviceAndHistoryKeysAndNewLoginReplacesBoth() {
    val first = envelope.load(envelope.seal(access, refresh, deviceSecret))
    val rotated = envelope.load(envelope.seal(refresh, access, first.deviceSecret, first.historyKey))
    assertEquals(first.historyKey, rotated.historyKey)
    assertTrue(rotated.deviceSecret.contentEquals(deviceSecret))
    assertFalse(first.operation.contentEquals(rotated.operation))
    val second = envelope.load(envelope.seal(access, refresh, ByteArray(32) { 4 }))
    assertNotEquals(first.historyKey, second.historyKey)
    assertFalse(first.deviceSecret.contentEquals(second.deviceSecret))
    first.close()
    for (secret in listOf(first.access, first.refresh, first.operation, first.deviceSecret)) {
      assertTrue(secret.all { 0 == it.toInt() })
    }
    assertTrue(rotated.deviceSecret.contentEquals(deviceSecret))
    rotated.close()
    second.close()
  }

  @Test
  fun historyAndCredentialsRejectAnotherScope() {
    val session = envelope.seal(access, refresh, deviceSecret)
    val sealed = cipher.seal(ByteArray(12), 42)
    val scopes = listOf(
      account + 1 to endpoint,
      account to fixtureEndpoint(ip = "127.0.0.2"),
      account to fixtureEndpoint(port = 7444),
      account to fixtureEndpoint(ca = byteArrayOf(3, 2, 1)),
      account to fixtureEndpoint(device = ByteArray(16) { 1 })
    )
    for ((other, address) in scopes) {
      assertThrows(BadPaddingException::class.java) { SessionEnvelope(key, other, address).load(session) }
      assertThrows(BadPaddingException::class.java) { StorageCipher(key, "positions.v1", other, address).open(sealed, 42) }
    }
  }

  @Test
  fun cursorRejectsTamperingAndSubstitution() {
    val bytes = cipher.seal(ByteArray(12) { 2 }, 42)
    assertEquals(40, bytes.size)
    assertThrows(BadPaddingException::class.java) { cipher.open(bytes, -42) }
    bytes[15] = (bytes[15].toInt() xor 1).toByte()
    assertThrows(BadPaddingException::class.java) { cipher.open(bytes, 42) }
  }
}
