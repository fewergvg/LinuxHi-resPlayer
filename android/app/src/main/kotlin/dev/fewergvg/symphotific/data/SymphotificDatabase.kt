package dev.fewergvg.symphotific.data

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import dev.fewergvg.symphotific.model.ListeningLogEntry
import dev.fewergvg.symphotific.model.Playlist
import dev.fewergvg.symphotific.model.Track
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

class SymphotificDatabase(context: Context) :
    SQLiteOpenHelper(context, "symphotific.db", null, 2) {

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS listening_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_path TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                album_artist TEXT NOT NULL DEFAULT '',
                duration_ms INTEGER NOT NULL DEFAULT 0,
                sample_rate INTEGER,
                bit_depth INTEGER,
                format TEXT NOT NULL DEFAULT '',
                cover_path TEXT,
                audio_device TEXT,
                bit_perfect INTEGER NOT NULL DEFAULT 0,
                played_at INTEGER NOT NULL
            )
            """.trimIndent()
        )
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_listening_log_played_at ON listening_log(played_at DESC)")

        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS playlists (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL,
                cover_path TEXT
            )
            """.trimIndent()
        )
        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id INTEGER NOT NULL,
                track_path TEXT NOT NULL,
                position INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, track_path)
            )
            """.trimIndent()
        )
        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS track_canvases (
                track_path TEXT PRIMARY KEY,
                media_path TEXT NOT NULL,
                media_type TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            )
            """.trimIndent()
        )
        db.execSQL(
            """
            CREATE TABLE IF NOT EXISTS favorites (
                track_path TEXT PRIMARY KEY
            )
            """.trimIndent()
        )
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        if (oldVersion < 2) {
            runCatching { db.execSQL("ALTER TABLE playlists ADD COLUMN cover_path TEXT") }
            db.execSQL(
                """
                CREATE TABLE IF NOT EXISTS track_canvases (
                    track_path TEXT PRIMARY KEY,
                    media_path TEXT NOT NULL,
                    media_type TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                )
                """.trimIndent()
            )
        }
    }

    fun getFavoritePaths(): Set<String> {
        val db = readableDatabase
        val set = HashSet<String>()
        db.rawQuery("SELECT track_path FROM favorites", null).use { c ->
            while (c.moveToNext()) set.add(c.getString(0))
        }
        return set
    }

    fun markFavorites(paths: List<String>): Int {
        if (paths.isEmpty()) return 0
        val db = writableDatabase
        var added = 0
        db.beginTransaction()
        try {
            for (p in paths) {
                if (p.isBlank()) continue
                val cv = ContentValues().apply { put("track_path", p) }
                if (db.insertWithOnConflict("favorites", null, cv, SQLiteDatabase.CONFLICT_IGNORE) != -1L) {
                    added++
                }
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        return added
    }

    fun toggleFavorite(trackPath: String): Boolean {
        val db = writableDatabase
        val exists = db.rawQuery(
            "SELECT 1 FROM favorites WHERE track_path = ? LIMIT 1",
            arrayOf(trackPath)
        ).use { it.moveToFirst() }
        if (exists) {
            db.delete("favorites", "track_path = ?", arrayOf(trackPath))
            return false
        }
        val cv = ContentValues().apply { put("track_path", trackPath) }
        db.insertWithOnConflict("favorites", null, cv, SQLiteDatabase.CONFLICT_IGNORE)
        return true
    }

    fun recordPlay(track: Track, audioDevice: String?, bitPerfect: Boolean) {
        val nowSecs = System.currentTimeMillis() / 1000L
        val db = writableDatabase
        val cv = ContentValues().apply {
            put("track_path", track.path)
            put("title", track.title)
            put("artist", track.artist)
            put("album", track.album)
            put("album_artist", track.albumArtist)
            put("duration_ms", track.durationMs)
            if (track.sampleRate != null) put("sample_rate", track.sampleRate) else putNull("sample_rate")
            if (track.bitDepth != null) put("bit_depth", track.bitDepth) else putNull("bit_depth")
            put("format", track.format)
            put("cover_path", track.coverUri)
            put("audio_device", audioDevice)
            put("bit_perfect", if (bitPerfect) 1 else 0)
            put("played_at", nowSecs)
        }
        db.insert("listening_log", null, cv)
    }

    fun getListeningLog(limit: Int = 5000): List<ListeningLogEntry> {
        val db = readableDatabase
        val out = ArrayList<ListeningLogEntry>()
        db.rawQuery(
            """
            SELECT id, track_path, title, artist, album, album_artist,
                   duration_ms, sample_rate, bit_depth, format, cover_path,
                   audio_device, bit_perfect, played_at
            FROM listening_log
            ORDER BY played_at DESC, id DESC
            LIMIT ?
            """.trimIndent(),
            arrayOf(limit.toString())
        ).use { c ->
            while (c.moveToNext()) {
                out += ListeningLogEntry(
                    id = c.getLong(0),
                    trackPath = c.getString(1),
                    title = c.getString(2),
                    artist = c.getString(3),
                    album = c.getString(4),
                    albumArtist = c.getString(5),
                    durationMs = c.getLong(6).coerceAtLeast(0L),
                    sampleRate = if (c.isNull(7)) null else c.getInt(7),
                    bitDepth = if (c.isNull(8)) null else c.getInt(8),
                    format = c.getString(9),
                    coverPath = c.getString(10),
                    audioDevice = c.getString(11),
                    bitPerfect = c.getInt(12) != 0,
                    playedAt = c.getLong(13),
                )
            }
        }
        return out
    }

    fun deleteLogEntry(id: Long) {
        writableDatabase.delete("listening_log", "id = ?", arrayOf(id.toString()))
    }

    fun clearListeningLog() {
        writableDatabase.delete("listening_log", null, null)
    }

    /**
     * Cross-device merge: deduplicates by (trackPath, playedAt) AND normalized (playedAt, title, artist)
     * so plays synced from Linux or another device with different file paths never duplicate.
     */
    fun mergeListeningLogEntries(entries: List<ListeningLogEntry>): Triple<Int, Int, Int> {
        val db = writableDatabase
        db.beginTransaction()
        try {
            val existing = getListeningLog(limit = 100_000)
            val existingByPath = HashSet<Pair<String, Long>>(existing.size)
            val existingByMeta = HashSet<Triple<Long, String, String>>(existing.size)
            for (e in existing) {
                existingByPath.add(e.trackPath to e.playedAt)
                metaKey(e)?.let { existingByMeta.add(it) }
            }

            var added = 0
            var skipped = 0
            for (e in entries) {
                val pathKey = e.trackPath to e.playedAt
                val mk = metaKey(e)
                if (pathKey in existingByPath || (mk != null && mk in existingByMeta)) {
                    skipped++
                    continue
                }
                existingByPath.add(pathKey)
                if (mk != null) existingByMeta.add(mk)

                val cv = ContentValues().apply {
                    put("track_path", e.trackPath)
                    put("title", e.title)
                    put("artist", e.artist)
                    put("album", e.album)
                    put("album_artist", e.albumArtist)
                    put("duration_ms", e.durationMs)
                    if (e.sampleRate != null) put("sample_rate", e.sampleRate) else putNull("sample_rate")
                    if (e.bitDepth != null) put("bit_depth", e.bitDepth) else putNull("bit_depth")
                    put("format", e.format)
                    put("cover_path", e.coverPath)
                    put("audio_device", e.audioDevice)
                    put("bit_perfect", if (e.bitPerfect) 1 else 0)
                    put("played_at", e.playedAt)
                }
                if (db.insert("listening_log", null, cv) != -1L) {
                    added++
                }
            }

            val total = db.rawQuery("SELECT COUNT(*) FROM listening_log", null).use { c ->
                if (c.moveToFirst()) c.getInt(0) else existing.size + added
            }
            db.setTransactionSuccessful()
            return Triple(added, skipped, total)
        } finally {
            db.endTransaction()
        }
    }

    fun getPlaylists(): List<Playlist> {
        val db = readableDatabase
        val out = ArrayList<Playlist>()
        db.rawQuery(
            "SELECT id, name, description, created_at, cover_path FROM playlists ORDER BY created_at DESC",
            null
        ).use { c ->
            while (c.moveToNext()) {
                val id = c.getLong(0)
                val paths = ArrayList<String>()
                db.rawQuery(
                    "SELECT track_path FROM playlist_tracks WHERE playlist_id = ? ORDER BY position ASC",
                    arrayOf(id.toString())
                ).use { tc ->
                    while (tc.moveToNext()) paths += tc.getString(0)
                }
                val rawCover = if (c.isNull(4)) null else c.getString(4)
                val validCover = rawCover?.takeIf { java.io.File(it).isFile }
                out += Playlist(
                    id = id,
                    name = c.getString(1),
                    description = c.getString(2),
                    createdAt = c.getLong(3),
                    trackPaths = paths,
                    coverPath = validCover,
                )
            }
        }
        return out
    }

    fun updatePlaylistCover(playlistId: Long, coverPath: String?) {
        val cv = ContentValues().apply {
            if (coverPath == null) putNull("cover_path") else put("cover_path", coverPath)
        }
        writableDatabase.update("playlists", cv, "id = ?", arrayOf(playlistId.toString()))
    }

    fun renamePlaylist(playlistId: Long, newName: String) {
        val trimmed = newName.trim()
        require(trimmed.isNotEmpty()) { "Playlist name cannot be empty" }
        val cv = ContentValues().apply { put("name", trimmed) }
        writableDatabase.update("playlists", cv, "id = ?", arrayOf(playlistId.toString()))
    }

    fun setTrackCanvas(trackPath: String, mediaPath: String, mediaType: String = "image") {
        val cv = ContentValues().apply {
            put("track_path", trackPath)
            put("media_path", mediaPath)
            put("media_type", mediaType)
            put("updated_at", System.currentTimeMillis() / 1000L)
        }
        writableDatabase.insertWithOnConflict("track_canvases", null, cv, SQLiteDatabase.CONFLICT_REPLACE)
    }

    fun getTrackCanvasPath(trackPath: String): String? {
        return readableDatabase.rawQuery(
            "SELECT media_path FROM track_canvases WHERE track_path = ? LIMIT 1",
            arrayOf(trackPath)
        ).use { c ->
            if (c.moveToFirst()) c.getString(0)?.takeIf { java.io.File(it).isFile } else null
        }
    }

    fun clearTrackCanvas(trackPath: String) {
        writableDatabase.delete("track_canvases", "track_path = ?", arrayOf(trackPath))
    }

    fun createPlaylist(name: String, description: String = ""): Playlist {
        val trimmed = name.trim()
        require(trimmed.isNotEmpty()) { "Playlist name cannot be empty" }
        val now = System.currentTimeMillis() / 1000L
        val cv = ContentValues().apply {
            put("name", trimmed)
            put("description", description.trim())
            put("created_at", now)
        }
        val id = writableDatabase.insertOrThrow("playlists", null, cv)
        return Playlist(id = id, name = trimmed, description = description.trim(), createdAt = now, trackPaths = emptyList())
    }

    fun deletePlaylist(playlistId: Long) {
        val db = writableDatabase
        db.delete("playlist_tracks", "playlist_id = ?", arrayOf(playlistId.toString()))
        db.delete("playlists", "id = ?", arrayOf(playlistId.toString()))
    }

    fun addTracksToPlaylist(playlistId: Long, paths: List<String>) {
        val db = writableDatabase
        db.beginTransaction()
        try {
            var nextPos = db.rawQuery(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?",
                arrayOf(playlistId.toString())
            ).use { c -> if (c.moveToFirst()) c.getInt(0) else 0 }

            for (p in paths) {
                val cv = ContentValues().apply {
                    put("playlist_id", playlistId)
                    put("track_path", p)
                    put("position", nextPos)
                }
                if (db.insertWithOnConflict("playlist_tracks", null, cv, SQLiteDatabase.CONFLICT_IGNORE) != -1L) {
                    nextPos++
                }
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
    }

    fun removeTrackFromPlaylist(playlistId: Long, path: String) {
        writableDatabase.delete(
            "playlist_tracks",
            "playlist_id = ? AND track_path = ?",
            arrayOf(playlistId.toString(), path)
        )
    }

    companion object {
        fun metaKey(e: ListeningLogEntry): Triple<Long, String, String>? {
            val t = e.title.trim().lowercase(Locale.ROOT)
            if (t.isEmpty()) return null
            val a = e.artist.trim().lowercase(Locale.ROOT)
            return Triple(e.playedAt, t, a)
        }

        fun countEntriesMissingFromRemote(
            local: List<ListeningLogEntry>,
            remote: List<ListeningLogEntry>,
        ): Int {
            val remotePaths = HashSet<Pair<String, Long>>(remote.size)
            val remoteMetas = HashSet<Triple<Long, String, String>>(remote.size)
            for (e in remote) {
                remotePaths.add(e.trackPath to e.playedAt)
                metaKey(e)?.let { remoteMetas.add(it) }
            }
            return local.count { e ->
                val pathHit = (e.trackPath to e.playedAt) in remotePaths
                val metaHit = metaKey(e)?.let { it in remoteMetas } == true
                !pathHit && !metaHit
            }
        }

        fun deduplicateCrossDevice(
            existing: List<ListeningLogEntry>,
            incoming: List<ListeningLogEntry>,
        ): Pair<List<ListeningLogEntry>, Int> {
            val byPath = HashSet<Pair<String, Long>>(existing.size)
            val byMeta = HashSet<Triple<Long, String, String>>(existing.size)
            for (e in existing) {
                byPath.add(e.trackPath to e.playedAt)
                metaKey(e)?.let { byMeta.add(it) }
            }
            val added = ArrayList<ListeningLogEntry>()
            var skipped = 0
            for (e in incoming) {
                val pathKey = e.trackPath to e.playedAt
                val mk = metaKey(e)
                if (pathKey in byPath || (mk != null && mk in byMeta)) {
                    skipped++
                    continue
                }
                byPath.add(pathKey)
                if (mk != null) byMeta.add(mk)
                added += e
            }
            return added to skipped
        }

        fun gdriveUriToTrack(uri: String): Track? {
            if (!uri.startsWith("gdrive://")) return null
            val rest = uri.removePrefix("gdrive://")
            val slash = rest.indexOf('/')
            val fileName = if (slash >= 0) rest.substring(slash + 1) else rest
            val dot = fileName.lastIndexOf('.')
            val ext = if (dot > 0 && dot < fileName.length - 1) {
                fileName.substring(dot + 1).uppercase(Locale.ROOT)
            } else {
                "AUDIO"
            }
            val title = if (dot > 0) fileName.substring(0, dot) else fileName
            return Track(
                path = uri,
                title = title.ifBlank { fileName.ifBlank { "Google Drive Track" } },
                artist = "Google Drive",
                album = "Cloud Library",
                albumArtist = "Google Drive",
                format = ext,
            )
        }

        fun formatUnixIso8601(unixSecs: Long): String {
            val fmt = SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss'Z'", Locale.US)
            fmt.timeZone = TimeZone.getTimeZone("UTC")
            return fmt.format(Date(unixSecs * 1000L))
        }

        fun formatDurationMmSs(ms: Long): String {
            val secs = (ms / 1000L).coerceAtLeast(0L)
            return String.format(Locale.US, "%d:%02d", secs / 60L, secs % 60L)
        }

        private fun csvEscape(field: String): String {
            return if (field.any { it == ',' || it == '"' || it == '\n' || it == '\r' }) {
                "\"${field.replace("\"", "\"\"")}\""
            } else {
                field
            }
        }

        private fun mdEscape(field: String): String =
            field.replace("|", "\\|").replace('\n', ' ').replace('\r', ' ')

        fun exportListeningLog(entries: List<ListeningLogEntry>, format: String): String {
            return when (format.trim().lowercase(Locale.ROOT)) {
                "csv" -> buildString {
                    appendLine("id,played_at_iso,played_at_unix,title,artist,album,album_artist,duration_ms,duration,format,sample_rate_hz,bit_depth,audio_device,bit_perfect,track_path")
                    for (e in entries) {
                        appendLine(
                            listOf(
                                e.id.toString(),
                                formatUnixIso8601(e.playedAt),
                                e.playedAt.toString(),
                                csvEscape(e.title),
                                csvEscape(e.artist),
                                csvEscape(e.album),
                                csvEscape(e.albumArtist),
                                e.durationMs.toString(),
                                formatDurationMmSs(e.durationMs),
                                csvEscape(e.format),
                                e.sampleRate?.toString() ?: "",
                                e.bitDepth?.toString() ?: "",
                                csvEscape(e.audioDevice ?: ""),
                                e.bitPerfect.toString(),
                                csvEscape(e.trackPath),
                            ).joinToString(",")
                        )
                    }
                }
                "json" -> {
                    val totalMs = entries.sumOf { it.durationMs }
                    val arr = JSONArray()
                    for (e in entries) {
                        arr.put(
                            JSONObject().apply {
                                put("id", e.id)
                                put("trackPath", e.trackPath)
                                put("title", e.title)
                                put("artist", e.artist)
                                put("album", e.album)
                                put("albumArtist", e.albumArtist)
                                put("durationMs", e.durationMs)
                                put("sampleRate", e.sampleRate ?: JSONObject.NULL)
                                put("bitDepth", e.bitDepth ?: JSONObject.NULL)
                                put("format", e.format)
                                put("coverPath", e.coverPath ?: JSONObject.NULL)
                                put("audioDevice", e.audioDevice ?: JSONObject.NULL)
                                put("bitPerfect", e.bitPerfect)
                                put("playedAt", e.playedAt)
                            }
                        )
                    }
                    JSONObject().apply {
                        put("app", "Symphotific")
                        put("developer", "fewergvg")
                        put("exportedAt", formatUnixIso8601(System.currentTimeMillis() / 1000L))
                        put("totalEntries", entries.size)
                        put("totalDurationMs", totalMs)
                        put("entries", arr)
                    }.toString(2)
                }
                "md", "markdown" -> buildString {
                    val totalMins = entries.sumOf { it.durationMs } / 60_000L
                    appendLine("# Symphotific Listening Log")
                    appendLine()
                    appendLine("- **Exported (UTC)**: ${formatUnixIso8601(System.currentTimeMillis() / 1000L)}")
                    appendLine("- **Total Plays**: ${entries.size}")
                    appendLine("- **Total Listening Time**: ${totalMins / 60}h ${totalMins % 60}m")
                    appendLine()
                    appendLine("| Date (UTC) | Title | Artist | Album | Format | Device | Bit-Perfect | Duration |")
                    appendLine("| --- | --- | --- | --- | --- | --- | --- | --- |")
                    for (e in entries) {
                        val spec = buildString {
                            append(e.format)
                            if (e.sampleRate != null) append(" %.1fkHz".format(Locale.US, e.sampleRate / 1000.0))
                            if (e.bitDepth != null) append("/${e.bitDepth}bit")
                        }.trim()
                        appendLine(
                            "| ${formatUnixIso8601(e.playedAt)} | ${mdEscape(e.title)} | ${mdEscape(e.artist)} | ${mdEscape(e.album)} | ${mdEscape(spec)} | ${mdEscape(e.audioDevice ?: "Android")} | ${if (e.bitPerfect) "Yes" else "No"} | ${formatDurationMmSs(e.durationMs)} |"
                        )
                    }
                }
                "m3u8", "m3u" -> buildString {
                    appendLine("#EXTM3U")
                    val seen = HashSet<String>()
                    for (e in entries) {
                        if (!seen.add(e.trackPath)) continue
                        appendLine("#EXTINF:${e.durationMs / 1000L},${e.artist} - ${e.title}")
                        appendLine(e.trackPath)
                    }
                }
                else -> throw IllegalArgumentException("Unsupported format: $format")
            }
        }

        fun parseListeningLogJson(raw: String): List<ListeningLogEntry> {
            val root = JSONObject(raw)
            val arr = root.optJSONArray("entries") ?: return emptyList()
            val out = ArrayList<ListeningLogEntry>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val trackPath = o.optString("trackPath", "")
                if (trackPath.isBlank()) continue
                out += ListeningLogEntry(
                    id = o.optLong("id", 0L),
                    trackPath = trackPath,
                    title = o.optString("title", "Unknown"),
                    artist = o.optString("artist", "Unknown Artist"),
                    album = o.optString("album", "Unknown Album"),
                    albumArtist = o.optString("albumArtist", o.optString("artist", "")),
                    durationMs = o.optLong("durationMs", 0L),
                    sampleRate = if (o.isNull("sampleRate")) null else o.optInt("sampleRate"),
                    bitDepth = if (o.isNull("bitDepth")) null else o.optInt("bitDepth"),
                    format = o.optString("format", ""),
                    coverPath = if (o.isNull("coverPath")) null else o.optString("coverPath", "").takeIf { it.isNotBlank() },
                    audioDevice = if (o.isNull("audioDevice")) null else o.optString("audioDevice", "").takeIf { it.isNotBlank() },
                    bitPerfect = o.optBoolean("bitPerfect", false),
                    playedAt = o.optLong("playedAt", 0L),
                )
            }
            return out
        }
    }
}
