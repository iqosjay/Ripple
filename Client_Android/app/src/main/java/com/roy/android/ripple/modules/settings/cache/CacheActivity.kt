package com.roy.android.ripple.modules.settings.cache

import android.content.DialogInterface
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.Toast
import androidx.recyclerview.widget.LinearLayoutManager
import com.google.android.material.button.MaterialButton
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.storage.CacheKind
import com.roy.android.ripple.modules.storage.CacheSource
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

internal class CacheActivity(source: CacheSource) : BaseActivity<CachePresenter>() {
  override val route = RippleRoutes.CACHE
  override val presenter = CachePresenter(source)
  override val titleRes = R.string.cache_title
  private val scope = MainScope()
  private var task: Job? = null
  private var failed = false
  private lateinit var list: RecyclerListView
  private lateinit var rows: CacheAdapter
  private lateinit var clear: MaterialButton
  private val start = Runnable {
    if (!deferUntilTransitionEnds { refresh() }) {
      refresh()
    }
  }

  override fun createBody(): View {
    list = RecyclerListView(context).apply {
      this.layoutManager = LinearLayoutManager(context)
      this.itemAnimator = null
    }
    rows = CacheAdapter(list) {
      presenter.toggle(it)
      updateSelection()
    }
    list.adapter = rows
    val colors = context.palette()
    clear = MaterialButton(context).apply {
      this.setText(R.string.cache_measuring)
      this.isEnabled = false
      this.isAllCaps = false
      this.setTextColor(colors.onAction)
      this.setBackgroundColor(colors.action)
      this.setOnClickListener {
        if (failed) {
          refresh()
        } else {
          refresh(presenter.selection)
        }
      }
    }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(list, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      this.addView(clear, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.setMargins(20.dpi, 8.dpi, 20.dpi, 12.dpi)
      })
    }
  }

  // ActivityLayout starts the entry animation after invoking onStart.
  override fun onStart() {
    list.post(start)
  }

  override fun onStop() {
    list.removeCallbacks(start)
    task?.cancel()
    task = null
    rows.finish()
  }

  override fun onDestroy() {
    scope.cancel()
    list.adapter = null
  }

  private fun updateSelection() {
    val selected = presenter.selection
    rows.select(selected, presenter.ready && !failed)
    clear.run {
      setText(if (failed) { R.string.cache_retry } else { R.string.cache_clear })
      isEnabled = failed || (presenter.ready && selected.isNotEmpty())
      alpha = if (isEnabled) { 1f } else { 0.5f }
    }
  }

  private fun refresh(requested: Set<CacheKind> = emptySet()) {
    if (task?.isActive ?: false) {
      return
    }
    task = scope.launch {
      val clearing = requested.isNotEmpty()
      if (clearing && DialogInterface.BUTTON_POSITIVE != confirm(requested)) {
        return@launch
      }
      failed = false
      clear.let {
        it.isEnabled = false
        it.setText(if (clearing) { R.string.cache_clearing } else { R.string.cache_measuring })
      }
      rows.select(emptySet(), false)
      try {
        if (clearing) {
          presenter.clear(requested)
        }
        presenter.measure(rows::measured)
        if (clearing) {
          Toast.makeText(context, R.string.cache_done, Toast.LENGTH_SHORT).show()
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        failed = true
        Toast.makeText(context, R.string.cache_failed, Toast.LENGTH_SHORT).show()
      }
      updateSelection()
    }
  }

  private suspend fun confirm(kinds: Set<CacheKind>): Int {
    val names = kinds.joinToString("\n") { context.getString(it.label) }
    val result = CompletableDeferred<Int>()
    val dialog = MaterialAlertDialogBuilder(context)
      .setTitle(R.string.cache_confirm)
      .setMessage(context.getString(R.string.cache_warning, names))
      .setNegativeButton(android.R.string.cancel, null)
      .setPositiveButton(R.string.cache_clear) { _, which -> result.complete(which) }
      .setOnDismissListener { result.complete(DialogInterface.BUTTON_NEGATIVE) }
      .show()
    try {
      return result.await()
    } finally {
      dialog.dismiss()
    }
  }
}
