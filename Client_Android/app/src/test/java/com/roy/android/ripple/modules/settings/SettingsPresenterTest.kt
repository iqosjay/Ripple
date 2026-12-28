package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class SettingsPresenterTest {
  private val presenter = SettingsPresenter()

  @Test
  fun batteryAndNotificationPreferencesRemainIndependentAfterLanguageChange() {
    val options = listOf(
      SettingsRow(R.string.inbox_title, R.string.inbox_off),
      SettingsRow(R.string.battery_title, R.string.battery_exempt)
    )
    for (tag in listOf("en", "zh-CN")) {
      val rows = presenter.entries({}, {}, {}, tag, options)
      val index = rows.indexOfFirst { R.string.inbox_title == it.title }
      assertEquals(options, rows.subList(index, index + options.size))
      assertEquals(R.string.cache_title, rows[index + options.size].title)
    }
  }

  @Test
  fun signedOutSettingsOmitBackgroundControls() {
    val rows = presenter.entries({}, null, {}, "en")
    assertFalse(rows.any { R.string.inbox_title == it.title || R.string.battery_title == it.title })
  }
}
