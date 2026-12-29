package com.roy.android.ripple.modules.about

import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.net.Uri
import android.util.AttributeSet
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.appcompat.view.ContextThemeWrapper
import androidx.core.graphics.ColorUtils
import androidx.core.view.ViewCompat
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.base.openExternal
import com.roy.android.ripple.base.openURL
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi

internal class AboutActivity : BaseActivity<AboutPresenter>() {
  override val route = RippleRoutes.ABOUT
  override val presenter = AboutPresenter()
  override val titleRes = R.string.drawer_about

  override fun createBody(): View {
    val colors = context.palette()
    val body = AboutColumn(context)
    body.addView(ImageView(context).apply {
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      this.setImageResource(R.mipmap.ic_ripple)
    }, 96.dpi, 96.dpi)
    body.row(TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.textSize = 24f
      this.setTypeface(this.typeface, Typeface.BOLD)
      this.setTextColor(colors.text)
      this.setText(R.string.app_name)
    }, 16)
    body.row(TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.textSize = 14f
      this.setTextColor(colors.muted)
      this.text = presenter.version(context)
    }, 4)

    fun section(@StringRes title: Int) {
      body.row(TextView(context).apply {
        this.setPaddingRelative(16.dpi, 0, 16.dpi, 0)
        this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleSmall)
        this.setTextColor(colors.actionText)
        this.setText(title)
        ViewCompat.setAccessibilityHeading(this, true)
      }, 24)
    }

    val themed = ContextThemeWrapper(context, R.style.AboutActionTheme)
    fun action(@DrawableRes icon: Int, @StringRes label: Int, @StringRes description: Int, onClick: () -> Unit) {
      body.row(MaterialButton(themed).apply {
        this.setIconResource(icon)
        this.iconTint = ColorStateList.valueOf(colors.actionIcon)
        this.backgroundTintList = ColorStateList.valueOf(colors.containerLow)
        this.rippleColor = ColorStateList.valueOf(ColorUtils.setAlphaComponent(colors.text, 32))
        this.setTextColor(colors.text)
        this.setText(label)
        this.contentDescription = context.getString(R.string.about_action, context.getString(description), this.text)
        if (R.string.drawer_licenses != label) {
          this.textDirection = View.TEXT_DIRECTION_LTR
        }
        this.setOnClickListener { onClick() }
      }, 8)
    }

    section(R.string.section_developer)
    action(R.drawable.ic_about_email, R.string.drawer_email, R.string.contact_developer) {
      val address = context.getString(R.string.drawer_email)
      context.openExternal(Intent(Intent.ACTION_SENDTO, Uri.fromParts("mailto", address, null)))
    }
    section(R.string.section_open_source)
    action(R.drawable.ic_about_link, R.string.drawer_repository_url, R.string.repository_label) {
      context.openURL(context.getString(R.string.drawer_repository_url))
    }
    action(R.drawable.ic_drawer_licenses, R.string.drawer_licenses, R.string.license_summary) {
      presentActivity(LicensesActivity())
    }

    return ScrollView(context).apply {
      this.isFillViewport = true
      this.setBackgroundColor(colors.background)
      this.addView(body, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.CENTER_HORIZONTAL))
    }
  }

  private class AboutColumn(context: Context, attrs: AttributeSet?, defStyleAttr: Int, defStyleRes: Int) :
    LinearLayout(context, attrs, defStyleAttr, defStyleRes) {
    constructor(context: Context, attrs: AttributeSet?, defStyleAttr: Int) : this(context, attrs, defStyleAttr, 0)
    constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
    constructor(context: Context) : this(context, null)

    init {
      orientation = VERTICAL
      gravity = Gravity.CENTER_HORIZONTAL
      setPadding(16.dpi, 48.dpi, 16.dpi, 24.dpi)
    }

    fun row(view: View, gap: Int) {
      addView(view, LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = gap.dpi
      })
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
      // Reader caps each action at 480 dp plus a 16 dp gutter on either side.
      val width = minOf(MeasureSpec.getSize(widthMeasureSpec), 512.dpi)
      super.onMeasure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), heightMeasureSpec)
    }
  }
}
