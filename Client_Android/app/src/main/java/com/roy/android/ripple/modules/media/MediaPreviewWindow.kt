package com.roy.android.ripple.modules.media

import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.Window
import android.widget.FrameLayout
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

internal interface ChatMediaHost {
  fun presentMedia(root: View): () -> Unit
}

// A chat can occupy just one pane. Its preview needs the whole window, including the header inset.
internal class MediaPreviewWindow(
  private val window: Window,
  private val stage: FrameLayout,
  private val content: View,
  private val bar: View
) {
  fun present(root: View): () -> Unit {
    val status = WindowInsetsCompat.Type.statusBars()
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    val showStatus = ViewCompat.getRootWindowInsets(stage)?.isVisible(status) ?: true
    val behavior = controller.systemBarsBehavior
    val navigation = controller.isAppearanceLightNavigationBars
    val accessibility = content.importantForAccessibility
    val visibility = bar.visibility
    content.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    bar.visibility = View.INVISIBLE
    stage.addView(root, MATCH_PARENT, MATCH_PARENT)
    controller.run {
      systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
      isAppearanceLightNavigationBars = false
      hide(status)
    }
    return {
      stage.removeView(root)
      bar.visibility = visibility
      content.importantForAccessibility = accessibility
      controller.run {
        systemBarsBehavior = behavior
        isAppearanceLightNavigationBars = navigation
        if (showStatus) {
          show(status)
        }
      }
    }
  }
}
