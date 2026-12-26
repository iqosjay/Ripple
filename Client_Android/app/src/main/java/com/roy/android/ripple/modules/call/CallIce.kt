package com.roy.android.ripple.modules.call

import com.roy.android.ripple.core.RippleClient
import org.webrtc.PeerConnection

internal object CallIce {
  private val candidateType = Regex("""^(?:a=)?candidate:\S+\s+\d+\s+\S+\s+\d+\s+\S+\s+\d+\s+typ\s+(\w+)(?:\s|$)""", RegexOption.IGNORE_CASE)

  private fun relay(url: String) = url.startsWith("turn:") || url.startsWith("turns:")

  fun canRelay(ice: RippleClient.CallIce?) = ice?.getURLs()?.any(::relay) ?: false

  // Only the authenticated call setup supplies servers. Never infer them from peer SDP.
  fun configuration(ice: RippleClient.CallIce?, localNetwork: Boolean): PeerConnection.RTCConfiguration {
    val servers = if (null == ice) {
      emptyList()
    } else {
      ice.getURLs().mapNotNull { url ->
        when {
          relay(url)                              -> PeerConnection.IceServer.builder(url)
            .setUsername(ice.username)
            .setPassword(ice.credential)
            .createIceServer()
          localNetwork && url.startsWith("stun:") -> PeerConnection.IceServer.builder(url).createIceServer()
          else                                    -> null
        }
      }
    }
    return PeerConnection.RTCConfiguration(servers).apply {
      this.sdpSemantics = PeerConnection.SdpSemantics.UNIFIED_PLAN
      this.bundlePolicy = PeerConnection.BundlePolicy.MAXBUNDLE
      if (!localNetwork) {
        this.iceTransportsType = PeerConnection.IceTransportsType.RELAY
      }
    }
  }

  fun accepts(candidate: String, configured: Boolean = false): Boolean {
    if (candidate.any { it.isISOControl() }) {
      return false
    }
    val type = candidateType.find(candidate)?.groupValues?.get(1) ?: return false
    return when (type.lowercase()) {
      "host"                     -> true
      "srflx", "prflx", "relay"  -> configured
      else                       -> false
    }
  }

  fun description(sdp: String, configured: Boolean = false): String {
    return sdp.lineSequence()
      .filter { !it.startsWith("a=candidate:", ignoreCase = true) || accepts(it, configured) }
      .joinToString("\r\n")
  }
}
