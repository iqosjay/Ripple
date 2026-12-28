package com.roy.android.ripple.modules.chat.message

import android.graphics.Bitmap
import android.graphics.Rect
import android.view.Gravity
import android.view.TouchDelegate
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.doOnLayout
import androidx.core.view.isVisible
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import java.util.TimeZone

// A sender may appear many times in the same room. Never return to a different
// message by the same person after pagination, a new burst or holder recycling.
internal data class SenderAnchor(val message: Long, val user: Int) {
  fun position(rows: List<ChatMessage>, zone: TimeZone): Int? {
    val index = rows.binarySearch { if (0L > it.id) { 1 } else { it.id.compareTo(message) } }
    if (0 > index || rows[index].sender != user || !showMessageTime(rows[index], rows.getOrNull(index + 1), zone)) {
      return null
    }
    return rows.lastIndex - index
  }
}

// Decorate only the incoming group footer. The timestamp retains its existing
// accessibility, localization and grouping rules for every media type.
internal class GroupSenderStamp(label: TextView) {
  private val context = label.context
  private val line = LinearLayout(context)
  val avatar = AvatarView(context)
  private var bound: SenderAnchor? = null

  init {
    val root = label.parent as LinearLayout
    root.removeView(label)
    val target = FrameLayout(context).apply {
      this.addView(avatar, FrameLayout.LayoutParams(28.dpi, 28.dpi, Gravity.CENTER))
      this.doOnLayout { view ->
        view.touchDelegate = TouchDelegate(Rect(0, 0, view.width, view.height), avatar)
      }
    }
    line.run {
      gravity = Gravity.CENTER_VERTICAL
      addView(target, 48.dpi, 48.dpi)
      addView(label, WRAP_CONTENT, WRAP_CONTENT)
    }
    root.addView(line, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
      this.marginStart = 2.dpi
      this.marginEnd = 16.dpi
    })
  }

  fun bind(anchor: SenderAnchor, name: String, photo: Bitmap?, open: (SenderAnchor, AvatarView) -> Unit) {
    line.isVisible = true
    if (anchor != bound) {
      avatar.alpha = 1f
    }
    bound = anchor
    avatar.bind(anchor.user, name, photo) {
      if (anchor == bound) {
        open(anchor, avatar)
      }
    }
  }

  fun hide() {
    bound = null
    line.isVisible = false
    avatar.clearProfileAction()
  }

  fun find(anchor: SenderAnchor) = avatar.takeIf { anchor == bound && line.isVisible }
}
