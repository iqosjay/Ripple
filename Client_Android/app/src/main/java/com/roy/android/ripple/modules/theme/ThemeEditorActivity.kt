package com.roy.android.ripple.modules.theme

import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.text.InputFilter
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.ScrollView
import androidx.appcompat.widget.AppCompatCheckBox
import androidx.core.graphics.ColorUtils
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.button.MaterialButton
import com.google.android.material.textfield.TextInputEditText
import com.google.android.material.textfield.TextInputLayout
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.utils.dp

internal class ThemeEditorActivity(private val choiceId: String? = null) : BaseActivity<ThemePresenter>() {
  override val route = RippleRoutes.THEME_EDITOR
  override val presenter = ThemePresenter()
  override val titleRes = if (null == choiceId) { R.string.theme_new } else { R.string.theme_edit }

  private lateinit var draft: ThemeChoice
  private lateinit var preview: ThemePreview
  private lateinit var primary: MaterialButton
  private lateinit var accent: MaterialButton
  private lateinit var automatic: AppCompatCheckBox
  private lateinit var picker: ThemeColorPicker
  private lateinit var save: MaterialButton
  private var editingAccent = false
  private var valid = true
  private val colors by lazy { context.palette() }
  private val presets by lazy { presenter.presets(context) }

  override fun createBody(): View {
    draft = presenter.draft(context, choiceId)
    preview = ThemePreview(context)
    primary = swatch(R.string.theme_primary, false)
    accent = swatch(R.string.theme_accent, true)
    val tabs = LinearLayout(context).apply {
      this.addView(primary, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(accent, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply {
        this.marginStart = context.dp(8)
      })
    }
    automatic = AppCompatCheckBox(context).apply {
      this.setText(R.string.theme_auto)
      this.setTextColor(colors.text)
      this.buttonTintList = ColorStateList.valueOf(colors.actionIcon)
      this.isChecked = draft.automatic
      this.setOnCheckedChangeListener { _, checked ->
        if (draft.automatic != checked) {
          draft = draft.copy(automatic = checked, accent = if (checked) { recommended(draft.primary) } else { draft.accent })
          edit(false)
        }
      }
    }
    picker = ThemeColorPicker(context, ::changeColor)
    val name = TextInputEditText(context).apply {
      this.setSingleLine()
      this.filters = arrayOf(InputFilter.LengthFilter(32))
      this.setText(draft.name)
      this.doAfterTextChanged {
        draft = draft.copy(name = it.toString())
        enableSave()
      }
    }
    val field = TextInputLayout(context).apply {
      this.hint = context.getString(R.string.theme_name)
      this.addView(name, MATCH_PARENT, WRAP_CONTENT)
    }
    save = MaterialButton(context).apply {
      this.setText(R.string.theme_save)
      this.backgroundTintList = ColorStateList.valueOf(colors.action)
      this.setTextColor(colors.onAction)
      this.setOnClickListener { submit() }
    }
    val space = context.dp(16)
    val form = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(space, space, space, 0)
      this.addView(preview, MATCH_PARENT, context.dp(180))
      this.addView(tabs, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = context.dp(12)
      })
      this.addView(automatic, MATCH_PARENT, WRAP_CONTENT)
      this.addView(picker.root, MATCH_PARENT, WRAP_CONTENT)
      this.addView(field, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = space
        this.bottomMargin = space
      })
    }
    val scroll = ScrollView(context).apply { this.addView(form, MATCH_PARENT, WRAP_CONTENT) }
    edit(false)
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.background)
      this.addView(scroll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      this.addView(save, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.setMargins(space, 0, space, context.dp(8))
      })
    }
  }

  private fun swatch(label: Int, accentTab: Boolean) = MaterialButton(context, null, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply {
    this.setText(label)
    this.isAllCaps = false
    this.iconTint = null
    this.iconSize = context.dp(20)
    this.setOnClickListener { edit(accentTab) }
  }

  private fun edit(accentTab: Boolean) {
    editingAccent = accentTab
    if (editingAccent && draft.automatic) {
      draft = draft.copy(automatic = false)
      automatic.isChecked = false
    }
    valid = true
    picker.setColor(if (editingAccent) { draft.accent } else { draft.primary })
    render()
  }

  private fun changeColor(color: Int?) {
    valid = null != color
    if (null != color) {
      draft = if (editingAccent) {
        draft.copy(accent = color)
      } else {
        draft.copy(primary = color, accent = if (draft.automatic) { recommended(color) } else { draft.accent })
      }
    }
    render()
  }

  private fun recommended(primary: Int) = presets.minBy {
    val r = Color.red(primary) - Color.red(it.primary)
    val g = Color.green(primary) - Color.green(it.primary)
    val b = Color.blue(primary) - Color.blue(it.primary)
    r * r + g * g + b * b
  }.accent

  private fun render() {
    preview.palette = RipplePalette(draft.primary, draft.accent, colors.dark)
    fun bind(button: MaterialButton, color: Int, active: Boolean) {
      button.let {
        it.icon = GradientDrawable().apply {
          this.shape = GradientDrawable.OVAL
          this.setColor(color)
          this.setStroke(context.dp(1), ColorUtils.setAlphaComponent(this@ThemeEditorActivity.colors.text, 80))
        }
        it.setTextColor(if (active) { colors.actionText } else { colors.text })
        it.strokeColor = ColorStateList.valueOf(if (active) { colors.actionIcon } else { ColorUtils.setAlphaComponent(colors.text, 64) })
        it.isSelected = active
      }
    }
    bind(primary, draft.primary, !editingAccent)
    bind(accent, draft.accent, editingAccent)
    enableSave()
  }

  private fun enableSave() {
    save.let {
      it.isEnabled = valid && draft.name.isNotBlank()
      it.alpha = if (it.isEnabled) { 1f } else { 0.38f }
    }
  }

  private fun submit() {
    val host = context.themeHost()
    WindowCompat.getInsetsController(host.window, save).hide(WindowInsetsCompat.Type.ime())
    (host as PaletteHost).changePalette(save) {
      presenter.save(context, draft.copy(name = draft.name.trim()))
      finish()
    }
  }
}
