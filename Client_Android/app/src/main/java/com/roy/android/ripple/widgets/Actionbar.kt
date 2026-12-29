// Adapted from iqosjay/Reader (0bd63052), lib_common/widgets/Actionbar.kt.
package com.roy.android.ripple.widgets

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Point
import android.graphics.Rect
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.InsetDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import android.text.InputType
import android.text.TextUtils
import android.util.AttributeSet
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewAnimationUtils
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.widget.AppCompatEditText
import androidx.appcompat.widget.TooltipCompat
import androidx.core.animation.doOnEnd
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withTranslation
import androidx.core.view.OneShotPreDrawListener
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.doOnPreDraw
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.utils.PopMotion
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.roundToInt

private const val BUTTON_TOUCH_DP = 48
private const val BUTTON_ICON_DP = 24
private const val BUTTON_PADDING_DP = 8
private const val BUTTON_RIPPLE_DP = BUTTON_ICON_DP + 2 * BUTTON_PADDING_DP

internal class ActionbarContent(
  private val context: Context,
  navigation: ActionIcon,
  private val trailing: ActionIcon,
  private val button: () -> ActionIcon
) {
  companion object {
    const val SELECTION_STEP_MS = 30L

    fun selectionScale(elapsed: Long, index: Int, count: Int, rtl: Boolean): Float {
      // The tools and their trailing sibling both mirror in RTL. Keep the sweep physically left to right.
      val position = if (rtl) { count - 1 - index } else { index }
      return PopMotion.scale(elapsed, position, SELECTION_STEP_MS)
    }
  }

  val titleInset = 56.dpi
  private val title = label(R.style.RippleBarTitle)
  private val subtitle = label(R.style.RippleBarSubtitle)
  val activityDots = ActivityDots(subtitle, ::animationsEnabled)
  private val tools = LinearLayout(context).apply { this.orientation = LinearLayout.HORIZONTAL }
  private var actions = emptyList<ActionbarState.Action>()
  private var pop: ValueAnimator? = null

  // The navigation icon stays live while just the words and right-hand action slide away.
  val contents = LinearLayout(context).apply {
    this.gravity = Gravity.CENTER_VERTICAL
    this.orientation = LinearLayout.HORIZONTAL
    this.setPaddingRelative(titleInset, 0, 4.dpi, 0)
    val labels = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPaddingRelative(0, 0, 12.dpi, 0)
      this.addView(title, MATCH_PARENT, WRAP_CONTENT)
      this.addView(subtitle, MATCH_PARENT, WRAP_CONTENT)
    }
    this.addView(labels, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(tools, WRAP_CONTENT, WRAP_CONTENT)
    this.addView(trailing, BUTTON_TOUCH_DP.dpi, BUTTON_TOUCH_DP.dpi)
  }
  val badge = RequestBadge(context)
  val toolbar = FrameLayout(context).apply {
    this.addView(contents, MATCH_PARENT, MATCH_PARENT)
    this.addView(navigation, FrameLayout.LayoutParams(BUTTON_TOUCH_DP.dpi, BUTTON_TOUCH_DP.dpi, Gravity.START or Gravity.CENTER_VERTICAL).apply {
      this.marginStart = 4.dpi
    })
    this.addView(badge, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.START or Gravity.TOP).apply {
      this.marginStart = 32.dpi
      this.topMargin = 3.dpi
    })
  }

  private fun label(appearance: Int) = TextView(context).apply {
    this.maxLines = 1
    this.ellipsize = TextUtils.TruncateAt.END
    this.includeFontPadding = false
    this.setTextAppearance(appearance)
  }

  fun finishPop() {
    pop?.end()
  }

  private fun animationsEnabled(): Boolean {
    if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
      return ValueAnimator.areAnimatorsEnabled()
    }
    return 0f < Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
  }

  private fun bindSelection(owner: ActionbarState, foreground: Int) {
    val next = owner.selectionActions
    if (actions === next) {
      return
    }
    val entering = actions.isEmpty() && next.isNotEmpty()
    actions = next
    if (tools.childCount != next.size) {
      finishPop()
      tools.removeAllViews()
      for (index in next.indices) {
        val icon = button()
        icon.setOnClickListener { actions.getOrNull(index)?.click?.invoke(it) }
        tools.addView(icon, BUTTON_TOUCH_DP.dpi, BUTTON_TOUCH_DP.dpi)
      }
    }
    for ((index, action) in next.withIndex()) {
      (tools.getChildAt(index) as ActionIcon).let {
        it.setImageResource(action.icon)
        it.setColorFilter(foreground)
        it.contentDescription = action.description
        TooltipCompat.setTooltipText(it, action.description)
      }
    }
    if (entering && owner.animated && toolbar.isLaidOut && animationsEnabled()) {
      // A new selection count updates the existing buttons without replaying their entrance.
      val icons = buildList {
        for (index in next.indices) {
          add(tools.getChildAt(index) as ActionIcon)
        }
        add(trailing)
      }
      icons.forEach { it.pop = 0f }
      val rtl = View.LAYOUT_DIRECTION_RTL == contents.layoutDirection
      val animation = PopMotion.clock(icons.size, SELECTION_STEP_MS) { elapsed ->
        icons.forEachIndexed { index, icon -> icon.pop = selectionScale(elapsed, index, icons.size, rtl) }
      }
      pop = animation
      animation.doOnEnd {
        if (pop === animation) {
          icons.forEach { icon -> icon.pop = 1f }
          pop = null
        }
      }
      animation.start()
    }
  }

  fun bind(owner: ActionbarState, detail: CharSequence?, foreground: Int) {
    bindSelection(owner, foreground)
    val inset = when {
      null != owner.avatar     -> 108.dpi
      null == owner.navigation -> 16.dpi
      else                     -> titleInset
    }
    contents.setPaddingRelative(inset, 0, 4.dpi, 0)
    title.let {
      val retry = owner.retryConnection
      it.setOnClickListener(if (null == retry) { null } else { View.OnClickListener { retry() } })
      it.isClickable = null != retry
      it.isFocusable = null != retry
      if (it.text != owner.title && it.isShown && it.isLaidOut && null != owner.retryConnection) {
        it.animate().cancel()
        it.alpha = 0f
        it.animate().alpha(1f).setDuration(160L).start()
      }
      it.text = owner.title
      it.setTextColor(foreground)
    }
    val activity = owner.activitySubtitle
    subtitle.let {
      activityDots.bind(activity, detail)
      it.isVisible = null != activity || !detail.isNullOrEmpty()
      it.setTextColor(if (null == activity) { owner.colors.muted } else { owner.colors.primary })
    }
    trailing.let {
      it.isVisible = null != owner.action
      it.isEnabled = owner.actionEnabled
      it.alpha = if (owner.actionEnabled) { 1f } else { .38f }
      val drawable = owner.action?.drawable
      if (null != drawable) {
        it.setImageDrawable(drawable)
      } else {
        it.setImageResource(owner.action?.icon ?: 0)
      }
      it.setColorFilter(foreground)
    }
  }
}

internal class Actionbar(context: Context, attrs: AttributeSet?, style: Int, res: Int) : FrameLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private var activityState: ActionbarState? = null
  val avatar = AvatarView(context).apply { this.visibility = INVISIBLE }
  var onHeaderColor: ((Int) -> Unit)? = null
  private var drawerOffset = 0f
  private val drawerMenu get() = MenuDrawable.Icon.MENU == activityState?.navigation?.icon && !searchOpen
  private val arrow = MenuDrawable()
  private val navigation = button().apply {
    this.setImageDrawable(arrow)
  }
  private val trailing = button()
  private val normal = ActionbarContent(context, navigation, trailing, ::button)
  private val contents = normal.contents
  private val toolbar = normal.toolbar.apply { this.id = R.id.toolbar }
  private val previous = ImageView(context).apply {
    this.isVisible = false
    this.scaleType = ImageView.ScaleType.FIT_XY
    this.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
  }
  private var outgoing: MenuDrawable.Icon? = null
  private var outgoingWithoutNavigation = false
  private var direction = 1f
  private var interactive = false
  private val slide = 24.dpf

  private fun button() = ActionIcon(context).apply {
    // Keep edge taps inside the same circle without shrinking the touch target.
    val inset = ((BUTTON_TOUCH_DP - BUTTON_RIPPLE_DP) / 2).dpi
    val mask = GradientDrawable().apply {
      this.shape = GradientDrawable.OVAL
      this.setColor(Color.WHITE)
    }
    val highlight = MaterialColors.getColor(this, android.R.attr.colorControlHighlight, 0x1F000000)
    this.background = RippleDrawable(ColorStateList.valueOf(highlight), null, InsetDrawable(mask, inset)).apply {
      this.radius = (BUTTON_RIPPLE_DP / 2).dpi
    }
    val padding = BUTTON_PADDING_DP.dpi
    this.scaleType = ImageView.ScaleType.CENTER
    this.setPadding(padding, padding, padding, padding)
  }

  private val searchLayer = LinearLayout(context).apply {
    this.id = R.id.search_layer
    this.orientation = LinearLayout.HORIZONTAL
    this.gravity = Gravity.CENTER_VERTICAL
    this.isClickable = true
    this.visibility = INVISIBLE
  }
  private val magnifier = ImageView(context).apply {
    this.id = R.id.magnifier
    this.scaleType = ImageView.ScaleType.CENTER
    this.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    this.setImageResource(R.drawable.ic_bar_search)
  }
  private val query = AppCompatEditText(context).apply {
    this.id = R.id.query
    this.background = null
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
    this.inputType = InputType.TYPE_CLASS_TEXT
    this.imeOptions = EditorInfo.IME_ACTION_SEARCH
    this.isSaveEnabled = false
    this.setSingleLine()
    this.gravity = Gravity.START or Gravity.CENTER_VERTICAL
    this.includeFontPadding = false
    this.setPaddingRelative(paddingStart, 0, paddingEnd, 0)
  }
  private val clearButton = button().apply {
    this.id = R.id.clear
    this.visibility = INVISIBLE
    this.setImageResource(R.drawable.ic_bar_close)
  }
  private val keyboard = context.getSystemService(InputMethodManager::class.java)
  private var clearText = ""
  private var closeText = ""
  private var touch: Point? = null
  private var revealOffset: Point? = null
  private val keepsNavigation get() = null != activityState?.searchBackDescription
  private val navigationIcon get() = if (searchOpen && keepsNavigation) {
    MenuDrawable.Icon.BACK
  } else {
    activityState?.navigation?.icon ?: MenuDrawable.Icon.BACK
  }
  private var reveal: Animator? = null
  private var preparingReveal: OneShotPreDrawListener? = null
  private val searchTransitionActive get() = null != preparingReveal || null != reveal
  private val startPreparedReveal = Runnable {
    if (null != preparingReveal) {
      preparingReveal = null
      searchLayer.clipBounds = null
      animateSearch(open = true)
    }
  }
  private var searchFade: ValueAnimator? = null
  private var surfaceColor = Color.TRANSPARENT
  private var onSurface = Color.BLACK
  private var searchSurface = Color.TRANSPARENT
  private var searchTint = Color.TRANSPARENT
  private var searchInk: Int? = null
  private val animated get() = activityState?.animated ?: false
  private var searchOpen = false
  private var pendingKeyboard = false
  private val showKeyboard = Runnable {
    if (pendingKeyboard && searchOpen && isAttachedToWindow && hasWindowFocus() && query.hasFocus()) {
      pendingKeyboard = false
      keyboard?.showSoftInput(query, 0)
    }
  }

  init {
    isSaveFromParentEnabled = false
    val size = BUTTON_TOUCH_DP.dpi
    searchLayer.let {
      it.addView(magnifier, size, size)
      it.addView(query, LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
      it.addView(clearButton, LinearLayout.LayoutParams(size, size).apply { this.marginEnd = 4.dpi })
    }
    toolbar.let {
      it.addView(searchLayer, MATCH_PARENT, MATCH_PARENT)
      it.addView(previous, MATCH_PARENT, MATCH_PARENT)
    }
    addView(toolbar, MATCH_PARENT, MATCH_PARENT)
    clipChildren = false
    addView(avatar, LayoutParams(40.dpi, 40.dpi, Gravity.START or Gravity.CENTER_VERTICAL).apply {
      this.marginStart = 56.dpi
    })
    query.let { field ->
      field.doAfterTextChanged {
        clearButton.contentDescription = if (it.isNullOrEmpty()) { closeText } else { clearText }
        activityState?.let { owner ->
          owner.searchText = it.toString()
          owner.onSearchChanged(owner.searchText)
        }
      }
      field.setOnEditorActionListener { _, action, event ->
        if (EditorInfo.IME_ACTION_SEARCH == action || EditorInfo.IME_ACTION_DONE == action ||
          KeyEvent.KEYCODE_ENTER == event?.keyCode || KeyEvent.KEYCODE_NUMPAD_ENTER == event?.keyCode) {
          if (null == event || (KeyEvent.ACTION_DOWN == event.action && 0 == event.repeatCount)) {
            hideKeyboard()
            activityState?.takeIf { it.searchOpen }?.onSearchSubmit?.invoke(field.text.toString())
          }
          true
        } else {
          false
        }
      }
    }
  }

  // A click on one activity must not debounce the same physical button on the next activity.
  private fun View.setClickAction(action: () -> Unit) {
    var previous = -200L
    setOnClickListener {
      val now = SystemClock.elapsedRealtime()
      if (200L <= now - previous) {
        previous = now
        action()
      }
    }
  }

  private fun bindActions() {
    navigation.setClickAction {
      if (interactive) {
        if (searchOpen && keepsNavigation) {
          closeSearch()
        } else if (!searchTransitionActive && !searchOpen) {
          activityState?.navigation?.click?.invoke()
        }
      }
    }
    trailing.setClickAction { performAction() }
    clearButton.setClickAction {
      if (!interactive) {
        return@setClickAction
      }
      if (query.text.isNullOrEmpty()) {
        closeSearch()
      } else {
        query.text?.clear()
        focusSearch()
      }
    }
  }

  private fun performAction() {
    val owner = activityState ?: return
    val action = owner.action ?: return
    if (!interactive || !owner.actionEnabled || (drawerMenu && 0f < drawerOffset)) {
      return
    }
    if (null == owner.search) {
      action.click?.invoke(trailing)
    } else if (!searchOpen && !searchTransitionActive) {
      revealOffset = touch
      touch = null
      transition(true)
    }
  }

  fun setDrawerOffset(offset: Float) {
    drawerOffset = offset.coerceIn(0f, 1f)
    if (drawerMenu && null == outgoing) {
      updateNavigation(false)
    }
  }

  private fun updateNavigation(animate: Boolean, revealing: Boolean = searchTransitionActive) {
    val owner = activityState ?: return
    val nav = owner.navigation
    normal.badge.show(if (drawerMenu && 0f == drawerOffset && !searchOpen) { owner.requests } else { 0 })
    navigation.let {
      it.id = if (MenuDrawable.Icon.MENU == nav?.icon) { owner.menuButtonId } else { View.NO_ID }
      it.contentDescription = when {
        drawerMenu && 0f < drawerOffset -> context.getString(R.string.bar_close_drawer)
        searchOpen && keepsNavigation   -> owner.searchBackDescription
        else                            -> nav?.description
      }
      it.isVisible = null != nav && (keepsNavigation || !searchOpen || revealing)
    }
    if (drawerMenu) {
      trailing.alpha = (1f - drawerOffset) * if (owner.actionEnabled) { 1f } else { .38f }
      trailing.importantForAccessibility = if (0f < drawerOffset) { IMPORTANT_FOR_ACCESSIBILITY_NO } else { IMPORTANT_FOR_ACCESSIBILITY_AUTO }
      if (null == outgoing && 0f < drawerOffset) {
        arrow.setTransition(MenuDrawable.Icon.MENU, MenuDrawable.Icon.BACK, drawerOffset)
        return
      }
    }
    if (null == outgoing && arrow.icon != navigationIcon) {
      arrow.setIcon(navigationIcon, animate)
    }
  }

  private fun update() {
    val owner = activityState ?: return
    owner.avatar?.let { user ->
      avatar.bind(user.id, user.nickname, user.photo) {
        if (interactive && activityState === owner && user === owner.avatar) {
          user.openProfile()
        }
      }
    }
    val action = owner.action
    trailing.let {
      it.id = action?.id ?: View.NO_ID
      it.contentDescription = action?.description
      // TooltipCompat installs its own long-click listener on older devices.
      val longClick = action?.longClick
      if (null != longClick) {
        TooltipCompat.setTooltipText(it, null)
        it.setOnLongClickListener { anchor ->
          if (interactive && owner.actionEnabled && activityState === owner && action === owner.action) {
            longClick(anchor)
          }
          true
        }
      } else {
        it.setOnLongClickListener(null)
        it.isLongClickable = false
        TooltipCompat.setTooltipText(it, action?.description)
      }
    }
    owner.colors.let {
      surfaceColor = if (owner.selectionActions.isNotEmpty()) { it.secondaryContainer } else { it.container }
      onSurface = if (owner.selectionActions.isNotEmpty()) { it.onSecondaryContainer } else { it.text }
      searchSurface = it.containerHigh
      searchTint = it.secondaryContainer
    }
    setBackgroundColor(surfaceColor)
    onHeaderColor?.invoke(surfaceColor)
    normal.bind(owner, owner.subtitle, onSurface)
    updateNavigation(interactive && owner.animated)
    arrow.iconColor = onSurface
    if (!searchTransitionActive && null == searchFade) {
      paintSearch(if (searchOpen) { searchSurface } else { surfaceColor })
    }
  }

  private fun bind(owner: ActionbarState) {
    unbind()
    touch = null
    revealOffset = null
    owner.search.let { search ->
      clearText = search?.clear.orEmpty()
      closeText = search?.close.orEmpty()
      query.let {
        it.hint = search?.hint
        // Restore silently: the previous and next presenters can both be STARTED here.
        it.setText(owner.searchText)
        it.setSelection(it.length())
      }
    }
    activityState = owner
    owner.let {
      avatar.visibility = if (null != it.avatar) { VISIBLE } else { INVISIBLE }
      it.changed = ::update
      it.back = ::handleBack
      searchOpen = it.searchOpen
    }
    magnifier.isVisible = !keepsNavigation
    searchLayer.setPaddingRelative(if (keepsNavigation) { normal.titleInset } else { 0 }, 0, 0, 0)
    // Keep the live arrow above both the full-width reveal and the outgoing snapshot.
    if (keepsNavigation || !searchOpen) {
      navigation.bringToFront()
    } else {
      searchLayer.bringToFront()
      previous.bringToFront()
    }
    bindActions()
    update()
    finishTransition(focus = false, notifyClose = false)
  }

  private fun unbind() {
    suspendInput()
    normal.activityDots.clear()
    avatar.clearProfileAction()
    trailing.let {
      TooltipCompat.setTooltipText(it, null)
      it.setOnLongClickListener(null)
      it.isLongClickable = false
      it.setImageDrawable(null)
    }
    activityState?.let {
      it.changed = null
      it.back = null
    }
    trailing.alpha = 1f
    trailing.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_AUTO
    activityState = null
  }

  fun suspendInput() {
    normal.finishPop()
    interactive = false
    cancelPendingInputEvents()
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    settleSearch()
    arrow.jumpToCurrentState()
    trailing.drawable?.jumpToCurrentState()
    if (query.hasFocus() || pendingKeyboard) {
      hideKeyboard()
    }
  }

  fun resumeInput() {
    val owner = activityState ?: return
    interactive = true
    if (drawerMenu && 0f < drawerOffset) {
      updateNavigation(false)
    }
    importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_AUTO
    if (owner.requestKeyboard && searchOpen) {
      owner.requestKeyboard = false
      focusSearch()
    }
  }

  fun show(owner: ActionbarState) {
    clearTransition()
    if (activityState !== owner) {
      bind(owner)
    }
    arrow.setIcon(navigationIcon, false)
    if (drawerMenu) {
      updateNavigation(false)
    }
  }

  fun release() {
    drawerOffset = 0f
    unbind()
    clearTransition()
    arrow.jumpToCurrentState()
    query.text?.clear()
  }

  fun prepare(owner: ActionbarState, forward: Boolean, sharedAvatar: Boolean) {
    outgoingWithoutNavigation = searchOpen && !keepsNavigation
    outgoing = if (drawerMenu && 0f < drawerOffset) { MenuDrawable.Icon.BACK } else { navigationIcon }
    direction = if (forward != (LAYOUT_DIRECTION_RTL == layoutDirection)) { 1f } else { -1f }
    val hideNavigation = owner.searchOpen && null == owner.searchBackDescription
    val old = when {
      hideNavigation -> toolbar
      searchOpen     -> searchLayer
      else           -> contents
    }
    if (0 < width && 0 < height) {
      val snapshot = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
      val canvas = Canvas(snapshot)
      fun capture(view: View) {
        canvas.withTranslation(view.left.toFloat(), view.top.toFloat()) {
          view.draw(this)
        }
      }
      capture(old)
      if (!sharedAvatar && avatar.isVisible) {
        capture(avatar)
      }
      previous.let {
        it.setImageBitmap(snapshot)
        it.isVisible = true
      }
    }
    bind(owner)
    progress(0f, sharedAvatar)
  }

  fun progress(fraction: Float, sharedAvatar: Boolean) {
    val start = outgoing ?: return
    arrow.setTransition(start, navigationIcon, fraction)
    val distance = slide * direction
    previous.let {
      it.alpha = 1f - fraction
      it.translationX = -distance * fraction
    }
    val current = if (searchOpen) { searchLayer } else { contents }
    current.let {
      it.alpha = fraction
      it.translationX = distance * (1f - fraction)
    }
    if (!sharedAvatar) {
      avatar.let {
        it.alpha = current.alpha
        it.translationX = current.translationX
      }
    }
    navigation.alpha = if (outgoingWithoutNavigation) { fraction } else { 1f }
  }

  fun profileTitleProgress(forward: Boolean, distance: Float) {
    // Leave the chat labels in place and clear the bar as the avatar passes through.
    val chat = if (forward) { previous } else { contents }
    val profile = if (forward) { contents } else { previous }
    chat.translationX = 0f
    chat.alpha = (1f - distance / .25f).coerceIn(0f, 1f)
    profile.alpha = ((distance - .55f) / .45f).coerceIn(0f, 1f)
  }

  private fun clearTransition() {
    outgoing = null
    avatar.let {
      it.alpha = 1f
      it.translationX = 0f
    }
    previous.let {
      it.setImageDrawable(null)
      it.isVisible = false
    }
    contents.let {
      it.alpha = 1f
      it.translationX = 0f
    }
    searchLayer.let {
      it.alpha = 1f
      it.translationX = 0f
    }
    navigation.alpha = 1f
  }

  private fun paintSearch(background: Int) {
    searchLayer.setBackgroundColor(background)
    // Blending the text colors could make them disappear against the moving background.
    val opaque = ColorUtils.setAlphaComponent(background, 255)
    val foreground = activityState?.colors?.text ?: onSurface
    val hintAlpha = ColorUtils.calculateMinimumAlpha(foreground, opaque, 4.5f)
    query.setHintTextColor(ColorUtils.setAlphaComponent(foreground, hintAlpha.coerceAtLeast(184)))
    if (keepsNavigation) {
      // The leading icon is the last part reached by the circle and the first uncovered on close.
      arrow.iconColor = if (searchOpen && !searchTransitionActive) { foreground } else { onSurface }
    }
    if (searchInk == foreground) {
      return
    }
    searchInk = foreground
    query.let { field ->
      field.setTextColor(foreground)
      field.highlightColor = ColorUtils.setAlphaComponent(foreground, 64)
      // Older platforms draw a null cursor drawable using the current text paint.
      if (Build.VERSION_CODES.Q <= Build.VERSION.SDK_INT) {
        val cursor = field.textCursorDrawable as? GradientDrawable ?: GradientDrawable().apply {
          this.setSize(2.dpi, -1)
        }
        cursor.setColor(foreground)
        field.setTextCursorDrawable(cursor)
        field.textSelectHandle?.mutate()?.setTint(foreground)
        field.textSelectHandleLeft?.mutate()?.setTint(foreground)
        field.textSelectHandleRight?.mutate()?.setTint(foreground)
      }
    }
    magnifier.setColorFilter(foreground)
    clearButton.setColorFilter(foreground)
  }

  private fun resetSearchColor() {
    searchFade?.cancel()
    paintSearch(if (searchOpen) { searchSurface } else { surfaceColor })
  }

  private fun fadeSearchTo(target: Int) {
    val current = (searchLayer.background as? ColorDrawable)?.color ?: surfaceColor
    if (current == target) {
      return
    }
    ValueAnimator.ofArgb(current, target).let { fade ->
      searchFade = fade
      fade.duration = 180L
      fade.interpolator = FastOutSlowInInterpolator()
      fade.addUpdateListener { frame -> paintSearch(frame.animatedValue as Int) }
      fade.doOnEnd {
        if (it === searchFade) {
          searchFade = null
        }
      }
      fade.start()
    }
  }

  override fun dispatchTouchEvent(event: MotionEvent): Boolean {
    if (!interactive) {
      return true
    }
    touch = null
    if (MotionEvent.ACTION_UP == event.actionMasked && !searchOpen && null != activityState?.search && trailing.isShown) {
      val bounds = searchButtonBounds()
      val x = event.x.roundToInt()
      val y = event.y.roundToInt()
      val dx = x - bounds.centerX()
      val dy = y - bounds.centerY()
      val icon = trailing.drawable
      // Keep taps on the glyph. Tapping the larger touch target should reveal from the icon, not empty padding.
      if (null != icon && 2 * abs(dx) < icon.intrinsicWidth && 2 * abs(dy) < icon.intrinsicHeight) {
        touch = Point(dx, dy)
      }
    }
    val handled = super.dispatchTouchEvent(event)
    // View may post performClick after ACTION_UP. Do not reuse a missed tap for a keyboard click.
    touch?.let { point ->
      post {
        if (touch === point) {
          touch = null
        }
      }
    }
    return handled
  }

  private fun searchButtonBounds() = Rect().also { bounds ->
    trailing.getDrawingRect(bounds)
    offsetDescendantRectToMyCoords(trailing, bounds)
  }

  private fun handleBack() {
    if (ViewCompat.getRootWindowInsets(this)?.isVisible(WindowInsetsCompat.Type.ime()) ?: false) {
      hideKeyboard()
    } else {
      closeSearch()
    }
  }

  private fun closeSearch() {
    if (searchOpen) {
      transition(false)
    }
  }

  private fun focusSearch() {
    if (query.requestFocus()) {
      pendingKeyboard = true
      post(showKeyboard)
    }
  }

  override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
    super.onWindowFocusChanged(hasWindowFocus)
    if (hasWindowFocus && pendingKeyboard) {
      post(showKeyboard)
    }
  }

  private fun hideKeyboard() {
    pendingKeyboard = false
    removeCallbacks(showKeyboard)
    keyboard?.hideSoftInputFromWindow(windowToken, 0)
    query.clearFocus()
  }

  private fun transition(open: Boolean) {
    val cancelledBeforeDraw = null != preparingReveal
    stopAnimation()
    searchOpen = open
    activityState?.searchOpen = open
    clearButton.visibility = View.INVISIBLE
    query.isEnabled = false
    if (!open) {
      hideKeyboard()
    }
    searchLayer.let {
      it.visibility = View.VISIBLE
      if (open && !keepsNavigation) {
        it.bringToFront()
      }
    }
    contents.let {
      it.visibility = VISIBLE
      it.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }
    navigation.importantForAccessibility = if (keepsNavigation) {
      IMPORTANT_FOR_ACCESSIBILITY_AUTO
    } else {
      IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }
    if (open) {
      activityState?.onSearchMode?.invoke(true)
    }
    val motion = animated && isAttachedToWindow &&
      (Build.VERSION_CODES.O > Build.VERSION.SDK_INT || ValueAnimator.areAnimatorsEnabled())
    updateNavigation(motion, revealing = true)
    if (!motion || !isHardwareAccelerated || cancelledBeforeDraw) {
      resetSearchColor()
      finishTransition(open)
      return
    }
    if (open) {
      // The hidden layer may never have drawn since the bar was attached. Record a clipped
      // frame before starting the hardware reveal, without flashing the complete search field.
      searchLayer.let { layer ->
        layer.clipBounds = Rect()
        preparingReveal = layer.doOnPreDraw {
          layer.postOnAnimation(startPreparedReveal)
        }
      }
      paintSearch(searchTint)
    } else {
      animateSearch(open = false)
    }
  }

  private fun animateSearch(open: Boolean) {
    if (!isAttachedToWindow || !isHardwareAccelerated || 0 >= searchLayer.width || 0 >= searchLayer.height ||
      0 >= trailing.width || 0 >= trailing.height
    ) {
      resetSearchColor()
      finishTransition(open)
      return
    }

    // CircularReveal expects coordinates in its own view, not in the window or toolbar.
    val animator = searchLayer.let { layer ->
      val bounds = searchButtonBounds()
      offsetRectIntoDescendantCoords(layer, bounds)
      val width = layer.width
      val height = layer.height
      val x = (bounds.centerX() + (revealOffset?.x ?: 0)).coerceIn(0, width)
      val y = (bounds.centerY() + (revealOffset?.y ?: 0)).coerceIn(0, height)
      val radius = hypot(max(x, width - x).toDouble(), max(y, height - y).toDouble()).toFloat() + 1f
      ViewAnimationUtils.createCircularReveal(
        layer, x, y, if (open) { 0f } else { radius }, if (open) { radius } else { 0f }
      )
    }
    reveal = animator
    if (!open) {
      fadeSearchTo(searchTint)
    }
    animator.let {
      it.duration = if (open) { 300L } else { 240L }
      it.interpolator = FastOutSlowInInterpolator()
      it.addListener(object : AnimatorListenerAdapter() {
        override fun onAnimationEnd(animation: Animator) {
          if (animation === reveal) {
            reveal = null
            finishTransition(open)
            if (open) {
              fadeSearchTo(searchSurface)
            } else {
              resetSearchColor()
            }
          }
        }
      })
      it.start()
    }
  }

  private fun finishTransition(focus: Boolean, notifyClose: Boolean = true) {
    navigation.let {
      it.isVisible = null != activityState?.navigation && (keepsNavigation || !searchOpen)
      it.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_AUTO
    }
    // Keep the underlying button measured for the reverse reveal, even after rotation.
    contents.let {
      it.visibility = if (searchOpen) { INVISIBLE } else { VISIBLE }
      it.importantForAccessibility = if (searchOpen) {
        IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
      } else {
        IMPORTANT_FOR_ACCESSIBILITY_AUTO
      }
    }
    searchLayer.visibility = if (searchOpen) { View.VISIBLE } else { View.INVISIBLE }
    clearButton.visibility = if (searchOpen) { View.VISIBLE } else { View.INVISIBLE }
    query.isEnabled = searchOpen
    if (!searchOpen && notifyClose) {
      if (!query.text.isNullOrEmpty()) {
        query.text?.clear()
      }
      activityState?.onSearchMode?.invoke(false)
    } else if (focus) {
      focusSearch()
    }
  }

  private fun stopAnimation() {
    if (null != preparingReveal) {
      preparingReveal?.removeListener()
      preparingReveal = null
      searchLayer.let {
        it.removeCallbacks(startPreparedReveal)
        it.clipBounds = null
      }
    }
    val old = reveal
    reveal = null
    old?.cancel()
    searchFade?.cancel()
    searchFade = null
  }

  private fun settleSearch() {
    val revealing = searchTransitionActive
    if (revealing || null != searchFade) {
      // A pause may keep the same activity alive, including its Back callback and drawer lock.
      stopAnimation()
      resetSearchColor()
      if (revealing) {
        finishTransition(focus = false)
      }
    }
  }

  override fun onDetachedFromWindow() {
    normal.finishPop()
    settleSearch()
    pendingKeyboard = false
    removeCallbacks(showKeyboard)
    super.onDetachedFromWindow()
  }
}
