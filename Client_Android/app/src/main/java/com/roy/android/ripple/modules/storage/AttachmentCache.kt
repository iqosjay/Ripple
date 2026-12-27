package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.modules.chat.message.ChatMessage
import java.nio.ByteBuffer
import java.security.MessageDigest

// The history executor serializes reads, writes and eviction. No file names or media digests are stored in plaintext.
internal class AttachmentCache(
  private val db: SQLiteDatabase,
  private val cipher: StorageCipher,
  private val capacity: Long = 32L * 1024 * 1024,
  private val audioCipher: StorageCipher = cipher
) {
  init {
    db.execute("CREATE TABLE IF NOT EXISTS attachments(peer INTEGER NOT NULL, message INTEGER NOT NULL, touched INTEGER NOT NULL, " +
      "kind INTEGER NOT NULL, sealed BLOB NOT NULL, PRIMARY KEY(peer, message)) STRICT")
    if (db.hasTable("voices")) {
      db.transaction {
        db.execute("INSERT OR IGNORE INTO attachments SELECT peer, message, touched, ?, sealed FROM voices", CacheKind.AUDIO.code)
        db.execute("DROP TABLE voices")
      }
    }
  }

  private fun valid(peer: Int, message: ChatMessage) = 0 != peer && 0L < message.id &&
    message.sizeBytes in 1L..RippleClient.MAX_MEDIA_BYTES.toLong() && message.idFile.isNotEmpty() && 32 == message.sha256.size

  private fun codec(message: ChatMessage) = if (message.isAudio) { audioCipher } else { cipher }

  fun save(peer: Int, message: ChatMessage, bytes: ByteArray) {
    if (!valid(peer, message) || bytes.size.toLong() != message.sizeBytes ||
      !MessageDigest.getInstance("SHA-256").digest(bytes).contentEquals(message.sha256)) {
      return
    }
    val file = message.idFile
    val plain = ByteBuffer.allocate(4 + file.size + bytes.size).putInt(peer).put(file).put(bytes)
    val sealed = codec(message).seal(plain.array(), message.id)
    if (sealed.size > capacity) {
      return
    }
    db.transaction {
      db.execute("INSERT OR REPLACE INTO attachments VALUES(?, ?, (SELECT COALESCE(MAX(touched),0)+1 FROM attachments), ?, ?)",
        peer.toLong(), message.id, message.cacheKind.code, sealed)
      var total = 0L
      val keys = db.query("SELECT peer, message, length(sealed) FROM attachments ORDER BY touched DESC") {
        Triple(it.getInt64(0).toInt(), it.getInt64(1), it.getInt64(2))
      }
      for ((owner, id, size) in keys) {
        total += size
        if (total > capacity) {
          remove(owner, id)
        }
      }
    }
  }

  fun read(peer: Int, message: ChatMessage): ByteArray? {
    if (!valid(peer, message)) {
      return null
    }
    val sealed = db.query("SELECT sealed FROM attachments WHERE peer=? AND message=? AND kind=? AND length(sealed)<=?",
      arrayOf(peer.toLong(), message.id, message.cacheKind.code, capacity)) { it.getBlob(0) }.firstOrNull() ?: return null
    val result = try {
      val packed = ByteBuffer.wrap(codec(message).open(sealed, message.id))
      val file = message.idFile
      require(peer == packed.int && file.contentEquals(ByteArray(file.size).also { packed.get(it) }))
      require(message.sizeBytes == packed.remaining().toLong())
      val bytes = ByteArray(packed.remaining()).also { packed.get(it) }
      require(MessageDigest.getInstance("SHA-256").digest(bytes).contentEquals(message.sha256))
      bytes
    } catch (x: Throwable) {
      remove(peer, message.id)
      return null
    }
    db.execute("UPDATE attachments SET touched=(SELECT MAX(touched)+1 FROM attachments) WHERE peer=? AND message=?", peer.toLong(), message.id)
    return result
  }

  fun remove(peer: Int, id: Long) {
    db.execute("DELETE FROM attachments WHERE peer=? AND message=?", peer.toLong(), id)
  }

  fun clearThrough(peer: Int, through: Long) {
    db.execute("DELETE FROM attachments WHERE peer=? AND message<=?", peer.toLong(), through)
  }

  fun retain(snapshot: HomeSnapshot) {
    val friends = snapshot.contacts.filterNot { it.pending }.mapTo(mutableSetOf()) { it.id }
    for (id in db.query("SELECT DISTINCT peer FROM attachments") { it.getInt64(0).toInt() }) {
      val allowed = if (0 > id) { -id in snapshot.groups } else { id in friends && id in snapshot.dialogs }
      if (!allowed) {
        db.execute("DELETE FROM attachments WHERE peer=?", id.toLong())
      }
    }
  }
}
