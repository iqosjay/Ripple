package com.roy.android.ripple.modules.about

import android.content.res.AssetManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException

internal class LicenseDetailPresenter(private val notice: LicenseNotice) {
  suspend fun read(assets: AssetManager): String? = withContext(Dispatchers.IO) {
    try {
      notice.files.joinToString("\n\n") { file ->
        assets.open(file).bufferedReader(Charsets.UTF_8).use { it.readText().trimEnd() }
      }.takeIf { it.isNotBlank() }
    } catch (x: Throwable) {
      if (x !is IOException) {
        throw x
      }
      null
    }
  }
}
