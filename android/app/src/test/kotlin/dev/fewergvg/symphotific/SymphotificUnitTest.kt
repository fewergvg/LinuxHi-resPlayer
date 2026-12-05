package dev.fewergvg.symphotific

import dev.fewergvg.symphotific.cloud.AppUpdateChecker
import dev.fewergvg.symphotific.cloud.GoogleDriveSyncClient
import dev.fewergvg.symphotific.cloud.SpotifyCanvasClient
import dev.fewergvg.symphotific.data.AppIconManager
import dev.fewergvg.symphotific.data.SettingsStore
import dev.fewergvg.symphotific.data.SymphotificDatabase
import dev.fewergvg.symphotific.lyrics.GeminiLyricsClient
import dev.fewergvg.symphotific.lyrics.LyricsRepository
import dev.fewergvg.symphotific.model.HomeLayoutConfig
import dev.fewergvg.symphotific.model.HomeSectionConfig
import dev.fewergvg.symphotific.model.ListeningLogEntry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SymphotificUnitTest {
    @Test
    fun parses_standard_lrc_timestamps() {
        val raw = """
            [00:12.34]First lyric line
            [00:18.50]Second lyric line
            [01:02.125]Third lyric line
        """.trimIndent()
        val data = LyricsRepository.parseLrc("/music/test.flac", raw, "Test")
        assertTrue(data.synced)
        assertEquals(3, data.lines.size)
        assertEquals(12_340L, data.lines[0].startMs)
        assertEquals(18_500L, data.lines[0].endMs)
        assertEquals("First lyric line", data.lines[0].text)
        assertEquals(62_125L, data.lines[2].startMs)
    }

    @Test
    fun deduplicates_cross_device_listening_log_entries() {
        val linuxEntry = ListeningLogEntry(
            id = 1L,
            trackPath = "/home/fewergvg/Music/Modal Soul/01.flac",
            title = "Feather",
            artist = "Nujabes",
            album = "Modal Soul",
            durationMs = 175_000L,
            sampleRate = 96_000,
            bitDepth = 24,
            format = "FLAC",
            playedAt = 1_700_005_000L,
        )
        val incomingFromAndroid = listOf(
            // Same play recorded on Linux/other path & lowercase casing
            linuxEntry.copy(
                id = 99L,
                trackPath = "/storage/emulated/0/Music/01.flac",
                title = " feather ",
                artist = "NUJABES",
            ),
            // New play from Android
            linuxEntry.copy(
                id = 100L,
                trackPath = "gdrive://abc/02 Luv(sic).flac",
                title = "Luv(sic)",
                playedAt = 1_700_006_000L,
            ),
        )
        val (added, skipped) = SymphotificDatabase.deduplicateCrossDevice(
            existing = listOf(linuxEntry),
            incoming = incomingFromAndroid,
        )
        assertEquals(1, added.size)
        assertEquals(1, skipped)
        assertEquals("Luv(sic)", added[0].title)
    }

    @Test
    fun exports_symphotific_csv_json_markdown_and_m3u8() {
        val sample = listOf(
            ListeningLogEntry(
                id = 1L,
                trackPath = "/music/song.flac",
                title = "Song, \"One\"",
                artist = "Artist A",
                album = "Album X",
                durationMs = 210_000L,
                sampleRate = 96_000,
                bitDepth = 24,
                format = "FLAC",
                audioDevice = "USB DAC",
                bitPerfect = true,
                playedAt = 1_700_000_000L,
            )
        )
        val csv = SymphotificDatabase.exportListeningLog(sample, "csv")
        assertTrue(csv.contains("\"Song, \"\"One\"\"\""))

        val json = SymphotificDatabase.exportListeningLog(sample, "json")
        assertTrue(json.contains("\"app\": \"Symphotific\""))
        assertTrue(json.contains("\"developer\": \"fewergvg\""))
        val reparsed = SymphotificDatabase.parseListeningLogJson(json)
        assertEquals(1, reparsed.size)
        assertEquals("Song, \"One\"", reparsed[0].title)

        val md = SymphotificDatabase.exportListeningLog(sample, "md")
        assertTrue(md.contains("# Symphotific Listening Log"))
        assertTrue(md.contains("96.0kHz/24bit"))

        val m3u = SymphotificDatabase.exportListeningLog(sample, "m3u8")
        assertTrue(m3u.startsWith("#EXTM3U"))
        assertTrue(m3u.contains("/music/song.flac"))
    }

    @Test
    fun parses_gdrive_credentials_json_and_uris() {
        val raw = """
            {"installed":{"client_id":"123-abc.apps.googleusercontent.com","client_secret":"sec-456"}}
        """.trimIndent()
        val creds = GoogleDriveSyncClient.parseCredentialsJson(raw)
        assertEquals("123-abc.apps.googleusercontent.com", creds.clientId)
        assertEquals("sec-456", creds.clientSecret)

        assertTrue(GoogleDriveSyncClient.isSupportedAudioDriveItem("01 Track.flac", "application/octet-stream"))
        assertFalse(GoogleDriveSyncClient.isSupportedAudioDriveItem("notes.txt", "text/plain"))

        val track = SymphotificDatabase.gdriveUriToTrack("gdrive://xyz99/02 Moonlight.flac")
        assertNotNull(track)
        assertEquals("02 Moonlight", track?.title)
        assertEquals("FLAC", track?.format)
        assertTrue(track?.isDriveTrack == true)

        assertTrue(GoogleDriveSyncClient.isCallbackPath("GET /callback?code=4/abc&state=123 HTTP/1.1"))
        assertFalse(GoogleDriveSyncClient.isCallbackPath("GET /favicon.ico HTTP/1.1"))
        val (code, state) = GoogleDriveSyncClient.parseCallbackLine("GET /callback?state=xyz&code=4%2Fabc HTTP/1.1")
        assertEquals("4/abc", code)
        assertEquals("xyz", state)
    }

    @Test
    fun builds_gemini_low_demand_fallback_chain() {
        val chain = GeminiLyricsClient.buildFallbackChain("gemini-4-neon")
        assertEquals("gemini-4-neon", chain.first())
        assertTrue(chain.contains("gemini-3.5-flash-lite"))
        assertTrue(chain.contains("gemma-4-26b-a4b-it"))
    }

    @Test
    fun computes_center_square_crop_for_custom_icon() {
        val landscape = AppIconManager.computeCenterSquareCrop(1200, 800)
        assertEquals(listOf(200, 0, 800), landscape.toList())

        val portrait = AppIconManager.computeCenterSquareCrop(600, 1000)
        assertEquals(listOf(0, 200, 600), portrait.toList())
    }

    @Test
    fun compares_semver_and_parses_release_update_info() {
        assertTrue(AppUpdateChecker.isNewerVersion("v0.3.2", "0.3.1"))
        assertFalse(AppUpdateChecker.isNewerVersion("0.3.1", "0.3.1"))
        val json = """
            {
              "tag_name": "v0.4.0",
              "name": "Symphotific v0.4.0",
              "body": "Notes",
              "html_url": "https://github.com/fewergvg/Symphotific/releases/tag/v0.4.0",
              "assets": [
                {"name": "archivetune-linux-0.4.0-1-x86_64.pkg.tar.zst", "browser_download_url": "https://example.com/pkg", "size": 100},
                {"name": "Symphotific-0.4.0-android.apk", "browser_download_url": "https://example.com/app.apk", "size": 200}
              ]
            }
        """.trimIndent()
        val info = AppUpdateChecker.parseReleaseJson(json, "0.3.1")
        assertTrue(info.updateAvailable)
        assertEquals("0.4.0", info.latestVersion)
        assertEquals("Symphotific-0.4.0-android.apk", info.assetName)
        assertEquals("https://example.com/app.apk", info.assetDownloadUrl)
    }

    @Test
    fun parses_spotify_track_and_artist_visual_json() {
        val searchJson = """
            {
              "tracks": {
                "items": [{
                  "id": "track123",
                  "name": "Reflection Eternal",
                  "external_urls": { "spotify": "https://open.spotify.com/track/track123" },
                  "artists": [{ "id": "artist99", "name": "Nujabes" }],
                  "album": { "images": [{ "url": "https://i.scdn.co/image/album" }] }
                }]
              }
            }
        """.trimIndent()
        val parsed = SpotifyCanvasClient.parseSearchTrackJson(searchJson)
        assertNotNull(parsed)
        assertEquals("track123", parsed?.id)
        assertEquals("Nujabes", parsed?.artistName)
        assertEquals("artist99", parsed?.artistId)
        assertEquals("https://i.scdn.co/image/album", parsed?.albumArtUrl)

        val artistJson = """
            {
              "images": [{ "url": "https://i.scdn.co/image/artist" }],
              "genres": ["japanese chillhop", "nu jazz"]
            }
        """.trimIndent()
        val (img, genres) = SpotifyCanvasClient.parseArtistBackdropJson(artistJson)
        assertEquals("https://i.scdn.co/image/artist", img)
        assertEquals(listOf("japanese chillhop", "nu jazz"), genres)

        val feat = SpotifyCanvasClient.parseAudioFeaturesJson("""{"tempo":96.4,"energy":0.68,"valence":0.54}""")
        assertEquals(96.4, feat.tempo ?: 0.0, 0.01)
        assertEquals(0.68, feat.energy ?: 0.0, 0.01)
    }

    @Test
    fun serializes_and_restores_home_layout_sections_and_pinned_playlists() {
        val layout = HomeLayoutConfig(
            sections = listOf(
                HomeSectionConfig("playlists", true),
                HomeSectionConfig("hero", false),
                HomeSectionConfig("quick_picks", true),
            ),
            pinnedPlaylistIds = listOf(7L, 3L),
            customHeading = "My Lossless Sanctuary",
            showHeroStats = false,
        )
        val encoded = SettingsStore.encodeHomeLayout(layout)
        val decoded = SettingsStore.decodeHomeLayout(encoded)
        assertEquals("My Lossless Sanctuary", decoded.customHeading)
        assertFalse(decoded.showHeroStats)
        assertEquals(listOf(7L, 3L), decoded.pinnedPlaylistIds)
        assertEquals("playlists", decoded.sections[0].id)
        assertEquals("hero", decoded.sections[1].id)
        assertFalse(decoded.sections[1].visible)
        assertTrue(decoded.sections.size >= HomeLayoutConfig.DEFAULT_SECTIONS.size)
    }

    @Test
    fun merges_cloud_profile_api_keys_and_layout_on_fresh_device() {
        val local = dev.fewergvg.symphotific.model.AppSettings(
            spotifyClientId = "existing-android-id",
            spotifyClientSecret = "",
            geminiApiKey = "",
        )
        val remoteJson = org.json.JSONObject(
            """
            {
              "updatedAt": 1796463000,
              "settings": {
                "theme": "amoled",
                "autoCheckUpdates": true,
                "gemini": {
                  "enabled": true,
                  "apiKey": "AIzaCloudKey",
                  "model": "gemini-3.5-flash-lite",
                  "targetLanguage": "Japanese",
                  "showRomanization": true,
                  "showTranslation": false,
                  "autoGenerate": true
                },
                "spotifyCanvas": {
                  "enabled": true,
                  "clientId": "",
                  "clientSecret": "sp-secret-cloud",
                  "style": "visualizer",
                  "showVisualizer": true,
                  "preferSpotifyArt": false
                },
                "homeLayout": {
                  "customHeading": "Audiophile Vault",
                  "showHeroStats": false,
                  "sections": [
                    {"id": "playlists", "visible": true},
                    {"id": "hero", "visible": false}
                  ]
                }
              }
            }
            """.trimIndent()
        )
        val (merged, changed) = GoogleDriveSyncClient.mergeRemoteProfileIntoSettings(local, 0L, remoteJson)
        assertTrue(changed)
        assertEquals("AMOLED", merged.theme.name)
        assertEquals("AIzaCloudKey", merged.geminiApiKey)
        assertEquals("Japanese", merged.geminiTargetLanguage)
        assertFalse(merged.showTranslation)
        assertEquals("existing-android-id", merged.spotifyClientId)
        assertEquals("sp-secret-cloud", merged.spotifyClientSecret)
        assertEquals("visualizer", merged.canvasStyle)
        assertFalse(merged.canvasPreferSpotifyArt)
        val decodedHome = SettingsStore.decodeHomeLayout(merged.homeLayoutJson)
        assertEquals("Audiophile Vault", decodedHome.customHeading)
        assertFalse(decodedHome.showHeroStats)
        assertEquals("playlists", decodedHome.sections[0].id)
    }

    @Test
    fun selects_best_lrc_red_hit_and_strips_enhanced_word_tags() {
        val searchJson = """
            {
              "hits": [
                {
                  "isrc": "AUUM71800963",
                  "title": "Be Alright",
                  "artist": "Dean Lewis",
                  "album": "Be Alright (Acoustic) - Single",
                  "duration": 196.373,
                  "byModel": true
                },
                {
                  "isrc": "AUUM71800255",
                  "title": "Be Alright",
                  "artist": "Dean Lewis",
                  "album": "A Place We Knew",
                  "duration": 196.373
                },
                {
                  "isrc": "AUUM71800964",
                  "title": "Be Alright (Acoustic)",
                  "artist": "Dean Lewis",
                  "album": "Be Alright (Acoustic) - Single",
                  "duration": 197.972
                }
              ]
            }
        """.trimIndent()
        val picked = LyricsRepository.selectBestLrcRedHit(
            rawJson = searchJson,
            title = "Be Alright",
            artist = "Dean Lewis",
            album = "A Place We Knew",
            durationMs = 196_373L,
        )
        assertEquals("AUUM71800255", picked)

        val lrc = "[00:04.07]<00:04.07>I look <00:04.33>up <00:04.52>from the <00:04.80>ground <00:05.16>"
        val parsed = LyricsRepository.parseLrc("/music/be_alright.flac", lrc, "lrc.red")
        assertTrue(parsed.synced)
        assertEquals("lrc.red", parsed.source)
        assertEquals(1, parsed.lines.size)
        assertEquals("I look up from the ground", parsed.lines[0].text)
    }

    @Test
    fun selects_upcoming_drive_preload_indices_and_merges_preload_setting() {
        val d1 = dev.fewergvg.symphotific.model.Track(path = "gdrive://id1/01.flac", title = "01", artist = "A", album = "Al")
        val loc = dev.fewergvg.symphotific.model.Track(path = "/storage/emulated/0/Music/02.flac", title = "02", artist = "A", album = "Al")
        val d3 = dev.fewergvg.symphotific.model.Track(path = "gdrive://id3/03.flac", title = "03", artist = "A", album = "Al")
        val d4 = dev.fewergvg.symphotific.model.Track(path = "gdrive://id4/04.flac", title = "04", artist = "A", album = "Al")
        val queue = listOf(d1, loc, d3, d4)

        // Sequential preload=3 skips already-cached/local slot 1 and selects Drive indices 2 and 3
        assertEquals(
            listOf(2, 3),
            dev.fewergvg.symphotific.audio.PlayerController.selectUpcomingDriveIndices(
                queue = queue,
                currentIndex = 0,
                preloadCount = 3,
                shuffle = false,
                repeatMode = androidx.media3.common.Player.REPEAT_MODE_OFF,
            )
        )
        // REPEAT_MODE_ALL wraps around from index 3 back to index 0
        assertEquals(
            listOf(0),
            dev.fewergvg.symphotific.audio.PlayerController.selectUpcomingDriveIndices(
                queue = queue,
                currentIndex = 3,
                preloadCount = 2,
                shuffle = false,
                repeatMode = androidx.media3.common.Player.REPEAT_MODE_ALL,
            )
        )
        // Disabled on preloadCount=0, shuffle=true, or REPEAT_MODE_ONE
        assertTrue(
            dev.fewergvg.symphotific.audio.PlayerController.selectUpcomingDriveIndices(
                queue = queue,
                currentIndex = 0,
                preloadCount = 0,
                shuffle = false,
                repeatMode = androidx.media3.common.Player.REPEAT_MODE_OFF,
            ).isEmpty()
        )
        assertTrue(
            dev.fewergvg.symphotific.audio.PlayerController.selectUpcomingDriveIndices(
                queue = queue,
                currentIndex = 0,
                preloadCount = 3,
                shuffle = true,
                repeatMode = androidx.media3.common.Player.REPEAT_MODE_OFF,
            ).isEmpty()
        )
        assertTrue(
            dev.fewergvg.symphotific.audio.PlayerController.selectUpcomingDriveIndices(
                queue = queue,
                currentIndex = 0,
                preloadCount = 3,
                shuffle = false,
                repeatMode = androidx.media3.common.Player.REPEAT_MODE_ONE,
            ).isEmpty()
        )

        val remoteJson = org.json.JSONObject("""{"updatedAt": 1796500000, "settings": {"gdrivePreloadCount": 14}}""")
        val (merged, changed) = GoogleDriveSyncClient.mergeRemoteProfileIntoSettings(
            dev.fewergvg.symphotific.model.AppSettings(),
            0L,
            remoteJson,
        )
        assertTrue(changed)
        assertEquals(10, merged.gdrivePreloadCount)
    }
}
