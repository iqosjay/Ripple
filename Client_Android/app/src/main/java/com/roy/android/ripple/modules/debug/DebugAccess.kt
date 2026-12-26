package com.roy.android.ripple.modules.debug

import android.content.Context
import android.content.DialogInterface
import android.os.Build
import android.text.Editable
import android.text.InputFilter
import android.text.InputType
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleCore
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.modules.theme.rippleEditor
import com.roy.android.ripple.modules.theme.rippleInput
import com.roy.android.ripple.utils.dpi
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.TimeSource
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class DebugAccess(private val host: AppCompatActivity) {
  private companion object {
    const val PASSWORD_LENGTH = 6
    val MINIMUM_WAIT = 600.milliseconds
  }

  private var pending: Job? = null
  val requested: Boolean get() = pending?.isActive ?: false

  fun request(context: Context, onVerified: () -> Unit) {
    if (requested || host.isFinishing || host.isDestroyed) {
      return
    }
    pending = host.lifecycleScope.launch {
      // Pause clears both the input and any in-flight check. Returning requires a fresh entry.
      host.repeatOnLifecycle(Lifecycle.State.RESUMED) {
        val button = rippleDialog(context).await()
        if (isActive && resumed()) {
          this@DebugAccess.cancel()
          if (DialogInterface.BUTTON_POSITIVE == button) {
            onVerified()
          }
        }
      }
    }
  }

  fun cancel() {
    pending?.cancel()
    pending = null
  }

  private fun resumed() = !host.isFinishing && !host.isDestroyed && host.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)

  private suspend fun verify(editable: Editable): Int {
    val started = TimeSource.Monotonic.markNow()
    // Normalize localized digits without creating a password string.
    val bytes = ByteArray(editable.length) { editable[it].digitToIntOrNull()?.let { digit -> ('0'.code + digit).toByte() } ?: 0 }
    val error = try {
      editable.clear()
      val valid = withContext(Dispatchers.IO) { RippleCore.verifyDebugPassword(bytes) }
      if (valid) { 0 } else { R.string.debug_incorrect }
    } catch (x: Throwable) {
      currentCoroutineContext().ensureActive()
      R.string.debug_unavailable
    } finally {
      bytes.fill(0)
    }
    if (0 != error) {
      delay(MINIMUM_WAIT - started.elapsedNow())
    }
    return error
  }

  private suspend fun MaterialAlertDialogBuilder.await(): Int = coroutineScope {
    val result = CompletableDeferred<Int>()
    val field = rippleInput(context).apply {
      this.hint = context.getString(R.string.debug_password)
      this.isErrorEnabled = true
      this.setPadding(24.dpi, 16.dpi, 24.dpi, 0)
    }
    val input = rippleEditor(field.context).apply {
      this.isSaveEnabled = false
      this.isLongClickable = false
      this.setSingleLine()
      this.inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
      this.filters = arrayOf(InputFilter.LengthFilter(PASSWORD_LENGTH))
      this.imeOptions = EditorInfo.IME_ACTION_DONE
      if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
        this.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        this.imeOptions = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
      }
    }
    field.addView(input)
    val dialog = setTitle(R.string.debug_title)
      .setView(field)
      .setCancelable(false)
      .setNegativeButton(android.R.string.cancel, null)
      .setPositiveButton(R.string.debug_verify, null)
      .setOnDismissListener { result.complete(DialogInterface.BUTTON_NEGATIVE) }
      .create()
    dialog.setCanceledOnTouchOutside(false)
    val window = checkNotNull(dialog.window)
    window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE)
    val showKeyboard = Runnable {
      if (dialog.isShowing && input.isEnabled && input.hasFocus() && input.hasWindowFocus()) {
        WindowCompat.getInsetsController(window, input).show(WindowInsetsCompat.Type.ime())
      }
    }
    // A newly shown dialog can have editor focus before it owns the input connection.
    val focusListener = ViewTreeObserver.OnWindowFocusChangeListener { focused ->
      if (focused) {
        input.post(showKeyboard)
      }
    }
    var verification: Job? = null
    try {
      input.requestFocus()
      dialog.show()
      input.viewTreeObserver.addOnWindowFocusChangeListener(focusListener)
      val colors = context.palette()
      dialog.getButton(DialogInterface.BUTTON_NEGATIVE).let {
        it.setTextColor(colors.actionIcon)
        // End the request immediately, even if the native check is still running.
        it.setOnClickListener { this@DebugAccess.cancel() }
      }
      val submit = dialog.getButton(DialogInterface.BUTTON_POSITIVE)
      submit.let {
        it.isEnabled = false
        it.setTextColor(colors.muted)
      }
      input.doAfterTextChanged {
        field.error = null
        val enabled = PASSWORD_LENGTH == it?.length && input.isEnabled
        submit.run {
          isEnabled = enabled
          setTextColor(if (enabled) { colors.actionIcon } else { colors.muted })
        }
      }
      submit.setOnClickListener {
        val editable = input.text ?: return@setOnClickListener
        if (!submit.isEnabled || PASSWORD_LENGTH != editable.length || !dialog.isShowing) {
          return@setOnClickListener
        }
        submit.isEnabled = false
        input.isEnabled = false
        verification = launch {
          val error = verify(editable)
          if (!isActive || !dialog.isShowing || result.isCompleted) {
            return@launch
          }
          if (0 == error) {
            result.complete(DialogInterface.BUTTON_POSITIVE)
          } else {
            field.error = context.getString(error)
            input.let {
              it.isEnabled = true
              it.requestFocus()
              it.post(showKeyboard)
            }
          }
        }
      }
      input.let {
        it.setOnEditorActionListener { _, action, _ ->
          if (EditorInfo.IME_ACTION_DONE == action) {
            if (submit.isEnabled) {
              submit.performClick()
            }
            true
          } else {
            false
          }
        }
        if (it.hasWindowFocus()) {
          it.post(showKeyboard)
        }
      }
      result.await()
    } finally {
      verification?.cancel()
      input.viewTreeObserver.takeIf { it.isAlive }?.removeOnWindowFocusChangeListener(focusListener)
      input.removeCallbacks(showKeyboard)
      input.text?.clear()
      dialog.dismiss()
    }
  }
}
