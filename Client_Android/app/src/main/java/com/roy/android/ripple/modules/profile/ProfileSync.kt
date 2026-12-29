package com.roy.android.ripple.modules.profile

import android.graphics.Bitmap
import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.Endpoint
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

internal fun validGender(value: String) = 32 >= value.codePointCount(0, value.length) && validProfileText(value)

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

// A reconnect may replace the socket and tokens, but never the account or trust boundary.
internal class ProfileOwner(val account: Int, endpoint: Endpoint) {
  private val ip = endpoint.ip
  private val port = endpoint.port
  private val ca = endpoint.ca.copyOf()

  fun matches(other: ProfileOwner) = account == other.account && ip == other.ip && port == other.port && ca.contentEquals(other.ca)
}

internal class ProfileEdit(
  val owner: ProfileOwner,
  val nickname: String?,
  avatar: ByteArray?,
  val bio: String?,
  val gender: String?
) {
  private val original = avatar?.copyOf()
  private val operation = newOperationId()
  val avatar get() = original?.copyOf()
  val id get() = operation.copyOf()
}

// Kept for one authenticated presenter only. No profile may leak across logouts or endpoint changes.
internal class ProfileSync(
  private val history: ChatHistory? = null,
  private val invalidate: (Int?) -> Unit = {},
  private val changed: (Map<Int, Long>) -> Unit = {},
  private val cacheProfile: (Int) -> Boolean = { false }
) {
  private var owner: ProfileOwner? = null
  var edit: ProfileEdit? = null
    private set
  private var visibility = 0L
  private val minimum = mutableMapOf<Int, Long>()
  var visible: Int? = null
  private var refreshedAt = 0L
  private val requested = linkedSetOf<Int>()
  private val previews = linkedMapOf<Int, RippleClient.Profile>()
  // Keep the owner's login address out of public profiles and persistent snapshots.
  var accountEmail: String? = null
    private set
  var state = Profiles()
    private set

  fun bind(account: Int, endpoint: Endpoint) {
    val previous = owner
    val active = ProfileOwner(account, endpoint)
    if (null != previous && !previous.matches(active)) {
      close()
    }
    owner = active
  }

  fun close() {
    ++visibility
    owner = null
    edit = null
    visible = null
    accountEmail = null
    refreshedAt = 0
    requested.clear()
    previews.clear()
    minimum.clear()
    state = Profiles()
  }

  fun restore(entries: Map<Int, UserProfile>) {
    state = state.copy(entries = entries + state.entries)
  }

  val hasWork get() = null != edit || requested.isNotEmpty() || previews.isNotEmpty()

  // Contact replies already include the metadata. Only visible rows need their JPEG.
  fun preview(profile: RippleClient.Profile): Boolean {
    val cached = state.entries[profile.id]
    if (!current(profile) || (null == cached && !profile.hasAvatar()) || (null != cached && cached.data.revision >= profile.revision)) {
      return false
    }
    return null == previews.put(profile.id, profile)
  }

  fun request(id: Int) {
    requested.add(id)
  }

  fun save(nickname: String?, avatar: ByteArray?, bio: String? = null, gender: String? = null): Boolean {
    val active = owner ?: return false
    if (null != edit || (null == avatar && null == nickname && null == bio && null == gender) ||
      (null != nickname && !validNickname(nickname)) || (null != bio && !validBio(bio)) ||
      (null != gender && !validGender(gender)) ||
      (null != avatar && RippleClient.MAX_AVATAR_BYTES < avatar.size)) {
      return false
    }
    edit = ProfileEdit(active, nickname, avatar, bio, gender)
    state = state.copy(saving = true, error = 0)
    return true
  }

  fun current(profile: RippleClient.Profile) = profile.revision >= maxOf(
    minimum[profile.id] ?: 0L, state.entries[profile.id]?.data?.revision ?: 0L
  )

  fun consume(link: RippleClient): Boolean {
    val batch = link.takeProfileChanges() ?: return false
    changes(batch.accessChanged, batch.revisions)
    return batch.accessChanged
  }

  fun changes(access: Boolean, revisions: Map<Int, Long>) {
    val account = owner?.account ?: return
    if (access) {
      ++visibility
      requested.clear()
      previews.clear()
      minimum.clear()
      state = state.copy(entries = state.entries.filterKeys { account == it })
      requested.add(account)
      visible?.let(requested::add)
      invalidate(null)
      return
    }
    changed(revisions)
    for ((id, revision) in revisions) {
      val cached = state.entries[id]?.data
      if (id != account && id != visible && null == cached && id !in requested && id !in previews) {
        continue
      }
      if (revision > maxOf(cached?.revision ?: 0L, minimum[id] ?: 0L)) {
        minimum[id] = revision
        previews.remove(id)
        if (id == visible || id == account) {
          requested.add(id)
        } else {
          state = state.copy(entries = state.entries - id)
        }
      }
    }
  }

  private fun denied(id: Int) {
    state = state.copy(entries = state.entries - id)
    previews.remove(id)
    minimum.remove(id)
    invalidate(id)
  }

  private fun failed(code: Int) = when (code) {
    RippleClient.RATE_LIMITED, RippleClient.INVALID, RippleClient.NOT_FOUND, RippleClient.PERMISSION_DENIED, RippleClient.UNSUPPORTED -> true
    else                                                                                                                            -> false
  }

  suspend fun submit(
    account: Int,
    send: suspend (ProfileEdit) -> Int,
    accepted: suspend (ProfileEdit) -> Int
  ): Int {
    val pending = edit ?: return RippleClient.OK
    val session = owner ?: return RippleClient.PROTOCOL_ERROR
    if (account != session.account || !pending.owner.matches(session)) {
      return RippleClient.PROTOCOL_ERROR
    }
    val result = send(pending)
    // A late response cannot clear a newer edit, even after reauthentication as the same user.
    if (session !== owner || pending !== edit) {
      return RippleClient.PROTOCOL_ERROR
    }
    if (RippleClient.OK != result && !failed(result)) {
      return result
    }
    edit = null
    state = state.copy(saving = false, error = if (RippleClient.OK == result) { 0 } else { R.string.profile_update_failed })
    return if (RippleClient.OK == result) { accepted(pending) } else { RippleClient.OK }
  }

  suspend fun synchronize(link: RippleClient, account: Int, reconnect: Boolean): Int {
    val session = owner ?: return RippleClient.PROTOCOL_ERROR
    if (account != session.account || account != link.userId) {
      return RippleClient.PROTOCOL_ERROR
    }
    consume(link)
    val now = SystemClock.elapsedRealtime()
    if (reconnect) {
      visible?.let(requested::add)
      minimum.keys.removeAll { account != it && visible != it && !cacheProfile(it) }
      state = state.copy(entries = state.entries.filterKeys { account == it || cacheProfile(it) })
    }
    if (reconnect || 20.seconds.inWholeMilliseconds <= now - refreshedAt) {
      refreshedAt = now
      requested.add(account)
      if (null == accountEmail) {
        val email = withContext(Dispatchers.IO) { link.accountEmail.takeIf { it.isNotEmpty() } }
        if (session !== owner) {
          return RippleClient.PROTOCOL_ERROR
        }
        accountEmail = email
      }
    }
    if (!hasWork) {
      return RippleClient.OK
    }
    val supported = withContext(Dispatchers.IO) { link.supportsProfiles() }
    if (session !== owner) {
      return RippleClient.PROTOCOL_ERROR
    }
    if (!supported) {
      edit = null
      requested.clear()
      previews.clear()
      state = state.copy(available = false, saving = false)
      return RippleClient.OK
    }
    state = state.copy(available = true)
    val saved = submit(account, { pending ->
      withContext(Dispatchers.IO) {
        link.updateProfile(pending.id, pending.nickname, pending.avatar, pending.bio, pending.gender)
      }
    }) { pending -> applyProfile(link, session, account, pending.avatar) }
    if (RippleClient.OK != saved) {
      return saved
    }
    for (id in requested.toList()) {
      previews.remove(id)
      if (!requested.remove(id)) {
        continue
      }
      val before = visibility
      val result = withContext(Dispatchers.IO) { link.findUser(id.toString()) }
      if (session !== owner) {
        return RippleClient.PROTOCOL_ERROR
      }
      consume(link)
      if (visibility != before) {
        break
      }
      if (failed(result)) {
        if (RippleClient.NOT_FOUND == result || RippleClient.PERMISSION_DENIED == result) {
          denied(id)
        }
        continue
      }
      if (RippleClient.OK != result) {
        return result
      }
      val code = applyProfile(link, session, id)
      if (RippleClient.OK != code) {
        return code
      }
    }
    // Interleave a single thumbnail with pending chat work on the serialized connection.
    val source = previews.values.firstOrNull() ?: return RippleClient.OK
    previews.remove(source.id)
    return accept(link, session, source, 160)
  }

  private suspend fun applyProfile(link: RippleClient, session: ProfileOwner, id: Int, uploaded: ByteArray? = null): Int {
    val profile = link.profile ?: return RippleClient.PROTOCOL_ERROR
    if (id != profile.id) {
      return RippleClient.PROTOCOL_ERROR
    }
    return accept(link, session, profile, 512, uploaded)
  }

  private suspend fun accept(link: RippleClient, session: ProfileOwner, profile: RippleClient.Profile, size: Int, uploaded: ByteArray? = null): Int {
    val before = visibility
    val id = profile.id
    consume(link)
    if (before != visibility || !current(profile)) {
      return RippleClient.OK
    }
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
      if (session !== owner) {
        return RippleClient.PROTOCOL_ERROR
      }
      consume(link)
      if (before != visibility || !current(profile)) {
        return RippleClient.OK
      }
      if (null != bytes) {
        photo = withContext(Dispatchers.Default) {
          try {
            ChatAttachment.decode(bytes, size)
          } catch (x: Throwable) {
            null
          }
        }
        if (null != photo && session === owner && before == visibility && cacheProfile(id)) {
          history?.savePhoto(id, profile.idAvatar, bytes)
        }
      } else if (RippleClient.PERMISSION_DENIED == status) {
        denied(id)
        return RippleClient.OK
      } else if (!failed(status) && RippleClient.OK != status) {
        return status
      }
    }
    if (session !== owner || before != visibility || !current(profile)) {
      return RippleClient.OK
    }
    minimum.remove(id)
    if (512 == size) {
      requested.remove(id)
    }
    if (null == cached || cached.data.revision < profile.revision || (cached.data.revision == profile.revision && cached.photo !== photo)) {
      val thumbnail = if (null != same && same.photo === photo) { same.thumbnail } else { 160 == size }
      state = state.copy(entries = state.entries + (id to UserProfile(profile, photo, thumbnail)))
    }
    return RippleClient.OK
  }
}
