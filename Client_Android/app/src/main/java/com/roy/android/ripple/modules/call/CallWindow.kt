package com.roy.android.ripple.modules.call

import android.app.Dialog
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.Window
import android.view.WindowManager
import android.widget.Chronometer
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.appcompat.widget.AppCompatImageButton
import androidx.appcompat.widget.TooltipCompat
import androidx.core.graphics.ColorUtils
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import com.google.android.material.R as Material
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import org.webrtc.SurfaceViewRenderer

// A modal window keeps the conversation and its draft mounted behind the call. The controller
// retains the connection across rotation, while every renderer belongs to one window only.
internal class CallWindow(
  private val context: Context,
  private val call: CallSession,
  private val name: String,
  photo: Bitmap?,
  private val actions: CallController
) {
  private val colors = context.palette()
  private val dialog = Dialog(context, R.style.Theme_Ripple)
  private val root = LinearLayout(context).apply {
    this.isMotionEventSplittingEnabled = false
    this.orientation = LinearLayout.VERTICAL
    this.setBackgroundColor(colors.surface)
    this.keepScreenOn = true
  }
  private val stage = FrameLayout(context)
  private val remote = if (call.video) { SurfaceViewRenderer(context) } else { null }
  private val local = if (call.video) { SurfaceViewRenderer(context).apply { this.setZOrderMediaOverlay(true) } } else { null }
  private val halo = View(context).apply {
    this.background = shape(colors.primaryContainer, 72)
  }
  private val waves = if (CallPhase.INCOMING == call.phase) { IncomingCallWaves(context) } else { null }
  private val identity = FrameLayout(context).apply {
    waves?.let { this.addView(it, MATCH_PARENT, MATCH_PARENT) }
    this.addView(halo, FrameLayout.LayoutParams(128.dpi, 128.dpi, Gravity.CENTER))
    this.addView(AvatarView(context).apply {
      this.setTextAppearance(Material.style.TextAppearance_Material3_DisplaySmall)
      this.bind(call.peer, name, photo)
      this.elevation = 3.dpf
    }, FrameLayout.LayoutParams(112.dpi, 112.dpi, Gravity.CENTER))
  }
  private val kind = text(Material.style.TextAppearance_Material3_TitleSmall, colors.brand)
  private val status = text(Material.style.TextAppearance_Material3_BodyLarge, colors.muted).apply {
    this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
  }
  private val timer = clock()
  private val videoHeader = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.gravity = Gravity.CENTER
    this.background = shape(colors.containerHigh, 20)
    this.elevation = 3.dpf
    this.setPadding(16.dpi, 8.dpi, 16.dpi, 8.dpi)
    this.addView(title(Material.style.TextAppearance_Material3_TitleMedium))
  }
  private val videoTimer = clock()
  private val summary = ScrollView(context).apply {
    this.isFillViewport = true
    this.setBackgroundColor(colors.surface)
    this.addView(LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER
      this.setPadding(20.dpi, 20.dpi, 20.dpi, 20.dpi)
      this.addView(kind)
      this.addView(identity, 176.dpi, 176.dpi)
      this.addView(title(Material.style.TextAppearance_Material3_HeadlineMedium))
      this.addView(status, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.topMargin = 8.dpi })
      this.addView(timer)
    }, MATCH_PARENT, WRAP_CONTENT)
  }

  private val controls = LinearLayout(context).apply {
    this.gravity = Gravity.CENTER
    this.setPadding(8.dpi, 16.dpi, 8.dpi, 12.dpi)
  }
  private val mic = Control(actions::mute)
  private val route = Control(actions::speaker)
  private val flip = Control(actions::switchCamera)
  private val end = Control(actions::hangUp)
  private val incomingActions = if (CallPhase.INCOMING == call.phase) { createIncomingActions() } else { null }
  private val activeActions = HorizontalScrollView(context).apply {
    this.isFillViewport = true
    this.isHorizontalScrollBarEnabled = false
    this.background = shape(colors.container, 28)
    this.elevation = 3.dpf
    this.addView(controls, WRAP_CONTENT, WRAP_CONTENT)
  }
  private var lastPhase: CallPhase? = null
  private var lastStreaming = false

  init {
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
    dialog.setCancelable(false)
    dialog.setContentView(root)
    stage.let {
      if (null != remote && null != local) {
        it.addView(remote, MATCH_PARENT, MATCH_PARENT)
        videoHeader.addView(videoTimer)
        it.addView(videoHeader, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.START or Gravity.TOP).apply {
          this.marginStart = 16.dpi
          this.marginEnd = 128.dpi
          this.topMargin = 16.dpi
        })
        it.addView(local, FrameLayout.LayoutParams(96.dpi, 128.dpi, Gravity.END or Gravity.TOP).apply {
          this.marginEnd = 16.dpi
          this.topMargin = 16.dpi
        })
      }
      it.addView(summary, MATCH_PARENT, MATCH_PARENT)
    }
    root.addView(stage, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    incomingActions?.let { root.addView(it, MATCH_PARENT, WRAP_CONTENT) }
    root.addView(activeActions, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
      this.setMargins(12.dpi, 12.dpi, 12.dpi, 16.dpi)
    })
    ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
      val safe = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
      insets
    }
    flip.bind(R.string.call_flip, R.drawable.ic_chat_flip)
    end.bind(R.string.call_end, R.drawable.ic_call_end, colors.error, colors.onError)
  }

  private fun createIncomingActions() = LinearLayout(context).apply {
    this.gravity = Gravity.CENTER_HORIZONTAL
    this.setPadding(12.dpi, 8.dpi, 12.dpi, 24.dpi)
    // A second finger cancels the first gesture instead of starting a second response.
    this.isMotionEventSplittingEnabled = false
    val decline = IncomingCallButton(context).apply {
      this.bind(R.string.call_decline, R.drawable.ic_call_end, colors.error, colors.onError)
      this.setOnClickListener {
        if (dialog.isShowing && CallPhase.INCOMING == call.phase) {
          actions.hangUp()
        }
      }
    }
    val accept = IncomingCallButton(context).apply {
      val image = if (call.video) { R.drawable.ic_chat_video } else { R.drawable.ic_call_phone }
      this.bind(R.string.call_accept, image, colors.brand, colors.onBrand)
      this.setOnClickListener {
        if (dialog.isShowing && CallPhase.INCOMING == call.phase) {
          actions.accept()
        }
      }
    }
    this.addView(decline, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(accept, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    waves?.onPulse = { pulse ->
      halo.scaleX = 1f + .04f * pulse
      halo.scaleY = halo.scaleX
      decline.hint(pulse)
      accept.hint(pulse)
    }
  }

  fun show(media: CallMedia?) {
    dialog.window?.let {
      WindowCompat.setDecorFitsSystemWindows(it, false)
      WindowCompat.getInsetsController(it, it.decorView).apply {
        this.isAppearanceLightStatusBars = !colors.dark
        this.isAppearanceLightNavigationBars = !colors.dark
      }
      it.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      it.setLayout(MATCH_PARENT, MATCH_PARENT)
    }
    render()
    dialog.show()
    ViewCompat.requestApplyInsets(root)
    if (null != media) {
      attach(media)
    }
  }

  fun attach(engine: CallMedia) {
    if (null != remote && null != local) {
      engine.attach(local, remote)
    }
  }

  fun dismiss() {
    timer.stop()
    videoTimer.stop()
    dialog.dismiss()
  }

  fun level(value: Float) {
    val scale = 1f + value.coerceIn(0f, 1f) * .32f
    halo.let {
      it.scaleX = scale
      it.scaleY = scale
    }
  }

  fun render() {
    val incoming = CallPhase.INCOMING == call.phase
    val connected = CallPhase.CONNECTED == call.phase
    val streaming = connected && call.receivingVideo
    val live = connected || CallPhase.CONNECTING == call.phase
    if (lastPhase != call.phase || streaming != lastStreaming) {
      lastStreaming = streaming
      lastPhase = call.phase
      kind.setText(when {
        incoming && call.video -> R.string.call_incoming_video
        incoming               -> R.string.call_incoming_voice
        call.video             -> R.string.call_video
        else                   -> R.string.call_voice
      })
      status.isVisible = !connected
      status.setText(when (call.phase) {
        CallPhase.PERMISSION -> R.string.call_permission
        CallPhase.DIALING    -> R.string.call_dialing
        CallPhase.RINGING    -> R.string.call_ringing
        CallPhase.INCOMING   -> R.string.call_incoming_hint
        else                 -> R.string.call_connecting
      })
      local?.isVisible = live
      remote?.isVisible = live
      videoHeader.isVisible = streaming
      summary.isVisible = !streaming
      timer.isVisible = connected && !streaming
      if (connected) {
        timer.stop()
        val clock = if (streaming) { videoTimer } else { timer }
        clock.let {
          it.base = call.connectedAt
          it.start()
        }
      }
      incomingActions?.isVisible = incoming
      waves?.isVisible = incoming
      activeActions.isVisible = !incoming
      mic.root.isVisible = live
      route.root.isVisible = live
      flip.root.isVisible = live && call.video
      val panel = if (incoming) { incomingActions } else { controls }
      panel?.let {
        it.animate().cancel()
        it.translationY = 6.dpf
        it.animate().translationY(0f).setDuration(160L).start()
      }
    }
    if (call.muted) {
      level(0f)
      mic.bind(R.string.call_unmute, R.drawable.ic_call_muted, colors.brand, colors.onBrand)
    } else {
      mic.bind(R.string.call_mute, R.drawable.ic_chat_mic)
    }
    if (call.speaker) {
      route.bind(R.string.call_earpiece, R.drawable.ic_call_speaker, colors.brand, colors.onBrand)
    } else {
      route.bind(R.string.call_speaker, R.drawable.ic_call_speaker)
    }
  }

  private fun clock() = Chronometer(context).apply {
    this.setTextAppearance(Material.style.TextAppearance_Material3_TitleLarge)
    this.setTextColor(colors.brand)
    this.gravity = Gravity.CENTER
  }

  private fun shape(fill: Int, radius: Int) = GradientDrawable().apply {
    this.setColor(fill)
    this.cornerRadius = radius.dpf
  }

  private fun text(style: Int, ink: Int) = TextView(context).apply {
    this.setTextAppearance(style)
    this.setTextColor(ink)
    this.gravity = Gravity.CENTER
  }

  private fun title(style: Int) = text(style, colors.text).apply {
    this.text = name
    this.maxLines = 1
    this.ellipsize = TextUtils.TruncateAt.END
  }

  private inner class Control(action: () -> Unit) {
    private val icon = AppCompatImageButton(context).apply {
      this.setPadding(0, 0, 0, 0)
      this.elevation = 2.dpf
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
      this.isClickable = false
      this.isFocusable = false
    }
    private val caption = text(Material.style.TextAppearance_Material3_LabelMedium, colors.text).apply {
      this.setPadding(2.dpi, 8.dpi, 2.dpi, 0)
      this.maxLines = 2
      this.ellipsize = TextUtils.TruncateAt.END
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val root = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.gravity = Gravity.CENTER_HORIZONTAL
      this.isFocusable = true
      this.minimumWidth = 72.dpi
      this.addView(icon, 56.dpi, 56.dpi)
      this.addView(caption, MATCH_PARENT, WRAP_CONTENT)
      this.setOnClickListener { action() }
    }

    init {
      controls.addView(root, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = Gravity.TOP
      })
    }

    fun bind(@StringRes label: Int, @DrawableRes image: Int, fill: Int = colors.secondaryContainer, ink: Int = colors.onSecondaryContainer) {
      val value = context.getString(label)
      caption.text = value
      root.contentDescription = value
      TooltipCompat.setTooltipText(root, value)
      icon.let {
        it.setImageResource(image)
        it.setColorFilter(ink)
        it.isDuplicateParentStateEnabled = true
        it.background = RippleDrawable(ColorStateList.valueOf(ColorUtils.setAlphaComponent(ink, 40)), shape(fill, 28), null)
      }
    }
  }
}
