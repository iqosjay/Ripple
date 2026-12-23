package com.roy.android.ripple.base

import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import androidx.annotation.StringRes
import com.google.android.material.appbar.MaterialToolbar
import com.roy.android.ripple.R
import lib.roy.android.ktv.base.VirtualActivity

internal abstract class BaseActivity<P>(
  route: String,
  protected val presenter: P,
  @param:StringRes private val title: Int
) : VirtualActivity(route) {
  protected abstract fun createBody(): View

  protected open fun configureToolbar(toolbar: MaterialToolbar) {
    toolbar.let {
      it.setNavigationIcon(R.drawable.ic_back)
      it.setNavigationContentDescription(R.string.back)
      it.setNavigationOnClickListener { finish() }
    }
  }

  final override fun onCreate(): View {
    val toolbar = MaterialToolbar(context).apply {
      this.setTitle(this@BaseActivity.title)
    }
    configureToolbar(toolbar)
    val content = createBody()
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(toolbar, MATCH_PARENT, WRAP_CONTENT)
      this.addView(content, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
  }
}
