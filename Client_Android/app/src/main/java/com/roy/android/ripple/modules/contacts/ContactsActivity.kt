package com.roy.android.ripple.modules.contacts

import android.content.DialogInterface
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.SimpleItemAnimator
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.main.DialogListAdapter
import com.roy.android.ripple.modules.main.DialogSummary
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.profile.ProfileOrigin
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class ContactsActivity(
  override val presenter: ChatPresenter,
  private val strangers: Boolean
) : BaseActivity<ChatPresenter>(), ChatPresenter.View {
  var initialQuery: String? = null
  override val route get() = if (strangers) {
    RippleRoutes.STRANGERS
  } else {
    submitted?.toIntOrNull()?.takeIf { 0 < it }?.let(RippleRoutes::lookup) ?: RippleRoutes.CONTACTS
  }
  override val titleRes = if (strangers) { R.string.contact_strangers } else { R.string.chat_contacts }
  private lateinit var list: RecyclerListView
  private var query = ""
  private var submitted: String? = null
  private var latest: ChatState? = null
  private lateinit var status: TextView
  private val scope = MainScope()
  private var review: Job? = null
  private var online = false
  private val contacts = DialogListAdapter(contacts = true).apply {
    this.onPreviewProfile = presenter::previewProfile
    this.onAddContact = if (strangers) { null } else { ::add }
    this.onOpen = ::select
  }

  override fun configureActionbar() {
    super.configureActionbar()
    if (strangers) {
      return
    }
    actionbar.let { bar ->
      bar.searchBackDescription = context.getString(R.string.back)
      bar.enableSearch(
        R.id.bar_action,
        context.getString(R.string.bar_search),
        context.getString(R.string.contact_search_name),
        context.getString(R.string.bar_search_clear),
        context.getString(R.string.bar_search_close)
      )
      bar.onSearchChanged = {
        query = it.trim()
        submitted = null
        presenter.contacts.search()
        latest?.let(::render)
      }
      bar.onSearchSubmit = ::search
      initialQuery?.let { bar.restoreSearch(it, focus = false) }
    }
  }

  override fun createBody(): View {
    val colors = context.palette()
    status = TextView(context).apply {
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      this.setPadding(16.dpi, 8.dpi, 16.dpi, 8.dpi)
      this.setTextColor(colors.muted)
      this.isVisible = false
    }
    list = RecyclerListView(context).apply {
      this.layoutManager = LinearLayoutManager(context)
      // Keep the same avatar as the return target while refreshed profiles rebind.
      (this.itemAnimator as? SimpleItemAnimator)?.supportsChangeAnimations = false
      this.addItemDecoration(DialogListAdapter.Divider(colors))
      this.adapter = contacts
    }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(status, MATCH_PARENT, WRAP_CONTENT)
      this.addView(list, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
  }

  private fun search(value: String) {
    query = value.trim().idQuery()
    val id = query.toIntOrNull()
    val email = query.lowercase()
    submitted = when {
      query.isEmpty() || query.any { it !in '0'..'9' } && '@' !in query -> null
      null != id && (1 == id || 10000 <= id) && id.toString() == query  -> query
      query.all { 128 > it.code } && RippleClient.validEmail(email)     -> email
      else                                                              -> ""
    }
    val local = id == presenter.userId || (null != id && null != presenter.contacts.friend(id)) || email == presenter.accountEmail
    presenter.contacts.search(submitted?.takeUnless { local || it.isEmpty() })
    latest?.let(::render)
  }

  private fun add(id: Int) {
    if (online && null != submitted && id == presenter.contacts.found?.data?.id && id != presenter.userId) {
      presenter.contacts.request(id)
    }
  }

  private fun select(row: DialogSummary, avatar: AvatarView) {
    val person = row.contact
    if (null != person && person.incoming && person.pending) {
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
      val profile = ProfileActivity(row.peerId, presenter, ProfileOrigin.CONTACTS)
      profile.actionbar.avatarOrigin = avatar.origin(row.peerId)
      presentActivity(profile)
    }
  }

  private suspend fun confirm(person: ContactReply.Contact): Int {
    val result = CompletableDeferred<Int>()
    val dialog = rippleDialog(context)
      .setTitle(R.string.menu_add_contact)
      .setMessage(context.getString(R.string.contact_review, person.nickname, context.getString(R.string.public_id, person.id.toString())))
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
    val initial = initialQuery
    initialQuery = null
    if (null == submitted && null == initial) {
      presenter.contacts.search()
    }
    presenter.contacts.review(strangers)
    presenter.contacts.show(true)
    presenter.attach(this)
    if (null != initial) {
      search(initial)
    }
  }

  override fun onStop() {
    review?.cancel()
    review = null
    presenter.contacts.review(false)
    presenter.contacts.show(false)
    presenter.detach(this)
    latest = null
  }

  override fun onDestroy() {
    scope.cancel()
    list.adapter = null
  }

  override fun render(state: ChatState) {
    latest = state
    online = state.online
    val sync = presenter.contacts
    val key = submitted
    val target = key?.toIntOrNull() ?: sync.found?.data?.id
    val filtering = query.isNotEmpty() || null != key
    val hint = when {
      "" == key                                                                    -> R.string.contact_id_hint
      filtering && null == key                                                     -> 0
      null != key && (target == presenter.userId || key == presenter.accountEmail) -> R.string.contact_self
      !online                                                                      -> R.string.chat_connecting
      sync.searching                                                               -> R.string.contact_searching
      else                                                                         -> sync.message
    }
    list.isEmptyViewEnabled = 0 == hint
    list.emptyState = if (strangers) {
      RecyclerListView.EmptyState(R.drawable.ic_contact_new, context.getText(R.string.contact_requests_empty), context.getText(R.string.list_contacts_hint))
    } else if (filtering) {
      RecyclerListView.EmptyState(R.drawable.ic_bar_search, context.getText(R.string.contact_search_title), context.getText(R.string.contact_search_hint))
    } else {
      RecyclerListView.EmptyState(R.drawable.ic_group_people, context.getText(R.string.chat_no_contacts), context.getText(R.string.list_contacts_hint))
    }
    status.let {
      it.isVisible = 0 != hint
      if (0 != hint) {
        it.setText(hint)
      }
    }
    val rows = sync.contacts.map {
      DialogSummary(state.userId, it.id, null, "", 0, state.profiles.entries[it.id], contact = it)
    }
    val match = rows.firstOrNull { it.peerId == target }
    val profile = sync.found
    val visible = when {
      !filtering                                   -> rows.filter { (it.contact?.pending ?: false) == strangers }
      null == key                                  -> rows.filter { row -> row.contact?.let { !it.pending && it.matchesContact(query) } ?: false }
      target == presenter.userId                   -> emptyList()
      null != match                                -> listOf(match)
      null != profile && profile.data.id == target -> listOf(
        DialogSummary(state.userId, profile.data.id, null, "", 0, profile, canAdd = online && !sync.busy)
      )
      else                                         -> emptyList()
    }
    actionbar.findReturnAvatar = { id ->
      val position = visible.indexOfFirst { it.peerId == id }
      if (0 > position) { null } else { (list.findViewHolderForAdapterPosition(position) as? DialogListAdapter.Holder)?.avatar }
    }
    contacts.submitList(visible)
  }
}
