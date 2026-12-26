// Adapted from iqosjay/Reader (0bd63052), lib_common/widgets/ActionbarState.kt.
package com.roy.android.ripple.widgets

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.Drawable
import android.view.View
import androidx.annotation.DrawableRes
import androidx.annotation.IdRes
import com.roy.android.ripple.R

/** Each virtual activity owns its configuration. Only the visible activity can update the window's bar. */
internal class ActionbarState(@param:IdRes internal val menuButtonId: Int) {
  internal data class Avatar(val id: Int, val nickname: String, val openProfile: () -> Unit, val photo: Bitmap? = null)
  var avatar: Avatar? = null
  var retryConnection: (() -> Unit)? = null
  var profileAvatar: ProfileAvatar? = null
  var privateChatBody: View? = null
  internal data class Navigation(val icon: MenuDrawable.Icon, val description: String, val click: () -> Unit)
  internal data class Action(
    @param:IdRes val id: Int,
    @param:DrawableRes val icon: Int,
    val description: String,
    val click: ((View) -> Unit)? = null,
    val drawable: Drawable? = null,
    val longClick: ((View) -> Unit)? = null
  )
  internal data class Search(val hint: String, val clear: String, val close: String)
  internal data class Colors(val primary: Int, val onPrimary: Int, val accent: Int, val onAccent: Int)

  internal var changed: (() -> Unit)? = null
  internal var back: (() -> Unit)? = null
  internal var navigation: Navigation? = null
    private set
  internal var action: Action? = null
    private set
  internal var search: Search? = null
    private set
  internal var colors = Colors(Color.TRANSPARENT, Color.BLACK, Color.TRANSPARENT, Color.BLACK)
    private set
  internal var searchText = ""
  internal var requestKeyboard = false

  var selectionActions: List<Action> = emptyList()
    set(value) {
      field = value
      changed?.invoke()
    }

  var requests = 0
    set(value) {
      if (field != value) {
        field = value
        changed?.invoke()
      }
    }
  var animated = true
  var title: CharSequence? = null
    set(value) {
      field = value
      changed?.invoke()
    }
  var subtitle: CharSequence? = null
    set(value) {
      field = value
      changed?.invoke()
    }
  var actionEnabled = true
    set(value) {
      field = value
      changed?.invoke()
    }

  /** When set, search uses the existing navigation button instead of a leading magnifier. */
  var searchBackDescription: String? = null
  var searchOpen = false
    internal set
  var onSearchSubmit: (String) -> Unit = {}
  var onSearchChanged: (String) -> Unit = {}
  var onSearchMode: (Boolean) -> Unit = {}

  fun clearNavigation() {
    navigation = null
    changed?.invoke()
  }

  fun navigation(icon: MenuDrawable.Icon, description: String, click: () -> Unit) {
    navigation = Navigation(icon, description, click)
    changed?.invoke()
  }

  fun action(@IdRes id: Int, @DrawableRes icon: Int, description: String, click: () -> Unit) {
    search = null
    action = Action(id, icon, description, click = { click() })
    changed?.invoke()
  }

  fun action(@IdRes id: Int, drawable: Drawable, description: String, longClick: (View) -> Unit, click: (View) -> Unit) {
    search = null
    action = Action(id, 0, description, click, drawable, longClick)
    changed?.invoke()
  }

  fun enableSearch(@IdRes id: Int, description: String, hint: String, clear: String, close: String) {
    search = Search(hint, clear, close)
    action = Action(id, R.drawable.ic_bar_search, description)
    changed?.invoke()
  }

  fun restoreSearch(text: String, focus: Boolean) {
    searchText = text
    searchOpen = true
    requestKeyboard = focus
    onSearchMode(true)
  }

  fun handleBack() {
    back?.invoke()
  }

  fun colors(background: Int, foreground: Int, accent: Int, onAccent: Int) {
    colors = Colors(background, foreground, accent, onAccent)
    changed?.invoke()
  }
}
