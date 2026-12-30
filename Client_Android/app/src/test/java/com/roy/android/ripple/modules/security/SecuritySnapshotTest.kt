package com.roy.android.ripple.modules.security

import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SecuritySnapshotTest {
  private fun frame(platform: Int = 1): ByteArray {
    val stream = ByteArrayOutputStream()
    DataOutputStream(stream).use {
      it.writeByte(platform)
      it.writeByte(2)
      for (id in listOf(1, 6)) {
        it.writeByte(id)
        it.writeLong(9000000000L)
        it.writeBytes(id.toString().repeat(64))
      }
      it.writeByte(1)
      it.writeBytes("A".repeat(32))
      it.writeByte(1)
      it.writeByte(6)
      it.writeByte(1)
      it.writeLong(9000000000L)
      it.writeLong(9000600000L)
      it.writeLong(0L)
      it.writeBytes("1334 F331 1A96")
    }
    return stream.toByteArray()
  }

  @Test
  fun decodePreservesTicketAndDeviceBinding() {
    val snapshot = SecuritySnapshot.decode(frame())
    assertEquals(listOf(1, 6), snapshot.devices.map { it.platform })
    val request = snapshot.tickets.single()
    assertTrue(request.incoming)
    assertTrue(request.pending)
    assertEquals(6, request.other)
    assertEquals("1334 F331 1A96", request.code)
    assertEquals(9000600000L, request.expires)
    assertFalse(request.copy(state = 3).pending)
    assertFalse(request.copy(source = 6, target = 1).incoming)
  }

  @Test
  fun alreadyReceivedBatchesRemainReadableAfterCancellation() {
    val request = SecuritySnapshot.decode(frame()).tickets.single().copy(source = 6, target = 1, count = 2L)
    for (state in 3..5) {
      assertTrue(request.copy(state = state).hasReceivedHistory)
    }
    assertFalse(request.copy(state = 2).hasReceivedHistory)
    assertFalse(request.copy(state = 4, count = 0L).hasReceivedHistory)
    assertFalse(request.copy(state = 3, source = 1, target = 6).hasReceivedHistory)
  }

  @Test
  fun malformedSnapshotsNeverOfferAnApproval() {
    val data = frame()
    for (invalid in listOf(data.copyOf(data.size - 1), data + 0.toByte(), frame(6))) {
      assertTrue(runCatching { SecuritySnapshot.decode(invalid) }.isFailure)
    }
  }
}
