package com.roy.android.ripple.modules.profile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.DialogInterface
import android.content.res.ColorStateList
import android.net.Uri
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.view.isVisible
import com.google.android.material.button.MaterialButton
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatAttachment
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.chat.demoPeer
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.ProfileAvatar
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal interface ProfilePicker {
  fun chooseAvatar()
}

internal class ProfileActivity(userId: Int, private val chat: ChatPresenter) : BaseActivity<ProfilePresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.profile(userId)
  override val presenter = ProfilePresenter(userId)
  override val titleRes = R.string.profile_title
  private val self = userId == chat.userId
  private val editable = self && null != demoPeer(userId)
  private val scope = MainScope()
  private var editing: Job? = null
  private var started = false
  private var selected: Uri? = null
  private var current = chat.profile(userId)
  private lateinit var avatar: AvatarView
  private lateinit var name: TextView
  private lateinit var status: TextView
  private lateinit var nicknameButton: MaterialButton
  private lateinit var photoButton: MaterialButton
  private lateinit var removeButton: MaterialButton

  override fun createBody(): View {
    val colors = context.palette()
    val nickname = current?.name ?: presenter.nickname(context, self)
    avatar = AvatarView(context).apply {
      this.bind(presenter.userId, nickname, current?.photo)
    }
    name = TextView(context).apply {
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
    status = TextView(context).apply {
      this.setTextColor(colors.muted)
      this.gravity = Gravity.CENTER
      this.isVisible = false
    }
    val copy = button(R.string.profile_copy_id, ::copyId)
    val details = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER_HORIZONTAL
      this.setPadding(24.dpi, 40.dpi, 24.dpi, 24.dpi)
      this.addView(avatar, 96.dpi, 96.dpi)
      this.addView(name, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { this.topMargin = 16.dpi })
      this.addView(identifier, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { this.topMargin = 4.dpi })
      this.addView(copy, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.topMargin = 20.dpi })
      if (editable) {
        nicknameButton = button(R.string.profile_edit_name) { edit { editNickname() } }
        photoButton = button(R.string.profile_change_photo) { (context.themeHost() as ProfilePicker).chooseAvatar() }
        removeButton = button(R.string.profile_remove_photo) { edit { removeAvatar() } }
        this.addView(nicknameButton, WRAP_CONTENT, WRAP_CONTENT)
        this.addView(photoButton, WRAP_CONTENT, WRAP_CONTENT)
        this.addView(removeButton, WRAP_CONTENT, WRAP_CONTENT)
      }
      this.addView(status, MATCH_PARENT, WRAP_CONTENT)
    }
    return ScrollView(context).apply {
      this.setBackgroundColor(colors.background)
      this.addView(details, MATCH_PARENT, WRAP_CONTENT)
      actionbar.profileAvatar = ProfileAvatar(presenter.userId, this, avatar)
    }
  }

  private fun button(label: Int, click: () -> Unit) = MaterialButton(
    context, null, com.google.android.material.R.attr.materialButtonOutlinedStyle
  ).apply {
    val palette = context.palette()
    this.setText(label)
    this.setTextColor(palette.actionText)
    this.strokeColor = ColorStateList.valueOf(palette.actionIcon)
    this.setOnClickListener { click() }
  }

  override fun onStart() {
    started = true
    chat.attach(this)
    chat.refreshProfile(presenter.userId)
    selected?.let(::receiveAvatar)
  }

  override fun onStop() {
    started = false
    chat.detach(this)
    editing?.cancel()
    editing = null
    // ActivityLayout removes the outgoing view before the bar receives the pop event.
    actionbar.profileAvatar?.captureReturn()
  }

  override fun onDestroy() {
    scope.cancel()
  }

  override fun render(state: ChatState) {
    val profiles = state.profiles
    val user = profiles.entries[presenter.userId]
    if (current !== user) {
      current = user
      val display = user?.name ?: presenter.nickname(context, self)
      name.text = display ?: context.getString(R.string.profile_name_unavailable)
      avatar.bind(presenter.userId, display, user?.photo)
    }
    if (!editable) {
      return
    }
    val enabled = state.online && (profiles.available ?: false) && !profiles.saving && null != user
    nicknameButton.isEnabled = enabled
    photoButton.isEnabled = enabled
    removeButton.let {
      it.isEnabled = enabled
      it.isVisible = user?.data?.hasAvatar() ?: false
    }
    val label = when {
      !state.online || null == profiles.available -> R.string.chat_connecting
      !profiles.available                         -> R.string.profile_server_update
      profiles.saving                             -> R.string.profile_saving
      null == user                                -> R.string.profile_name_unavailable
      else                                        -> profiles.error
    }
    status.let {
      it.isVisible = 0 != label
      if (0 != label) {
        it.setText(label)
      }
    }
  }

  private fun edit(block: suspend () -> Unit) {
    if (!editable || !started || (editing?.isActive ?: false)) {
      return
    }
    editing = scope.launch { block() }
  }

  private fun save(nickname: String? = null, photo: ByteArray? = null) {
    if (!chat.updateProfile(presenter.userId, nickname, photo)) {
      Toast.makeText(context, R.string.profile_update_failed, Toast.LENGTH_SHORT).show()
    }
  }

  fun receiveAvatar(uri: Uri) {
    if (!editable) {
      return
    }
    // The host can dispatch the picker result before starting the restored virtual activity.
    if (!started) {
      selected = uri
      return
    }
    selected = null
    edit {
      val resolver = context.applicationContext.contentResolver
      val attachment = try {
        withContext(Dispatchers.IO) { ChatAttachment.readAvatar(resolver, uri) }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        Toast.makeText(context, R.string.media_invalid, Toast.LENGTH_SHORT).show()
        return@edit
      }
      val image = AvatarView(context).apply {
        this.bind(presenter.userId, current?.name, attachment.preview)
      }
      val preview = FrameLayout(context).apply {
        this.addView(image, FrameLayout.LayoutParams(144.dpi, 144.dpi, Gravity.CENTER))
        this.setPadding(0, 16.dpi, 0, 16.dpi)
      }
      val result = MaterialAlertDialogBuilder(context, R.style.DrawerDialog)
        .setTitle(R.string.profile_change_photo)
        .setView(preview)
        .await(R.string.profile_save)
      if (DialogInterface.BUTTON_POSITIVE == result) {
        save(photo = attachment.data)
      }
    }
  }

  private suspend fun removeAvatar() {
    val result = MaterialAlertDialogBuilder(context, R.style.DrawerDialog)
      .setTitle(R.string.profile_remove_confirmation)
      .await(R.string.profile_remove_photo)
    if (DialogInterface.BUTTON_POSITIVE == result) {
      save(photo = byteArrayOf())
    }
  }

  private suspend fun editNickname() {
    val original = current?.name ?: return
    val input = AppCompatEditText(context).apply {
      this.setSingleLine()
      this.setText(original)
      this.setSelection(original.length)
      this.hint = context.getString(R.string.profile_edit_name)
    }
    val content = FrameLayout(context).apply {
      this.setPadding(24.dpi, 12.dpi, 24.dpi, 0)
      this.addView(input, MATCH_PARENT, WRAP_CONTENT)
    }
    val result = MaterialAlertDialogBuilder(context, R.style.DrawerDialog)
      .setTitle(R.string.profile_edit_name)
      .setView(content)
      .await(R.string.profile_save, input)
    val nickname = input.text.toString().trim()
    if (DialogInterface.BUTTON_POSITIVE == result && nickname != original) {
      save(nickname)
    }
  }

  private suspend fun MaterialAlertDialogBuilder.await(label: Int, input: AppCompatEditText? = null): Int {
    val host = context.themeHost()
    if (!started || host.isFinishing || host.isDestroyed) {
      return DialogInterface.BUTTON_NEGATIVE
    }
    val result = CompletableDeferred<Int>()
    val dialog = setPositiveButton(label, null)
      .setNegativeButton(android.R.string.cancel, null)
      .setOnDismissListener { result.complete(DialogInterface.BUTTON_NEGATIVE) }
      .create()
    if (null != input) {
      input.requestFocus()
      dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE)
    }
    dialog.show()
    dialog.getButton(DialogInterface.BUTTON_POSITIVE).setOnClickListener {
      if (null != input && !validNickname(input.text.toString().trim())) {
        input.error = context.getString(R.string.profile_invalid_name)
      } else {
        result.complete(DialogInterface.BUTTON_POSITIVE)
      }
    }
    try {
      return result.await()
    } finally {
      dialog.dismiss()
    }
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
