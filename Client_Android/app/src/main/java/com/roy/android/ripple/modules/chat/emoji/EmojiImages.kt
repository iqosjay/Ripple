package com.roy.android.ripple.modules.chat.emoji

import android.content.Context
import android.content.res.AssetManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.util.Log
import android.util.LruCache
import android.view.Choreographer
import android.view.View
import android.widget.TextView
import androidx.core.graphics.withScale
import com.roy.android.ripple.modules.chat.emoji.telegram.EmojiPack
import java.io.IOException
import java.util.WeakHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal object EmojiImages {
  private class Request {
    val views = WeakHashMap<View, Unit>()
    var job: Job? = null
  }

  private val scope = CoroutineScope(Dispatchers.Main.immediate + SupervisorJob())
  private val worker = Dispatchers.IO.limitedParallelism(1)
  private val cache = LruCache<Int, Bitmap>(384)
  private val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
  private val waiting = mutableMapOf<Int, Request>()
  private val changed = WeakHashMap<View, Unit>()
  private var scheduled = false
  private val unavailable = mutableSetOf<Int>()
  private var pack: EmojiPack? = null

  // Direction changes only the canvas transform. Both spellings share the same bitmap.
  private fun imageId(key: Int) = if (0 <= key) { key and 0xffff } else { key }

  fun failed(key: Int) = imageId(key) in unavailable

  fun preload(context: Context, key: Int) {
    load(context, key, null)
  }

  fun bitmap(key: Int, owner: View): Bitmap? = load(owner.context, key, owner)

  fun draw(owner: View, key: Int, canvas: Canvas, bounds: RectF) {
    val image = bitmap(key, owner) ?: return
    if (EmojiCatalog.MIRRORED <= key) {
      canvas.withScale(-1f, 1f, bounds.centerX(), bounds.centerY()) {
        drawBitmap(image, null, bounds, paint)
      }
    } else {
      canvas.drawBitmap(image, null, bounds, paint)
    }
  }

  private fun load(context: Context, key: Int, owner: View?): Bitmap? {
    val id = imageId(key)
    cache.get(id)?.let { return it }
    if (id in unavailable) {
      return null
    }
    val request = waiting.getOrPut(id) { Request() }
    if (null != owner) {
      request.views[owner] = Unit
    }
    if (null != request.job) {
      return null
    }
    val assets = context.applicationContext.assets
    request.job = scope.launch {
      val image = withContext(worker) { decode(assets, id) }
      if (waiting[id] !== request) {
        return@launch
      }
      waiting.remove(id)
      if (null != image) {
        cache.put(id, image)
      } else {
        unavailable.add(id)
      }
      changed.putAll(request.views)
      scheduleRedraw()
    }
    return null
  }

  fun release(owner: View, key: Int) {
    changed.remove(owner)
    val id = imageId(key)
    val request = waiting[id] ?: return
    if (null != request.views.remove(owner) && request.views.isEmpty()) {
      waiting.remove(id)
      request.job?.cancel()
    }
  }

  fun release(owner: TextView) {
    changed.remove(owner)
    val requests = waiting.values.iterator()
    while (requests.hasNext()) {
      val request = requests.next()
      if (null != request.views.remove(owner) && request.views.isEmpty()) {
        requests.remove()
        request.job?.cancel()
      }
    }
  }

  // Several spans on one line often finish together. Invalidate its display list only once per frame.
  private fun scheduleRedraw() {
    if (scheduled || changed.isEmpty()) {
      return
    }
    scheduled = true
    Choreographer.getInstance().postFrameCallback {
      scheduled = false
      val views = changed.keys.toList()
      changed.clear()
      for (view in views) {
        when (view) {
          is TextView  -> EmojiText.refresh(view)
          is EmojiIcon -> view.imageChanged()
          else         -> view.invalidate()
        }
      }
    }
  }

  private fun decode(assets: AssetManager, id: Int): Bitmap? {
    return try {
      if (0 > id) {
        handshake(assets, -id - 1)
      } else {
        val decoder = pack ?: EmojiPack(assets).also { pack = it }
        decoder.getEmoji(id ushr 12, id and 0xfff)
      }
    } catch (x: Throwable) {
      if (x !is IOException && x !is RuntimeException) {
        throw x
      }
      Log.w("EmojiImages", "Cannot decode bundled image $id", x)
      null
    }
  }

  private fun handshake(assets: AssetManager, tones: Int): Bitmap? {
    fun half(tone: Int, side: Int) = assets.open("emoji/compound/0_" + (tone - 1) + "_" + side + ".png").use {
      BitmapFactory.decodeStream(it)
    }
    val left = half(tones / 6, 0) ?: return null
    val right = half(tones % 6, 1) ?: return null
    val result = Bitmap.createBitmap(left.width, left.height, Bitmap.Config.ARGB_8888)
    Canvas(result).run {
      drawBitmap(left, 0f, 0f, null)
      drawBitmap(right, 0f, 0f, null)
    }
    return result
  }
}
