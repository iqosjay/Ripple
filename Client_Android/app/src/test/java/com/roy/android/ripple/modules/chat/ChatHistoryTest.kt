package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DemoClient.Update
import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.core.sqlite.SQLiteException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.nio.ByteBuffer
import javax.crypto.spec.SecretKeySpec

class ChatHistoryTest {
  @get:Rule val directory = TemporaryFolder()
  private val history = ChatHistory { directory.root }
  private val file get() = File(directory.root, "chat-v1.sqlite")
  private val endpoint = fixtureEndpoint()
  private val account = 1001
  private val key = SecretKeySpec(ByteArray(32) { 1 }, "AES")

  private fun message(sequence: Long, text: String, id: Long = sequence) = Update(sequence, textMessage(id, text), 0, 0, null)

  @Before
  fun loadBridge() {
    val path = System.getenv("RIPPLE_TEST_SQLITE_LIBRARY")
    assumeTrue("Set RIPPLE_TEST_SQLITE_LIBRARY to the host JNI library", !path.isNullOrEmpty())
    System.load(requireNotNull(path))
  }

  @After
  fun close() {
    history.release(erase = false).get()
  }

  private fun restart(): HistorySnapshot {
    close()
    return runBlocking { history.restore(account, endpoint, key) }
  }

  private fun execute(sql: String) {
    close()
    SQLiteDatabase.open(file.absolutePath).use { it.execute(sql) }
  }

  @Test
  fun offlineRestartResumesOnlyAfterDurableRows() {
    val marker = "fixture-never-in-sqlite"
    assertEquals(0L, restart().sequence)
    runBlocking {
      var sequence = 0L
      while (4103L > sequence) {
        val batch = Array(minOf(64, 4103 - sequence.toInt())) { message(sequence + it + 1, marker) }
        sequence = history.append(sequence, batch).sequence
      }
    }
    val saved = restart()
    assertEquals(4103L, saved.sequence)
    assertEquals(4103, saved.messages.size)
    saved.messages.forEachIndexed { index, message ->
      assertEquals(index + 1L, message.id)
      assertEquals(marker, message.text)
    }
    assertFalse(file.readBytes().toString(Charsets.ISO_8859_1).contains(marker))
    runBlocking { history.append(saved.sequence, arrayOf(message(4104, "next"))) }
    assertEquals(4104L, restart().sequence)
  }

  @Test
  fun mixedEventsKeepReceiptsIndependentAndDoNotResurrectDeletedRows() {
    restart()
    val before = runBlocking {
      history.append(0, arrayOf(message(1, "alpha", 101), message(2, "beta", 102), message(3, "gamma", 103)))
    }
    val read = runBlocking {
      history.append(3, arrayOf(Update(4, null, 103, account, null), Update(5, null, 101, account, null), Update(6, null, 103, account, null)))
    }
    assertSame(before.messages[1], read.messages[1])
    assertFalse(before.messages.any { it.isRead })
    assertEquals(listOf(true, false, true), read.messages.map { it.isRead })
    val saved = restart()
    assertEquals(6L, saved.sequence)
    assertEquals(listOf(true, false, true), saved.messages.map { it.isRead })
    runBlocking {
      history.append(6, arrayOf(
        Update(7, null, 0, 0, longArrayOf(101, 103)),
        Update(8, null, 0, 0, null),
        Update(9, null, 0, 0, longArrayOf(103))
      ))
    }
    val removed = restart()
    assertEquals(9L, removed.sequence)
    assertEquals(102L, removed.messages.single().id)
    assertThrows(IllegalArgumentException::class.java) {
      runBlocking { history.append(9, arrayOf(message(10, "stale", 103))) }
    }
    val appended = runBlocking { history.append(9, arrayOf(message(10, "fresh", 104))) }
    assertEquals(listOf(102L, 104L), appended.messages.map { it.id })
  }

  @Test
  fun pendingDeleteIsDurableHiddenAndKeepsOneOperationUntilConfirmation() {
    restart()
    val own = ChatMessage(41, 100, account, "mine".toByteArray(), null, 0, 0, 0, 0, null, null, false)
    runBlocking { history.append(0, arrayOf(Update(1, own, 0, 0, null), message(2, "theirs", 42))) }
    assertThrows(IllegalArgumentException::class.java) {
      runBlocking { history.enqueueDelete(42, true) }
    }
    val hidden = runBlocking { history.enqueueDelete(41, true) }
    val operation = hidden.pendingDeletes.single().operation
    assertEquals(42L, hidden.messages.single().id)
    val pending = restart()
    assertTrue(pending.revision > hidden.revision)
    assertEquals(2L, pending.sequence)
    assertTrue(pending.pendingDeletes.single().forEveryone)
    assertArrayEquals(operation, pending.pendingDeletes.single().operation)
    val repeated = runBlocking { history.enqueueDelete(41, false) }
    assertArrayEquals(operation, repeated.pendingDeletes.single().operation)
    val updated = runBlocking { history.append(2, arrayOf(Update(3, null, 41, 1002, null))) }
    assertEquals(42L, updated.messages.single().id)
    val restored = runBlocking { history.cancelDelete(41) }
    assertTrue(restored.messages.first().isRead)
    assertTrue(restored.pendingDeletes.isEmpty())
    runBlocking {
      history.enqueueDelete(42, false)
      history.append(3, arrayOf(Update(4, null, 0, 0, longArrayOf(42))))
      history.enqueueDelete(42, false)
    }
    val confirmed = restart()
    assertEquals(41L, confirmed.messages.single().id)
    assertTrue(confirmed.pendingDeletes.isEmpty())
    assertEquals(4L, confirmed.sequence)
  }

  @Test
  fun redactedHistoryMayContainOnlyTombstonesAndSuppressedEvents() {
    restart()
    runBlocking {
      history.append(0, arrayOf(Update(1, null, 0, 0, longArrayOf(31)), Update(2, null, 0, 0, null)))
    }
    val saved = restart()
    assertTrue(saved.messages.isEmpty())
    assertEquals(2L, saved.sequence)
    runBlocking { history.append(2, arrayOf(message(3, "new", 32))) }
    assertEquals(32L, restart().messages.single().id)
  }

  @Test
  fun originalCheckpointOpensOfflineAndUpgradesOnTheNextCommit() {
    restart()
    runBlocking { history.append(0, arrayOf(message(1, "legacy"))) }
    close()
    val cipher = StorageCipher(key, "ripple.chat.v1", account, endpoint)
    val legacy = cipher.seal(ByteBuffer.allocate(8).putLong(1).array(), 0)
    SQLiteDatabase.open(file.absolutePath).use { it.execute("UPDATE history SET sealed=? WHERE id=0", legacy) }
    val saved = restart()
    assertEquals(1L, saved.sequence)
    assertFalse(saved.messages.single().isRead)
    runBlocking { history.append(1, arrayOf(Update(2, null, 1, account, null))) }
    assertTrue(restart().messages.single().isRead)
  }

  @Test
  fun abortOnCheckpointRollsBackMessageAndCursorTogether() {
    restart()
    runBlocking { history.append(0, arrayOf(message(1, "one"))) }
    execute("CREATE TRIGGER stop BEFORE UPDATE ON history WHEN old.id=0 BEGIN SELECT RAISE(ABORT, 'fixture'); END")
    val previous = restart()
    assertThrows(SQLiteException::class.java) {
      runBlocking { history.append(previous.sequence, arrayOf(message(2, "two"), message(3, "three"))) }
    }
    assertThrows(SQLiteException::class.java) {
      runBlocking { history.append(previous.sequence, arrayOf(Update(2, null, 1, account, null), Update(3, null, 0, 0, longArrayOf(1)))) }
    }
    assertThrows(SQLiteException::class.java) {
      runBlocking { history.enqueueDelete(1, false) }
    }
    val afterFailure = restart()
    assertEquals(1L, afterFailure.sequence)
    assertEquals(1L, afterFailure.messages.single().id)
    assertFalse(afterFailure.messages.single().isRead)
    assertTrue(afterFailure.pendingDeletes.isEmpty())
    execute("DROP TRIGGER stop")
    restart()
    runBlocking { history.append(1, arrayOf(message(2, "two"))) }
    assertEquals(2L, restart().sequence)
  }

  @Test
  fun staleBatchesAndGapsCannotAdvanceTheCursor() {
    restart()
    runBlocking { history.append(0, arrayOf(message(1, "one"))) }
    assertThrows(IllegalStateException::class.java) {
      runBlocking { history.append(0, arrayOf(message(1, "replay"))) }
    }
    assertThrows(IllegalArgumentException::class.java) {
      runBlocking { history.append(1, arrayOf(message(2, "two"), message(4, "skip"))) }
    }
    assertEquals("one", restart().messages.single().text)
  }

  @Test
  fun damagedRecordsNeverPublishAPartialHistory() {
    for (fault in listOf(
      "UPDATE history SET sealed=zeroblob(length(sealed)) WHERE id=2",
      "UPDATE history SET sealed=zeroblob(8192) WHERE id=0",
      "PRAGMA user_version=0",
      "DROP TABLE history",
      "DELETE FROM history WHERE id=1",
      "DELETE FROM history WHERE id=2"
    )) {
      restart()
      runBlocking { history.append(0, arrayOf(message(1, "one"), message(2, "two"))) }
      execute(fault)
      val saved = restart()
      assertEquals(0L, saved.sequence)
      assertTrue(saved.messages.isEmpty())
    }
    close()
    file.writeBytes(ByteArray(8192) { 17 })
    assertEquals(0L, restart().sequence)
  }

  @Test
  fun replacementAndLogoutClearPreviousRows() {
    restart()
    runBlocking { history.append(0, arrayOf(message(1, "old"))) }
    val replacement = SecretKeySpec(ByteArray(32) { 2 }, "AES")
    runBlocking {
      assertTrue(history.restore(account, endpoint, replacement).messages.isEmpty())
      history.append(0, arrayOf(message(1, "new")))
    }
    history.release(erase = true).get()
    assertFalse(file.exists())
    assertTrue(restart().messages.isEmpty())
  }

  @Test
  fun sqlBridgeRejectsCrossThreadUseAndInvalidatesOpenStatements() {
    val database = SQLiteDatabase.open(":memory:")
    val statement = database.compile("SELECT 1")
    database.use {
      assertThrows(IllegalStateException::class.java) {
        runBlocking { withContext(Dispatchers.Default) { statement.step() } }
      }
      assertTrue(statement.step())
    }
    assertThrows(IllegalStateException::class.java) { statement.step() }
  }
}
