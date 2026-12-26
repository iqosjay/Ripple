package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.modules.settings.cache.CacheActivity
import com.roy.android.ripple.modules.storage.CacheSource

internal class SettingsActivity(private val cache: CacheSource? = null) : BaseSettingsActivity<SettingsPresenter>() {
  override val route = RippleRoutes.SETTINGS
  override val presenter = SettingsPresenter()
  override val titleRes = R.string.settings_title

  fun cacheActivity() = cache?.let { CacheActivity(it) }

  override fun rows() = presenter.entries(
    { presentActivity(LanguageActivity()) },
    cache?.let { source -> { presentActivity(CacheActivity(source)) } },
    { presentActivity(HelpActivity()) }
  )
}
