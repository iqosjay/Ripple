package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.DeliveryReply
import com.roy.android.ripple.core.DirectReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.modules.chat.DeliverySync
import com.roy.android.ripple.modules.chat.DirectSync
import com.roy.android.ripple.modules.chat.HistoryPage
import com.roy.android.ripple.modules.chat.HistoryRefresh
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.Outbox
import com.roy.android.ripple.modules.connection.fixtureEndpoint
import com.roy.android.ripple.modules.group.GroupThread
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.security.MessageDigest
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ReadingPositionTest {
  @Test
  fun localEncryptionIssuesRemainDistinctFromUserText() {
    for (issue in listOf(ChatMessage.MISSING_KEY, ChatMessage.INVALID_MESSAGE)) {
      val record = ChatMessage(9, 9000, 10010, null, null, 0, 0, 0, 0, null, null, false, false, null, 0, 1, 0, 0, issue)
      val typed = ChatMessage(9, 9000, 10010, "此设备没有这条消息的密钥".toByteArray(), null, 0, 0, 0, 0, null, null, false)
      assertEquals(0, typed.messageIssue)
      assertFalse(typed.sameContent(record))
      for (full in listOf(true, false)) {
        val buffer = ByteArrayOutputStream()
        DataOutputStream(buffer).use { it.message(record, full) }
        val row = DataInputStream(buffer.toByteArray().inputStream()).use { checkNotNull(it.message(full)) }
        assertTrue(record.sameContent(row))
        assertEquals(issue, row.asRead().messageIssue)
        assertTrue(row.text.isEmpty())
      }
    }
  }

  @Test
  fun callRecordSurvivesHomeAndHistoryCachesAndReceipts() {
    val record = ChatMessage(9, 9000, 10010, null, null, 0, 0, 62500, 0, null, null, false, false, ByteArray(16) { 1 }, 0, 1, 2, 5, 0)
    for (full in listOf(true, false)) {
      val buffer = ByteArrayOutputStream()
      DataOutputStream(buffer).use { it.message(record, full) }
      val row = DataInputStream(buffer.toByteArray().inputStream()).use { checkNotNull(it.message(full)) }
      assertTrue(row.isCall)
      assertFalse(row.isVideo || row.isAudio || row.isImage)
      assertEquals(62500L, row.durationMs)
      assertEquals(2, row.asRead().callKind)
      assertEquals(5, row.asRead().callResult)
      if (full) {
        assertTrue(record.sameContent(row))
      }
    }
  }

  @Test
  fun pendingSendsAreNeverUsedAsHistoryBookmarks() {
    val ids = listOf(3L, 7L, -1L, -2L, -3L)
    assertEquals(1, ReadingPosition(7, -5).resolve(ids))
    assertEquals(1, ReadingPosition(9, -5).resolve(ids))
    assertEquals(-1, ReadingPosition(9, -5).resolve(listOf(-1L)))
  }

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

  private fun text(id: Long, body: String = "Needle-测试-$id") = ChatMessage(
    id, 1700000000000L + id, 10011, body.toByteArray(), null, 0, 0, 0L, 0L, null, null, false, true, ByteArray(16) { id.toByte() }
  )

  @Test
  fun withdrawalBeatsLateHistorySummariesAndMediaAndSurvivesRestart() = runBlocking {
    val snapshot = sample()
    val peer = 10011
    val id = checkNotNull(snapshot.dialogs[peer]).last.id
    val content = text(id)
    val clip = audio(id, jpeg)
    history.saveHome(snapshot)
    history.saveVisible(peer, listOf(content))
    history.saveAttachment(peer, clip, jpeg)
    assertArrayEquals(jpeg, history.attachment(peer, clip))
    val direct = DirectSync({}, { 0L }) {}
    direct.restore(snapshot)
    direct.select(peer, id)
    val page = checkNotNull(history.window(peer, id))
    direct.showCached(peer, page)
    val refresh = HistoryRefresh(history)
    refresh.open()
    refresh.schedule(snapshot)
    val sync = DeliverySync(history, Outbox())
    val reply = DeliveryReply().apply { this.deleted[peer] = longArrayOf(id) }
    assertTrue(sync.apply(reply, direct, refresh) { assertEquals(mapOf(peer to setOf(id)), it) })
    assertFalse(sync.apply(reply, direct, refresh) { error("Repeated tombstone") })
    assertTrue(direct.messages.isEmpty())
    assertNull(direct.dialogs[peer]?.last)
    direct.showCached(peer, page)
    assertTrue(direct.messages.isEmpty())
    history.saveHome(snapshot)
    history.saveAttachment(peer, clip, jpeg)
    history.saveVisible(peer, page.rows)
    history.storePage(peer, page.rows, 1L..id, HistoryVersion(3, id), history.clearGeneration)
    restart()
    assertNull(history.attachment(peer, clip))
    assertNull(history.window(peer, id))
    assertNull(history.readHome()?.dialogs?.get(peer)?.last)
    assertTrue(history.search("needle", mapOf(peer to 0L), 8).isEmpty())
  }

  @Test
  fun echoRetirementRequiresTheMatchingPersistedRoomSenderAndOperation() = runBlocking {
    val item = text(17)
    val correct = DeliveryReply.Record(10011, DeliveryReply.SENT, 0, ByteArray(16) { 17 }, item)
    val outbox = Outbox()
    val sync = DeliverySync(history, outbox)
    val direct = DirectSync({}, { 0L }, outbox = outbox) {}
    val refresh = HistoryRefresh(history)
    val reply = DeliveryReply().apply { this.records.add(correct) }
    history.saveVisible(10012, listOf(item))
    assertTrue(sync.apply(reply, direct, refresh) {})
    assertEquals(1, outbox.rows(10011, emptyList()).size)
    assertTrue(outbox.pendingAcknowledgments().isEmpty())
    fun row(sender: Int, id: Byte) = ChatMessage(17, 1L, sender, "same".toByteArray(), null, 0, 0, 0, 0, null, null, false, false, ByteArray(16) { id })
    for (other in listOf(row(10010, 17), row(10011, 18))) {
      history.saveVisible(10011, listOf(other))
      assertTrue(history.committed(reply.records).isEmpty())
    }
    history.saveVisible(10011, listOf(item))
    restart()
    assertTrue(sync.apply(reply, direct, refresh) {})
    assertTrue(outbox.rows(10011, emptyList()).isEmpty())
    assertEquals(setOf(item.clientId), outbox.pendingAcknowledgments().keys)
  }

  @Test
  fun delayedLogoutErasesOnlyTheRetiredDeliveryDirectory() = runBlocking {
    val old = File(history.deliveryDirectory)
    assertTrue(old.mkdirs())
    File(old, "journal").writeText("fixture")
    restart()
    assertEquals(old.absolutePath, history.deliveryDirectory)
    val retire = history.retireDelivery()
    history.open(10010, fixtureEndpoint(), SecretKeySpec(ByteArray(32) { 2 }, "AES"))
    val next = File(history.deliveryDirectory)
    assertTrue(next.mkdirs())
    retire()
    assertFalse(old.exists())
    assertTrue(next.isDirectory)
  }

  @Test
  fun searchIsScopedToVisibleTextAndWindowsPreserveReceiptsAfterRestart() = runBlocking {
    val versions = HistoryVersion(102, 100)
    val rows = (1L..100L).map { text(it) }
    assertTrue(history.storePage(10011, rows, 1L..Long.MAX_VALUE, versions, history.clearGeneration))
    history.saveVisible(-10011, listOf(text(9, "Group NEEDLE"), audio(10, jpeg)))
    restart()
    assertEquals(versions, history.versions()?.get(10011))
    val allowed = mapOf(10011 to 96L, -10011 to 0L)
    assertEquals(listOf(100L, 99L, 98L, 97L, 9L), history.search("needle", allowed, 8).map { it.row.id })
    assertEquals(listOf(100L, 99L), history.search("测试", allowed, 2).map { it.row.id })
    assertEquals(-10011, history.search("group", allowed, 1).single().room)
    assertEquals(64, history.window(10011, 0)?.rows?.size)
    val window = checkNotNull(history.window(10011, 40))
    assertTrue(window.newer)
    assertTrue(window.rows[31].sameContent(rows[39]))
    assertNull(history.window(-10011, 40))
    assertFalse(File(directory.root, "positions.sqlite").readBytes().decodeToString().contains("Needle"))
    history.removeAttachment(10011, 9)
    assertNull(history.window(10011, 9))
    assertEquals(9L, history.window(-10011, 9)?.rows?.first()?.id)
    history.clearThrough(10011, 99)
    assertEquals(100L, history.window(10011, 0)?.rows?.single()?.id)
    restart(10012)
    assertNull(history.window(10011, 0))
    assertTrue(history.search("Needle", allowed, 8).isEmpty())
    history.release(true).get()
    restart()
    assertNull(history.window(-10011, 0))
    assertTrue(history.versions().orEmpty().isEmpty())
  }

  @Test
  fun interruptedRefreshRetriesMissingPagesAndClearingDoesNotRefillInFlight() = runBlocking {
    val snapshot = sample()
    val refresh = HistoryRefresh(history)
    refresh.open()
    refresh.schedule(snapshot)
    val head = HistoryPage(RippleClient.OK, listOf(text(8), text(9)), byteArrayOf(4))
    val tail = HistoryPage(RippleClient.OK, listOf(text(2), text(6)), byteArrayOf())
    val seen = mutableListOf<Int>()
    refresh.next { room, _ ->
      seen.add(room)
      head
    }
    assertTrue(history.versions().orEmpty().isEmpty())
    restart()
    refresh.open()
    refresh.schedule(snapshot)
    while (refresh.hasWork && 6 > seen.size) {
      refresh.next { room, cursor ->
        seen.add(room)
        if (cursor.isEmpty()) { head } else { tail }
      }
    }
    assertEquals(5, seen.size)
    assertEquals(2, history.versions()?.size)
    assertEquals(listOf(2L, 6L, 8L, 9L), history.window(-10011, 0)?.rows?.map { it.id })
    refresh.open()
    refresh.schedule(snapshot)
    assertFalse(refresh.hasWork)
    val oldGeneration = history.clearGeneration
    history.clearCache(setOf(CacheKind.MESSAGES))
    assertFalse(history.storePage(10011, head.rows, 8L..9L, null, oldGeneration))
    assertNull(history.window(10011, 0))
    assertEquals(0L, history.storedBytes(CacheKind.MESSAGES))
  }

  @Test
  fun groupMediaDraftAndAttachmentSurviveRestartButNotLeaving() = runBlocking {
    val drafts = history.drafts
    drafts.open(10010, fixtureEndpoint(), key)
    drafts.attach(-10011, "audio/mp4", jpeg)
    val clip = audio(8, jpeg)
    history.saveAttachment(-10011, clip, jpeg)
    history.saveHome(sample())
    restart()
    drafts.open(10010, fixtureEndpoint(), key)
    assertArrayEquals(jpeg, drafts.data(-10011))
    assertArrayEquals(jpeg, history.attachment(-10011, clip))
    assertNull(history.attachment(10011, clip))
    history.saveHome(HomeSnapshot(null, emptyList(), emptyMap(), emptyMap()))
    assertNull(history.attachment(-10011, clip))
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

  @Test
  fun draftSurvivesBackRestartAndCacheClearDuringSameLogin() = runBlocking {
    val drafts = history.drafts
    drafts.open(10010, fixtureEndpoint(), key)
    val text = "  test\n草稿 🐱  "
    val photo = "test-draft-photo-binary".toByteArray()
    val direct = DirectSync({}, { 0L }, drafts = drafts) {}
    direct.select(10011)
    repeat(20) { direct.edit(10011, it.toString()) }
    direct.edit(10011, text)
    drafts.attach(10011, "image/jpeg", photo)
    drafts.edit(-10011, "group")
    direct.select(0)
    history.clearCache(CacheKind.entries.toSet())
    history.release(false).get()
    assertNull(drafts.mime(10011))
    assertEquals("", drafts.text(-10011))
    val bytes = File(directory.root, "drafts.sqlite").readBytes().decodeToString()
    assertFalse(bytes.contains("test-draft-photo-binary"))
    assertFalse(bytes.contains("草稿"))
    history.open(10010, fixtureEndpoint(), key)
    drafts.open(10010, fixtureEndpoint(), key)
    assertEquals(text, drafts.text(10011))
    assertEquals("group", drafts.text(-10011))
    assertEquals("image/jpeg", drafts.mime(10011))
    assertArrayEquals(photo, drafts.data(10011))
    drafts.removeAttachment(10011)
    restart()
    drafts.open(10010, fixtureEndpoint(), key)
    assertEquals(text, drafts.text(10011))
    assertNull(drafts.mime(10011))
    drafts.edit(10011, "")
    restart()
    drafts.open(10010, fixtureEndpoint(), key)
    assertEquals("", drafts.text(10011))
    assertEquals("group", drafts.text(-10011))
  }

  @Test
  fun logoutErasesDraftsAndALaterLoginCannotOpenThePreviousCache() = runBlocking {
    val drafts = history.drafts
    drafts.open(10010, fixtureEndpoint(), key)
    drafts.edit(10011, "draft")
    drafts.attach(10011, "image/jpeg", jpeg)
    history.release(false).get()
    val rotated = SecretKeySpec(ByteArray(32) { 5 }, "AES")
    history.open(10010, fixtureEndpoint(), rotated)
    drafts.open(10010, fixtureEndpoint(), rotated)
    assertEquals("", drafts.text(10011))
    assertNull(drafts.mime(10011))
    restart()
    drafts.open(10010, fixtureEndpoint(), key)
    assertEquals("draft", drafts.text(10011))
    assertArrayEquals(jpeg, drafts.data(10011))
    history.release(true).get()
    history.open(10010, fixtureEndpoint(), key)
    drafts.open(10010, fixtureEndpoint(), key)
    assertEquals("", drafts.text(10011))
    assertNull(drafts.mime(10011))
  }

  @Test
  fun anotherAccountEndpointOrDeviceCannotReadOrOverwriteDrafts() = runBlocking {
    val drafts = history.drafts
    drafts.open(10010, fixtureEndpoint(), key)
    drafts.edit(8, "a")
    drafts.attach(8, "audio/mp4", byteArrayOf(1, 2, 3))
    restart(10012)
    drafts.open(10012, fixtureEndpoint(), key)
    assertEquals("", drafts.text(8))
    assertNull(drafts.mime(8))
    drafts.edit(8, "b")
    drafts.attach(8, "video/mp4", byteArrayOf(4, 5, 6))
    for (server in listOf(fixtureEndpoint(port = 7444), fixtureEndpoint(device = ByteArray(16) { 2 }), fixtureEndpoint(ca = byteArrayOf(4)))) {
      restart()
      drafts.open(10010, server, key)
      assertEquals("", drafts.text(8))
      assertNull(drafts.mime(8))
    }
    restart()
    drafts.open(10010, fixtureEndpoint(), key)
    assertEquals("a", drafts.text(8))
    assertEquals("audio/mp4", drafts.mime(8))
    assertArrayEquals(byteArrayOf(1, 2, 3), drafts.data(8))
    restart(10012)
    drafts.open(10012, fixtureEndpoint(), key)
    assertEquals("b", drafts.text(8))
    assertEquals("video/mp4", drafts.mime(8))
    assertArrayEquals(byteArrayOf(4, 5, 6), drafts.data(8))
  }

  @Test
  fun rapidAttachmentReplacementAndDiscardNeverRestoreStaleBytes() = runBlocking {
    val drafts = history.drafts
    drafts.open(10010, fixtureEndpoint(), key)
    drafts.attach(81, "image/jpeg", byteArrayOf(4))
    drafts.removeAttachment(81)
    drafts.attach(81, "video/mp4", byteArrayOf(5))
    drafts.attach(82, "audio/ogg", byteArrayOf(6))
    drafts.edit(82, "text")
    drafts.edit(82, "")
    restart()
    drafts.open(10010, fixtureEndpoint(), key)
    assertEquals("video/mp4", drafts.mime(81))
    assertEquals("", drafts.text(82))
    assertArrayEquals(byteArrayOf(5), drafts.data(81))
    assertArrayEquals(byteArrayOf(6), drafts.data(82))
  }

  private val version = ByteArray(16) { 4 }
  private val jpeg = "synthetic-photo-bytes".toByteArray()

  private fun sample(): HomeSnapshot {
    fun profile(id: Int) = RippleClient.Profile(id, "Test profile".toByteArray(), 31L, version, ByteArray(32), jpeg.size, "🌊".toByteArray(), "自由 🌈".toByteArray())
    val contact = ContactReply.Contact(0L, profile(10011), false, false)
    val pending = ContactReply.Contact(19L, profile(10012), true, true)
    val last = ChatMessage(1234L, 1700000000000L, 10011, "sample-text-测试😀".toByteArray(), null, 0, 0, 0L, 0L, null, null, false)
    val room = GroupThread(10011, 10010, "Test group", revision = 9L, messages = listOf(last), avatarId = version)
    val dialog = DirectReply.Dialog(10011, 17L, 3, last)
    return HomeSnapshot(profile(10010), listOf(contact, pending), mapOf(10011 to dialog), mapOf(10011 to room))
  }

  @Test
  fun accessChangeDiscardsStaleProfilesAndAllowsAnUnchangedSnapshotToBeRevalidated() = runBlocking {
    val snapshot = sample()
    history.saveHome(snapshot)
    history.savePhoto(10010, version, jpeg)
    history.savePhoto(10011, version, jpeg)
    history.savePhoto(-10011, version, jpeg)
    history.invalidateProfiles(10011)
    assertNull(history.readHome())
    assertNull(history.readPhoto(10011, version))
    assertArrayEquals(jpeg, history.readPhoto(10010, version))
    assertArrayEquals(jpeg, history.readPhoto(-10011, version))
    history.saveHome(snapshot)
    assertEquals("自由 🌈", history.readHome()?.self?.gender)
    history.invalidateProfiles(null)
    assertNull(history.readHome())
    assertNull(history.readPhoto(10010, version))
    assertArrayEquals(jpeg, history.readPhoto(-10011, version))
  }

  @Test
  fun restoresOnlySummariesAndKeepsSyncStateCold() = runBlocking {
    history.saveHome(sample())
    history.savePhoto(10010, version, jpeg)
    history.savePhoto(10011, version, jpeg)
    history.savePhoto(-10011, version, jpeg.reversedArray())
    restart()
    val saved = checkNotNull(history.readHome())
    assertEquals(10010, saved.self?.id)
    assertEquals(10011, saved.contacts.single().id)
    assertEquals("🌊", saved.self?.bio)
    assertEquals("🌊", saved.contacts.single().profile.bio)
    assertEquals("自由 🌈", saved.self?.gender)
    assertEquals("自由 🌈", saved.contacts.single().profile.gender)
    val dialog = saved.dialogs.getValue(10011)
    assertEquals(3, dialog.unread)
    assertEquals("sample-text-测试😀", dialog.last.text)
    val room = saved.groups.getValue(10011)
    assertEquals(dialog.last.id, room.recent?.id)
    assertEquals(0L, room.revision)
    assertEquals(emptyList<ChatMessage>(), room.messages)
    assertArrayEquals(jpeg, history.readPhoto(10010, version))
    assertArrayEquals(jpeg, history.readPhoto(10011, version))
    assertArrayEquals(jpeg.reversedArray(), history.readPhoto(-10011, version))
    assertNull(history.readPhoto(10011, ByteArray(16)))
    val bytes = File(directory.root, "positions.sqlite").readBytes().toString(Charsets.ISO_8859_1)
    assertFalse(bytes.contains("sample-text"))
    assertFalse(bytes.contains("Test profile"))
    assertFalse(bytes.contains("synthetic-photo-bytes"))
    val direct = DirectSync({}) {}
    direct.restore(saved)
    assertFalse(direct.loaded)
    assertEquals(3, direct.dialogs.getValue(10011).unread)
  }

  @Test
  fun accountChangeAndLogoutHideSummariesAndPhotos() = runBlocking {
    history.saveHome(sample())
    history.savePhoto(10011, version, jpeg)
    restart(10012)
    assertNull(history.readHome())
    assertNull(history.readPhoto(10011, version))
    history.release(true).get()
    restart()
    assertNull(history.readHome())
    assertNull(history.readPhoto(10011, version))
  }

  @Test
  fun removalDropsObsoleteAvatarRows() = runBlocking {
    history.saveHome(sample())
    history.savePhoto(10011, version, jpeg)
    history.savePhoto(-10011, version, jpeg)
    history.saveHome(HomeSnapshot(null, emptyList(), emptyMap(), emptyMap()))
    restart()
    assertEquals(0, history.readHome()?.dialogs?.size)
    assertNull(history.readPhoto(10011, version))
    assertNull(history.readPhoto(-10011, version))
  }

  @Test
  fun badPhotoAndSnapshotAreCacheMissesAndLeaveBookmarksIntact() = runBlocking {
    history.remember(10011, value)
    history.saveHome(sample())
    history.savePhoto(10011, version, jpeg)
    history.release(false).get()
    SQLiteDatabase.open(File(directory.root, "positions.sqlite").absolutePath).use {
      it.execute("UPDATE home SET sealed=zeroblob(64) WHERE item=10011")
    }
    restart()
    assertNull(history.readPhoto(10011, version))
    assertEquals(10010, history.readHome()?.self?.id)
    history.release(false).get()
    SQLiteDatabase.open(File(directory.root, "positions.sqlite").absolutePath).use {
      it.execute("UPDATE home SET sealed=zeroblob(64) WHERE item=0")
    }
    restart()
    assertNull(history.readHome())
    assertEquals(value, history[10011])
    history.saveHome(sample())
    restart()
    assertEquals(10010, history.readHome()?.self?.id)
  }

  private fun audio(id: Long, data: ByteArray, file: Byte = 2) = ChatMessage(
    id, 1000L, 10011, null, "audio/mp4".toByteArray(), 0, 0, 2000L, data.size.toLong(),
    ByteArray(16) { file }, MessageDigest.getInstance("SHA-256").digest(data), false
  )

  @Test
  fun privateHistoryClearOnlyEvictsAttachmentsThroughTheConfirmedId() = runBlocking {
    val bytes = "voice fixture".toByteArray()
    val earlier = audio(50, bytes)
    val cutoff = audio(51, bytes)
    val later = audio(52, bytes)
    for (item in listOf(earlier, cutoff, later)) {
      history.saveAttachment(10011, item, bytes)
    }
    history.clearThrough(10011, 51)
    restart()
    assertNull(history.attachment(10011, earlier))
    assertNull(history.attachment(10011, cutoff))
    assertArrayEquals(bytes, history.attachment(10011, later))
  }

  @Test
  fun voiceCacheSurvivesRestartAndRequiresTheOriginalFile() = runBlocking {
    val bytes = "synthetic voice fixture".toByteArray()
    val message = audio(12, bytes)
    history.saveAttachment(10011, message, bytes)
    restart()
    assertArrayEquals(bytes, history.attachment(10011, message))
    assertNull(history.attachment(10012, message))
    assertFalse(File(directory.root, "positions.sqlite").readBytes().toString(Charsets.ISO_8859_1).contains("synthetic voice fixture"))
    assertNull(history.attachment(10011, audio(12, bytes, 3)))
    history.saveAttachment(10011, message, bytes.reversedArray())
    assertNull(history.attachment(10011, message))
    history.saveAttachment(10011, message, bytes)
    restart(10012)
    assertNull(history.attachment(10011, message))
  }

  @Test
  fun voiceCacheDropsRemovedMessagesAndContacts() = runBlocking {
    val bytes = ByteArray(500) { 4 }
    val message = audio(12, bytes)
    history.saveAttachment(10011, message, bytes)
    history.removeAttachment(10011, 12L)
    assertNull(history.attachment(10011, message))
    history.saveAttachment(10011, message, bytes)
    history.saveHome(HomeSnapshot(null, emptyList(), emptyMap(), emptyMap()))
    assertNull(history.attachment(10011, message))
  }

  @Test
  fun voiceCacheEvictsLeastRecentlyPlayedClipAndRejectsCorruption() {
    val bytes = ByteArray(200) { 1 }
    SQLiteDatabase.open(File(directory.root, "eviction.sqlite").absolutePath).use {
      val cache = AttachmentCache(it, StorageCipher(key, "voices.v1", 10010, fixtureEndpoint()), 500L)
      cache.save(10011, audio(1, bytes), bytes)
      cache.save(10011, audio(2, bytes), bytes)
      assertArrayEquals(bytes, cache.read(10011, audio(1, bytes)))
      cache.save(10011, audio(3, bytes), bytes)
      assertNull(cache.read(10011, audio(2, bytes)))
      assertArrayEquals(bytes, cache.read(10011, audio(1, bytes)))
      assertArrayEquals(bytes, cache.read(10011, audio(3, bytes)))
      it.execute("UPDATE attachments SET sealed=zeroblob(64)")
      assertNull(cache.read(10011, audio(1, bytes)))
    }
  }

  @Test
  fun measuredPayloadsCanBeClearedByKindWithoutLosingReadingPositions() = runBlocking {
    val data = ByteArray(800) { 51 }
    fun media(id: Long, mime: String) = ChatMessage(
      id, 1000L, 10011, null, mime.toByteArray(), 0, 0, 2000L, data.size.toLong(), ByteArray(16) { 5 },
      MessageDigest.getInstance("SHA-256").digest(data), false
    )
    val photo = media(9, "image/jpeg")
    val video = media(10, "video/mp4")
    val file = media(11, "application/octet-stream")
    val voice = audio(12, data)
    history.remember(10011, value)
    history.saveHome(sample())
    history.savePhoto(10011, version, jpeg)
    for (item in listOf(photo, video, file, voice)) {
      history.saveAttachment(10011, item, data)
    }
    restart()
    for (kind in CacheKind.entries) {
      assertTrue(0L < history.storedBytes(kind))
    }
    assertTrue(history.storedBytes(CacheKind.IMAGE) > history.storedBytes(CacheKind.VIDEO))
    history.clearCache(setOf(CacheKind.IMAGE, CacheKind.FILE))
    assertNull(history.readPhoto(10011, version))
    assertNull(history.attachment(10011, photo))
    assertNull(history.attachment(10011, file))
    assertArrayEquals(data, history.attachment(10011, video))
    assertArrayEquals(data, history.attachment(10011, voice))
    assertEquals(1, history.readHome()?.dialogs?.size)
    history.clearCache(CacheKind.entries.toSet())
    restart()
    for (kind in CacheKind.entries) {
      assertEquals(0L, history.storedBytes(kind))
    }
    assertEquals(value, history[10011])
  }

  @Test
  fun messageRemovalOnlyInvalidatesMatchingPeerAndLastPreview() = runBlocking {
    val data = ByteArray(300) { 93 }
    val first = audio(1234L, data)
    val second = audio(1235L, data)
    history.saveHome(sample())
    history.saveAttachment(10011, first, data)
    history.saveAttachment(10011, second, data)
    history.saveAttachment(10012, first, data)
    history.removeAttachment(10011, first.id)
    restart()
    assertNull(history.attachment(10011, first))
    assertArrayEquals(data, history.attachment(10012, first))
    assertArrayEquals(data, history.attachment(10011, second))
    val saved = checkNotNull(history.readHome())
    assertNull(saved.dialogs.getValue(10011).last)
    assertEquals(1234L, saved.groups.getValue(10011).recent?.id)
  }

  @Test
  fun legacyVoiceRowsSurviveAnUpgrade() = runBlocking {
    val data = ByteArray(200) { 9 }
    val voice = audio(12L, data)
    history.saveAttachment(10011, voice, data)
    history.release(false).get()
    SQLiteDatabase.open(File(directory.root, "positions.sqlite").absolutePath).use {
      it.execute("CREATE TABLE voices AS SELECT peer, message, touched, sealed FROM attachments")
      it.execute("DROP TABLE attachments")
    }
    restart()
    assertArrayEquals(data, history.attachment(10011, voice))
    assertTrue(0L < history.storedBytes(CacheKind.AUDIO))
  }
}
