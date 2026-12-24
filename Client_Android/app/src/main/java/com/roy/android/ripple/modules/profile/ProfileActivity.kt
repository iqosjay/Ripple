package com.roy.android.ripple.modules.profile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.res.ColorStateList
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.ProfileAvatar

internal class ProfileActivity(userId: Int, private val self: Boolean = false) : BaseActivity<ProfilePresenter>() {
  override val route = RippleRoutes.profile(userId)
  override val presenter = ProfilePresenter(userId)
  override val titleRes = R.string.profile_title

  override fun createBody(): View {
    val colors = context.palette()
    val nickname = presenter.nickname(context, self)
    val avatar = AvatarView(context).apply {
      this.bind(presenter.userId, nickname)
    }
    val name = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Headline5)
      this.setTextColor(colors.text)
      this.gravity = Gravity.CENTER
      this.text = nickname ?: context.getString(R.string.profile_name_unavailable)
    }
    val identifier = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(colors.muted)
      this.gravity = Gravity.CENTER
      this.text = context.getString(R.string.drawer_user_id, presenter.userId.toString())
    }
    val copy = MaterialButton(context, null, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply {
      this.setText(R.string.profile_copy_id)
      this.setTextColor(colors.actionText)
      this.strokeColor = ColorStateList.valueOf(colors.actionIcon)
      this.setOnClickListener { copyId() }
    }
    val details = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER_HORIZONTAL
      this.setPadding(24.dpi, 40.dpi, 24.dpi, 24.dpi)
      this.addView(avatar, 96.dpi, 96.dpi)
      this.addView(name, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { this.topMargin = 16.dpi })
      this.addView(identifier, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { this.topMargin = 4.dpi })
      this.addView(copy, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.topMargin = 20.dpi })
    }
    return ScrollView(context).apply {
      this.setBackgroundColor(colors.background)
      this.addView(details, MATCH_PARENT, WRAP_CONTENT)
      actionbar.profileAvatar = ProfileAvatar(presenter.userId, this, avatar)
    }
  }

  override fun onStop() {
    // ActivityLayout removes the outgoing view before the bar receives the pop event.
    actionbar.profileAvatar?.captureReturn()
  }

  private fun copyId() {
    val clipboard = context.getSystemService(ClipboardManager::class.java) ?: return
    clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.profile_id), presenter.userId.toString()))
    // Android 13 and later already display the system clipboard confirmation.
    if (Build.VERSION_CODES.TIRAMISU > Build.VERSION.SDK_INT) {
      Toast.makeText(context, R.string.profile_copied, Toast.LENGTH_SHORT).show()
    }
  }
}
