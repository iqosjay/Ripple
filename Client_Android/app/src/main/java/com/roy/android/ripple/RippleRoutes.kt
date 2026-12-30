package com.roy.android.ripple

// These strings also identify activities in saved instance state. Keep their values stable.
internal object RippleRoutes {
  const val STATE_KEY = "routes"                // Bundle key for the ordered activity stack.
  const val LOGIN = "login"                     // Root for a signed-out account.
  const val REGISTER = "register"               // Email verification and first password.
  const val RESET = "reset-password"            // Verify a mailbox before replacing the password.
  const val DIALOGS = "dialogs"                 // Root for a signed-in account.
  const val CONTACTS = "contacts"               // Available private chat recipients.
  const val NOTIFICATIONS = "notifications"     // Friend, group and device notices.
  const val SECURITY = "security/"              // Device list or a single approval request.
  const val SCAN = "scan"                      // Scan a Ripple contact or group code.
  const val ARCHIVED = "archived"
  const val AVATAR_CROP = "avatar_crop"       // Valid only with a retained crop session.
  const val QR_CODE = "qr"                     // The parent owns the displayed identity.
  const val GROUP_CREATE = "group/create"       // Create a group or join by number.
  const val CHAT = "chat"                       // Current private conversation.
  const val DEBUG = "debug"                     // Server settings after local verification.
  const val SETTINGS = "settings"               // Language and help entry points.
  const val CACHE = "settings/cache"          // Local media and conversation summaries.
  const val LANGUAGE = "language"               // App language selection.
  const val HELP = "help"                       // Help topics and answers.
  const val ABOUT = "about"                     // App version, project links and contact information.
  const val LICENSES = "licenses"               // Third-party notices and licenses.
  const val LICENSE_DETAIL = "licenses/"        // Suffix identifies a bundled component.
  const val THEME = "theme"                     // Theme selection and appearance options.

  private const val DIRECT = "chat/user/"       // Suffix identifies the friend in a private conversation.
  private const val LOOKUP = "contacts/find/"  // Only an explicitly submitted public ID is retained.
  private const val PROFILE = "profile/"        // Suffix identifies the user whose profile is open.
  private const val GROUP_CHAT = "chat/group/"  // Suffix identifies the active group conversation.
  private const val GROUP_EDIT = "group/edit/"  // Editing belongs to the current group owner.
  private const val GROUP_DETAILS = "group/"    // Suffix must match the group ID in the parent chat.

  fun direct(userId: Int) = build(DIRECT, userId)
  fun lookup(userId: Int) = build(LOOKUP, userId)
  fun profile(userId: Int) = build(PROFILE, userId)
  fun groupChat(groupId: Int) = build(GROUP_CHAT, groupId)
  fun groupEdit(groupId: Int) = build(GROUP_EDIT, groupId)
  fun groupEditId(route: String) = parse(GROUP_EDIT, route)
  fun groupDetails(groupId: Int) = build(GROUP_DETAILS, groupId)

  fun directId(route: String) = parse(DIRECT, route)
  fun lookupId(route: String) = parse(LOOKUP, route)
  fun profileId(route: String) = parse(PROFILE, route)
  fun groupChatId(route: String) = parse(GROUP_CHAT, route)
  fun groupDetailsId(route: String) = parse(GROUP_DETAILS, route)

  private fun build(prefix: String, id: Int): String {
    require(0 < id)
    return "$prefix$id"
  }

  private fun parse(prefix: String, route: String): Int? {
    if (!route.startsWith(prefix)) {
      return null
    }
    val id = route.substring(prefix.length).toIntOrNull() ?: return null
    // Accept only the canonical decimal representation emitted by build().
    return id.takeIf { 0 < it && route == "$prefix$it" }
  }
}
