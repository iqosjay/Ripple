package com.roy.android.ripple.modules.notifications

import android.graphics.Rect
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

// Overlay the current screen without shifting a conversation or exposing a verification code.
internal class SecurityBanner {
  private var visible: View? = null
  private val expiry = Runnable {
    visible?.let { banner ->
      banner.animate().alpha(0f).translationY(-24.dpf).setDuration(160L).withEndAction {
        if (banner === visible) {
          dismiss()
        }
      }.start()
    }
  }

  fun show(stage: FrameLayout, content: View, open: () -> Unit) {
    dismiss()
    val context = content.context
    val colors = context.palette()
    val bounds = Rect()
    stage.offsetDescendantRectToMyCoords(content, bounds)
    val banner = rippleButton(context).apply {
      this.setText(R.string.notice_request)
      this.setIconResource(R.drawable.ic_notice_shield)
      this.setBackgroundColor(colors.primaryContainer)
      this.setTextColor(colors.onPrimaryContainer)
      this.iconTint = android.content.res.ColorStateList.valueOf(colors.onPrimaryContainer)
      this.maxWidth = 480.dpi
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      this.setOnClickListener {
        dismiss()
        open()
      }
    }
    visible = banner
    stage.addView(banner, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply {
      this.setMargins(12.dpi, bounds.top + 8.dpi, 12.dpi, 0)
    })
    banner.let {
      it.alpha = 0f
      it.translationY = -36.dpf
      it.animate().alpha(1f).translationY(0f).setDuration(220L).start()
      it.postDelayed(expiry, 6500L)
    }
  }

  fun dismiss() {
    val banner = visible ?: return
    visible = null
    banner.removeCallbacks(expiry)
    banner.animate().cancel()
    (banner.parent as? FrameLayout)?.removeView(banner)
  }
}
