package com.roy.android.ripple.modules.call

// Direct calls share WebView2's host-only policy for both trickled and embedded candidates.
internal object CallIce {
  private val host = Regex("""^(?:a=)?candidate:\S+\s+\d+\s+\S+\s+\d+\s+\S+\s+\d+\s+typ\s+host(?:\s|$)""", RegexOption.IGNORE_CASE)

  fun accepts(candidate: String): Boolean {
    return candidate.none { it.isISOControl() } && host.containsMatchIn(candidate)
  }

  fun description(sdp: String): String {
    return sdp.lineSequence()
      .filter { !it.startsWith("a=candidate:", ignoreCase = true) || accepts(it) }
      .joinToString("\r\n")
  }
}
