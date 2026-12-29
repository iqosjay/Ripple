package com.roy.android.ripple.modules.profile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.DialogInterface
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.content.res.AppCompatResources
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.graphics.drawable.toBitmap
import androidx.core.view.doOnLayout
import androidx.core.view.isVisible
import com.google.android.material.button.MaterialButton
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.chat.friendChat
import com.roy.android.ripple.modules.contacts.canSetRemark
import com.roy.android.ripple.modules.contacts.normalizeRemark
import com.roy.android.ripple.modules.media.ChatMediaPreview
import com.roy.android.ripple.modules.scan.QRCodeActivity
import com.roy.android.ripple.modules.scan.RippleCode
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.modules.theme.rippleEditor
import com.roy.android.ripple.modules.theme.rippleInput
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.MenuDrawable
import com.roy.android.ripple.widgets.ProfileAvatar
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal interface ProfilePicker {
  fun chooseAvatar()
}

internal enum class ProfileOrigin { DRAWER, CONTACTS, CHAT, GROUP }

internal class ProfileActivity(
  userId: Int,
  private val chat: ChatPresenter,
  private val origin: ProfileOrigin
) : BaseActivity<ProfilePresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.profile(userId)
  override val presenter = ProfilePresenter(userId)
  override val titleRes = R.string.profile_title
  // IDs must keep the same ungrouped ASCII digits when displayed and copied.
  private val idText = userId.toString()
  private val fromChat = ProfileOrigin.CHAT == origin
  private val self = userId == chat.userId
  private val session = chat.profileSession
  private val editable = self
  private val scope = MainScope()
  private var editing: Job? = null
  private var started = false
  private var current = chat.profile(userId)
  private lateinit var stage: FrameLayout
  private lateinit var profileBody: LinearLayout
  private var preview: ChatMediaPreview? = null
  private lateinit var avatar: AvatarView
  private lateinit var name: TextView
  private lateinit var publicNickname: TextView
  private lateinit var bio: TextView
  private lateinit var bioButton: MaterialButton
  private lateinit var gender: TextView
  private lateinit var genderButton: MaterialButton
  private var remarkButton: MaterialButton? = null
  private lateinit var status: TextView
  private lateinit var camera: FrameLayout
  private lateinit var nicknameButton: MaterialButton
  private var sendButton: MaterialButton? = null
  private lateinit var removeButton: MaterialButton

  fun qrCode() = if (self && presenter.userId == chat.userId) {
    QRCodeActivity(RippleCode(RippleCode.Kind.USER, presenter.userId), chat.activeAddress()).apply {
      this.accountEmail = { chat.accountEmail }
    }
  } else {
    null
  }

  override fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) {
      if (!consumeBack()) {
        finish()
      }
    }
  }

  fun consumeBack(): Boolean {
    val viewer = preview?.takeIf { it.root.isVisible } ?: return false
    viewer.dismiss()
    return true
  }

  private fun bindAvatar(display: String?) {
    val photo = current?.photo
    val available = 1 == presenter.userId || null != photo
    avatar.let {
      it.bind(presenter.userId, display, photo, if (available) { ::showAvatar } else { null })
      if (available) {
        it.contentDescription = context.getString(R.string.profile_view_photo)
      }
    }
  }

  private fun previewVisibility(visible: Boolean) {
    profileBody.importantForAccessibility = if (visible) {
      View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    } else {
      View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    }
    if (editable) {
      camera.visibility = if (visible) { View.INVISIBLE } else { View.VISIBLE }
    }
  }

  private fun showAvatar() {
    if (!started || (preview?.root?.isVisible ?: false)) {
      return
    }
    val id = presenter.userId
    val user = current
    val photo = if (1 == id) {
      AppCompatResources.getDrawable(context, R.mipmap.ic_ripple)?.toBitmap(512, 512)
    } else {
      user?.photo
    } ?: return
    val viewer = preview ?: ChatMediaPreview(context).also {
      it.onVisibility = ::previewVisibility
      preview = it
      stage.addView(it.root, MATCH_PARENT, MATCH_PARENT)
    }
    viewer.openAvatar(avatar, photo) {
      // Expand from the visible crop immediately and decode only the matching encrypted original.
      if (1 != id && null != user && user.thumbnail) {
        chat.history.photo(id, user.data.idAvatar, 512)
      } else {
        null
      }
    }
  }

  override fun createBody(): View {
    val colors = context.palette()
    val nickname = chat.contacts.friend(presenter.userId)?.remark?.takeIf { it.isNotEmpty() } ?: current?.name ?: publicName()
    avatar = AvatarView(context).apply {
      this.textSize = 36f
    }
    bindAvatar(nickname)
    name = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_HeadlineSmall)
      this.setTextColor(colors.text)
      this.gravity = Gravity.CENTER
      this.text = nickname ?: context.getString(R.string.profile_name_unavailable)
    }
    fun detail() = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setTextColor(colors.muted)
      this.gravity = Gravity.CENTER
      this.isVisible = false
    }
    publicNickname = detail()
    bio = detail()
    gender = detail()
    val portrait = FrameLayout(context).apply {
      this.addView(avatar, 108.dpi, 108.dpi)
    }
    if (editable) {
      val icon = ImageView(context).apply {
        this.setImageResource(R.drawable.ic_profile_camera)
        this.setColorFilter(colors.onAction)
        this.setPadding(8.dpi, 8.dpi, 8.dpi, 8.dpi)
        this.background = GradientDrawable().apply {
          this.shape = GradientDrawable.OVAL
          this.setColor(colors.action)
          this.setStroke(2.dpi, colors.surface)
        }
      }
      camera = FrameLayout(context).apply {
        this.contentDescription = context.getString(R.string.profile_change_photo)
        this.isFocusable = true
        this.addView(icon, FrameLayout.LayoutParams(36.dpi, 36.dpi, Gravity.BOTTOM or Gravity.END))
        // Center the scale on the badge, not the larger touch target.
        this.doOnLayout {
          it.pivotX = icon.left + icon.width / 2f
          it.pivotY = icon.top + icon.height / 2f
        }
        this.setOnClickListener { choosePhoto() }
      }
      portrait.addView(camera, FrameLayout.LayoutParams(48.dpi, 48.dpi, Gravity.BOTTOM or Gravity.END))
    }
    status = TextView(context).apply {
      this.setTextColor(colors.muted)
      this.gravity = Gravity.CENTER
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 12.dpi)
      this.isVisible = false
    }
    val identifier = TextView(context).apply {
      this.setTextColor(colors.text)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
      this.text = context.getString(R.string.public_id, idText)
    }
    val copy = ImageView(context).apply {
      this.setImageResource(R.drawable.ic_profile_copy)
      this.setColorFilter(colors.muted)
    }
    val row = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.setPaddingRelative(16.dpi, 16.dpi, 16.dpi, 16.dpi)
      this.addView(identifier, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(copy, 24.dpi, 24.dpi)
      this.isFocusable = true
      this.contentDescription = context.getString(R.string.profile_copy_id) + " " + idText
      val ripple = TypedValue()
      context.theme.resolveAttribute(android.R.attr.selectableItemBackground, ripple, true)
      this.setBackgroundResource(ripple.resourceId)
      this.setOnClickListener { copyId() }
    }
    fun divider() = View(context).apply {
      this.setBackgroundColor(colors.outlineVariant)
    }
    val details = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER_HORIZONTAL
      this.setPadding(0, 36.dpi, 0, 24.dpi)
      this.addView(portrait, WRAP_CONTENT, WRAP_CONTENT)
      this.addView(name, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.setMargins(20.dpi, 16.dpi, 20.dpi, 0)
      })
      this.addView(publicNickname, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.setMargins(20.dpi, 4.dpi, 20.dpi, 0)
      })
      this.addView(gender, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.setMargins(24.dpi, 8.dpi, 24.dpi, 0)
      })
      this.addView(bio, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.setMargins(24.dpi, 8.dpi, 24.dpi, 0)
      })
      this.addView(View(context), MATCH_PARENT, 24.dpi)
      this.addView(divider(), MATCH_PARENT, 1)
      this.addView(row, MATCH_PARENT, WRAP_CONTENT)
      if (self) {
        this.addView(divider(), MATCH_PARENT, 1)
        this.addView(button(R.string.qr_personal, R.drawable.ic_qr_code) { qrCode()?.let(::presentActivity) }, MATCH_PARENT, WRAP_CONTENT)
      }
      if (editable) {
        this.addView(divider(), MATCH_PARENT, 1)
        nicknameButton = button(R.string.profile_edit_name, R.drawable.ic_profile_edit) { edit { editNickname() } }
        removeButton = button(R.string.profile_remove_photo, R.drawable.ic_profile_remove) { edit { removeAvatar() } }
        this.addView(nicknameButton, MATCH_PARENT, WRAP_CONTENT)
        genderButton = button(R.string.profile_edit_gender, R.drawable.ic_profile_edit) { edit { editGender() } }
        this.addView(genderButton, MATCH_PARENT, WRAP_CONTENT)
        bioButton = button(R.string.profile_edit_bio, R.drawable.ic_profile_edit) { edit { editBio() } }
        this.addView(bioButton, MATCH_PARENT, WRAP_CONTENT)
        this.addView(removeButton, MATCH_PARENT, WRAP_CONTENT)
      }
      if (!self && 1 < presenter.userId) {
        val edit = button(R.string.contact_remark, R.drawable.ic_profile_edit, ::editRemark)
        edit.isVisible = false
        remarkButton = edit
        this.addView(edit, MATCH_PARENT, WRAP_CONTENT)
      }
      this.addView(status, MATCH_PARENT, WRAP_CONTENT)
    }
    val scroll = ScrollView(context).apply {
      this.addView(details, MATCH_PARENT, WRAP_CONTENT)
    }
    profileBody = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(scroll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      if (!self) {
        val send = rippleButton(context).apply {
          this.setText(R.string.profile_message)
          this.minHeight = 56.dpi
          this.isVisible = false
          this.setOnClickListener {
            // A chat-origin profile must not push a duplicate conversation onto the stack.
            if (fromChat) {
              finish()
            } else if (ProfileOrigin.CONTACTS == origin) {
              chat.friendChat(presenter.userId)?.let { target -> presentActivity(ChatActivity(chat, target)) }
            }
          }
        }
        sendButton = send
        this.addView(send, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
          this.setMargins(20.dpi, 8.dpi, 20.dpi, 16.dpi)
        })
      }
    }
    stage = FrameLayout(context).apply {
      this.addView(profileBody, MATCH_PARENT, MATCH_PARENT)
    }
    actionbar.profileAvatar = ProfileAvatar(presenter.userId, stage, if (editable) { camera } else { null }) { avatar }
    return stage
  }

  private fun publicName(): String? {
    val id = presenter.userId
    return presenter.nickname(context, self) ?: chat.contacts.found?.takeIf { it.data.id == id }?.name
      ?: chat.contacts.contacts.firstOrNull { it.id == id }?.profile?.nickname
      ?: chat.groups.threads.values.firstNotNullOfOrNull { it.members[id] }
  }

  private fun choosePhoto() {
    if (started && editable && camera.isEnabled) {
      (context.themeHost() as ProfilePicker).chooseAvatar()
    }
  }

  private fun button(label: Int, image: Int, click: () -> Unit) = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
    val colors = context.palette()
    this.setText(label)
    this.isAllCaps = false
    this.gravity = Gravity.START or Gravity.CENTER_VERTICAL
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
    this.setTextColor(colors.text)
    this.setPaddingRelative(16.dpi, 4.dpi, 16.dpi, 4.dpi)
    this.minHeight = 56.dpi
    this.setIconResource(image)
    this.iconSize = 24.dpi
    this.iconPadding = 16.dpi
    this.iconTint = ColorStateList.valueOf(colors.muted)
    this.setOnClickListener { click() }
  }

  override fun onStart() {
    started = true
    if (session !== chat.profileSession) {
      finish()
      return
    }
    chat.attach(this)
    chat.showProfile(presenter.userId)
  }

  override fun onStop() {
    started = false
    preview?.hide()
    actionbar.profileAvatar?.camera?.let {
      it.animate().cancel()
      it.scaleX = 1f
      it.scaleY = 1f
      it.isVisible = true
    }
    chat.detach(this)
    if (session === chat.profileSession) {
      chat.hideProfile(presenter.userId)
    }
    editing?.cancel()
    editing = null
    // ActivityLayout removes the outgoing view before the bar receives the pop event.
    if (ProfileOrigin.DRAWER != origin) {
      actionbar.profileAvatar?.captureReturn()
    }
  }

  override fun onDestroy() {
    preview?.close()
    preview = null
    scope.cancel()
  }

  override fun render(state: ChatState) {
    val profiles = state.profiles
    val user = profiles.entries[presenter.userId]
    val friend = chat.contacts.friend(presenter.userId)
    sendButton?.isVisible = fromChat || (ProfileOrigin.CONTACTS == origin && null != friend)
    val remark = friend?.remark?.takeIf { it.isNotEmpty() }
    val profile = listOfNotNull(
      user?.data,
      chat.contacts.contacts.firstOrNull { it.id == presenter.userId }?.profile,
      chat.contacts.found?.data?.takeIf { it.id == presenter.userId }
    ).maxByOrNull { it.revision }
    val original = profile?.nickname ?: publicName()
    gender.let {
      val value = profile?.gender.orEmpty()
      it.isVisible = null != profile && (self || value.isNotEmpty())
      val text = if (it.isVisible) {
        context.getString(R.string.profile_gender, value.ifEmpty { context.getString(R.string.profile_gender_empty) })
      } else {
        ""
      }
      if (it.text != text) {
        it.text = text
      }
    }
    bio.let {
      it.isVisible = null != profile
      val text = profile?.bio.orEmpty().ifBlank { context.getString(R.string.profile_bio_empty) }
      if (it.text != text) {
        it.text = text
        it.contentDescription = context.getString(R.string.profile_bio_description, text)
      }
    }
    val display = remark ?: original ?: context.getString(R.string.profile_name_unavailable)
    if (current !== user || name.text != display) {
      if (1 != presenter.userId && !current?.data?.idAvatar.contentEquals(user?.data?.idAvatar)) {
        preview?.hide()
      }
      current = user
      name.text = display
      bindAvatar(display)
    }
    if (!editable) {
      publicNickname.let {
        it.isVisible = null != remark
        if (null != remark && null != original) {
          it.text = context.getString(R.string.contact_original_name, original)
        }
      }
      remarkButton?.let {
        it.isVisible = friend?.canSetRemark() ?: false
        it.isEnabled = state.online && !chat.contacts.busy
      }
      val label = when {
        null == friend || !friend.canSetRemark() -> 0
        !state.online                            -> R.string.chat_connecting
        else                                     -> chat.contacts.remarkStatus(presenter.userId)
      }
      showStatus(label)
      return
    }
    val enabled = state.online && (profiles.available ?: false) && !profiles.saving && null != user
    camera.isEnabled = enabled
    camera.alpha = if (enabled) { 1f } else { .45f }
    nicknameButton.isEnabled = enabled
    genderButton.isEnabled = enabled
    bioButton.isEnabled = enabled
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
    showStatus(label)
  }

  private fun showStatus(label: Int) {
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

  private fun save(nickname: String? = null, photo: ByteArray? = null, signature: String? = null, gender: String? = null) {
    if (!started || session !== chat.profileSession) {
      return
    }
    if (!chat.updateProfile(presenter.userId, nickname, photo, signature, gender)) {
      Toast.makeText(context, R.string.profile_update_failed, Toast.LENGTH_SHORT).show()
    }
  }

  fun cropAvatar(page: AvatarCropActivity) {
    if (self && started) {
      presentActivity(page)
    }
  }

  private suspend fun removeAvatar() {
    val result = rippleDialog(context)
      .setTitle(R.string.profile_remove_confirmation)
      .await(R.string.profile_remove_photo)
    if (DialogInterface.BUTTON_POSITIVE == result) {
      save(photo = byteArrayOf())
    }
  }

  private fun editRemark() {
    val contact = chat.contacts.friend(presenter.userId) ?: return
    if (!started || !contact.canSetRemark() || (editing?.isActive ?: false)) {
      return
    }
    editing = scope.launch {
      val text = editText(contact.remark, Field.REMARK) ?: return@launch
      if (text != contact.remark && !chat.contacts.setRemark(contact.id, text)) {
        Toast.makeText(context, R.string.contact_remark_failed, Toast.LENGTH_SHORT).show()
      }
    }
  }

  private suspend fun editNickname() {
    val original = current?.name ?: return
    val text = editText(original, Field.NICKNAME) ?: return
    if (text != original) {
      save(text)
    }
  }

  private suspend fun editBio() {
    val original = current?.data?.bio ?: return
    val text = editText(original, Field.BIO) ?: return
    if (text != original) {
      save(signature = text)
    }
  }

  private suspend fun editGender() {
    val original = current?.data?.gender ?: return
    val text = editText(original, Field.GENDER) ?: return
    if (text != original) {
      save(gender = text)
    }
  }

  private enum class Field(val label: Int, val hint: Int = 0) {
    NICKNAME(R.string.profile_edit_name),
    REMARK(R.string.contact_remark, R.string.contact_remark_hint),
    GENDER(R.string.profile_edit_gender, R.string.profile_gender_hint),
    BIO(R.string.profile_edit_bio, R.string.profile_bio_hint)
  }

  private suspend fun editText(original: String, kind: Field): String? {
    val title = kind.label
    val field = rippleInput(context).apply {
      this.hint = context.getString(title)
      if (0 != kind.hint) {
        this.helperText = context.getString(kind.hint)
      }
    }
    val input = rippleEditor(field.context).apply {
      if (Field.BIO == kind) {
        this.setSingleLine()
        this.setHorizontallyScrolling(false)
        this.maxLines = 5
      } else {
        this.setSingleLine()
      }
      this.setText(original)
      this.setSelection(original.length)
    }
    field.addView(input, MATCH_PARENT, WRAP_CONTENT)
    val content = FrameLayout(context).apply {
      this.setPadding(24.dpi, 12.dpi, 24.dpi, 0)
      this.addView(field, MATCH_PARENT, WRAP_CONTENT)
    }
    val result = rippleDialog(context)
      .setTitle(title)
      .setView(content)
      .await(R.string.profile_save, input, kind)
    if (DialogInterface.BUTTON_POSITIVE != result) {
      return null
    }
    val raw = input.text.toString()
    // The server fingerprints the exact patch and trims only after validation.
    return if (Field.GENDER == kind) { raw } else { raw.trim() }
  }

  private suspend fun MaterialAlertDialogBuilder.await(label: Int, input: AppCompatEditText? = null, kind: Field? = null): Int {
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
      val value = input?.text?.toString().orEmpty()
      val error = when {
        Field.REMARK == kind && null == normalizeRemark(value) -> R.string.contact_remark_invalid
        Field.NICKNAME == kind && !validNickname(value.trim()) -> R.string.profile_invalid_name
        Field.GENDER == kind && !validGender(value)            -> R.string.profile_gender_invalid
        Field.BIO == kind && !validBio(value)                  -> R.string.profile_bio_invalid
        else                                                   -> 0
      }
      if (null != input && 0 != error) {
        input.error = context.getString(error)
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
    clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.profile_id), idText))
    // Android 13 and later already display the system clipboard confirmation.
    if (Build.VERSION_CODES.TIRAMISU > Build.VERSION.SDK_INT) {
      Toast.makeText(context, R.string.profile_copied, Toast.LENGTH_SHORT).show()
    }
  }
}
