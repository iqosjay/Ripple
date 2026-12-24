package com.roy.android.ripple.modules.main

import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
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
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.graphics.ColorUtils
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.chat.demoName
import com.roy.android.ripple.modules.theme.DayNightDrawable
import com.roy.android.ripple.modules.theme.RipplePalette
import kotlin.math.roundToInt

internal fun Context.drawerDp(value: Int) = (value * resources.displayMetrics.density).roundToInt()

internal enum class DrawerEntry(val label: Int = 0, val icon: Int = 0, val divider: Boolean = false) {
  HEADER,
  THEME(R.string.drawer_theme, R.drawable.ic_drawer_theme),
  SETTINGS(R.string.settings_title, R.drawable.ic_settings),
  ABOUT(R.string.drawer_about, R.drawable.ic_drawer_about, true),
  LICENSES(R.string.drawer_licenses, R.drawable.ic_drawer_licenses),
  LOGOUT(R.string.chat_logout, R.drawable.ic_drawer_logout, true)
}

internal class MainDrawerAdapter(
  private val account: Int,
  private val colors: RipplePalette,
  private val select: (DrawerEntry, View) -> Unit
) : BaseListAdapter<DrawerEntry, MainDrawerAdapter.Holder>({ it }) {
  class Holder(root: View, val button: View) : RecyclerView.ViewHolder(root)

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
    holder.button.setOnClickListener { select(item, it) }
  }

  private fun header(context: Context): Holder {
    val ink = colors.text
    val name = context.getString(demoName(account))
    val scene = ImageView(context).apply {
      this.scaleType = ImageView.ScaleType.FIT_XY
      this.setImageResource(R.drawable.drawer_landscape)
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val avatar = TextView(context).apply {
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      this.gravity = Gravity.CENTER
      this.text = name.take(1)
      this.textSize = 26f
      this.setTextColor(colors.onAction)
      this.background = GradientDrawable().apply {
        this.shape = GradientDrawable.OVAL
        this.setColor(this@MainDrawerAdapter.colors.action)
      }
    }
    val nickname = TextView(context).apply {
      this.text = name
      this.textSize = 20f
      this.typeface = Typeface.DEFAULT_BOLD
      this.setTextColor(ink)
    }
    val accountLabel = TextView(context).apply {
      this.text = context.getString(R.string.drawer_user_id, account.toString())
      this.textSize = 14f
      this.setTextColor(ink)
    }
    val profile = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPaddingRelative(context.drawerDp(16), context.drawerDp(20), context.drawerDp(64), context.drawerDp(16))
      this.addView(avatar, context.drawerDp(64), context.drawerDp(64))
      this.addView(nickname, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = context.drawerDp(12)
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
      this.minimumHeight = context.drawerDp(176)
      this.setBackgroundColor(ColorUtils.blendARGB(colors.surface, 0xFFECD5A6.toInt(), if (colors.dark) { 0.06f } else { 0.2f }))
      this.addView(scene, MATCH_PARENT, MATCH_PARENT)
      this.addView(profile, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
      this.addView(toggle, FrameLayout.LayoutParams(context.drawerDp(48), context.drawerDp(48), Gravity.BOTTOM or Gravity.END).apply {
        this.marginEnd = context.drawerDp(8)
        this.bottomMargin = context.drawerDp(8)
      })
    }
    return Holder(root, toggle)
  }

  private fun action(context: Context, item: DrawerEntry): Holder {
    val icon = context.getDrawable(item.icon)?.mutate()?.apply {
      this.setTint(colors.actionIcon)
    }
    val button = TextView(context).apply {
      this.setText(item.label)
      this.textSize = 16f
      this.setTextColor(colors.text)
      this.setCompoundDrawablesRelativeWithIntrinsicBounds(icon, null, null, null)
      this.compoundDrawablePadding = context.drawerDp(32)
      this.setPaddingRelative(context.drawerDp(16), context.drawerDp(8), context.drawerDp(16), context.drawerDp(8))
      this.minimumHeight = context.drawerDp(56)
      this.gravity = Gravity.CENTER_VERTICAL
      this.isFocusable = true
      this.setBackgroundResource(ripple(context, android.R.attr.selectableItemBackground))
    }
    val row = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      if (item.divider) {
        val rule = View(context).apply {
          this.setBackgroundColor(ColorUtils.setAlphaComponent(colors.text, 30))
        }
        this.addView(rule, LinearLayout.LayoutParams(MATCH_PARENT, context.drawerDp(1)).apply {
          this.topMargin = context.drawerDp(8)
          this.bottomMargin = context.drawerDp(8)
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
