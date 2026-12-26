package com.roy.android.ripple.modules.chat.recording

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// Each press owns its recorder. Late callbacks must never acquire the next press's resources.
internal class RecordingSession(
  context: Context,
  val video: Boolean,
  onLimit: () -> Unit,
  onError: () -> Unit
) {
  val camera = if (video) { RoundVideoRecorder(context, onLimit, onError) } else { null }
  private val voice = if (video) { null } else { VoiceRecorder(context, onLimit, onError) }

  suspend fun start(): Boolean = camera?.start() ?: withContext(Dispatchers.IO) { checkNotNull(voice).start() }

  suspend fun level(): Float {
    val recorder = voice ?: return 0f
    return withContext(Dispatchers.IO) { recorder.amplitude() }
  }

  suspend fun finish(): ByteArray? {
    val recorder = voice ?: return camera?.finish()
    return withContext(Dispatchers.IO) { recorder.finish() }
  }

  fun cancel() {
    camera?.cancel()
    voice?.cancel()
  }
}
