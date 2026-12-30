package com.roy.android.ripple.modules.notifications

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.Person
import com.roy.android.ripple.App
import com.roy.android.ripple.R
import com.roy.android.ripple.core.DialogReply
import com.roy.android.ripple.modules.call.CallSession
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.main.LauncherActivity
import java.util.UUID

// Notifications never contain message bodies, credentials or call signaling data.
internal class InboxService : Service(), ChatPresenter.Background {
  private companion object {
    const val CALLS = "calls"
    const val MESSAGES = "messages"
    const val STATUS = 1
    const val CALL = 2
    const val MESSAGE = 3
    const val DISABLE = "disable"
  }

  private val inbox get() = (application as App).inbox
  private val manager by lazy { getSystemService(NotificationManager::class.java) }
  private val events = InboxEvents()
  private val taps = mutableMapOf<Int, String>()
  private var chat: ChatPresenter? = null
  private var securityTarget: String? = null
  private var foregroundId = 0
  private var invitation: CallSession? = null
  private var answer: String? = null
  private var reject: String? = null

  override fun onBind(intent: Intent?) = null

  override fun onCreate() {
    super.onCreate()
    if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
      val calls = NotificationChannel(CALLS, getString(R.string.inbox_calls), NotificationManager.IMPORTANCE_HIGH).apply {
        this.enableVibration(true)
        this.setSound(
          RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE),
          AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).build()
        )
      }
      manager.createNotificationChannels(listOf(
        ConnectionChannel.create(this),
        NotificationChannel(MESSAGES, getString(R.string.inbox_messages), NotificationManager.IMPORTANCE_DEFAULT),
        calls
      ))
    }
  }

  private fun activity(action: String) = PendingIntent.getActivity(
    this, 0, Intent(this, LauncherActivity::class.java).setAction(action)
      .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE
  )

  private fun command(action: String) = PendingIntent.getService(
    this, 0, Intent(this, InboxService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE
  )

  private fun builder(channel: String) = NotificationCompat.Builder(this, channel)
    .setSmallIcon(R.drawable.ic_inbox_notification)
    .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val action = intent?.action
    if (null != action) {
      when (action) {
        DISABLE -> inbox.enable(false)
        reject  -> invitation?.let { chat?.calls?.notificationAction(it, false) }
      }
      if (null == chat) {
        stopSelf(startId)
      }
      return START_NOT_STICKY
    }
    chat = inbox.started(this)
    if (null == chat) {
      stopSelf(startId)
    } else {
      // Service creation can finish after the host has already paused.
      showConnection()
    }
    return START_NOT_STICKY
  }

  internal fun showConnection() {
    val presenter = chat ?: return
    if (presenter.resumed || !presenter.signedIn || null != invitation || STATUS == foregroundId || !inbox.enabled || !inbox.permitted) {
      return
    }
    // Android still requires a foreground notification when the user hides this channel.
    val status = builder(ConnectionChannel.ID)
      .setContentTitle(getString(R.string.app_name))
      .setContentText(getString(R.string.inbox_listening))
      .setContentIntent(activity(ConnectionChannel.ID))
      .setOngoing(true)
      .setSilent(true)
      .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      .addAction(0, getString(R.string.inbox_disable), command(DISABLE))
      .build()
    try {
      startForeground(STATUS, status)
      foregroundId = STATUS
    } catch (x: Throwable) {
      stopSelf()
    }
  }

  private fun hideForeground() {
    if (0 != foregroundId) {
      stopForeground(STOP_FOREGROUND_REMOVE)
      foregroundId = 0
    }
  }

  @SuppressLint("MissingPermission")
  private fun post(channel: String, tag: String?, id: Int, notification: Notification): Boolean {
    if (!inbox.permitted || (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT &&
        NotificationManager.IMPORTANCE_NONE == manager.getNotificationChannel(channel)?.importance)) {
      return false
    }
    return try {
      manager.notify(tag, id, notification)
      true
    } catch (x: Throwable) {
      false
    }
  }

  override fun incoming(call: CallSession, label: String?): Boolean {
    val peer = Person.Builder().setName(label?.takeIf { it.isNotBlank() } ?: getString(R.string.profile_default_name, call.peer.toString())).build()
    val accept = UUID.randomUUID().toString()
    val decline = UUID.randomUUID().toString()
    val notice = builder(CALLS)
      .setCategory(NotificationCompat.CATEGORY_CALL)
      .setPriority(NotificationCompat.PRIORITY_MAX)
      .setContentText(getString(if (call.video) { R.string.call_incoming_video } else { R.string.call_incoming_voice }))
      .setOngoing(true)
      .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      .setTimeoutAfter(47_000L)
      .setContentIntent(activity(CALLS))
      .setStyle(NotificationCompat.CallStyle.forIncomingCall(peer, command(decline), activity(accept)).setIsVideo(call.video))
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
      notice.setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE))
    }
    if (!inbox.permitted || (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT &&
        NotificationManager.IMPORTANCE_NONE == manager.getNotificationChannel(CALLS)?.importance)) {
      return false
    }
    try {
      // Android associates a CallStyle alert with the foreground service by notification ID.
      // Give the invitation its own high-importance channel, then restore the silent status.
      startForeground(CALL, notice.build())
      foregroundId = CALL
    } catch (x: Throwable) {
      return false
    }
    invitation = call
    answer = accept
    reject = decline
    return true
  }

  override fun cancelIncoming() {
    if (null == invitation) {
      return
    }
    clearInvitation()
    if (true == chat?.resumed) {
      hideForeground()
    } else {
      showConnection()
    }
    manager.cancel(CALL)
  }

  private fun clearInvitation() {
    invitation = null
    answer = null
    reject = null
  }

  internal fun securityTarget(action: String?): String? = securityTarget?.takeIf { null != action && action == taps[0] }

  internal fun resumed(action: String?): Int? {
    // Resolve the one-use tap before removing alerts. Dismissal never changes unread state.
    val room = handle(action)
    clearAlerts()
    return room
  }

  // LauncherActivity is exported. Accept only one-use, unpredictable actions issued by this instance.
  private fun handle(action: String?): Int? {
    if (null == action) {
      return null
    }
    if (action == answer) {
      val call = invitation ?: return null
      answer = null
      chat?.calls?.notificationAction(call, true)
      return null
    }
    return taps.entries.firstOrNull { it.value == action }?.key
  }

  private fun cancelMessage(room: Int) {
    if (0 == room) {
      securityTarget = null
    }
    if (null != taps.remove(room)) {
      manager.cancel(room.toString(), MESSAGE)
    }
  }

  override fun synced(chat: ChatPresenter, foreground: Boolean) {
    if (!inbox.permitted || !chat.signedIn) {
      stopSelf()
      return
    }
    val settings = chat.history.drafts.dialogs
    val tips = mutableMapOf<Int, InboxTip>()
    for ((id, dialog) in chat.direct.dialogs) {
      val last = dialog.last ?: continue
      tips[id] = InboxTip(last.id, dialog.unread, last.sender != chat.userId, settings[id].muted || !settings[id].visible(last.id))
    }
    for ((id, room) in chat.groups.threads) {
      val last = room.recent ?: room.messages.lastOrNull()
      val policy = settings[-id]
      val muted = if (0 == policy.dirty and DialogReply.MUTED) { room.muted } else { policy.muted }
      tips[-id] = InboxTip(last?.id ?: 0L, room.unread, null != last && last.sender != chat.userId, muted)
    }
    val center = chat.notifications
    val entries = center.entries(chat).filter { event ->
      val group = event.group
      0 == group || true != tips[-group]?.muted
    }
    val unread = center.summary(entries).unread
    val notices = entries.filter { it.seenId in unread }
    val transfer = notices.singleOrNull()?.security?.takeIf { it.action && it.pending }
    tips[0] = InboxTip(0L, 0, false, false, unread.size, unread)
    events.update(tips, foreground, ::cancelMessage) { room, request ->
      val title = when {
        0 == room -> getString(R.string.app_name)
        0 > room  -> chat.groups.threads[-room]?.name
        else      -> chat.contacts.friend(room)?.nickname
      }
      val body = when {
        !request                                       -> R.string.inbox_message
        null != transfer                               -> R.string.notice_request
        1 != notices.size                              -> R.string.notice_activity
        NoticeTab.SECURITY == notices.first().tab      -> R.string.notice_security_update
        NoticeTab.GROUPS == notices.first().tab        -> R.string.inbox_request
        NoticeStatus.INCOMING == notices.first().status -> R.string.inbox_friend
        else                                           -> R.string.notice_activity
      }
      val token = UUID.randomUUID().toString()
      val notice = builder(MESSAGES)
        .setCategory(NotificationCompat.CATEGORY_MESSAGE)
        .setContentTitle(title ?: getString(R.string.app_name))
        .setContentText(getString(body))
        .setContentIntent(activity(token))
        .setAutoCancel(true)
        .build()
      if (post(MESSAGES, room.toString(), MESSAGE, notice)) {
        taps[room] = token
        if (0 == room) {
          securityTarget = transfer?.id
        }
      }
    }
  }

  private fun clearAlerts() {
    clearInvitation()
    hideForeground()
    taps.keys.toList().forEach(::cancelMessage)
  }

  override fun signedOut() {
    clearAlerts()
    stopSelf()
  }

  override fun onDestroy() {
    clearAlerts()
    inbox.stopped(this)
    chat = null
    super.onDestroy()
  }
}
