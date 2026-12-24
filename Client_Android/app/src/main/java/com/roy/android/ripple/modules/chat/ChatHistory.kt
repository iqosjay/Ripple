package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DemoClient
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

internal class HistorySnapshot(
  val sequence: Long,
  val messages: List<ChatMessage>,
  val pendingDeletes: List<PendingDelete>,
  val revision: Long
)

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

  private class Connection(
    val database: SQLiteDatabase,
    val records: HistoryRecords,
    var state: HistoryCheckpoint,
    var rows: List<HistoryRow>
  )

  // A local delete and a network batch can post their results back to the UI in either order.
  private var revision = 0L
  private var connection: Connection? = null
  private val file get() = File(directory().canonicalFile, "chat-v1.sqlite")

  private fun Connection.snapshot(): HistorySnapshot {
    val visible = ArrayList<ChatMessage>(rows.size)
    val pending = ArrayList<PendingDelete>()
    for (row in rows) {
      if (null == row.pending) {
        visible.add(row.message)
      } else {
        pending.add(row.pending)
      }
    }
    return HistorySnapshot(state.sequence, visible, pending, ++revision)
  }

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
          database.execute("INSERT INTO history VALUES(0, ?)", records.checkpoint(HistoryCheckpoint(0, 0, 0)))
          database.version = SCHEMA
        }
      }
      require(SCHEMA == database.version && database.hasTable("history"))
      val rows = ArrayList<HistoryRow>()
      // Bound the BLOB in SQL before JNI allocates a byte array for untrusted storage.
      val query = "SELECT id, CASE WHEN length(sealed) <= $MAX_RECORD_BYTES THEN sealed END FROM history ORDER BY id"
      val state = database.compile(query).use { statement ->
        statement.query().use { cursor ->
          require(cursor.next() && 0L == cursor.getInt64(0))
          val checkpoint = records.state(requireNotNull(cursor.getBlob(1)))
          while (cursor.next()) {
            context.ensureActive()
            val id = cursor.getInt64(0)
            require(rows.size < checkpoint.count && id <= checkpoint.lastId)
            rows.add(records.open(id, requireNotNull(cursor.getBlob(1))))
          }
          require(rows.size == checkpoint.count)
          checkpoint
        }
      }
      val current = Connection(database, records, state, rows)
      val saved = current.snapshot()
      connection = current
      return saved
    } catch (x: Throwable) {
      database.close()
      throw x
    }
  }

  // Keep the working copy private until SQLite has committed the cursor and all affected rows.
  private fun Connection.edit(block: (ArrayList<HistoryRow>) -> HistoryCheckpoint): HistorySnapshot {
    val next = ArrayList(rows)
    var checkpoint = state
    database.transaction {
      val query = "SELECT sealed FROM history WHERE id=0 AND length(sealed) <= $MAX_RECORD_BYTES"
      check(state == database.query(query) { records.state(it.getBlob(0)) }.single())
      checkpoint = block(next)
      database.execute("UPDATE history SET sealed=? WHERE id=0", records.checkpoint(checkpoint))
    }
    state = checkpoint
    rows = next
    return snapshot()
  }

  private fun Connection.replace(rows: MutableList<HistoryRow>, index: Int, row: HistoryRow) {
    database.execute("UPDATE history SET sealed=? WHERE id=?", records.seal(row), row.message.id)
    rows[index] = row
  }

  suspend fun enqueueDelete(id: Long, forEveryone: Boolean): HistorySnapshot = setPending(id, PendingDelete(id, newOperationId(), forEveryone))

  suspend fun cancelDelete(id: Long): HistorySnapshot = setPending(id, null)

  private suspend fun setPending(id: Long, pending: PendingDelete?): HistorySnapshot = withContext(worker) {
    val current = checkNotNull(connection)
    val index = current.rows.binarySearchBy(id) { it.message.id }
    val row = current.rows.getOrNull(index)
    if (null == row || (null == row.pending) == (null == pending)) {
      return@withContext current.snapshot()
    }
    current.edit { rows ->
      current.replace(rows, index, row.copy(pending = pending))
      current.state
    }
  }

  suspend fun append(after: Long, batch: Array<out DemoClient.Update>): HistorySnapshot = withContext(worker) {
    val current = checkNotNull(connection)
    check(current.state.sequence == after)
    current.edit { rows ->
      var sequence = after
      var lastId = current.state.lastId
      current.database.compile("INSERT INTO history VALUES(?, ?)").use { insert ->
        for (event in batch) {
          ensureActive()
          require(Long.MAX_VALUE != sequence && sequence + 1 == event.sequence)
          val message = event.message
          if (null != message) {
            require(lastId < message.id)
            val row = HistoryRow(message)
            insert.bind(message.id, current.records.seal(row)).stepThis()
            rows.add(row)
            lastId = message.id
          } else if (0 < event.readId) {
            val index = rows.binarySearchBy(event.readId) { it.message.id }
            val row = requireNotNull(rows.getOrNull(index))
            require(row.message.sender != event.readerId)
            if (!row.message.isRead) {
              current.replace(rows, index, row.copy(message = row.message.asRead()))
            }
          } else {
            // Replayed history can include both a redacted original and its final tombstone.
            event.deletedIds?.forEach { id ->
              require(0 < id)
              lastId = maxOf(lastId, id)
              val index = rows.binarySearchBy(id) { it.message.id }
              if (0 <= index) {
                current.database.execute("DELETE FROM history WHERE id=?", id)
                rows.removeAt(index)
              }
            }
          }
          ++sequence
        }
      }
      HistoryCheckpoint(sequence, rows.size, lastId)
    }
  }
}
