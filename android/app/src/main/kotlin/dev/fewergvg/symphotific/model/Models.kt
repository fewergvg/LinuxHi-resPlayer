package dev.fewergvg.symphotific.model

data class Track(
    val id: Long = 0L,
    val path: String,
    val title: String,
    val artist: String,
    val album: String,
    val albumArtist: String = artist,
    val durationMs: Long = 0L,
    val sampleRate: Int? = null,
    val bitDepth: Int? = null,
    val format: String = "FLAC",
    val fileSize: Long = 0L,
    val coverUri: String? = null,
    val isFavorite: Boolean = false,
) {
    val isDriveTrack: Boolean get() = path.startsWith("gdrive://")

    val isLossless: Boolean
        get() = format.uppercase() in setOf(
            "FLAC", "WAV", "AIFF", "AIF", "ALAC", "WV", "APE", "DSF", "DFF"
        )

    val isHiRes: Boolean
        get() = isLossless && ((sampleRate ?: 0) > 48_000 || (bitDepth ?: 0) >= 24)

    fun specLabel(): String {
        val parts = mutableListOf(format.ifBlank { "AUDIO" })
        if (bitDepth != null && bitDepth > 0) parts += "${bitDepth}-bit"
        if (sampleRate != null && sampleRate > 0) {
            val khz = sampleRate / 1000.0
            val khzText = if (sampleRate % 1000 == 0) "${sampleRate / 1000} kHz" else "%.1f kHz".format(khz)
            parts += khzText
        }
        return parts.joinToString(" • ")
    }
}

data class Playlist(
    val id: Long,
    val name: String,
    val description: String,
    val createdAt: Long,
    val trackPaths: List<String>,
    val coverPath: String? = null,
) {
    val trackCount: Int get() = trackPaths.size
}

data class ListeningLogEntry(
    val id: Long = 0L,
    val trackPath: String,
    val title: String,
    val artist: String,
    val album: String,
    val albumArtist: String = artist,
    val durationMs: Long = 0L,
    val sampleRate: Int? = null,
    val bitDepth: Int? = null,
    val format: String = "",
    val coverPath: String? = null,
    val audioDevice: String? = null,
    val bitPerfect: Boolean = false,
    val playedAt: Long = 0L,
)

data class LyricLine(
    val startMs: Long,
    val endMs: Long,
    val text: String,
    val romanization: String? = null,
    val translation: String? = null,
)

data class LyricsData(
    val trackPath: String,
    val synced: Boolean,
    val source: String,
    val lines: List<LyricLine>,
    val plainText: String = "",
)

data class DriveItem(
    val id: String,
    val name: String,
    val mimeType: String,
    val isFolder: Boolean,
    val size: Long,
    val modifiedTime: String? = null,
    val cached: Boolean = false,
    val cachedPath: String? = null,
) {
    fun canonicalUri(): String = "gdrive://$id/$name"

    fun extensionLabel(): String {
        val dot = name.lastIndexOf('.')
        return if (dot > 0 && dot < name.length - 1) {
            name.substring(dot + 1).uppercase()
        } else {
            "AUDIO"
        }
    }
}

data class DriveStatus(
    val connected: Boolean = false,
    val hasOauthClient: Boolean = false,
    val userEmail: String? = null,
    val userName: String? = null,
    val lastSyncedAt: Long? = null,
    val lastSyncedCount: Int? = null,
    val cacheBytes: Long = 0L,
    val cachedFiles: Int = 0,
)

data class DriveSyncResult(
    val pulled: Int,
    val pushed: Int,
    val total: Int,
    val syncedAt: Long,
    val fileName: String,
)

data class DownloadProgress(
    val fileId: String,
    val name: String,
    val downloadedBytes: Long,
    val totalBytes: Long,
)

data class UsbAudioStatus(
    val usbConnected: Boolean = false,
    val deviceName: String = "Phone / Bluetooth Output",
    val bitPerfectSupported: Boolean = false,
    val bitPerfectActive: Boolean = false,
    val activeSampleRate: Int? = null,
    val detail: String = "Android Media3 AudioTrack",
)

enum class ThemeMode(val label: String) {
    DARK("Dark"),
    AMOLED("AMOLED"),
    LIGHT("Light"),
}

data class HomeSectionConfig(
    val id: String,
    val visible: Boolean = true,
)

data class HomeLayoutConfig(
    val sections: List<HomeSectionConfig> = DEFAULT_SECTIONS,
    val pinnedPlaylistIds: List<Long> = emptyList(),
    val customHeading: String = "",
    val showHeroStats: Boolean = true,
) {
    companion object {
        val DEFAULT_SECTIONS = listOf(
            HomeSectionConfig("hero", true),
            HomeSectionConfig("playlists", true),
            HomeSectionConfig("quick_picks", true),
            HomeSectionConfig("recently_played", true),
            HomeSectionConfig("favorites", true),
            HomeSectionConfig("hires_tracks", true),
        )
    }
}

data class SpotifyTrackVisual(
    val matched: Boolean = false,
    val spotifyTrackId: String? = null,
    val spotifyUrl: String? = null,
    val trackName: String? = null,
    val artistName: String? = null,
    val albumArtUrl: String? = null,
    val artistImageUrl: String? = null,
    val cachedArtworkPath: String? = null,
    val genres: List<String> = emptyList(),
    val tempo: Double? = null,
    val energy: Double? = null,
    val valence: Double? = null,
    val customCanvasPath: String? = null,
)

data class AppSettings(
    val theme: ThemeMode = ThemeMode.DARK,
    val usbBitPerfect: Boolean = true,
    val geminiEnabled: Boolean = true,
    val geminiApiKey: String = "",
    val geminiModel: String = "gemini-3.5-flash-lite",
    val geminiTargetLanguage: String = "English",
    val showRomanization: Boolean = true,
    val showTranslation: Boolean = true,
    val autoGenerateAiLyrics: Boolean = true,
    val gdriveClientId: String = "",
    val gdriveClientSecret: String = "",
    val gdriveAutoSyncLog: Boolean = true,
    val gdriveMaxCacheMb: Long = 2048L,
    val gdrivePreloadCount: Int = 1,
    val customIconPath: String? = null,
    val autoCheckUpdates: Boolean = true,
    val homeLayoutJson: String = "",
    val spotifyClientId: String = "",
    val spotifyClientSecret: String = "",
    val canvasEnabled: Boolean = true,
    val canvasStyle: String = "aurora",
    val canvasShowVisualizer: Boolean = true,
    val canvasPreferSpotifyArt: Boolean = true,
)

val GEMINI_MODELS = listOf(
    "gemini-3.5-flash-lite" to "gemini-3.5-flash-lite (Lowest Demand / Fastest)",
    "gemini-3.1-flash-lite" to "gemini-3.1-flash-lite (Ultra-Fast Lite)",
    "gemma-4-26b-a4b-it" to "gemma-4-26b-a4b-it (Gemma 4 MoE — Low Demand)",
    "gemma-4-31b-it" to "gemma-4-31b-it (Gemma 4 Dense 31B — Low Demand)",
    "gemini-3.6-flash" to "gemini-3.6-flash (Stable Flash 3.6)",
    "gemini-3.7-flash" to "gemini-3.7-flash (Stable Flash 3.7)",
    "gemini-3.8-flash" to "gemini-3.8-flash (Flash 3.8)",
    "gemini-4-hydrogen" to "gemini-4-hydrogen (Gemini 4 Balanced)",
    "gemini-4-argon" to "gemini-4-argon (Gemini 4 Argon)",
    "gemini-4-neon" to "gemini-4-neon (Gemini 4 Highest Quality)",
)

val TRANSLATION_LANGUAGES = listOf(
    "English",
    "Thai",
    "Japanese",
    "Korean",
    "Chinese (Simplified)",
    "Chinese (Traditional)",
    "Spanish",
    "French",
    "German",
    "Vietnamese",
    "Indonesian",
    "Russian",
    "Portuguese",
)
