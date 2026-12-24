package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.core.sqlite.SQLiteException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import javax.crypto.spec.SecretKeySpec

class ChatHistoryTest {
  @get:Rule val directory = TemporaryFolder()
  private val history = ChatHistory { directory.root }
  private val file get() = File(directory.root, "chat-v1.sqlite")
  private val endpoint = fixtureEndpoint()
  private val account = 1001
  private val key = SecretKeySpec(ByteArray(32) { 1 }, "AES")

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
        val batch = Array(minOf(64, 4103 - sequence.toInt())) { textMessage(sequence + it + 1, marker) }
        sequence = history.append(sequence, batch)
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
    runBlocking { history.append(saved.sequence, arrayOf(textMessage(4104, "next"))) }
    assertEquals(4104L, restart().sequence)
  }

  @Test
  fun abortOnCheckpointRollsBackMessageAndCursorTogether() {
    restart()
    runBlocking { history.append(0, arrayOf(textMessage(1, "one"))) }
    execute("CREATE TRIGGER stop BEFORE UPDATE ON history WHEN old.id=0 BEGIN SELECT RAISE(ABORT, 'fixture'); END")
    val previous = restart()
    assertThrows(SQLiteException::class.java) {
      runBlocking { history.append(previous.sequence, arrayOf(textMessage(2, "two"), textMessage(3, "three"))) }
    }
    val afterFailure = restart()
    assertEquals(1L, afterFailure.sequence)
    assertEquals(1L, afterFailure.messages.single().id)
    execute("DROP TRIGGER stop")
    restart()
    runBlocking { history.append(1, arrayOf(textMessage(2, "two"))) }
    assertEquals(2L, restart().sequence)
  }

  @Test
  fun staleBatchesAndGapsCannotAdvanceTheCursor() {
    restart()
    runBlocking { history.append(0, arrayOf(textMessage(1, "one"))) }
    assertThrows(IllegalStateException::class.java) {
      runBlocking { history.append(0, arrayOf(textMessage(1, "replay"))) }
    }
    assertThrows(IllegalArgumentException::class.java) {
      runBlocking { history.append(1, arrayOf(textMessage(2, "two"), textMessage(4, "skip"))) }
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
      runBlocking { history.append(0, arrayOf(textMessage(1, "one"), textMessage(2, "two"))) }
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
    runBlocking { history.append(0, arrayOf(textMessage(1, "old"))) }
    val replacement = SecretKeySpec(ByteArray(32) { 2 }, "AES")
    runBlocking {
      assertTrue(history.restore(account, endpoint, replacement).messages.isEmpty())
      history.append(0, arrayOf(textMessage(1, "new")))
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
