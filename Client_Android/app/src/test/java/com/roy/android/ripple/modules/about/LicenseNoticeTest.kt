package com.roy.android.ripple.modules.about

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class LicenseNoticeTest {
  @Test
  fun listEntriesOpenTheirOwnBundledDocuments() {
    val assets = File("src/main/assets")
    var selected: LicenseNotice? = null
    val rows = LicensesPresenter().entries { selected = it }
    assertEquals(LicenseNotice.entries.size, rows.size)
    for ((index, notice) in LicenseNotice.entries.withIndex()) {
      val row = rows[index]
      assertEquals(notice.component, row.title)
      assertEquals(notice.license, row.summary)
      requireNotNull(row.action).invoke()
      assertSame(notice, selected)
      assertTrue(notice.files.isNotEmpty())
      for (path in notice.files) {
        assertTrue(path, File(assets, path).readText().isNotBlank())
      }
    }
  }

  @Test
  fun restoreUsesTheComponentEvenForSharedLicenseText() {
    for (notice in LicenseNotice.entries) {
      assertSame(notice, LicenseNotice.fromRoute(notice.route))
    }
    assertEquals("licenses/zxing", LicenseNotice.ZXING.route)
    assertNull(LicenseNotice.fromRoute("licenses/openssl"))
    for (route in listOf("licenses", "licenses/", "licenses/unknown", "licenses/../emoji/LICENSE", "licenses/apache.txt")) {
      assertNull(LicenseNotice.fromRoute(route))
    }
  }
}
