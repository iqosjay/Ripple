package com.roy.android.ripple.modules.profile

import android.graphics.Bitmap
import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.modules.chat.ChatAttachment
import com.roy.android.ripple.modules.chat.demoPeer
import com.roy.android.ripple.modules.chat.newOperationId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.time.Duration.Companion.seconds

internal class UserProfile(val data: DemoClient.Profile, val photo: Bitmap?) {
  val name get() = data.nickname
}

internal data class Profiles(
  val entries: Map<Int, UserProfile> = emptyMap(),
  val available: Boolean? = null,
  val saving: Boolean = false,
  val error: Int = 0
)

internal fun validNickname(value: String): Boolean {
  if (value.isBlank() || value.trim() != value || value.codePointCount(0, value.length) !in 1..32) {
    return false
  }
  var index = 0
  while (index < value.length) {
    val code = value.codePointAt(index)
    if (Character.isISOControl(code) || code in 0xD800..0xDFFF || 0x061C == code || code in 0x200E..0x200F ||
      code in 0x2028..0x202E || code in 0x2066..0x206F) {
      return false
    }
    index += Character.charCount(code)
  }
  return true
}

// Kept for one authenticated presenter only. No profile may leak across logouts or endpoint changes.
internal class ProfileSync {
  private class Edit(val nickname: String?, val avatar: ByteArray?, val operation: ByteArray = newOperationId())
  private var edit: Edit? = null
  private var refreshedAt = 0L
  private val requested = linkedSetOf<Int>()
  var state = Profiles()
    private set

  fun request(id: Int) {
    requested.add(id)
  }

  fun save(nickname: String?, avatar: ByteArray?): Boolean {
    if (null != edit || (null == avatar && null == nickname) || (null != nickname && !validNickname(nickname)) ||
      (null != avatar && DemoClient.MAX_AVATAR_BYTES < avatar.size)) {
      return false
    }
    edit = Edit(nickname, avatar)
    state = state.copy(saving = true, error = 0)
    return true
  }

  private fun failed(code: Int) = when (code) {
    DemoClient.INVALID, DemoClient.NOT_FOUND, DemoClient.PERMISSION_DENIED, DemoClient.UNSUPPORTED -> true
    else                                                                                          -> false
  }

  suspend fun synchronize(link: DemoClient, account: Int, reconnect: Boolean): Int {
    val now = SystemClock.elapsedRealtime()
    if (reconnect || 20.seconds.inWholeMilliseconds <= now - refreshedAt) {
      refreshedAt = now
      requested.add(account)
      demoPeer(account)?.let(requested::add)
    }
    if (null == edit && requested.isEmpty()) {
      return DemoClient.OK
    }
    if (!withContext(Dispatchers.IO) { link.supportsProfiles() }) {
      edit = null
      requested.clear()
      state = state.copy(available = false, saving = false)
      return DemoClient.OK
    }
    state = state.copy(available = true)
    val pending = edit
    if (null != pending) {
      val result = withContext(Dispatchers.IO) {
        link.updateProfile(pending.operation, pending.nickname, pending.avatar)
      }
      if (DemoClient.OK != result && !failed(result)) {
        return result
      }
      edit = null
      state = state.copy(saving = false, error = if (DemoClient.OK == result) { 0 } else { R.string.profile_update_failed })
      if (DemoClient.OK == result) {
        requested.remove(account)
        val code = applyProfile(link, account)
        if (DemoClient.OK != code) {
          return code
        }
      }
    }
    for (id in requested.toList()) {
      requested.remove(id)
      val result = withContext(Dispatchers.IO) { link.findUser(id) }
      if (failed(result)) {
        state = state.copy(entries = state.entries - id)
        continue
      }
      if (DemoClient.OK != result) {
        return result
      }
      val code = applyProfile(link, id)
      if (DemoClient.OK != code) {
        return code
      }
    }
    return DemoClient.OK
  }

  private suspend fun applyProfile(link: DemoClient, id: Int): Int {
    val profile = withContext(Dispatchers.IO) { link.profile } ?: return DemoClient.PROTOCOL_ERROR
    if (id != profile.id) {
      return DemoClient.PROTOCOL_ERROR
    }
    val cached = state.entries[id]
    var photo = cached?.takeIf { profile.idAvatar.contentEquals(it.data.idAvatar) }?.photo
    if (profile.hasAvatar() && null == photo) {
      val (bytes, status) = withContext(Dispatchers.IO) { link.downloadAvatar(profile) to link.downloadStatus }
      if (null != bytes) {
        photo = withContext(Dispatchers.Default) {
          try {
            ChatAttachment.decode(bytes, 512)
          } catch (x: Throwable) {
            null
          }
        }
      } else if (!failed(status) && DemoClient.OK != status) {
        return status
      }
    }
    if (null == cached || cached.data.revision < profile.revision || (cached.data.revision == profile.revision && cached.photo !== photo)) {
      state = state.copy(entries = state.entries + (id to UserProfile(profile, photo)))
    }
    return DemoClient.OK
  }
}
