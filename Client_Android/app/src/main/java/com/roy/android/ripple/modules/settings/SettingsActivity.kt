package com.roy.android.ripple.modules.settings

import android.view.View
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity

internal abstract class SettingsPage<P>(route: String, presenter: P, title: Int) : BaseActivity<P>(route, presenter, title) {
  protected abstract fun rows(): List<SettingsRow>

  override fun createBody(): View = RecyclerView(context).apply {
    this.layoutManager = LinearLayoutManager(context)
    this.adapter = SettingsAdapter(rows())
  }
}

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
      SettingsRow(R.string.language_title, label, action = language),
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

internal class SettingsActivity : SettingsPage<SettingsPresenter>(ROUTE, SettingsPresenter(), R.string.settings_title) {
  companion object {
    const val ROUTE = "settings"
  }

  override fun rows() = presenter.entries({ presentActivity(LanguageActivity()) }, { presentActivity(HelpActivity()) })
}

internal class LanguageActivity : SettingsPage<SettingsPresenter>(ROUTE, SettingsPresenter(), R.string.language_title) {
  companion object {
    const val ROUTE = "language"
  }

  override fun rows() = presenter.languages { finish() }
}

internal class HelpPresenter {
  fun topics() = HelpCenter.topics.map { SettingsRow(it.question, it.answer) }
}

internal class HelpActivity : SettingsPage<HelpPresenter>(ROUTE, HelpPresenter(), HelpCenter.title) {
  companion object {
    const val ROUTE = "help"
  }

  override fun rows() = presenter.topics()
}
