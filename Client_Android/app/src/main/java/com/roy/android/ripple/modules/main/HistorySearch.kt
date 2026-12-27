package com.roy.android.ripple.modules.main

import com.roy.android.ripple.modules.storage.ChatHistory
import com.roy.android.ripple.modules.storage.HistoryHit
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal class HistorySearch(private val history: ChatHistory, private val changed: () -> Unit) {
  private val scope = MainScope()
  private var job: Job? = null
  private var query = ""
  private var allowed = emptyMap<Int, Long>()
  private var version = -1L
  private var limit = 60
  private var more = false
  var results = emptyList<HistoryHit>()
    private set
  val loading get() = null != job

  fun update(text: String, rooms: Map<Int, Long>) {
    val reset = text != query || rooms != allowed
    if (reset) {
      stop()
      query = text
      allowed = rooms
    } else if (loading || version == history.messageVersion) {
      return
    }
    if (text.isBlank() || rooms.isEmpty()) {
      return
    }
    job = scope.launch {
      if (reset) {
        delay(160L)
      }
      version = history.messageVersion
      val page = history.search(text, rooms, limit + 1)
      more = page.size > limit
      results = page.take(limit)
      job = null
      changed()
    }
  }

  fun loadMore() {
    if (more && !loading) {
      limit += 60
      version = -1L
      update(query, allowed)
    }
  }

  fun stop() {
    job?.cancel()
    job = null
    query = ""
    allowed = emptyMap()
    results = emptyList()
    version = -1L
    limit = 60
    more = false
  }

  fun close() {
    stop()
    scope.cancel()
  }
}
