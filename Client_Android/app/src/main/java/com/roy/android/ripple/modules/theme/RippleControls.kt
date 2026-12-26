package com.roy.android.ripple.modules.theme

import android.content.Context
import androidx.annotation.AttrRes
import androidx.appcompat.view.ContextThemeWrapper
import com.google.android.material.R as Material
import com.google.android.material.button.MaterialButton
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.google.android.material.textfield.TextInputLayout
import com.google.android.material.textfield.TextInputEditText
import com.roy.android.ripple.R

// Resolve native disabled, pressed, and focused states from the same role overlay as the screen.
internal fun rippleButton(context: Context, @AttrRes style: Int = Material.attr.materialButtonStyle) = MaterialButton(context, null, style)

internal fun rippleEditor(context: Context): TextInputEditText {
  val outlined = ContextThemeWrapper(context, Material.style.ThemeOverlay_Material3_TextInputEditText_OutlinedBox)
  return TextInputEditText(outlined)
}

internal fun rippleInput(context: Context) = TextInputLayout(context)

internal fun rippleDialog(context: Context) = MaterialAlertDialogBuilder(context, R.style.DrawerDialog)
