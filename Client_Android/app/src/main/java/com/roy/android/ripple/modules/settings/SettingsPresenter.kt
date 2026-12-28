package com.roy.android.ripple.modules.settings

import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import com.roy.android.ripple.R
import com.roy.android.ripple.base.EventCenter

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

  fun entries(
    language: () -> Unit,
    cache: (() -> Unit)?,
    help: () -> Unit,
    tag: String = currentTag(),
    background: List<SettingsRow> = emptyList()
  ): List<SettingsRow> {
    val label = options.find { tag == it.first }?.second ?: R.string.language_system
    return buildList {
      add(SettingsRow(R.string.section_general, heading = true))
      add(SettingsRow(R.string.language_title, label, action = language))
      addAll(background)
      if (null != cache) {
        add(SettingsRow(R.string.cache_title, R.string.cache_summary, action = cache))
      }
      add(SettingsRow(R.string.section_support, heading = true))
      add(SettingsRow(HelpCenter.title, HelpCenter.summary, action = help))
    }
  }

  fun languages(done: (String?) -> Unit): List<SettingsRow> {
    val current = currentTag()
    return options.map { (tag, label) ->
      SettingsRow(label, selected = tag == current) {
        done(tag.takeUnless { it == current })
      }
    }
  }

  fun applyLanguage(tag: String) {
    AppCompatDelegate.setApplicationLocales(LocaleListCompat.forLanguageTags(tag))
    // Choosing the system language explicitly may leave the effective locale unchanged.
    EventCenter.languagePreferenceChanged.broadcast()
  }
}
