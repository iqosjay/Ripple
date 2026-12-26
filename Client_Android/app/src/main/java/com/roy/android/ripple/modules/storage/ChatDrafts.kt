package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.media.ChatAttachment
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import javax.crypto.SecretKey
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// The composer and the dialog list share one index. Only the selected chat decodes its attachment.
internal class ChatDrafts(private val directory: (() -> File)? = null, private val worker: CoroutineDispatcher? = null) {
  private val storage = worker?.let { CoroutineScope(it) }
  private var store: DraftStore? = null
  private val texts = mutableMapOf<Int, String>()
  private val types = mutableMapOf<Int, String>()
  private var writes = ConcurrentHashMap<Int, String>()
  private var media = ConcurrentHashMap<Int, ByteArray>()
  private var epoch = 0L
  private var ready = false
  var onError: (() -> Unit)? = null

  suspend fun open(account: Int, endpoint: Endpoint, key: () -> SecretKey) {
    if (ready) {
      return
    }
    val version = epoch
    try {
      val saved = withContext(checkNotNull(worker)) {
        store?.close()
        store = null
        val database = DraftStore.open(checkNotNull(directory).invoke(), account, endpoint, key())
        store = database
        database.summaries()
      }
      if (version == epoch) {
        ready = true
        texts.putAll(saved.first)
        types.putAll(saved.second)
      }
    } catch (x: Throwable) {
      currentCoroutineContext().ensureActive()
      if (version == epoch) {
        onError?.invoke()
      }
    }
  }

  fun text(room: Int) = texts[room].orEmpty()
  fun mime(room: Int) = types[room]

  private fun persist(write: (DraftStore) -> Unit) {
    val version = epoch
    // This scope outlives the screen. Close runs after already queued edits on the same worker.
    storage?.launch {
      try {
        write(checkNotNull(store))
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        withContext(Dispatchers.Main.immediate) {
          if (version == epoch) {
            onError?.invoke()
          }
        }
      }
    }
  }

  fun edit(room: Int, value: String) {
    if (0 == room || text(room) == value) {
      return
    }
    if (value.isEmpty()) {
      texts.remove(room)
    } else {
      texts[room] = value
    }
    // Skip superseded keystrokes if a previous write is still in flight.
    val queue = writes
    queue[room] = value
    persist { db ->
      if (queue.remove(room, value)) {
        db.text(room, value)
      }
    }
  }

  fun attach(room: Int, mime: String, bytes: ByteArray) {
    require(0 < room)
    types[room] = mime
    val queue = media
    queue[room] = bytes
    persist { db ->
      db.media(room, mime, bytes)
      queue.remove(room, bytes)
    }
  }

  fun removeAttachment(room: Int) {
    if (null != types.remove(room)) {
      media.remove(room)
      persist { it.media(room, null, null) }
    }
  }

  suspend fun data(room: Int): ByteArray {
    media[room]?.let { return it }
    return withContext(checkNotNull(worker)) { checkNotNull(store).read(room) }
  }

  suspend fun attachment(room: Int): ChatAttachment {
    val mime = checkNotNull(types[room])
    val bytes = data(room)
    return withContext(Dispatchers.Default) { ChatAttachment.restore(mime, bytes) }
  }

  fun release() {
    ++epoch
    ready = false
    texts.clear()
    types.clear()
    writes = ConcurrentHashMap()
    media = ConcurrentHashMap()
    storage?.launch {
      store?.close()
      store = null
    }
  }
}
