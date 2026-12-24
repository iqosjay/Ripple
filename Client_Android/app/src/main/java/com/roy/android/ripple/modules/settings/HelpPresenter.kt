package com.roy.android.ripple.modules.settings

internal class HelpPresenter {
  fun topics() = HelpCenter.topics.map { SettingsRow(it.question, it.answer) }
}
