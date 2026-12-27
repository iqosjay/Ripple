package com.roy.android.ripple.modules.profile

import android.graphics.Bitmap
import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.storage.ChatHistory
import java.security.MessageDigest
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal class UserProfile(val data: RippleClient.Profile, val photo: Bitmap?, val thumbnail: Boolean = false) {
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
  return validProfileText(value)
}

internal fun validBio(value: String) = 140 >= value.codePointCount(0, value.length) && validProfileText(value)

private fun validProfileText(value: String): Boolean {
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
internal class ProfileSync(
  private val history: ChatHistory? = null,
  private val cacheProfile: (Int) -> Boolean = { false }
) {
  private class Edit(val nickname: String?, val avatar: ByteArray?, val bio: String?, val operation: ByteArray = newOperationId())
  private var edit: Edit? = null
  private var refreshedAt = 0L
  private val requested = linkedSetOf<Int>()
  private val previews = linkedMapOf<Int, RippleClient.Profile>()
  // Keep the owner's login address out of public profiles and persistent snapshots.
  var accountEmail: String? = null
    private set
  var state = Profiles()
    private set

  fun restore(entries: Map<Int, UserProfile>) {
    state = state.copy(entries = entries + state.entries)
  }

  val hasWork get() = null != edit || requested.isNotEmpty() || previews.isNotEmpty()

  // Contact replies already include the metadata. Only visible rows need their JPEG.
  fun preview(profile: RippleClient.Profile): Boolean {
    val cached = state.entries[profile.id]
    if ((null == cached && !profile.hasAvatar()) || (null != cached && cached.data.revision >= profile.revision)) {
      return false
    }
    return null == previews.put(profile.id, profile)
  }

  fun request(id: Int) {
    requested.add(id)
  }

  fun save(nickname: String?, avatar: ByteArray?, bio: String? = null): Boolean {
    if (null != edit || (null == avatar && null == nickname && null == bio) ||
      (null != nickname && !validNickname(nickname)) || (null != bio && !validBio(bio)) ||
      (null != avatar && RippleClient.MAX_AVATAR_BYTES < avatar.size)) {
      return false
    }
    edit = Edit(nickname, avatar, bio)
    state = state.copy(saving = true, error = 0)
    return true
  }

  private fun failed(code: Int) = when (code) {
    RippleClient.RATE_LIMITED, RippleClient.INVALID, RippleClient.NOT_FOUND, RippleClient.PERMISSION_DENIED, RippleClient.UNSUPPORTED -> true
    else                                                                                          -> false
  }

  suspend fun synchronize(link: RippleClient, account: Int, reconnect: Boolean): Int {
    val now = SystemClock.elapsedRealtime()
    if (reconnect || 20.seconds.inWholeMilliseconds <= now - refreshedAt) {
      refreshedAt = now
      requested.add(account)
      if (null == accountEmail) {
        accountEmail = withContext(Dispatchers.IO) { link.accountEmail.takeIf { it.isNotEmpty() } }
      }
    }
    if (!hasWork) {
      return RippleClient.OK
    }
    if (!withContext(Dispatchers.IO) { link.supportsProfiles() }) {
      edit = null
      requested.clear()
      previews.clear()
      state = state.copy(available = false, saving = false)
      return RippleClient.OK
    }
    state = state.copy(available = true)
    val pending = edit
    if (null != pending) {
      val result = withContext(Dispatchers.IO) {
        link.updateProfile(pending.operation, pending.nickname, pending.avatar, pending.bio)
      }
      if (RippleClient.OK != result && !failed(result)) {
        return result
      }
      edit = null
      state = state.copy(saving = false, error = if (RippleClient.OK == result) { 0 } else { R.string.profile_update_failed })
      if (RippleClient.OK == result) {
        requested.remove(account)
        val code = applyProfile(link, account, pending.avatar)
        if (RippleClient.OK != code) {
          return code
        }
      }
    }
    for (id in requested.toList()) {
      previews.remove(id)
      requested.remove(id)
      val result = withContext(Dispatchers.IO) { link.findUser(id.toString()) }
      if (failed(result)) {
        if (RippleClient.NOT_FOUND == result) {
          state = state.copy(entries = state.entries - id)
        }
        continue
      }
      if (RippleClient.OK != result) {
        return result
      }
      val code = applyProfile(link, id)
      if (RippleClient.OK != code) {
        return code
      }
    }
    // Interleave a single thumbnail with pending chat work on the serialized connection.
    val source = previews.values.firstOrNull() ?: return RippleClient.OK
    previews.remove(source.id)
    return accept(link, source, 160)
  }

  private suspend fun applyProfile(link: RippleClient, id: Int, uploaded: ByteArray? = null): Int {
    val profile = withContext(Dispatchers.IO) { link.profile } ?: return RippleClient.PROTOCOL_ERROR
    if (id != profile.id) {
      return RippleClient.PROTOCOL_ERROR
    }
    return accept(link, profile, 512, uploaded)
  }

  private suspend fun accept(link: RippleClient, profile: RippleClient.Profile, size: Int, uploaded: ByteArray? = null): Int {
    val id = profile.id
    val cached = state.entries[id]
    // People outside the account cache have no local original to open from a thumbnail.
    val same = cached?.takeIf { profile.idAvatar.contentEquals(it.data.idAvatar) }
    var photo = same?.takeUnless { it.thumbnail && 160 < size && !cacheProfile(id) }?.photo
    if (profile.hasAvatar() && null == photo) {
      photo = history?.photo(id, profile.idAvatar, size)
    }
    if (profile.hasAvatar() && null == photo) {
      val (bytes, status) = withContext<Pair<ByteArray?, Int>>(Dispatchers.IO) {
        // Reuse only a server-confirmed JPEG. The server may have normalized or replaced it.
        if (null != uploaded && profile.sizeBytes == uploaded.size && profile.sha256.contentEquals(MessageDigest.getInstance("SHA-256").digest(uploaded))) {
          uploaded to RippleClient.OK
        } else {
          link.downloadAvatar(profile) to link.downloadStatus
        }
      }
      if (null != bytes) {
        photo = withContext(Dispatchers.Default) {
          try {
            ChatAttachment.decode(bytes, size)
          } catch (x: Throwable) {
            null
          }
        }
        if (null != photo && cacheProfile(id)) {
          history?.savePhoto(id, profile.idAvatar, bytes)
        }
      } else if (!failed(status) && RippleClient.OK != status) {
        return status
      }
    }
    if (null == cached || cached.data.revision < profile.revision || (cached.data.revision == profile.revision && cached.photo !== photo)) {
      val thumbnail = if (null != same && same.photo === photo) { same.thumbnail } else { 160 == size }
      state = state.copy(entries = state.entries + (id to UserProfile(profile, photo, thumbnail)))
    }
    return RippleClient.OK
  }
}
