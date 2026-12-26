package com.roy.android.ripple.modules.chat.message

internal object MessageText {
  private const val MAX_BYTES = 4096

  // Pasted Windows line endings should count as a single wire byte.
  fun normalize(text: String) = text.replace("\r\n", "\n")

  fun valid(text: String): Boolean {
    if (text.isBlank() || MAX_BYTES < text.length || text.any { '\n' != it && it.isISOControl() }) {
      return false
    }
    // Android's default UTF-8 encoder silently replaces unpaired UTF-16 surrogates.
    val bytes = text.toByteArray()
    return MAX_BYTES >= bytes.size && text == bytes.decodeToString()
  }
}
