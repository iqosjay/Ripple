package com.roy.android.ripple.modules.call

import org.webrtc.AudioTrack

// WebRTC returns whether the flag changed. A newly created track is already enabled.
internal fun AudioTrack.applyMute(muted: Boolean) {
  val desired = !muted
  if (desired != enabled()) {
    setEnabled(desired)
    check(desired == enabled())
  }
}
