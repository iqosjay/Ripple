package com.roy.android.ripple.modules.chat.emoji

import android.content.res.AssetManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.util.Log
import android.util.LruCache
import android.widget.TextView
import com.roy.android.ripple.modules.chat.emoji.telegram.EmojiPack
import java.io.IOException
import java.util.WeakHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal object EmojiImages {
  private val scope = CoroutineScope(Dispatchers.Main.immediate + SupervisorJob())
  private val worker = Dispatchers.IO.limitedParallelism(1)
  private val cache = LruCache<Int, Bitmap>(384)
  private val waiting = mutableMapOf<Int, WeakHashMap<TextView, Unit>>()
  private val unavailable = mutableSetOf<Int>()
  private var pack: EmojiPack? = null

  // Only a visible span starts work. A recycled row or a closed chat must not own the job.
  fun bitmap(key: Int, owner: TextView): Bitmap? {
    val id = if (0 <= key) { key and 0xffff } else { key }
    cache.get(id)?.let { return it }
    if (id in unavailable) {
      return null
    }
    val listeners = waiting[id]
    if (null != listeners) {
      listeners[owner] = Unit
      return null
    }
    waiting[id] = WeakHashMap<TextView, Unit>().apply { this[owner] = Unit }
    val assets = owner.context.applicationContext.assets
    scope.launch {
      val image = withContext(worker) { decode(assets, id) }
      if (null != image) {
        cache.put(id, image)
      } else {
        unavailable.add(id)
      }
      waiting.remove(id)?.keys?.forEach { it.postInvalidateOnAnimation() }
    }
    return null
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
      if (x !is IOException && x !is IllegalStateException) {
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
