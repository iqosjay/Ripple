package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.modules.chat.message.ChatMessage
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.nio.ByteBuffer
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.yield

internal data class HistoryHit(val room: Int, val row: ChatMessage)
internal data class LocalWindow(val rows: List<ChatMessage>, val newer: Boolean)
internal data class HistoryVersion(val revision: Long, val last: Long)

// Only stable server messages enter this table. In-flight sends and drafts have their own lifetimes.
internal class MessageStore(private val db: SQLiteDatabase, private val cipher: StorageCipher) {
  init {
    db.execute("CREATE TABLE IF NOT EXISTS history(room INTEGER NOT NULL, message INTEGER NOT NULL, stamp INTEGER NOT NULL, " +
      "sealed BLOB NOT NULL, PRIMARY KEY(room, message)) STRICT")
    db.execute("CREATE INDEX IF NOT EXISTS history_order ON history(stamp, room, message)")
    db.execute("CREATE TABLE IF NOT EXISTS history_sync(room INTEGER PRIMARY KEY, sealed BLOB NOT NULL) STRICT")
  }

  fun invalidatePrivateVersions() {
    db.execute("DELETE FROM history_sync WHERE room > 1")
  }

  fun containsEcho(room: Int, row: ChatMessage): Boolean {
    if (0L >= row.id || null == row.clientId) {
      return false
    }
    val echo = db.query("SELECT sealed FROM history WHERE room=? AND message=? AND length(sealed)<=16384", arrayOf<Any>(room, row.id)) {
      decode(room, row.id, it.getBlob(0))
    }.singleOrNull()
    return null != echo && row.sender == echo.sender && row.clientId == echo.clientId
  }

  fun versions(): Map<Int, HistoryVersion> = db.query("SELECT room, sealed FROM history_sync WHERE length(sealed)=45") {
    val room = it.getInt32(0)
    try {
      val bytes = cipher.open(checkNotNull(it.getBlob(1)), room.toLong())
      val value = ByteBuffer.wrap(bytes)
      require(HomeSnapshot.FORMAT == value.get().toInt())
      room to HistoryVersion(value.long, value.long)
    } catch (x: Throwable) {
      null
    }
  }.filterNotNull().toMap()

  private fun decode(room: Int, id: Long, bytes: ByteArray?): ChatMessage? = try {
    val plain = cipher.open(checkNotNull(bytes), id)
    DataInputStream(ByteArrayInputStream(plain)).use { input ->
      require(HomeSnapshot.FORMAT == input.readUnsignedByte() && room == input.readInt())
      val row = checkNotNull(input.message(complete = true))
      require(row.id == id && 0 == input.available())
      row
    }
  } catch (x: Throwable) {
    // A damaged row is a miss, never a reason to discard the session.
    null
  }

  fun save(room: Int, rows: List<ChatMessage>, range: LongRange? = null, version: HistoryVersion? = null) {
    require(0 != room && rows.all { 0L < it.id && (null == range || it.id in range) })
    val records = rows.map { row ->
      val bytes = ByteArrayOutputStream()
      DataOutputStream(bytes).use {
        it.writeByte(HomeSnapshot.FORMAT)
        it.writeInt(room)
        it.message(row, complete = true)
      }
      cipher.seal(bytes.toByteArray(), row.id)
    }
    db.transaction {
      if (null != range) {
        db.execute("DELETE FROM history WHERE room=? AND message BETWEEN ? AND ?", room, range.first, range.last)
      }
      for ((index, row) in rows.withIndex()) {
        db.execute("INSERT OR REPLACE INTO history VALUES(?,?,?,?)", room, row.id, row.time, records[index])
      }
      if (null != range) {
        db.execute("DELETE FROM attachments WHERE peer=? AND message BETWEEN ? AND ? " +
          "AND NOT EXISTS (SELECT 1 FROM history WHERE room=? AND history.message=attachments.message)", room, range.first, range.last, room)
      }
      if (null != version) {
        val bytes = ByteBuffer.allocate(17).put(HomeSnapshot.FORMAT.toByte()).putLong(version.revision).putLong(version.last).array()
        db.execute("INSERT OR REPLACE INTO history_sync VALUES(?,?)", room, cipher.seal(bytes, room.toLong()))
      }
    }
  }

  fun window(room: Int, anchor: Long): LocalWindow? {
    val tail = 0L == anchor
    val before = db.query("SELECT message, sealed FROM history WHERE room=? AND message<=? AND length(sealed)<=16384 ORDER BY message DESC LIMIT ?",
      arrayOf<Any>(room, if (tail) { Long.MAX_VALUE } else { anchor }, if (tail) { 64 } else { 32 })) {
      decode(room, it.getInt64(0), it.getBlob(1))
    }.filterNotNull().asReversed()
    if (before.isEmpty() || (!tail && before.last().id != anchor)) {
      return null
    }
    if (tail) {
      return LocalWindow(before, false)
    }
    val after = db.query("SELECT message, sealed FROM history WHERE room=? AND message>? AND length(sealed)<=16384 ORDER BY message LIMIT 33",
      arrayOf<Any>(room, anchor)) { decode(room, it.getInt64(0), it.getBlob(1)) }.filterNotNull()
    return LocalWindow(before + after.take(32), 32 < after.size)
  }

  // Do not persist a second, plaintext full-text index. Release the SQLite worker between small batches.
  suspend fun search(query: String, allowed: Map<Int, Long>, limit: Int): List<HistoryHit> {
    if (query.isBlank() || allowed.isEmpty()) {
      return emptyList()
    }
    val result = mutableListOf<HistoryHit>()
    var stamp = Long.MAX_VALUE
    var key = Int.MAX_VALUE
    var id = Long.MAX_VALUE
    while (result.size < limit) {
      currentCoroutineContext().ensureActive()
      var count = 0
      db.compile("SELECT stamp, room, message, sealed FROM history WHERE (stamp,room,message)<(?,?,?) AND length(sealed)<=16384 " +
        "ORDER BY stamp DESC, room DESC, message DESC LIMIT 64").use { queryRows ->
        queryRows.query(stamp, key, id).use { rows ->
          while (result.size < limit && rows.next()) {
            ++count
            stamp = rows.getInt64(0)
            key = rows.getInt32(1)
            id = rows.getInt64(2)
            if (id <= (allowed[key] ?: Long.MAX_VALUE)) {
              continue
            }
            val row = decode(key, id, rows.getBlob(3)) ?: continue
            if (row.mimeType.isEmpty() && row.text.contains(query, ignoreCase = true)) {
              result.add(HistoryHit(key, row))
            }
          }
        }
      }
      if (64 > count) {
        break
      }
      yield()
    }
    return result
  }

  fun remove(room: Int, id: Long, through: Boolean = false) {
    db.execute("DELETE FROM history WHERE room=? AND message BETWEEN ? AND ?", room, if (through) { 1L } else { id }, id)
  }

  fun retain(rooms: Set<Int>) {
    val stored = db.query("SELECT room FROM history_sync UNION SELECT DISTINCT room FROM history") { it.getInt32(0) }
    for (room in stored) {
      if (room !in rooms) {
        db.transaction {
          db.execute("DELETE FROM history WHERE room=?", room)
          db.execute("DELETE FROM history_sync WHERE room=?", room)
        }
      }
    }
  }

  fun clear() {
    db.execute("DELETE FROM history")
    db.execute("DELETE FROM history_sync")
  }

  fun bytes() = db.query("SELECT COALESCE(SUM(length(sealed)),0) FROM history") { it.getInt64(0) }.single()
}
