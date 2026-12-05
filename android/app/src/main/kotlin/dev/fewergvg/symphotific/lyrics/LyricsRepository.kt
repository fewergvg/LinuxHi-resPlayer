package dev.fewergvg.symphotific.lyrics

import android.content.Context
import dev.fewergvg.symphotific.model.LyricLine
import dev.fewergvg.symphotific.model.LyricsData
import dev.fewergvg.symphotific.model.Track
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.URLEncoder
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

class LyricsRepository(private val context: Context) {
    private val http = OkHttpClient.Builder()
        .connectTimeout(12, TimeUnit.SECONDS)
        .readTimeout(15, TimeUnit.SECONDS)
        .build()

    private fun cacheDir(): File = File(context.cacheDir, "lyrics").apply { mkdirs() }

    suspend fun loadLyrics(track: Track): LyricsData? = withContext(Dispatchers.IO) {
        val cacheFile = File(cacheDir(), "${sha256(track.path)}.json")
        if (cacheFile.isFile) {
            runCatching { decodeCache(cacheFile.readText(), track.path) }.getOrNull()?.let {
                return@withContext it
            }
        }

        // Look for local .lrc sidecar first when playing local storage files
        if (!track.isDriveTrack && track.path.startsWith("/")) {
            val base = File(track.path)
            val lrcFile = File(base.parentFile, "${base.nameWithoutExtension}.lrc")
            if (lrcFile.isFile && lrcFile.canRead()) {
                val raw = lrcFile.readText()
                val parsed = parseLrc(track.path, raw, source = "Local .lrc")
                if (parsed.lines.isNotEmpty()) {
                    saveCache(cacheFile, parsed)
                    return@withContext parsed
                }
            }
        }

        // Online fetch: lrc.red primary, LRCLIB fallback
        val fetched = fetchFromLrcRed(track) ?: fetchFromLrclib(track)
        if (fetched != null) {
            saveCache(cacheFile, fetched)
        }
        fetched
    }

    private fun fetchFromLrcRed(track: Track): LyricsData? {
        val title = cleanTitle(track.title)
        val artist = track.artist.takeIf { it != "Unknown Artist" && it != "Google Drive" }.orEmpty()
        val album = track.album.takeIf { it != "Cloud Library" && it != "Unknown Album" }.orEmpty()

        val queries = ArrayList<String>(2)
        if (artist.isNotBlank()) queries += "$artist $title"
        if (title.isNotBlank()) queries += title

        for (q in queries) {
            val req = Request.Builder()
                .url("https://lrc.red/search.json?q=${enc(q)}")
                .header("User-Agent", ANDROID_USER_AGENT)
                .header("X-Client-ID", "Symphotific-Android/0.4.2")
                .build()
            val body = runCatching {
                http.newCall(req).execute().use { r ->
                    if (!r.isSuccessful) null else r.body?.string()
                }
            }.getOrNull() ?: continue

            val isrc = selectBestLrcRedHit(body, title, artist, album, track.durationMs) ?: continue
            val lrcReq = Request.Builder()
                .url("https://lrc.red/s/$isrc.lrc")
                .header("User-Agent", ANDROID_USER_AGENT)
                .header("X-Client-ID", "Symphotific-Android/0.4.2")
                .build()
            val lrcRaw = runCatching {
                http.newCall(lrcReq).execute().use { r ->
                    if (!r.isSuccessful) null else r.body?.string()
                }
            }.getOrNull() ?: continue

            if (lrcRaw.isNotBlank()) {
                val parsed = parseLrc(track.path, lrcRaw, source = "lrc.red")
                if (parsed.lines.isNotEmpty()) return parsed
            }
        }
        return null
    }

    private fun fetchFromLrclib(track: Track): LyricsData? {
        val title = cleanTitle(track.title)
        val artist = track.artist.takeIf { it != "Unknown Artist" && it != "Google Drive" }.orEmpty()
        val url = buildString {
            append("https://lrclib.net/api/get?track_name=").append(enc(title))
            if (artist.isNotBlank()) append("&artist_name=").append(enc(artist))
            if (track.album.isNotBlank() && track.album != "Cloud Library" && track.album != "Unknown Album") {
                append("&album_name=").append(enc(track.album))
            }
            if (track.durationMs > 0L) append("&duration=${track.durationMs / 1000L}")
        }

        val req = Request.Builder()
            .url(url)
            .header("User-Agent", ANDROID_USER_AGENT)
            .build()

        val obj = runCatching {
            http.newCall(req).execute().use { r ->
                if (!r.isSuccessful) null else JSONObject(r.body?.string().orEmpty())
            }
        }.getOrNull() ?: searchLrclib(title, artist) ?: return null

        val synced = obj.optString("syncedLyrics").takeIf { it.isNotBlank() && it != "null" }
        val plain = obj.optString("plainLyrics").takeIf { it.isNotBlank() && it != "null" }.orEmpty()
        if (!synced.isNullOrBlank()) {
            val parsed = parseLrc(track.path, synced, source = "LRCLIB")
            if (parsed.lines.isNotEmpty()) return parsed.copy(plainText = plain)
        }
        if (plain.isNotBlank()) {
            val plainLines = plain.lines()
                .map { it.trim() }
                .filter { it.isNotEmpty() }
                .map { LyricLine(startMs = 0L, endMs = 0L, text = it) }
            return LyricsData(track.path, synced = false, source = "LRCLIB Plain", lines = plainLines, plainText = plain)
        }
        return null
    }

    private fun searchLrclib(title: String, artist: String): JSONObject? {
        val q = if (artist.isNotBlank()) "$artist $title" else title
        val req = Request.Builder()
            .url("https://lrclib.net/api/search?q=${enc(q)}")
            .header("User-Agent", ANDROID_USER_AGENT)
            .build()
        return runCatching {
            http.newCall(req).execute().use { r ->
                if (!r.isSuccessful) return@use null
                val arr = JSONArray(r.body?.string().orEmpty())
                var firstPlain: JSONObject? = null
                for (i in 0 until arr.length()) {
                    val item = arr.optJSONObject(i) ?: continue
                    if (item.optString("syncedLyrics").isNotBlank()) return@use item
                    if (firstPlain == null && item.optString("plainLyrics").isNotBlank()) {
                        firstPlain = item
                    }
                }
                firstPlain
            }
        }.getOrNull()
    }

    private fun saveCache(file: File, data: LyricsData) {
        runCatching {
            val arr = JSONArray()
            for (line in data.lines) {
                arr.put(
                    JSONObject()
                        .put("startMs", line.startMs)
                        .put("endMs", line.endMs)
                        .put("text", line.text)
                )
            }
            file.writeText(
                JSONObject()
                    .put("synced", data.synced)
                    .put("source", data.source)
                    .put("plainText", data.plainText)
                    .put("lines", arr)
                    .toString()
            )
        }
    }

    private fun decodeCache(raw: String, trackPath: String): LyricsData {
        val o = JSONObject(raw)
        val arr = o.optJSONArray("lines") ?: JSONArray()
        val lines = ArrayList<LyricLine>(arr.length())
        for (i in 0 until arr.length()) {
            val l = arr.optJSONObject(i) ?: continue
            lines += LyricLine(
                startMs = l.optLong("startMs"),
                endMs = l.optLong("endMs"),
                text = l.optString("text"),
            )
        }
        return LyricsData(
            trackPath = trackPath,
            synced = o.optBoolean("synced", false),
            source = o.optString("source", "Cached"),
            lines = lines,
            plainText = o.optString("plainText", ""),
        )
    }

    companion object {
        private const val ANDROID_USER_AGENT = "Symphotific-Android/0.4.2 (https://github.com/fewergvg/Symphotific)"
        private val LRC_TAG_REGEX = Regex("\\[(\\d{1,3}):(\\d{2})(?:[.:](\\d{1,3}))?]")
        private val ENHANCED_WORD_TAG_REGEX = Regex("<\\d{1,3}:\\d{2}(?:[.:]\\d{1,3})?>")
        private val FEAT_CLEAN_REGEX = Regex("\\s*[\\[(](?:feat\\.?|ft\\.?)[^)\\]]*[)\\]]", RegexOption.IGNORE_CASE)

        private fun normalizeMatch(raw: String): String =
            raw.lowercase().replace(Regex("[^\\p{Alnum}]+"), " ").trim()

        fun selectBestLrcRedHit(
            rawJson: String,
            title: String,
            artist: String,
            album: String,
            durationMs: Long,
        ): String? {
            val hits = runCatching { JSONObject(rawJson).optJSONArray("hits") }.getOrNull() ?: return null
            if (hits.length() == 0) return null

            val reqTitle = normalizeMatch(title)
            val reqArtist = normalizeMatch(artist)
            val reqAlbum = normalizeMatch(album)
            val variants = listOf("remix", "acoustic", "sped up", "slowed", "live", "instrumental", "karaoke")

            var bestIsrc: String? = null
            var bestScore = Int.MIN_VALUE

            for (i in 0 until hits.length()) {
                val hit = hits.optJSONObject(i) ?: continue
                val isrc = hit.optString("isrc", "").trim()
                if (isrc.isEmpty()) continue

                val hTitle = normalizeMatch(hit.optString("title", ""))
                val hArtist = normalizeMatch(hit.optString("artist", ""))
                val hAlbum = normalizeMatch(hit.optString("album", ""))
                var score = 0

                if (reqTitle.isNotEmpty()) {
                    score += when {
                        hTitle == reqTitle -> 50
                        hTitle.contains(reqTitle) || reqTitle.contains(hTitle) -> 25
                        else -> -25
                    }
                    for (kw in variants) {
                        if (hTitle.contains(kw) && !reqTitle.contains(kw)) score -= 18
                    }
                }
                if (reqArtist.isNotEmpty()) {
                    score += when {
                        hArtist == reqArtist -> 35
                        hArtist.contains(reqArtist) || reqArtist.contains(hArtist) -> 25
                        else -> -20
                    }
                }
                if (reqAlbum.isNotEmpty() && hAlbum.isNotEmpty()) {
                    if (hAlbum == reqAlbum || hAlbum.contains(reqAlbum) || reqAlbum.contains(hAlbum)) {
                        score += 12
                    }
                }
                if (durationMs > 0L && hit.has("duration")) {
                    val dSecs = hit.optDouble("duration", -1.0)
                    if (dSecs > 0.0) {
                        val diff = kotlin.math.abs((dSecs * 1000.0).toLong() - durationMs)
                        score += when {
                            diff <= 2000L -> 25
                            diff <= 5000L -> 14
                            diff <= 10_000L -> 5
                            diff > 20_000L -> -20
                            else -> 0
                        }
                    }
                }
                if (!hit.optBoolean("byModel", false)) {
                    score += 8
                }
                if (score > bestScore) {
                    bestScore = score
                    bestIsrc = isrc
                }
            }

            return if (bestScore >= 35) bestIsrc else null
        }

        fun cleanTitle(raw: String): String {
            var s = raw.replace(FEAT_CLEAN_REGEX, "").trim()
            // Strip leading track numbers like "01 - " or "01. " from Drive filenames
            s = s.replace(Regex("^\\d{1,2}[.\\-\\s]+"), "").trim()
            return s.ifBlank { raw }
        }

        fun parseLrc(trackPath: String, raw: String, source: String): LyricsData {
            val timed = ArrayList<Pair<Long, String>>()
            for (rawLine in raw.lines()) {
                val matches = LRC_TAG_REGEX.findAll(rawLine).toList()
                if (matches.isEmpty()) continue
                val text = rawLine.substring(matches.last().range.last + 1)
                    .replace(ENHANCED_WORD_TAG_REGEX, " ")
                    .replace(Regex("\\s+"), " ")
                    .trim()
                if (text.isEmpty()) continue
                for (m in matches) {
                    val mins = m.groupValues[1].toLongOrNull() ?: 0L
                    val secs = m.groupValues[2].toLongOrNull() ?: 0L
                    val fracStr = m.groupValues[3]
                    val msPart = when (fracStr.length) {
                        0 -> 0L
                        1 -> (fracStr.toLongOrNull() ?: 0L) * 100L
                        2 -> (fracStr.toLongOrNull() ?: 0L) * 10L
                        else -> fracStr.take(3).toLongOrNull() ?: 0L
                    }
                    timed += (mins * 60_000L + secs * 1000L + msPart) to text
                }
            }
            timed.sortBy { it.first }
            val lines = timed.mapIndexed { idx, (start, text) ->
                val end = timed.getOrNull(idx + 1)?.first ?: (start + 4500L)
                LyricLine(startMs = start, endMs = end, text = text)
            }
            return LyricsData(
                trackPath = trackPath,
                synced = lines.isNotEmpty(),
                source = source,
                lines = lines,
            )
        }

        private fun enc(s: String): String = URLEncoder.encode(s, "UTF-8")

        private fun sha256(s: String): String =
            MessageDigest.getInstance("SHA-256").digest(s.toByteArray())
                .joinToString("") { "%02x".format(it) }
    }
}
