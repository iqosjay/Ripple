package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.core.SessionController
import com.roy.android.ripple.core.sqlite.SQLiteException
import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.connection.ServerStore
import com.roy.android.ripple.modules.profile.ProfileSync
import com.roy.android.ripple.modules.profile.Profiles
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
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

internal typealias ChatMessage = RippleClient.Message

internal data class ChatState(
  val userId: Int,
  val messages: List<ChatMessage> = emptyList(),
  val unread: Int = 0,
  val profiles: Profiles = Profiles(),
  val online: Boolean = false,
  val sending: Boolean = false,
  val preparing: Boolean = false,
  val attachment: ChatAttachment? = null,
  val status: Int = 0
)

internal class ChatPresenter(
  private val servers: ServerStore,
  private val vault: SessionVault,
  val history: ChatHistory
) : AutoCloseable {
  interface View {
    fun render(state: ChatState)
  }

  interface LoginView {
    fun render(state: LoginState)
  }

  private class Pending(val peer: Int, val media: ChatAttachment, val id: ByteArray = newOperationId())
  private class Download(val peer: Int, val message: ChatMessage, val result: CompletableDeferred<ByteArray?> = CompletableDeferred())

  private val scope = MainScope()
  private val wake = Channel<Unit>(Channel.CONFLATED)
  private var view: View? = null
  private var loginView: LoginView? = null
  private var switchRoot: (() -> Unit)? = null
  var login = LoginState()
    private set
  private val handoff = RegistrationHandoff()
  private var state = ChatState(vault.account)
  private var client = RippleClient()
  private var controller = SessionController(
    if (0 == state.userId) { SessionController.NO_ACCOUNT } else { SessionController.SAVED_ACCOUNT }
  )
  private var work: Job? = null
  private var pending: Pending? = null
  private var preparation: Job? = null
  private val downloads = ArrayDeque<Download>()
  val thumbnails = object : android.util.LruCache<Pair<Int, Long>, android.graphics.Bitmap>(8 * 1024 * 1024) {
    override fun sizeOf(key: Pair<Int, Long>, value: android.graphics.Bitmap) = value.allocationByteCount
  }
  private var profiles = ProfileSync()
  var groups = GroupSync(::retry) { view?.render(state) }
    private set
  var direct = DirectSync(::retry) { view?.render(state) }
    private set
  var contacts = newContacts()
    private set
  private fun newContacts() = ContactSync(::retry, vault::seenRequests, vault::markRequests) { view?.render(state) }

  private var validation = 0
  var selectedGroup: ChatTarget.Group? = null
  val signedIn get() = SessionController.DIALOGS == controller.currentScreen()
  val userId get() = state.userId
  fun activeAddress() = servers.endpoint()?.let { "${it.ip}:${it.port}" }
  fun profile(id: Int) = state.profiles.entries[id]

  fun previewProfile(profile: RippleClient.Profile) {
    if (signedIn && profiles.preview(profile)) {
      retry()
    }
  }

  fun refreshProfile(id: Int) {
    if (signedIn) {
      profiles.request(id)
      retry()
    }
  }

  fun updateProfile(id: Int, nickname: String? = null, avatar: ByteArray? = null): Boolean {
    if (!signedIn || userId != id || !state.online || !(state.profiles.available ?: false) || !profiles.save(nickname, avatar)) {
      return false
    }
    publish(state.copy(profiles = profiles.state))
    retry()
    return true
  }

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
    updateLogin(login.bindServer(server))
  }

  fun resumeSignIn(): CharArray? {
    if (!login.busy) {
      val completed = R.string.registration_done == login.status
      if (login.challenge || 0L != login.resendAtMs || completed) {
        updateLogin(login.copy(pending = null, resendAtMs = 0L, status = 0))
      }
    }
    return handoff.take(login)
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

  fun editEmail(value: String) {
    val next = login.edit(value)
    if (next.challenge != login.challenge || next.resendAtMs != login.resendAtMs || next.status != login.status) {
      updateLogin(next)
    } else {
      login = next
    }
  }

  fun dismissLoginError(status: Int) {
    if (!login.busy && 0 != status && status == login.status) {
      updateLogin(login.copy(status = 0))
    }
  }

  fun resetChallenge() {
    if (!login.busy) {
      updateLogin(login.copy(pending = null, resendAtMs = 0L, status = 0))
    }
  }

  private fun error(code: Int): Int = when (code) {
    RippleClient.INVALID_CODE   -> R.string.login_invalid_code
    RippleClient.RATE_LIMITED   -> R.string.login_throttled
    RippleClient.TIMEOUT        -> R.string.server_timeout
    RippleClient.TLS_ERROR      -> R.string.server_tls_error
    RippleClient.PROTOCOL_ERROR -> R.string.server_protocol_error
    RippleClient.UNSUPPORTED    -> R.string.login_unsupported
    RippleClient.UNAVAILABLE    -> R.string.service_unavailable
    RippleClient.INVALID        -> R.string.message_invalid
    else                      -> R.string.server_network_error
  }

  private fun RippleClient.connect(endpoint: Endpoint): Int = open(endpoint.ip, endpoint.port, endpoint.ca, endpoint.device)

  fun requestCode() {
    if (signedIn || login.busy || 0L < login.remainingMs(SystemClock.elapsedRealtime())) {
      return
    }
    if (!RippleClient.validEmail(login.address)) {
      return updateLogin(login.copy(status = R.string.login_invalid_email))
    }
    authenticate(null)
  }

  fun signIn(password: CharSequence) {
    if (signedIn || login.busy) {
      return
    }
    if (!RippleClient.validEmail(login.address)) {
      return updateLogin(login.copy(status = R.string.login_invalid_email))
    }
    if (!validPassword(password)) {
      return updateLogin(login.copy(status = R.string.register_rules))
    }
    authenticate(null, CharArray(password.length) { password[it] })
  }

  fun register(code: String, password: CharSequence, confirmation: CharSequence) {
    if (signedIn || login.busy) {
      return
    }
    val error = when {
      !login.challenge || 6 != code.length || code.any { it !in '0'..'9' } -> R.string.login_invalid_code
      !validPassword(password)                                             -> R.string.register_rules
      !password.contentEquals(confirmation)                                -> R.string.register_mismatch
      else                                                                 -> 0
    }
    if (0 != error) {
      return updateLogin(login.copy(status = error))
    }
    authenticate(code, CharArray(password.length) { password[it] })
  }

  private fun RippleClient.authenticate(endpoint: Endpoint, attempt: LoginState, code: String?, password: CharArray?): Int {
    if (null != password) {
      val bytes = password.concatToString().encodeToByteArray()
      try {
        if (null == code) {
          val opened = connect(endpoint)
          return if (RippleClient.OK == opened) { passwordLogin(attempt.address, bytes) } else { opened }
        }
        val challenge = checkNotNull(attempt.pending)
        return challenge.operation.run({ connect(endpoint) }) { register(attempt.address, code, challenge.id, it, bytes) }
      } finally {
        bytes.fill(0)
      }
    }
    if (!attempt.challenge) {
      val opened = connect(endpoint)
      if (RippleClient.OK != opened) {
        return opened
      }
    }
    return EmailOperation().run({ connect(endpoint) }) { requestCode(attempt.address, it) }
  }

  private fun authenticate(code: String?, password: CharArray? = null) {
    if (signedIn || login.busy) {
      password?.fill('\u0000')
      return
    }
    val endpoint = servers.endpoint()
    if (null == endpoint) {
      password?.fill('\u0000')
      return updateLogin(login.copy(status = R.string.login_setup))
    }
    val attempt = login
    val requesting = null == code && null == password
    val registering = null != password && null != code
    val link = client
    updateLogin(login.copy(busy = true, status = 0))
    work = scope.launch {
      try {
        val result = withContext(Dispatchers.IO) { link.authenticate(endpoint, attempt, code, password) }
        val resendAt = if (requesting) { SystemClock.elapsedRealtime() + link.resendAfterMs } else { attempt.resendAtMs }
        if (RippleClient.OK != result) {
          val interrupted = EmailOperation.transportFailure(result)
          val challenge = when {
            RippleClient.INVALID_CODE == result                -> attempt.pending?.let { LoginChallenge(it.id) }
            RippleClient.RATE_LIMITED == result || interrupted -> attempt.pending
            else                                             -> null
          }
          val status = when {
            RippleClient.REJECTED == result && null != password -> R.string.login_credentials
            RippleClient.INVALID == result && registering       -> R.string.register_conflict
            RippleClient.INVALID != result                      -> error(result)
            null != code                                      -> R.string.login_invalid_code
            else                                              -> R.string.login_unsupported
          }
          updateLogin(attempt.copy(pending = challenge, resendAtMs = resendAt, status = status))
        } else if (requesting) {
          updateLogin(attempt.copy(pending = LoginChallenge(link.challengeId), resendAtMs = resendAt, status = 0))
        } else if (registering) {
          handoff.set(attempt, checkNotNull(password))
          updateLogin(attempt.copy(pending = null, resendAtMs = 0L, status = R.string.registration_done))
        } else {
          val id = link.userId
          check(10000 <= id)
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
        updateLogin(login.copy(busy = false, pending = null, status = R.string.account_storage))
      } finally {
        password?.fill('\u0000')
      }
    }
  }

  private suspend fun save(link: RippleClient, id: Int, endpoint: Endpoint, credentials: Credentials? = null) {
    check(id == link.userId)
    val envelope = withContext(Dispatchers.IO) {
      vault.seal(id, endpoint, link.accessToken, link.refreshToken, credentials?.historyKey)
    }
    // Publish on the same dispatcher as logout so a cancelled attempt cannot restore a cleared account.
    vault.save(id, envelope)
  }

  fun selectDirect(peer: Int) {
    if (peer == direct.peer) {
      return
    }
    // A pending upload retains its own recipient. Never carry an unsent preview into another chat.
    if (state.preparing || null != state.attachment) {
      preparation?.cancel()
      preparation = null
      validation = 0
      state = state.copy(preparing = false, attachment = null, status = 0)
    }
    clearDownloads()
    direct.select(peer, history[peer]?.message ?: 0L)
  }

  fun prepareAttachment(sendWhenReady: Boolean = false, load: () -> ChatAttachment) {
    val peer = direct.peer
    if (!signedIn || null != pending || state.preparing || direct.sending || null == contacts.friend(peer)) {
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
      if (peer != direct.peer) {
        return@launch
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
    val peer = direct.peer
    val messages = if (0 == peer) { state.messages } else { direct.messages }
    if (!signedIn || !state.online || !message.sameAttachment(messages.message(message.id))) {
      return null
    }
    val request = Download(peer, message)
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
    val peer = direct.peer
    if (null == media || null == contacts.friend(peer) || direct.sending) {
      return
    }
    validation = 0
    pending = Pending(peer, media)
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
    history.open(id, endpoint, credentials.historyKey)
    return credentials
  }

  private suspend fun recover(link: RippleClient, restored: Credentials?): Int {
    val endpoint = checkNotNull(servers.endpoint())
    val id = state.userId
    val credentials = restored ?: withContext(Dispatchers.IO) { vault.load(id, endpoint) }
    val opened = withContext(Dispatchers.IO) { link.connect(endpoint) }
    if (RippleClient.OK != opened) {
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
      if (RippleClient.OK == result) {
        if (id != link.userId) {
          return RippleClient.PROTOCOL_ERROR
        }
        if (SessionController.REFRESH == action) {
          save(link, id, endpoint, credentials)
        }
      }
      val outcome = when (result) {
        RippleClient.OK       -> SessionController.ACCEPTED
        RippleClient.REJECTED -> SessionController.CREDENTIAL_REJECTED
        else                -> SessionController.TEMPORARY_FAILURE
      }
      action = controller.onReply(attempt, outcome)
      if (SessionController.CLEAR_SESSION == action) {
        signOut(false)
        return RippleClient.REJECTED
      }
      if (SessionController.RETRY_LATER == action) {
        return result
      }
    }
    return if (SessionController.SYNCHRONIZE == action) {
      RippleClient.OK
    } else {
      RippleClient.PROTOCOL_ERROR
    }
  }

  private fun terminalActionError(result: Int) = when (result) {
    RippleClient.INVALID, RippleClient.UNSUPPORTED, RippleClient.NOT_FOUND, RippleClient.PERMISSION_DENIED -> true
    else                                                                                         -> false
  }

  // Only this loop touches the authenticated link. Reuse the message UUID if the reply was lost.
  private suspend fun exchange(link: RippleClient, catchUp: Boolean): Int {
    val message = pending
    if (null != message) {
      val media = message.media
      val result = withContext(Dispatchers.IO) {
        link.sendMedia(message.peer, message.id, media.data, media.mimeType, media.width, media.height, media.durationMs)
      }
      if (RippleClient.OK != result && RippleClient.UNAVAILABLE != result && !terminalActionError(result)) {
        return result
      }
      pending = null
      if (RippleClient.OK == result && message.peer == direct.peer) {
        direct.latest()
      }
      validation = when {
        RippleClient.OK == result                       -> 0
        RippleClient.INVALID == result -> R.string.media_invalid
        else                                          -> error(result)
      }
      if (message.peer != direct.peer) {
        validation = 0
      }
      val retained = media?.takeIf { RippleClient.OK != result && message.peer == direct.peer }
      publish(state.copy(sending = false, attachment = retained, status = validation))
    }
    // Give new messages a turn between downloads, even with an entire screen of images to fetch.
    val request = downloads.firstOrNull()
    if (null != request && !catchUp && null == message) {
      val (data, status) = withContext(Dispatchers.IO) { link.download(request.peer, request.message) to link.downloadStatus }
      if (RippleClient.OK != status && RippleClient.UNAVAILABLE != status && !terminalActionError(status)) {
        return status
      }
      downloads.remove(request)
      request.result.complete(data)
    }
    val groupWork = groups.hasWork || contacts.hasWork || direct.hasWork || profiles.hasWork
    val result = withContext(Dispatchers.IO) {
      if (catchUp || null != message || null != request || groupWork) {
        link.poll(0)
      } else {
        link.awaitUpdates(0, groups.timeoutMs)
      }
    }
    if (RippleClient.OK == result) {
      publish(state.copy(online = true, status = validation))
      val groupChanged = link.takeGroupChange()
      val groupResult = groups.synchronize(state.userId, catchUp || groupChanged) { call ->
        withContext(Dispatchers.IO) { link.group(call.method, call.id, call.operation, call.text, call.cursor, call.description, call.avatar, call.around, call.after) }
      }
      if (RippleClient.OK != groupResult) {
        return groupResult
      }
      val refresh = link.takeInboxChange() || catchUp
      val status = contacts.synchronize(link, refresh)
      if (RippleClient.OK != status) {
        return status
      }
      if (contacts.loaded && groups.loaded) {
        history.retain { if (0 < it) { null != contacts.friend(it) } else { -it in groups.threads } }
        thumbnails.snapshot().keys.filter { null == contacts.friend(it.first) }.forEach { thumbnails.remove(it) }
      }
      val synced = direct.synchronize(refresh || null != message) { call ->
        withContext(Dispatchers.IO) {
          link.direct(call.method, call.peer, call.operation, call.text, call.cursor, call.ids, call.everyone, call.around, call.after)
        }
      }
      if (RippleClient.OK != synced) {
        return synced
      }
      val saved = profiles.synchronize(link, state.userId, refresh)
      if (profiles.state != state.profiles) {
        publish(state.copy(profiles = profiles.state))
      }
      return saved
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
        var storageError = R.string.account_storage
        val result = try {
          val credentials = if (restored) { null } else { restoreHistory() }
          restored = true
          if (!connected) {
            val recovery = recover(link, credentials)
            currentCoroutineContext().ensureActive()
            connected = RippleClient.OK == recovery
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
        if (RippleClient.OK != result) {
          connected = false
          if (RippleClient.REJECTED == result) {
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
    controller.onLogout()
    vault.clear()
    servers.activatePending()
    release(explicit && state.online, eraseHistory = true)
    client = RippleClient()
    controller = SessionController(SessionController.NO_ACCOUNT)
    login = LoginState(status = if (explicit) { 0 } else { R.string.login_expired })
    state = ChatState(0)
    selectedGroup = null
    pending = null
    validation = 0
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
    groups.close()
    groups = GroupSync(::retry) { view?.render(state) }
    contacts = newContacts()
    direct = DirectSync(::retry) { view?.render(state) }
    profiles = ProfileSync()
    pending = null
    val old = client
    val job = work
    work = null
    job?.cancel()
    thumbnails.evictAll()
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
    handoff.clear()
    stop()
    release(false)
    scope.cancel()
  }
}
