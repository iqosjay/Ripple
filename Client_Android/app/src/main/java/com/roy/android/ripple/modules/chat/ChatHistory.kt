package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.modules.connection.Endpoint
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.Executors
import javax.crypto.SecretKey
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.withContext

internal data class ReadingPosition(val message: Long, val offset: Int) {
  fun resolve(ids: List<Long>): Int {
    val index = ids.binarySearch(message)
    return if (0 <= index) { index } else { (-index - 1).coerceAtMost(ids.lastIndex) }
  }
}

// Positive keys identify peers, negative keys identify groups. A missing row means follow latest.
internal class ChatHistory(private val directory: () -> File) {
  private companion object {
    val executor = Executors.newSingleThreadExecutor { task ->
      Thread(task, "Ripple positions").apply { this.isDaemon = true }
    }
    val worker = executor.asCoroutineDispatcher()
  }

  private val file get() = File(directory().canonicalFile, "positions.sqlite")
  private var database: SQLiteDatabase? = null
  private var cipher: StorageCipher? = null
  private val positions = mutableMapOf<Int, ReadingPosition>()
  private var epoch = 0L

  operator fun get(id: Int) = positions[id]

  suspend fun open(account: Int, endpoint: Endpoint, key: SecretKey) {
    val version = epoch
    val saved = withContext(worker) {
      database?.close()
      val codec = StorageCipher(key, "positions.v1", account, endpoint)
      cipher = codec
      val result = mutableMapOf<Int, ReadingPosition>()
      val db = SQLiteDatabase.open(file.absolutePath)
      database = db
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
        val bytes = ByteBuffer.allocate(12).putLong(value.message).putInt(value.offset).array()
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
    positions.clear()
    return executor.submit {
      database?.close()
      database = null
      cipher = null
      if (erase) {
        for (suffix in listOf("", "-journal", "-shm", "-wal")) {
          File(file.path + suffix).delete()
        }
      }
    }
  }
}
