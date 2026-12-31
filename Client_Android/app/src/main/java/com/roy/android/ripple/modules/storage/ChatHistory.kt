package com.roy.android.ripple.modules.storage

import android.graphics.Bitmap
import com.roy.android.ripple.core.DeliveryReply
import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.media.ChatAttachment
import java.io.File
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.Executors
import javax.crypto.SecretKey
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

internal data class ReadingPosition(val message: Long, val bottomOffset: Int) {
  fun resolve(ids: List<Long>): Int {
    // Pending sends are appended after the sorted server window and have negative IDs.
    val last = ids.indexOfLast { 0L < it }
    if (0 > last) {
      return -1
    }
    val index = ids.binarySearch(message, toIndex = last + 1)
    return if (0 <= index) { index } else { (-index - 1).coerceAtMost(last) }
  }
}

// Positive keys identify peers, negative keys identify groups. A missing row means follow latest.
internal class ChatHistory(private val directory: () -> File) {
  private companion object {
    val executor = Executors.newSingleThreadExecutor { task ->
      Thread(task, "Ripple history").apply { this.isDaemon = true }
    }
    val worker = executor.asCoroutineDispatcher()
  }

  private val file get() = File(directory().canonicalFile, "positions.sqlite")
  private var delivery: File? = null
  val deliveryDirectory get() = checkNotNull(delivery).absolutePath
  private val deleted = mutableMapOf<Int, MutableSet<Long>>()
  private var database: SQLiteDatabase? = null
  private var cipher: StorageCipher? = null
  private var home: HomeCache? = null
  private var attachments: AttachmentCache? = null
  private var messages: MessageStore? = null
  @Volatile var messageVersion = 0L
    private set
  @Volatile var clearGeneration = 0L
    private set
  private val positions = mutableMapOf<Int, ReadingPosition>()
  private var epoch = 0L

  val drafts = ChatDrafts(directory, worker)

  operator fun get(id: Int) = positions[id]

  suspend fun open(account: Int, endpoint: Endpoint, key: SecretKey) {
    val version = epoch
    // The data key survives token refresh, but rotates on a fresh login. A delayed logout can
    // therefore erase only its own journal, even if a new session opens the same account.
    val folder = withContext(worker) {
      val bytes = key.encoded
      try {
        val digest = MessageDigest.getInstance("SHA-256")
        digest.update(StorageCipher(key, "delivery.v1", account, endpoint).namespace)
        val id = digest.digest(bytes)
          .joinToString("") { "%02x".format(it) }
        File(directory().canonicalFile, "delivery-$id")
      } finally {
        bytes.fill(0)
      }
    }
    if (version != epoch) {
      return
    }
    delivery = folder
    val saved = withContext(worker) {
      database?.close()
      home = null
      attachments = null
      messages = null
      deleted.clear()
      // A top-relative bookmark cannot describe the bottom edge of a variable-height row.
      val codec = StorageCipher(key, "positions.bottom.v2", account, endpoint)
      cipher = codec
      val result = mutableMapOf<Int, ReadingPosition>()
      val db = SQLiteDatabase.open(file.absolutePath)
      database = db
      // A cache failure must never prevent silent authentication or reading bookmarks.
      attachments = try {
        AttachmentCache(
          db, StorageCipher(key, "attachments.v1", account, endpoint),
          audioCipher = StorageCipher(key, "voices.v1", account, endpoint)
        )
      } catch (x: Throwable) {
        null
      }
      messages = try {
        MessageStore(db, StorageCipher(key, "messages.v2", account, endpoint))
      } catch (x: Throwable) {
        null
      }
      home = try {
        HomeCache(db, StorageCipher(key, "home.v1", account, endpoint))
      } catch (x: Throwable) {
        null
      }
      db.execute("CREATE TABLE IF NOT EXISTS positions(chat INTEGER PRIMARY KEY, sealed BLOB NOT NULL) STRICT")
      db.compile("SELECT chat, sealed FROM positions WHERE length(sealed) = 40").use { query ->
        query.query().use { rows ->
          while (rows.next()) {
            val id = rows.getInt64(0)
            try {
              val value = ByteBuffer.wrap(codec.open(requireNotNull(rows.getBlob(1)), id))
              result[id.toInt()] = ReadingPosition(value.long, value.int)
            } catch (x: Throwable) {
              // An unreadable bookmark cannot invalidate credentials or other conversations.
            }
          }
        }
      }
      result
    }
    if (version == epoch) {
      positions.putAll(saved)
    }
  }

  fun retireDelivery(): () -> Unit {
    val folder = delivery
    delivery = null
    return {
      if (null != folder && folder.parentFile == directory().canonicalFile && folder.name.startsWith("delivery-")) {
        folder.deleteRecursively()
      }
    }
  }

  private suspend fun <T> cached(fallback: T, read: suspend (MessageStore) -> T): T = withContext(worker) {
    val store = messages ?: return@withContext fallback
    try {
      val result = read(store)
      if (store === messages) { result } else { fallback }
    } catch (x: Throwable) {
      currentCoroutineContext().ensureActive()
      fallback
    }
  }

  suspend fun window(room: Int, anchor: Long): LocalWindow? = cached(null) { it.window(room, anchor) }

  suspend fun search(query: String, allowed: Map<Int, Long>, limit: Int) = cached(emptyList<HistoryHit>()) {
    it.search(query, allowed, limit)
  }

  suspend fun versions(): Map<Int, HistoryVersion>? = cached(null) { it.versions() }

  // Acknowledging the durable send before the encrypted echo commits can lose the bubble on a crash.
  suspend fun committed(records: List<DeliveryReply.Record>): Set<UUID> = cached(emptySet()) { store ->
    buildSet {
      for (record in records) {
        val row = record.row ?: continue
        if (DeliveryReply.SENT == record.state && store.containsEcho(record.peer, row)) {
          add(checkNotNull(row.clientId))
        }
      }
    }
  }

  suspend fun removeDeleted(changes: Map<Int, Set<Long>>) = withContext(worker) {
    val db = checkNotNull(database)
    db.transaction {
      for ((peer, ids) in changes) {
        for (id in ids) {
          messages?.remove(peer, id)
          attachments?.remove(peer, id)
        }
      }
      home?.removeDeleted(changes)
    }
    for ((peer, ids) in changes) {
      deleted.getOrPut(peer) { mutableSetOf() }.addAll(ids)
    }
    ++messageVersion
  }

  private fun visible(room: Int, rows: List<ChatMessage>): List<ChatMessage> {
    val ids = deleted[room] ?: return rows
    return rows.filterNot { it.id in ids }
  }

  suspend fun invalidatePrivateVersions() = cached(false) {
    it.invalidatePrivateVersions()
    true
  }

  suspend fun storePage(room: Int, rows: List<ChatMessage>, range: LongRange, version: HistoryVersion?, generation: Long) = cached(false) {
    if (generation != clearGeneration) {
      return@cached false
    }
    it.save(room, visible(room, rows), range, version)
    ++messageVersion
    true
  }

  fun saveVisible(room: Int, rows: List<ChatMessage>) {
    if (rows.isNotEmpty()) {
      val page = rows.toList()
      executor.submit {
        messages?.save(room, visible(room, page))
        ++messageVersion
      }
    }
  }

  suspend fun readHome(): HomeSnapshot? = withContext(worker) {
    try {
      home?.load()
    } catch (x: Throwable) {
      null
    }
  }

  fun invalidateProfiles(id: Int?) {
    executor.submit { home?.invalidateProfiles(id) }
  }

  fun saveHome(snapshot: HomeSnapshot) {
    executor.submit {
      home?.save(snapshot.without(deleted))
      attachments?.retain(snapshot)
      messages?.retain(snapshot.dialogs.keys + snapshot.groups.keys.map { -it })
    }
  }

  suspend fun attachment(peer: Int, message: ChatMessage): ByteArray? = withContext(worker) {
    try {
      attachments?.read(peer, message)
    } catch (x: Throwable) {
      null
    }
  }

  fun saveAttachment(peer: Int, message: ChatMessage, data: ByteArray) {
    executor.submit {
      if (message.id !in deleted[peer].orEmpty()) {
        attachments?.save(peer, message, data)
      }
    }
  }

  fun removeAttachment(peer: Int, message: Long) {
    executor.submit {
      messages?.remove(peer, message)
      ++messageVersion
      attachments?.remove(peer, message)
      home?.forgetLast(peer, message)
    }
  }

  fun clearThrough(peer: Int, through: Long) {
    executor.submit {
      messages?.remove(peer, through, through = true)
      ++messageVersion
      attachments?.clearThrough(peer, through)
      home?.forgetLast(peer, through, through = true)
    }
  }

  suspend fun storedBytes(kind: CacheKind): Long = withContext(worker) {
    val db = checkNotNull(database)
    fun sum(sql: String) = db.query(sql) { it.getInt64(0) }.single()
    if (CacheKind.MESSAGES == kind) {
      return@withContext sum("SELECT COALESCE(SUM(length(sealed)),0) FROM home WHERE item=0") + (messages?.bytes() ?: 0L)
    }
    val media = db.query("SELECT COALESCE(SUM(length(sealed)),0) FROM attachments WHERE kind=?", arrayOf(kind.code)) {
      it.getInt64(0)
    }.single()
    val avatars = if (CacheKind.IMAGE == kind) {
      sum("SELECT COALESCE(SUM(length(sealed)),0) FROM home WHERE item<>0")
    } else {
      0L
    }
    media + avatars
  }

  suspend fun clearCache(kinds: Set<CacheKind>) = withContext(worker) {
    if (kinds.isEmpty()) {
      return@withContext
    }
    val db = checkNotNull(database)
    db.transaction {
      for (kind in kinds) {
        if (CacheKind.MESSAGES == kind) {
          db.execute("DELETE FROM home WHERE item=0")
          messages?.clear()
        } else {
          db.execute("DELETE FROM attachments WHERE kind=?", kind.code)
        }
        if (CacheKind.IMAGE == kind) {
          db.execute("DELETE FROM home WHERE item<>0")
        }
      }
    }
    if (CacheKind.MESSAGES in kinds) {
      ++clearGeneration
      ++messageVersion
    }
    home?.cleared(kinds)
    // A failed compaction cannot undo a committed clear. SQLite can reuse those pages.
    try {
      db.execute("VACUUM")
    } catch (x: Throwable) {
      return@withContext
    }
  }

  fun savePhoto(id: Int, version: ByteArray, jpeg: ByteArray) {
    executor.submit { home?.savePhoto(id, version, jpeg) }
  }

  suspend fun readPhoto(id: Int, version: ByteArray): ByteArray? = withContext(worker) {
    try {
      home?.photo(id, version)
    } catch (x: Throwable) {
      null
    }
  }

  suspend fun photo(id: Int, version: ByteArray, limit: Int): Bitmap? {
    val bytes = readPhoto(id, version) ?: return null
    return withContext(Dispatchers.Default) {
      try {
        ChatAttachment.decode(bytes, limit)
      } catch (x: Throwable) {
        null
      }
    }
  }

  fun remember(id: Int, value: ReadingPosition?) {
    if (positions[id] == value) {
      return
    }
    if (null == value) {
      positions.remove(id)
    } else {
      positions[id] = value
    }
    executor.submit {
      val db = database ?: return@submit
      if (null == value) {
        db.execute("DELETE FROM positions WHERE chat=?", id.toLong())
      } else {
        val bytes = ByteBuffer.allocate(12).putLong(value.message).putInt(value.bottomOffset).array()
        val sealed = checkNotNull(cipher).seal(bytes, id.toLong())
        db.execute("INSERT OR REPLACE INTO positions VALUES(?, ?)", id.toLong(), sealed)
      }
    }
  }

  fun retain(isAllowed: (Int) -> Boolean) {
    positions.keys.filterNot(isAllowed).forEach { remember(it, null) }
  }

  fun release(erase: Boolean): java.util.concurrent.Future<*> {
    ++epoch
    ++clearGeneration
    positions.clear()
    drafts.release(erase)
    return executor.submit {
      database?.close()
      database = null
      cipher = null
      home = null
      attachments = null
      messages = null
      deleted.clear()
      if (erase) {
        for (suffix in listOf("", "-journal", "-shm", "-wal")) {
          File(file.path + suffix).delete()
        }
      }
    }
  }
}
