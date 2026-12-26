package com.roy.android.ripple.modules.settings

import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import com.roy.android.ripple.R

internal class SettingsPresenter {
  private val options = listOf(
    "" to R.string.language_system,
    "en" to R.string.language_english,
    "zh-CN" to R.string.language_simplified,
    "zh-TW" to R.string.language_traditional,
    "ja" to R.string.language_japanese,
    "ko" to R.string.language_korean
  )

  private fun currentTag(): String {
    val locales = AppCompatDelegate.getApplicationLocales()
    if (locales.isEmpty) {
      return ""
    }
    val locale = locales[0] ?: return ""
    return when {
      "zh" != locale.language                                               -> locale.language
      "Hant" == locale.script || locale.country in listOf("TW", "HK", "MO") -> "zh-TW"
      else                                                                  -> "zh-CN"
    }
  }

  fun entries(language: () -> Unit, help: () -> Unit): List<SettingsRow> {
    val tag = currentTag()
    val label = options.find { tag == it.first }?.second ?: R.string.language_system
    return listOf(
      SettingsRow(R.string.section_general, heading = true),
      SettingsRow(R.string.language_title, label, action = language),
      SettingsRow(R.string.section_support, heading = true),
      SettingsRow(HelpCenter.title, HelpCenter.summary, action = help)
    )
  }

  fun languages(done: () -> Unit): List<SettingsRow> {
    val current = currentTag()
    return options.map { (tag, label) ->
      SettingsRow(label, selected = tag == current) {
        done()
        if (tag != current) {
          AppCompatDelegate.setApplicationLocales(LocaleListCompat.forLanguageTags(tag))
        }
      }
    }
  }
}
