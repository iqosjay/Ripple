package com.roy.android.ripple.base

import android.os.Looper
import androidx.annotation.MainThread
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner

internal object EventCenter {
  val languagePreferenceChanged = Signal()
}

internal class Signal(private val mainThread: Thread = Looper.getMainLooper().thread) {
  fun interface Subscription {
    @MainThread
    fun unsubscribe()
  }

  private val listeners = mutableSetOf<Listener>()

  @MainThread
  fun subscribe(owner: LifecycleOwner, observer: () -> Unit): Subscription {
    check(Thread.currentThread() === mainThread)
    val lifecycle = owner.lifecycle
    if (Lifecycle.State.DESTROYED == lifecycle.currentState) {
      return Subscription {}
    }
    val listener = Listener(lifecycle, observer)
    listeners.add(listener)
    lifecycle.addObserver(listener)
    return listener
  }

  @MainThread
  fun broadcast() {
    check(Thread.currentThread() === mainThread)
    // New subscriptions wait for the next event. A cancelled listener in this snapshot stays silent.
    listeners.toList().forEach { it.dispatch() }
  }

  private inner class Listener(
    private var lifecycle: Lifecycle?,
    private var observer: (() -> Unit)?
  ) : LifecycleEventObserver, Subscription {
    fun dispatch() {
      val source = lifecycle ?: return
      if (Lifecycle.State.DESTROYED != source.currentState) {
        observer?.invoke()
      }
    }

    override fun onStateChanged(source: LifecycleOwner, event: Lifecycle.Event) {
      if (Lifecycle.Event.ON_DESTROY == event) {
        unsubscribe()
      }
    }

    @MainThread
    override fun unsubscribe() {
      check(Thread.currentThread() === mainThread)
      val source = lifecycle ?: return
      lifecycle = null
      observer = null
      listeners.remove(this)
      source.removeObserver(this)
    }
  }
}
