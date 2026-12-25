package com.roy.android.ripple.modules.chat

import android.app.AlertDialog
import android.content.DialogInterface
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.view.isVisible
import androidx.recyclerview.widget.LinearLayoutManager
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class ContactsActivity(
  override val presenter: ChatPresenter,
  private val choose: (MediaChoice) -> Unit,
  private val adding: Boolean = false
) : BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = if (adding) { RippleRoutes.ADD_CONTACT } else { RippleRoutes.CONTACTS }
  override val titleRes = if (adding) { R.string.menu_add_contact } else { R.string.chat_contacts }
  private lateinit var list: RecyclerListView
  private lateinit var input: AppCompatEditText
  private lateinit var submit: MaterialButton
  private lateinit var status: TextView
  private val scope = MainScope()
  private var review: Job? = null
  private var online = false
  private val contacts = DialogListAdapter(contacts = true, openChat = ::select)

  override fun createBody(): View {
    val colors = context.palette()
    input = AppCompatEditText(context).apply {
      this.setSingleLine()
      this.inputType = InputType.TYPE_CLASS_NUMBER
      this.setHint(R.string.contact_id_hint)
      this.setTextColor(colors.text)
      this.setHintTextColor(colors.muted)
    }
    submit = MaterialButton(context).apply {
      this.setText(if (null == demoPeer(presenter.userId)) { R.string.contact_request } else { R.string.profile_message })
      this.setOnClickListener { add() }
    }
    val form = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 0)
      this.addView(input, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(submit, WRAP_CONTENT, WRAP_CONTENT)
      this.isVisible = adding
    }
    status = TextView(context).apply {
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      this.setPadding(16.dpi, 8.dpi, 16.dpi, 8.dpi)
      this.setTextColor(colors.muted)
      this.isVisible = false
    }
    list = RecyclerListView(context).apply {
      this.layoutManager = LinearLayoutManager(context)
      this.addItemDecoration(DialogListAdapter.Divider(colors))
      this.emptyState = RecyclerListView.EmptyState(
        R.drawable.ic_group_people, context.getText(R.string.chat_no_contacts), context.getText(R.string.list_contacts_hint)
      )
      this.adapter = contacts
    }
    if (null != demoPeer(presenter.userId)) {
      actionbar.rowAvatar = { (list.findViewHolderForAdapterPosition(0) as? DialogListAdapter.Holder)?.avatar }
    }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(form, MATCH_PARENT, WRAP_CONTENT)
      this.addView(status, MATCH_PARENT, WRAP_CONTENT)
      this.addView(list, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
  }

  private fun add() {
    val id = input.text.toString().trim().toIntOrNull() ?: 0
    val peer = demoPeer(presenter.userId)
    val known = contacts.currentList.firstOrNull { it.peerId == id }
    when {
      0 >= id || id == presenter.userId -> input.error = context.getString(R.string.contact_id_hint)
      null != known                     -> select(known)
      null != peer                      -> input.error = context.getString(R.string.contact_not_found)
      online                            -> presenter.contacts.request(id)
    }
  }

  private fun select(row: DialogSummary) {
    val person = row.contact
    if (null == person) {
      presenter.privateChat(context)?.let { presentActivity(ChatActivity(presenter, it, choose)) }
    } else if (person.incoming && person.pending) {
      if (online && !presenter.contacts.busy && null == review) {
        review = scope.launch {
          try {
            when (confirm(person)) {
              DialogInterface.BUTTON_POSITIVE -> presenter.contacts.decide(person, true)
              DialogInterface.BUTTON_NEUTRAL  -> presenter.contacts.decide(person, false)
            }
          } finally {
            review = null
          }
        }
      }
    } else {
      presentActivity(ProfileActivity(person.id, presenter))
    }
  }

  private suspend fun confirm(person: ContactReply.Contact): Int {
    val result = CompletableDeferred<Int>()
    val dialog = AlertDialog.Builder(context)
      .setTitle(R.string.menu_add_contact)
      .setMessage(context.getString(R.string.contact_review, person.nickname, person.id.toString()))
      .setPositiveButton(R.string.group_accept) { _, button -> result.complete(button) }
      .setNeutralButton(R.string.group_decline) { _, button -> result.complete(button) }
      .setNegativeButton(android.R.string.cancel, null)
      .setOnDismissListener { result.complete(DialogInterface.BUTTON_NEGATIVE) }
      .show()
    return try {
      result.await()
    } finally {
      dialog.dismiss()
    }
  }

  override fun onStart() {
    presenter.contacts.show(null == demoPeer(presenter.userId))
    presenter.attach(this)
  }

  override fun onStop() {
    review?.cancel()
    review = null
    presenter.contacts.show(false)
    presenter.detach(this)
  }

  override fun onDestroy() {
    scope.cancel()
    actionbar.rowAvatar = null
    list.adapter = null
  }

  override fun render(state: ChatState) {
    online = state.online
    val id = demoPeer(state.userId)
    val sync = presenter.contacts
    submit.isEnabled = null != id || (online && !sync.busy)
    val hint = when {
      null != id && adding -> R.string.contact_demo
      null != id           -> 0
      !online              -> R.string.chat_connecting
      else                 -> sync.status
    }
    status.let {
      it.isVisible = 0 != hint
      if (0 != hint) {
        it.setText(hint)
      }
    }
    contacts.submitList(if (null == id) {
      sync.contacts.map { DialogSummary(state.userId, it.id, null, "", 0, null, contact = it) }
    } else {
      listOf(DialogSummary(state.userId, id, null, "", 0, state.profiles.entries[id]))
    })
  }
}
