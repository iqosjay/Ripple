package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.core.sqlite.SQLiteException
import com.roy.android.ripple.modules.connection.Endpoint
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.Executors
import javax.crypto.BadPaddingException
import javax.crypto.SecretKey
import kotlin.coroutines.CoroutineContext

internal class HistorySnapshot(val sequence: Long, val messages: List<ChatMessage>)

internal class ChatHistory(private val directory: () -> File) {
  private companion object {
    // A new presenter must queue behind any outstanding shutdown of its predecessor.
    val executor = Executors.newSingleThreadExecutor { task ->
      Thread(task, "Ripple SQLite").apply { this.isDaemon = true }
    }
    val worker = executor.asCoroutineDispatcher()
    const val SCHEMA = 1
    const val MAX_RECORD_BYTES = 4096 + 256
  }

  private class Connection(val database: SQLiteDatabase, val records: HistoryRecords)
  private var connection: Connection? = null
  private val file get() = File(directory().canonicalFile, "chat-v1.sqlite")

  private fun close() {
    val previous = connection
    connection = null
    previous?.database?.close()
  }

  private fun erase() {
    val database = file
    for (suffix in listOf("-journal", "-wal", "-shm", "")) {
      val part = File(database.parentFile, database.name + suffix)
      check(!part.exists() || part.delete())
    }
  }

  // Queue cleanup immediately after cancellation, before a new account can open the same file.
  fun release(erase: Boolean) = executor.submit {
    close()
    if (erase) {
      this.erase()
    }
  }

  suspend fun restore(account: Int, endpoint: Endpoint, key: SecretKey): HistorySnapshot = withContext(worker) {
    close()
    val records = HistoryRecords(key, account, endpoint)
    try {
      open(records, coroutineContext)
    } catch (x: Throwable) {
      ensureActive()
      // Never discard a healthy cache for a transient filesystem or key-provider failure.
      val damaged = x is SQLiteException && (SQLiteException.CORRUPT == x.code || SQLiteException.NOT_A_DATABASE == x.code)
      if (!damaged && x !is BadPaddingException && x !is IllegalArgumentException) {
        throw x
      }
      erase()
      open(records, coroutineContext)
    }
  }

  private fun open(records: HistoryRecords, context: CoroutineContext): HistorySnapshot {
    val database = SQLiteDatabase.open(file.absolutePath)
    try {
      database.execute("PRAGMA synchronous=FULL")
      if (0 == database.version) {
        require(!database.hasTable("history"))
        database.transaction {
          database.execute("CREATE TABLE history(id INTEGER PRIMARY KEY CHECK(id >= 0), sealed BLOB NOT NULL) STRICT")
          database.execute("INSERT INTO history VALUES(0, ?)", records.checkpoint(0))
          database.version = SCHEMA
        }
      }
      require(SCHEMA == database.version && database.hasTable("history"))
      val messages = ArrayList<ChatMessage>()
      // Bound the BLOB in SQL before JNI allocates a byte array for untrusted storage.
      val query = "SELECT id, CASE WHEN length(sealed) <= $MAX_RECORD_BYTES THEN sealed END FROM history ORDER BY id"
      val sequence = database.compile(query).use { statement ->
        statement.query().use { cursor ->
          require(cursor.next() && 0L == cursor.getInt64(0))
          val through = records.sequence(requireNotNull(cursor.getBlob(1)))
          while (cursor.next()) {
            context.ensureActive()
            val id = cursor.getInt64(0)
            require(messages.size + 1L == id && through >= id)
            messages.add(records.open(id, requireNotNull(cursor.getBlob(1))))
          }
          require(messages.size.toLong() == through)
          through
        }
      }
      connection = Connection(database, records)
      return HistorySnapshot(sequence, messages)
    } catch (x: Throwable) {
      database.close()
      throw x
    }
  }

  suspend fun append(after: Long, batch: Array<out ChatMessage>): Long = withContext(worker) {
    val current = checkNotNull(connection)
    val database = current.database
    val records = current.records
    var sequence = after
    database.transaction {
      val query = "SELECT sealed FROM history WHERE id=0 AND length(sealed) <= $MAX_RECORD_BYTES"
      val checkpoint = database.query(query) { records.sequence(it.getBlob(0)) }.single()
      check(checkpoint == after)
      database.compile("INSERT INTO history VALUES(?, ?)").use { insert ->
        for (message in batch) {
          ensureActive()
          // Only the current one-chat transport guarantees one message for every consecutive event.
          require(Long.MAX_VALUE != sequence && sequence + 1 == message.id)
          insert.bind(message.id, records.seal(message)).stepThis()
          ++sequence
        }
      }
      database.execute("UPDATE history SET sealed=? WHERE id=0", records.checkpoint(sequence))
    }
    sequence
  }
}
