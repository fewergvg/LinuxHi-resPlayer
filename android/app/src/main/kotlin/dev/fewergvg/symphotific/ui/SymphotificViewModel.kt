package dev.fewergvg.symphotific.ui

import android.app.Application
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.content.FileProvider
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.fewergvg.symphotific.audio.PlaybackUiState
import dev.fewergvg.symphotific.audio.PlayerController
import dev.fewergvg.symphotific.audio.UsbBitPerfectController
import dev.fewergvg.symphotific.cloud.AppUpdateChecker
import dev.fewergvg.symphotific.cloud.GoogleClientCredentials
import dev.fewergvg.symphotific.cloud.GoogleDriveSyncClient
import dev.fewergvg.symphotific.cloud.OAuthConnectOutcome
import dev.fewergvg.symphotific.cloud.PendingOAuthCode
import dev.fewergvg.symphotific.cloud.SpotifyCanvasClient
import dev.fewergvg.symphotific.cloud.UpdateDownloadProgress
import dev.fewergvg.symphotific.cloud.UpdateInfo
import dev.fewergvg.symphotific.data.AppIconManager
import dev.fewergvg.symphotific.data.LocalMediaScanner
import dev.fewergvg.symphotific.data.SettingsStore
import dev.fewergvg.symphotific.data.SymphotificDatabase
import dev.fewergvg.symphotific.lyrics.GeminiLyricsClient
import dev.fewergvg.symphotific.lyrics.LyricsRepository
import dev.fewergvg.symphotific.model.AppSettings
import dev.fewergvg.symphotific.model.DriveItem
import dev.fewergvg.symphotific.model.DriveStatus
import dev.fewergvg.symphotific.model.HomeLayoutConfig
import dev.fewergvg.symphotific.model.ListeningLogEntry
import dev.fewergvg.symphotific.model.LyricsData
import dev.fewergvg.symphotific.model.Playlist
import dev.fewergvg.symphotific.model.SpotifyTrackVisual
import dev.fewergvg.symphotific.model.Track
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

data class FolderCrumb(val id: String, val name: String)

class SymphotificViewModel(application: Application) : AndroidViewModel(application) {
    private val settingsStore = SettingsStore(application)
    private val db = SymphotificDatabase(application)
    private val usbController = UsbBitPerfectController(application)
    private val driveClient = GoogleDriveSyncClient(application, settingsStore, db)
    private val lyricsRepo = LyricsRepository(application)
    private val geminiClient = GeminiLyricsClient(application)

    private val _settings = MutableStateFlow(settingsStore.loadSettings())
    val settings: StateFlow<AppSettings> = _settings.asStateFlow()

    private val _tracks = MutableStateFlow<List<Track>>(emptyList())
    val tracks: StateFlow<List<Track>> = _tracks.asStateFlow()

    private val _playlists = MutableStateFlow<List<Playlist>>(emptyList())
    val playlists: StateFlow<List<Playlist>> = _playlists.asStateFlow()

    private val _listeningLog = MutableStateFlow<List<ListeningLogEntry>>(emptyList())
    val listeningLog: StateFlow<List<ListeningLogEntry>> = _listeningLog.asStateFlow()

    private val _driveStatus = MutableStateFlow(driveClient.getStatus())
    val driveStatus: StateFlow<DriveStatus> = _driveStatus.asStateFlow()

    private val _syncingLog = MutableStateFlow(false)
    val syncingLog: StateFlow<Boolean> = _syncingLog.asStateFlow()

    private val _driveBreadcrumbs = MutableStateFlow(listOf(FolderCrumb("root", "My Drive")))
    val driveBreadcrumbs: StateFlow<List<FolderCrumb>> = _driveBreadcrumbs.asStateFlow()

    private val _driveItems = MutableStateFlow<List<DriveItem>>(emptyList())
    val driveItems: StateFlow<List<DriveItem>> = _driveItems.asStateFlow()

    private val _driveLoading = MutableStateFlow(false)
    val driveLoading: StateFlow<Boolean> = _driveLoading.asStateFlow()

    private val _lyrics = MutableStateFlow<LyricsData?>(null)
    val lyrics: StateFlow<LyricsData?> = _lyrics.asStateFlow()

    private val _lyricsLoading = MutableStateFlow(false)
    val lyricsLoading: StateFlow<Boolean> = _lyricsLoading.asStateFlow()

    private val _aiLyricsLoading = MutableStateFlow(false)
    val aiLyricsLoading: StateFlow<Boolean> = _aiLyricsLoading.asStateFlow()

    private val _toast = MutableStateFlow<String?>(null)
    val toast: StateFlow<String?> = _toast.asStateFlow()

    private val _authBusy = MutableStateFlow(false)
    val authBusy: StateFlow<Boolean> = _authBusy.asStateFlow()

    private val _authError = MutableStateFlow<String?>(null)
    val authError: StateFlow<String?> = _authError.asStateFlow()

    private val _authNotice = MutableStateFlow<String?>(null)
    val authNotice: StateFlow<String?> = _authNotice.asStateFlow()

    private val _updateInfo = MutableStateFlow<UpdateInfo?>(null)
    val updateInfo: StateFlow<UpdateInfo?> = _updateInfo.asStateFlow()

    private val _checkingUpdates = MutableStateFlow(false)
    val checkingUpdates: StateFlow<Boolean> = _checkingUpdates.asStateFlow()

    private val _updatingApp = MutableStateFlow(false)
    val updatingApp: StateFlow<Boolean> = _updatingApp.asStateFlow()

    private val _updateProgress = MutableStateFlow<UpdateDownloadProgress?>(null)
    val updateProgress: StateFlow<UpdateDownloadProgress?> = _updateProgress.asStateFlow()

    private val _homeLayout = MutableStateFlow(SettingsStore.decodeHomeLayout(_settings.value.homeLayoutJson))
    val homeLayout: StateFlow<HomeLayoutConfig> = _homeLayout.asStateFlow()

    private val _currentCanvasVisual = MutableStateFlow<SpotifyTrackVisual?>(null)
    val currentCanvasVisual: StateFlow<SpotifyTrackVisual?> = _currentCanvasVisual.asStateFlow()

    private val _spotifyTesting = MutableStateFlow(false)
    val spotifyTesting: StateFlow<Boolean> = _spotifyTesting.asStateFlow()

    private val _spotifyTestMessage = MutableStateFlow<String?>(null)
    val spotifyTestMessage: StateFlow<String?> = _spotifyTestMessage.asStateFlow()

    private var pendingOAuth: PendingOAuthCode? = null
    private var debouncedSyncJob: Job? = null
    private var debouncedProfileSyncJob: Job? = null
    private var lastLoadedLyricsPath: String? = null
    private var lastAiAnnotatedKey: String? = null
    private var lastCanvasPath: String? = null

    val playerController = PlayerController(
        context = application,
        scope = viewModelScope,
        driveClient = driveClient,
        usbController = usbController,
        usbBitPerfectEnabled = { _settings.value.usbBitPerfect },
        gdrivePreloadCount = { _settings.value.gdrivePreloadCount },
        onDriveCacheUpdated = { _driveStatus.value = driveClient.getStatus() },
        onTrackStartedForLog = { track, usb ->
            viewModelScope.launch(Dispatchers.IO) {
                db.recordPlay(track, usb.deviceName, usb.bitPerfectActive)
                val updated = db.getListeningLog()
                _listeningLog.value = updated
            }
            scheduleAutoSyncLog()
            loadLyricsForTrack(track)
            refreshCanvasForTrack(track)
        },
        onError = { msg -> showToast(msg) },
    )

    val playback: StateFlow<PlaybackUiState> = playerController.state

    init {
        viewModelScope.launch(Dispatchers.IO) {
            _playlists.value = db.getPlaylists()
            _listeningLog.value = db.getListeningLog()
        }
        playerController.refreshUsbStatus()

        // Startup automatic cross-device sync, update check + periodic 5-minute sync loop
        viewModelScope.launch {
            if (_settings.value.autoCheckUpdates) {
                checkForUpdates(silent = true)
            }
            if (_driveStatus.value.connected && _settings.value.gdriveAutoSyncLog) {
                syncListeningLogNow(silent = true)
            }
            if (_driveStatus.value.connected) {
                refreshDriveFolder()
            }
            while (true) {
                delay(5 * 60 * 1000L)
                if (_driveStatus.value.connected && _settings.value.gdriveAutoSyncLog) {
                    syncListeningLogNow(silent = true)
                }
            }
        }
    }

    fun showToast(msg: String) {
        _toast.value = msg
        viewModelScope.launch {
            delay(3200L)
            if (_toast.value == msg) _toast.value = null
        }
    }

    fun scanLocalLibrary() {
        viewModelScope.launch(Dispatchers.IO) {
            val favs = db.getFavoritePaths()
            val scanned = LocalMediaScanner.scanMediaStore(getApplication(), favs)
            _tracks.value = scanned
        }
    }

    fun updateSettings(next: AppSettings) {
        val prev = _settings.value
        _settings.value = next
        settingsStore.saveSettings(next)
        settingsStore.touchProfileUpdatedAt()
        playerController.refreshUsbStatus()
        scheduleAutoProfileSync()
        if (prev.gdrivePreloadCount != next.gdrivePreloadCount) {
            playerController.refreshDrivePreload()
        }
        if (prev.canvasEnabled != next.canvasEnabled ||
            prev.spotifyClientId != next.spotifyClientId ||
            prev.spotifyClientSecret != next.spotifyClientSecret
        ) {
            if (!next.canvasEnabled) {
                _currentCanvasVisual.value = null
            } else {
                playback.value.currentTrack?.let { refreshCanvasForTrack(it) }
            }
        }
    }

    fun currentAppVersion(): String {
        val ctx = getApplication<Application>()
        return runCatching {
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                ctx.packageManager.getPackageInfo(ctx.packageName, PackageManager.PackageInfoFlags.of(0L))
            } else {
                @Suppress("DEPRECATION")
                ctx.packageManager.getPackageInfo(ctx.packageName, 0)
            }
            info.versionName?.takeIf { it.isNotBlank() } ?: "0.4.2"
        }.getOrDefault("0.4.2")
    }

    fun checkForUpdates(silent: Boolean = false) {
        if (_checkingUpdates.value) return
        viewModelScope.launch {
            _checkingUpdates.value = true
            runCatching {
                AppUpdateChecker.checkForUpdates(currentAppVersion())
            }.onSuccess { info ->
                _updateInfo.value = info
                if (!silent) {
                    if (info.updateAvailable) {
                        showToast("Update available: Symphotific v${info.latestVersion}")
                    } else {
                        showToast("Symphotific v${info.currentVersion} is up to date")
                    }
                }
            }.onFailure { e ->
                if (!silent) {
                    showToast("Update check failed: ${e.message ?: e}")
                }
            }
            _checkingUpdates.value = false
        }
    }

    fun installAvailableUpdate() {
        val info = _updateInfo.value ?: return
        if (_updatingApp.value) return
        val url = info.assetDownloadUrl
        val fileName = info.assetName
        if (url.isNullOrBlank() || fileName.isNullOrBlank() || !fileName.endsWith(".apk", ignoreCase = true)) {
            runCatching { AppUpdateChecker.openReleasePage(getApplication(), info.releaseUrl) }
                .onFailure { showToast("Could not open browser: ${it.message}") }
            return
        }
        viewModelScope.launch {
            _updatingApp.value = true
            _updateProgress.value = null
            runCatching {
                AppUpdateChecker.downloadApkAndLaunchInstaller(
                    context = getApplication(),
                    downloadUrl = url,
                    fileName = fileName,
                    currentVersion = currentAppVersion(),
                    onProgress = { prog -> _updateProgress.value = prog },
                )
            }.onFailure { e ->
                showToast("Update failed: ${e.message ?: e}")
            }
            _updatingApp.value = false
            _updateProgress.value = null
        }
    }

    fun setCustomIconFromUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val saved = AppIconManager.saveCustomIconFromUri(getApplication(), uri)
                updateSettings(_settings.value.copy(customIconPath = saved.absolutePath))
                showToast("Custom app icon updated")
            }.onFailure { e ->
                showToast("Failed loading icon: ${e.message ?: e}")
            }
        }
    }

    fun resetCustomIcon() {
        viewModelScope.launch(Dispatchers.IO) {
            AppIconManager.clearCustomIcon(getApplication())
            updateSettings(_settings.value.copy(customIconPath = null))
            showToast("Restored default Symphotific icon")
        }
    }

    fun pinCustomIconToHomeScreen() {
        val path = _settings.value.customIconPath
        if (path.isNullOrBlank()) {
            showToast("Upload a custom icon image first")
            return
        }
        runCatching {
            val ok = AppIconManager.pinHomeScreenShortcut(getApplication(), path)
            showToast(
                if (ok) "Requested custom Symphotific icon on your Home Screen"
                else "Launcher does not support pinned shortcuts"
            )
        }.onFailure { e ->
            showToast("Could not pin icon: ${e.message ?: e}")
        }
    }

    fun toggleFavorite(trackPath: String) {
        viewModelScope.launch(Dispatchers.IO) {
            val nextFav = db.toggleFavorite(trackPath)
            _tracks.value = _tracks.value.map {
                if (it.path == trackPath) it.copy(isFavorite = nextFav) else it
            }
            settingsStore.touchProfileUpdatedAt()
            scheduleAutoProfileSync()
        }
    }

    fun resolveTrackByPath(path: String): Track? {
        return _tracks.value.firstOrNull { it.path == path }
            ?: SymphotificDatabase.gdriveUriToTrack(path)
    }

    // ---------- Playlists ----------

    fun createPlaylist(name: String, description: String = "") {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                db.createPlaylist(name, description)
                _playlists.value = db.getPlaylists()
                settingsStore.touchProfileUpdatedAt()
                scheduleAutoProfileSync()
                showToast("Created playlist \"$name\"")
            }.onFailure { showToast(it.message ?: "Failed creating playlist") }
        }
    }

    fun deletePlaylist(playlistId: Long) {
        viewModelScope.launch(Dispatchers.IO) {
            db.deletePlaylist(playlistId)
            _playlists.value = db.getPlaylists()
            settingsStore.touchProfileUpdatedAt()
            scheduleAutoProfileSync()
            showToast("Playlist deleted")
        }
    }

    fun addTrackToPlaylist(playlistId: Long, path: String) {
        viewModelScope.launch(Dispatchers.IO) {
            db.addTracksToPlaylist(playlistId, listOf(path))
            _playlists.value = db.getPlaylists()
            settingsStore.touchProfileUpdatedAt()
            scheduleAutoProfileSync()
            val name = _playlists.value.firstOrNull { it.id == playlistId }?.name ?: "Playlist"
            showToast("Added track to \"$name\"")
        }
    }

    fun removeTrackFromPlaylist(playlistId: Long, path: String) {
        viewModelScope.launch(Dispatchers.IO) {
            db.removeTrackFromPlaylist(playlistId, path)
            _playlists.value = db.getPlaylists()
            settingsStore.touchProfileUpdatedAt()
            scheduleAutoProfileSync()
        }
    }

    fun renamePlaylist(playlistId: Long, newName: String) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                db.renamePlaylist(playlistId, newName)
                _playlists.value = db.getPlaylists()
                settingsStore.touchProfileUpdatedAt()
                scheduleAutoProfileSync()
                showToast("Renamed playlist to \"${newName.trim()}\"")
            }.onFailure { showToast(it.message ?: "Failed renaming playlist") }
        }
    }

    fun setPlaylistCoverFromUri(playlistId: Long, uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val file = AppIconManager.savePlaylistCoverFromUri(getApplication(), playlistId, uri)
                db.updatePlaylistCover(playlistId, file.absolutePath)
                _playlists.value = db.getPlaylists()
                settingsStore.touchProfileUpdatedAt()
                scheduleAutoProfileSync()
                showToast("Playlist cover updated")
            }.onFailure { e ->
                showToast("Failed setting playlist cover: ${e.message ?: e}")
            }
        }
    }

    fun resetPlaylistCover(playlistId: Long) {
        viewModelScope.launch(Dispatchers.IO) {
            AppIconManager.clearPlaylistCover(getApplication(), playlistId)
            db.updatePlaylistCover(playlistId, null)
            _playlists.value = db.getPlaylists()
            settingsStore.touchProfileUpdatedAt()
            scheduleAutoProfileSync()
            showToast("Playlist cover reset")
        }
    }

    // ---------- Editable Home Layout ----------

    fun updateHomeLayout(next: HomeLayoutConfig) {
        _homeLayout.value = next
        val json = SettingsStore.encodeHomeLayout(next)
        updateSettings(_settings.value.copy(homeLayoutJson = json))
    }

    fun resetHomeLayout() {
        updateHomeLayout(HomeLayoutConfig())
        showToast("Home screen layout reset")
    }

    // ---------- Spotify API & Audio Canvas ----------

    fun testSpotifyConnection() {
        val s = _settings.value
        if (s.spotifyClientId.isBlank() || s.spotifyClientSecret.isBlank()) {
            _spotifyTestMessage.value = "Enter your Spotify Client ID and Client Secret first."
            return
        }
        viewModelScope.launch {
            _spotifyTesting.value = true
            _spotifyTestMessage.value = null
            runCatching {
                SpotifyCanvasClient.testConnection(s.spotifyClientId, s.spotifyClientSecret)
            }.onSuccess { msg ->
                _spotifyTestMessage.value = msg
                playback.value.currentTrack?.let { refreshCanvasForTrack(it) }
            }.onFailure { e ->
                _spotifyTestMessage.value = e.message ?: e.toString()
            }
            _spotifyTesting.value = false
        }
    }

    fun refreshCanvasForTrack(track: Track) {
        lastCanvasPath = track.path
        val s = _settings.value
        if (!s.canvasEnabled) {
            _currentCanvasVisual.value = null
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            val customPath = db.getTrackCanvasPath(track.path)
            val visual = SpotifyCanvasClient.fetchTrackVisual(
                context = getApplication(),
                title = track.title,
                artist = track.artist,
                clientId = s.spotifyClientId,
                clientSecret = s.spotifyClientSecret,
                customCanvasPath = customPath,
            )
            if (lastCanvasPath == track.path) {
                _currentCanvasVisual.value = visual
            }
        }
    }

    fun setCustomTrackCanvasFromUri(trackPath: String, uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val file = AppIconManager.saveTrackCanvasImageFromUri(getApplication(), trackPath, uri)
                db.setTrackCanvas(trackPath, file.absolutePath, "image")
                playback.value.currentTrack?.takeIf { it.path == trackPath }?.let {
                    refreshCanvasForTrack(it)
                }
                showToast("Custom Audio Canvas applied")
            }.onFailure { e ->
                showToast("Failed setting Audio Canvas: ${e.message ?: e}")
            }
        }
    }

    fun clearCustomTrackCanvas(trackPath: String) {
        viewModelScope.launch(Dispatchers.IO) {
            db.clearTrackCanvas(trackPath)
            playback.value.currentTrack?.takeIf { it.path == trackPath }?.let {
                refreshCanvasForTrack(it)
            }
            showToast("Custom Audio Canvas removed")
        }
    }

    fun playPlaylist(pl: Playlist, startIndex: Int = 0) {
        val list = pl.trackPaths.mapNotNull { resolveTrackByPath(it) }
        if (list.isEmpty()) {
            showToast("Playlist is empty")
            return
        }
        playerController.playList(list, startIndex.coerceIn(0, list.lastIndex))
    }

    // ---------- Google Login, Drive & Cross-Device Sync ----------

    fun parseCredentialsJson(raw: String): Result<GoogleClientCredentials> =
        runCatching { GoogleDriveSyncClient.parseCredentialsJson(raw) }

    fun signInWithGoogle(clientId: String, clientSecret: String) {
        if (_authBusy.value) return
        viewModelScope.launch {
            _authBusy.value = true
            _authError.value = null
            _authNotice.value = "Browser opened — approve Google access to finish sign-in..."
            pendingOAuth = null
            runCatching {
                when (val outcome = driveClient.connectOAuth(clientId, clientSecret)) {
                    is OAuthConnectOutcome.Connected -> {
                        val status = outcome.status
                        _driveStatus.value = status
                        _settings.value = settingsStore.loadSettings()
                        _authNotice.value = null
                        showToast("Signed in as ${status.userEmail ?: "Google User"}")
                        refreshDriveFolder()
                        syncListeningLogNow(silent = false)
                        _authBusy.value = false
                    }
                    is OAuthConnectOutcome.DeferredToForeground -> {
                        pendingOAuth = outcome.pending
                        _authNotice.value = "Google authorization received — completing sign-in..."
                    }
                }
            }.onFailure { e ->
                pendingOAuth = null
                _authBusy.value = false
                _authNotice.value = null
                val msg = e.message ?: e.toString()
                _authError.value = msg
                showToast("Google sign-in failed: $msg")
            }
        }
    }

    fun onAppResumed() {
        playerController.refreshUsbStatus()
        val latest = driveClient.getStatus()
        _driveStatus.value = latest
        val pending = pendingOAuth
        if (pending != null) {
            pendingOAuth = null
            viewModelScope.launch {
                _authBusy.value = true
                _authError.value = null
                _authNotice.value = "Completing Google sign-in..."
                runCatching {
                    val status = driveClient.completePendingAuth(pending)
                    _driveStatus.value = status
                    _settings.value = settingsStore.loadSettings()
                    _authNotice.value = null
                    showToast("Signed in as ${status.userEmail ?: "Google User"}")
                    refreshDriveFolder()
                    syncListeningLogNow(silent = false)
                }.onFailure { e ->
                    val msg = e.message ?: e.toString()
                    _authError.value = msg
                    _authNotice.value = null
                    showToast("Google sign-in failed: $msg")
                }
                _authBusy.value = false
            }
        } else if (latest.connected && _driveItems.value.isEmpty() && !_driveLoading.value) {
            refreshDriveFolder()
        }
    }

    fun signOutGoogle() {
        _driveStatus.value = driveClient.disconnect()
        _driveItems.value = emptyList()
        _driveBreadcrumbs.value = listOf(FolderCrumb("root", "My Drive"))
        showToast("Signed out from Google")
    }

    fun clearDriveCache() {
        _driveStatus.value = driveClient.clearCache()
        refreshDriveFolder()
        showToast("Cleared Google Drive audio cache")
    }

    fun refreshDriveFolder(search: String? = null) {
        if (!_driveStatus.value.connected) return
        val folderId = _driveBreadcrumbs.value.lastOrNull()?.id ?: "root"
        viewModelScope.launch {
            _driveLoading.value = true
            runCatching {
                driveClient.listFiles(folderId, search)
            }.onSuccess {
                _driveItems.value = it
                _driveStatus.value = driveClient.getStatus()
            }.onFailure {
                showToast("Drive error: ${it.message ?: it}")
            }
            _driveLoading.value = false
        }
    }

    fun openDriveFolder(folder: DriveItem) {
        _driveBreadcrumbs.value = _driveBreadcrumbs.value + FolderCrumb(folder.id, folder.name)
        refreshDriveFolder()
    }

    fun navigateBreadcrumb(index: Int) {
        val cur = _driveBreadcrumbs.value
        if (index in cur.indices) {
            _driveBreadcrumbs.value = cur.take(index + 1)
            refreshDriveFolder()
        }
    }

    fun driveItemsToTracks(items: List<DriveItem>): List<Track> = items.filter { !it.isFolder }.map { item ->
        Track(
            path = item.cachedPath ?: item.canonicalUri(),
            title = item.name.substringBeforeLast('.', item.name),
            artist = "Google Drive",
            album = "Cloud Library",
            albumArtist = "Google Drive",
            format = item.extensionLabel(),
            fileSize = item.size,
        )
    }

    fun playDriveItems(items: List<DriveItem>, index: Int) {
        val tracks = driveItemsToTracks(items)
        if (index in tracks.indices) {
            playerController.playList(tracks, index)
        }
    }

    fun addDriveItemsToPlaylist(
        items: List<DriveItem>,
        targetPlaylistId: Long? = null,
        newPlaylistName: String? = null,
    ) {
        val uris = items.filter { !it.isFolder }.map { it.canonicalUri() }
        if (uris.isEmpty()) {
            showToast("No supported Google Drive audio tracks to add")
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val (plId, plName) = if (!newPlaylistName.isNullOrBlank()) {
                    val created = db.createPlaylist(newPlaylistName, "Synced from Google Drive")
                    created.id to created.name
                } else {
                    val id = targetPlaylistId ?: error("No target playlist selected")
                    val name = db.getPlaylists().firstOrNull { it.id == id }?.name ?: "Playlist"
                    id to name
                }
                db.addTracksToPlaylist(plId, uris)
                _playlists.value = db.getPlaylists()
                settingsStore.touchProfileUpdatedAt()
                scheduleAutoProfileSync()
                showToast("Added ${uris.size} Drive track${if (uris.size == 1) "" else "s"} to \"$plName\"")
            }.onFailure { showToast("Playlist error: ${it.message}") }
        }
    }

    fun addDriveFolderToPlaylist(
        folderId: String,
        folderName: String,
        targetPlaylistId: Long? = null,
        newPlaylistName: String? = null,
    ) {
        viewModelScope.launch {
            showToast("Scanning Google Drive folder \"$folderName\"...")
            runCatching {
                driveClient.listFolderAudioRecursive(folderId)
            }.onSuccess { found ->
                if (found.isEmpty()) {
                    showToast("No supported audio files found in \"$folderName\"")
                } else {
                    addDriveItemsToPlaylist(found, targetPlaylistId, newPlaylistName)
                }
            }.onFailure {
                showToast("Failed scanning folder: ${it.message ?: it}")
            }
        }
    }

    private fun scheduleAutoSyncLog() {
        if (!_driveStatus.value.connected || !_settings.value.gdriveAutoSyncLog) return
        debouncedSyncJob?.cancel()
        debouncedSyncJob = viewModelScope.launch {
            delay(20_000L)
            syncListeningLogNow(silent = true)
        }
    }

    private fun scheduleAutoProfileSync() {
        if (!_driveStatus.value.connected || !_settings.value.gdriveAutoSyncLog) return
        debouncedProfileSyncJob?.cancel()
        debouncedProfileSyncJob = viewModelScope.launch {
            delay(3_500L)
            runCatching { driveClient.syncCloudProfile() }
        }
    }

    fun syncListeningLogNow(silent: Boolean = false) {
        if (!_driveStatus.value.connected) return
        if (_syncingLog.value) return
        viewModelScope.launch {
            _syncingLog.value = true
            runCatching {
                val profileRes = runCatching { driveClient.syncCloudProfile() }.getOrNull()
                val logRes = driveClient.syncListeningLog()
                profileRes to logRes
            }.onSuccess { (profileRes, logRes) ->
                _driveStatus.value = driveClient.getStatus()
                if (profileRes != null && (profileRes.pulledSettings || profileRes.pulledPlaylists > 0 || profileRes.pulledIcon)) {
                    val refreshed = settingsStore.loadSettings()
                    _settings.value = refreshed
                    _homeLayout.value = SettingsStore.decodeHomeLayout(refreshed.homeLayoutJson)
                    _playlists.value = withContext(Dispatchers.IO) { db.getPlaylists() }
                    val favs = withContext(Dispatchers.IO) { db.getFavoritePaths() }
                    _tracks.value = _tracks.value.map { it.copy(isFavorite = it.path in favs) }
                    playback.value.currentTrack?.let { refreshCanvasForTrack(it) }
                }
                if (logRes.pulled > 0) {
                    _listeningLog.value = withContext(Dispatchers.IO) { db.getListeningLog() }
                }
                if (!silent) {
                    val restoredBits = ArrayList<String>()
                    if (profileRes?.pulledSettings == true) restoredBits += "keys/settings"
                    if ((profileRes?.pulledPlaylists ?: 0) > 0) restoredBits += "${profileRes!!.pulledPlaylists} playlists"
                    if (profileRes?.pulledIcon == true) restoredBits += "app icon"
                    val msg = if (restoredBits.isNotEmpty()) {
                        "Restored ${restoredBits.joinToString(", ")} & synced log (${logRes.total} plays)"
                    } else if (logRes.pulled > 0 || logRes.pushed > 0 || profileRes?.pushed == true) {
                        "Synced profile & log with Google (${logRes.pulled} pulled, ${logRes.pushed} pushed • ${logRes.total} total)"
                    } else {
                        "Cloud profile & log up to date (${logRes.total} plays)"
                    }
                    showToast(msg)
                } else if (logRes.pulled > 0 || profileRes?.pulledSettings == true || (profileRes?.pulledPlaylists ?: 0) > 0) {
                    showToast("Synced keys, playlists & log from Google Drive")
                }
            }.onFailure { e ->
                if (!silent) showToast("Sync failed: ${e.message ?: e}")
            }
            _syncingLog.value = false
        }
    }

    // ---------- Listening Log Actions & Export ----------

    fun playLogEntry(entry: ListeningLogEntry) {
        val resolved = resolveTrackByPath(entry.trackPath) ?: Track(
            path = entry.trackPath,
            title = entry.title,
            artist = entry.artist,
            album = entry.album,
            albumArtist = entry.albumArtist,
            durationMs = entry.durationMs,
            sampleRate = entry.sampleRate,
            bitDepth = entry.bitDepth,
            format = entry.format.ifBlank { "AUDIO" },
            coverUri = entry.coverPath,
        )
        playerController.playList(listOf(resolved), 0)
    }

    fun deleteLogEntry(id: Long) {
        viewModelScope.launch(Dispatchers.IO) {
            db.deleteLogEntry(id)
            _listeningLog.value = db.getListeningLog()
        }
    }

    fun exportLogAndShare(format: String) {
        viewModelScope.launch(Dispatchers.IO) {
            val entries = db.getListeningLog()
            if (entries.isEmpty()) {
                showToast("Listening log is empty")
                return@launch
            }
            runCatching {
                val ext = if (format == "md") "md" else format
                val content = SymphotificDatabase.exportListeningLog(entries, format)
                val exportDir = File(getApplication<Application>().cacheDir, "exports").apply { mkdirs() }
                val stamp = SimpleDateFormat("yyyyMMdd", Locale.US).format(Date())
                val outFile = File(exportDir, "symphotific-listening-log-$stamp.$ext")
                outFile.writeText(content)

                val ctx = getApplication<Application>()
                val uri: Uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.fileprovider", outFile)
                val mime = when (ext) {
                    "csv" -> "text/csv"
                    "json" -> "application/json"
                    "md" -> "text/markdown"
                    else -> "audio/x-mpegurl"
                }
                val share = Intent(Intent.ACTION_SEND).apply {
                    type = mime
                    putExtra(Intent.EXTRA_STREAM, uri)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                val chooser = Intent.createChooser(share, "Export Symphotific Listening Log").apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                ctx.startActivity(chooser)
            }.onFailure { showToast("Export failed: ${it.message}") }
        }
    }

    // ---------- Lyrics + Gemini AI ----------

    private fun loadLyricsForTrack(track: Track) {
        lastLoadedLyricsPath = track.path
        _lyrics.value = null
        viewModelScope.launch {
            _lyricsLoading.value = true
            val loaded = runCatching { lyricsRepo.loadLyrics(track) }.getOrNull()
            if (lastLoadedLyricsPath == track.path) {
                _lyrics.value = loaded
                _lyricsLoading.value = false
                val cfg = _settings.value
                if (loaded != null && loaded.synced && cfg.geminiEnabled && cfg.autoGenerateAiLyrics && cfg.geminiApiKey.isNotBlank()) {
                    val key = "${track.path}::${cfg.geminiTargetLanguage}::${cfg.geminiModel}"
                    if (lastAiAnnotatedKey != key) {
                        lastAiAnnotatedKey = key
                        annotateCurrentLyrics(force = false, silent = true)
                    }
                }
            }
        }
    }

    fun annotateCurrentLyrics(force: Boolean = true, silent: Boolean = false) {
        val track = playback.value.currentTrack ?: return
        val curLyrics = _lyrics.value ?: return
        val cfg = _settings.value
        if (cfg.geminiApiKey.isBlank()) {
            if (!silent) showToast("Set your Gemini API key in Settings first")
            return
        }
        viewModelScope.launch {
            _aiLyricsLoading.value = true
            runCatching {
                geminiClient.annotateLyrics(
                    lyrics = curLyrics,
                    title = track.title,
                    artist = track.artist,
                    apiKey = cfg.geminiApiKey,
                    model = cfg.geminiModel,
                    targetLanguage = cfg.geminiTargetLanguage,
                    force = force,
                )
            }.onSuccess { updated ->
                if (_lyrics.value?.trackPath == curLyrics.trackPath) {
                    _lyrics.value = updated
                    if (!silent) showToast("AI romanization & translation ready")
                }
            }.onFailure { e ->
                if (!silent) showToast("Gemini error: ${e.message ?: e}")
            }
            _aiLyricsLoading.value = false
        }
    }

    override fun onCleared() {
        playerController.release()
        super.onCleared()
    }
}
