package dev.fewergvg.symphotific.data

import android.content.ContentUris
import android.content.Context
import android.net.Uri
import android.provider.MediaStore
import dev.fewergvg.symphotific.model.Track
import java.io.File
import java.util.Locale

object LocalMediaScanner {
    private val ALBUM_ART_URI = Uri.parse("content://media/external/audio/albumart")

    fun scanMediaStore(context: Context, favorites: Set<String>): List<Track> {
        val resolver = context.contentResolver
        val projection = arrayOf(
            MediaStore.Audio.Media._ID,
            MediaStore.Audio.Media.DATA,
            MediaStore.Audio.Media.TITLE,
            MediaStore.Audio.Media.ARTIST,
            MediaStore.Audio.Media.ALBUM,
            MediaStore.Audio.Media.ALBUM_ID,
            MediaStore.Audio.Media.DURATION,
            MediaStore.Audio.Media.SIZE,
            MediaStore.Audio.Media.MIME_TYPE,
        )

        val tracks = ArrayList<Track>()
        resolver.query(
            MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
            projection,
            "${MediaStore.Audio.Media.IS_MUSIC} != 0",
            null,
            "${MediaStore.Audio.Media.TITLE} COLLATE NOCASE ASC"
        )?.use { c ->
            val idCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media._ID)
            val dataCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.DATA)
            val titleCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.TITLE)
            val artistCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.ARTIST)
            val albumCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM)
            val albumIdCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM_ID)
            val durCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.DURATION)
            val sizeCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.SIZE)
            val mimeCol = c.getColumnIndexOrThrow(MediaStore.Audio.Media.MIME_TYPE)

            while (c.moveToNext()) {
                val id = c.getLong(idCol)
                val filePath = c.getString(dataCol)
                val contentUri = ContentUris.withAppendedId(
                    MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                    id
                ).toString()
                val stablePath = filePath?.takeIf { it.isNotBlank() } ?: contentUri
                val title = c.getString(titleCol)?.takeIf { it.isNotBlank() }
                    ?: File(stablePath).nameWithoutExtension
                val artist = c.getString(artistCol)?.takeIf { it.isNotBlank() && it != "<unknown>" }
                    ?: "Unknown Artist"
                val album = c.getString(albumCol)?.takeIf { it.isNotBlank() && it != "<unknown>" }
                    ?: "Unknown Album"
                val albumId = c.getLong(albumIdCol)
                val coverUri = if (albumId > 0L) {
                    ContentUris.withAppendedId(ALBUM_ART_URI, albumId).toString()
                } else null
                val durationMs = c.getLong(durCol).coerceAtLeast(0L)
                val size = c.getLong(sizeCol).coerceAtLeast(0L)
                val mime = c.getString(mimeCol) ?: ""
                val ext = detectFormat(stablePath, mime)

                tracks += Track(
                    id = id,
                    path = stablePath,
                    title = title,
                    artist = artist,
                    album = album,
                    albumArtist = artist,
                    durationMs = durationMs,
                    format = ext,
                    fileSize = size,
                    coverUri = coverUri,
                    isFavorite = stablePath in favorites,
                )
            }
        }
        return tracks
    }

    private fun detectFormat(path: String, mimeType: String): String {
        val ext = File(path).extension.uppercase(Locale.ROOT)
        if (ext.isNotBlank()) return ext
        return when {
            mimeType.contains("flac", ignoreCase = true) -> "FLAC"
            mimeType.contains("wav", ignoreCase = true) -> "WAV"
            mimeType.contains("alac", ignoreCase = true) -> "ALAC"
            mimeType.contains("opus", ignoreCase = true) -> "OPUS"
            mimeType.contains("ogg", ignoreCase = true) -> "OGG"
            mimeType.contains("mp4", ignoreCase = true) || mimeType.contains("aac", ignoreCase = true) -> "M4A"
            mimeType.contains("mpeg", ignoreCase = true) -> "MP3"
            else -> "AUDIO"
        }
    }
}
