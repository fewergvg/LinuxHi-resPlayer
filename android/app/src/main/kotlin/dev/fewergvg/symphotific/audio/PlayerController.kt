package dev.fewergvg.symphotific.audio

import android.content.ComponentName
import android.content.Context
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.net.Uri
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import dev.fewergvg.symphotific.cloud.GoogleDriveSyncClient
import dev.fewergvg.symphotific.model.DownloadProgress
import dev.fewergvg.symphotific.model.Track
import dev.fewergvg.symphotific.model.UsbAudioStatus
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale
import kotlin.coroutines.resume

data class PlaybackUiState(
    val queue: List<Track> = emptyList(),
    val currentIndex: Int = -1,
    val playing: Boolean = false,
    val positionMs: Long = 0L,
    val durationMs: Long = 0L,
    val shuffle: Boolean = false,
    val repeatMode: Int = Player.REPEAT_MODE_OFF,
    val usbStatus: UsbAudioStatus = UsbAudioStatus(),
    val bufferingDrive: DownloadProgress? = null,
) {
    val currentTrack: Track? get() = queue.getOrNull(currentIndex)
}

class PlayerController(
    private val context: Context,
    private val scope: CoroutineScope,
    private val driveClient: GoogleDriveSyncClient,
    private val usbController: UsbBitPerfectController,
    private val usbBitPerfectEnabled: () -> Boolean,
    private val onTrackStartedForLog: (Track, UsbAudioStatus) -> Unit,
    private val onError: (String) -> Unit,
) {
    private val _state = MutableStateFlow(PlaybackUiState())
    val state: StateFlow<PlaybackUiState> = _state.asStateFlow()

    private var controller: MediaController? = null
    private var positionTickerJob: Job? = null
    private var playJob: Job? = null

    fun refreshUsbStatus(preferredSampleRate: Int? = _state.value.currentTrack?.sampleRate) {
        val status = usbController.probeAndApply(usbBitPerfectEnabled(), preferredSampleRate)
        _state.value = _state.value.copy(usbStatus = status)
    }

    private suspend fun ensureController(): MediaController {
        controller?.let { if (it.isConnected) return it }
        val token = SessionToken(context, ComponentName(context, SymphotificPlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        val ctrl = suspendCancellableCoroutine { cont ->
            future.addListener(
                {
                    runCatching { future.get() }
                        .onSuccess { if (cont.isActive) cont.resume(it) }
                        .onFailure { err -> if (cont.isActive) cont.cancel(err) }
                },
                ContextCompat.getMainExecutor(context),
            )
        }
        ctrl.addListener(object : Player.Listener {
            override fun onIsPlayingChanged(isPlaying: Boolean) {
                _state.value = _state.value.copy(playing = isPlaying)
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                val dur = ctrl.duration.takeIf { it > 0L } ?: _state.value.currentTrack?.durationMs ?: 0L
                _state.value = _state.value.copy(durationMs = dur)
                if (playbackState == Player.STATE_ENDED) {
                    playNext(autoAdvance = true)
                }
            }
        })
        controller = ctrl
        startPositionTicker()
        return ctrl
    }

    private fun startPositionTicker() {
        positionTickerJob?.cancel()
        positionTickerJob = scope.launch(Dispatchers.Main) {
            while (true) {
                val c = controller
                if (c != null && c.isConnected) {
                    val pos = c.currentPosition.coerceAtLeast(0L)
                    val dur = c.duration.takeIf { it > 0L } ?: _state.value.currentTrack?.durationMs ?: 0L
                    _state.value = _state.value.copy(
                        playing = c.isPlaying,
                        positionMs = pos,
                        durationMs = dur,
                    )
                }
                delay(120L)
            }
        }
    }

    fun playList(tracks: List<Track>, index: Int) {
        if (index !in tracks.indices) return
        _state.value = _state.value.copy(queue = tracks, currentIndex = index)
        playCurrentIndex(index)
    }

    fun appendToQueue(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        val cur = _state.value
        val updated = cur.queue + tracks
        _state.value = cur.copy(queue = updated)
        if (cur.currentIndex < 0) {
            playList(updated, 0)
        }
    }

    fun playNextInQueue(track: Track) {
        val cur = _state.value
        if (cur.queue.isEmpty()) {
            playList(listOf(track), 0)
            return
        }
        val insertAt = (cur.currentIndex + 1).coerceIn(0, cur.queue.size)
        val mutable = cur.queue.toMutableList()
        mutable.add(insertAt, track)
        _state.value = cur.copy(queue = mutable)
    }

    fun togglePause() {
        val c = controller ?: return
        if (c.isPlaying) c.pause() else c.play()
    }

    fun seekTo(ms: Long) {
        controller?.seekTo(ms.coerceAtLeast(0L))
        _state.value = _state.value.copy(positionMs = ms.coerceAtLeast(0L))
    }

    fun toggleShuffle() {
        _state.value = _state.value.copy(shuffle = !_state.value.shuffle)
    }

    fun cycleRepeat() {
        val next = when (_state.value.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
        _state.value = _state.value.copy(repeatMode = next)
    }

    fun playNext(autoAdvance: Boolean = false) {
        val st = _state.value
        val q = st.queue
        if (q.isEmpty()) return
        val nextIdx = when {
            autoAdvance && st.repeatMode == Player.REPEAT_MODE_ONE && st.currentIndex in q.indices -> st.currentIndex
            st.shuffle && q.size > 1 -> {
                var r = q.indices.random()
                if (r == st.currentIndex) r = (st.currentIndex + 1) % q.size
                r
            }
            st.currentIndex + 1 < q.size -> st.currentIndex + 1
            st.repeatMode == Player.REPEAT_MODE_ALL || !autoAdvance -> 0
            else -> -1
        }
        if (nextIdx in q.indices) {
            _state.value = st.copy(currentIndex = nextIdx)
            playCurrentIndex(nextIdx)
        }
    }

    fun playPrevious() {
        val st = _state.value
        val q = st.queue
        if (q.isEmpty()) return
        if (st.positionMs > 3000L) {
            seekTo(0L)
            return
        }
        val prevIdx = if (st.currentIndex - 1 < 0) q.lastIndex else st.currentIndex - 1
        _state.value = st.copy(currentIndex = prevIdx)
        playCurrentIndex(prevIdx)
    }

    private fun playCurrentIndex(index: Int) {
        playJob?.cancel()
        playJob = scope.launch {
            runCatching {
                val track = _state.value.queue.getOrNull(index) ?: return@launch
                var resolved = track
                val playbackUri: Uri = if (track.isDriveTrack) {
                    val rest = track.path.removePrefix("gdrive://")
                    val slash = rest.indexOf('/')
                    val fileId = if (slash >= 0) rest.substring(0, slash) else rest
                    val fileName = if (slash >= 0) rest.substring(slash + 1) else track.title
                    val file = driveClient.prepareTrackFile(fileId, fileName, track.fileSize) { prog ->
                        _state.value = _state.value.copy(bufferingDrive = prog)
                    }
                    _state.value = _state.value.copy(bufferingDrive = null)
                    resolved = probeLocalAudioMetadata(file, track)
                    val updatedQueue = _state.value.queue.toMutableList()
                    if (index in updatedQueue.indices) {
                        updatedQueue[index] = resolved
                        _state.value = _state.value.copy(queue = updatedQueue)
                    }
                    Uri.fromFile(file)
                } else {
                    resolved = probeLocalAudioMetadataIfNeeded(track)
                    if (resolved != track) {
                        val updatedQueue = _state.value.queue.toMutableList()
                        if (index in updatedQueue.indices) {
                            updatedQueue[index] = resolved
                            _state.value = _state.value.copy(queue = updatedQueue)
                        }
                    }
                    if (resolved.path.startsWith("content://") || resolved.path.startsWith("file://")) {
                        Uri.parse(resolved.path)
                    } else {
                        Uri.fromFile(File(resolved.path))
                    }
                }

                val usb = usbController.probeAndApply(usbBitPerfectEnabled(), resolved.sampleRate)
                _state.value = _state.value.copy(usbStatus = usb, durationMs = resolved.durationMs)

                val metaBuilder = MediaMetadata.Builder()
                    .setTitle(resolved.title)
                    .setArtist(resolved.artist)
                    .setAlbumTitle(resolved.album)
                resolved.coverUri?.let {
                    runCatching { metaBuilder.setArtworkUri(Uri.parse(it)) }
                }
                val item = MediaItem.Builder()
                    .setUri(playbackUri)
                    .setMediaMetadata(metaBuilder.build())
                    .build()

                withContext(Dispatchers.Main) {
                    val ctrl = ensureController()
                    ctrl.setMediaItem(item)
                    ctrl.prepare()
                    ctrl.play()
                }
                onTrackStartedForLog(resolved, usb)
            }.onFailure { e ->
                _state.value = _state.value.copy(bufferingDrive = null)
                onError("Playback failed: ${e.message ?: e.toString()}")
            }
        }
    }

    private suspend fun probeLocalAudioMetadata(file: File, base: Track): Track =
        withContext(Dispatchers.IO) {
            val retriever = MediaMetadataRetriever()
            var title = base.title
            var artist = base.artist
            var album = base.album
            var durationMs = base.durationMs
            var sampleRate = base.sampleRate
            runCatching {
                retriever.setDataSource(file.absolutePath)
                retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE)
                    ?.takeIf { it.isNotBlank() }?.let { title = it }
                retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST)
                    ?.takeIf { it.isNotBlank() }?.let { artist = it }
                retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM)
                    ?.takeIf { it.isNotBlank() }?.let { album = it }
                retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                    ?.toLongOrNull()?.takeIf { it > 0L }?.let { durationMs = it }
            }
            runCatching { retriever.release() }

            runCatching {
                val extractor = MediaExtractor()
                extractor.setDataSource(file.absolutePath)
                for (i in 0 until extractor.trackCount) {
                    val fmt = extractor.getTrackFormat(i)
                    val mime = fmt.getString(MediaFormat.KEY_MIME).orEmpty()
                    if (mime.startsWith("audio/") && fmt.containsKey(MediaFormat.KEY_SAMPLE_RATE)) {
                        sampleRate = fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                        break
                    }
                }
                extractor.release()
            }

            base.copy(
                path = file.absolutePath,
                title = title,
                artist = artist,
                album = album,
                albumArtist = artist,
                durationMs = durationMs,
                sampleRate = sampleRate,
                format = file.extension.uppercase(Locale.ROOT).ifBlank { base.format },
                fileSize = file.length(),
            )
        }

    private suspend fun probeLocalAudioMetadataIfNeeded(track: Track): Track =
        withContext(Dispatchers.IO) {
            if (track.sampleRate != null) return@withContext track
            val f = File(track.path)
            if (!f.isFile || !f.canRead()) return@withContext track
            var sr: Int? = null
            runCatching {
                val extractor = MediaExtractor()
                extractor.setDataSource(f.absolutePath)
                for (i in 0 until extractor.trackCount) {
                    val fmt = extractor.getTrackFormat(i)
                    val mime = fmt.getString(MediaFormat.KEY_MIME).orEmpty()
                    if (mime.startsWith("audio/") && fmt.containsKey(MediaFormat.KEY_SAMPLE_RATE)) {
                        sr = fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                        break
                    }
                }
                extractor.release()
            }
            if (sr != null) track.copy(sampleRate = sr) else track
        }

    fun release() {
        positionTickerJob?.cancel()
        playJob?.cancel()
        controller?.release()
        controller = null
    }
}
