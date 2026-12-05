package dev.fewergvg.symphotific.lyrics

import android.content.Context
import dev.fewergvg.symphotific.model.LyricLine
import dev.fewergvg.symphotific.model.LyricsData
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

class GeminiLyricsClient(private val context: Context) {
    private val http = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(90, TimeUnit.SECONDS)
        .build()

    private fun cacheDir(): File = File(context.cacheDir, "lyrics_ai").apply { mkdirs() }

    suspend fun annotateLyrics(
        lyrics: LyricsData,
        title: String,
        artist: String,
        apiKey: String,
        model: String,
        targetLanguage: String,
        force: Boolean = false,
    ): LyricsData = withContext(Dispatchers.IO) {
        val cleanKey = apiKey.trim()
        require(cleanKey.isNotBlank()) { "Enter your Gemini API key in Settings first." }
        if (lyrics.lines.isEmpty()) return@withContext lyrics

        val cacheKey = sha256("${lyrics.trackPath}::${lyrics.lines.size}::$targetLanguage")
        val cacheFile = File(cacheDir(), "$cacheKey.json")
        if (!force && cacheFile.isFile) {
            runCatching { applyCachedAnnotations(lyrics, cacheFile.readText()) }
                .getOrNull()?.let { return@withContext it }
        }

        val inputLines = JSONArray()
        lyrics.lines.forEachIndexed { i, line ->
            inputLines.put(JSONObject().put("index", i).put("text", line.text))
        }

        val prompt = """
            You are a bilingual lyricist and phonetician.
            Song: "$title" by "$artist".
            For each lyric line in the JSON array below, produce:
            - "index": the exact integer index
            - "romanization": natural phonetic reading (Romaji for Japanese, Revised Romanization for Korean, Pinyin with tone marks for Chinese, RTGS/phonetic Latin for Thai/other non-Latin scripts). If the line is already purely Latin/English, set "" (empty string).
            - "translation": natural concise translation into $targetLanguage. If the line is already fluently in $targetLanguage, set "" (empty string).
            Keep array order and exact index values.
            Lyrics JSON:
            $inputLines
        """.trimIndent()

        val schema = JSONObject(
            """
            {
              "type": "object",
              "properties": {
                "items": {
                  "type": "array",
                  "items": {
                    "type": "object",
                    "properties": {
                      "index": { "type": "integer" },
                      "romanization": { "type": "string" },
                      "translation": { "type": "string" }
                    },
                    "required": ["index", "romanization", "translation"]
                  }
                }
              },
              "required": ["items"]
            }
            """.trimIndent()
        )

        val chain = buildFallbackChain(model)
        var lastErr = "Gemini request failed"
        for (candidate in chain) {
            val payload = JSONObject()
                .put("model", candidate)
                .put("input", prompt)
                .put("store", false)
                .put("response_format", schema)

            val req = Request.Builder()
                .url("https://generativelanguage.googleapis.com/v1/interactions")
                .header("Content-Type", "application/json")
                .header("x-goog-api-key", cleanKey)
                .post(payload.toString().toRequestBody("application/json".toMediaType()))
                .build()

            val result = runCatching {
                http.newCall(req).execute().use { resp ->
                    val body = resp.body?.string().orEmpty()
                    if (resp.code == 429 || resp.code == 503) {
                        lastErr = "HTTP ${resp.code} on $candidate"
                        return@use null
                    }
                    if (!resp.isSuccessful) {
                        error("Gemini HTTP ${resp.code}: $body")
                    }
                    extractModelOutputText(body)
                }
            }.getOrElse {
                lastErr = it.message ?: lastErr
                throw it
            }

            if (result != null) {
                cacheFile.writeText(result)
                return@withContext applyCachedAnnotations(lyrics, result)
            }
        }

        error("All fallback Gemini models experienced high demand ($lastErr)")
    }

    private fun extractModelOutputText(raw: String): String {
        val root = JSONObject(raw)
        val steps = root.optJSONArray("steps")
        if (steps != null) {
            for (i in 0 until steps.length()) {
                val st = steps.optJSONObject(i) ?: continue
                if (st.optString("type") == "model_output") {
                    val content = st.opt("content")
                    when (content) {
                        is String -> if (content.isNotBlank()) return content
                        is JSONArray -> {
                            for (j in 0 until content.length()) {
                                val part = content.optJSONObject(j)
                                val txt = part?.optString("text")
                                if (!txt.isNullOrBlank()) return txt
                            }
                        }
                    }
                }
            }
        }
        val outputs = root.optJSONArray("outputs")
        if (outputs != null) {
            for (i in 0 until outputs.length()) {
                val txt = outputs.optJSONObject(i)?.optString("text")
                if (!txt.isNullOrBlank()) return txt
            }
        }
        error("Could not extract model_output JSON from Gemini Interactions response")
    }

    private fun applyCachedAnnotations(lyrics: LyricsData, rawJson: String): LyricsData {
        val cleaned = rawJson.trim()
            .removePrefix("```json")
            .removePrefix("```")
            .removeSuffix("```")
            .trim()
        val root = JSONObject(cleaned)
        val items = root.optJSONArray("items") ?: return lyrics
        val map = HashMap<Int, Pair<String?, String?>>(items.length())
        for (i in 0 until items.length()) {
            val o = items.optJSONObject(i) ?: continue
            val idx = o.optInt("index", -1)
            if (idx < 0) continue
            val rom = o.optString("romanization", "").trim().takeIf { it.isNotEmpty() }
            val tr = o.optString("translation", "").trim().takeIf { it.isNotEmpty() }
            map[idx] = rom to tr
        }

        val updated = lyrics.lines.mapIndexed { idx, line ->
            val ann = map[idx]
            if (ann != null) line.copy(romanization = ann.first, translation = ann.second) else line
        }
        return lyrics.copy(lines = updated)
    }

    companion object {
        private val LOW_DEMAND_ORDER = listOf(
            "gemini-3.5-flash-lite",
            "gemini-3.1-flash-lite",
            "gemma-4-26b-a4b-it",
            "gemma-4-31b-it",
            "gemini-3.6-flash",
            "gemini-3.7-flash",
            "gemini-3.8-flash",
            "gemini-4-hydrogen",
        )

        fun buildFallbackChain(selected: String): List<String> {
            val norm = selected.trim().ifBlank { "gemini-3.5-flash-lite" }
            val chain = ArrayList<String>()
            chain += norm
            for (m in LOW_DEMAND_ORDER) {
                if (m !in chain) chain += m
            }
            return chain
        }

        private fun sha256(s: String): String =
            MessageDigest.getInstance("SHA-256").digest(s.toByteArray())
                .joinToString("") { "%02x".format(it) }
    }
}
