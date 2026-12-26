package com.roy.android.ripple.modules.scan

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.BitmapDrawable
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.core.graphics.ColorUtils
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class QRCodeActivity(override val presenter: RippleCode, private val address: String?) : BaseActivity<RippleCode>() {
  private val personal = RippleCode.Kind.USER == presenter.kind
  override val route = RippleRoutes.QR_CODE
  override val titleRes = if (personal) { R.string.qr_personal } else { R.string.qr_group }
  private val scope = MainScope()
  private lateinit var save: MaterialButton
  private var code: Bitmap? = null
  private var pending = false

  override fun createBody(): View {
    val colors = context.palette()
    save = rippleButton(context).apply {
      this.setText(R.string.qr_save)
      this.isEnabled = false
      this.setOnClickListener {
        save.isEnabled = false
        if (Build.VERSION_CODES.Q > Build.VERSION.SDK_INT && PackageManager.PERMISSION_GRANTED != context.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE)) {
          pending = true
          (context.themeHost() as QRPermission).requestSave()
        } else {
          export()
        }
      }
    }
    val content = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER
      this.setPadding(24.dpi, 24.dpi, 24.dpi, 24.dpi)
    }
    val id = context.getString(if (personal) { R.string.drawer_user_id } else { R.string.group_id }, presenter.id.toString())
    val image = ImageView(context).apply {
      this.scaleType = ImageView.ScaleType.FIT_CENTER
      this.contentDescription = context.getString(titleRes)
    }
    content.addView(image, MATCH_PARENT, 320.dpi)
    content.addView(TextView(context).apply {
      this.setTextColor(colors.text)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleLarge)
      this.text = id
      this.gravity = Gravity.CENTER
      this.setPadding(0, 20.dpi, 0, 8.dpi)
    }, MATCH_PARENT, WRAP_CONTENT)
    val hint = TextView(context).apply {
      this.setTextColor(colors.muted)
      this.gravity = Gravity.CENTER
      this.setText(if (personal) { R.string.qr_friend_hint } else { R.string.qr_group_hint })
    }
    content.addView(hint, MATCH_PARENT, WRAP_CONTENT)
    if (null != address) {
      scope.launch {
        val bitmap = withContext(Dispatchers.Default) {
          val bits = presenter.matrix(address)
          val foreground = if (personal) { moduleColor(colors.primary) } else { Color.BLACK }
          val pixels = IntArray(bits.width * bits.height) { index ->
            if (bits.get(index % bits.width, index / bits.width)) { foreground } else { Color.WHITE }
          }
          Bitmap.createBitmap(pixels, bits.width, bits.height, Bitmap.Config.ARGB_8888)
        }
        // Scale whole modules without interpolation and keep the white quiet zone in dark mode.
        code = bitmap
        save.isEnabled = true
        image.setImageDrawable(BitmapDrawable(context.resources, bitmap).apply {
          this.setFilterBitmap(false)
        })
      }
    } else {
      hint.setText(R.string.qr_unavailable)
    }
    val scroll = ScrollView(context).apply {
      this.trackBar()
      this.isFillViewport = true
      this.setBackgroundColor(colors.surface)
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(scroll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      this.addView(save, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.setMargins(24.dpi, 8.dpi, 24.dpi, 16.dpi)
      })
    }
  }

  fun permissionResult(granted: Boolean) {
    if (pending) {
      pending = false
      if (granted) {
        export()
      } else {
        save.isEnabled = true
        Toast.makeText(context, R.string.qr_write_permission, Toast.LENGTH_SHORT).show()
      }
    }
  }

  private fun export() {
    val bitmap = code ?: return
    val app = context.applicationContext
    scope.launch {
      val result = withContext(Dispatchers.IO) {
        try {
          QRGallery.save(app, bitmap)
          R.string.qr_saved
        } catch (x: Throwable) {
          R.string.qr_failed_save
        }
      }
      save.isEnabled = true
      Toast.makeText(app, result, Toast.LENGTH_SHORT).show()
    }
  }

  // Match MFA's smallest black overlay that keeps the code legible on white.
  private fun moduleColor(primary: Int): Int {
    val opaque = ColorUtils.setAlphaComponent(primary, 255)
    var low = 0
    var high = 255
    while (low < high) {
      val middle = (low + high) / 2
      val color = ColorUtils.compositeColors(ColorUtils.setAlphaComponent(Color.BLACK, middle), opaque)
      if (7.0 <= ColorUtils.calculateContrast(color, Color.WHITE)) {
        high = middle
      } else {
        low = middle + 1
      }
    }
    return ColorUtils.compositeColors(ColorUtils.setAlphaComponent(Color.BLACK, low), opaque)
  }

  override fun onDestroy() {
    scope.cancel()
  }
}
