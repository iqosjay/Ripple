package com.roy.android.ripple.modules.chat.composer

// One reserved height prevents an IME inset and an emoji panel from stacking during handoff.
internal class ComposerHeight(initial: Int) {
  var preferred = initial
    private set
  var keyboard = 0
    private set
  var panel = false
    private set
  var waiting = false
    private set

  val reserved: Int
    get() = when {
      panel || waiting -> preferred
      else             -> keyboard
    }

  fun showPanel() {
    panel = true
    waiting = false
  }

  fun requestKeyboard() {
    waiting = panel
    panel = false
  }

  fun report(height: Int) {
    keyboard = height
    if (!panel && 0 < height) {
      preferred = height
      waiting = false
    }
  }

  fun reset() {
    keyboard = 0
    waiting = false
    panel = false
  }
}
