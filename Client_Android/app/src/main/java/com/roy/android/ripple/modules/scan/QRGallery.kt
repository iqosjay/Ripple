package com.roy.android.ripple.modules.scan

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.media.MediaScannerConnection
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.io.OutputStream
import java.util.UUID

internal interface QRPermission {
  fun requestSave()
}

internal object QRGallery {
  fun save(context: Context, code: Bitmap) {
    val factor = (1024 + code.width - 1) / code.width
    val image = Bitmap.createScaledBitmap(code, code.width * factor, code.height * factor, false)
    val name = "Ripple-QR-" + UUID.randomUUID() + ".png"
    fun write(stream: OutputStream) = stream.use { check(image.compress(Bitmap.CompressFormat.PNG, 100, it)) }
    if (Build.VERSION_CODES.Q <= Build.VERSION.SDK_INT) {
      val resolver = context.contentResolver
      val values = ContentValues().apply {
        put(MediaStore.Images.Media.DISPLAY_NAME, name)
        put(MediaStore.Images.Media.MIME_TYPE, "image/png")
        put(MediaStore.Images.Media.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/Ripple")
        put(MediaStore.Images.Media.IS_PENDING, 1)
      }
      val target = checkNotNull(resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values))
      try {
        write(checkNotNull(resolver.openOutputStream(target)))
        values.clear()
        values.put(MediaStore.Images.Media.IS_PENDING, 0)
        check(1 == resolver.update(target, values, null, null))
      } catch (x: Throwable) {
        resolver.delete(target, null, null)
        throw x
      }
    } else {
      @Suppress("DEPRECATION")
      val folder = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_PICTURES), "Ripple")
      check(folder.isDirectory || folder.mkdirs())
      val target = File(folder, name)
      check(target.createNewFile())
      try {
        write(target.outputStream())
        MediaScannerConnection.scanFile(context, arrayOf(target.absolutePath), arrayOf("image/png"), null)
      } catch (x: Throwable) {
        target.delete()
        throw x
      }
    }
  }
}
