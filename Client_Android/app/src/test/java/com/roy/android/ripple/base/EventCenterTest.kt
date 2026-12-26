package com.roy.android.ripple.base

import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class EventCenterTest {
  private class Owner : LifecycleOwner {
    override val lifecycle = LifecycleRegistry.createUnsafe(this).apply {
      this.currentState = Lifecycle.State.CREATED
    }
  }

  private val signal = Signal(Thread.currentThread())
  private val owner = Owner()

  @Test
  fun destructionUnsubscribesAndDeadOwnersCannotSubscribe() {
    var calls = 0
    val subscription = signal.subscribe(owner) { ++calls }
    signal.broadcast()
    owner.lifecycle.currentState = Lifecycle.State.DESTROYED
    signal.subscribe(owner) { ++calls }
    signal.broadcast()
    subscription.unsubscribe()
    assertEquals(1, calls)
    assertEquals(0, owner.lifecycle.observerCount)
  }

  @Test
  fun unsubscribingDuringBroadcastSkipsPendingListeners() {
    val calls = mutableListOf<Int>()
    lateinit var first: Signal.Subscription
    lateinit var second: Signal.Subscription
    first = signal.subscribe(owner) {
      calls.add(1)
      first.unsubscribe()
      second.unsubscribe()
      signal.subscribe(owner) { calls.add(3) }
    }
    second = signal.subscribe(owner) { calls.add(2) }
    signal.broadcast()
    assertEquals(listOf(1), calls)
    signal.broadcast()
    assertEquals(listOf(1, 3), calls)
    assertEquals(1, owner.lifecycle.observerCount)
  }

  @Test
  fun destroyingAnotherOwnerDuringDispatchSkipsItsPendingCallback() {
    val other = Owner()
    var calls = 0
    signal.subscribe(owner) { other.lifecycle.currentState = Lifecycle.State.DESTROYED }
    signal.subscribe(other) { ++calls }
    signal.broadcast()
    assertEquals(0, calls)
  }

  @Test
  fun broadcastingFromTheWrongThreadIsRejected() {
    val confined = Signal(Thread())
    assertThrows(IllegalStateException::class.java) { confined.broadcast() }
  }
}
