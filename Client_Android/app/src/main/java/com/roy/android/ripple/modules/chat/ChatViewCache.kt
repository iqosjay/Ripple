package com.roy.android.ripple.modules.chat

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.os.Looper
import android.os.MessageQueue
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.modules.chat.message.ChatBubble
import com.roy.android.ripple.modules.chat.message.ChatMessageAdapter
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

// Scoped to one dialog list and its themed context. Never retain bound rows or read messages here.
internal class ChatViewCache : MessageQueue.IdleHandler {
  private val incoming = ArrayDeque<ChatMessageAdapter.Holder>()
  private val outgoing = ArrayDeque<ChatMessageAdapter.Holder>()
  private val buttons = ArrayDeque<MaterialButton>()
  private var editor: AppCompatEditText? = null
  private var source: RecyclerView? = null
  private val schedule = Runnable {
    if (null != source) {
      Looper.myQueue().addIdleHandler(this)
    }
  }

  fun start(list: RecyclerView) {
    if (list === source) {
      return
    }
    stop()
    source = list
    list.postOnAnimation(schedule)
  }

  fun stop() {
    source?.removeCallbacks(schedule)
    source = null
    Looper.myQueue().removeIdleHandler(this)
  }

  override fun queueIdle(): Boolean {
    val list = source ?: return false
    val context = list.context
    // Never run a batch inside one idle callback or compete with a drag.
    when {
      !list.isShown || !list.isAttachedToWindow          -> {
        source = null
        return false
      }
      RecyclerView.SCROLL_STATE_IDLE != list.scrollState -> Unit
      null == editor                                     -> editor = AppCompatEditText(context)
      2 > buttons.size                                   -> buttons.addLast(newButton(context))
      6 > incoming.size || 6 > outgoing.size             -> {
        val mine = incoming.size > outgoing.size
        val rows = if (mine) { outgoing } else { incoming }
        rows.addLast(createRow(context, list.layoutDirection, mine))
      }
      else                                               -> return false
    }
    list.postOnAnimation(schedule)
    return false
  }

  fun input(context: Context): AppCompatEditText {
    val cached = editor
    editor = null
    return cached ?: AppCompatEditText(context)
  }

  private fun newButton(context: Context) = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle)

  fun button(context: Context) = buttons.removeFirstOrNull() ?: newButton(context)

  fun row(parent: ViewGroup, mine: Boolean): ChatMessageAdapter.Holder {
    val rows = if (mine) { outgoing } else { incoming }
    return rows.removeFirstOrNull() ?: createRow(parent.context, parent.layoutDirection, mine)
  }

  private fun createRow(context: Context, direction: Int, mine: Boolean): ChatMessageAdapter.Holder {
    val colors = context.palette()
    val ink = if (mine) { colors.onPrimaryContainer } else { colors.text }
    val muted = colors.muted
    val date = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodySmall)
      this.setTextColor(muted)
      this.gravity = Gravity.CENTER
      this.setPadding(0, 12.dpi, 0, 12.dpi)
    }
    val photo = ImageView(context).apply {
      this.isVisible = false
      this.scaleType = ImageView.ScaleType.CENTER_CROP
      this.background = GradientDrawable().apply {
        this.setColor(colors.containerHigh)
        this.cornerRadius = 12.dpf
      }
      this.clipToOutline = true
    }
    val message = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
      this.setTextColor(ink)
      this.maxWidth = 440.dpi
      this.setTextIsSelectable(true)
    }
    val stamp = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelSmall)
      this.setTextColor(muted)
      this.maxLines = 2
      this.ellipsize = TextUtils.TruncateAt.END
      this.isVisible = false
    }
    val receipt = if (mine) { ImageView(context) } else { null }
    val bubble = ChatBubble(context).apply {
      // Actionable descendants own their labels and selection. The bubble only catches padding taps.
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      this.elevation = 1.dpf
      this.background = GradientDrawable().apply {
        this.setColor(if (mine) { colors.primaryContainer } else { colors.containerLowest })
        val radius = 16.dpf
        val tail = 4.dpf
        val right = mine == (View.LAYOUT_DIRECTION_LTR == direction)
        val leftRadius = if (right) { radius } else { tail }
        val rightRadius = if (right) { tail } else { radius }
        this.cornerRadii = floatArrayOf(radius, radius, radius, radius, rightRadius, rightRadius, leftRadius, leftRadius)
      }
      this.content(photo, message, receipt)
    }
    val content = if (mine) {
      LinearLayout(context).apply {
        // The retry wrapper is tight around the outgoing bubble. Let its shadow reach the row margins.
        this.clipChildren = false
        this.clipToPadding = false
        this.gravity = Gravity.CENTER_VERTICAL or Gravity.END
        this.addView(bubble, WRAP_CONTENT, WRAP_CONTENT)
      }
    } else {
      bubble
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.clipChildren = false
      this.orientation = LinearLayout.VERTICAL
      this.addView(date, MATCH_PARENT, WRAP_CONTENT)
      this.addView(content, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = if (mine) { Gravity.END } else { Gravity.START }
        // Row padding clips the elevation shadow. Margins keep it inside the drawable area.
        this.topMargin = 6.dpi
        this.bottomMargin = 4.dpi
        this.marginStart = if (mine) { 60.dpi } else { 12.dpi }
        this.marginEnd = if (mine) { 12.dpi } else { 60.dpi }
      })
      this.addView(stamp, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = if (mine) { Gravity.END } else { Gravity.START }
        this.marginStart = 16.dpi
        this.marginEnd = 16.dpi
        this.bottomMargin = 4.dpi
      })
    }
    return ChatMessageAdapter.Holder(root, bubble, date, photo, message, stamp, receipt)
  }
}
