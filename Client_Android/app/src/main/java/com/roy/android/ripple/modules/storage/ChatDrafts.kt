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
  private val edits = mutableMapOf<Int, Any>()
  private var writes = ConcurrentHashMap<Int, Any>()
  val dialogs = DialogSync(::text) { room, settings, value ->
    if (value.isEmpty()) {
      texts.remove(room)
    } else {
      texts[room] = value
    }
    val queue = writes
    // Consecutive keystrokes can share equal metadata but carry different text.
    val ticket = Any()
    queue[room] = ticket
    persist { db ->
      if (queue.remove(room, ticket)) {
        db.dialog(room, settings, value)
      }
    }
  }
  private var media = ConcurrentHashMap<Int, ByteArray>()
  private var epoch = 0L
  private var ready = false
  var onError: (() -> Unit)? = null

  suspend fun open(account: Int, endpoint: Endpoint, key: SecretKey) {
    if (ready) {
      return
    }
    val version = epoch
    try {
      val saved = withContext(checkNotNull(worker)) {
        store?.close()
        store = null
        val database = DraftStore.open(checkNotNull(directory).invoke(), account, endpoint, key)
        store = database
        database.summaries() to database.dialogs()
      }
      if (version == epoch) {
        ready = true
        texts.putAll(saved.first.first)
        types.putAll(saved.first.second)
        dialogs.restore(saved.second, texts.keys)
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
  fun editToken(room: Int) = edits[room]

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
    edits[room] = Any()
    dialogs.edited(room)
    if (value.isEmpty()) {
      dialogs.flush(room)
    }
  }

  fun attach(room: Int, mime: String, bytes: ByteArray) {
    require(0 != room)
    edits[room] = Any()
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
      edits[room] = Any()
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

  fun release(erase: Boolean) {
    ++epoch
    ready = false
    dialogs.clear()
    texts.clear()
    types.clear()
    edits.clear()
    writes = ConcurrentHashMap()
    media = ConcurrentHashMap()
    storage?.launch {
      val previous = store
      store = null
      runCatching {
        previous?.use {
          if (erase) {
            it.erase()
          }
        }
      }
    }
  }
}
