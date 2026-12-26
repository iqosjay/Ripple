package com.roy.android.ripple.modules.chat.composer

import android.animation.ValueAnimator
import android.content.Context
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.animation.doOnEnd
import androidx.core.content.edit
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsAnimationCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.view.updateLayoutParams
import com.roy.android.ripple.modules.chat.emoji.EmojiCatalog
import com.roy.android.ripple.modules.chat.emoji.EmojiPanel
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class ChatKeyboard(
  private val context: Context,
  private val input: AppCompatEditText,
  private val onPanel: (Boolean) -> Unit
) {
  private val controller get() = WindowCompat.getInsetsController(context.themeHost().window, input)
  private val prefs = context.getSharedPreferences("chat_keyboard", Context.MODE_PRIVATE)
  private val config = context.resources.configuration
  private val key = "height_${config.orientation}_${config.screenWidthDp}_${config.densityDpi}"
  private val fallback = (config.screenHeightDp * 0.36f).toInt().coerceIn(144, 320).dpi
  private val maximum = (config.screenHeightDp - 120).coerceAtLeast(144).dpi
  private val heights = ComposerHeight(prefs.getInt(key, fallback).coerceIn(1, maximum))
  private val panel = FrameLayout(context).apply {
    this.isVisible = false
    this.setBackgroundColor(context.palette().surface)
  }
  val space = FrameLayout(context).apply {
    this.addView(panel, MATCH_PARENT, MATCH_PARENT)
  }
  val showing get() = heights.panel
  private var running = false
  private var following = false
  private var transition: WindowInsetsAnimationCompat? = null
  private var target = 0
  private var loading: Job? = null
  private val load = Runnable {
    if (running && showing && 0 == panel.childCount && null == loading && panel.isAttachedToWindow) {
      loading = MainScope().launch {
        try {
          withContext(Dispatchers.IO) { EmojiCatalog.get(context.applicationContext) }
          if (running && showing && panel.isAttachedToWindow) {
            panel.addView(EmojiPanel(context).also { it.bind(input) }, MATCH_PARENT, MATCH_PARENT)
          }
        } finally {
          loading = null
        }
      }
    }
  }
  private val resize = ValueAnimator().apply {
    this.doOnEnd {
      if (running && showing) {
        panel.postOnAnimation(load)
      }
    }
    this.duration = 235L
    this.interpolator = PathInterpolator(0.2f, 0f, 0f, 1f)
    this.addUpdateListener { setHeight(it.animatedValue as Int) }
  }
  private val remember = Runnable {
    val height = heights.keyboard
    if (running && !showing && 96.dpi <= height && prefs.getInt(key, 0) != height) {
      prefs.edit { putInt(key, height) }
    }
  }
  private val uncover = Runnable {
    if (!showing) {
      panel.isVisible = false
      // Hardware and floating keyboards can accept focus without reporting a bottom inset.
      if (heights.waiting) {
        heights.reset()
        animateTo(0)
      }
    }
  }

  private fun keyboardHeight(insets: WindowInsetsCompat): Int {
    val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
    return (insets.getInsets(WindowInsetsCompat.Type.ime()).bottom - bars.bottom).coerceIn(0, maximum)
  }

  private val animation = object : WindowInsetsAnimationCompat.Callback(DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
    override fun onPrepare(animation: WindowInsetsAnimationCompat) {
      if (running && 0 != (animation.typeMask and WindowInsetsCompat.Type.ime())) {
        transition = animation
        following = !showing && !heights.waiting && !panel.isVisible
      }
    }

    override fun onProgress(insets: WindowInsetsCompat, runningAnimations: MutableList<WindowInsetsAnimationCompat>): WindowInsetsCompat {
      if (running && following && null != transition) {
        setHeight(keyboardHeight(insets))
      }
      return insets
    }

    override fun onEnd(animation: WindowInsetsAnimationCompat) {
      if (transition !== animation) {
        return
      }
      transition = null
      following = false
      if (running) {
        ViewCompat.getRootWindowInsets(space)?.let { applyInsets(it) }
        if (!showing && 0 < heights.keyboard) {
          space.removeCallbacks(uncover)
          uncover.run()
        }
      }
    }
  }

  private fun applyInsets(insets: WindowInsetsCompat) {
    val next = keyboardHeight(insets)
    val previous = heights.keyboard
    heights.report(next)
    if (0 < next && !showing) {
      space.removeCallbacks(remember)
      space.postDelayed(remember, 150L)
      if (panel.isVisible) {
        space.removeCallbacks(uncover)
        space.postDelayed(uncover, 320L)
      }
    }
    // Follow the IME when opening or closing. A size correction while visible uses our own easing.
    if (following && (0 == previous || 0 == next)) {
      resize.cancel()
      target = heights.reserved
    } else {
      following = false
      animateTo(heights.reserved)
    }
  }

  private fun setHeight(px: Int) {
    if (space.layoutParams.height != px) {
      space.updateLayoutParams { height = px }
    }
  }

  private fun animateTo(px: Int) {
    if (target == px && (resize.isRunning || space.layoutParams.height == px)) {
      return
    }
    target = px
    resize.cancel()
    if (space.layoutParams.height != px) {
      resize.setIntValues(space.layoutParams.height, px)
      resize.start()
    }
  }

  fun toggle() {
    if (showing) {
      showKeyboard()
      return
    }
    following = false
    space.removeCallbacks(uncover)
    heights.showPanel()
    input.showSoftInputOnFocus = false
    input.requestFocus()
    panel.isVisible = true
    onPanel(true)
    animateTo(heights.reserved)
    if (!resize.isRunning) {
      panel.postOnAnimation(load)
    }
    controller.hide(WindowInsetsCompat.Type.ime())
  }

  fun showKeyboard() {
    if (!showing) {
      return
    }
    following = false
    heights.requestKeyboard()
    onPanel(false)
    input.showSoftInputOnFocus = true
    input.requestFocus()
    space.removeCallbacks(uncover)
    space.postDelayed(uncover, 900L)
    controller.show(WindowInsetsCompat.Type.ime())
  }

  fun hide() {
    following = false
    space.removeCallbacks(uncover)
    heights.reset()
    panel.isVisible = false
    onPanel(false)
    input.showSoftInputOnFocus = true
    controller.hide(WindowInsetsCompat.Type.ime())
    animateTo(0)
  }

  fun start() {
    running = true
    ViewCompat.setOnApplyWindowInsetsListener(space) { _, insets ->
      if (running) {
        applyInsets(insets)
      }
      insets
    }
    ViewCompat.setWindowInsetsAnimationCallback(space, animation)
    ViewCompat.requestApplyInsets(space)
  }

  fun stop() {
    running = false
    panel.removeCallbacks(load)
    loading?.cancel()
    following = false
    transition = null
    ViewCompat.setWindowInsetsAnimationCallback(space, null)
    ViewCompat.setOnApplyWindowInsetsListener(space, null)
    space.removeCallbacks(remember)
    space.removeCallbacks(uncover)
    resize.cancel()
    if (input.hasFocus()) {
      controller.hide(WindowInsetsCompat.Type.ime())
      input.clearFocus()
    }
    heights.reset()
    panel.isVisible = false
    input.showSoftInputOnFocus = true
    onPanel(false)
    target = 0
    setHeight(0)
  }
}
