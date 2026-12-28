package com.roy.android.ripple.modules.settings

import android.content.res.Configuration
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
  override val route = RippleRoutes.SETTINGS
  override val presenter = SettingsPresenter()
  override val titleRes = R.string.settings_title

  fun cacheActivity() = cache?.let { CacheActivity(it) }

  private val language: () -> Unit = { presentActivity(languageActivity()) }
  private val storage get() = cache?.let { source -> { presentActivity(CacheActivity(source)) } }
  private val help = { presentActivity(HelpActivity()) }

  private fun notifications(): SettingsRow? {
    if (null == cache) {
      return null
    }
    val inbox = (context.applicationContext as App).inbox
    val label = if (inbox.enabled && inbox.permitted) { R.string.inbox_on } else { R.string.inbox_off }
    return SettingsRow(R.string.inbox_title, label) { (context.themeHost() as LauncherActivity).toggleNotifications() }
  }

  override fun rows() = presenter.entries(language, storage, help, notifications = notifications())

  fun languageActivity() = LanguageActivity().apply {
    this.onLanguageChanged = ::prepareLanguage
  }

  private fun prepareLanguage(tag: String) {
    // Localize only the page underneath. The application locale changes after the last frame.
    val targetTags = tag.ifEmpty { LocaleManagerCompat.getSystemLocales(context).toLanguageTags() }
    val locales = LocaleList.forLanguageTags(targetTags)
    val target = context.createConfigurationContext(Configuration().apply { this.setLocales(locales) })
    prepareReturn(target.resources, presenter.entries(language, storage, help, tag, notifications()))
  }
}
