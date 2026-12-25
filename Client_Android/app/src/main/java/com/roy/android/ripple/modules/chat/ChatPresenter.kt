package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.DemoClient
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

internal typealias ChatMessage = DemoClient.Message

internal data class ChatState(
  val userId: Int,
  val messages: List<ChatMessage> = emptyList(),
  val sequence: Long = 0,
  val unread: Int = 0,
  val messageEvents: Boolean? = null,
  val profiles: Profiles = Profiles(),
  val online: Boolean = false,
  val sending: Boolean = false,
  val preparing: Boolean = false,
  val attachment: ChatAttachment? = null,
  val status: Int = 0
) {
  // A legacy server never returns receipts. Do not display a permanently increasing badge.
  val visibleUnread get() = if (messageEvents ?: true) { unread } else { 0 }
}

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

  private class Pending(val peer: Int, val text: String, val media: ChatAttachment?, val id: ByteArray = newOperationId())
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
  private var client = DemoClient()
  private var controller = SessionController(
    if (0 == state.userId) { SessionController.NO_ACCOUNT } else { SessionController.SAVED_ACCOUNT }
  )
  private var work: Job? = null
  private var pending: Pending? = null
  private var preparation: Job? = null
  private val downloads = ArrayDeque<Download>()
  private val actions = MessageActions()
  private var profiles = ProfileSync()
  var groups = GroupSync(::retry) { view?.render(state) }
    private set
  var direct = DirectSync(::retry) { view?.render(state) }
    private set
  var contacts = newContacts()
    private set
  private fun newContacts() = ContactSync(::retry, vault::seenRequests, vault::markRequests) { view?.render(state) }

  private var pendingDeletes = emptyList<PendingDelete>()
  private var historyRevision = 0L
  private val deleteJobs = mutableSetOf<Job>()
  private var validation = 0
  var draft = ""
  var selectedGroup: ChatTarget.Group? = null
  val signedIn get() = SessionController.DIALOGS == controller.currentScreen()
  val userId get() = state.userId
  fun activeAddress() = servers.endpoint()?.let { "${it.ip}:${it.port}" }
  fun profile(id: Int) = state.profiles.entries[id]

  fun refreshProfile(id: Int) {
    if (signedIn && null != demoPeer(userId)) {
      profiles.request(id)
      retry()
    }
  }

  fun updateProfile(id: Int, nickname: String? = null, avatar: ByteArray? = null): Boolean {
    if (!signedIn || userId != id || null == demoPeer(userId) || !state.online || !(state.profiles.available ?: false) || !profiles.save(nickname, avatar)) {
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
    if (null == login.selected && !login.busy) {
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

  fun select(account: DemoAccount?) {
    if (signedIn) {
      return
    }
    val next = login.select(account)
    if (next !== login) {
      if ((null == account) != (null == login.selected)) {
        servers.selectHostedServer(demo = null != account)
      }
      val address = servers.endpoint()?.let { "${it.ip}:${it.port}" }
      updateLogin(next.bindServer(address))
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

  fun dismissLoginError(status: Int) {
    if (!login.busy && 0 != status && status == login.status) {
      updateLogin(login.copy(status = 0))
    }
  }

  fun returnToAccounts() {
    updateLogin(login.cancelEntry())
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
    if (null != login.selected && login.challenge && 6 == code.length && code.all { it in '0'..'9' }) {
      authenticate(code)
    } else {
      updateLogin(login.copy(status = R.string.login_invalid_code))
    }
  }

  fun signIn(password: CharSequence) {
    if (signedIn || login.busy || null != login.selected) {
      return
    }
    if (!DemoClient.validEmail(login.address)) {
      return updateLogin(login.copy(status = R.string.login_invalid_email))
    }
    if (!validPassword(password)) {
      return updateLogin(login.copy(status = R.string.register_rules))
    }
    authenticate(null, CharArray(password.length) { password[it] })
  }

  fun register(code: String, password: CharSequence, confirmation: CharSequence) {
    if (signedIn || login.busy || null != login.selected) {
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

  private fun DemoClient.authenticate(endpoint: Endpoint, attempt: LoginState, code: String?, password: CharArray?): Int {
    val account = attempt.selected
    if (null != account && null != code) {
      return login(code)
    }
    if (null != password) {
      val bytes = password.concatToString().encodeToByteArray()
      try {
        if (null == code) {
          val opened = connect(endpoint)
          return if (DemoClient.OK == opened) { passwordLogin(attempt.address, bytes) } else { opened }
        }
        val challenge = checkNotNull(attempt.pending)
        return challenge.operation.run({ connect(endpoint) }) { register(attempt.address, code, challenge.id, it, bytes) }
      } finally {
        bytes.fill(0)
      }
    }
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
        if (DemoClient.OK != result) {
          val interrupted = null == attempt.selected && EmailOperation.transportFailure(result)
          val challenge = when {
            DemoClient.INVALID_CODE == result                -> attempt.pending?.let { LoginChallenge(it.id) }
            DemoClient.RATE_LIMITED == result || interrupted -> attempt.pending
            else                                             -> null
          }
          val status = when {
            DemoClient.REJECTED == result && null != password -> R.string.login_credentials
            DemoClient.INVALID == result && registering       -> R.string.register_conflict
            DemoClient.INVALID != result                      -> error(result)
            null != code                                      -> R.string.login_invalid_code
            null != attempt.selected                          -> R.string.login_demo_unavailable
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
      } finally {
        password?.fill('\u0000')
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
    direct.select(peer)
  }

  fun prepareAttachment(sendWhenReady: Boolean = false, load: () -> ChatAttachment) {
    val peer = direct.peer
    if (!signedIn || null != pending || state.preparing || direct.sending || (null == demoPeer(userId) && null == contacts.friend(peer))) {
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

  fun reportVisible(source: ChatActivity, ids: Collection<Long>) {
    if (view === source && signedIn && actions.queueRead(state, ids) && state.online && (state.messageEvents ?: false)) {
      retry()
    }
  }

  fun delete(source: ChatActivity, id: Long, forEveryone: Boolean) {
    if (view !== source || !signedIn) {
      return
    }
    if (!(state.messageEvents ?: true)) {
      validation = R.string.chat_server_update
      publish(state.copy(status = validation))
      return
    }
    if (actions.queueDelete(state, id, forEveryone)) {
      validation = 0
      // The history worker is independent of a slow TLS connect or media transfer.
      val job = scope.launch {
        try {
          val saved = history.enqueueDelete(id, forEveryone)
          showHistory(saved)
          retry()
        } catch (x: Throwable) {
          currentCoroutineContext().ensureActive()
          validation = R.string.chat_storage_error
          publish(state.copy(status = validation))
        } finally {
          if (deleteJobs.remove(currentCoroutineContext().job)) {
            actions.finishDelete(id)
          }
        }
      }
      deleteJobs.add(job)
    }
  }

  fun send() {
    if (!state.online || null != pending || state.preparing) {
      return
    }
    val media = state.attachment
    val peer = direct.peer
    if (null == demoPeer(userId) && (null == media || null == contacts.friend(peer) || direct.sending)) {
      return
    }
    val text = if (null == media) { MessageText.normalize(draft) } else { "" }
    if (null == media && !MessageText.valid(text)) {
      validation = R.string.demo_invalid_message
      publish(state.copy(status = validation))
      return
    }
    validation = 0
    pending = Pending(peer, text, media)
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

  private fun showHistory(saved: HistorySnapshot, next: ChatState = state) {
    // Queueing a deletion and committing a poll can finish on different main-loop turns.
    if (historyRevision > saved.revision) {
      publish(next)
      return
    }
    historyRevision = saved.revision
    val messages = saved.messages
    pendingDeletes = saved.pendingDeletes
    actions.reconcile(messages)
    downloads.removeAll { request ->
      val deleted = null == messages.message(request.message.id)
      if (deleted) {
        request.result.complete(null)
      }
      deleted
    }
    publish(next.copy(messages = messages, sequence = saved.sequence, unread = messages.unreadCount(next.userId)))
  }

  private suspend fun restoreHistory(): Credentials {
    val endpoint = checkNotNull(servers.endpoint())
    val id = state.userId
    val credentials = withContext(Dispatchers.IO) { vault.load(id, endpoint) }
    credentials.upgrade?.let { vault.save(id, it) }
    if (null != demoPeer(id)) {
      val saved = history.restore(id, endpoint, credentials.historyKey)
      clearDownloads()
      showHistory(saved)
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

  private fun terminalActionError(result: Int) = when (result) {
    DemoClient.INVALID, DemoClient.UNSUPPORTED, DemoClient.NOT_FOUND, DemoClient.PERMISSION_DENIED -> true
    else                                                                                         -> false
  }

  private suspend fun performAction(link: DemoClient, deletion: PendingDelete?): Int {
    if (null != deletion) {
      val result = withContext(Dispatchers.IO) {
        link.deleteMessages(deletion.operation, longArrayOf(deletion.id), deletion.forEveryone)
      }
      if (!terminalActionError(result)) {
        return result
      }
      validation = if (DemoClient.UNSUPPORTED == result) { R.string.chat_server_update } else { R.string.chat_delete_failed }
      val saved = history.cancelDelete(deletion.id)
      showHistory(saved, state.copy(status = validation))
    } else {
      val ids = actions.readBatch()
      val result = withContext(Dispatchers.IO) { link.reportRead(ids) }
      // An unsent message invalidates the whole batch. Poll and remove just the deleted IDs.
      if (DemoClient.NOT_FOUND == result) {
        actions.missingRead(ids)
        return DemoClient.OK
      }
      if (DemoClient.OK != result && !terminalActionError(result)) {
        return result
      }
      actions.finishReads(ids)
    }
    return DemoClient.OK
  }

  // Only this loop touches the authenticated link. Reuse the message UUID if the reply was lost.
  private suspend fun exchange(link: DemoClient, catchUp: Boolean): Int {
    val (events, more) = withContext(Dispatchers.IO) { link.supportsMessageEvents() to link.hasMore() }
    val deletion = pendingDeletes.firstOrNull()
    val act = !catchUp && !more && (null != deletion || (events && actions.hasReads))
    if (act) {
      val result = performAction(link, deletion)
      if (DemoClient.OK != result) {
        return result
      }
    }
    val message = pending
    if (null != message) {
      val media = message.media
      val result = withContext(Dispatchers.IO) {
        if (null == media) {
          link.send(message.id, message.text)
        } else {
          link.sendMedia(message.peer, message.id, media.data, media.mimeType, media.width, media.height, media.durationMs)
        }
      }
      if (DemoClient.OK != result && DemoClient.UNAVAILABLE != result && !terminalActionError(result)) {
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
      if (message.peer != direct.peer) {
        validation = 0
      }
      val retained = media?.takeIf { DemoClient.OK != result && message.peer == direct.peer }
      publish(state.copy(sending = false, attachment = retained, status = validation))
    }
    // Give new messages a turn between downloads, even with an entire screen of images to fetch.
    val request = downloads.firstOrNull()
    if (null != request && !catchUp && !more && !act && null == message) {
      val (data, status) = withContext(Dispatchers.IO) { link.download(request.peer, request.message) to link.downloadStatus }
      if (DemoClient.OK != status && DemoClient.UNAVAILABLE != status && !terminalActionError(status)) {
        return status
      }
      downloads.remove(request)
      request.result.complete(data)
    }
    val after = state.sequence
    val groupWork = groups.hasWork || contacts.hasWork || direct.hasWork
    val timeoutMs = groups.timeoutMs
    val (result, batch) = withContext(Dispatchers.IO) {
      val status = if (catchUp || more || act || null != message || null != request || groupWork) {
        link.poll(after)
      } else {
        link.awaitUpdates(after, timeoutMs)
      }
      status to if (DemoClient.OK == status) { link.updates } else { emptyArray<DemoClient.Update>() }
    }
    if (DemoClient.OK == result) {
      if (batch.isEmpty()) {
        publish(state.copy(online = true, messageEvents = events, status = validation))
      } else {
        if (null == demoPeer(state.userId)) {
          return DemoClient.PROTOCOL_ERROR
        }
        // A failed transaction must leave both the visible list and the next poll cursor untouched.
        val saved = history.append(after, batch)
        showHistory(saved, state.copy(online = true, messageEvents = events, status = validation))
      }
      val groupChanged = link.takeGroupChange()
      val groupResult = groups.synchronize(state.userId, catchUp || groupChanged) { call ->
        withContext(Dispatchers.IO) { link.group(call.method, call.id, call.operation, call.text, call.cursor, call.description, call.avatar) }
      }
      if (DemoClient.OK != groupResult) {
        return groupResult
      }
      if (null == demoPeer(state.userId)) {
        val refresh = catchUp || link.takeInboxChange()
        val status = contacts.synchronize(link, refresh)
        if (DemoClient.OK != status) {
          return status
        }
        return direct.synchronize(refresh || null != message) { call ->
          withContext(Dispatchers.IO) { link.direct(call.method, call.peer, call.operation, call.text, call.cursor, call.ids, call.everyone) }
        }
      }
      val status = profiles.synchronize(link, state.userId, catchUp)
      if (profiles.state != state.profiles) {
        publish(state.copy(profiles = profiles.state))
      }
      return status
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
    deleteJobs.toList().forEach { it.cancel() }
    deleteJobs.clear()
    actions.clear()
    groups.close()
    groups = GroupSync(::retry) { view?.render(state) }
    contacts = newContacts()
    direct = DirectSync(::retry) { view?.render(state) }
    profiles = ProfileSync()
    pendingDeletes = emptyList()
    historyRevision = 0L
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
    handoff.clear()
    stop()
    release(false)
    scope.cancel()
  }
}
