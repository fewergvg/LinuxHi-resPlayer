package dev.fewergvg.symphotific.data

import android.content.Context
import android.content.SharedPreferences
import dev.fewergvg.symphotific.model.AppSettings
import dev.fewergvg.symphotific.model.HomeLayoutConfig
import dev.fewergvg.symphotific.model.HomeSectionConfig
import dev.fewergvg.symphotific.model.ThemeMode
import org.json.JSONArray
import org.json.JSONObject

data class StoredGoogleTokens(
    val clientId: String,
    val clientSecret: String,
    val accessToken: String?,
    val refreshToken: String?,
    val tokenExpiresAt: Long?,
    val userEmail: String?,
    val userName: String?,
    val backupFolderId: String?,
    val backupFileId: String?,
    val profileFileId: String? = null,
    val profileUpdatedAt: Long = 0L,
    val lastSyncedAt: Long?,
    val lastSyncedCount: Int?,
)

class SettingsStore(context: Context) {
    private val prefs: SharedPreferences =
        context.getSharedPreferences("symphotific_prefs", Context.MODE_PRIVATE)

    fun loadSettings(): AppSettings {
        val themeName = prefs.getString("theme", ThemeMode.DARK.name) ?: ThemeMode.DARK.name
        val theme = runCatching { ThemeMode.valueOf(themeName) }.getOrDefault(ThemeMode.DARK)
        return AppSettings(
            theme = theme,
            usbBitPerfect = prefs.getBoolean("usb_bit_perfect", true),
            geminiEnabled = prefs.getBoolean("gemini_enabled", true),
            geminiApiKey = prefs.getString("gemini_api_key", "") ?: "",
            geminiModel = prefs.getString("gemini_model", "gemini-3.5-flash-lite") ?: "gemini-3.5-flash-lite",
            geminiTargetLanguage = prefs.getString("gemini_target_lang", "English") ?: "English",
            showRomanization = prefs.getBoolean("show_romanization", true),
            showTranslation = prefs.getBoolean("show_translation", true),
            autoGenerateAiLyrics = prefs.getBoolean("auto_gen_ai_lyrics", true),
            gdriveClientId = prefs.getString("gdrive_client_id", "") ?: "",
            gdriveClientSecret = prefs.getString("gdrive_client_secret", "") ?: "",
            gdriveAutoSyncLog = prefs.getBoolean("gdrive_auto_sync_log", true),
            gdriveMaxCacheMb = prefs.getLong("gdrive_max_cache_mb", 2048L),
            gdrivePreloadCount = prefs.getInt("gdrive_preload_count", 1).coerceIn(0, 10),
            customIconPath = prefs.getString("custom_icon_path", null),
            autoCheckUpdates = prefs.getBoolean("auto_check_updates", true),
            homeLayoutJson = prefs.getString("home_layout_json", "") ?: "",
            spotifyClientId = prefs.getString("spotify_client_id", "") ?: "",
            spotifyClientSecret = prefs.getString("spotify_client_secret", "") ?: "",
            canvasEnabled = prefs.getBoolean("canvas_enabled", true),
            canvasStyle = prefs.getString("canvas_style", "aurora") ?: "aurora",
            canvasShowVisualizer = prefs.getBoolean("canvas_show_visualizer", true),
            canvasPreferSpotifyArt = prefs.getBoolean("canvas_prefer_spotify_art", true),
        )
    }

    fun saveSettings(s: AppSettings) {
        prefs.edit()
            .putString("theme", s.theme.name)
            .putBoolean("usb_bit_perfect", s.usbBitPerfect)
            .putBoolean("gemini_enabled", s.geminiEnabled)
            .putString("gemini_api_key", s.geminiApiKey)
            .putString("gemini_model", s.geminiModel)
            .putString("gemini_target_lang", s.geminiTargetLanguage)
            .putBoolean("show_romanization", s.showRomanization)
            .putBoolean("show_translation", s.showTranslation)
            .putBoolean("auto_gen_ai_lyrics", s.autoGenerateAiLyrics)
            .putString("gdrive_client_id", s.gdriveClientId)
            .putString("gdrive_client_secret", s.gdriveClientSecret)
            .putBoolean("gdrive_auto_sync_log", s.gdriveAutoSyncLog)
            .putLong("gdrive_max_cache_mb", s.gdriveMaxCacheMb)
            .putInt("gdrive_preload_count", s.gdrivePreloadCount.coerceIn(0, 10))
            .putBoolean("auto_check_updates", s.autoCheckUpdates)
            .putString("home_layout_json", s.homeLayoutJson)
            .putString("spotify_client_id", s.spotifyClientId)
            .putString("spotify_client_secret", s.spotifyClientSecret)
            .putBoolean("canvas_enabled", s.canvasEnabled)
            .putString("canvas_style", s.canvasStyle)
            .putBoolean("canvas_show_visualizer", s.canvasShowVisualizer)
            .putBoolean("canvas_prefer_spotify_art", s.canvasPreferSpotifyArt)
            .apply {
                if (s.customIconPath == null) remove("custom_icon_path")
                else putString("custom_icon_path", s.customIconPath)
            }
            .apply()
    }

    fun loadGoogleTokens(): StoredGoogleTokens {
        return StoredGoogleTokens(
            clientId = prefs.getString("gdrive_client_id", "") ?: "",
            clientSecret = prefs.getString("gdrive_client_secret", "") ?: "",
            accessToken = prefs.getString("gdrive_access_token", null),
            refreshToken = prefs.getString("gdrive_refresh_token", null),
            tokenExpiresAt = if (prefs.contains("gdrive_token_expires_at")) {
                prefs.getLong("gdrive_token_expires_at", 0L)
            } else null,
            userEmail = prefs.getString("gdrive_user_email", null),
            userName = prefs.getString("gdrive_user_name", null),
            backupFolderId = prefs.getString("gdrive_backup_folder_id", null),
            backupFileId = prefs.getString("gdrive_backup_file_id", null),
            profileFileId = prefs.getString("gdrive_profile_file_id", null),
            profileUpdatedAt = prefs.getLong("gdrive_profile_updated_at", 0L),
            lastSyncedAt = if (prefs.contains("gdrive_last_synced_at")) {
                prefs.getLong("gdrive_last_synced_at", 0L)
            } else null,
            lastSyncedCount = if (prefs.contains("gdrive_last_synced_count")) {
                prefs.getInt("gdrive_last_synced_count", 0)
            } else null,
        )
    }

    fun touchProfileUpdatedAt(): Long {
        val now = System.currentTimeMillis() / 1000L
        prefs.edit().putLong("gdrive_profile_updated_at", now).apply()
        return now
    }

    fun saveGoogleTokens(tokens: StoredGoogleTokens) {
        prefs.edit().apply {
            putString("gdrive_client_id", tokens.clientId)
            putString("gdrive_client_secret", tokens.clientSecret)
            putNullableString("gdrive_access_token", tokens.accessToken)
            putNullableString("gdrive_refresh_token", tokens.refreshToken)
            if (tokens.tokenExpiresAt != null) putLong("gdrive_token_expires_at", tokens.tokenExpiresAt)
            else remove("gdrive_token_expires_at")
            putNullableString("gdrive_user_email", tokens.userEmail)
            putNullableString("gdrive_user_name", tokens.userName)
            putNullableString("gdrive_backup_folder_id", tokens.backupFolderId)
            putNullableString("gdrive_backup_file_id", tokens.backupFileId)
            putNullableString("gdrive_profile_file_id", tokens.profileFileId)
            putLong("gdrive_profile_updated_at", tokens.profileUpdatedAt)
            if (tokens.lastSyncedAt != null) putLong("gdrive_last_synced_at", tokens.lastSyncedAt)
            else remove("gdrive_last_synced_at")
            if (tokens.lastSyncedCount != null) putInt("gdrive_last_synced_count", tokens.lastSyncedCount)
            else remove("gdrive_last_synced_count")
        }.apply()
    }

    fun clearGoogleAuthOnly() {
        prefs.edit()
            .remove("gdrive_access_token")
            .remove("gdrive_refresh_token")
            .remove("gdrive_token_expires_at")
            .remove("gdrive_user_email")
            .remove("gdrive_user_name")
            .apply()
    }

    private fun SharedPreferences.Editor.putNullableString(key: String, value: String?) {
        if (value == null) remove(key) else putString(key, value)
    }

    companion object {
        fun encodeHomeLayout(cfg: HomeLayoutConfig): String {
            val sectionsArr = JSONArray()
            for (sec in cfg.sections) {
                sectionsArr.put(
                    JSONObject().apply {
                        put("id", sec.id)
                        put("visible", sec.visible)
                    }
                )
            }
            val pinnedArr = JSONArray()
            for (id in cfg.pinnedPlaylistIds) pinnedArr.put(id)

            return JSONObject().apply {
                put("sections", sectionsArr)
                put("pinnedPlaylistIds", pinnedArr)
                put("customHeading", cfg.customHeading)
                put("showHeroStats", cfg.showHeroStats)
            }.toString()
        }

        fun decodeHomeLayout(raw: String?): HomeLayoutConfig {
            if (raw.isNullOrBlank()) return HomeLayoutConfig()
            return runCatching {
                val obj = JSONObject(raw)
                val secArr = obj.optJSONArray("sections")
                val parsedSections = ArrayList<HomeSectionConfig>()
                val seen = HashSet<String>()
                if (secArr != null) {
                    for (i in 0 until secArr.length()) {
                        val item = secArr.optJSONObject(i) ?: continue
                        val id = item.optString("id").trim()
                        if (id.isNotEmpty() && seen.add(id)) {
                            parsedSections += HomeSectionConfig(
                                id = id,
                                visible = item.optBoolean("visible", true),
                            )
                        }
                    }
                }
                for (def in HomeLayoutConfig.DEFAULT_SECTIONS) {
                    if (seen.add(def.id)) parsedSections += def
                }

                val pinnedArr = obj.optJSONArray("pinnedPlaylistIds")
                val pinned = ArrayList<Long>()
                if (pinnedArr != null) {
                    for (i in 0 until pinnedArr.length()) {
                        pinned += pinnedArr.optLong(i)
                    }
                }

                HomeLayoutConfig(
                    sections = if (parsedSections.isEmpty()) HomeLayoutConfig.DEFAULT_SECTIONS else parsedSections,
                    pinnedPlaylistIds = pinned,
                    customHeading = obj.optString("customHeading", ""),
                    showHeroStats = obj.optBoolean("showHeroStats", true),
                )
            }.getOrDefault(HomeLayoutConfig())
        }
    }
}
