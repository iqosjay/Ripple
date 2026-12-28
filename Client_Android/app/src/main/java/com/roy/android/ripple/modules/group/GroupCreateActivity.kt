package com.roy.android.ripple.modules.group

import android.graphics.drawable.GradientDrawable
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.materialswitch.MaterialSwitch
import com.google.android.material.button.MaterialButton
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.google.android.material.textfield.TextInputLayout
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.profile.AvatarCropActivity
import com.roy.android.ripple.modules.profile.ProfilePicker
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.modules.theme.rippleEditor
import com.roy.android.ripple.modules.theme.rippleInput
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.MenuDrawable

internal class GroupCreateActivity(private val chat: ChatPresenter) : BaseActivity<GroupCreatePresenter>(), ChatPresenter.View {
  var onEntered: ((Int) -> Unit)? = null
  override val presenter = chat.groups.creation
  private val editId = presenter.editing
  override val route = if (0 < editId) { RippleRoutes.groupEdit(editId) } else { RippleRoutes.GROUP_CREATE }
  override val titleRes = if (0 < editId) { R.string.group_edit } else { R.string.group_create }
  private lateinit var approval: MaterialSwitch

  private lateinit var form: LinearLayout
  private lateinit var portrait: FrameLayout
  private lateinit var avatar: AvatarView
  private lateinit var remove: MaterialButton
  private lateinit var name: TextInputLayout
  private lateinit var description: TextInputLayout
  private lateinit var number: TextInputLayout
  private lateinit var hint: TextView
  private lateinit var submit: MaterialButton
  private lateinit var mode: MaterialButton
  private lateinit var status: TextView
  private lateinit var progress: LinearProgressIndicator
  private var started = false
  private var online = false

  private val openChat = Runnable {
    val id = presenter.destination
    if (started && submit.isAttachedToWindow && chat.signedIn && id in chat.groups.threads) {
      hideKeyboard()
      if (finish()) {
        presenter.reset()
        onEntered?.invoke(id)
      }
    }
  }

  override fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back), ::back)
  }

  fun back() {
    hideKeyboard()
    if (presenter.joining && !presenter.busy) {
      switchMode()
    } else if (finish()) {
      presenter.leave()
    }
  }

  private fun hideKeyboard() {
    WindowCompat.getInsetsController(context.themeHost().window, submit).hide(WindowInsetsCompat.Type.ime())
  }

  override fun createBody(): View {
    val colors = context.palette()
    val content = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER_HORIZONTAL
      this.setPadding(24.dpi, 20.dpi, 24.dpi, 24.dpi)
    }
    form = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER_HORIZONTAL
    }
    avatar = AvatarView(context)
    val badge = ImageView(context).apply {
      this.setImageResource(R.drawable.ic_profile_camera)
      this.setColorFilter(colors.onAction)
      this.setPadding(8.dpi, 8.dpi, 8.dpi, 8.dpi)
      this.background = GradientDrawable().apply {
        this.shape = GradientDrawable.OVAL
        this.setColor(colors.action)
        this.setStroke(2.dpi, colors.surface)
      }
    }
    portrait = FrameLayout(context).apply {
      this.isFocusable = true
      this.contentDescription = context.getString(R.string.group_avatar)
      this.addView(avatar, 104.dpi, 104.dpi)
      this.addView(badge, FrameLayout.LayoutParams(38.dpi, 38.dpi, Gravity.END or Gravity.BOTTOM))
      this.setOnClickListener { (context.themeHost() as ProfilePicker).chooseAvatar() }
    }
    remove = textButton(R.string.profile_remove_photo) {
      presenter.avatar = null
      presenter.removeAvatar = true
      clearError()
      showAvatar()
    }
    name = field(R.string.group_name, presenter.name, InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_WORDS, 32) {
      presenter.name = it
      showAvatar()
    }
    description = field(R.string.group_description, presenter.description, InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE, 256) {
      presenter.description = it
    }
    number = field(R.string.group_number, presenter.number, InputType.TYPE_CLASS_NUMBER, 0) {
      presenter.number = it
    }
    approval = MaterialSwitch(context).apply {
      this.minHeight = 52.dpi
      this.setText(R.string.group_require_approval)
      this.isChecked = presenter.approval
      this.setOnCheckedChangeListener { _, checked ->
        presenter.approval = checked
        showMode()
      }
    }
    form.run {
      addView(portrait, WRAP_CONTENT, WRAP_CONTENT)
      addView(remove, WRAP_CONTENT, WRAP_CONTENT)
      addView(name, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { this.topMargin = 14.dpi })
      if (0 == editId) {
        addView(description, MATCH_PARENT, WRAP_CONTENT)
      }
      addView(approval, MATCH_PARENT, WRAP_CONTENT)
    }
    hint = TextView(context).apply {
      this.setTextColor(colors.muted)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setPadding(0, 8.dpi, 0, 16.dpi)
    }
    submit = rippleButton(context).apply {
      this.isAllCaps = false
      this.minHeight = 56.dpi
      this.setOnClickListener {
        if (started && !presenter.busy) {
          presenter.submit(online, chat.groups.threads.keys)
          refresh()
        }
      }
    }
    mode = textButton(R.string.group_join) { switchMode() }
    status = TextView(context).apply {
      this.setTextColor(colors.muted)
      this.setPadding(0, 8.dpi, 0, 8.dpi)
      this.gravity = Gravity.CENTER
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    progress = LinearProgressIndicator(context).apply {
      this.isIndeterminate = true
      this.setIndicatorColor(colors.actionIcon)
    }
    content.run {
      addView(form, MATCH_PARENT, WRAP_CONTENT)
      addView(number, MATCH_PARENT, WRAP_CONTENT)
      addView(hint, MATCH_PARENT, WRAP_CONTENT)
      addView(submit, MATCH_PARENT, WRAP_CONTENT)
      addView(progress, MATCH_PARENT, WRAP_CONTENT)
      addView(status, MATCH_PARENT, WRAP_CONTENT)
      addView(mode, MATCH_PARENT, WRAP_CONTENT)
    }
    showAvatar()
    showMode()
    return ScrollView(context).apply {
      this.setBackgroundColor(colors.surface)
      this.isFillViewport = true
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  private fun textButton(label: Int, clicked: () -> Unit) = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
    this.isAllCaps = false
    this.setText(label)
    this.setOnClickListener { clicked() }
  }

  private fun field(label: Int, initial: String, type: Int, limit: Int, changed: (String) -> Unit): TextInputLayout {
    val multiline = 0 != (type and InputType.TYPE_TEXT_FLAG_MULTI_LINE)
    val box = rippleInput(context).apply {
      this.hint = context.getString(label)
    }
    fun counter(value: String) {
      if (0 < limit) {
        box.helperText = context.getString(R.string.group_character_count, value.codePointCount(0, value.length), limit)
      }
    }
    val input = rippleEditor(box.context).apply {
      this.isSaveEnabled = false
      this.setSingleLine(!multiline)
      this.inputType = type
      if (multiline) {
        this.minLines = 3
        this.maxLines = 6
        this.gravity = Gravity.TOP or Gravity.START
      } else if (InputType.TYPE_CLASS_NUMBER == type) {
        this.imeOptions = EditorInfo.IME_ACTION_DONE
        this.setOnEditorActionListener { _, action, _ ->
          EditorInfo.IME_ACTION_DONE == action && submit.isEnabled && submit.performClick()
        }
      } else {
        this.imeOptions = EditorInfo.IME_ACTION_NEXT
      }
      this.setText(initial)
      this.doAfterTextChanged {
        val value = it.toString()
        changed(value)
        counter(value)
        clearError()
      }
    }
    box.addView(input, MATCH_PARENT, WRAP_CONTENT)
    counter(initial)
    return box
  }

  private fun clearError() {
    if (0 != presenter.error || presenter.submitted) {
      presenter.submitted = false
      presenter.error = 0
      refresh()
    }
  }

  private fun showAvatar() {
    val fallback = context.getString(R.string.group_avatar)
    val original = chat.groups.threads[editId]?.takeUnless { presenter.removeAvatar }
    avatar.bind(-1, presenter.name.trim().ifEmpty { fallback }, presenter.avatar?.preview ?: original?.photo)
    remove.isVisible = null != presenter.avatar || true == original?.avatarId?.isNotEmpty()
  }

  private fun switchMode() {
    if (presenter.busy) {
      return
    }
    hideKeyboard()
    presenter.submitted = false
    presenter.joining = !presenter.joining
    presenter.error = 0
    showMode()
  }

  private fun showMode() {
    val join = presenter.joining
    form.isVisible = !join
    number.isVisible = join
    val title = if (join) { R.string.group_join } else { titleRes }
    actionbar.title = context.getString(title)
    hint.setText(when {
      join               -> R.string.group_join_hint
      presenter.approval -> R.string.group_approval_hint
      0 < editId         -> R.string.group_open_hint
      else               -> R.string.group_create_hint
    })
    mode.isVisible = 0 == editId
    submit.setText(if (0 < editId) { R.string.group_save } else { title })
    mode.setText(if (join) { R.string.group_create } else { R.string.group_join })
    refresh()
  }

  override fun onStart() {
    started = true
    chat.attach(this)
    showAvatar()
  }

  override fun onStop() {
    started = false
    chat.detach(this)
    submit.removeCallbacks(openChat)
  }

  fun cropAvatar(page: AvatarCropActivity) {
    if (started && !presenter.busy && !presenter.joining) {
      presentActivity(page)
    }
  }

  override fun render(state: ChatState) {
    online = state.online
    refresh()
  }

  private fun refresh() {
    val idle = !presenter.busy
    approval.isEnabled = idle
    listOf(portrait, remove, name, description, number, submit, mode).forEach { it.isEnabled = idle }
    progress.isVisible = !idle
    val error = presenter.error
    name.error = if (R.string.group_name_hint == error) { context.getString(error) } else { null }
    description.error = if (R.string.group_description_error == error) { context.getString(error) } else { null }
    number.error = if (R.string.group_number_hint == error) { context.getString(error) } else { null }
    val message = when {
      presenter.submitted            -> R.string.group_waiting
      presenter.busy && !online      -> R.string.server_network_error
      presenter.busy && 0 < editId   -> R.string.profile_saving
      presenter.busy                 -> if (presenter.joining) { R.string.group_joining } else { R.string.group_creating }
      null != name.error             -> 0
      null != number.error           -> 0
      null != description.error      -> 0
      else                           -> error
    }
    status.isVisible = 0 != message
    if (0 != message) {
      status.setText(message)
    }
    if (started && presenter.destination in chat.groups.threads) {
      submit.removeCallbacks(openChat)
      submit.post(openChat)
    }
  }
}
