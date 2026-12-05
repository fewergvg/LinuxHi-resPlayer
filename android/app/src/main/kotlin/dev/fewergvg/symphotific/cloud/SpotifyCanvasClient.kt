package dev.fewergvg.symphotific.cloud

import android.content.Context
import android.util.Base64
import dev.fewergvg.symphotific.model.SpotifyTrackVisual
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.io.File
import java.net.URLEncoder
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

object SpotifyCanvasClient {
    private const val TOKEN_URL = "https://accounts.spotify.com/api/token"
    private const val API_BASE = "https://api.spotify.com/v1"
    private const val USER_AGENT = "Symphotific-Android/0.4.1"

    private val http = OkHttpClient.Builder()
        .connectTimeout(12, TimeUnit.SECONDS)
        .readTimeout(18, TimeUnit.SECONDS)
        .build()

    @Volatile
    private var cachedToken: Triple<String, String, Long>? = null // clientId, token, expiresAtSecs
    private val visualCache = ConcurrentHashMap<String, SpotifyTrackVisual>()

    data class ParsedTrackSearch(
        val id: String,
        val name: String,
        val artistName: String,
        val artistId: String?,
        val spotifyUrl: String?,
        val albumArtUrl: String?,
    )

    data class ParsedAudioFeatures(
        val tempo: Double?,
        val energy: Double?,
        val valence: Double?,
    )

    fun parseSearchTrackJson(raw: String): ParsedTrackSearch? {
        val items = JSONObject(raw).optJSONObject("tracks")?.optJSONArray("items") ?: return null
        if (items.length() == 0) return null
        val first = items.optJSONObject(0) ?: return null
        val id = first.optString("id").takeIf { it.isNotBlank() } ?: return null
        val name = first.optString("name", "")
        val artists = first.optJSONArray("artists")
        val firstArtist = artists?.optJSONObject(0)
        val artistName = firstArtist?.optString("name", "") ?: ""
        val artistId = firstArtist?.optString("id")?.takeIf { it.isNotBlank() }
        val spotifyUrl = first.optJSONObject("external_urls")?.optString("spotify")?.takeIf { it.isNotBlank() }
        val albumArtUrl = first.optJSONObject("album")
            ?.optJSONArray("images")
            ?.optJSONObject(0)
            ?.optString("url")
            ?.takeIf { it.isNotBlank() }
        return ParsedTrackSearch(
            id = id,
            name = name,
            artistName = artistName,
            artistId = artistId,
            spotifyUrl = spotifyUrl,
            albumArtUrl = albumArtUrl,
        )
    }

    fun parseArtistBackdropJson(raw: String): Pair<String?, List<String>> {
        val obj = JSONObject(raw)
        val img = obj.optJSONArray("images")?.optJSONObject(0)?.optString("url")?.takeIf { it.isNotBlank() }
        val genresArr = obj.optJSONArray("genres")
        val genres = ArrayList<String>()
        if (genresArr != null) {
            for (i in 0 until minOf(4, genresArr.length())) {
                val g = genresArr.optString(i)
                if (g.isNotBlank()) genres += g
            }
        }
        return img to genres
    }

    fun parseAudioFeaturesJson(raw: String): ParsedAudioFeatures {
        val obj = JSONObject(raw)
        return ParsedAudioFeatures(
            tempo = obj.optDouble("tempo").takeIf { !it.isNaN() && it > 0.0 },
            energy = obj.optDouble("energy").takeIf { !it.isNaN() },
            valence = obj.optDouble("valence").takeIf { !it.isNaN() },
        )
    }

    private fun getAccessTokenBlocking(clientId: String, clientSecret: String): String {
        val cid = clientId.trim()
        val csec = clientSecret.trim()
        require(cid.isNotEmpty() && csec.isNotEmpty()) {
            "Spotify Client ID and Client Secret are required"
        }
        val now = System.currentTimeMillis() / 1000L
        val cached = cachedToken
        if (cached != null && cached.first == cid && cached.third > now + 30) {
            return cached.second
        }

        val basic = Base64.encodeToString("$cid:$csec".toByteArray(Charsets.UTF_8), Base64.NO_WRAP)
        val body = "grant_type=client_credentials".toRequestBody("application/x-www-form-urlencoded".toMediaType())
        val req = Request.Builder()
            .url(TOKEN_URL)
            .header("Authorization", "Basic $basic")
            .header("User-Agent", USER_AGENT)
            .post(body)
            .build()

        http.newCall(req).execute().use { resp ->
            val raw = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) {
                error("Spotify auth rejected (HTTP ${resp.code}): $raw")
            }
            val json = JSONObject(raw)
            val token = json.optString("access_token").takeIf { it.isNotBlank() }
                ?: error("Spotify token response missing access_token")
            val expiresIn = json.optLong("expires_in", 3600L)
            cachedToken = Triple(cid, token, now + expiresIn)
            return token
        }
    }

    suspend fun testConnection(clientId: String, clientSecret: String): String =
        withContext(Dispatchers.IO) {
            val token = getAccessTokenBlocking(clientId, clientSecret)
            val url = "$API_BASE/search?q=${URLEncoder.encode("track:Nujabes", "UTF-8")}&type=track&limit=1"
            val req = Request.Builder()
                .url(url)
                .header("Authorization", "Bearer $token")
                .header("User-Agent", USER_AGENT)
                .get()
                .build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    val body = resp.body?.string().orEmpty()
                    error("Spotify API test failed (HTTP ${resp.code}): $body")
                }
            }
            "Connected to Spotify Web API (Catalog + Artist Visuals ready)"
        }

    suspend fun fetchTrackVisual(
        context: Context,
        title: String,
        artist: String,
        clientId: String,
        clientSecret: String,
        customCanvasPath: String?,
    ): SpotifyTrackVisual = withContext(Dispatchers.IO) {
        val cid = clientId.trim()
        val csec = clientSecret.trim()
        if (cid.isEmpty() || csec.isEmpty() || title.isBlank()) {
            return@withContext SpotifyTrackVisual(customCanvasPath = customCanvasPath)
        }

        val cacheKey = "$cid|${artist.trim().lowercase(Locale.ROOT)}|${title.trim().lowercase(Locale.ROOT)}"
        visualCache[cacheKey]?.let { hit ->
            return@withContext hit.copy(customCanvasPath = customCanvasPath)
        }

        val token = runCatching { getAccessTokenBlocking(cid, csec) }.getOrNull()
            ?: return@withContext SpotifyTrackVisual(customCanvasPath = customCanvasPath)

        val cleanTitle = title.trim()
        val cleanArtist = artist.trim()
        val strictQuery = if (cleanArtist.isNotEmpty() && cleanArtist != "Unknown Artist") {
            "track:\"$cleanTitle\" artist:\"$cleanArtist\""
        } else {
            cleanTitle
        }
        val parsed = searchTrackBlocking(token, strictQuery)
            ?: searchTrackBlocking(
                token,
                if (cleanArtist.isNotEmpty() && cleanArtist != "Unknown Artist") "$cleanTitle $cleanArtist" else cleanTitle
            )
            ?: return@withContext SpotifyTrackVisual(customCanvasPath = customCanvasPath)

        var artistImg: String? = null
        var genres: List<String> = emptyList()
        if (parsed.artistId != null) {
            runCatching {
                val req = Request.Builder()
                    .url("$API_BASE/artists/${parsed.artistId}")
                    .header("Authorization", "Bearer $token")
                    .header("User-Agent", USER_AGENT)
                    .get()
                    .build()
                http.newCall(req).execute().use { resp ->
                    if (resp.isSuccessful) {
                        resp.body?.string()?.let { raw ->
                            val (img, g) = parseArtistBackdropJson(raw)
                            artistImg = img
                            genres = g
                        }
                    }
                }
            }
        }

        var features: ParsedAudioFeatures? = null
        runCatching {
            val req = Request.Builder()
                .url("$API_BASE/audio-features/${parsed.id}")
                .header("Authorization", "Bearer $token")
                .header("User-Agent", USER_AGENT)
                .get()
                .build()
            http.newCall(req).execute().use { resp ->
                if (resp.isSuccessful) {
                    resp.body?.string()?.let { raw ->
                        features = parseAudioFeaturesJson(raw)
                    }
                }
            }
        }

        val targetImageUrl = artistImg ?: parsed.albumArtUrl
        val cachedArtworkPath = targetImageUrl?.let { url ->
            downloadArtworkToCache(context, parsed.id, url)
        }

        val visual = SpotifyTrackVisual(
            matched = true,
            spotifyTrackId = parsed.id,
            spotifyUrl = parsed.spotifyUrl,
            trackName = parsed.name,
            artistName = parsed.artistName,
            albumArtUrl = parsed.albumArtUrl,
            artistImageUrl = artistImg,
            cachedArtworkPath = cachedArtworkPath,
            genres = genres,
            tempo = features?.tempo,
            energy = features?.energy,
            valence = features?.valence,
            customCanvasPath = customCanvasPath,
        )
        visualCache[cacheKey] = visual.copy(customCanvasPath = null)
        visual
    }

    private fun searchTrackBlocking(token: String, query: String): ParsedTrackSearch? {
        val url = "$API_BASE/search?q=${URLEncoder.encode(query, "UTF-8")}&type=track&limit=3"
        val req = Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
            .header("User-Agent", USER_AGENT)
            .get()
            .build()
        return runCatching {
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return@use null
                resp.body?.string()?.let { parseSearchTrackJson(it) }
            }
        }.getOrNull()
    }

    private fun downloadArtworkToCache(context: Context, trackId: String, imageUrl: String): String? {
        val dir = File(context.cacheDir, "spotify_canvas").apply { mkdirs() }
        val out = File(dir, "sp_${trackId}.jpg")
        if (out.isFile && out.length() > 0L) return out.absolutePath
        return runCatching {
            val req = Request.Builder().url(imageUrl).header("User-Agent", USER_AGENT).get().build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return@use null
                val bytes = resp.body?.bytes() ?: return@use null
                out.writeBytes(bytes)
                out.absolutePath
            }
        }.getOrNull()
    }
}
