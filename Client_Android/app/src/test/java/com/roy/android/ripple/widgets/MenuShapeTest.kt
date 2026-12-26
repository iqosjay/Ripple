package com.roy.android.ripple.widgets

import com.roy.android.ripple.widgets.MenuDrawable.Icon
import com.roy.android.ripple.widgets.MenuDrawable.Shape
import org.junit.Assert.assertEquals
import org.junit.Test

class MenuShapeTest {
  private fun Shape.coordinates() = listOf(angle, bar, startX, startY, endX, endY)

  private fun Shape.move(to: Icon, fraction: Float) = interpolate(back, close, to, fraction)

  @Test
  fun allEndpointsKeepTheOriginalMenuAndArrowAndCloseTheCross() {
    val shape = Shape()
    assertEquals(listOf(0f, 8f, -8f, 5f, 8f, 5f), shape.coordinates())
    shape.move(Icon.BACK, 1f)
    assertEquals(listOf(180f, 7f, 0f, 7f, 7f, 0f), shape.coordinates())
    shape.move(Icon.CLOSE, 1f)
    assertEquals(listOf(90f, 0f, -6f, 6f, 6f, -6f), shape.coordinates())
  }

  @Test
  fun everyDirectionRetracesTheSamePath() {
    for (from in Icon.entries) {
      for (to in Icon.entries) {
        if (from == to) {
          continue
        }
        val forward = Shape()
        val reverse = Shape()
        for (step in 0..16) {
          val t = step / 16f
          forward.interpolate(from.back, from.close, to, t)
          reverse.interpolate(to.back, to.close, from, 1f - t)
          assertEquals(forward.coordinates(), reverse.coordinates())
          assertEquals(1f - t, forward.distance(to), 0.0001f)
        }
      }
    }
  }

  @Test
  fun changingTargetDuringMotionStartsAtTheCurrentFrame() {
    val shape = Shape()
    shape.move(Icon.BACK, .5f)
    shape.move(Icon.CLOSE, .5f)
    assertEquals(.75f, shape.distance(Icon.MENU), 0f)
    val frame = shape.coordinates()
    shape.move(Icon.MENU, 0f)
    assertEquals(frame, shape.coordinates())
    shape.move(Icon.MENU, 1f)
    assertEquals(Shape().coordinates(), shape.coordinates())
    assertEquals(0f, shape.distance(Icon.MENU), 0f)
  }
}
