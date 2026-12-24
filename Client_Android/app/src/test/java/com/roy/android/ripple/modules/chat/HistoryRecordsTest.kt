package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.modules.connection.Endpoint
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.security.MessageDigest
import javax.crypto.BadPaddingException
import javax.crypto.Cipher
import javax.crypto.spec.SecretKeySpec

internal fun fixtureEndpoint(
  ip: String = "127.0.0.1",
  port: Int = 7443,
  ca: ByteArray = byteArrayOf(1, 2, 3),
  device: ByteArray = ByteArray(16)
) = Endpoint(ip, port, ca, device)

internal fun textMessage(id: Long, text: String) = ChatMessage(id, 1730000000000L + id, 1002, text.toByteArray(), null, 0, 0, 0, 0, null, null, false)

class HistoryRecordsTest {
  private fun seal(message: ChatMessage) = records.seal(HistoryRow(message))
  private val key = SecretKeySpec(ByteArray(32) { it.toByte() }, "AES")
  private val endpoint = fixtureEndpoint()
  private val account = 10502
  private val access = ByteArray(32) { 1 }
  private val refresh = ByteArray(32) { 2 }
  private val envelope = SessionEnvelope(key, account, endpoint)
  private val records = HistoryRecords(key, account, endpoint)

  @Test
  fun oldEnvelopeUpgradeKeepsRefreshAttemptAndTokens() {
    val operation = newOperationId()
    val binding = MessageDigest.getInstance("SHA-256").run {
      update("ripple.demo.session.v1:$account:127.0.0.1:7443:".toByteArray())
      update(endpoint.device)
      digest(endpoint.ca)
    }
    val legacy = Cipher.getInstance("AES/GCM/NoPadding").run {
      init(Cipher.ENCRYPT_MODE, key)
      updateAAD(binding)
      iv + doFinal(access + refresh + operation)
    }
    val previous = envelope.load(legacy)
    val upgraded = envelope.load(requireNotNull(previous.upgrade))
    assertArrayEquals(access, upgraded.access)
    assertArrayEquals(refresh, upgraded.refresh)
    assertArrayEquals(operation, upgraded.operation)
    assertEquals(previous.historyKey, upgraded.historyKey)
    assertNull(upgraded.upgrade)
  }

  @Test
  fun refreshPreservesHistoryKeyAndNewLoginReplacesIt() {
    val first = envelope.load(envelope.seal(access, refresh))
    val rotated = envelope.load(envelope.seal(refresh, access, first.historyKey))
    assertEquals(first.historyKey, rotated.historyKey)
    assertFalse(first.operation.contentEquals(rotated.operation))
    val second = envelope.load(envelope.seal(access, refresh))
    assertNotEquals(first.historyKey, second.historyKey)
  }

  @Test
  fun historyAndCredentialsRejectAnotherScope() {
    val session = envelope.seal(access, refresh)
    val sealed = seal(textMessage(42, "one"))
    val scopes = listOf(
      account + 1 to endpoint,
      account to fixtureEndpoint(ip = "127.0.0.2"),
      account to fixtureEndpoint(port = 7444),
      account to fixtureEndpoint(ca = byteArrayOf(3, 2, 1)),
      account to fixtureEndpoint(device = ByteArray(16) { 1 })
    )
    for ((other, address) in scopes) {
      assertThrows(BadPaddingException::class.java) { SessionEnvelope(key, other, address).load(session) }
      assertThrows(BadPaddingException::class.java) { HistoryRecords(key, other, address).open(42, sealed) }
    }
  }

  @Test
  fun rejectsTamperingReorderingAndCursorSubstitution() {
    val message = textMessage(9, "合成\n🍏".repeat(128))
    val sealed = seal(message)
    assertEquals(message.text, records.open(9, sealed).message.text)
    assertFalse(sealed.contentEquals(seal(message)))
    assertThrows(BadPaddingException::class.java) { records.open(8, sealed) }
    assertThrows(BadPaddingException::class.java) { records.state(sealed) }
    assertThrows(BadPaddingException::class.java) { records.open(9, records.checkpoint(HistoryCheckpoint(9, 2, 20))) }
    sealed[sealed.lastIndex] = sealed.last().inc()
    assertThrows(BadPaddingException::class.java) { records.open(9, sealed) }
    assertThrows(IllegalArgumentException::class.java) { records.open(9, ByteArray(10)) }
  }

  @Test
  fun restoresOnlyValidatedTextAndMediaMetadata() {
    val file = newOperationId()
    val sha = ByteArray(32) { it.toByte() }
    val messages = listOf(
      ChatMessage(1, 12, account, null, "image/jpeg".toByteArray(), 4096, 128, 0, 100, file, sha, true),
      ChatMessage(2, 12, account, null, "audio/mp4".toByteArray(), 0, 0, 899, 100, file, sha, true),
      ChatMessage(3, 12, account, null, "video/mp4".toByteArray(), 0, 0, 0, 100, file, sha, true)
    )
    for (message in messages) {
      val row = records.open(message.id, seal(message)).message
      assertTrue(row.isRead)
      assertEquals(account, row.sender)
      assertEquals(message.time, row.time)
      assertEquals(message.mimeType, row.mimeType)
      assertEquals(message.width, row.width)
      assertEquals(message.height, row.height)
      assertEquals(message.durationMs, row.durationMs)
      assertEquals(message.sizeBytes, row.sizeBytes)
      assertArrayEquals(file, row.idFile)
      assertArrayEquals(sha, row.sha256)
    }
    assertThrows(IllegalArgumentException::class.java) { seal(textMessage(0, "zero")) }
    assertThrows(IllegalArgumentException::class.java) { seal(textMessage(1, "x".repeat(4097))) }
    assertThrows(IllegalArgumentException::class.java) {
      seal(ChatMessage(4, 12, account, null, "image/jpeg".toByteArray(), 10, 10, 0, 100, null, sha, false))
    }
  }
}
