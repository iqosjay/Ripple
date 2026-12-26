package com.roy.android.ripple.modules.chat

import java.io.File
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ReadingPositionTest {
  @Test
  fun deletedAnchorUsesNextRowOrLastRemainingRow() {
    val ids = listOf(3L, 7L, 11L)
    assertEquals(1, ReadingPosition(7, -5).resolve(ids))
    assertEquals(1, ReadingPosition(6, -5).resolve(ids))
    assertEquals(2, ReadingPosition(12, -5).resolve(ids))
    assertEquals(0, ReadingPosition(1, -5).resolve(ids))
  }
}

class ChatHistoryTest {
  @get:Rule val directory = TemporaryFolder()
  private val history = ChatHistory { directory.root }
  private val key = SecretKeySpec(ByteArray(32) { 1 }, "AES")
  private val value = ReadingPosition(508, -32)

  @Before
  fun open() {
    val path = System.getenv("RIPPLE_TEST_SQLITE_LIBRARY")
    assumeTrue("Set RIPPLE_TEST_SQLITE_LIBRARY to the host JNI library", !path.isNullOrEmpty())
    System.load(requireNotNull(path))
    restart()
  }

  private fun restart(account: Int = 10010) {
    history.release(false).get()
    runBlocking { history.open(account, fixtureEndpoint(), key) }
  }

  @After
  fun close() {
    history.release(false).get()
  }

  @Test
  fun privateAndGroupPositionsSurviveRestartIndependently() {
    history.remember(10011, value)
    history.remember(-10011, ReadingPosition(45, 0))
    restart()
    assertEquals(value, history[10011])
    assertEquals(45L, history[-10011]?.message)
    history.remember(10011, null)
    restart()
    assertNull(history[10011])
    assertEquals(45L, history[-10011]?.message)
  }

  @Test
  fun logoutAndRevocationRemovePositions() {
    history.remember(10011, value)
    history.remember(-10011, value)
    history.retain { 0 < it }
    restart()
    assertNull(history[-10011])
    assertEquals(value, history[10011])
    history.release(true).get()
    assertFalse(File(directory.root, "positions.sqlite").exists())
  }

  @Test
  fun anotherIdentityCannotRestoreSavedPositions() {
    history.remember(10011, value)
    restart(10012)
    assertNull(history[10011])
  }
}
