package com.roy.android.ripple.modules.main

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.graphics.ColorUtils
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.widgets.RequestBadge
import com.roy.android.ripple.modules.profile.ProfilePresenter
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.theme.DayNightDrawable
import com.roy.android.ripple.modules.theme.RipplePalette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView

internal enum class DrawerEntry(val label: Int = 0, val icon: Int = 0, val divider: Boolean = false) {
  HEADER,
  THEME(R.string.drawer_theme, R.drawable.ic_drawer_theme),
  CONTACTS(R.string.chat_contacts, R.drawable.ic_contacts),
  REQUESTS(R.string.contact_strangers, R.drawable.ic_contact_new),
  SETTINGS(R.string.settings_title, R.drawable.ic_settings),
  ABOUT(R.string.drawer_about, R.drawable.ic_drawer_about, true),
  LICENSES(R.string.drawer_licenses, R.drawable.ic_drawer_licenses),
  LOGOUT(R.string.chat_logout, R.drawable.ic_drawer_logout, true)
}

internal class MainDrawerAdapter(
  private val account: Int,
  private val colors: RipplePalette
) : BaseListAdapter<DrawerEntry, MainDrawerAdapter.Holder>({ it }) {
  var onOpenProfile: ((Int) -> Unit)? = null
  var onSelect: ((DrawerEntry, View) -> Unit)? = null
  private var current: UserProfile? = null

  class Holder(
    root: View,
    val button: View,
    val badge: RequestBadge? = null,
    val avatar: AvatarView? = null,
    val bindProfile: ((UserProfile?) -> Unit)? = null
  ) : RecyclerView.ViewHolder(root)

  fun updateProfile(profile: UserProfile?) {
    if (current !== profile) {
      current = profile
      notifyItemChanged(DrawerEntry.HEADER.ordinal)
    }
  }

  private var requests = 0

  fun updateRequests(count: Int) {
    if (requests != count) {
      requests = count
      val index = currentList.indexOf(DrawerEntry.REQUESTS)
      if (0 <= index) {
        notifyItemChanged(index)
      }
    }
  }

  init {
    submitList(DrawerEntry.entries)
  }

  // Each entry has fixed artwork and spacing for the lifetime of this account and palette.
  override fun getItemViewType(position: Int) = getItem(position).ordinal

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val item = DrawerEntry.entries[viewType]
    val holder = if (DrawerEntry.HEADER == item) { header(parent.context) } else { action(parent.context, item) }
    holder.itemView.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
    return holder
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val item = getItem(position)
    holder.bindProfile?.invoke(current)
    holder.badge?.show(requests)
    holder.button.setOnClickListener { onSelect?.invoke(item, it) }
    holder.button.isClickable = null != onSelect
  }

  private fun header(context: Context): Holder {
    val ink = colors.onSecondaryContainer
    val name = ProfilePresenter(account).nickname(context, self = true)
    val scene = ImageView(context).apply {
      this.scaleType = ImageView.ScaleType.FIT_XY
      this.setImageResource(R.drawable.drawer_landscape)
      this.setColorFilter(colors.onSecondaryContainer)
      this.alpha = .12f
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val avatar = AvatarView(context)
    val nickname = TextView(context).apply {
      this.maxLines = 1
      this.ellipsize = TextUtils.TruncateAt.END
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleLarge)
      this.setTextColor(ink)
    }
    val accountLabel = TextView(context).apply {
      this.text = context.getString(R.string.drawer_user_id, account.toString())
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setTextColor(ink)
    }
    val profile = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPaddingRelative(28.dpi, 16.dpi, 64.dpi, 16.dpi)
      this.addView(avatar, 68.dpi, 68.dpi)
      this.addView(nickname, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = 12.dpi
      })
      this.addView(accountLabel, MATCH_PARENT, WRAP_CONTENT)
    }
    val toggle = AppCompatImageButton(context).apply {
      this.id = R.id.drawer_mode
      this.scaleType = ImageView.ScaleType.CENTER
      this.setImageDrawable(DayNightDrawable(colors.dark))
      this.setColorFilter(ink)
      this.contentDescription = context.getString(if (colors.dark) { R.string.drawer_to_day } else { R.string.drawer_to_night })
      this.setBackgroundResource(ripple(context, android.R.attr.selectableItemBackgroundBorderless))
    }
    val root = FrameLayout(context).apply {
      this.minimumHeight = 176.dpi
      this.setBackgroundColor(colors.secondaryContainer)
      this.addView(scene, MATCH_PARENT, MATCH_PARENT)
      this.addView(profile, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
      this.addView(toggle, FrameLayout.LayoutParams(48.dpi, 48.dpi, Gravity.TOP or Gravity.END).apply {
        this.marginEnd = 8.dpi
        this.topMargin = 12.dpi
      })
    }
    return Holder(root, toggle, avatar = avatar) { user ->
      val display = user?.name ?: name ?: context.getString(R.string.profile_name_unavailable)
      nickname.text = display
      avatar.bind(account, display, user?.photo) { onOpenProfile?.invoke(account) }
    }
  }

  private fun action(context: Context, item: DrawerEntry): Holder {
    val icon = AppCompatResources.getDrawable(context, item.icon)?.mutate()?.apply {
      this.setTint(colors.actionIcon)
    }
    val button = TextView(context).apply {
      this.setText(item.label)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelLarge)
      this.setTextColor(colors.text)
      this.setCompoundDrawablesRelativeWithIntrinsicBounds(icon, null, null, null)
      this.compoundDrawablePadding = 12.dpi
      this.setPaddingRelative(28.dpi, 8.dpi, 28.dpi, 8.dpi)
      this.minimumHeight = 56.dpi
      this.gravity = Gravity.CENTER_VERTICAL
      this.isFocusable = true
      val mask = GradientDrawable().apply {
        this.cornerRadius = 28.dpf
        this.setColor(android.graphics.Color.WHITE)
      }
      val ripple = ColorStateList.valueOf(ColorUtils.setAlphaComponent(colors.text, 31))
      this.background = RippleDrawable(ripple, null, android.graphics.drawable.InsetDrawable(mask, 12.dpi, 0, 12.dpi, 0))
    }
    if (DrawerEntry.REQUESTS == item) {
      val badge = RequestBadge(context)
      val frame = FrameLayout(context).apply {
        this.addView(button, MATCH_PARENT, WRAP_CONTENT)
        this.addView(badge, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER_VERTICAL or Gravity.END).apply {
          this.marginEnd = 20.dpi
        })
      }
      return Holder(frame, button, badge)
    }
    val row = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      if (item.divider) {
        val rule = View(context).apply {
          this.setBackgroundColor(colors.outlineVariant)
        }
        this.addView(rule, LinearLayout.LayoutParams(MATCH_PARENT, 1.dpi).apply {
          this.setMargins(28.dpi, 8.dpi, 28.dpi, 8.dpi)
        })
      }
      this.addView(button, MATCH_PARENT, WRAP_CONTENT)
    }
    return Holder(row, button)
  }

  private fun ripple(context: Context, attribute: Int): Int {
    val value = TypedValue()
    context.theme.resolveAttribute(attribute, value, true)
    return value.resourceId
  }
}
