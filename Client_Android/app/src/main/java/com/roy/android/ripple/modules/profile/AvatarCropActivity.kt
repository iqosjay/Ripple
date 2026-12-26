package com.roy.android.ripple.modules.profile

import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.core.view.isVisible
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class AvatarCropActivity(
  private val chat: ChatPresenter,
  override val presenter: AvatarCropPresenter
) : BaseActivity<AvatarCropPresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.AVATAR_CROP
  override val titleRes = R.string.avatar_crop
  private val scope = MainScope()
  private var observing: Job? = null
  private lateinit var crop: AvatarCropView
  private lateinit var hint: TextView
  private lateinit var progress: ProgressBar
  private lateinit var reset: MaterialButton
  private lateinit var submit: MaterialButton

  override fun createBody(): View {
    val colors = context.palette()
    crop = AvatarCropView(context).apply { this.contentDescription = context.getString(R.string.avatar_hint) }
    progress = ProgressBar(context)
    hint = TextView(context).apply {
      this.setTextColor(colors.text)
      this.gravity = Gravity.CENTER
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 0)
    }
    reset = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.setText(R.string.avatar_reset)
      this.setOnClickListener {
        crop.photo?.crop?.reset()
        crop.invalidate()
      }
    }
    submit = rippleButton(context).apply {
      this.setText(R.string.profile_save)
      this.setOnClickListener { presenter.submit() }
    }
    val actions = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.setPadding(16.dpi, 8.dpi, 16.dpi, 12.dpi)
      this.addView(reset, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(submit, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(FrameLayout(context).apply {
        this.addView(crop, MATCH_PARENT, MATCH_PARENT)
        this.addView(progress, FrameLayout.LayoutParams(48.dpi, 48.dpi, Gravity.CENTER))
      }, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      this.addView(hint, MATCH_PARENT, WRAP_CONTENT)
      this.addView(actions, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  override fun onStart() {
    chat.attach(this)
    observing = scope.launch {
      presenter.state.collect { state ->
        if (state.done) {
          finish()
          return@collect
        }
        crop.photo = state.photo
        val enabled = !state.busy && null != state.photo
        crop.isEnabled = enabled
        reset.isEnabled = enabled
        submit.isEnabled = enabled
        progress.isVisible = state.busy
        hint.setText(when {
          0 != state.error                   -> state.error
          state.busy && null != state.photo -> R.string.profile_saving
          else                              -> R.string.avatar_hint
        })
      }
    }
  }

  override fun render(state: ChatState) = presenter.observe(state)

  override fun onStop() {
    observing?.cancel()
    chat.detach(this)
  }

  override fun onDestroy() {
    scope.cancel()
  }
}
