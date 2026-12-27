package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.modules.connection.Endpoint
import java.io.File
import java.security.SecureRandom
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

// A draft belongs to the author, not the expiring session or the evictable media cache.
internal class DraftStore private constructor(
  private val db: SQLiteDatabase,
  private val owner: ByteArray,
  private val cipher: StorageCipher
) : AutoCloseable {
  companion object {
    private const val TEXT = 0
    private const val MIME = 1
    private const val DATA = 2
    private const val DIALOG = 3

    fun open(directory: File, account: Int, endpoint: Endpoint, key: SecretKey): DraftStore {
      val wrapper = StorageCipher(key, "drafts.key.v1", account, endpoint)
      val owner = wrapper.namespace
      // Resolve the application directory before SQLite applies NOFOLLOW to the database file.
      val db = SQLiteDatabase.open(File(directory.canonicalFile, "drafts.sqlite").absolutePath)
      try {
        db.execute("CREATE TABLE IF NOT EXISTS draft_keys(owner BLOB PRIMARY KEY, sealed BLOB NOT NULL) STRICT")
        db.execute("CREATE TABLE IF NOT EXISTS drafts(owner BLOB NOT NULL, chat INTEGER NOT NULL, part INTEGER NOT NULL, " +
          "sealed BLOB NOT NULL, PRIMARY KEY(owner, chat, part)) STRICT")
        // Only the small data key crosses the Android Keystore boundary, even for large videos.
        val wrapped = db.query("SELECT sealed FROM draft_keys WHERE owner=?", arrayOf(owner)) { it.getBlob(0) }.singleOrNull()
        val bytes = if (null == wrapped) {
          ByteArray(32).also { SecureRandom().nextBytes(it) }
        } else {
          wrapper.open(wrapped)
        }
        try {
          require(32 == bytes.size)
          if (null == wrapped) {
            db.execute("INSERT INTO draft_keys VALUES(?,?)", owner, wrapper.seal(bytes))
          }
          val cipher = StorageCipher(SecretKeySpec(bytes, "AES"), "drafts.v1", account, endpoint)
          return DraftStore(db, owner, cipher)
        } finally {
          bytes.fill(0)
        }
      } catch (x: Throwable) {
        db.close()
        throw x
      }
    }
  }

  private fun binding(room: Int, part: Int) = (room.toLong() shl 2) + part

  fun summaries(): Pair<Map<Int, String>, Map<Int, String>> {
    val texts = mutableMapOf<Int, String>()
    val types = mutableMapOf<Int, String>()
    // Never read attachment bytes while building the dialog list.
    db.compile("SELECT chat, part, sealed FROM drafts WHERE owner=? AND part IN (?,?)").use { query ->
      query.query(owner, TEXT, MIME).use { rows ->
        while (rows.next()) {
          val room = rows.getInt32(0)
          val part = rows.getInt32(1)
          try {
            val value = cipher.open(checkNotNull(rows.getBlob(2)), binding(room, part)).decodeToString()
            if (TEXT == part) {
              texts[room] = value
            } else {
              types[room] = value
            }
          } catch (x: Throwable) {
            // One damaged field must not hide the user's other drafts.
          }
        }
      }
    }
    return texts to types
  }

  private fun write(room: Int, part: Int, value: ByteArray?) {
    if (null == value) {
      db.execute("DELETE FROM drafts WHERE owner=? AND chat=? AND part=?", owner, room, part)
    } else {
      db.execute("INSERT OR REPLACE INTO drafts VALUES(?,?,?,?)", owner, room, part, cipher.seal(value, binding(room, part)))
    }
  }

  fun text(room: Int, value: String) = write(room, TEXT, value.takeIf { it.isNotEmpty() }?.toByteArray())

  fun dialogs(): Map<Int, DialogSettings> {
    val result = mutableMapOf<Int, DialogSettings>()
    db.compile("SELECT chat,sealed FROM drafts WHERE owner=? AND part=?").use { query ->
      query.query(owner, DIALOG).use { rows ->
        while (rows.next()) {
          val room = rows.getInt32(0)
          try {
            val bytes = cipher.open(checkNotNull(rows.getBlob(1)), binding(room, DIALOG))
            result[room] = DialogSettings.decode(bytes)
          } catch (x: Throwable) {
            // Leave the independent draft recoverable if the settings record is damaged.
          }
        }
      }
    }
    return result
  }

  fun dialog(room: Int, value: DialogSettings, draft: String) {
    db.transaction {
      text(room, draft)
      write(room, DIALOG, value.encode())
    }
  }

  fun media(room: Int, mime: String?, data: ByteArray?) {
    require(0 != room && (null == mime) == (null == data))
    require(null == data || data.size in 1..RippleClient.MAX_MEDIA_BYTES)
    db.transaction {
      write(room, MIME, mime?.toByteArray())
      write(room, DATA, data)
    }
  }

  fun read(room: Int): ByteArray {
    val sealed = db.query("SELECT sealed FROM drafts WHERE owner=? AND chat=? AND part=? AND length(sealed)<=?",
      arrayOf(owner, room, DATA, RippleClient.MAX_MEDIA_BYTES + 28)) { checkNotNull(it.getBlob(0)) }.single()
    return cipher.open(sealed, binding(room, DATA))
  }

  override fun close() = db.close()
}
