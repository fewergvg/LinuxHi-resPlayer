package dev.fewergvg.symphotific.data

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import dev.fewergvg.symphotific.MainActivity
import java.io.File
import java.io.FileOutputStream

object AppIconManager {
    fun computeCenterSquareCrop(width: Int, height: Int): IntArray {
        val w = width.coerceAtLeast(1)
        val h = height.coerceAtLeast(1)
        val side = minOf(w, h)
        val left = (w - side) / 2
        val top = (h - side) / 2
        return intArrayOf(left, top, side)
    }

    fun saveCustomIconFromUri(context: Context, uri: Uri): File {
        val raw = context.contentResolver.openInputStream(uri)?.use { ins ->
            BitmapFactory.decodeStream(ins)
        } ?: error("Could not read selected image")

        val crop = computeCenterSquareCrop(raw.width, raw.height)
        val square = Bitmap.createBitmap(raw, crop[0], crop[1], crop[2], crop[2])
        val scaled = if (square.width != 512 || square.height != 512) {
            Bitmap.createScaledBitmap(square, 512, 512, true)
        } else {
            square
        }

        clearCustomIcon(context)
        val outFile = File(context.filesDir, "custom_app_icon_${System.currentTimeMillis()}.png")
        FileOutputStream(outFile).use { fos ->
            check(scaled.compress(Bitmap.CompressFormat.PNG, 100, fos)) {
                "Failed encoding custom icon PNG"
            }
        }
        if (scaled != square) scaled.recycle()
        if (square != raw) square.recycle()
        raw.recycle()
        return outFile
    }

    fun clearCustomIcon(context: Context) {
        context.filesDir.listFiles()?.forEach { f ->
            if (f.isFile && f.name.startsWith("custom_app_icon_") && f.name.endsWith(".png")) {
                f.delete()
            }
        }
    }

    fun pinHomeScreenShortcut(context: Context, iconPath: String): Boolean {
        if (!ShortcutManagerCompat.isRequestPinShortcutSupported(context)) {
            return false
        }
        val bmp = BitmapFactory.decodeFile(iconPath)
            ?: error("Could not decode custom icon file")
        val launchIntent = Intent(context, MainActivity::class.java).apply {
            action = Intent.ACTION_MAIN
        }
        val shortcut = ShortcutInfoCompat.Builder(
            context,
            "symphotific_custom_${System.currentTimeMillis()}"
        )
            .setShortLabel("Symphotific")
            .setLongLabel("Symphotific Hi-Res Player")
            .setIcon(IconCompat.createWithBitmap(bmp))
            .setIntent(launchIntent)
            .build()

        return ShortcutManagerCompat.requestPinShortcut(context, shortcut, null)
    }

    private fun saveSquarePngFromBitmap(
        context: Context,
        raw: Bitmap,
        subDirName: String,
        filePrefix: String,
        targetSize: Int,
    ): File {
        val crop = computeCenterSquareCrop(raw.width, raw.height)
        val square = Bitmap.createBitmap(raw, crop[0], crop[1], crop[2], crop[2])
        val scaled = if (square.width != targetSize || square.height != targetSize) {
            Bitmap.createScaledBitmap(square, targetSize, targetSize, true)
        } else {
            square
        }

        val dir = File(context.filesDir, subDirName).apply { mkdirs() }
        dir.listFiles()?.forEach { f ->
            if (f.isFile && f.name.startsWith(filePrefix) && f.name.endsWith(".png")) {
                f.delete()
            }
        }
        val outFile = File(dir, "${filePrefix}${System.currentTimeMillis()}.png")
        FileOutputStream(outFile).use { fos ->
            check(scaled.compress(Bitmap.CompressFormat.PNG, 100, fos)) {
                "Failed encoding PNG"
            }
        }
        if (scaled != square) scaled.recycle()
        if (square != raw) square.recycle()
        raw.recycle()
        return outFile
    }

    private fun saveSquarePngFromUri(
        context: Context,
        uri: Uri,
        subDirName: String,
        filePrefix: String,
        targetSize: Int,
    ): File {
        val raw = context.contentResolver.openInputStream(uri)?.use { ins ->
            BitmapFactory.decodeStream(ins)
        } ?: error("Could not decode selected image")
        return saveSquarePngFromBitmap(context, raw, subDirName, filePrefix, targetSize)
    }

    fun saveCustomIconBytes(context: Context, bytes: ByteArray): File {
        val raw = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            ?: error("Could not decode custom icon bytes")
        clearCustomIcon(context)
        val crop = computeCenterSquareCrop(raw.width, raw.height)
        val square = Bitmap.createBitmap(raw, crop[0], crop[1], crop[2], crop[2])
        val scaled = if (square.width != 512 || square.height != 512) {
            Bitmap.createScaledBitmap(square, 512, 512, true)
        } else {
            square
        }
        val outFile = File(context.filesDir, "custom_app_icon_${System.currentTimeMillis()}.png")
        FileOutputStream(outFile).use { fos ->
            check(scaled.compress(Bitmap.CompressFormat.PNG, 100, fos)) {
                "Failed encoding custom icon PNG"
            }
        }
        if (scaled != square) scaled.recycle()
        if (square != raw) square.recycle()
        raw.recycle()
        return outFile
    }

    fun savePlaylistCoverBytes(context: Context, playlistId: Long, bytes: ByteArray): File {
        val raw = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            ?: error("Could not decode playlist cover bytes")
        return saveSquarePngFromBitmap(
            context = context,
            raw = raw,
            subDirName = "playlist_covers",
            filePrefix = "playlist_${playlistId}_",
            targetSize = 640,
        )
    }

    fun savePlaylistCoverFromUri(context: Context, playlistId: Long, uri: Uri): File {
        return saveSquarePngFromUri(
            context = context,
            uri = uri,
            subDirName = "playlist_covers",
            filePrefix = "playlist_${playlistId}_",
            targetSize = 640,
        )
    }

    fun clearPlaylistCover(context: Context, playlistId: Long) {
        val dir = File(context.filesDir, "playlist_covers")
        val prefix = "playlist_${playlistId}_"
        dir.listFiles()?.forEach { f ->
            if (f.isFile && f.name.startsWith(prefix)) {
                f.delete()
            }
        }
    }

    fun saveTrackCanvasImageFromUri(context: Context, trackPath: String, uri: Uri): File {
        val hash = trackPath.hashCode().toUInt().toString(16)
        return saveSquarePngFromUri(
            context = context,
            uri = uri,
            subDirName = "track_canvases",
            filePrefix = "canvas_${hash}_",
            targetSize = 720,
        )
    }
}
