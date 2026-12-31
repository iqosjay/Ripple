package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.DirectReply
import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.core.RippleClient.ChatAction
import com.roy.android.ripple.core.SessionController
import com.roy.android.ripple.core.sqlite.SQLiteException
import com.roy.android.ripple.modules.auth.LoginPresenter
import com.roy.android.ripple.modules.call.CallController
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.Outbox
import com.roy.android.ripple.modules.chat.message.Outgoing
import com.roy.android.ripple.modules.chat.message.message
import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.connection.ServerStore
import com.roy.android.ripple.modules.connection.connect
import com.roy.android.ripple.modules.connection.rpcError
import com.roy.android.ripple.modules.contacts.ContactSync
import com.roy.android.ripple.modules.notifications.NotificationState
import com.roy.android.ripple.modules.security.DeviceAuthorizationActivity
import com.roy.android.ripple.modules.security.SecuritySync
import com.roy.android.ripple.modules.group.GroupSync
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.media.MediaTooLarge
import com.roy.android.ripple.modules.profile.ProfileSync
import com.roy.android.ripple.modules.profile.Profiles
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.session.Credentials
import com.roy.android.ripple.modules.session.SessionVault
import com.roy.android.ripple.modules.storage.ChatHistory
import com.roy.android.ripple.modules.storage.HomeSnapshot
import com.roy.android.ripple.modules.storage.MessageCache
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

internal data class ChatState(
  val userId: Int,
  val messages: List<ChatMessage> = emptyList(),
  val unread: Int = 0,
  val profiles: Profiles = Profiles(),
  val homeReady: Boolean = false,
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
) : LoginPresenter.Session, AutoCloseable {
  interface View {
    fun render(state: ChatState)
    fun chatAction(peer: Int, kind: Int) {}
  }

  private class Download(val peer: Int, val message: ChatMessage, var prefetch: Boolean) {
    val result = CompletableDeferred<ByteArray?>()
    var consumers = 0
  }

  private val scope = MainScope()
  private val wake = Channel<Unit>(Channel.CONFLATED)
  private var view: View? = null
  private var companionList: View? = null
  private val actions = ChatActions()
  private var actionExpiry: Job? = null

  // A tablet list observes updates without selecting a second active conversation.
  private fun renderViews(next: ChatState) {
    view?.render(next)
    companionList?.takeUnless { it === view }?.render(next)
  }

  fun observeList(list: View, visible: Boolean) {
    if (visible) {
      companionList = list
      list.render(state)
    } else if (companionList === list) {
      companionList = null
    }
  }
  interface Background : CallController.Notifications {
    fun synced(chat: ChatPresenter, foreground: Boolean)
    fun signedOut()
  }

  var onSecurityRequest: ((String) -> Unit)? = null
  private var background: Background? = null
  fun background(listener: Background?) {
    if (background !== listener) {
      background = listener
      calls.background(listener)
      if (signedIn && null != listener) {
        // The permission prompt can outlive the first sync. Seed the service now so
        // the first push after Home is a change, not the initial history snapshot.
        if (contacts.loaded && direct.loaded && groups.listReady) {
          listener.synced(this, foreground = true)
        }
        if (null == work) {
          synchronize()
        }
      }
      retry()
    }
  }

  // onStop can be delayed by the launcher's exit animation. Match visible-message
  // tracking so messages arriving after onPause are neither read nor silenced.
  var resumed = false
    set(value) {
      if (!field && value && signedIn) {
        verifyProfiles = true
        retry()
      }
      field = value
      if (!value) {
        stopChatAction(room)
      }
      showChatAction()
    }
  private var verifyProfiles = false
  private var refreshLists = false
  private var switchRoot: (() -> Unit)? = null
  val auth = LoginPresenter(servers::endpoint, this, vault.login)
  private var state = ChatState(vault.account)
  private var client = RippleClient()
  private var controller = SessionController(
    if (0 == state.userId) { SessionController.NO_ACCOUNT } else { SessionController.SAVED_ACCOUNT }
  )
  private var work: Job? = null
  val outbox = Outbox()
  private var delivery = DeliverySync(history, outbox)
  private var pending: Outgoing? = null
  private val preparations = mutableMapOf<Int, Job>()
  private val downloads = ArrayDeque<Download>()
  val cache = MessageCache(history)
  var security = newSecurity()
    private set
  val securityNotices get() = security.notices()
  val offerHistorySync get() = security.offer

  fun dismissHistoryOffer() {
    vault.syncDismissed = true
    renderViews(state)
  }

  fun securityDetail(id: String) = if (signedIn) { DeviceAuthorizationActivity(this, id) } else { null }

  private fun newSecurity() = SecuritySync(vault, ::retry) { renderViews(state) }
  private var profiles = newProfiles()
  var notifications = NotificationState(vault.seenNotices(), vault::markNotices)
    private set
  var groups = newGroups()
    private set
  var direct = newDirect()
    private set
  var contacts = newContacts()
    private set
  val calls = CallController(scope, ::retry, { id -> contacts.friend(id)?.nickname }, { id -> profile(id)?.photo })

  private fun newDirect() = DirectSync(::retry, deleted = ::forgetMessage, outbox = outbox, drafts = history.drafts, onMedia = { peer, row, media ->
    history.saveAttachment(peer, row, media.data)
  }) { renderViews(state) }

  private fun newProfiles() = ProfileSync(history, ::invalidateProfiles, ::profilesChanged) { id -> id == state.userId || null != contacts.friend(id) }

  private fun profilesChanged(revisions: Map<Int, Long>) {
    if (contacts.outdated(revisions) || groups.threads.values.any { room ->
        room.memberProfiles.any { (id, profile) -> (revisions[id] ?: 0L) > profile.revision }
      }) {
      refreshLists = true
    }
  }

  private fun invalidateProfiles(id: Int?) {
    refreshLists = true
    savedHome = null
    contacts.invalidateProfiles(id)
    groups.invalidateProfiles(id)
    history.invalidateProfiles(id)
    state = state.copy(profiles = profiles.state)
    renderViews(state)
  }

  private fun newContacts() = ContactSync(::retry, notifications::friendDecision) { renderViews(state) }

  private fun newGroups() = GroupSync(::retry, history = history, outbox = outbox, decision = notifications::groupDecision) { renderViews(state) }

  private var validation = 0
  private var savedHome: HomeSnapshot? = null
  var selectedGroup: ChatTarget.Group? = null
  override val signedIn get() = SessionController.DIALOGS == controller.currentScreen()
  val userId get() = state.userId
  fun activeAddress() = servers.endpoint()?.let { "${it.ip}:${it.port}" }
  val accountEmail get() = profiles.accountEmail
  val profileSession: Any get() = profiles

  fun profile(id: Int) = state.profiles.entries[id]

  fun previewProfile(profile: RippleClient.Profile) {
    if (signedIn && (contacts.contacts.any { it.profile === profile } || contacts.found?.data === profile ||
        groups.threads.values.any { it.memberProfiles[profile.id] === profile }) && profiles.preview(profile)) {
      retry()
    }
  }

  fun refreshProfile(id: Int) {
    if (signedIn) {
      profiles.request(id)
      retry()
    }
  }

  fun showProfile(id: Int) {
    profiles.visible = id
    refreshProfile(id)
  }

  fun hideProfile(id: Int) {
    if (id == profiles.visible) {
      profiles.visible = null
    }
  }

  fun updateProfile(id: Int, nickname: String? = null, avatar: ByteArray? = null, bio: String? = null, gender: String? = null): Boolean {
    if (!signedIn || userId != id || !state.online || !(state.profiles.available ?: false) || !profiles.save(nickname, avatar, bio, gender)) {
      return false
    }
    publish(state.copy(profiles = profiles.state))
    retry()
    return true
  }

  init {
    history.drafts.dialogs.changed = {
      retry()
      renderViews(state)
    }
    history.drafts.dialogs.failed = {
      validation = R.string.dialog_sync_failed
      publish(state.copy(status = validation))
    }
    history.drafts.onError = {
      validation = R.string.chat_draft_error
      publish(state.copy(status = validation))
    }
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
    showChatAction()
  }

  fun detach(view: View) {
    if (this.view === view) {
      stopChatAction(room)
      actionExpiry?.cancel()
      actionExpiry = null
      this.view = null
    }
  }

  fun chatAction(peer: Int, kind: Int) {
    if (ChatAction.IDLE == kind) {
      stopChatAction(peer)
    } else if (resumed && state.online && room == peer && peer != userId && accessible(peer) &&
      actions.change(peer, kind, SystemClock.elapsedRealtime())) {
      retry()
    }
  }

  private fun stopChatAction(peer: Int) {
    if (actions.stop(peer)) {
      retry()
    }
  }

  private fun showChatAction() {
    actionExpiry?.cancel()
    actionExpiry = null
    val target = view ?: return
    val peer = room
    if (0 >= peer) {
      return
    }
    val now = SystemClock.elapsedRealtime()
    val active = if (resumed && state.online && accessible(peer)) { actions.current(peer, now) } else { null }
    target.chatAction(peer, active?.kind ?: ChatAction.IDLE)
    if (null != active) {
      actionExpiry = scope.launch {
        delay((active.until - now).milliseconds)
        view?.chatAction(peer, ChatAction.IDLE)
      }
    }
  }

  override fun launchLogin(action: suspend (RippleClient) -> Unit) {
    val link = client
    work = scope.launch { action(link) }
  }

  override suspend fun onSignedIn(link: RippleClient, endpoint: Endpoint) {
    val id = link.userId
    check(10000 <= id)
    save(link, id, endpoint)
    controller.close()
    controller = SessionController(SessionController.AUTHENTICATED)
    profiles.bind(id, endpoint)
    state = ChatState(id, online = true)
    auth.reset()
    switchRoot?.invoke()
    synchronize()
  }

  private suspend fun save(link: RippleClient, id: Int, endpoint: Endpoint, credentials: Credentials? = null) {
    check(id == link.userId)
    val envelope = withContext(Dispatchers.IO) {
      val access = link.accessToken
      val refresh = link.refreshToken
      val deviceSecret = link.deviceSecret
      try {
        check(null == credentials || credentials.deviceSecret.contentEquals(deviceSecret))
        vault.seal(id, endpoint, access, refresh, deviceSecret, credentials?.historyKey)
      } finally {
        access.fill(0)
        refresh.fill(0)
        deviceSecret.fill(0)
      }
    }
    // Publish on the same dispatcher as logout so a cancelled attempt cannot restore a cleared account.
    vault.save(id, envelope)
  }

  private var room = 0
  private var localRead: Job? = null
  private var refreshHistory = HistoryRefresh(history)

  private fun accessible(key: Int) = if (0 < key) {
    null != contacts.friend(key)
  } else {
    0 > key && -key in groups.threads
  }

  private fun busy(key: Int) = if (0 < key) { direct.sending } else { groups.sending(-key) }

  fun selectRoom(key: Int, anchor: Long = 0L, jump: Boolean = false) {
    if (key != room || jump) {
      stopChatAction(room)
    }
    if (jump && room == key) {
      direct.select(0)
      room = 0
    }
    groups.select((-key).coerceAtLeast(0), anchor)
    direct.select(key.coerceAtLeast(0), anchor)
    if (room == key) {
      return
    }
    localRead?.cancel()
    clearDownloads()
    room = key
    if (0 != key && accessible(key)) {
      localRead = scope.launch {
        val page = history.window(key, anchor) ?: return@launch
        if (key == room && accessible(key)) {
          if (0 < key) {
            direct.showCached(key, page)
          } else {
            groups.showCached(-key, anchor, page)
          }
        }
      }
    }
    validation = 0
    state = state.copy(preparing = key in preparations, attachment = null, status = if (state.online) { 0 } else { state.status })
    restoreAttachment(key)
  }

  private fun restoreAttachment(peer: Int) {
    if (0 != peer && null == state.attachment && peer !in preparations && null != history.drafts.mime(peer)) {
      prepare(peer, restoring = true) { history.drafts.attachment(peer) }
    }
  }

  fun prepareAttachment(sendWhenReady: Boolean = false, load: () -> ChatAttachment) {
    val peer = room
    if (!signedIn || null != pending || state.preparing || busy(peer) || !accessible(peer)) {
      return
    }
    stopChatAction(peer)
    prepare(peer, sendWhenReady = sendWhenReady) { withContext(Dispatchers.IO) { load() } }
  }

  private fun prepare(peer: Int, restoring: Boolean = false, sendWhenReady: Boolean = false, load: suspend () -> ChatAttachment) {
    validation = 0
    // Let a picker finish for its original recipient even when Back wins the race with JPEG decoding.
    val job = scope.launch(start = CoroutineStart.LAZY) {
      var error = 0
      val attachment = try {
        load()
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        error = when {
          restoring          -> R.string.chat_draft_error
          x is MediaTooLarge -> R.string.media_too_large
          else               -> R.string.media_invalid
        }
        null
      }
      currentCoroutineContext().ensureActive()
      preparations.remove(peer)
      if (!restoring && null != attachment) {
        history.drafts.attach(peer, attachment.mimeType, attachment.data)
      }
      if (peer != room) {
        // An inactive conversation may gain its first draft while the home list is already visible.
        if (!restoring) {
          renderViews(state)
        }
        return@launch
      }
      validation = error
      publish(state.copy(preparing = false, attachment = attachment, status = error))
      if (sendWhenReady && null != attachment && state.online) {
        send()
      }
    }
    preparations[peer] = job
    publish(state.copy(preparing = true, attachment = null, status = 0))
    job.start()
  }

  fun clearAttachment() {
    if (null == pending) {
      val peer = room
      preparations.remove(peer)?.cancel()
      history.drafts.removeAttachment(peer)
      validation = 0
      publish(state.copy(preparing = false, attachment = null, status = 0))
    }
  }

  internal fun available(peer: Int, message: ChatMessage): Boolean {
    if (!signedIn || peer != room || !accessible(peer)) {
      return false
    }
    val rows = if (0 > peer) { groups.threads[-peer]?.messages.orEmpty() } else { direct.messages }
    return message.sameAttachment(rows.message(message.id))
  }

  // A tap can promote an existing prefetch. Recycling one holder never cancels a second consumer.
  suspend fun download(message: ChatMessage, prefetch: Boolean = false): ByteArray? {
    val session = direct
    val peer = room
    if (0L > message.id && signedIn && accessible(peer)) {
      return outbox.find(peer, message)?.media?.data
    }
    if (!available(peer, message)) {
      return null
    }
    if (0 != peer) {
      val local = history.attachment(peer, message)
      if (session !== direct || !available(peer, message)) {
        return null
      }
      if (null != local) {
        return local
      }
    }
    if (!state.online) {
      return null
    }
    val request = downloads.firstOrNull { peer == it.peer && message.sameAttachment(it.message) }
      ?: Download(peer, message, prefetch).also { downloads.addLast(it) }
    if (!prefetch) {
      request.prefetch = false
    }
    ++request.consumers
    retry()
    try {
      val data = request.result.await()
      return if (session === direct && available(peer, message)) { data } else { null }
    } finally {
      if (0 == --request.consumers) {
        downloads.remove(request)
      }
    }
  }

  fun send() {
    if (!state.online || null != pending || state.preparing) {
      return
    }
    val media = state.attachment
    val peer = room
    if (null == media || !accessible(peer) || busy(peer)) {
      return
    }
    validation = 0
    pending = outbox.add(peer, userId, media = media)
    history.drafts.removeAttachment(peer)
    publish(state.copy(sending = true, status = 0, attachment = null))
    retry()
  }

  fun retryMessage(room: Int, row: ChatMessage) {
    if (!signedIn || null != pending || !outbox.canRetry(room, row)) {
      retry()
      return
    }
    if (this.room != room || busy(room) || !accessible(room)) {
      return
    }
    val failed = outbox.find(room, row) ?: return
    if (failed.needsAttachment) {
      if (outbox.dismiss(room, row)) {
        validation = R.string.chat_reattach
        publish(state.copy(status = validation))
        retry()
      }
    } else if (null == failed.media) {
      if (0 > room) {
        groups.send(-room, row)
      } else {
        direct.send(room, userId, row)
      }
    } else if (null == state.attachment && !state.preparing) {
      pending = outbox.retry(room, row) ?: return
      publish(state.copy(sending = true, status = 0))
      retry()
    }
  }

  fun retry() {
    client.wake()
    wake.trySend(Unit)
  }

  private fun publish(next: ChatState) {
    if (next != state) {
      state = next
      if (!next.online) {
        actions.clear()
        showChatAction()
      }
      renderViews(next)
    }
  }

  private suspend fun restoreHome(account: Int) {
    val snapshot = history.readHome() ?: return
    val photos = mutableMapOf<Int, android.graphics.Bitmap>()
    val entries = mutableMapOf<Int, UserProfile>()
    snapshot.self?.takeIf { account == it.id }?.let {
      val photo = if (it.hasAvatar()) { history.photo(account, it.idAvatar, 512) } else { null }
      entries[account] = UserProfile(it, photo)
    }
    // Bound startup decoding to a screenful. Other rows use the same encrypted cache on demand.
    val versions = snapshot.photos()
    val recent = snapshot.dialogs.map { it.key to (it.value.last?.time ?: 0L) } +
      snapshot.groups.map { -it.key to (it.value.recent?.time ?: 0L) }
    for ((id, _) in recent.sortedByDescending { it.second }.take(16)) {
      val version = versions[id] ?: continue
      val limit = if (0 < id) { 160 } else { 192 }
      history.photo(id, version, limit)?.let { photos[id] = it }
    }
    for (contact in snapshot.contacts) {
      val photo = photos[contact.id] ?: continue
      entries[contact.id] = UserProfile(contact.profile, photo, thumbnail = true)
    }
    currentCoroutineContext().ensureActive()
    if (account != state.userId || !signedIn) {
      return
    }
    contacts.restore(snapshot)
    groups.restore(snapshot, photos)
    direct.restore(snapshot)
    profiles.restore(entries)
    publish(state.copy(homeReady = true, profiles = profiles.state))
  }

  private fun saveHome() {
    if (contacts.loaded && direct.loaded && groups.listReady) {
      val previous = savedHome
      val self = profile(state.userId)?.data
      if (null != previous && previous.self === self && previous.contacts === contacts.contacts &&
        previous.dialogs === direct.dialogs && previous.groups === groups.threads) {
        return
      }
      val snapshot = HomeSnapshot(self, contacts.contacts, direct.dialogs, groups.threads)
      savedHome = snapshot
      refreshHistory.schedule(snapshot)
      history.saveHome(snapshot)
      if (!state.homeReady) {
        publish(state.copy(homeReady = true))
      }
    }
  }

  private suspend fun initializeLink(link: RippleClient, restored: Boolean, connected: Boolean): Int {
    val endpoint = checkNotNull(servers.endpoint())
    val id = state.userId
    var loaded: Credentials? = null
    try {
      // Keep ownership across the dispatcher hop so cancellation also wipes the JNI input copies.
      withContext(Dispatchers.IO) { loaded = vault.load(id, endpoint) }
      val credentials = checkNotNull(loaded)
      if (!restored) {
        restoreHistory(id, endpoint, credentials)
      }
      if (!connected) {
        val result = recover(link, id, endpoint, credentials)
        if (RippleClient.OK != result) {
          return result
        }
      }
      val configured = withContext(Dispatchers.IO) { link.configureDelivery(history.deliveryDirectory) }
      return if (RippleClient.OK == configured) { readDeliveries(link) } else { configured }
    } finally {
      loaded?.close()
    }
  }

  private suspend fun readDeliveries(link: RippleClient): Int {
    val reply = withContext(Dispatchers.IO) { link.deliveries() }
    if (RippleClient.OK != reply.status) {
      return reply.status
    }
    val changed = delivery.apply(reply, direct, refreshHistory) { removed ->
      savedHome = null
      cache.retain { peer, id -> id !in removed[peer].orEmpty() }
      val stale = downloads.filter { it.message.id in removed[it.peer].orEmpty() }
      downloads.removeAll(stale.toSet())
      stale.forEach { it.result.complete(null) }
    }
    val upload = pending
    if (null != upload && reply.records.any { upload.room == it.peer && upload.operation.contentEquals(it.operation) }) {
      pending = null
      publish(state.copy(sending = false))
    } else if (changed) {
      renderViews(state)
    }
    return RippleClient.OK
  }

  private suspend fun restoreHistory(id: Int, endpoint: Endpoint, credentials: Credentials) {
    history.open(id, endpoint, credentials.historyKey)
    refreshHistory.open()
    history.drafts.open(id, endpoint, credentials.historyKey)
    restoreAttachment(room)
    renderViews(state)
    if (!state.homeReady) {
      restoreHome(id)
    }
  }

  private suspend fun recover(link: RippleClient, id: Int, endpoint: Endpoint, credentials: Credentials): Int {
    val opened = withContext(Dispatchers.IO) { link.connect(endpoint) }
    if (RippleClient.OK != opened) {
      return opened
    }
    var action = controller.onTransportReady()
    while (SessionController.RESUME == action || SessionController.REFRESH == action) {
      val attempt = controller.attempt
      val result = withContext(Dispatchers.IO) {
        val installed = link.setDeviceSecret(credentials.deviceSecret)
        if (RippleClient.OK != installed) {
          installed
        } else if (SessionController.RESUME == action) {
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
        else                  -> SessionController.TEMPORARY_FAILURE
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
      profiles.bind(id, endpoint)
      RippleClient.OK
    } else {
      RippleClient.PROTOCOL_ERROR
    }
  }

  private fun terminalActionError(result: Int) = when (result) {
    RippleClient.INVALID, RippleClient.UNSUPPORTED, RippleClient.NOT_FOUND, RippleClient.PERMISSION_DENIED -> true
    else                                                                                                   -> false
  }

  private suspend fun sendChatAction(link: RippleClient): Int {
    val change = actions.take(SystemClock.elapsedRealtime()) ?: return RippleClient.OK
    val result = withContext(Dispatchers.IO) { link.setChatAction(change.peer, change.kind) }
    // Permission changes or rate limits on transient feedback must not stall normal messages.
    if (terminalActionError(result) || RippleClient.UNAVAILABLE == result || RippleClient.RATE_LIMITED == result) {
      actions.stop(change.peer)
      return RippleClient.OK
    }
    return result
  }

  // Only this loop touches the authenticated link. Reuse the message UUID if the reply was lost.
  private suspend fun exchange(link: RippleClient, catchUp: Boolean): Int {
    if (catchUp) {
      // Subscribe before the first catch-up so no update can fall between paging and the live watch.
      val watch = contacts.watch(link) { profiles.consume(link) }
      if (RippleClient.OK != watch) {
        return watch
      }
    }
    val callResult = calls.exchange(link)
    if (RippleClient.OK != callResult) {
      return callResult
    }
    val actionResult = sendChatAction(link)
    if (RippleClient.OK != actionResult) {
      return actionResult
    }
    val message = pending
    if (null != message) {
      val media = checkNotNull(message.media)
      val result = withContext(Dispatchers.IO) {
        link.sendMedia(message.room, message.operation, media.data, media.mimeType, media.width, media.height, media.durationMs)
      }
      val reconnect = RippleClient.OK != result && RippleClient.PENDING != result && RippleClient.UNAVAILABLE != result && !terminalActionError(result)
      if (reconnect && (RippleClient.REJECTED == result || message.retryTransportOnce())) {
        return result
      }
      pending = null
      // Private uploads can finish before the message is admitted. Read their actual state below.
      if (1 >= message.room || RippleClient.OK != result) {
        outbox.complete(message, result)
      }
      if (RippleClient.OK == result && message.room == direct.peer) {
        direct.latest()
      } else if (RippleClient.OK == result && 0 > message.room) {
        groups.moreRecent(-message.room, true)
      }
      validation = 0
      publish(state.copy(sending = false, status = 0))
      if (reconnect) {
        return result
      }
    }
    // Give new messages a turn between downloads, even with an entire screen of images to fetch.
    val groupWork = history.drafts.dialogs.hasWork || groups.hasWork || contacts.hasWork || direct.hasWork ||
      profiles.hasWork || verifyProfiles || refreshLists
    val request = if (calls.active || calls.hasWork) {
      null
    } else {
      downloads.firstOrNull { !it.prefetch } ?: downloads.firstOrNull()?.takeUnless { groupWork }
    }
    if (null != request && !catchUp && null == message) {
      val (data, status) = withContext(Dispatchers.IO) { link.download(request.peer, request.message) to link.downloadStatus }
      if (RippleClient.OK != status && RippleClient.UNAVAILABLE != status && !terminalActionError(status)) {
        return status
      }
      val wanted = downloads.remove(request)
      if (wanted && null != data && 0 != request.peer && available(request.peer, request.message)) {
        history.saveAttachment(request.peer, request.message, data)
      }
      request.result.complete(data)
    }
    val pendingHistory = !calls.active && refreshHistory.hasWork
    val poll = catchUp || null != message || null != request || groupWork || calls.hasWork || pendingHistory || security.hasWork
    val timeout = actions.timeoutMs(groups.timeoutMs, SystemClock.elapsedRealtime())
    val result = withContext(Dispatchers.IO) {
      if (poll) {
        link.poll()
      } else {
        link.awaitUpdates(timeout)
      }
    }
    if (RippleClient.OK == result) {
      // The JNI drain only copies buffered updates. It never polls or touches the network.
      val changes = link.takeChatActions()
      if (null != changes) {
        val now = SystemClock.elapsedRealtime()
        changes.forEach { actions.receive(it.peer, it.kind, it.remainingMs, now) }
      }
      val afterPoll = calls.exchange(link)
      if (RippleClient.OK != afterPoll) {
        return afterPoll
      }
      publish(state.copy(online = true, status = validation))
      if (null != changes || catchUp) {
        showChatAction()
      }
      val afterActions = sendChatAction(link)
      if (RippleClient.OK != afterActions) {
        return afterActions
      }
      val verify = catchUp || verifyProfiles
      verifyProfiles = false
      profiles.consume(link)
      val refreshCards = verify || refreshLists
      refreshLists = false
      if (verify) {
        contacts.revalidateSearch()
      }
      val inboxChanged = link.takeInboxChange()
      val refresh = inboxChanged || verify
      if (refresh || 1 < (message?.room ?: 0)) {
        val deliveryStatus = readDeliveries(link)
        if (RippleClient.OK != deliveryStatus) {
          return deliveryStatus
        }
      }
      val recovered = security.exchange(link, refresh)
      if (recovered) {
        if (history.invalidatePrivateVersions()) {
          security.markRestored()
        }
        refreshHistory.invalidatePrivate()
        savedHome = null
        direct.historyAuthorized()
      }
      val dialogs = history.drafts.dialogs
      val updating = dialogs.hasWork
      val resultDialogs = dialogs.synchronize(link, refresh)
      if (RippleClient.OK != resultDialogs) {
        return resultDialogs
      }
      val groupChanged = link.takeGroupChange() || updating || (null != message && 0 > message.room)
      val groupResult = groups.synchronize(state.userId, refreshCards || groupChanged, { profiles.consume(link) }) { call ->
        val reply = withContext(Dispatchers.IO) {
          link.group(
            call.method, call.id, call.operation, call.text, call.cursor, call.description, call.avatar, call.around, call.after,
            call.policy, call.changeAvatar, call.application, call.accept, call.readIds
          )
        }
        if (GroupReply.HISTORY == call.method) {
          refreshHistory.received(-call.id, call.cursor.isEmpty() && 0L == call.around && 0L == call.after, HistoryPage(reply.status, reply.messages, reply.cursor))
        }
        reply
      }
      if (RippleClient.OK != groupResult) {
        return groupResult
      }
      profiles.consume(link)
      val status = contacts.synchronize(link, inboxChanged || !catchUp && refreshCards) { profiles.consume(link) }
      if (RippleClient.OK != status) {
        return status
      }
      profiles.consume(link)
      if (contacts.loaded && groups.loaded) {
        history.retain(::accessible)
        cache.retain { peer, _ -> accessible(peer) }
      }
      var submitted = false
      val synced = direct.synchronize(refresh || recovered || null != message) { call ->
        val reply = withContext(Dispatchers.IO) {
          link.direct(call.method, call.peer, call.operation, call.text, call.cursor, call.ids, call.everyone, call.around, call.after)
        }
        if (DirectReply.HISTORY == call.method) {
          refreshHistory.received(call.peer, call.cursor.isEmpty() && 0L == call.around && 0L == call.after, HistoryPage(reply.status, reply.messages, reply.cursor))
        } else if (DirectReply.SEND == call.method && 1 < call.peer) {
          submitted = true
        }
        reply
      }
      if (RippleClient.OK != synced) {
        return synced
      }
      if (submitted) {
        val deliveryStatus = readDeliveries(link)
        if (RippleClient.OK != deliveryStatus) {
          return deliveryStatus
        }
      }
      profiles.consume(link)
      val approval = notifications.incomingRequest(securityNotices)
      if (resumed && null != approval) {
        onSecurityRequest?.invoke(approval)
      }
      background?.synced(this, resumed)
      saveHome()
      val settled = delivery.settle(link, direct) { renderViews(state) }
      if (RippleClient.OK != settled) {
        return settled
      }
      val previous = profile(state.userId)?.data
      val saved = profiles.synchronize(link, state.userId, verify)
      if (profiles.state != state.profiles) {
        publish(state.copy(profiles = profiles.state))
      }
      if (profile(state.userId)?.data !== previous) {
        saveHome()
      }
      if (RippleClient.OK != saved) {
        return saved
      }
      val statusCalls = calls.exchange(link)
      if (RippleClient.OK != statusCalls || calls.active || calls.hasWork || null != pending || direct.hasWork || groups.hasWork ||
        downloads.any { !it.prefetch } || !refreshHistory.hasWork) {
        return statusCalls
      }
      val version = history.messageVersion
      val statusPage = refreshHistory.exchange(link)
      if (version != history.messageVersion) {
        renderViews(state)
      }
      return statusPage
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
        if (null == switchRoot && null == background) {
          // End an active call and stop routing invitations to a background socket.
          if (connected) {
            val callResult = if (calls.hasWork) { calls.exchange(link) } else { RippleClient.OK }
            val result = if (RippleClient.OK == callResult) { sendChatAction(link) } else { callResult }
            connected = RippleClient.OK == result
            if (!connected) {
              calls.disconnected()
              if (RippleClient.REJECTED == result) {
                controller.onRevoked()
              }
              controller.onTransportLost()
              publish(state.copy(online = false, status = rpcError(result)))
            }
          }
          // A background transition may enqueue a draft just after the transport was woken.
          if (connected && history.drafts.dialogs.hasWork) {
            val result = history.drafts.dialogs.synchronize(link, false)
            connected = RippleClient.OK == result
            if (connected) {
              continue
            }
            calls.disconnected()
            controller.onTransportLost()
          }
          wake.receive()
          catchUp = true
          continue
        }
        var storageError = R.string.account_storage
        val result = try {
          if (!restored || !connected) {
            val recovery = initializeLink(link, restored, connected)
            restored = true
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
          calls.disconnected()
          connected = false
          if (RippleClient.REJECTED == result) {
            controller.onRevoked()
          }
          controller.onTransportLost()
          publish(state.copy(online = false, status = result?.let(::rpcError) ?: storageError))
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
    background?.signedOut()
    vault.clear()
    servers.activatePending()
    release(explicit && state.online, eraseHistory = true)
    client = RippleClient()
    controller = SessionController(SessionController.NO_ACCOUNT)
    auth.reset(expired = !explicit)
    state = ChatState(0)
    selectedGroup = null
    pending = null
    validation = 0
    switchRoot?.invoke()
  }

  fun dismissDialog(room: Int, through: Long) {
    history.drafts.removeAttachment(room)
    history.remember(room, null)
    history.drafts.dialogs.dismiss(room, through)
  }

  fun clearPrivateHistory(peer: Int, through: Long) {
    val session = direct
    val drafts = history.drafts
    val before = drafts.editToken(peer)
    val text = drafts.text(peer)
    session.clearPrivateHistory(peer, through) complete@{ success ->
      if (session !== direct) {
        return@complete
      }
      if (!success) {
        validation = R.string.dialogs_clear_failed
        publish(state.copy(status = validation))
        return@complete
      }
      cache.retain { id, message -> id != peer || message > through }
      history.clearThrough(peer, through)
      val stale = downloads.filter { peer == it.peer && it.message.id <= through }
      downloads.removeAll(stale.toSet())
      stale.forEach { it.result.complete(null) }
      // An edit made after confirmation belongs to the next conversation.
      if (before === drafts.editToken(peer) && text == drafts.text(peer)) {
        dismissDialog(peer, through)
        if (peer == direct.peer) {
          publish(state.copy(attachment = null))
        }
      }
    }
  }

  private fun forgetMessage(peer: Int, id: Long) {
    cache.forget(peer, id)
    val stale = downloads.filter { peer == it.peer && id == it.message.id }
    downloads.removeAll(stale.toSet())
    stale.forEach { it.result.complete(null) }
  }

  private fun clearDownloads() {
    downloads.toList().forEach { it.result.complete(null) }
    downloads.clear()
  }

  private fun release(logout: Boolean, eraseHistory: Boolean = false) {
    actions.clear()
    actionExpiry?.cancel()
    actionExpiry = null
    calls.disconnected()
    preparations.values.forEach { it.cancel() }
    preparations.clear()
    clearDownloads()
    savedHome = null
    localRead?.cancel()
    localRead = null
    refreshHistory = HistoryRefresh(history)
    room = 0
    groups.close()
    notifications = NotificationState(vault.seenNotices(), vault::markNotices)
    security = newSecurity()
    groups = newGroups()
    contacts = newContacts()
    direct = newDirect()
    profiles.close()
    profiles = newProfiles()
    verifyProfiles = false
    refreshLists = false
    pending = null
    val old = client
    val job = work
    work = null
    job?.cancel()
    outbox.clear()
    delivery = DeliverySync(history, outbox)
    cache.release()
    val retire = if (eraseHistory) { history.retireDelivery() } else { null }
    history.release(eraseHistory)
    old.cancelTransfer()
    old.wake()
    controller.close()
    // Never close a native handle underneath an in-flight blocking call.
    CoroutineScope(Dispatchers.IO).launch {
      job?.join()
      try {
        old.use {
          if (logout) {
            it.logout()
          }
        }
      } finally {
        retire?.invoke()
      }
    }
  }

  override fun close() {
    auth.reset()
    stop()
    release(false)
    scope.cancel()
  }
}
