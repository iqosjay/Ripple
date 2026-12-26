package lib.roy.android.ktv.base

import android.content.Context
import android.view.View
import lib.roy.android.ktv.widget.ActivityLayout

abstract class VirtualActivity {
  abstract val route: String

  private lateinit var owner: ActivityLayout
  protected val context: Context get() = owner.context

  protected abstract fun onCreate(): View
  protected open fun onStart() {}
  protected open fun onStop() {}
  protected open fun onDestroy() {}

  protected fun presentActivity(activity: VirtualActivity) = owner.present(this, activity)
  protected fun deferUntilTransitionEnds(action: () -> Unit) = owner.deferUntilTransitionEnds(this, action)
  protected fun finish() = owner.pop(this)

  internal fun attach(layout: ActivityLayout): View {
    check(!::owner.isInitialized)
    owner = layout
    return onCreate()
  }

  internal fun start() = onStart()
  internal fun stop() = onStop()
  internal fun destroy() = onDestroy()
}
