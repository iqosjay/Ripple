package com.roy.android.ripple.alertcheck

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.media.Ringtone
import android.os.Bundle
import android.os.Debug
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import androidx.activity.viewModels
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.ViewModel
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.call.CallController
import com.roy.android.ripple.modules.call.CallWire
import com.roy.android.ripple.modules.call.IncomingCallButton
import com.roy.android.ripple.modules.connection.newOperationId
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel

// No network loop, real account or capture permission is involved. The host can be recreated
// while the same controller retains the incoming session, just like the production presenter.
class RingTest : AppCompatActivity() {
  class Session : ViewModel() {
    private val scope = MainScope()
    private var id = byteArrayOf()
    internal val calls = CallController(scope, {}, { "Ripple" }, { null })
    var starts = 0
    var requested = false

    fun incoming(kind: Int, state: Int) {
      if (!calls.active && CallWire.RINGING == state) {
        id = newOperationId()
      }
      val event = RippleClient.CallEvent(id, 42, kind, state, 0, 0, byteArrayOf(), byteArrayOf(), -1)
      // Inject at the private boundary of the unminified test copy. Keep the real app free of test entry points.
      val receive = CallController::class.java.getDeclaredMethod("receive", RippleClient::class.java, RippleClient.CallEvent::class.java)
      receive.isAccessible = true
      receive.invoke(calls, RippleClient(), event)
    }

    override fun onCleared() {
      scope.cancel()
    }
  }

  val session by viewModels<Session>()

  override fun onStart() {
    super.onStart()
    session.calls.attach(this, { true }, { session.requested = true })
    ++session.starts
  }

  override fun onStop() {
    session.calls.detach(isChangingConfigurations)
    super.onStop()
  }
}

class RingCheck : Instrumentation() {
  private var preview: String? = null

  override fun onCreate(arguments: Bundle?) {
    super.onCreate(arguments)
    preview = arguments?.getString("preview")
    if ("true" == arguments?.getString("debug")) {
      Debug.waitForDebugger()
    }
    start()
  }

  override fun onStart() {
    val result = runCatching {
      val host = startActivitySync(Intent(targetContext, RingTest::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) as RingTest
      val session = main { host.session }
      when (preview) {
        "voice", "video" -> {
          main { session.incoming(if ("video" == preview) { CallWire.VIDEO } else { CallWire.VOICE }, CallWire.RINGING) }
          val deadline = SystemClock.uptimeMillis() + 30_000L
          while (main { session.calls.active && !session.requested } && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(100)
          }
        }
        else             -> verify(host, session)
      }
    }
    val failure = result.exceptionOrNull()
    val status = if (null == failure) { "OK" } else { failure.stackTraceToString().take(1600) }
    finish(if (null == failure) { Activity.RESULT_OK } else { Activity.RESULT_CANCELED }, Bundle().apply {
      this.putString("stream", status)
    })
  }

  private fun verify(host: RingTest, session: RingTest.Session) {
    val calls = session.calls
    val alert = main {
      session.incoming(CallWire.VOICE, CallWire.RINGING)
      checkNotNull(calls.field("alert"))
    }
    SystemClock.sleep(650)
    val tone = main {
      session.incoming(CallWire.VOICE, CallWire.RINGING)
      check(alert === calls.field("alert"))
      host.recreate()
      alert.field("ringtone") as Ringtone?
    }
    val deadline = SystemClock.uptimeMillis() + 5_000L
    while (main { 2 > session.starts } && SystemClock.uptimeMillis() < deadline) {
      SystemClock.sleep(50)
    }
    waitForIdleSync()
    main {
      check(2 <= session.starts && alert === calls.field("alert"))
      if (null != tone) {
        check(tone === alert.field("ringtone"))
      }
      check(buttons(calls).first().performClick())
      check(!calls.active && null == calls.field("alert"))
      check(null == alert.field("ringtone") && null == alert.field("vibrator"))
      session.incoming(CallWire.VIDEO, CallWire.RINGING)
      checkNotNull(calls.field("alert"))
      session.incoming(CallWire.VIDEO, CallWire.CANCELLED)
      check(!calls.active && null == calls.field("alert"))
      session.incoming(CallWire.VIDEO, CallWire.RINGING)
    }
    SystemClock.sleep(650)
    main {
      check(buttons(calls).last().performClick())
      check(session.requested && null == calls.field("alert"))
      calls.hangUp()
    }
  }

  private fun buttons(calls: CallController): List<View> {
    val panel = checkNotNull(calls.field("window")).field("incomingActions") as ViewGroup
    check(2 == panel.childCount && panel.isShown)
    return listOf(panel.getChildAt(0) as IncomingCallButton, panel.getChildAt(1) as IncomingCallButton)
  }

  private fun Any.field(name: String): Any? {
    val member = javaClass.getDeclaredField(name)
    member.isAccessible = true
    return member.get(this)
  }

  private fun <T> main(action: () -> T): T {
    var result: Result<T>? = null
    runOnMainSync { result = runCatching(action) }
    return checkNotNull(result).getOrThrow()
  }
}
