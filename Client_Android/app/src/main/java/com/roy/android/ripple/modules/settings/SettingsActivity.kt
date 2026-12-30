package com.roy.android.ripple.modules.settings

import android.content.res.Configuration
import android.os.Build
import android.os.LocaleList
import androidx.core.app.LocaleManagerCompat
import com.roy.android.ripple.App
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.main.LauncherActivity
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.modules.settings.cache.CacheActivity
import com.roy.android.ripple.modules.storage.CacheSource

internal class SettingsActivity : BaseSettingsActivity<SettingsPresenter>() {
  var cache: CacheSource? = null
  var chat: com.roy.android.ripple.modules.chat.ChatPresenter? = null
  override val route = RippleRoutes.SETTINGS
  override val presenter = SettingsPresenter()
  override val titleRes = R.string.settings_title

  fun cacheActivity() = cache?.let { CacheActivity(it) }

  private val language: () -> Unit = { presentActivity(languageActivity()) }
  private val storage get() = cache?.let { source -> { presentActivity(CacheActivity(source)) } }
  private val help = { presentActivity(HelpActivity()) }

  private fun backgroundSettings(): List<SettingsRow> {
    if (null == cache) {
      return emptyList()
    }
    val inbox = (context.applicationContext as App).inbox
    val label = if (inbox.enabled && inbox.permitted) { R.string.inbox_on } else { R.string.inbox_off }
    val host = context.themeHost() as LauncherActivity
    return buildList {
      chat?.let { session ->
        add(SettingsRow(R.string.sync_title, R.string.sync_manage) {
          session.securityDetail("")?.let(::presentActivity)
        })
      }
      add(SettingsRow(R.string.inbox_title, label) { host.toggleNotifications() })
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        add(ConnectionSettings.row(host))
      }
      add(BatterySettings.row(host))
    }
  }

  override fun rows() = presenter.entries(language, storage, help, background = backgroundSettings())

  fun languageActivity() = LanguageActivity().apply {
    this.onLanguageChanged = ::prepareLanguage
  }

  private fun prepareLanguage(tag: String) {
    // Localize only the page underneath. The application locale changes after the last frame.
    val targetTags = tag.ifEmpty { LocaleManagerCompat.getSystemLocales(context).toLanguageTags() }
    val locales = LocaleList.forLanguageTags(targetTags)
    val target = context.createConfigurationContext(Configuration().apply { this.setLocales(locales) })
    prepareReturn(target.resources, presenter.entries(language, storage, help, tag, backgroundSettings()))
  }
}
