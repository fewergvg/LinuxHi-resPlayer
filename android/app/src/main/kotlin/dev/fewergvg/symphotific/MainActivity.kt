package dev.fewergvg.symphotific

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.core.content.ContextCompat
import dev.fewergvg.symphotific.ui.SymphotificApp
import dev.fewergvg.symphotific.ui.SymphotificViewModel
import dev.fewergvg.symphotific.ui.theme.SymphotificAppTheme

class MainActivity : ComponentActivity() {
    private val viewModel: SymphotificViewModel by viewModels()
    private val hasAudioPermission = mutableStateOf(false)

    private val permLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) {
        hasAudioPermission.value = checkAudioPermission()
        if (hasAudioPermission.value) {
            viewModel.scanLocalLibrary()
        }
    }

    private val pickIconLauncher = registerForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri ->
        if (uri != null) {
            viewModel.setCustomIconFromUri(uri)
        }
    }

    private var pendingPlaylistCoverId: Long? = null
    private val pickPlaylistCoverLauncher = registerForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri ->
        val pid = pendingPlaylistCoverId
        pendingPlaylistCoverId = null
        if (uri != null && pid != null) {
            viewModel.setPlaylistCoverFromUri(pid, uri)
        }
    }

    private var pendingCanvasTrackPath: String? = null
    private val pickTrackCanvasLauncher = registerForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri ->
        val path = pendingCanvasTrackPath
        pendingCanvasTrackPath = null
        if (uri != null && path != null) {
            viewModel.setCustomTrackCanvasFromUri(path, uri)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        hasAudioPermission.value = checkAudioPermission()
        if (hasAudioPermission.value) {
            viewModel.scanLocalLibrary()
        } else {
            requestNeededPermissions()
        }

        enableEdgeToEdge()
        setContent {
            val settings by viewModel.settings.collectAsState()
            SymphotificAppTheme(mode = settings.theme) {
                SymphotificApp(
                    vm = viewModel,
                    hasMediaPermission = hasAudioPermission.value,
                    onRequestPermissions = { requestNeededPermissions() },
                    onPickCustomIcon = { pickIconLauncher.launch("image/*") },
                    onPickPlaylistCover = { pid ->
                        pendingPlaylistCoverId = pid
                        pickPlaylistCoverLauncher.launch("image/*")
                    },
                    onPickTrackCanvas = { path ->
                        pendingCanvasTrackPath = path
                        pickTrackCanvasLauncher.launch("image/*")
                    },
                )
            }
        }
    }

    override fun onResume() {
        super.onResume()
        viewModel.onAppResumed()
    }

    private fun checkAudioPermission(): Boolean {
        val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.READ_MEDIA_AUDIO
        } else {
            Manifest.permission.READ_EXTERNAL_STORAGE
        }
        return ContextCompat.checkSelfPermission(this, perm) == PackageManager.PERMISSION_GRANTED
    }

    private fun requestNeededPermissions() {
        val reqs = mutableListOf(
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                Manifest.permission.READ_MEDIA_AUDIO
            } else {
                Manifest.permission.READ_EXTERNAL_STORAGE
            }
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            reqs += Manifest.permission.POST_NOTIFICATIONS
        }
        permLauncher.launch(reqs.toTypedArray())
    }
}
