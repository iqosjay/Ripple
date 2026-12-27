package com.roy.android.ripple.modules.settings

import android.content.res.Configuration
import android.os.LocaleList
import androidx.core.app.LocaleManagerCompat
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.modules.settings.cache.CacheActivity
import com.roy.android.ripple.modules.storage.CacheSource

internal class SettingsActivity(private val cache: CacheSource? = null) : BaseSettingsActivity<SettingsPresenter>() {
  override val route = RippleRoutes.SETTINGS
  override val presenter = SettingsPresenter()
  override val titleRes = R.string.settings_title

  fun cacheActivity() = cache?.let { CacheActivity(it) }

  private val language: () -> Unit = { presentActivity(languageActivity()) }
  private val storage = cache?.let { source -> { presentActivity(CacheActivity(source)) } }
  private val help = { presentActivity(HelpActivity()) }

  override fun rows() = presenter.entries(language, storage, help)

  fun languageActivity(): LanguageActivity = LanguageActivity { tag ->
    // The framework can deliver the new locale after the return animation has already started.
    val system = LocaleManagerCompat.getSystemLocales(context).toLanguageTags()
    val locales = LocaleList.forLanguageTags(if (tag.isEmpty()) { system } else { tag })
    val target = context.createConfigurationContext(Configuration().apply { this.setLocales(locales) })
    prepareReturn(target.resources, presenter.entries(language, storage, help, tag))
  }
}
