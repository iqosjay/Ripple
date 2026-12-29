package com.roy.android.ripple.modules.profile

import android.content.ContentResolver
import android.net.Uri
import com.roy.android.ripple.R
import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.media.ChatAttachment
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Retained by the launcher across rotation. A selection never outlives its account or parent.
internal class AvatarCropPresenter(
  private val chat: ChatPresenter,
  val owner: Int,
  val parent: String,
  private val group: Boolean,
  resolver: ContentResolver,
  uri: Uri,
  private val capture: File?
) {
  data class State(val photo: AvatarPhoto? = null, val busy: Boolean = true, val error: Int = 0, val done: Boolean = false)

  private val scope = MainScope()
  private val session = chat.profileSession
  private var submitted = false
  val state = MutableStateFlow(State())

  init {
    scope.launch {
      state.value = try {
        val source = withContext(Dispatchers.IO) { AvatarPhoto(ChatAttachment.readSource(resolver, uri)) }
        State(source, busy = false)
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        State(busy = false, error = R.string.media_invalid)
      } finally {
        capture?.delete()
      }
    }
  }

  fun submit() {
    val current = state.value
    val image = current.photo ?: return
    if (current.busy || current.done || !chat.signedIn || owner != chat.userId || session !== chat.profileSession) {
      return
    }
    val square = image.crop.square()
    state.value = current.copy(busy = true, error = 0)
    scope.launch {
      val result = try {
        withContext(Dispatchers.Default) {
          image.export(square, if (group) { GroupReply.MAX_AVATAR_BYTES } else { RippleClient.MAX_AVATAR_BYTES })
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        fail(R.string.media_invalid)
        return@launch
      }
      if (!chat.signedIn || owner != chat.userId || session !== chat.profileSession) {
        return@launch
      }
      if (group) {
        chat.groups.creation.let {
          it.avatar = result
          it.error = 0
        }
        state.value = current.copy(done = true)
      } else {
        submitted = true
        if (!chat.updateProfile(owner, avatar = result.data)) {
          fail(R.string.profile_update_failed)
        }
      }
    }
  }

  fun observe(status: ChatState) {
    val profiles = status.profiles
    if (!submitted || owner != status.userId || session !== chat.profileSession || profiles.saving) {
      return
    }
    submitted = false
    if (0 != profiles.error || !(profiles.available ?: false) || null == profiles.entries[owner]?.photo) {
      fail(R.string.profile_update_failed)
    } else {
      state.value = state.value.copy(done = true)
    }
  }

  private fun fail(error: Int) {
    submitted = false
    state.value = state.value.copy(busy = false, error = error)
  }

  fun close() {
    scope.cancel()
    capture?.delete()
  }
}
