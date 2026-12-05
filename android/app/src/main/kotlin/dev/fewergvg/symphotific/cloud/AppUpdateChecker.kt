package dev.fewergvg.symphotific.cloud

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.TimeUnit

data class UpdateInfo(
    val currentVersion: String,
    val latestVersion: String,
    val updateAvailable: Boolean,
    val releaseName: String,
    val releaseNotes: String,
    val releaseUrl: String,
    val assetName: String? = null,
    val assetDownloadUrl: String? = null,
    val assetSize: Long = 0L,
)

data class UpdateDownloadProgress(
    val fileName: String,
    val downloadedBytes: Long,
    val totalBytes: Long,
)

object AppUpdateChecker {
    private const val RELEASES_LATEST_URL =
        "https://api.github.com/repos/fewergvg/Symphotific/releases/latest"
    private const val TAGS_URL =
        "https://api.github.com/repos/fewergvg/Symphotific/tags?per_page=5"
    private const val RELEASES_HTML_URL =
        "https://github.com/fewergvg/Symphotific/releases"

    private val http = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(180, TimeUnit.SECONDS)
        .build()

    fun parseSemver(raw: String): Triple<Int, Int, Int> {
        val cleaned = raw.trim().trimStart('v', 'V').substringBefore('-').substringBefore('+')
        val parts = cleaned.split('.')
        val major = parts.getOrNull(0)?.toIntOrNull() ?: 0
        val minor = parts.getOrNull(1)?.toIntOrNull() ?: 0
        val patch = parts.getOrNull(2)?.toIntOrNull() ?: 0
        return Triple(major, minor, patch)
    }

    fun isNewerVersion(latest: String, current: String): Boolean {
        val a = parseSemver(latest)
        val b = parseSemver(current)
        if (a.first != b.first) return a.first > b.first
        if (a.second != b.second) return a.second > b.second
        return a.third > b.third
    }

    fun parseReleaseJson(raw: String, currentVersion: String): UpdateInfo {
        val obj = JSONObject(raw)
        val tag = obj.optString("tag_name", currentVersion)
        val latest = tag.trim().trimStart('v', 'V').ifBlank { currentVersion }
        val name = obj.optString("name").takeIf { it.isNotBlank() } ?: tag
        val notes = obj.optString("body", "")
        val htmlUrl = obj.optString("html_url").takeIf { it.isNotBlank() } ?: RELEASES_HTML_URL

        var assetName: String? = null
        var assetUrl: String? = null
        var assetSize = 0L
        val assets = obj.optJSONArray("assets")
        if (assets != null && assets.length() > 0) {
            var chosen: JSONObject? = null
            for (i in 0 until assets.length()) {
                val a = assets.optJSONObject(i) ?: continue
                if (a.optString("name").endsWith(".apk", ignoreCase = true)) {
                    chosen = a
                    break
                }
            }
            if (chosen == null) chosen = assets.optJSONObject(0)
            if (chosen != null) {
                assetName = chosen.optString("name").takeIf { it.isNotBlank() }
                assetUrl = chosen.optString("browser_download_url").takeIf { it.isNotBlank() }
                assetSize = chosen.optLong("size", 0L)
            }
        }

        return UpdateInfo(
            currentVersion = currentVersion,
            latestVersion = latest,
            updateAvailable = isNewerVersion(latest, currentVersion),
            releaseName = name,
            releaseNotes = notes,
            releaseUrl = htmlUrl,
            assetName = assetName,
            assetDownloadUrl = assetUrl,
            assetSize = assetSize,
        )
    }

    suspend fun checkForUpdates(currentVersion: String): UpdateInfo = withContext(Dispatchers.IO) {
        val req = Request.Builder()
            .url(RELEASES_LATEST_URL)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Symphotific-Android/$currentVersion")
            .build()

        http.newCall(req).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (resp.code == 404) {
                return@withContext checkTagsFallback(currentVersion)
            }
            if (!resp.isSuccessful) {
                error("GitHub update check HTTP ${resp.code}")
            }
            return@withContext parseReleaseJson(body, currentVersion)
        }
    }

    private fun checkTagsFallback(currentVersion: String): UpdateInfo {
        val req = Request.Builder()
            .url(TAGS_URL)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Symphotific-Android/$currentVersion")
            .build()
        http.newCall(req).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (resp.isSuccessful) {
                val arr = JSONArray(body)
                if (arr.length() > 0) {
                    val tag = arr.getJSONObject(0).optString("name", currentVersion)
                    val latest = tag.trim().trimStart('v', 'V').ifBlank { currentVersion }
                    return UpdateInfo(
                        currentVersion = currentVersion,
                        latestVersion = latest,
                        updateAvailable = isNewerVersion(latest, currentVersion),
                        releaseName = "Symphotific $tag",
                        releaseNotes = "",
                        releaseUrl = "https://github.com/fewergvg/Symphotific/releases/tag/$tag",
                    )
                }
            }
        }
        return UpdateInfo(
            currentVersion = currentVersion,
            latestVersion = currentVersion,
            updateAvailable = false,
            releaseName = "v$currentVersion",
            releaseNotes = "",
            releaseUrl = RELEASES_HTML_URL,
        )
    }

    suspend fun downloadApkAndLaunchInstaller(
        context: Context,
        downloadUrl: String,
        fileName: String,
        currentVersion: String,
        onProgress: (UpdateDownloadProgress) -> Unit,
    ) = withContext(Dispatchers.IO) {
        val updatesDir = File(context.cacheDir, "updates").apply { mkdirs() }
        val target = File(updatesDir, fileName)
        val part = File(updatesDir, "$fileName.part")

        val req = Request.Builder()
            .url(downloadUrl)
            .header("User-Agent", "Symphotific-Android/$currentVersion")
            .build()

        http.newCall(req).execute().use { resp ->
            val body = resp.body ?: error("Empty APK download response")
            if (!resp.isSuccessful) error("APK download failed (HTTP ${resp.code})")
            val total = body.contentLength().coerceAtLeast(0L)
            var downloaded = 0L
            var lastNotify = 0L

            onProgress(UpdateDownloadProgress(fileName, 0L, total))
            body.byteStream().use { input ->
                FileOutputStream(part).use { out ->
                    val buf = ByteArray(32 * 1024)
                    while (true) {
                        val r = input.read(buf)
                        if (r < 0) break
                        out.write(buf, 0, r)
                        downloaded += r
                        val now = System.currentTimeMillis()
                        if (now - lastNotify >= 120L) {
                            onProgress(UpdateDownloadProgress(fileName, downloaded, total))
                            lastNotify = now
                        }
                    }
                }
            }
            onProgress(UpdateDownloadProgress(fileName, downloaded, maxOf(total, downloaded)))
        }

        if (target.exists()) target.delete()
        check(part.renameTo(target)) { "Failed finalizing downloaded APK" }

        val contentUri = FileProvider.getUriForFile(
            context,
            "${context.packageName}.fileprovider",
            target,
        )
        val installIntent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(contentUri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(installIntent)
    }

    fun openReleasePage(context: Context, url: String) {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
    }
}
