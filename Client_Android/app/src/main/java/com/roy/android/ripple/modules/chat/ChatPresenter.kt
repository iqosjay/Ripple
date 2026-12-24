package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.core.SessionController
import com.roy.android.ripple.core.sqlite.SQLiteException
import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.connection.ServerStore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

internal typealias ChatMessage = DemoClient.Message

internal data class ChatState(
  val userId: Int,
  val messages: List<ChatMessage> = emptyList(),
  val sequence: Long = 0,
  val online: Boolean = false,
  val sending: Boolean = false,
  val preparing: Boolean = false,
  val attachment: ChatAttachment? = null,
  val status: Int = 0
)

internal class ChatPresenter(
  private val servers: ServerStore,
  private val vault: SessionVault,
  private val history: ChatHistory
) : AutoCloseable {
  interface View {
    fun render(state: ChatState)
  }

  interface LoginView {
    fun render(state: LoginState)
  }

  private class Pending(val text: String, val media: ChatAttachment?, val id: ByteArray = newOperationId())
  private class Download(val message: ChatMessage, val result: CompletableDeferred<ByteArray?> = CompletableDeferred())

  private val scope = MainScope()
  private val wake = Channel<Unit>(Channel.CONFLATED)
  private var view: View? = null
  private var loginView: LoginView? = null
  private var switchRoot: (() -> Unit)? = null
  private var login = LoginState()
  private var state = ChatState(vault.account)
  private var client = DemoClient()
  private var controller = SessionController(
    if (0 == state.userId) { SessionController.NO_ACCOUNT } else { SessionController.SAVED_ACCOUNT }
  )
  private var work: Job? = null
  private var pending: Pending? = null
  private var preparation: Job? = null
  private val downloads = ArrayDeque<Download>()
  private var validation = 0
  var draft = ""
  var selectedGroup: ChatTarget.Group? = null
  val signedIn get() = SessionController.DIALOGS == controller.currentScreen()
  val userId get() = state.userId

  init {
    // Finish a switch if the previous process exited after the vault was cleared.
    if (0 == state.userId) {
      history.release(erase = true)
      servers.activatePending()
    }
  }

  fun start(navigate: () -> Unit) {
    switchRoot = navigate
    if (signedIn && null == work) {
      synchronize()
    }
    retry()
  }

  fun stop() {
    switchRoot = null
    client.wake()
  }

  fun attach(view: View) {
    this.view = view
    view.render(state)
  }

  fun detach(view: View) {
    if (this.view === view) {
      this.view = null
    }
  }

  fun attachLogin(view: LoginView) {
    loginView = view
    val server = servers.endpoint()?.let { "${it.ip}:${it.port}" }
    updateLogin(login.copy(server = server))
  }

  fun detachLogin(view: LoginView) {
    if (loginView === view) {
      loginView = null
    }
  }

  private fun updateLogin(next: LoginState) {
    login = next
    loginView?.render(next)
  }

  fun select(account: DemoAccount?) {
    val next = login.select(account)
    if (next !== login) {
      updateLogin(next)
    }
  }

  fun editEmail(value: String) {
    val next = login.edit(value)
    if (next.challenge != login.challenge || next.resendAtMs != login.resendAtMs || next.status != login.status) {
      updateLogin(next)
    } else {
      login = next
    }
  }

  fun resetChallenge() {
    if (!login.busy) {
      updateLogin(login.copy(pending = null, resendAtMs = 0L, status = 0))
    }
  }

  private fun error(code: Int): Int = when (code) {
    DemoClient.INVALID_CODE   -> R.string.login_invalid_code
    DemoClient.RATE_LIMITED   -> R.string.login_throttled
    DemoClient.TIMEOUT        -> R.string.server_timeout
    DemoClient.TLS_ERROR      -> R.string.server_tls_error
    DemoClient.PROTOCOL_ERROR -> R.string.server_protocol_error
    DemoClient.UNSUPPORTED    -> R.string.login_unsupported
    DemoClient.UNAVAILABLE    -> R.string.demo_unavailable
    DemoClient.INVALID        -> R.string.demo_invalid_message
    else                      -> R.string.server_network_error
  }

  private fun DemoClient.connect(endpoint: Endpoint): Int = open(endpoint.ip, endpoint.port, endpoint.ca, endpoint.device)

  fun requestCode() {
    if (signedIn || login.busy || 0L < login.remainingMs(SystemClock.elapsedRealtime())) {
      return
    }
    if (null == login.selected && !DemoClient.validEmail(login.address)) {
      return updateLogin(login.copy(status = R.string.login_invalid_email))
    }
    authenticate(null)
  }

  fun verify(code: String) {
    if (signedIn || login.busy) {
      return
    }
    if (login.challenge && 6 == code.length && code.all { it in '0'..'9' }) {
      authenticate(code)
    } else {
      updateLogin(login.copy(status = R.string.login_invalid_code))
    }
  }

  private fun DemoClient.authenticate(endpoint: Endpoint, attempt: LoginState, code: String?): Int {
    val account = attempt.selected
    if (null != code) {
      if (null != account) {
        return login(code)
      }
      val challenge = checkNotNull(attempt.pending)
      return challenge.operation.run({ connect(endpoint) }) { login(code, attempt.address, challenge.id, it) }
    }
    // Keep the existing stream alive for demo resends, including throttled requests.
    if (!attempt.challenge) {
      val opened = connect(endpoint)
      if (DemoClient.OK != opened) {
        return opened
      }
    }
    if (null != account) {
      return requestCode(account.id)
    }
    return EmailOperation().run({ connect(endpoint) }) { requestCode(attempt.address, it) }
  }

  private fun authenticate(code: String?) {
    if (signedIn || login.busy) {
      return
    }
    val endpoint = servers.endpoint() ?: return updateLogin(login.copy(status = R.string.login_setup))
    val attempt = login
    val link = client
    updateLogin(login.copy(busy = true, status = 0))
    work = scope.launch {
      try {
        val result = withContext(Dispatchers.IO) { link.authenticate(endpoint, attempt, code) }
        val resendAt = if (null == code) { SystemClock.elapsedRealtime() + link.resendAfterMs } else { attempt.resendAtMs }
        if (DemoClient.OK != result) {
          val interrupted = null == attempt.selected && EmailOperation.transportFailure(result)
          val challenge = when {
            DemoClient.INVALID_CODE == result                -> attempt.pending?.let { LoginChallenge(it.id) }
            DemoClient.RATE_LIMITED == result || interrupted -> attempt.pending
            else                                             -> null
          }
          val status = when {
            DemoClient.INVALID != result -> error(result)
            null != code                 -> R.string.login_invalid_code
            null != attempt.selected     -> R.string.login_demo_unavailable
            else                         -> R.string.login_unsupported
          }
          updateLogin(attempt.copy(pending = challenge, resendAtMs = resendAt, status = status))
        } else if (null == code) {
          updateLogin(attempt.copy(pending = LoginChallenge(link.challengeId), resendAtMs = resendAt, status = 0))
        } else {
          val id = link.userId
          check(0 < id && (null == attempt.selected || attempt.selected.id == id))
          save(link, id, endpoint)
          controller.close()
          controller = SessionController(SessionController.AUTHENTICATED)
          state = ChatState(id, online = true)
          login = LoginState()
          switchRoot?.invoke()
          synchronize()
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        updateLogin(login.copy(busy = false, pending = null, status = R.string.demo_storage))
      }
    }
  }

  private suspend fun save(link: DemoClient, id: Int, endpoint: Endpoint, credentials: Credentials? = null) {
    check(id == link.userId)
    val envelope = withContext(Dispatchers.IO) {
      vault.seal(id, endpoint, link.accessToken, link.refreshToken, credentials?.historyKey)
    }
    // Publish on the same dispatcher as logout so a cancelled attempt cannot restore a cleared account.
    vault.save(id, envelope)
  }

  fun prepareAttachment(sendWhenReady: Boolean = false, load: () -> ChatAttachment) {
    if (!signedIn || null != pending || state.preparing) {
      return
    }
    validation = 0
    publish(state.copy(preparing = true, attachment = null, status = 0))
    preparation = scope.launch {
      val attachment = try {
        withContext(Dispatchers.IO) { load() }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        validation = if (x is MediaTooLarge) { R.string.media_too_large } else { R.string.media_invalid }
        null
      }
      publish(state.copy(preparing = false, attachment = attachment, status = validation))
      if (sendWhenReady && null != attachment && state.online) {
        send()
      }
    }
  }

  fun clearAttachment() {
    if (null == pending) {
      preparation?.cancel()
      preparation = null
      validation = 0
      publish(state.copy(preparing = false, attachment = null, status = 0))
    }
  }

  // The presenter owns the connection. Recycled rows can withdraw a queued request without closing it.
  suspend fun download(message: ChatMessage): ByteArray? {
    if (!signedIn || !state.online || message !in state.messages) {
      return null
    }
    val request = Download(message)
    downloads.addLast(request)
    retry()
    try {
      return request.result.await()
    } finally {
      downloads.remove(request)
    }
  }

  fun send() {
    if (!state.online || null != pending || state.preparing) {
      return
    }
    val media = state.attachment
    val text = if (null == media) { MessageText.normalize(draft) } else { "" }
    if (null == media && !MessageText.valid(text)) {
      validation = R.string.demo_invalid_message
      publish(state.copy(status = validation))
      return
    }
    validation = 0
    pending = Pending(text, media)
    publish(state.copy(sending = true, status = 0))
    retry()
  }

  fun retry() {
    client.wake()
    wake.trySend(Unit)
  }

  private fun publish(next: ChatState) {
    if (next != state) {
      state = next
      view?.render(next)
    }
  }

  private suspend fun restoreHistory(): Credentials {
    val endpoint = checkNotNull(servers.endpoint())
    val id = state.userId
    val credentials = withContext(Dispatchers.IO) { vault.load(id, endpoint) }
    credentials.upgrade?.let { vault.save(id, it) }
    if (null != demoPeer(id)) {
      val saved = history.restore(id, endpoint, credentials.historyKey)
      clearDownloads()
      publish(state.copy(messages = saved.messages, sequence = saved.sequence))
    } else {
      history.release(erase = true)
    }
    return credentials
  }

  private suspend fun recover(link: DemoClient, restored: Credentials?): Int {
    val endpoint = checkNotNull(servers.endpoint())
    val id = state.userId
    val credentials = restored ?: withContext(Dispatchers.IO) { vault.load(id, endpoint) }
    val opened = withContext(Dispatchers.IO) { link.connect(endpoint) }
    if (DemoClient.OK != opened) {
      return opened
    }
    var action = controller.onTransportReady()
    while (SessionController.RESUME == action || SessionController.REFRESH == action) {
      val attempt = controller.attempt
      val result = withContext(Dispatchers.IO) {
        if (SessionController.RESUME == action) {
          link.resume(credentials.access)
        } else {
          link.refresh(credentials.refresh, credentials.operation)
        }
      }
      if (DemoClient.OK == result) {
        if (id != link.userId) {
          return DemoClient.PROTOCOL_ERROR
        }
        if (SessionController.REFRESH == action) {
          save(link, id, endpoint, credentials)
        }
      }
      val outcome = when (result) {
        DemoClient.OK       -> SessionController.ACCEPTED
        DemoClient.REJECTED -> SessionController.CREDENTIAL_REJECTED
        else                -> SessionController.TEMPORARY_FAILURE
      }
      action = controller.onReply(attempt, outcome)
      if (SessionController.CLEAR_SESSION == action) {
        signOut(false)
        return DemoClient.REJECTED
      }
      if (SessionController.RETRY_LATER == action) {
        return result
      }
    }
    return if (SessionController.SYNCHRONIZE == action) {
      DemoClient.OK
    } else {
      DemoClient.PROTOCOL_ERROR
    }
  }

  // Only this loop touches the authenticated link. Reuse the message UUID if the reply was lost.
  private suspend fun exchange(link: DemoClient, catchUp: Boolean): Int {
    val message = pending
    if (null != message) {
      val media = message.media
      val result = withContext(Dispatchers.IO) {
        if (null == media) {
          link.send(message.id, message.text)
        } else {
          link.sendMedia(message.id, media.data, media.mimeType, media.width, media.height, media.durationMs)
        }
      }
      if (DemoClient.OK != result && DemoClient.INVALID != result && DemoClient.UNAVAILABLE != result && DemoClient.UNSUPPORTED != result) {
        return result
      }
      pending = null
      if (DemoClient.OK == result && null == media && MessageText.normalize(draft) == message.text) {
        draft = ""
      }
      validation = when {
        DemoClient.OK == result                       -> 0
        null != media && DemoClient.INVALID == result -> R.string.media_invalid
        else                                          -> error(result)
      }
      publish(state.copy(sending = false, attachment = if (DemoClient.OK == result) { null } else { media }, status = validation))
    }
    // Give new messages a turn between downloads, even with an entire screen of images to fetch.
    val request = downloads.firstOrNull()
    if (null != request && !catchUp && null == message) {
      val (data, status) = withContext(Dispatchers.IO) { link.download(request.message) to link.downloadStatus }
      if (DemoClient.OK != status && DemoClient.INVALID != status && DemoClient.UNAVAILABLE != status && DemoClient.UNSUPPORTED != status) {
        return status
      }
      downloads.remove(request)
      request.result.complete(data)
    }
    val after = state.sequence
    val (result, batch) = withContext(Dispatchers.IO) {
      val status = if (catchUp || null != message || null != request || link.hasMore()) {
        link.poll(after)
      } else {
        link.awaitUpdates(after, 20.seconds.inWholeMilliseconds.toInt())
      }
      status to if (DemoClient.OK == status) { link.messages } else { emptyArray<ChatMessage>() }
    }
    if (DemoClient.OK == result) {
      if (batch.isEmpty()) {
        publish(state.copy(online = true, status = validation))
      } else {
        if (null == demoPeer(state.userId)) {
          return DemoClient.PROTOCOL_ERROR
        }
        // A failed transaction must leave both the visible list and the next poll cursor untouched.
        val through = history.append(after, batch)
        publish(state.copy(messages = state.messages + batch, sequence = through, online = true, status = validation))
      }
    }
    return result
  }

  private fun synchronize() {
    val link = client
    work = scope.launch {
      var backoff = 1
      var connected = state.online
      var catchUp = true
      var restored = false
      while (isActive) {
        if (null == switchRoot) {
          wake.receive()
          catchUp = true
          continue
        }
        var storageError = R.string.demo_storage
        val result = try {
          val credentials = if (restored) { null } else { restoreHistory() }
          restored = true
          if (!connected) {
            val recovery = recover(link, credentials)
            currentCoroutineContext().ensureActive()
            connected = DemoClient.OK == recovery
            if (connected) { exchange(link, true) } else { recovery }
          } else {
            exchange(link, catchUp)
          }
        } catch (x: Throwable) {
          currentCoroutineContext().ensureActive()
          if (x is SQLiteException) {
            storageError = R.string.chat_storage_error
          }
          restored = false
          null
        }
        if (DemoClient.OK != result) {
          connected = false
          if (DemoClient.REJECTED == result) {
            controller.onRevoked()
          }
          controller.onTransportLost()
          publish(state.copy(online = false, status = result?.let(::error) ?: storageError))
          withTimeoutOrNull(backoff.seconds) { wake.receive() }
          backoff = minOf(30, 2 * backoff)
        } else {
          backoff = 1
          catchUp = false
        }
      }
    }
  }

  fun logout() = signOut(true)

  private fun signOut(explicit: Boolean) {
    val id = state.userId
    controller.onLogout()
    vault.clear()
    servers.activatePending()
    release(explicit && state.online, eraseHistory = true)
    client = DemoClient()
    controller = SessionController(SessionController.NO_ACCOUNT)
    login = LoginState(selected = DemoAccount.forId(id), status = if (explicit) { 0 } else { R.string.login_expired })
    state = ChatState(0)
    selectedGroup = null
    pending = null
    validation = 0
    draft = ""
    switchRoot?.invoke()
  }

  private fun clearDownloads() {
    downloads.toList().forEach { it.result.complete(null) }
    downloads.clear()
  }

  private fun release(logout: Boolean, eraseHistory: Boolean = false) {
    preparation?.cancel()
    preparation = null
    clearDownloads()
    pending = null
    val old = client
    val job = work
    work = null
    job?.cancel()
    history.release(eraseHistory)
    old.cancelTransfer()
    old.wake()
    controller.close()
    // Never close a native handle underneath an in-flight blocking call.
    CoroutineScope(Dispatchers.IO).launch {
      job?.join()
      old.use {
        if (logout) {
          it.logout()
        }
      }
    }
  }

  override fun close() {
    stop()
    release(false)
    scope.cancel()
  }
}
