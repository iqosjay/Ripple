package com.roy.android.ripple.modules.chat.recording

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewTreeObserver
import android.widget.Toast
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.composer.MediaChoice
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.utils.dpf
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

internal class HoldToRecord(
  private val button: View,
  private val overlayHolder: Lazy<RecordOverlay>,
  private val cameraHolder: Lazy<RecordingCamera>,
  private val presenter: ChatPresenter,
  private val canRecord: () -> Boolean,
  private val permission: (MediaChoice) -> Unit
) {
  var onStart: (() -> Unit)? = null
  var onCapture: ((Boolean?) -> Unit)? = null
  var onMode: (() -> Unit)? = null
  var onClock: ((Long) -> Unit)? = null

  private val context = button.context
  private val overlay by overlayHolder
  private val camera by cameraHolder
  private val gesture = RecordGesture()
  private val scope = MainScope()
  private var capture: RecordingSession? = null
  private var operation: Job? = null
  private var pointer = MotionEvent.INVALID_POINTER_ID
  private var started = 0L
  private val begin = Runnable { start(false) }
  private val focus = ViewTreeObserver.OnWindowFocusChangeListener { focused ->
    if (!focused && (active || tracking)) {
      cancel()
    }
  }

  val active get() = null != capture
  var video = false
    private set
  val locked get() = RecordGesture.Phase.LOCKED == gesture.phase
  val tracking get() = MotionEvent.INVALID_POINTER_ID != pointer
  var finishing = false
    private set

  fun switchMode() {
    if (canRecord() && !active) {
      video = !video
      onMode?.invoke()
      notify(if (video) { R.string.video_hold } else { R.string.voice_hold })
    }
  }

  @SuppressLint("ClickableViewAccessibility")
  fun bind() {
    button.setOnTouchListener { _, event -> touch(event) }
    button.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
      override fun onViewAttachedToWindow(v: View) {
        v.viewTreeObserver.addOnWindowFocusChangeListener(focus)
      }

      override fun onViewDetachedFromWindow(v: View) {
        v.viewTreeObserver.removeOnWindowFocusChangeListener(focus)
        cancel()
      }
    })
  }

  private var handsFreeAvailable = false

  fun allowHandsFree(enabled: Boolean) {
    if (handsFreeAvailable == enabled) {
      return
    }
    handsFreeAvailable = enabled
    if (!enabled) {
      ViewCompat.removeAccessibilityAction(button, AccessibilityNodeInfoCompat.ACTION_LONG_CLICK)
      return
    }
    ViewCompat.replaceAccessibilityAction(
      button, AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_LONG_CLICK, context.getString(R.string.voice_lock)
    ) { _, _ ->
      if (canRecord() && !active) {
        start(true)
        true
      } else {
        false
      }
    }
  }

  private fun touch(event: MotionEvent): Boolean {
    if (MotionEvent.ACTION_DOWN == event.actionMasked) {
      if (!canRecord() || active) {
        return false
      }
      overlay.reset()
      pointer = event.getPointerId(0)
      // Consuming the touch bypasses View.onTouchEvent and its usual pressed-state feedback.
      button.drawableHotspotChanged(event.x, event.y)
      button.isPressed = true
      val distance = (button.rootView.width * 0.56f).coerceIn(126.dpf, 210.dpf)
      gesture.down(event.rawX, event.rawY, distance, 64.dpf)
      button.parent.requestDisallowInterceptTouchEvent(true)
      button.postDelayed(begin, 180L)
      return true
    }
    if (!tracking) {
      return false
    }
    if (MotionEvent.ACTION_CANCEL == event.actionMasked || 1 != event.pointerCount || pointer != event.getPointerId(0)) {
      cancel()
      return true
    }
    val result = when (event.actionMasked) {
      MotionEvent.ACTION_MOVE -> gesture.move(event.rawX, event.rawY)
      MotionEvent.ACTION_UP   -> {
        releasePointer()
        gesture.release(event.rawX, event.rawY)
      }
      else                    -> return true
    }
    when (result) {
      RecordGesture.Result.CANCEL -> cancel(true)
      RecordGesture.Result.TAP    -> button.performClick()
      RecordGesture.Result.SEND   -> finish(true)
      RecordGesture.Result.LOCK   -> lock()
      RecordGesture.Result.NONE   -> {
        if (active && !locked) {
          overlay.drag(gesture.left, gesture.up)
        }
      }
    }
    return true
  }

  private fun start(accessible: Boolean) {
    if (!button.isAttachedToWindow || !button.hasWindowFocus() || !canRecord() || (!accessible && !tracking)) {
      cancel()
      return
    }
    if (PackageManager.PERMISSION_GRANTED != context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) ||
      video && PackageManager.PERMISSION_GRANTED != context.checkSelfPermission(Manifest.permission.CAMERA)) {
      cancel()
      permission(if (video) { MediaChoice.VIDEO } else { MediaChoice.VOICE })
      return
    }
    if (accessible) {
      gesture.down(0f, 0f, 1f, 1f)
    }
    gesture.hold()
    onStart?.invoke()
    lateinit var recorder: RecordingSession
    recorder = RecordingSession(context, video, {
      if (capture === recorder) {
        finish(false)
      }
    }, {
      if (capture === recorder) {
        error()
      }
    })
    capture = recorder
    recorder.camera?.let(camera::show)
    started = 0L
    if (accessible) {
      gesture.move(0f, -1f)
      lock()
    } else {
      overlay.begin(video)
      button.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
      onMode?.invoke()
    }
    operation = scope.launch {
      try {
        val success = recorder.start()
        if (capture !== recorder) {
          return@launch
        }
        if (!success) {
          error()
          return@launch
        }
        started = SystemClock.elapsedRealtime()
        onCapture?.invoke(recorder.video)
        overlay.recordingStarted(started)
        recorder.camera?.let { camera.ready() }
        while (isActive && capture === recorder && !finishing) {
          val elapsed = SystemClock.elapsedRealtime() - started
          if (recorder.video) {
            if (video) {
              camera.progress(elapsed)
            }
          }
          if (locked) {
            onClock?.invoke(elapsed)
          } else {
            overlay.amplitude(recorder.level())
          }
          delay(80.milliseconds)
        }
      } catch (x: Throwable) {
        if (isActive && capture === recorder) {
          error()
        }
      } finally {
        if (capture !== recorder) {
          recorder.cancel()
        }
      }
    }
  }

  private fun lock() {
    overlay.reset()
    button.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
    onMode?.invoke()
  }

  private fun releasePointer() {
    button.removeCallbacks(begin)
    button.isPressed = false
    pointer = MotionEvent.INVALID_POINTER_ID
    button.parent?.requestDisallowInterceptTouchEvent(false)
  }

  fun finish(send: Boolean) {
    val recorder = capture ?: return
    if (finishing) {
      return
    }
    if (0L == started || 500L > SystemClock.elapsedRealtime() - started) {
      cancel()
      notify(R.string.voice_short)
      return
    }
    releasePointer()
    finishing = true
    endCapture()
    operation?.cancel()
    overlay.reset()
    onMode?.invoke()
    operation = scope.launch {
      try {
        val data = recorder.finish()
        if (capture !== recorder) {
          return@launch
        }
        if (null == data) {
          error()
          return@launch
        }
        capture = null
        camera.hide()
        gesture.reset()
        finishing = false
        // Publish the preview state before re-evaluating the mic/send transition.
        presenter.prepareAttachment(sendWhenReady = send) {
          if (recorder.video) { ChatAttachment.video(data) } else { ChatAttachment.audio(data) }
        }
        onMode?.invoke()
      } catch (x: Throwable) {
        if (isActive && capture === recorder) {
          error()
        }
      } finally {
        recorder.cancel()
      }
    }
  }

  private fun error() {
    cancel()
    notify(if (video) { R.string.video_error } else { R.string.media_record_error })
  }

  private fun notify(label: Int) {
    Toast.makeText(context, label, Toast.LENGTH_SHORT).show()
  }

  private fun endCapture() {
    if (0L != started) {
      started = 0L
      onCapture?.invoke(null)
    }
  }

  fun cancel(animate: Boolean = false) {
    val discard = animate && active && !locked
    releasePointer()
    gesture.reset()
    endCapture()
    operation?.cancel()
    operation = null
    capture?.cancel()
    capture = null
    if (cameraHolder.isInitialized()) {
      camera.hide()
    }
    finishing = false
    if (discard) {
      overlay.discard()
    } else if (overlayHolder.isInitialized()) {
      overlay.reset()
    }
    onMode?.invoke()
  }

  fun close() {
    cancel()
    scope.cancel()
  }
}
