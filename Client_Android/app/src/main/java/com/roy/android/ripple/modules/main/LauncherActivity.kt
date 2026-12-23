package com.roy.android.ripple.modules.main

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.connection.ConnectionActivity
import com.roy.android.ripple.modules.connection.ConnectionPresenter
import com.roy.android.ripple.modules.connection.ServerStore
import com.roy.android.ripple.modules.settings.HelpActivity
import com.roy.android.ripple.modules.settings.LanguageActivity
import com.roy.android.ripple.modules.settings.SettingsActivity
import lib.roy.android.ktv.widget.ActivityLayout

class LauncherActivity : AppCompatActivity() {
  private companion object {
    const val ROUTES = "routes"
  }

  private lateinit var pages: ActivityLayout
  private lateinit var connection: ConnectionPresenter
  private val certificate = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
    if (null != uri) {
      connection.importCA(uri)
    }
  }
  private val network = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (granted) {
      probe()
    } else {
      connection.permissionDenied()
    }
  }

  @Suppress("DEPRECATION")
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    enableEdgeToEdge()
    connection = lastCustomNonConfigurationInstance as? ConnectionPresenter
      ?: ConnectionPresenter(ServerStore(applicationContext))
    pages = ActivityLayout(this)
    ViewCompat.setOnApplyWindowInsetsListener(pages) { view, insets ->
      val edges = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
      view.setPadding(edges.left, edges.top, edges.right, edges.bottom)
      insets
    }
    setContentView(pages)
    val restored = savedInstanceState?.getStringArrayList(ROUTES).orEmpty().mapNotNull {
      when (it) {
        SettingsActivity.ROUTE -> SettingsActivity()
        LanguageActivity.ROUTE -> LanguageActivity()
        HelpActivity.ROUTE     -> HelpActivity()
        else                   -> null
      }
    }
    pages.bind(ConnectionActivity(connection, ::selectCA, ::probe), restored)
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        if (!pages.onBackPressed()) {
          isEnabled = false
          try {
            onBackPressedDispatcher.onBackPressed()
          } finally {
            isEnabled = true
          }
        }
      }
    })
  }

  private fun selectCA() {
    try {
      // Document providers often report PEM files as text or generic binary data.
      certificate.launch(arrayOf("*/*"))
    } catch (x: Throwable) {
      if (x !is ActivityNotFoundException) {
        throw x
      }
      Toast.makeText(this, R.string.server_ca_invalid, Toast.LENGTH_LONG).show()
    }
  }

  private fun probe() {
    val granted = 37 > Build.VERSION.SDK_INT ||
      PackageManager.PERMISSION_GRANTED == checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK)
    connection.test({ network.launch(Manifest.permission.ACCESS_LOCAL_NETWORK) }, granted)
  }

  override fun onStart() {
    super.onStart()
    pages.start()
  }

  override fun onStop() {
    pages.stop()
    super.onStop()
  }

  override fun onSaveInstanceState(outState: Bundle) {
    outState.putStringArrayList(ROUTES, ArrayList(pages.routes.drop(1)))
    super.onSaveInstanceState(outState)
  }

  // Retain the in-flight request, never views or the previous Activity context.
  @Suppress("OVERRIDE_DEPRECATION")
  override fun onRetainCustomNonConfigurationInstance(): Any = connection

  override fun onDestroy() {
    pages.close()
    if (!isChangingConfigurations) {
      connection.close()
    }
    super.onDestroy()
  }
}
