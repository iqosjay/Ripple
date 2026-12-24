package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.R
import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.core.SessionController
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
  val online: Boolean = false,
  val sending: Boolean = false,
  val preparing: Boolean = false,
  val attachment: ChatAttachment? = null,
  val status: Int = 0
)

internal data class LoginState(
  val selected: Int = 1001,
  val server: String? = null,
  val challenge: Boolean = false,
  val busy: Boolean = false,
  val status: Int = 0
)

internal class ChatPresenter(private val servers: ServerStore, private val vault: SessionVault) : AutoCloseable {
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

  fun detachLogin() {
    loginView = null
  }

  private fun updateLogin(next: LoginState) {
    login = next
    loginView?.render(next)
  }

  fun select(id: Int) {
    if (!login.busy && login.selected != id) {
      updateLogin(LoginState(selected = id, server = login.server))
    }
  }

  fun resetChallenge() {
    if (!login.busy) {
      updateLogin(login.copy(challenge = false, status = 0))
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

  fun requestCode() = authenticate(null)

  fun verify(code: String) {
    if (login.challenge && 6 == code.length && code.all { it in '0'..'9' }) {
      authenticate(code)
    } else {
      updateLogin(login.copy(status = R.string.login_invalid_code))
    }
  }

  private fun authenticate(code: String?) {
    if (signedIn || login.busy) {
      return
    }
    val endpoint = servers.endpoint() ?: return updateLogin(login.copy(status = R.string.login_setup))
    val id = login.selected
    val link = client
    updateLogin(login.copy(busy = true, status = 0))
    work = scope.launch {
      try {
        val result = withContext(Dispatchers.IO) {
          if (null == code) {
            val opened = link.connect(endpoint)
            if (DemoClient.OK == opened) { link.requestCode(id) } else { opened }
          } else {
            link.login(code)
          }
        }
        if (DemoClient.OK != result) {
          updateLogin(login.copy(busy = false, challenge = DemoClient.INVALID_CODE == result, status = error(result)))
        } else if (null == code) {
          updateLogin(login.copy(busy = false, challenge = true))
        } else {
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
        updateLogin(login.copy(busy = false, challenge = false, status = R.string.demo_storage))
      }
    }
  }

  private suspend fun save(link: DemoClient, id: Int, endpoint: Endpoint) {
    check(id == link.userId)
    val envelope = withContext(Dispatchers.IO) {
      vault.seal(id, endpoint, link.accessToken, link.refreshToken)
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

  private suspend fun recover(link: DemoClient): Int {
    val endpoint = checkNotNull(servers.endpoint())
    val id = state.userId
    val credentials = withContext(Dispatchers.IO) { vault.load(id, endpoint) }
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
          save(link, id, endpoint)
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
    val after = state.messages.lastOrNull()?.id ?: 0L
    val result = withContext(Dispatchers.IO) {
      if (catchUp || null != message || null != request || link.hasMore()) {
        link.poll(after)
      } else {
        link.awaitUpdates(after, 20.seconds.inWholeMilliseconds.toInt())
      }
    }
    if (DemoClient.OK == result) {
      val batch = link.messages
      val messages = if (batch.isEmpty()) { state.messages } else { state.messages + batch }
      publish(state.copy(messages = messages, online = true, status = validation))
    }
    return result
  }

  private fun synchronize() {
    val link = client
    work = scope.launch {
      var backoff = 1
      var connected = state.online
      var catchUp = true
      while (isActive) {
        if (null == switchRoot) {
          wake.receive()
          catchUp = true
          continue
        }
        val result = try {
          if (!connected) {
            val recovery = recover(link)
            currentCoroutineContext().ensureActive()
            connected = DemoClient.OK == recovery
            if (connected) { exchange(link, true) } else { recovery }
          } else {
            exchange(link, catchUp)
          }
        } catch (x: Throwable) {
          currentCoroutineContext().ensureActive()
          null
        }
        if (DemoClient.OK != result) {
          connected = false
          if (DemoClient.REJECTED == result) {
            controller.onRevoked()
          }
          controller.onTransportLost()
          publish(state.copy(online = false, status = result?.let(::error) ?: R.string.demo_storage))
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
    release(explicit && state.online)
    client = DemoClient()
    controller = SessionController(SessionController.NO_ACCOUNT)
    login = LoginState(selected = id, status = if (explicit) { 0 } else { R.string.login_expired })
    state = ChatState(0)
    selectedGroup = null
    pending = null
    validation = 0
    draft = ""
    switchRoot?.invoke()
  }

  private fun release(logout: Boolean) {
    preparation?.cancel()
    preparation = null
    downloads.toList().forEach { it.result.complete(null) }
    downloads.clear()
    pending = null
    val old = client
    val job = work
    work = null
    job?.cancel()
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
