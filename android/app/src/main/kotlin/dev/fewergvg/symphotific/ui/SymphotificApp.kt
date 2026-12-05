package dev.fewergvg.symphotific.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.AutoAwesome
import androidx.compose.material.icons.filled.Cloud
import androidx.compose.material.icons.filled.CloudOff
import androidx.compose.material.icons.filled.CreateNewFolder
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.Headphones
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.RestartAlt
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.Usb
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import dev.fewergvg.symphotific.R
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import dev.fewergvg.symphotific.audio.PlaybackUiState
import dev.fewergvg.symphotific.cloud.UpdateDownloadProgress
import dev.fewergvg.symphotific.cloud.UpdateInfo
import dev.fewergvg.symphotific.data.SymphotificDatabase
import dev.fewergvg.symphotific.model.AppSettings
import dev.fewergvg.symphotific.model.DriveItem
import dev.fewergvg.symphotific.model.DriveStatus
import dev.fewergvg.symphotific.model.GEMINI_MODELS
import dev.fewergvg.symphotific.model.ListeningLogEntry
import dev.fewergvg.symphotific.model.LyricsData
import dev.fewergvg.symphotific.model.Playlist
import dev.fewergvg.symphotific.model.TRANSLATION_LANGUAGES
import dev.fewergvg.symphotific.model.ThemeMode
import dev.fewergvg.symphotific.model.Track
import java.text.DateFormat
import java.util.Date

private enum class SymphoTab(val label: String) {
    LIBRARY("Library"),
    PLAYER("Player"),
    DRIVE("Drive"),
    LOG("Log"),
    SETTINGS("Settings"),
}

@Composable
fun SymphotificApp(
    vm: SymphotificViewModel,
    hasMediaPermission: Boolean,
    onRequestPermissions: () -> Unit,
    onPickCustomIcon: () -> Unit,
) {
    val settings by vm.settings.collectAsState()
    val tracks by vm.tracks.collectAsState()
    val playlists by vm.playlists.collectAsState()
    val log by vm.listeningLog.collectAsState()
    val driveStatus by vm.driveStatus.collectAsState()
    val syncingLog by vm.syncingLog.collectAsState()
    val breadcrumbs by vm.driveBreadcrumbs.collectAsState()
    val driveItems by vm.driveItems.collectAsState()
    val driveLoading by vm.driveLoading.collectAsState()
    val playback by vm.playback.collectAsState()
    val lyrics by vm.lyrics.collectAsState()
    val lyricsLoading by vm.lyricsLoading.collectAsState()
    val aiLyricsLoading by vm.aiLyricsLoading.collectAsState()
    val toast by vm.toast.collectAsState()
    val authBusy by vm.authBusy.collectAsState()
    val authError by vm.authError.collectAsState()
    val authNotice by vm.authNotice.collectAsState()
    val updateInfo by vm.updateInfo.collectAsState()
    val checkingUpdates by vm.checkingUpdates.collectAsState()
    val updatingApp by vm.updatingApp.collectAsState()
    val updateProgress by vm.updateProgress.collectAsState()

    var currentTab by remember { mutableStateOf(SymphoTab.LIBRARY) }
    var updateBannerDismissed by remember { mutableStateOf(false) }
    val snackbarHostState = remember { SnackbarHostState() }
    val customIconBitmap: ImageBitmap? = remember(settings.customIconPath) {
        settings.customIconPath?.let { p ->
            runCatching { BitmapFactory.decodeFile(p)?.asImageBitmap() }.getOrNull()
        }
    }

    LaunchedEffect(toast) {
        toast?.let { snackbarHostState.showSnackbar(it) }
    }

    Scaffold(
        snackbarHost = { SnackbarHost(snackbarHostState) },
        bottomBar = {
            Column {
                val track = playback.currentTrack
                if (track != null && currentTab != SymphoTab.PLAYER) {
                    MiniPlayerBar(
                        track = track,
                        playback = playback,
                        onOpen = { currentTab = SymphoTab.PLAYER },
                        onTogglePause = { vm.playerController.togglePause() },
                        onNext = { vm.playerController.playNext(false) },
                    )
                }
                NavigationBar {
                    NavigationBarItem(
                        selected = currentTab == SymphoTab.LIBRARY,
                        onClick = { currentTab = SymphoTab.LIBRARY },
                        icon = { Icon(Icons.Default.LibraryMusic, contentDescription = null) },
                        label = { Text("Library") },
                    )
                    NavigationBarItem(
                        selected = currentTab == SymphoTab.PLAYER,
                        onClick = { currentTab = SymphoTab.PLAYER },
                        icon = { Icon(Icons.Default.Headphones, contentDescription = null) },
                        label = { Text("Player") },
                    )
                    NavigationBarItem(
                        selected = currentTab == SymphoTab.DRIVE,
                        onClick = { currentTab = SymphoTab.DRIVE },
                        icon = { Icon(Icons.Default.Cloud, contentDescription = null) },
                        label = { Text("Drive") },
                    )
                    NavigationBarItem(
                        selected = currentTab == SymphoTab.LOG,
                        onClick = { currentTab = SymphoTab.LOG },
                        icon = { Icon(Icons.Default.History, contentDescription = null) },
                        label = { Text("Log") },
                    )
                    NavigationBarItem(
                        selected = currentTab == SymphoTab.SETTINGS,
                        onClick = { currentTab = SymphoTab.SETTINGS },
                        icon = { Icon(Icons.Default.Settings, contentDescription = null) },
                        label = { Text("Settings") },
                    )
                }
            }
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
        ) {
            if (updateInfo?.updateAvailable == true && !updateBannerDismissed) {
                val info = updateInfo!!
                Card(
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.primaryContainer),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp),
                ) {
                    Column(modifier = Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    "Update available: v${info.latestVersion}",
                                    fontWeight = FontWeight.Bold,
                                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                                )
                                Text(
                                    "Current: v${info.currentVersion}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                                )
                            }
                            Button(
                                enabled = !updatingApp,
                                onClick = { vm.installAvailableUpdate() },
                                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                            ) {
                                Text(if (updatingApp) "Downloading..." else "Update")
                            }
                            TextButton(onClick = { updateBannerDismissed = true }) {
                                Text("Later")
                            }
                        }
                        if (updateProgress != null) {
                            val p = updateProgress!!
                            val pct = if (p.totalBytes > 0L) p.downloadedBytes.toFloat() / p.totalBytes.toFloat() else 0.4f
                            LinearProgressIndicator(progress = { pct.coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth())
                        }
                    }
                }
            }
            Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
                when (currentTab) {
                SymphoTab.LIBRARY -> LibraryScreen(
                    tracks = tracks,
                    playlists = playlists,
                    currentTrack = playback.currentTrack,
                    customIconBitmap = customIconBitmap,
                    hasPermission = hasMediaPermission,
                    onRequestPermission = onRequestPermissions,
                    onScan = { vm.scanLocalLibrary() },
                    onPlayList = { list, idx -> vm.playerController.playList(list, idx) },
                    onToggleFavorite = { vm.toggleFavorite(it) },
                    onCreatePlaylist = { vm.createPlaylist(it) },
                    onDeletePlaylist = { vm.deletePlaylist(it) },
                    onAddTrackToPlaylist = { pid, path -> vm.addTrackToPlaylist(pid, path) },
                    onRemoveTrackFromPlaylist = { pid, path -> vm.removeTrackFromPlaylist(pid, path) },
                    onPlayPlaylist = { pl, idx -> vm.playPlaylist(pl, idx) },
                    resolveTrack = { vm.resolveTrackByPath(it) },
                )

                SymphoTab.PLAYER -> PlayerScreen(
                    playback = playback,
                    lyrics = lyrics,
                    lyricsLoading = lyricsLoading,
                    aiLyricsLoading = aiLyricsLoading,
                    settings = settings,
                    onTogglePause = { vm.playerController.togglePause() },
                    onNext = { vm.playerController.playNext(false) },
                    onPrev = { vm.playerController.playPrevious() },
                    onSeek = { vm.playerController.seekTo(it) },
                    onToggleShuffle = { vm.playerController.toggleShuffle() },
                    onCycleRepeat = { vm.playerController.cycleRepeat() },
                    onToggleFavorite = { playback.currentTrack?.let { vm.toggleFavorite(it.path) } },
                    onAnnotateAi = { vm.annotateCurrentLyrics(force = true, silent = false) },
                )

                SymphoTab.DRIVE -> DriveScreen(
                    settings = settings,
                    status = driveStatus,
                    authBusy = authBusy,
                    authError = authError,
                    authNotice = authNotice,
                    breadcrumbs = breadcrumbs,
                    items = driveItems,
                    loading = driveLoading,
                    syncingLog = syncingLog,
                    buffering = playback.bufferingDrive,
                    playlists = playlists,
                    onParseCredentials = { vm.parseCredentialsJson(it) },
                    onSignIn = { cid, csec -> vm.signInWithGoogle(cid, csec) },
                    onSignOut = { vm.signOutGoogle() },
                    onClearCache = { vm.clearDriveCache() },
                    onRefresh = { vm.refreshDriveFolder(it) },
                    onOpenFolder = { vm.openDriveFolder(it) },
                    onBreadcrumb = { vm.navigateBreadcrumb(it) },
                    onPlayItems = { list, idx -> vm.playDriveItems(list, idx) },
                    onQueueItems = { list -> vm.playerController.appendToQueue(vm.driveItemsToTracks(list)) },
                    onAddFolderToPlaylist = { fid, fname, pid, newName ->
                        vm.addDriveFolderToPlaylist(fid, fname, pid, newName)
                    },
                    onAddItemsToPlaylist = { list, pid, newName ->
                        vm.addDriveItemsToPlaylist(list, pid, newName)
                    },
                    onSyncLog = { vm.syncListeningLogNow(silent = false) },
                )

                SymphoTab.LOG -> LogScreen(
                    entries = log,
                    driveStatus = driveStatus,
                    syncing = syncingLog,
                    onSyncNow = { vm.syncListeningLogNow(silent = false) },
                    onOpenDrive = { currentTab = SymphoTab.DRIVE },
                    onPlayEntry = { vm.playLogEntry(it) },
                    onDeleteEntry = { vm.deleteLogEntry(it) },
                    onExport = { fmt -> vm.exportLogAndShare(fmt) },
                )

                SymphoTab.SETTINGS -> SettingsScreen(
                    settings = settings,
                    driveStatus = driveStatus,
                    usbStatus = playback.usbStatus,
                    syncing = syncingLog,
                    customIconBitmap = customIconBitmap,
                    currentVersion = vm.currentAppVersion(),
                    updateInfo = updateInfo,
                    checkingUpdates = checkingUpdates,
                    updatingApp = updatingApp,
                    updateProgress = updateProgress,
                    onCheckForUpdates = { vm.checkForUpdates(silent = false) },
                    onInstallUpdate = { vm.installAvailableUpdate() },
                    onUpdateSettings = { vm.updateSettings(it) },
                    onRefreshUsb = { vm.playerController.refreshUsbStatus() },
                    onOpenDrive = { currentTab = SymphoTab.DRIVE },
                    onQuickSignIn = { vm.signInWithGoogle(settings.gdriveClientId, settings.gdriveClientSecret) },
                    onSignOut = { vm.signOutGoogle() },
                    onSyncNow = { vm.syncListeningLogNow(silent = false) },
                    onUploadAppIcon = onPickCustomIcon,
                    onResetAppIcon = { vm.resetCustomIcon() },
                    onPinAppIcon = { vm.pinCustomIconToHomeScreen() },
                )
            }
            }
        }
    }
}

@Composable
private fun MiniPlayerBar(
    track: Track,
    playback: PlaybackUiState,
    onOpen: () -> Unit,
    onTogglePause: () -> Unit,
    onNext: () -> Unit,
) {
    Surface(
        tonalElevation = 4.dp,
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onOpen() },
    ) {
        Column {
            val dur = playback.durationMs.coerceAtLeast(track.durationMs).coerceAtLeast(1L)
            val pct = (playback.positionMs.toFloat() / dur.toFloat()).coerceIn(0f, 1f)
            LinearProgressIndicator(progress = { pct }, modifier = Modifier.fillMaxWidth().height(2.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
            ) {
                Icon(
                    if (track.isDriveTrack) Icons.Default.Cloud else Icons.Default.MusicNote,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                )
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(track.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    Text("${track.artist} • ${track.specLabel()}", maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                IconButton(onClick = onTogglePause) {
                    Icon(if (playback.playing) Icons.Default.Pause else Icons.Default.PlayArrow, contentDescription = "Play/Pause")
                }
                IconButton(onClick = onNext) {
                    Icon(Icons.Default.SkipNext, contentDescription = "Next")
                }
            }
        }
    }
}

@Composable
private fun LibraryScreen(
    tracks: List<Track>,
    playlists: List<Playlist>,
    currentTrack: Track?,
    customIconBitmap: ImageBitmap?,
    hasPermission: Boolean,
    onRequestPermission: () -> Unit,
    onScan: () -> Unit,
    onPlayList: (List<Track>, Int) -> Unit,
    onToggleFavorite: (String) -> Unit,
    onCreatePlaylist: (String) -> Unit,
    onDeletePlaylist: (Long) -> Unit,
    onAddTrackToPlaylist: (Long, String) -> Unit,
    onRemoveTrackFromPlaylist: (Long, String) -> Unit,
    onPlayPlaylist: (Playlist, Int) -> Unit,
    resolveTrack: (String) -> Track?,
) {
    var subTab by remember { mutableIntStateOf(0) } // 0 Songs, 1 Playlists
    var search by remember { mutableStateOf("") }
    var selectedPlaylist by remember { mutableStateOf<Playlist?>(null) }
    var showCreateDialog by remember { mutableStateOf(false) }

    val syncedSelectedPlaylist = selectedPlaylist?.let { sp ->
        playlists.firstOrNull { it.id == sp.id } ?: sp
    }

    if (syncedSelectedPlaylist != null) {
        val plTracks = syncedSelectedPlaylist.trackPaths.mapNotNull(resolveTrack)
        Column(modifier = Modifier.fillMaxSize().padding(16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { selectedPlaylist = null }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                }
                Column(modifier = Modifier.weight(1f)) {
                    Text(syncedSelectedPlaylist.name, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                    Text("${plTracks.size} tracks", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                IconButton(onClick = {
                    onDeletePlaylist(syncedSelectedPlaylist.id)
                    selectedPlaylist = null
                }) {
                    Icon(Icons.Default.Delete, contentDescription = "Delete playlist")
                }
            }
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(enabled = plTracks.isNotEmpty(), onClick = { onPlayPlaylist(syncedSelectedPlaylist, 0) }) {
                    Icon(Icons.Default.PlayArrow, null)
                    Spacer(Modifier.width(6.dp))
                    Text("Play All")
                }
                FilledTonalButton(enabled = plTracks.isNotEmpty(), onClick = {
                    onPlayList(plTracks.shuffled(), 0)
                }) {
                    Icon(Icons.Default.Shuffle, null)
                    Spacer(Modifier.width(6.dp))
                    Text("Shuffle")
                }
            }
            Spacer(Modifier.height(12.dp))
            LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                itemsIndexed(plTracks) { idx, t ->
                    TrackListItem(
                        track = t,
                        isActive = SymphotificDatabase.gdriveUriToTrack(t.path)?.let {
                            currentTrack?.path?.contains(t.path.removePrefix("gdrive://").substringBefore('/')) == true
                        } ?: (currentTrack?.path == t.path),
                        playlists = playlists,
                        onPlay = { onPlayList(plTracks, idx) },
                        onToggleFav = { onToggleFavorite(t.path) },
                        onAddToPlaylist = { pid -> onAddTrackToPlaylist(pid, t.path) },
                        onRemoveFromPlaylist = { onRemoveTrackFromPlaylist(syncedSelectedPlaylist.id, t.path) },
                    )
                }
            }
        }
        return
    }

    Column(modifier = Modifier.fillMaxSize().padding(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            if (customIconBitmap != null) {
                Image(
                    bitmap = customIconBitmap,
                    contentDescription = "Symphotific",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.size(38.dp).clip(RoundedCornerShape(10.dp)),
                )
            } else {
                Image(
                    painter = painterResource(R.drawable.symphotific_base_icon),
                    contentDescription = "Symphotific",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.size(38.dp).clip(RoundedCornerShape(10.dp)),
                )
            }
            Spacer(Modifier.width(10.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text("Symphotific", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                Text("${tracks.size} local tracks • by fewergvg", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            IconButton(onClick = onScan) {
                Icon(Icons.Default.Refresh, contentDescription = "Rescan library")
            }
        }

        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(selected = subTab == 0, onClick = { subTab = 0 }, label = { Text("Songs (${tracks.size})") })
            FilterChip(selected = subTab == 1, onClick = { subTab = 1 }, label = { Text("Playlists (${playlists.size})") })
            if (subTab == 1) {
                FilledTonalButton(onClick = { showCreateDialog = true }, contentPadding = PaddingValues(horizontal = 12.dp)) {
                    Icon(Icons.Default.Add, null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("New")
                }
            }
        }

        Spacer(Modifier.height(8.dp))
        OutlinedTextField(
            value = search,
            onValueChange = { search = it },
            leadingIcon = { Icon(Icons.Default.Search, null) },
            placeholder = { Text(if (subTab == 0) "Search songs, artists, albums..." else "Search playlists...") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(10.dp))

        if (!hasPermission && subTab == 0) {
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant), modifier = Modifier.fillMaxWidth()) {
                Column(modifier = Modifier.padding(14.dp)) {
                    Text("Audio Permission Needed", fontWeight = FontWeight.Bold)
                    Text("Grant audio permission to scan FLAC/Hi-Res songs on this device (or stream from Google Drive).", style = MaterialTheme.typography.bodySmall)
                    Spacer(Modifier.height(8.dp))
                    Button(onClick = onRequestPermission) { Text("Grant Audio Access") }
                }
            }
            Spacer(Modifier.height(10.dp))
        }

        if (subTab == 0) {
            val q = search.trim().lowercase()
            val filtered = tracks.filter {
                q.isEmpty() || it.title.lowercase().contains(q) || it.artist.lowercase().contains(q) || it.album.lowercase().contains(q)
            }
            LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                itemsIndexed(filtered) { idx, t ->
                    TrackListItem(
                        track = t,
                        isActive = currentTrack?.path == t.path,
                        playlists = playlists,
                        onPlay = { onPlayList(filtered, idx) },
                        onToggleFav = { onToggleFavorite(t.path) },
                        onAddToPlaylist = { pid -> onAddTrackToPlaylist(pid, t.path) },
                    )
                }
            }
        } else {
            val q = search.trim().lowercase()
            val filteredPl = playlists.filter { q.isEmpty() || it.name.lowercase().contains(q) }
            LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(filteredPl) { pl ->
                    Card(
                        modifier = Modifier.fillMaxWidth().clickable { selectedPlaylist = pl },
                        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
                    ) {
                        Row(modifier = Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.AutoMirrored.Filled.QueueMusic, null, tint = MaterialTheme.colorScheme.primary)
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(pl.name, fontWeight = FontWeight.Bold)
                                Text("${pl.trackCount} tracks", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            IconButton(onClick = { onPlayPlaylist(pl, 0) }) {
                                Icon(Icons.Default.PlayArrow, contentDescription = "Play")
                            }
                        }
                    }
                }
            }
        }
    }

    if (showCreateDialog) {
        var newName by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { showCreateDialog = false },
            title = { Text("Create Playlist") },
            text = {
                OutlinedTextField(
                    value = newName,
                    onValueChange = { newName = it },
                    placeholder = { Text("Playlist name") },
                    singleLine = true,
                )
            },
            confirmButton = {
                Button(onClick = {
                    if (newName.isNotBlank()) {
                        onCreatePlaylist(newName)
                        showCreateDialog = false
                    }
                }) { Text("Create") }
            },
            dismissButton = { TextButton(onClick = { showCreateDialog = false }) { Text("Cancel") } },
        )
    }
}

@Composable
private fun TrackListItem(
    track: Track,
    isActive: Boolean,
    playlists: List<Playlist>,
    onPlay: () -> Unit,
    onToggleFav: () -> Unit,
    onAddToPlaylist: (Long) -> Unit,
    onRemoveFromPlaylist: (() -> Unit)? = null,
) {
    var menuOpen by remember { mutableStateOf(false) }
    val bg = if (isActive) MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f)
    else MaterialTheme.colorScheme.surface
    Surface(
        color = bg,
        shape = RoundedCornerShape(14.dp),
        modifier = Modifier.fillMaxWidth().clickable { onPlay() },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp)) {
            Box(
                modifier = Modifier.size(40.dp).clip(RoundedCornerShape(10.dp)).background(MaterialTheme.colorScheme.surfaceVariant),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    if (track.isDriveTrack) Icons.Default.Cloud else Icons.Default.MusicNote,
                    contentDescription = null,
                    tint = if (isActive || track.isDriveTrack) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Spacer(Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(track.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold)
                Text("${track.artist} • ${track.specLabel()}", maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            IconButton(onClick = onToggleFav) {
                Icon(
                    if (track.isFavorite) Icons.Default.Favorite else Icons.Default.FavoriteBorder,
                    contentDescription = "Favorite",
                    tint = if (track.isFavorite) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Box {
                IconButton(onClick = { menuOpen = true }) {
                    Icon(Icons.Default.Add, contentDescription = "Playlist options")
                }
                DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                    playlists.forEach { pl ->
                        DropdownMenuItem(
                            text = { Text("Add to ${pl.name}") },
                            onClick = {
                                menuOpen = false
                                onAddToPlaylist(pl.id)
                            },
                        )
                    }
                    if (onRemoveFromPlaylist != null) {
                        DropdownMenuItem(
                            text = { Text("Remove from playlist") },
                            onClick = {
                                menuOpen = false
                                onRemoveFromPlaylist()
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PlayerScreen(
    playback: PlaybackUiState,
    lyrics: LyricsData?,
    lyricsLoading: Boolean,
    aiLyricsLoading: Boolean,
    settings: AppSettings,
    onTogglePause: () -> Unit,
    onNext: () -> Unit,
    onPrev: () -> Unit,
    onSeek: (Long) -> Unit,
    onToggleShuffle: () -> Unit,
    onCycleRepeat: () -> Unit,
    onToggleFavorite: () -> Unit,
    onAnnotateAi: () -> Unit,
) {
    val track = playback.currentTrack
    if (track == null) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Icon(Icons.Default.Headphones, null, modifier = Modifier.size(54.dp), tint = MaterialTheme.colorScheme.primary)
                Spacer(Modifier.height(10.dp))
                Text("Select a local or Google Drive track to play", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        return
    }

    val listState = rememberLazyListState()
    val activeIdx = remember(lyrics, playback.positionMs) {
        val lines = lyrics?.lines.orEmpty()
        if (lines.isEmpty() || lyrics?.synced != true) -1
        else lines.indexOfLast { playback.positionMs + 150L >= it.startMs }.coerceAtLeast(0)
    }

    LaunchedEffect(activeIdx) {
        if (activeIdx >= 0) {
            runCatching { listState.animateScrollToItem((activeIdx - 2).coerceAtLeast(0)) }
        }
    }

    Column(modifier = Modifier.fillMaxSize().padding(16.dp)) {
        // Track header + Audio Signal Path badge
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.weight(1f)) {
                Text(track.title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("${track.artist} — ${track.album}", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            IconButton(onClick = onToggleFavorite) {
                Icon(
                    if (track.isFavorite) Icons.Default.Favorite else Icons.Default.FavoriteBorder,
                    contentDescription = "Favorite",
                    tint = if (track.isFavorite) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        Spacer(Modifier.height(6.dp))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            item {
                AssistChip(
                    onClick = {},
                    leadingIcon = { Icon(Icons.Default.GraphicEq, null, modifier = Modifier.size(16.dp)) },
                    label = { Text(track.specLabel()) },
                )
            }
            item {
                AssistChip(
                    onClick = {},
                    leadingIcon = { Icon(Icons.Default.Usb, null, modifier = Modifier.size(16.dp)) },
                    label = {
                        Text(
                            if (playback.usbStatus.bitPerfectActive) "USB Bit-Perfect Active"
                            else playback.usbStatus.deviceName
                        )
                    },
                )
            }
        }

        Spacer(Modifier.height(8.dp))
        // Synced Lyrics Area + AI Romanization/Translation
        Surface(
            color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
            shape = RoundedCornerShape(18.dp),
            modifier = Modifier.weight(1f).fillMaxWidth(),
        ) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                    Text(
                        lyrics?.source ?: "Synced Lyrics",
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.weight(1f),
                    )
                    if (lyrics != null) {
                        TextButton(onClick = onAnnotateAi, enabled = !aiLyricsLoading) {
                            if (aiLyricsLoading) {
                                CircularProgressIndicator(modifier = Modifier.size(14.dp), strokeWidth = 2.dp)
                                Spacer(Modifier.width(6.dp))
                            } else {
                                Icon(Icons.Default.AutoAwesome, null, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(4.dp))
                            }
                            Text(if (aiLyricsLoading) "Translating..." else "AI Translate")
                        }
                    }
                }
                HorizontalDivider(modifier = Modifier.padding(bottom = 6.dp))

                when {
                    lyricsLoading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator()
                    }
                    lyrics == null || lyrics.lines.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text("No lyrics found for this track", color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    else -> LazyColumn(
                        state = listState,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                        contentPadding = PaddingValues(vertical = 24.dp),
                    ) {
                        itemsIndexed(lyrics.lines) { idx, line ->
                            val isCur = idx == activeIdx
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .clickable(enabled = lyrics.synced) { onSeek(line.startMs) }
                                    .padding(horizontal = 8.dp, vertical = 4.dp),
                            ) {
                                Text(
                                    text = line.text,
                                    fontSize = if (isCur) 20.sp else 16.sp,
                                    fontWeight = if (isCur) FontWeight.Bold else FontWeight.Medium,
                                    color = if (isCur) MaterialTheme.colorScheme.onSurface
                                    else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.72f),
                                )
                                if (settings.showRomanization && !line.romanization.isNullOrBlank()) {
                                    Text(
                                        text = line.romanization,
                                        fontSize = 12.sp,
                                        color = MaterialTheme.colorScheme.primary.copy(alpha = if (isCur) 0.95f else 0.65f),
                                    )
                                }
                                if (settings.showTranslation && !line.translation.isNullOrBlank()) {
                                    Text(
                                        text = line.translation,
                                        fontSize = 12.5.sp,
                                        color = MaterialTheme.colorScheme.secondary.copy(alpha = if (isCur) 0.95f else 0.7f),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }

        Spacer(Modifier.height(10.dp))
        val dur = playback.durationMs.coerceAtLeast(track.durationMs).coerceAtLeast(1L)
        Slider(
            value = (playback.positionMs.toFloat() / dur.toFloat()).coerceIn(0f, 1f),
            onValueChange = { frac -> onSeek((frac * dur).toLong()) },
        )
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(SymphotificDatabase.formatDurationMmSs(playback.positionMs), fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(SymphotificDatabase.formatDurationMmSs(dur), fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onToggleShuffle) {
                Icon(Icons.Default.Shuffle, null, tint = if (playback.shuffle) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
            }
            IconButton(onClick = onPrev) {
                Icon(Icons.Default.SkipPrevious, null, modifier = Modifier.size(32.dp))
            }
            Surface(
                shape = CircleShape,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(60.dp).clickable { onTogglePause() },
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        if (playback.playing) Icons.Default.Pause else Icons.Default.PlayArrow,
                        contentDescription = "Play/Pause",
                        tint = MaterialTheme.colorScheme.onPrimary,
                        modifier = Modifier.size(32.dp),
                    )
                }
            }
            IconButton(onClick = onNext) {
                Icon(Icons.Default.SkipNext, null, modifier = Modifier.size(32.dp))
            }
            IconButton(onClick = onCycleRepeat) {
                Icon(
                    if (playback.repeatMode == Player.REPEAT_MODE_ONE) Icons.Default.RepeatOne else Icons.Default.Repeat,
                    null,
                    tint = if (playback.repeatMode != Player.REPEAT_MODE_OFF) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun DriveScreen(
    settings: AppSettings,
    status: DriveStatus,
    authBusy: Boolean,
    authError: String?,
    authNotice: String?,
    breadcrumbs: List<FolderCrumb>,
    items: List<DriveItem>,
    loading: Boolean,
    syncingLog: Boolean,
    buffering: dev.fewergvg.symphotific.model.DownloadProgress?,
    playlists: List<Playlist>,
    onParseCredentials: (String) -> Result<dev.fewergvg.symphotific.cloud.GoogleClientCredentials>,
    onSignIn: (String, String) -> Unit,
    onSignOut: () -> Unit,
    onClearCache: () -> Unit,
    onRefresh: (String?) -> Unit,
    onOpenFolder: (DriveItem) -> Unit,
    onBreadcrumb: (Int) -> Unit,
    onPlayItems: (List<DriveItem>, Int) -> Unit,
    onQueueItems: (List<DriveItem>) -> Unit,
    onAddFolderToPlaylist: (String, String, Long?, String?) -> Unit,
    onAddItemsToPlaylist: (List<DriveItem>, Long?, String?) -> Unit,
    onSyncLog: () -> Unit,
) {
    var credsJson by remember { mutableStateOf("") }
    var clientId by remember(settings.gdriveClientId) { mutableStateOf(settings.gdriveClientId) }
    var clientSecret by remember(settings.gdriveClientSecret) { mutableStateOf(settings.gdriveClientSecret) }
    var search by remember { mutableStateOf("") }
    var currentFolderMenu by remember { mutableStateOf(false) }

    Column(modifier = Modifier.fillMaxSize().padding(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Icon(Icons.Default.Cloud, null, tint = MaterialTheme.colorScheme.primary)
            Spacer(Modifier.width(8.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text("Google Drive", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                Text(
                    if (status.connected) "${status.userEmail ?: "Signed in"} • Synced: ${status.lastSyncedCount ?: 0} plays"
                    else "Stream Hi-Res music & auto-sync listening log",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (status.connected) {
                IconButton(onClick = { onRefresh(search.ifBlank { null }) }, enabled = !loading) {
                    Icon(Icons.Default.Refresh, contentDescription = "Refresh Drive")
                }
                IconButton(onClick = onSyncLog, enabled = !syncingLog) {
                    Icon(Icons.Default.Sync, contentDescription = "Sync Log")
                }
                IconButton(onClick = onSignOut) {
                    Icon(Icons.Default.CloudOff, contentDescription = "Sign out")
                }
            }
        }

        if (buffering != null) {
            Spacer(Modifier.height(8.dp))
            Text("Buffering: ${buffering.name}", fontSize = 12.sp)
            val pct = if (buffering.totalBytes > 0) buffering.downloadedBytes.toFloat() / buffering.totalBytes.toFloat() else 0.4f
            LinearProgressIndicator(progress = { pct.coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth())
        }

        if (!status.connected) {
            Spacer(Modifier.height(14.dp))
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant), modifier = Modifier.fillMaxWidth()) {
                Column(modifier = Modifier.padding(14.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("Sign in with Google", fontWeight = FontWeight.Bold, fontSize = 16.sp)
                    Text(
                        "Paste your Desktop OAuth credentials.json (same file you used on Linux Symphotific) or enter your Client ID & Secret, then tap Sign in.",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    OutlinedTextField(
                        value = credsJson,
                        onValueChange = { raw ->
                            credsJson = raw
                            if (raw.trim().startsWith("{")) {
                                onParseCredentials(raw).onSuccess {
                                    clientId = it.clientId
                                    clientSecret = it.clientSecret
                                }
                            }
                        },
                        label = { Text("Paste credentials.json (optional)") },
                        maxLines = 4,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    OutlinedTextField(
                        value = clientId,
                        onValueChange = { clientId = it },
                        label = { Text("Google OAuth Client ID") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    OutlinedTextField(
                        value = clientSecret,
                        onValueChange = { clientSecret = it },
                        label = { Text("Google OAuth Client Secret") },
                        visualTransformation = PasswordVisualTransformation(),
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Button(
                        enabled = !authBusy && (clientId.isNotBlank() || status.hasOauthClient),
                        onClick = { onSignIn(clientId, clientSecret) },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        if (authBusy) {
                            CircularProgressIndicator(
                                modifier = Modifier.size(16.dp),
                                strokeWidth = 2.dp,
                                color = MaterialTheme.colorScheme.onPrimary,
                            )
                            Spacer(Modifier.width(8.dp))
                            Text("Waiting for Google Sign-In...")
                        } else {
                            Text("Sign in with Google")
                        }
                    }
                    if (!authNotice.isNullOrBlank()) {
                        Text(
                            text = authNotice,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                    if (!authError.isNullOrBlank()) {
                        Card(
                            colors = CardDefaults.cardColors(
                                containerColor = MaterialTheme.colorScheme.errorContainer
                            ),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = authError,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onErrorContainer,
                                modifier = Modifier.padding(10.dp),
                            )
                        }
                    }
                }
            }
            return
        }

        Spacer(Modifier.height(8.dp))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            itemsIndexed(breadcrumbs) { idx, c ->
                FilterChip(
                    selected = idx == breadcrumbs.lastIndex,
                    onClick = { onBreadcrumb(idx) },
                    label = { Text(c.name) },
                )
            }
        }

        Spacer(Modifier.height(6.dp))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            OutlinedTextField(
                value = search,
                onValueChange = { search = it },
                placeholder = { Text("Search Drive audio...") },
                singleLine = true,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = { onRefresh(search.ifBlank { null }) }) {
                Icon(Icons.Default.Search, contentDescription = "Search")
            }
            IconButton(onClick = onClearCache) {
                Icon(Icons.Default.Delete, contentDescription = "Clear cache")
            }
        }

        val currentFolder = breadcrumbs.last()
        val folders = items.filter { it.isFolder }
        val audioFiles = items.filter { !it.isFolder }

        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
            if (audioFiles.isNotEmpty()) {
                Button(onClick = { onPlayItems(audioFiles, 0) }) {
                    Icon(Icons.Default.PlayArrow, null)
                    Spacer(Modifier.width(4.dp))
                    Text("Play (${audioFiles.size})")
                }
            }
            if (items.isNotEmpty()) {
                Box {
                    FilledTonalButton(onClick = { currentFolderMenu = true }) {
                        Icon(Icons.Default.CreateNewFolder, null)
                        Spacer(Modifier.width(4.dp))
                        Text("Add Folder to Playlist")
                    }
                    PlaylistPickerDropdown(
                        expanded = currentFolderMenu,
                        onDismiss = { currentFolderMenu = false },
                        suggestedName = currentFolder.name,
                        playlists = playlists,
                        onSelect = { pid, newName ->
                            onAddFolderToPlaylist(currentFolder.id, currentFolder.name, pid, newName)
                        },
                    )
                }
            }
        }

        Spacer(Modifier.height(8.dp))
        if (loading) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        } else {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(folders) { folder ->
                    var folderMenu by remember { mutableStateOf(false) }
                    Card(
                        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
                        modifier = Modifier.fillMaxWidth().clickable { onOpenFolder(folder) },
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(12.dp)) {
                            Icon(Icons.Default.Folder, null, tint = MaterialTheme.colorScheme.primary)
                            Spacer(Modifier.width(10.dp))
                            Text(folder.name, modifier = Modifier.weight(1f), fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Box {
                                IconButton(onClick = { folderMenu = true }) {
                                    Icon(Icons.Default.Add, contentDescription = "Add folder to playlist")
                                }
                                PlaylistPickerDropdown(
                                    expanded = folderMenu,
                                    onDismiss = { folderMenu = false },
                                    suggestedName = folder.name,
                                    playlists = playlists,
                                    onSelect = { pid, newName ->
                                        onAddFolderToPlaylist(folder.id, folder.name, pid, newName)
                                    },
                                )
                            }
                        }
                    }
                }
                itemsIndexed(audioFiles) { idx, file ->
                    var fileMenu by remember { mutableStateOf(false) }
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = MaterialTheme.colorScheme.surface,
                        modifier = Modifier.fillMaxWidth().clickable { onPlayItems(audioFiles, idx) },
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(10.dp)) {
                            Icon(Icons.Default.MusicNote, null, tint = if (file.cached) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
                            Spacer(Modifier.width(10.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(file.name, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.Medium)
                                Text(
                                    "${file.extensionLabel()} • ${"%.1f".format(file.size / (1024f * 1024f))} MB" + if (file.cached) " • Cached" else "",
                                    fontSize = 12.sp,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            IconButton(onClick = { onQueueItems(listOf(file)) }) {
                                Icon(Icons.AutoMirrored.Filled.QueueMusic, contentDescription = "Queue")
                            }
                            Box {
                                IconButton(onClick = { fileMenu = true }) {
                                    Icon(Icons.Default.Add, contentDescription = "Add to playlist")
                                }
                                PlaylistPickerDropdown(
                                    expanded = fileMenu,
                                    onDismiss = { fileMenu = false },
                                    suggestedName = currentFolder.name,
                                    playlists = playlists,
                                    onSelect = { pid, newName ->
                                        onAddItemsToPlaylist(listOf(file), pid, newName)
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PlaylistPickerDropdown(
    expanded: Boolean,
    onDismiss: () -> Unit,
    suggestedName: String,
    playlists: List<Playlist>,
    onSelect: (playlistId: Long?, newName: String?) -> Unit,
) {
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
        DropdownMenuItem(
            text = { Text("+ New Playlist: \"$suggestedName\"") },
            onClick = {
                onDismiss()
                onSelect(null, suggestedName)
            },
        )
        playlists.forEach { pl ->
            DropdownMenuItem(
                text = { Text("${pl.name} (${pl.trackCount})") },
                onClick = {
                    onDismiss()
                    onSelect(pl.id, null)
                },
            )
        }
    }
}

@Composable
private fun LogScreen(
    entries: List<ListeningLogEntry>,
    driveStatus: DriveStatus,
    syncing: Boolean,
    onSyncNow: () -> Unit,
    onOpenDrive: () -> Unit,
    onPlayEntry: (ListeningLogEntry) -> Unit,
    onDeleteEntry: (Long) -> Unit,
    onExport: (String) -> Unit,
) {
    var exportMenu by remember { mutableStateOf(false) }

    Column(modifier = Modifier.fillMaxSize().padding(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Listening Log", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                Text(
                    "${entries.size} plays" + if (driveStatus.connected) " • Sync: ${driveStatus.userEmail ?: "Google"}" else "",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (driveStatus.connected) {
                IconButton(onClick = onSyncNow, enabled = !syncing) {
                    Icon(Icons.Default.Sync, contentDescription = "Sync now")
                }
            } else {
                OutlinedButton(onClick = onOpenDrive) { Text("Sign in") }
            }
            Box {
                IconButton(onClick = { exportMenu = true }) {
                    Icon(Icons.Default.Share, contentDescription = "Export log")
                }
                DropdownMenu(expanded = exportMenu, onDismissRequest = { exportMenu = false }) {
                    listOf("csv" to "Export CSV", "json" to "Export JSON", "md" to "Export Markdown", "m3u8" to "Export M3U8").forEach { (fmt, label) ->
                        DropdownMenuItem(text = { Text(label) }, onClick = {
                            exportMenu = false
                            onExport(fmt)
                        })
                    }
                }
            }
        }

        Spacer(Modifier.height(10.dp))
        LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            items(entries, key = { "${it.id}_${it.playedAt}_${it.trackPath}" }) { e ->
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f),
                    modifier = Modifier.fillMaxWidth().clickable { onPlayEntry(e) },
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(10.dp)) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(e.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold)
                            Text(
                                "${e.artist} • ${DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT).format(Date(e.playedAt * 1000L))}",
                                fontSize = 12.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (e.bitPerfect) {
                            AssistChip(onClick = {}, label = { Text("Bit-Perfect", fontSize = 10.sp) })
                        }
                        IconButton(onClick = { onDeleteEntry(e.id) }) {
                            Icon(Icons.Default.Delete, contentDescription = "Delete", modifier = Modifier.size(18.dp))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsScreen(
    settings: AppSettings,
    driveStatus: DriveStatus,
    usbStatus: dev.fewergvg.symphotific.model.UsbAudioStatus,
    syncing: Boolean,
    customIconBitmap: ImageBitmap?,
    currentVersion: String,
    updateInfo: UpdateInfo?,
    checkingUpdates: Boolean,
    updatingApp: Boolean,
    updateProgress: UpdateDownloadProgress?,
    onCheckForUpdates: () -> Unit,
    onInstallUpdate: () -> Unit,
    onUpdateSettings: (AppSettings) -> Unit,
    onRefreshUsb: () -> Unit,
    onOpenDrive: () -> Unit,
    onQuickSignIn: () -> Unit,
    onSignOut: () -> Unit,
    onSyncNow: () -> Unit,
    onUploadAppIcon: () -> Unit,
    onResetAppIcon: () -> Unit,
    onPinAppIcon: () -> Unit,
) {
    var apiKeyInput by remember(settings.geminiApiKey) { mutableStateOf(settings.geminiApiKey) }
    var modelDropdown by remember { mutableStateOf(false) }
    var langDropdown by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp).verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Settings", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)

        // Google Account & Cross-Device Log Sync
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Google Account & Cross-Device Sync", fontWeight = FontWeight.Bold)
                Text(
                    if (driveStatus.connected) "Signed in: ${driveStatus.userEmail ?: "Google User"} (${driveStatus.lastSyncedCount ?: 0} synced plays)"
                    else "Syncs listening history with Linux Symphotific automatically",
                    style = MaterialTheme.typography.bodySmall,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (driveStatus.connected) {
                        Button(onClick = onSyncNow, enabled = !syncing) { Text(if (syncing) "Syncing..." else "Sync Now") }
                        OutlinedButton(onClick = onSignOut) { Text("Sign Out") }
                    } else if (driveStatus.hasOauthClient) {
                        Button(onClick = onQuickSignIn) { Text("Sign in with Google") }
                        OutlinedButton(onClick = onOpenDrive) { Text("Setup") }
                    } else {
                        Button(onClick = onOpenDrive) { Text("Sign in with Google") }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Auto-Sync Listening Log", modifier = Modifier.weight(1f))
                    Switch(
                        checked = settings.gdriveAutoSyncLog,
                        onCheckedChange = { onUpdateSettings(settings.copy(gdriveAutoSyncLog = it)) },
                    )
                }
            }
        }

        // USB DAC Bit-Perfect (Android 14-17)
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("USB DAC Bit-Perfect Audio", fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    IconButton(onClick = onRefreshUsb) { Icon(Icons.Default.Refresh, null) }
                }
                Text("${usbStatus.deviceName} — ${usbStatus.detail}", style = MaterialTheme.typography.bodySmall)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Enable Hardware Bit-Perfect (Android 14+)", modifier = Modifier.weight(1f))
                    Switch(
                        checked = settings.usbBitPerfect,
                        onCheckedChange = { onUpdateSettings(settings.copy(usbBitPerfect = it)) },
                    )
                }
            }
        }

        // Gemini AI Lyrics Romanization & Translation
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Gemini AI Lyrics Romanization & Translation", fontWeight = FontWeight.Bold)
                OutlinedTextField(
                    value = apiKeyInput,
                    onValueChange = {
                        apiKeyInput = it
                        onUpdateSettings(settings.copy(geminiApiKey = it.trim()))
                    },
                    label = { Text("Gemini API Key") },
                    visualTransformation = PasswordVisualTransformation(),
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Box {
                    OutlinedButton(onClick = { modelDropdown = true }, modifier = Modifier.fillMaxWidth()) {
                        Text("Model: ${settings.geminiModel}", maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    DropdownMenu(expanded = modelDropdown, onDismissRequest = { modelDropdown = false }) {
                        GEMINI_MODELS.forEach { (id, label) ->
                            DropdownMenuItem(text = { Text(label) }, onClick = {
                                modelDropdown = false
                                onUpdateSettings(settings.copy(geminiModel = id))
                            })
                        }
                    }
                }
                Box {
                    OutlinedButton(onClick = { langDropdown = true }, modifier = Modifier.fillMaxWidth()) {
                        Text("Translate to: ${settings.geminiTargetLanguage}")
                    }
                    DropdownMenu(expanded = langDropdown, onDismissRequest = { langDropdown = false }) {
                        TRANSLATION_LANGUAGES.forEach { lang ->
                            DropdownMenuItem(text = { Text(lang) }, onClick = {
                                langDropdown = false
                                onUpdateSettings(settings.copy(geminiTargetLanguage = lang))
                            })
                        }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Show Romanization", modifier = Modifier.weight(1f))
                    Switch(checked = settings.showRomanization, onCheckedChange = { onUpdateSettings(settings.copy(showRomanization = it)) })
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Show Translation", modifier = Modifier.weight(1f))
                    Switch(checked = settings.showTranslation, onCheckedChange = { onUpdateSettings(settings.copy(showTranslation = it)) })
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Auto-Generate When Lyrics Load", modifier = Modifier.weight(1f))
                    Switch(checked = settings.autoGenerateAiLyrics, onCheckedChange = { onUpdateSettings(settings.copy(autoGenerateAiLyrics = it)) })
                }
            }
        }

        // Appearance
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Theme", fontWeight = FontWeight.Bold)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ThemeMode.entries.forEach { mode ->
                        FilterChip(
                            selected = settings.theme == mode,
                            onClick = { onUpdateSettings(settings.copy(theme = mode)) },
                            label = { Text(mode.label) },
                        )
                    }
                }
            }
        }

        // Custom App Icon Upload + Home Screen Shortcut
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Custom App Icon", fontWeight = FontWeight.Bold)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Box(
                        modifier = Modifier
                            .size(56.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(MaterialTheme.colorScheme.primaryContainer),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (customIconBitmap != null) {
                            Image(
                                bitmap = customIconBitmap,
                                contentDescription = "Custom App Icon",
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        } else {
                            Image(
                                painter = painterResource(R.drawable.symphotific_base_icon),
                                contentDescription = "Base App Icon",
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        }
                    }
                    Text(
                        "Upload any photo or PNG from your phone. Updates in-app branding and lets you pin a Symphotific shortcut with your custom icon to your Home Screen.",
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.weight(1f),
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(onClick = onUploadAppIcon) {
                        Icon(Icons.Default.Image, null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Upload Icon")
                    }
                    if (customIconBitmap != null) {
                        FilledTonalButton(onClick = onPinAppIcon) {
                            Icon(Icons.Default.PushPin, null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Pin Icon")
                        }
                        IconButton(onClick = onResetAppIcon) {
                            Icon(Icons.Default.RestartAlt, contentDescription = "Reset default icon")
                        }
                    }
                }
            }
        }

        // Software Updates & About Symphotific
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant)) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (customIconBitmap != null) {
                        Image(
                            bitmap = customIconBitmap,
                            contentDescription = "Symphotific",
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)),
                        )
                    } else {
                        Image(
                            painter = painterResource(R.drawable.symphotific_base_icon),
                            contentDescription = "Symphotific",
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)),
                        )
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Symphotific v$currentVersion", fontWeight = FontWeight.Bold)
                        Text("Developer: fewergvg", color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.SemiBold)
                        Spacer(Modifier.height(2.dp))
                        Text(
                            if (updateInfo?.updateAvailable == true) "New version available: v${updateInfo.latestVersion}"
                            else if (updateInfo != null) "Up to date (v${updateInfo.currentVersion})"
                            else "Checks GitHub Releases (fewergvg/Symphotific)",
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Auto-Check for Updates", modifier = Modifier.weight(1f))
                    Switch(
                        checked = settings.autoCheckUpdates,
                        onCheckedChange = { onUpdateSettings(settings.copy(autoCheckUpdates = it)) },
                    )
                }
                if (updateProgress != null) {
                    val pct = if (updateProgress.totalBytes > 0L) {
                        updateProgress.downloadedBytes.toFloat() / updateProgress.totalBytes.toFloat()
                    } else 0.4f
                    LinearProgressIndicator(progress = { pct.coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth())
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(
                        enabled = !checkingUpdates && !updatingApp,
                        onClick = onCheckForUpdates,
                    ) {
                        Icon(Icons.Default.Refresh, null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(if (checkingUpdates) "Checking..." else "Check Updates")
                    }
                    if (updateInfo?.updateAvailable == true) {
                        Button(
                            enabled = !updatingApp,
                            onClick = onInstallUpdate,
                        ) {
                            Icon(Icons.Default.Download, null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(if (updatingApp) "Updating..." else "Update to v${updateInfo.latestVersion}")
                        }
                    }
                }
                Text(
                    "Hi-Res music player with Media3 playback, Android 14–17 USB DAC bit-perfect support, synced AI lyrics, Google Drive streaming & folder playlists, and automatic cross-device Listening Log sync.",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}
