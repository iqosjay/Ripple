package com.roy.android.ripple.modules.call

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.os.Build
import android.os.SystemClock
import android.widget.Toast
import androidx.annotation.StringRes
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.theme.RippleTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Owned by ChatPresenter. All state is confined to its main dispatcher. Only exchange runs RPCs.
internal class CallController(
  private val scope: CoroutineScope,
  private val wake: () -> Unit,
  private val name: (Int) -> String?,
  private val photo: (Int) -> Bitmap?
) {
  private class Host(val activity: AppCompatActivity, val prepare: () -> Boolean, val request: (Array<String>) -> Unit)
  private enum class Action { DIAL, ACCEPT, FINISH, SIGNAL }
  private class Command(val call: CallSession, val action: Action, val rpc: (RippleClient) -> Int)

  interface Notifications {
    fun incoming(call: CallSession, label: String?): Boolean
    fun cancelIncoming()
  }

  private var background: Notifications? = null
  private var host: Host? = null
  private var application: Context? = null
  private var window: CallWindow? = null
  private var alert: IncomingCallAlert? = null
  private var current: CallSession? = null
  private var permission: CallSession? = null
  private var media: CallMedia? = null
  private var deadline: Job? = null
  private val commands = ArrayDeque<Command>()
  private val subscription = CallSubscription()
  val active get() = null != current
  val hasWork get() = commands.isNotEmpty() || subscription.pending

  fun attach(activity: AppCompatActivity, prepare: () -> Boolean, request: (Array<String>) -> Unit) {
    host = Host(activity, prepare, request)
    application = activity.applicationContext
    subscription.attach()
    current?.let(::show)
  }

  fun background(notifications: Notifications?) {
    background?.cancelIncoming()
    background = notifications
    if (null != notifications) {
      subscription.attach()
    } else if (null == host) {
      subscription.detach(false)
      current?.let { finish(it) }
    }
    wake()
  }

  fun notificationAction(call: CallSession, answer: Boolean) {
    if (call !== current || CallPhase.INCOMING != call.phase) {
      return
    }
    if (!answer) {
      hangUp()
    } else if (true == host?.prepare?.invoke()) {
      accept()
    }
  }

  fun detach(rotating: Boolean) {
    subscription.detach(rotating || null != background)
    host = null
    if (rotating) {
      media?.detach()
      dismiss()
    } else {
      application = null
      current?.let { call ->
        // A pending invitation has no capture resources. Never start media behind the lock screen.
        stopAlert()
        dismiss()
        if (CallPhase.INCOMING != call.phase || true != background?.incoming(call, name(call.peer))) {
          finish(call)
        }
      }
    }
  }

  fun disconnected() {
    subscription.disconnected()
    commands.clear()
    current?.let { finish(it, R.string.call_lost, notifyPeer = false) }
  }

  fun dial(peer: Int, video: Boolean) {
    val owner = host ?: return
    if (active || null != permission || !owner.prepare()) {
      notice(R.string.call_busy)
      return
    }
    if (!subscription.watching || 1 >= peer || null == name(peer)) {
      notice(if (subscription.unsupported) { R.string.call_unsupported } else { R.string.call_unavailable })
      return
    }
    val call = CallSession(newOperationId(), peer, video, caller = true)
    current = call
    show(call)
    requestPermission(call)
  }

  private fun show(call: CallSession) {
    val owner = host ?: return
    if (owner.activity.isFinishing || owner.activity.isDestroyed || current !== call) {
      return
    }
    val context = RippleTheme(owner.activity)
    val label = name(call.peer) ?: context.getString(R.string.profile_default_name, call.peer.toString())
    window = CallWindow(context, call, label, photo(call.peer), this).also { it.show(media) }
    if (CallPhase.INCOMING == call.phase && null == alert) {
      alert = IncomingCallAlert(owner.activity, scope)
    }
  }

  private fun stopAlert() {
    background?.cancelIncoming()
    alert?.stop()
    alert = null
  }

  private fun dismiss() {
    window?.dismiss()
    window = null
  }

  private fun requestPermission(call: CallSession) {
    val owner = host ?: return
    stopAlert()
    call.phase = CallPhase.PERMISSION
    window?.render()
    val permissions = buildList {
      add(Manifest.permission.RECORD_AUDIO)
      if (call.video) {
        add(Manifest.permission.CAMERA)
      }
      if (37 <= Build.VERSION.SDK_INT) {
        add(Manifest.permission.ACCESS_LOCAL_NETWORK)
      }
    }.toTypedArray()
    permission = call
    if (permissions.all { PackageManager.PERMISSION_GRANTED == ContextCompat.checkSelfPermission(owner.activity, it) }) {
      permissionsGranted(true)
    } else {
      try {
        owner.request(permissions)
      } catch (x: Throwable) {
        permissionsGranted(false)
      }
    }
  }

  fun permissionsGranted(granted: Boolean) {
    val call = permission ?: return
    permission = null
    if (current !== call) {
      return
    }
    if (!granted || !subscription.foreground) {
      finish(call, if (call.video) { R.string.call_video_permission } else { R.string.call_voice_permission })
      return
    }
    if (call.caller) {
      call.phase = CallPhase.DIALING
      queue(Command(call, Action.DIAL) { it.startCall(call.id, call.peer, call.kind) })
      timeout(call, 50_000, R.string.call_missed)
    } else {
      call.phase = CallPhase.ACCEPTING
      val id = newOperationId()
      queue(Command(call, Action.ACCEPT) { it.changeCall(call.id, id, CallWire.ACCEPTED) })
    }
    window?.render()
  }

  fun accept() {
    current?.takeIf { CallPhase.INCOMING == it.phase }?.let(::requestPermission)
  }

  fun hangUp() {
    current?.let { finish(it) }
  }

  fun mute() {
    val call = current ?: return
    call.muted = !call.muted
    media?.setMuted(call.muted)
    window?.render()
  }

  fun speaker() {
    val call = current ?: return
    call.speaker = !call.speaker
    media?.setSpeaker(call.speaker)
    window?.render()
  }

  fun switchCamera() {
    media?.switchCamera()
  }

  private fun timeout(call: CallSession, millis: Long, @StringRes error: Int) {
    deadline?.cancel()
    deadline = scope.launch {
      delay(millis.milliseconds)
      if (current === call) {
        finish(call, error)
      }
    }
  }

  private fun finish(call: CallSession, @StringRes message: Int = 0, notifyPeer: Boolean = true) {
    if (current !== call) {
      return
    }
    current = null
    // Keep the outstanding permission slot reserved until its activity result arrives.
    stopAlert()
    deadline?.cancel()
    deadline = null
    commands.removeAll { it.call === call }
    if (notifyPeer && 0 != call.terminalState()) {
      end(call)
    }
    media?.close()
    media = null
    dismiss()
    if (0 != message) {
      notice(message)
    }
  }

  private fun notice(@StringRes message: Int) {
    host?.let { Toast.makeText(it.activity, message, Toast.LENGTH_SHORT).show() }
  }

  private fun end(call: CallSession) {
    val id = newOperationId()
    queue(Command(call, Action.FINISH) { it.changeCall(call.id, id, call.terminalState()) })
  }

  private fun queue(command: Command) {
    commands.addLast(command)
    wake()
  }

  private fun signal(call: CallSession, type: Int, data: String, mid: String = "", line: Int = -1) {
    if (current !== call) {
      return
    }
    if (256 <= commands.size) {
      finish(call, R.string.call_failed)
      return
    }
    val sequence = call.nextSequence()
    queue(Command(call, Action.SIGNAL) { -it.sendSignal(call.id, sequence, type, data, mid, line) })
  }

  private fun connect(link: RippleClient, call: CallSession) {
    if (null != media || current !== call) {
      return
    }
    call.phase = CallPhase.CONNECTING
    timeout(call, 30_000, R.string.call_failed)
    val context = application ?: return
    val ice = link.takeCallIce(call.id)
    val localNetwork = 37 > Build.VERSION.SDK_INT ||
      PackageManager.PERMISSION_GRANTED == context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK)
    if (!localNetwork && !CallIce.canRelay(ice)) {
      finish(call, R.string.call_network_permission)
      return
    }
    try {
      val engine = CallMedia(context, call.video, object : CallMedia.Listener {
        override fun onOffer(sdp: String) = signal(call, CallWire.OFFER, sdp)
        override fun onAnswer(sdp: String) = signal(call, CallWire.ANSWER, sdp)
        override fun onIce(mid: String, index: Int, candidate: String) = signal(call, CallWire.ICE, candidate, mid, index)

        override fun onConnected() {
          if (current === call) {
            deadline?.cancel()
            call.phase = CallPhase.CONNECTED
            call.connectedAt = SystemClock.elapsedRealtime()
            window?.render()
          }
        }

        override fun onRemoteVideo() {
          if (current === call) {
            call.receivingVideo = true
            window?.render()
          }
        }

        override fun onFailure() = finish(call, R.string.call_failed)

        override fun onLevel(level: Float) {
          if (current === call && !call.muted) {
            window?.level(level)
          }
        }
      })
      media = engine
      window?.attach(engine)
      window?.render()
      engine.start(call.caller, ice, localNetwork)
    } catch (x: Throwable) {
      finish(call, R.string.call_failed)
    }
  }

  private fun state(link: RippleClient, call: CallSession, result: Int) {
    if (CallWire.ACCEPTED == result) {
      // A remote state update alone must never grant microphone or camera access.
      if (!call.canConnect()) {
        finish(call, R.string.call_failed)
        return
      }
      call.accepted = true
    }
    if (current !== call) {
      return
    }
    when (result) {
      CallWire.RINGING   -> if (CallPhase.DIALING == call.phase) {
        call.phase = CallPhase.RINGING
        window?.render()
      }
      CallWire.ACCEPTED  -> connect(link, call)
      CallWire.REJECTED  -> finish(call, R.string.call_declined, false)
      CallWire.MISSED    -> finish(call, R.string.call_missed, false)
      CallWire.BUSY      -> finish(call, R.string.call_busy, false)
      CallWire.CANCELLED,
      CallWire.ENDED     -> finish(call, R.string.call_ended, false)
      else               -> finish(call, R.string.call_failed)
    }
  }

  private fun receive(link: RippleClient, event: RippleClient.CallEvent) {
    val call = current
    if (null == call || !call.matches(event.id, event.peer, event.kind)) {
      val ending = commands.firstOrNull { Action.FINISH == it.action && it.call.matches(event.id, event.peer, event.kind) }
      if (null != ending) {
        if (CallWire.ACCEPTED == event.state) {
          ending.call.accepted = true
        }
        return
      }
      if (CallWire.RINGING == event.state && 16 == event.id.size && 1 < event.peer && event.kind in CallWire.VOICE..CallWire.VIDEO) {
        val incoming = CallSession(event.id, event.peer, CallWire.VIDEO == event.kind, caller = false)
        val owner = host
        if (active || null != permission || false == owner?.prepare?.invoke()) {
          end(incoming)
          return
        }
        current = incoming
        if (null == owner && true != background?.incoming(incoming, name(incoming.peer))) {
          finish(incoming)
          return
        }
        show(incoming)
        timeout(incoming, 47_000, R.string.call_missed)
      }
      return
    }
    if (0 != event.state) {
      state(link, call, event.state)
      return
    }
    val engine = media
    if (null == engine || !call.receive(event.sequence, event.type)) {
      finish(call, R.string.call_failed)
      return
    }
    when (event.type) {
      CallWire.OFFER  -> engine.receiveOffer(event.data)
      CallWire.ANSWER -> engine.receiveAnswer(event.data)
      CallWire.ICE    -> engine.receiveIce(event.mid, event.line, event.data)
    }
  }

  private fun drain(link: RippleClient) {
    while (true) {
      // A local dequeue only. No blocking RPC can run concurrently with this loop.
      receive(link, link.takeCallEvent() ?: return)
    }
  }

  private fun transportFailure(status: Int) = when (status) {
    RippleClient.IO_ERROR, RippleClient.TIMEOUT, RippleClient.TLS_ERROR, RippleClient.PROTOCOL_ERROR, RippleClient.REJECTED -> true
    else                                                                                                                    -> false
  }

  private suspend fun watch(link: RippleClient, enabled: Boolean): Int {
    val result = withContext(Dispatchers.IO) { link.watchCalls(enabled) }
    if (transportFailure(result)) {
      return result
    }
    subscription.acknowledge(enabled, RippleClient.OK == result)
    return RippleClient.OK
  }

  // ChatPresenter owns the only authenticated socket. Never open a second call connection.
  suspend fun exchange(link: RippleClient): Int {
    if (subscription.unsupported) {
      return RippleClient.OK
    }
    if (subscription.foreground && !subscription.watching) {
      val result = watch(link, true)
      if (RippleClient.OK != result || subscription.unsupported) {
        return result
      }
    }
    if (!subscription.watching) {
      return RippleClient.OK
    }
    drain(link)
    while (commands.isNotEmpty()) {
      val command = commands.removeFirst()
      val call = command.call
      if (Action.DIAL == command.action) {
        call.dialSent = true
      }
      val result = withContext(Dispatchers.IO) { command.rpc(link) }
      if (0 > result && transportFailure(-result)) {
        return -result
      }
      if (Action.FINISH == command.action && 0 > result && call.caller && !call.accepted) {
        // An answer crossing a cancellation makes CANCELLED invalid. Close the accepted call once.
        val id = newOperationId()
        val closed = withContext(Dispatchers.IO) { link.changeCall(call.id, id, CallWire.ENDED) }
        if (0 > closed && transportFailure(-closed)) {
          return -closed
        }
      }
      if (Action.FINISH != command.action) {
        if (0 > result) {
          val message = when (-result) {
            RippleClient.CALL_BUSY    -> R.string.call_busy
            RippleClient.PEER_OFFLINE -> R.string.call_offline
            RippleClient.UNSUPPORTED  -> R.string.call_unsupported
            else                      -> R.string.call_failed
          }
          finish(call, message, Action.DIAL != command.action)
        } else if (Action.SIGNAL != command.action) {
          state(link, call, result)
        }
      }
      drain(link)
    }
    return if (subscription.foreground) { RippleClient.OK } else { watch(link, false) }
  }
}
