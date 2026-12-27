package com.roy.android.ripple.modules.main

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FloatingMenuMotionTest {
  private val closed = FloatingMenuMotion()
  private val open = FloatingMenuMotion(1f, 1f, 1f, 1f, 1f)

  @Test
  fun disabledAnimationsReachEitherEndpoint() {
    assertEquals(open, closed.towards(true, 1f))
    assertEquals(closed, open.towards(false, 1f))
  }

  @Test
  fun groupThenContactsThenScanUnfoldFromTheBottom() {
    val early = closed.towards(true, .16f)
    assertTrue(0f < early.group)
    assertEquals(0f, early.contacts, 0f)
    assertEquals(0f, early.scan, 0f)
    val middle = closed.towards(true, .24f)
    assertTrue(middle.group > middle.contacts)
    assertTrue(0f < middle.contacts)
    assertEquals(0f, middle.scan, 0f)
    val late = closed.towards(true, .4f)
    assertTrue(late.contacts > late.scan)
    assertTrue(0f < late.scan)
  }

  @Test
  fun scanClosesFirstAndGroupClosesLast() {
    val early = open.towards(false, .17f)
    assertTrue(early.scan < early.contacts)
    assertTrue(early.contacts < early.group)
    val late = open.towards(false, .65f)
    assertEquals(0f, late.scan, 0f)
    assertEquals(0f, late.contacts, 0f)
    assertTrue(0f < late.group)
  }

  @Test
  fun scanSharesTheSameBounceAsTheOtherActions() {
    val group = closed.towards(true, 172f / 300f).group
    assertTrue(1f < group)
    assertEquals(group, closed.towards(true, 200f / 300f).contacts, .0001f)
    assertEquals(group, closed.towards(true, 228f / 300f).scan, .0001f)
  }

  @Test
  fun reversingAtAnyFrameDoesNotJumpOrAccumulateOvershoot() {
    for (step in 0..100) {
      val opening = closed.towards(true, step / 100f)
      val closing = open.towards(false, step / 100f)
      assertEquals(opening, opening.towards(false, 0f))
      assertEquals(closing, closing.towards(true, 0f))
      assertEquals(closed, opening.towards(false, 1f))
      assertEquals(open, closing.towards(true, 1f))
      assertTrue(opening.scan in 0f..1.05f)
      assertTrue(opening.contacts in 0f..1.05f)
      assertTrue(opening.group in 0f..1.05f)
    }
  }
}
