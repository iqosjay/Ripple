package com.roy.android.ripple.modules.settings

internal class HelpActivity : SettingsPage<HelpPresenter>(ROUTE, HelpPresenter(), HelpCenter.title) {
  companion object {
    const val ROUTE = "help"
  }

  override fun rows() = presenter.topics()
}
