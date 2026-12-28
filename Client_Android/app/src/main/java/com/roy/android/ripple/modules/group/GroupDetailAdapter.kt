package com.roy.android.ripple.modules.group

import android.graphics.Bitmap
import android.graphics.Typeface
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.view.ViewCompat
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.materialswitch.MaterialSwitch
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView

internal class GroupDetailAdapter :
  BaseListAdapter<GroupRow, GroupDetailAdapter.Holder>({ it.key }) {
  private enum class Kind {
    HEADER, STATUS, MUTE, SECTION, MEMBER, APPLICANT, EXIT
  }

  var onSelect: ((GroupRow) -> Unit)? = null

  class Holder(
    val root: LinearLayout,
    val title: TextView,
    val subtitle: TextView?,
    val avatar: AvatarView?,
    val toggle: MaterialSwitch?,
    val description: TextView?
  ) : RecyclerView.ViewHolder(root)

  override fun getItemViewType(position: Int) = when (getItem(position)) {
    is GroupRow.Header    -> Kind.HEADER.ordinal
    GroupRow.Edit         -> Kind.STATUS.ordinal
    is GroupRow.Status    -> Kind.STATUS.ordinal
    is GroupRow.Mute      -> Kind.MUTE.ordinal
    is GroupRow.Section   -> Kind.SECTION.ordinal
    is GroupRow.Member    -> Kind.MEMBER.ordinal
    is GroupRow.Applicant -> Kind.APPLICANT.ordinal
    is GroupRow.Exit      -> Kind.EXIT.ordinal
  }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val kind = Kind.entries[viewType]
    val context = parent.context
    val colors = context.palette()
    val header = Kind.HEADER == kind
    val member = Kind.MEMBER == kind
    val title = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleMedium)
      this.setTextColor(colors.text)
      this.maxLines = 2
      this.ellipsize = TextUtils.TruncateAt.END
    }
    val subtitle = if (member) {
      null
    } else {
      TextView(context).apply {
        this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
        this.setTextColor(colors.muted)
        this.setPadding(0, 4.dpi, 0, 0)
      }
    }
    val avatar = if (header || member || Kind.APPLICANT == kind) { AvatarView(context) } else { null }
    val description = if (header) {
      TextView(context).apply {
        this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
        this.setTextColor(colors.text)
        this.setPadding(0, 16.dpi, 0, 0)
        this.gravity = Gravity.START
      }
    } else {
      null
    }
    val toggle = if (Kind.MUTE == kind) {
      MaterialSwitch(context).apply {
        this.isClickable = false
        this.isFocusable = false
        this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      }
    } else {
      null
    }
    val text = if (member) {
      null
    } else {
      LinearLayout(context).apply {
        this.orientation = LinearLayout.VERTICAL
        this.addView(title, MATCH_PARENT, WRAP_CONTENT)
        this.addView(subtitle, MATCH_PARENT, WRAP_CONTENT)
        if (!header && null != avatar) {
          this.setPaddingRelative(16.dpi, 0, 0, 0)
        }
      }
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.minimumHeight = 56.dpi
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 12.dpi)
      this.gravity = Gravity.CENTER_VERTICAL
      this.setBackgroundColor(colors.surface)
      val ripple = TypedValue()
      if (context.theme.resolveAttribute(android.R.attr.selectableItemBackground, ripple, true)) {
        this.foreground = AppCompatResources.getDrawable(context, ripple.resourceId)
      }
      if (member) {
        this.orientation = LinearLayout.VERTICAL
        this.gravity = Gravity.CENTER_HORIZONTAL
        this.setPadding(4.dpi, 12.dpi, 4.dpi, 8.dpi)
        this.addView(avatar, 48.dpi, 48.dpi)
        title.let {
          it.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelLarge)
          it.maxLines = 1
          it.gravity = Gravity.CENTER
          it.setPadding(0, 8.dpi, 0, 0)
        }
        this.addView(title, MATCH_PARENT, WRAP_CONTENT)
      } else if (header) {
        this.orientation = LinearLayout.VERTICAL
        this.gravity = Gravity.CENTER_HORIZONTAL
        this.setPadding(16.dpi, 24.dpi, 16.dpi, 20.dpi)
        this.addView(avatar, 80.dpi, 80.dpi)
        this.addView(text, MATCH_PARENT, WRAP_CONTENT)
        this.addView(description, MATCH_PARENT, WRAP_CONTENT)
      } else {
        avatar?.let { this.addView(it, 48.dpi, 48.dpi) }
        this.addView(text, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        toggle?.let { this.addView(it, WRAP_CONTENT, WRAP_CONTENT) }
      }
    }
    when (kind) {
      Kind.HEADER  -> {
        title.let {
          it.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleLarge)
          it.setTextColor(colors.text)
          it.gravity = Gravity.CENTER
          it.setPadding(0, 12.dpi, 0, 0)
        }
        subtitle?.gravity = Gravity.CENTER
      }
      Kind.SECTION -> {
        title.let {
          it.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleSmall)
          it.setTextColor(colors.actionText)
        }
        root.setBackgroundColor(colors.background)
        ViewCompat.setAccessibilityHeading(root, true)
      }
      Kind.EXIT    -> {
        title.setTextColor(colors.error)
        (root.layoutParams as RecyclerView.LayoutParams).topMargin = 12.dpi
      }
      else         -> Unit
    }
    return Holder(root, title, subtitle, avatar, toggle, description)
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.root.context
    holder.run {
      val available = when (row) {
        is GroupRow.Header    -> {
          EmojiText.show(title, row.name.ifBlank { context.getString(R.string.group_details) })
          avatar?.bind(-row.groupId, row.name, row.photo)
          description?.let {
            it.isVisible = row.description.isNotBlank()
            EmojiText.show(it, row.description)
          }
          val id = context.getString(R.string.public_id, row.groupId.toString())
          subtitle?.text = when (row.policy) {
            GroupJoinPolicy.OPEN     -> context.getString(R.string.group_copy_id, id)
            GroupJoinPolicy.APPROVAL -> context.getString(R.string.group_policy_approval, id)
            GroupJoinPolicy.UNKNOWN  -> id
          }
          GroupJoinPolicy.UNKNOWN != row.policy
        }
        GroupRow.Edit         -> {
          title.setText(R.string.group_edit)
          subtitle?.setText(R.string.group_edit_hint)
          true
        }
        is GroupRow.Status    -> {
          title.setText(row.message)
          subtitle?.text = if (row.retry) { context.getString(R.string.group_retry) } else { null }
          row.retry
        }
        is GroupRow.Mute      -> {
          title.setText(R.string.group_mute)
          subtitle?.setText(R.string.group_mute_hint)
          toggle?.let {
            it.isChecked = row.muted
            it.isEnabled = !row.busy
          }
          val state = if (row.muted) { R.string.group_muted } else { R.string.group_unmuted }
          ViewCompat.setStateDescription(root, context.getString(state))
          !row.busy
        }
        is GroupRow.Section   -> {
          title.text = context.getString(row.title, row.count)
          false
        }
        is GroupRow.Applicant -> {
          person(row.request.userId, row.request.nickname)
          subtitle?.setText(R.string.group_review)
          !row.busy
        }
        is GroupRow.Member    -> {
          person(row.person.userId, row.displayName, row.photo)
          val owner = GroupRole.OWNER == row.person.role
          val colors = context.palette()
          title.setTextColor(if (owner) { colors.primary } else { colors.text })
          title.setTypeface(title.typeface, if (owner) { Typeface.BOLD } else { Typeface.NORMAL })
          val role = when (row.person.role) {
            GroupRole.OWNER   -> R.string.group_owner
            GroupRole.MEMBER  -> R.string.group_member
            GroupRole.UNKNOWN -> R.string.group_member_unknown
          }
          val description = if (row.self) {
            context.getString(R.string.group_self, context.getString(role))
          } else {
            context.getString(role)
          }
          ViewCompat.setStateDescription(root, description)
          true
        }
        is GroupRow.Exit      -> {
          title.setText(if (row.owner) { R.string.group_dissolve } else { R.string.group_leave })
          !row.busy
        }
      }
      subtitle?.let { it.isVisible = !it.text.isNullOrEmpty() }
      root.let {
        val clickable = available && null != onSelect
        it.setOnClickListener(if (clickable) { View.OnClickListener { onSelect?.invoke(row) } } else { null })
        it.isClickable = clickable
        it.isFocusable = clickable
      }
    }
  }

  private fun Holder.person(userId: Int, nickname: String, photo: Bitmap? = null) {
    val name = nickname.takeIf { it.isNotBlank() }
    avatar?.bind(userId, name, photo)
    EmojiText.show(title, name ?: title.context.getString(R.string.public_id, userId.toString()))
  }
}
