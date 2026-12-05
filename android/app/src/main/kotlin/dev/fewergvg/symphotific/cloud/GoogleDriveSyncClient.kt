package dev.fewergvg.symphotific.cloud

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Base64
import dev.fewergvg.symphotific.data.AppIconManager
import dev.fewergvg.symphotific.data.SettingsStore
import dev.fewergvg.symphotific.data.SymphotificDatabase
import dev.fewergvg.symphotific.model.AppSettings
import dev.fewergvg.symphotific.model.DownloadProgress
import dev.fewergvg.symphotific.model.DriveItem
import dev.fewergvg.symphotific.model.DriveStatus
import dev.fewergvg.symphotific.model.DriveSyncResult
import dev.fewergvg.symphotific.model.HomeLayoutConfig
import dev.fewergvg.symphotific.model.HomeSectionConfig
import dev.fewergvg.symphotific.model.ListeningLogEntry
import dev.fewergvg.symphotific.model.Playlist
import dev.fewergvg.symphotific.model.ThemeMode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStreamReader
import java.net.InetAddress
import java.net.ServerSocket
import java.net.SocketTimeoutException
import java.net.URLDecoder
import java.net.URLEncoder
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.ArrayDeque
import java.util.Locale
import java.util.concurrent.TimeUnit

data class GoogleClientCredentials(
    val clientId: String,
    val clientSecret: String,
)

data class PendingOAuthCode(
    val code: String,
    val verifier: String,
    val redirectUri: String,
    val clientId: String,
    val clientSecret: String,
)

sealed class OAuthConnectOutcome {
    data class Connected(val status: DriveStatus) : OAuthConnectOutcome()
    data class DeferredToForeground(val pending: PendingOAuthCode) : OAuthConnectOutcome()
}

data class CloudProfileSyncResult(
    val pulledSettings: Boolean,
    val pulledPlaylists: Int,
    val pulledIcon: Boolean,
    val pushed: Boolean,
    val syncedAt: Long,
    val fileName: String,
)

class GoogleDriveSyncClient(
    private val context: Context,
    private val settingsStore: SettingsStore,
    private val db: SymphotificDatabase,
) {
    private val http = OkHttpClient.Builder()
        .connectTimeout(25, TimeUnit.SECONDS)
        .readTimeout(120, TimeUnit.SECONDS)
        .writeTimeout(60, TimeUnit.SECONDS)
        .build()

    private val syncMutex = Mutex()
    private val downloadLocksGuard = Mutex()
    private val fileDownloadLocks = HashMap<String, Mutex>()

    private suspend fun lockForFile(safeId: String): Mutex = downloadLocksGuard.withLock {
        fileDownloadLocks.getOrPut(safeId) { Mutex() }
    }

    private fun audioCacheDir(): File = File(context.cacheDir, "gdrive_audio").apply { mkdirs() }

    fun getStatus(): DriveStatus {
        val tok = settingsStore.loadGoogleTokens()
        val hasOauthClient = tok.clientId.isNotBlank()
        val now = System.currentTimeMillis() / 1000L
        val hasValidAccess = !tok.accessToken.isNullOrBlank() &&
            (tok.tokenExpiresAt == null || tok.tokenExpiresAt > now + 30L)
        val connected = hasOauthClient && (!tok.refreshToken.isNullOrBlank() || hasValidAccess)
        val (_, totalBytes, count) = scanCachedFiles()
        return DriveStatus(
            connected = connected,
            hasOauthClient = hasOauthClient,
            userEmail = tok.userEmail,
            userName = tok.userName,
            lastSyncedAt = tok.lastSyncedAt,
            lastSyncedCount = tok.lastSyncedCount,
            cacheBytes = totalBytes,
            cachedFiles = count,
        )
    }

    fun disconnect(): DriveStatus {
        settingsStore.clearGoogleAuthOnly()
        return getStatus()
    }

    fun clearCache(): DriveStatus {
        audioCacheDir().deleteRecursively()
        return getStatus()
    }

    suspend fun connectOAuth(clientIdInput: String, clientSecretInput: String): OAuthConnectOutcome =
        withContext(Dispatchers.IO) {
            val saved = settingsStore.loadGoogleTokens()
            val cid = clientIdInput.trim().ifBlank { saved.clientId.trim() }
            val csec = clientSecretInput.trim().ifBlank {
                if (cid == saved.clientId.trim()) saved.clientSecret.trim() else ""
            }
            require(cid.isNotBlank()) { "Google OAuth Client ID is required." }

            val server = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
            server.soTimeout = 180_000
            try {
                val port = server.localPort
                val redirectUri = "http://127.0.0.1:$port/callback"
                val (verifier, challenge) = generatePkcePair()
                val stateBytes = ByteArray(16).also { SecureRandom().nextBytes(it) }
                val state = Base64.encodeToString(stateBytes, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)

                val scopes = "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file"
                val authUrl = "$GOOGLE_AUTH_URL?" + encodeForm(
                    listOf(
                        "client_id" to cid,
                        "redirect_uri" to redirectUri,
                        "response_type" to "code",
                        "scope" to scopes,
                        "access_type" to "offline",
                        "include_granted_scopes" to "true",
                        "prompt" to "select_account consent",
                        "code_challenge" to challenge,
                        "code_challenge_method" to "S256",
                        "state" to state,
                    )
                )

                val browserIntent = Intent(Intent.ACTION_VIEW, Uri.parse(authUrl)).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(browserIntent)

                val deadlineMs = System.currentTimeMillis() + 180_000L
                var matchedCallbackLine: String? = null
                var outcome: OAuthConnectOutcome? = null

                while (matchedCallbackLine == null) {
                    val remaining = (deadlineMs - System.currentTimeMillis()).toInt()
                    if (remaining <= 0) error("Timed out waiting for Google sign-in in browser (180s)")
                    server.soTimeout = remaining
                    val socket = try {
                        server.accept()
                    } catch (_: SocketTimeoutException) {
                        error("Timed out waiting for Google sign-in in browser (180s)")
                    }

                    socket.soTimeout = 10_000
                    try {
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        val first = reader.readLine().orEmpty()
                        // Drain remaining HTTP headers cleanly
                        while (true) {
                            val hdr = reader.readLine()
                            if (hdr.isNullOrEmpty()) break
                        }

                        if (first.isBlank()) {
                            continue
                        }

                        if (!isCallbackPath(first)) {
                            val noContent = "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            runCatching {
                                socket.getOutputStream().write(noContent.toByteArray())
                                socket.getOutputStream().flush()
                            }
                            continue
                        }

                        matchedCallbackLine = first
                        val (code, gotState) = try {
                            parseCallbackLine(first)
                        } catch (e: Throwable) {
                            writeHtmlResponse(
                                socket,
                                "400 Bad Request",
                                "Google Sign-In Failed",
                                e.message ?: "Authorization error",
                                isError = true,
                            )
                            throw e
                        }

                        if (gotState != state) {
                            writeHtmlResponse(
                                socket,
                                "400 Bad Request",
                                "Google Sign-In Failed",
                                "OAuth state mismatch — please try again.",
                                isError = true,
                            )
                            error("OAuth state mismatch — try connecting again.")
                        }

                        val pending = PendingOAuthCode(
                            code = code,
                            verifier = verifier,
                            redirectUri = redirectUri,
                            clientId = cid,
                            clientSecret = csec,
                        )

                        outcome = try {
                            val st = exchangeAuthCode(pending)
                            writeHtmlResponse(
                                socket,
                                "200 OK",
                                "Symphotific Signed In with Google",
                                "Account linked (${st.userEmail ?: "Google"}). Returning to Symphotific...",
                                isError = false,
                            )
                            OAuthConnectOutcome.Connected(st)
                        } catch (io: IOException) {
                            // Android 15-17 may restrict network while Chrome is in the foreground;
                            // complete exchange as soon as Symphotific returns to foreground in onResume().
                            writeHtmlResponse(
                                socket,
                                "200 OK",
                                "Google Authorization Received",
                                "Return to Symphotific to complete sign-in (${io.javaClass.simpleName}).",
                                isError = false,
                            )
                            OAuthConnectOutcome.DeferredToForeground(pending)
                        } catch (t: Throwable) {
                            writeHtmlResponse(
                                socket,
                                "400 Bad Request",
                                "Google Sign-In Failed",
                                t.message ?: "Token exchange failed",
                                isError = true,
                            )
                            throw t
                        }
                    } finally {
                        runCatching { socket.close() }
                    }
                }

                runCatching { bringAppToFront() }
                outcome ?: error("Google sign-in callback did not complete")
            } finally {
                runCatching { server.close() }
            }
        }

    suspend fun completePendingAuth(pending: PendingOAuthCode): DriveStatus =
        withContext(Dispatchers.IO) {
            exchangeAuthCode(pending)
        }

    private fun exchangeAuthCode(pending: PendingOAuthCode): DriveStatus {
        val saved = settingsStore.loadGoogleTokens()
        val formPairs = mutableListOf(
            "code" to pending.code,
            "client_id" to pending.clientId,
            "redirect_uri" to pending.redirectUri,
            "grant_type" to "authorization_code",
            "code_verifier" to pending.verifier,
        )
        if (pending.clientSecret.isNotBlank()) {
            formPairs += "client_secret" to pending.clientSecret
        }

        val tokBody = encodeForm(formPairs)
            .toRequestBody("application/x-www-form-urlencoded".toMediaType())
        val tokReq = Request.Builder()
            .url(GOOGLE_TOKEN_URL)
            .header("User-Agent", USER_AGENT)
            .post(tokBody)
            .build()

        val tokJson = http.newCall(tokReq).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) error(formatGoogleError(resp.code, body))
            JSONObject(body)
        }

        val accessToken = tokJson.optString("access_token")
        require(accessToken.isNotBlank()) { "Google did not return an access_token" }
        val refreshToken = tokJson.optString("refresh_token").takeIf { it.isNotBlank() }
            ?: saved.refreshToken
        val expiresIn = tokJson.optLong("expires_in", 3600L)

        var email: String? = saved.userEmail
        var name: String? = saved.userName
        runCatching {
            val aboutReq = Request.Builder()
                .url("$DRIVE_API_BASE/about?fields=user(displayName,emailAddress)")
                .header("Authorization", "Bearer $accessToken")
                .header("User-Agent", USER_AGENT)
                .build()
            http.newCall(aboutReq).execute().use { r ->
                if (r.isSuccessful) {
                    val userObj = JSONObject(r.body?.string().orEmpty()).optJSONObject("user")
                    if (userObj != null) {
                        name = userObj.optString("displayName").takeIf { it.isNotBlank() } ?: name
                        email = userObj.optString("emailAddress").takeIf { it.isNotBlank() } ?: email
                    }
                }
            }
        }

        settingsStore.saveGoogleTokens(
            saved.copy(
                clientId = pending.clientId,
                clientSecret = pending.clientSecret,
                accessToken = accessToken,
                refreshToken = refreshToken,
                tokenExpiresAt = (System.currentTimeMillis() / 1000L) + expiresIn,
                userEmail = email,
                userName = name,
            )
        )
        val curSettings = settingsStore.loadSettings()
        settingsStore.saveSettings(
            curSettings.copy(
                gdriveClientId = pending.clientId,
                gdriveClientSecret = pending.clientSecret,
            )
        )
        val st = getStatus()
        check(st.connected) { "Token saved but Google session could not be marked active." }
        return st
    }

    private fun bringAppToFront() {
        val intent = context.packageManager.getLaunchIntentForPackage(context.packageName)?.apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        } ?: return
        context.startActivity(intent)
    }

    private fun writeHtmlResponse(
        socket: java.net.Socket,
        statusLine: String,
        heading: String,
        subtitle: String,
        isError: Boolean,
    ) {
        val color = if (isError) "#fca5a5" else "#eef0f8"
        val html = "<html><body style='font-family:sans-serif;background:#0f1117;color:$color;display:grid;place-items:center;height:100vh;margin:0;padding:24px'><div style='text-align:center'><h2>$heading</h2><p>$subtitle</p></div></body></html>"
        val resp = "HTTP/1.1 $statusLine\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: ${html.toByteArray().size}\r\nConnection: close\r\n\r\n$html"
        runCatching {
            socket.getOutputStream().write(resp.toByteArray())
            socket.getOutputStream().flush()
        }
    }

    private suspend fun ensureAccessToken(): String = withContext(Dispatchers.IO) {
        val tok = settingsStore.loadGoogleTokens()
        val now = System.currentTimeMillis() / 1000L
        if (!tok.accessToken.isNullOrBlank() && (tok.tokenExpiresAt == null || tok.tokenExpiresAt > now + 30L)) {
            return@withContext tok.accessToken
        }

        val refresh = tok.refreshToken?.takeIf { it.isNotBlank() }
            ?: error("Google account is not signed in. Sign in from Drive or Settings.")
        val cid = tok.clientId.trim().takeIf { it.isNotBlank() }
            ?: error("Google OAuth Client ID is missing.")

        val pairs = mutableListOf(
            "client_id" to cid,
            "refresh_token" to refresh,
            "grant_type" to "refresh_token",
        )
        if (tok.clientSecret.isNotBlank()) pairs += "client_secret" to tok.clientSecret.trim()

        val req = Request.Builder()
            .url(GOOGLE_TOKEN_URL)
            .header("User-Agent", USER_AGENT)
            .post(encodeForm(pairs).toRequestBody("application/x-www-form-urlencoded".toMediaType()))
            .build()

        val json = http.newCall(req).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) error(formatGoogleError(resp.code, body))
            JSONObject(body)
        }

        val newAccess = json.optString("access_token")
        require(newAccess.isNotBlank()) { "No access_token in refresh response" }
        val expiresIn = json.optLong("expires_in", 3600L)
        settingsStore.saveGoogleTokens(
            tok.copy(accessToken = newAccess, tokenExpiresAt = (System.currentTimeMillis() / 1000L) + expiresIn)
        )
        newAccess
    }

    private suspend fun listQueryAllPages(token: String, qStr: String, maxPages: Int): List<JSONObject> =
        withContext(Dispatchers.IO) {
            val all = ArrayList<JSONObject>()
            var pageToken: String? = null
            repeat(maxPages.coerceAtLeast(1)) {
                val url = buildString {
                    append("$DRIVE_API_BASE/files?pageSize=1000")
                    append("&fields=").append(urlEnc("nextPageToken,files(id,name,mimeType,size,modifiedTime)"))
                    append("&supportsAllDrives=true&includeItemsFromAllDrives=true")
                    append("&orderBy=").append(urlEnc("folder,name_natural"))
                    append("&q=").append(urlEnc(qStr))
                    if (!pageToken.isNullOrBlank()) {
                        append("&pageToken=").append(urlEnc(pageToken!!))
                    }
                }
                val req = Request.Builder()
                    .url(url)
                    .header("Authorization", "Bearer $token")
                    .header("User-Agent", USER_AGENT)
                    .build()
                val json = http.newCall(req).execute().use { resp ->
                    val body = resp.body?.string().orEmpty()
                    if (!resp.isSuccessful) error(formatGoogleError(resp.code, body))
                    JSONObject(body)
                }
                val arr = json.optJSONArray("files") ?: JSONArray()
                for (i in 0 until arr.length()) {
                    arr.optJSONObject(i)?.let { all += it }
                }
                val next = json.optString("nextPageToken")
                if (next.isBlank()) return@withContext all
                pageToken = next
            }
            all
        }

    suspend fun listFiles(folderId: String = "root", search: String? = null): List<DriveItem> {
        val token = ensureAccessToken()
        val term = search?.trim().orEmpty()
        val qStr = if (term.isNotEmpty()) {
            val escaped = term.replace("\\", "\\\\").replace("'", "\\'")
            "trashed = false and name contains '$escaped'"
        } else {
            val parent = folderId.trim().ifBlank { "root" }.replace("'", "\\'")
            "'$parent' in parents and trashed = false"
        }

        val (cachedMap, _, _) = scanCachedFiles()
        return listQueryAllPages(token, qStr, maxPages = 5)
            .mapNotNull { obj -> toDriveItemIfSupported(obj, cachedMap) }
            .sortedWith(compareByDescending<DriveItem> { it.isFolder }.thenBy { it.name.lowercase(Locale.ROOT) })
    }

    suspend fun listFolderAudioRecursive(folderId: String): List<DriveItem> {
        val token = ensureAccessToken()
        val (cachedMap, _, _) = scanCachedFiles()
        val queue = ArrayDeque<String>()
        val visited = HashSet<String>()
        val start = folderId.trim().ifBlank { "root" }
        queue.addLast(start)
        visited.add(start)

        val collected = ArrayList<DriveItem>()
        var scanned = 0
        while (queue.isNotEmpty() && scanned < 500 && collected.size < 10_000) {
            val fid = queue.removeFirst()
            scanned++
            val esc = fid.replace("\\", "\\\\").replace("'", "\\'")
            val raw = listQueryAllPages(token, "'$esc' in parents and trashed = false", maxPages = 10)
            val subfolders = ArrayList<Pair<String, String>>()
            val tracks = ArrayList<DriveItem>()

            for (obj in raw) {
                val mime = obj.optString("mimeType", "")
                val name = obj.optString("name", "")
                val id = obj.optString("id", "")
                if (mime == DRIVE_FOLDER_MIME) {
                    if (id.isNotBlank()) subfolders += id to name
                } else if (isSupportedAudioDriveItem(name, mime)) {
                    toDriveItemIfSupported(obj, cachedMap)?.let { tracks += it }
                }
            }

            subfolders.sortBy { it.second.lowercase(Locale.ROOT) }
            tracks.sortBy { it.name.lowercase(Locale.ROOT) }
            for (t in tracks) {
                if (collected.size >= 10_000) break
                collected += t
            }
            for ((subId, _) in subfolders) {
                if (visited.size >= 500) break
                if (visited.add(subId)) queue.addLast(subId)
            }
        }
        return collected
    }

    suspend fun prepareTrackFile(
        fileId: String,
        fileName: String,
        sizeHint: Long = 0L,
        onProgress: ((DownloadProgress) -> Unit)? = null,
    ): File = withContext(Dispatchers.IO) {
        val safeId = sanitizeId(fileId)
        val fileLock = lockForFile(safeId)
        fileLock.withLock {
            val dir = audioCacheDir()
            val (existingMap, _, _) = scanCachedFiles()
            val ext = File(fileName).extension.filter { it.isLetterOrDigit() }.lowercase(Locale.ROOT)
                .ifBlank { "audio" }
            val target = existingMap[safeId] ?: File(dir, "$safeId.$ext")

            if (target.isFile && target.length() > 0L) {
                return@withLock target
            }

            val token = ensureAccessToken()
            val url = "$DRIVE_API_BASE/files/$fileId?alt=media&supportsAllDrives=true"
            val req = Request.Builder()
                .url(url)
                .header("Authorization", "Bearer $token")
                .header("User-Agent", USER_AGENT)
                .build()

            val partFile = File(dir, "$safeId.part")
            try {
                http.newCall(req).execute().use { resp ->
                    val body = resp.body ?: error("Empty Google Drive response")
                    if (!resp.isSuccessful) error(formatGoogleError(resp.code, body.string()))
                    val total = body.contentLength().takeIf { it > 0L } ?: sizeHint
                    var downloaded = 0L
                    var lastNotify = 0L

                    onProgress?.invoke(DownloadProgress(fileId, fileName, 0L, total))
                    body.byteStream().use { input ->
                        FileOutputStream(partFile).use { out ->
                            val buf = ByteArray(32 * 1024)
                            while (true) {
                                val read = input.read(buf)
                                if (read < 0) break
                                out.write(buf, 0, read)
                                downloaded += read
                                val now = System.currentTimeMillis()
                                if (now - lastNotify >= 120L) {
                                    onProgress?.invoke(DownloadProgress(fileId, fileName, downloaded, total))
                                    lastNotify = now
                                }
                            }
                        }
                    }
                    onProgress?.invoke(DownloadProgress(fileId, fileName, downloaded, maxOf(total, downloaded)))
                }

                if (target.exists()) target.delete()
                check(partFile.renameTo(target)) { "Failed finalizing cached audio file" }
                pruneCacheIfNeeded(settingsStore.loadSettings().gdriveMaxCacheMb, target)
                target
            } catch (t: Throwable) {
                runCatching { partFile.delete() }
                throw t
            }
        }
    }

    suspend fun syncListeningLog(): DriveSyncResult = syncMutex.withLock {
        withContext(Dispatchers.IO) {
            val token = ensureAccessToken()
            val folderId = findOrCreateBackupFolder(token)
            val existingFileId = findExistingBackupFileId(token, folderId)

            var pulled = 0
            var remoteEntries: List<ListeningLogEntry> = emptyList()
            var downloadedRemote = false

            if (!existingFileId.isNullOrBlank()) {
                val dlReq = Request.Builder()
                    .url("$DRIVE_API_BASE/files/$existingFileId?alt=media")
                    .header("Authorization", "Bearer $token")
                    .header("User-Agent", USER_AGENT)
                    .build()
                http.newCall(dlReq).execute().use { resp ->
                    val body = resp.body?.string().orEmpty()
                    if (!resp.isSuccessful) error(formatGoogleError(resp.code, body))
                    runCatching { SymphotificDatabase.parseListeningLogJson(body) }
                        .onSuccess { parsed ->
                            remoteEntries = parsed
                            downloadedRemote = true
                            if (parsed.isNotEmpty()) {
                                pulled = db.mergeListeningLogEntries(parsed).first
                            }
                        }
                }
            }

            val localEntries = db.getListeningLog(limit = 50_000)
            val missingOnRemote = if (existingFileId.isNullOrBlank() || !downloadedRemote) {
                localEntries.size
            } else {
                SymphotificDatabase.countEntriesMissingFromRemote(localEntries, remoteEntries)
            }

            var pushed = 0
            var finalFileId = existingFileId ?: ""
            if (existingFileId.isNullOrBlank() || !downloadedRemote || missingOnRemote > 0) {
                finalFileId = uploadSyncFile(token, folderId, existingFileId, localEntries)
                pushed = missingOnRemote
            }

            val nowSecs = System.currentTimeMillis() / 1000L
            val cur = settingsStore.loadGoogleTokens()
            settingsStore.saveGoogleTokens(
                cur.copy(
                    backupFolderId = folderId,
                    backupFileId = finalFileId.takeIf { it.isNotBlank() } ?: cur.backupFileId,
                    lastSyncedAt = nowSecs,
                    lastSyncedCount = localEntries.size,
                )
            )

            DriveSyncResult(
                pulled = pulled,
                pushed = pushed,
                total = localEntries.size,
                syncedAt = nowSecs,
                fileName = BACKUP_FILE_NAME,
            )
        }
    }

    suspend fun syncCloudProfile(): CloudProfileSyncResult = syncMutex.withLock {
        withContext(Dispatchers.IO) {
            val token = ensureAccessToken()
            val folderId = findOrCreateBackupFolder(token)
            val existingFileId = findExistingFileByNames(
                token = token,
                folderId = folderId,
                savedId = settingsStore.loadGoogleTokens().profileFileId,
                names = listOf(PROFILE_SYNC_FILE_NAME),
            )

            var remoteJson: JSONObject? = null
            if (!existingFileId.isNullOrBlank()) {
                val dlReq = Request.Builder()
                    .url("$DRIVE_API_BASE/files/$existingFileId?alt=media")
                    .header("Authorization", "Bearer $token")
                    .header("User-Agent", USER_AGENT)
                    .build()
                http.newCall(dlReq).execute().use { resp ->
                    if (resp.isSuccessful) {
                        val raw = resp.body?.string().orEmpty()
                        runCatching { JSONObject(raw) }.onSuccess { remoteJson = it }
                    }
                }
            }

            val localSettings = settingsStore.loadSettings()
            val localTokens = settingsStore.loadGoogleTokens()
            val localUpdatedAt = localTokens.profileUpdatedAt
            val remoteUpdatedAt = remoteJson?.optLong("updatedAt", 0L) ?: 0L
            val remoteNewer = localUpdatedAt == 0L || remoteUpdatedAt > localUpdatedAt

            var nextSettings = localSettings
            var pulledSettings = false
            var pulledPlaylists = 0
            var pulledIcon = false

            val rJson = remoteJson
            if (rJson != null) {
                val (mergedSettings, sChanged) = mergeRemoteProfileIntoSettings(localSettings, localUpdatedAt, rJson)
                nextSettings = mergedSettings
                pulledSettings = sChanged

                // Custom app icon restore
                val remoteIconB64 = rJson.optString("customAppIconPngBase64", "").trim()
                if (remoteIconB64.isNotEmpty()) {
                    val localIconPath = nextSettings.customIconPath
                    val localIconMissing = localIconPath.isNullOrBlank() || !File(localIconPath).isFile
                    if (localIconMissing || remoteNewer) {
                        runCatching {
                            val bytes = Base64.decode(remoteIconB64, Base64.DEFAULT)
                            val saved = AppIconManager.saveCustomIconBytes(context, bytes)
                            nextSettings = nextSettings.copy(customIconPath = saved.absolutePath)
                            pulledIcon = true
                            pulledSettings = true
                        }
                    }
                }

                // Playlists & covers merge
                val remotePls = rJson.optJSONArray("playlists")
                if (remotePls != null && remotePls.length() > 0) {
                    val localPls = db.getPlaylists().toMutableList()
                    for (i in 0 until remotePls.length()) {
                        val rpl = remotePls.optJSONObject(i) ?: continue
                        val name = rpl.optString("name", "").trim()
                        if (name.isEmpty()) continue
                        val desc = rpl.optString("description", "")
                        val key = name.lowercase(Locale.ROOT)
                        var targetPl = localPls.firstOrNull { it.name.trim().lowercase(Locale.ROOT) == key }
                        if (targetPl == null) {
                            targetPl = db.createPlaylist(name, desc)
                            localPls += targetPl
                            pulledPlaylists++
                        }

                        val existingSet = targetPl.trackPaths.toHashSet()
                        val tracksArr = rpl.optJSONArray("trackPaths")
                        val toAdd = ArrayList<String>()
                        if (tracksArr != null) {
                            for (j in 0 until tracksArr.length()) {
                                val p = tracksArr.optString(j, "")
                                if (p.isNotBlank() && !existingSet.contains(p)) {
                                    toAdd += p
                                }
                            }
                        }
                        if (toAdd.isNotEmpty()) {
                            db.addTracksToPlaylist(targetPl.id, toAdd)
                        }

                        val coverB64 = rpl.optString("coverPngBase64", "").trim()
                        if (coverB64.isNotEmpty()) {
                            val existingCover = targetPl.coverPath
                            val needCover = existingCover.isNullOrBlank() || !File(existingCover).isFile || remoteNewer
                            if (needCover) {
                                runCatching {
                                    val bytes = Base64.decode(coverB64, Base64.DEFAULT)
                                    val saved = AppIconManager.savePlaylistCoverBytes(context, targetPl.id, bytes)
                                    db.updatePlaylistCover(targetPl.id, saved.absolutePath)
                                }
                            }
                        }
                    }
                }

                // Favorites union merge
                val favArr = rJson.optJSONArray("favorites")
                if (favArr != null && favArr.length() > 0) {
                    val incomingFavs = ArrayList<String>(favArr.length())
                    for (i in 0 until favArr.length()) {
                        val p = favArr.optString(i, "")
                        if (p.isNotBlank()) incomingFavs += p
                    }
                    db.markFavorites(incomingFavs)
                }

                // Resolve pinnedPlaylistNames -> pinnedPlaylistIds when remote is newer
                val rh = rJson.optJSONObject("settings")?.optJSONObject("homeLayout")
                if (remoteNewer && rh != null && rh.has("pinnedPlaylistNames")) {
                    val pinnedNamesArr = rh.optJSONArray("pinnedPlaylistNames")
                    val latestPls = db.getPlaylists()
                    val byName = latestPls.associateBy { it.name.trim().lowercase(Locale.ROOT) }
                    val resolvedIds = ArrayList<Long>()
                    if (pinnedNamesArr != null) {
                        for (i in 0 until pinnedNamesArr.length()) {
                            val n = pinnedNamesArr.optString(i, "").trim().lowercase(Locale.ROOT)
                            byName[n]?.let { resolvedIds += it.id }
                        }
                    }
                    val curHome = SettingsStore.decodeHomeLayout(nextSettings.homeLayoutJson)
                    val updatedHome = curHome.copy(pinnedPlaylistIds = resolvedIds)
                    nextSettings = nextSettings.copy(homeLayoutJson = SettingsStore.encodeHomeLayout(updatedHome))
                    pulledSettings = true
                }
            }

            settingsStore.saveSettings(nextSettings)

            val finalPlaylists = db.getPlaylists()
            val mergedFavs = LinkedHashSet<String>(db.getFavoritePaths())
            rJson?.optJSONArray("favorites")?.let { arr ->
                for (i in 0 until arr.length()) {
                    val p = arr.optString(i, "")
                    if (p.isNotBlank()) mergedFavs += p
                }
            }

            val rSettings = rJson?.optJSONObject("settings")
            val rGemKey = rSettings?.optJSONObject("gemini")?.optString("apiKey", "")?.trim().orEmpty()
            val rSpId = rSettings?.optJSONObject("spotifyCanvas")?.optString("clientId", "")?.trim().orEmpty()
            val rSpSec = rSettings?.optJSONObject("spotifyCanvas")?.optString("clientSecret", "")?.trim().orEmpty()
            val rPlCount = rJson?.optJSONArray("playlists")?.length() ?: 0
            val rFavCount = rJson?.optJSONArray("favorites")?.length() ?: 0
            val rHasIcon = !rJson?.optString("customAppIconPngBase64", "").isNullOrBlank()
            val localIconB64 = encodeSmallFileBase64(nextSettings.customIconPath)
                ?: rJson?.optString("customAppIconPngBase64", "")?.takeIf { it.isNotBlank() }

            val shouldPush = rJson == null ||
                localUpdatedAt > remoteUpdatedAt ||
                (rGemKey.isEmpty() && nextSettings.geminiApiKey.isNotBlank()) ||
                (rSpId.isEmpty() && nextSettings.spotifyClientId.isNotBlank()) ||
                (rSpSec.isEmpty() && nextSettings.spotifyClientSecret.isNotBlank()) ||
                finalPlaylists.size > rPlCount ||
                mergedFavs.size > rFavCount ||
                (!rHasIcon && !localIconB64.isNullOrBlank())

            val nowSecs = System.currentTimeMillis() / 1000L
            val docUpdatedAt = if (localUpdatedAt > remoteUpdatedAt) localUpdatedAt else maxOf(remoteUpdatedAt, nowSecs)

            var finalProfileId = existingFileId ?: ""
            var pushed = false
            if (shouldPush) {
                val payload = buildCloudProfileJson(
                    settings = nextSettings,
                    playlists = finalPlaylists,
                    favorites = mergedFavs.toList(),
                    customIconB64 = localIconB64,
                    existingRemoteJson = rJson,
                    updatedAt = docUpdatedAt,
                )
                finalProfileId = uploadDriveJsonFile(
                    token = token,
                    folderId = folderId,
                    existingFileId = existingFileId,
                    fileName = PROFILE_SYNC_FILE_NAME,
                    payloadJson = payload.toString(2),
                )
                pushed = true
            }

            val curTok = settingsStore.loadGoogleTokens()
            settingsStore.saveGoogleTokens(
                curTok.copy(
                    backupFolderId = folderId,
                    profileFileId = finalProfileId.takeIf { it.isNotBlank() } ?: curTok.profileFileId,
                    profileUpdatedAt = maxOf(docUpdatedAt, curTok.profileUpdatedAt),
                )
            )

            CloudProfileSyncResult(
                pulledSettings = pulledSettings,
                pulledPlaylists = pulledPlaylists,
                pulledIcon = pulledIcon,
                pushed = pushed,
                syncedAt = nowSecs,
                fileName = PROFILE_SYNC_FILE_NAME,
            )
        }
    }

    private fun encodeSmallFileBase64(path: String?): String? {
        if (path.isNullOrBlank()) return null
        val f = File(path)
        if (!f.isFile) return null
        val len = f.length()
        if (len <= 0L || len > MAX_SYNC_IMAGE_BYTES) return null
        return runCatching { Base64.encodeToString(f.readBytes(), Base64.NO_WRAP) }.getOrNull()
    }

    private fun buildCloudProfileJson(
        settings: AppSettings,
        playlists: List<Playlist>,
        favorites: List<String>,
        customIconB64: String?,
        existingRemoteJson: JSONObject?,
        updatedAt: Long,
    ): JSONObject {
        val homeCfg = SettingsStore.decodeHomeLayout(settings.homeLayoutJson)
        val idToName = playlists.associate { it.id to it.name }
        val pinnedNamesArr = JSONArray().apply {
            homeCfg.pinnedPlaylistIds.mapNotNull { idToName[it] }.forEach { put(it) }
        }
        val sectionsArr = JSONArray().apply {
            homeCfg.sections.forEach { sec ->
                put(JSONObject().put("id", sec.id).put("visible", sec.visible))
            }
        }
        val remoteHomeObj = existingRemoteJson?.optJSONObject("settings")?.optJSONObject("homeLayout")
        val homeObj = JSONObject().apply {
            put("sections", sectionsArr)
            put("pinnedPlaylistNames", pinnedNamesArr)
            put("customHeading", homeCfg.customHeading)
            put("showHeroStats", homeCfg.showHeroStats)
            put("compactCards", remoteHomeObj?.optBoolean("compactCards", false) ?: false)
        }

        val remoteGemini = existingRemoteJson?.optJSONObject("settings")?.optJSONObject("gemini")
        val geminiObj = JSONObject().apply {
            put("enabled", settings.geminiEnabled)
            put("apiKey", settings.geminiApiKey)
            put("model", settings.geminiModel)
            put("targetLanguage", settings.geminiTargetLanguage)
            put("showRomanization", settings.showRomanization)
            put("showTranslation", settings.showTranslation)
            put("autoGenerate", settings.autoGenerateAiLyrics)
            if (settings.geminiApiKey.isBlank() && remoteGemini != null) {
                val rk = remoteGemini.optString("apiKey", "")
                if (rk.isNotBlank()) put("apiKey", rk)
            }
        }

        val remoteSpotify = existingRemoteJson?.optJSONObject("settings")?.optJSONObject("spotifyCanvas")
        val spotifyObj = JSONObject().apply {
            put("enabled", settings.canvasEnabled)
            put("clientId", settings.spotifyClientId)
            put("clientSecret", settings.spotifyClientSecret)
            put("style", settings.canvasStyle)
            put("intensity", remoteSpotify?.optDouble("intensity", 0.75) ?: 0.75)
            put("showVisualizer", settings.canvasShowVisualizer)
            put("preferSpotifyArt", settings.canvasPreferSpotifyArt)
        }

        val settingsObj = JSONObject().apply {
            put("theme", settings.theme.name.lowercase(Locale.ROOT))
            put("autoCheckUpdates", settings.autoCheckUpdates)
            put("gdriveAutoSyncLog", settings.gdriveAutoSyncLog)
            put("gdriveMaxCacheMb", settings.gdriveMaxCacheMb)
            put("gdrivePreloadCount", settings.gdrivePreloadCount.coerceIn(0, 10))
            put("gemini", geminiObj)
            put("spotifyCanvas", spotifyObj)
            existingRemoteJson?.optJSONObject("settings")?.optJSONObject("lastfm")?.let {
                put("lastfm", it)
            }
            put("homeLayout", homeObj)
        }

        val playlistsArr = JSONArray().apply {
            playlists.forEach { pl ->
                put(JSONObject().apply {
                    put("name", pl.name)
                    put("description", pl.description)
                    put("createdAt", pl.createdAt)
                    put("trackPaths", JSONArray().apply { pl.trackPaths.forEach { put(it) } })
                    val covB64 = encodeSmallFileBase64(pl.coverPath)
                    if (covB64 != null) put("coverPngBase64", covB64)
                })
            }
        }

        return JSONObject().apply {
            put("app", "Symphotific")
            put("developer", "fewergvg")
            put("schemaVersion", 1)
            put("updatedAt", updatedAt)
            put("settings", settingsObj)
            put("favorites", JSONArray().apply { favorites.forEach { put(it) } })
            put("playlists", playlistsArr)
            if (!customIconB64.isNullOrBlank()) {
                put("customAppIconPngBase64", customIconB64)
            }
        }
    }

    private suspend fun findExistingFileByNames(
        token: String,
        folderId: String,
        savedId: String?,
        names: List<String>,
    ): String? {
        savedId?.takeIf { it.isNotBlank() }?.let { fid ->
            val req = Request.Builder()
                .url("$DRIVE_API_BASE/files/$fid?fields=id,trashed")
                .header("Authorization", "Bearer $token")
                .header("User-Agent", USER_AGENT)
                .build()
            runCatching {
                http.newCall(req).execute().use { r ->
                    if (r.isSuccessful) {
                        val v = JSONObject(r.body?.string().orEmpty())
                        if (!v.optBoolean("trashed", false)) return fid
                    }
                }
            }
        }
        for (name in names) {
            val inFolder = listQueryAllPages(token, "name = '$name' and '$folderId' in parents and trashed = false", 1)
                .firstOrNull()?.optString("id")
            if (!inFolder.isNullOrBlank()) return inFolder
            val anywhere = listQueryAllPages(token, "name = '$name' and trashed = false", 1)
                .firstOrNull()?.optString("id")
            if (!anywhere.isNullOrBlank()) return anywhere
        }
        return null
    }

    private fun uploadDriveJsonFile(
        token: String,
        folderId: String,
        existingFileId: String?,
        fileName: String,
        payloadJson: String,
    ): String {
        val boundary = "symphotific_android_json_boundary"
        val isPatch = !existingFileId.isNullOrBlank()
        val url = if (isPatch) {
            "$DRIVE_UPLOAD_BASE/files/$existingFileId?uploadType=multipart"
        } else {
            "$DRIVE_UPLOAD_BASE/files?uploadType=multipart"
        }
        val metaJson = JSONObject().apply {
            put("name", fileName)
            if (!isPatch) put("parents", JSONArray().put(folderId))
        }.toString()

        val multipartPayload = buildString {
            append("--$boundary\r\n")
            append("Content-Type: application/json; charset=UTF-8\r\n\r\n")
            append(metaJson)
            append("\r\n--$boundary\r\n")
            append("Content-Type: application/json\r\n\r\n")
            append(payloadJson)
            append("\r\n--$boundary--")
        }

        val reqBuilder = Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
            .header("User-Agent", USER_AGENT)
            .header("Content-Type", "multipart/related; boundary=$boundary")

        val body = multipartPayload.toRequestBody("multipart/related; boundary=$boundary".toMediaType())
        val req = if (isPatch) reqBuilder.patch(body).build() else reqBuilder.post(body).build()

        http.newCall(req).execute().use { r ->
            val respText = r.body?.string().orEmpty()
            if (!r.isSuccessful) error(formatGoogleError(r.code, respText))
            return JSONObject(respText).optString("id").takeIf { it.isNotBlank() }
                ?: existingFileId.orEmpty()
        }
    }

    private suspend fun findOrCreateBackupFolder(token: String): String {
        val saved = settingsStore.loadGoogleTokens()
        saved.backupFolderId?.takeIf { it.isNotBlank() }?.let { fid ->
            val req = Request.Builder()
                .url("$DRIVE_API_BASE/files/$fid?fields=id,trashed")
                .header("Authorization", "Bearer $token")
                .header("User-Agent", USER_AGENT)
                .build()
            runCatching {
                http.newCall(req).execute().use { r ->
                    if (r.isSuccessful) {
                        val v = JSONObject(r.body?.string().orEmpty())
                        if (!v.optBoolean("trashed", false)) return fid
                    }
                }
            }
        }

        for (name in listOf(BACKUP_FOLDER_NAME, LEGACY_BACKUP_FOLDER_NAME)) {
            val q = "name = '$name' and mimeType = '$DRIVE_FOLDER_MIME' and trashed = false"
            val found = listQueryAllPages(token, q, maxPages = 1).firstOrNull()?.optString("id")
            if (!found.isNullOrBlank()) return found
        }

        val createBody = JSONObject()
            .put("name", BACKUP_FOLDER_NAME)
            .put("mimeType", DRIVE_FOLDER_MIME)
            .toString()
            .toRequestBody("application/json; charset=UTF-8".toMediaType())
        val createReq = Request.Builder()
            .url("$DRIVE_API_BASE/files")
            .header("Authorization", "Bearer $token")
            .header("User-Agent", USER_AGENT)
            .post(createBody)
            .build()
        http.newCall(createReq).execute().use { r ->
            val body = r.body?.string().orEmpty()
            if (!r.isSuccessful) error(formatGoogleError(r.code, body))
            return JSONObject(body).getString("id")
        }
    }

    private suspend fun findExistingBackupFileId(token: String, folderId: String): String? {
        val saved = settingsStore.loadGoogleTokens()
        saved.backupFileId?.takeIf { it.isNotBlank() }?.let { fid ->
            val req = Request.Builder()
                .url("$DRIVE_API_BASE/files/$fid?fields=id,trashed")
                .header("Authorization", "Bearer $token")
                .header("User-Agent", USER_AGENT)
                .build()
            runCatching {
                http.newCall(req).execute().use { r ->
                    if (r.isSuccessful) {
                        val v = JSONObject(r.body?.string().orEmpty())
                        if (!v.optBoolean("trashed", false)) return fid
                    }
                }
            }
        }

        for (name in listOf(BACKUP_FILE_NAME, LEGACY_BACKUP_FILE_NAME)) {
            val inFolder = listQueryAllPages(token, "name = '$name' and '$folderId' in parents and trashed = false", 1)
                .firstOrNull()?.optString("id")
            if (!inFolder.isNullOrBlank()) return inFolder
            val anywhere = listQueryAllPages(token, "name = '$name' and trashed = false", 1)
                .firstOrNull()?.optString("id")
            if (!anywhere.isNullOrBlank()) return anywhere
        }
        return null
    }

    private fun uploadSyncFile(
        token: String,
        folderId: String,
        existingFileId: String?,
        entries: List<ListeningLogEntry>,
    ): String {
        val payloadJson = SymphotificDatabase.exportListeningLog(entries, "json")
        val boundary = "symphotific_android_sync_boundary"
        val isPatch = !existingFileId.isNullOrBlank()
        val url = if (isPatch) {
            "$DRIVE_UPLOAD_BASE/files/$existingFileId?uploadType=multipart"
        } else {
            "$DRIVE_UPLOAD_BASE/files?uploadType=multipart"
        }
        val metaJson = JSONObject().apply {
            put("name", BACKUP_FILE_NAME)
            if (!isPatch) put("parents", JSONArray().put(folderId))
        }.toString()

        val multipartPayload = buildString {
            append("--$boundary\r\n")
            append("Content-Type: application/json; charset=UTF-8\r\n\r\n")
            append(metaJson)
            append("\r\n--$boundary\r\n")
            append("Content-Type: application/json\r\n\r\n")
            append(payloadJson)
            append("\r\n--$boundary--")
        }

        val reqBuilder = Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
            .header("User-Agent", USER_AGENT)
            .header("Content-Type", "multipart/related; boundary=$boundary")

        val body = multipartPayload.toRequestBody("multipart/related; boundary=$boundary".toMediaType())
        val req = if (isPatch) reqBuilder.patch(body).build() else reqBuilder.post(body).build()

        http.newCall(req).execute().use { r ->
            val respText = r.body?.string().orEmpty()
            if (!r.isSuccessful) error(formatGoogleError(r.code, respText))
            return JSONObject(respText).optString("id").takeIf { it.isNotBlank() }
                ?: existingFileId.orEmpty()
        }
    }

    private fun scanCachedFiles(): Triple<Map<String, File>, Long, Int> {
        val dir = audioCacheDir()
        val map = HashMap<String, File>()
        var bytes = 0L
        var count = 0
        dir.listFiles()?.forEach { f ->
            if (f.isFile && !f.name.endsWith(".part")) {
                bytes += f.length()
                count++
                map[f.nameWithoutExtension] = f
            }
        }
        return Triple(map, bytes, count)
    }

    private fun pruneCacheIfNeeded(maxCacheMb: Long, keepFile: File) {
        val maxBytes = maxCacheMb.coerceAtLeast(256L) * 1024L * 1024L
        val files = audioCacheDir().listFiles()
            ?.filter { it.isFile && !it.name.endsWith(".part") }
            ?.sortedBy { it.lastModified() }
            ?: return
        var total = files.sumOf { it.length() }
        if (total <= maxBytes) return
        for (f in files) {
            if (total <= maxBytes) break
            if (f == keepFile) continue
            val len = f.length()
            if (f.delete()) total -= len
        }
    }

    private fun toDriveItemIfSupported(obj: JSONObject, cachedMap: Map<String, File>): DriveItem? {
        val id = obj.optString("id", "")
        val name = obj.optString("name", "")
        val mime = obj.optString("mimeType", "")
        if (id.isBlank() || name.isBlank() || !isSupportedAudioDriveItem(name, mime)) return null
        val isFolder = mime == DRIVE_FOLDER_MIME
        val cachedFile = if (!isFolder) cachedMap[sanitizeId(id)] else null
        return DriveItem(
            id = id,
            name = name,
            mimeType = mime,
            isFolder = isFolder,
            size = obj.optString("size", "0").toLongOrNull() ?: 0L,
            modifiedTime = obj.optString("modifiedTime").takeIf { it.isNotBlank() },
            cached = cachedFile != null,
            cachedPath = cachedFile?.absolutePath,
        )
    }

    companion object {
        private const val USER_AGENT = "Symphotific-Android/0.4.2"
        private const val GOOGLE_AUTH_URL = "https://accounts.google.com/o/oauth2/v2/auth"
        private const val GOOGLE_TOKEN_URL = "https://oauth2.googleapis.com/token"
        private const val DRIVE_API_BASE = "https://www.googleapis.com/drive/v3"
        private const val DRIVE_UPLOAD_BASE = "https://www.googleapis.com/upload/drive/v3"
        private const val DRIVE_FOLDER_MIME = "application/vnd.google-apps.folder"
        private const val BACKUP_FOLDER_NAME = "Symphotific Backups"
        private const val LEGACY_BACKUP_FOLDER_NAME = "ArchiveTune Backups"
        private const val BACKUP_FILE_NAME = "symphotific-listening-log-sync.json"
        private const val LEGACY_BACKUP_FILE_NAME = "archivetune-listening-log-backup.json"
        private const val PROFILE_SYNC_FILE_NAME = "symphotific-profile-sync.json"
        private const val MAX_SYNC_IMAGE_BYTES = 1_500_000

        fun mergeRemoteProfileIntoSettings(
            local: AppSettings,
            localUpdatedAt: Long,
            remoteJson: JSONObject,
        ): Pair<AppSettings, Boolean> {
            val remoteUpdatedAt = remoteJson.optLong("updatedAt", 0L)
            val remoteNewer = localUpdatedAt == 0L || remoteUpdatedAt > localUpdatedAt
            val rs = remoteJson.optJSONObject("settings") ?: return local to false

            var next = local
            var changed = false

            rs.optJSONObject("gemini")?.let { rg ->
                val rKey = rg.optString("apiKey", "").trim()
                if (rKey.isNotEmpty() && (next.geminiApiKey.isBlank() || (remoteNewer && next.geminiApiKey != rKey))) {
                    next = next.copy(geminiApiKey = rKey)
                    changed = true
                }
                if (remoteNewer) {
                    val enabled = rg.optBoolean("enabled", next.geminiEnabled)
                    val model = rg.optString("model", next.geminiModel).ifBlank { next.geminiModel }
                    val lang = rg.optString("targetLanguage", next.geminiTargetLanguage).ifBlank { next.geminiTargetLanguage }
                    val rom = rg.optBoolean("showRomanization", next.showRomanization)
                    val tr = rg.optBoolean("showTranslation", next.showTranslation)
                    val autoGen = rg.optBoolean("autoGenerate", next.autoGenerateAiLyrics)
                    next = next.copy(
                        geminiEnabled = enabled,
                        geminiModel = model,
                        geminiTargetLanguage = lang,
                        showRomanization = rom,
                        showTranslation = tr,
                        autoGenerateAiLyrics = autoGen,
                    )
                    changed = true
                }
            }

            rs.optJSONObject("spotifyCanvas")?.let { rsc ->
                val rId = rsc.optString("clientId", "").trim()
                val rSec = rsc.optString("clientSecret", "").trim()
                if (rId.isNotEmpty() && (next.spotifyClientId.isBlank() || (remoteNewer && next.spotifyClientId != rId))) {
                    next = next.copy(spotifyClientId = rId)
                    changed = true
                }
                if (rSec.isNotEmpty() && (next.spotifyClientSecret.isBlank() || (remoteNewer && next.spotifyClientSecret != rSec))) {
                    next = next.copy(spotifyClientSecret = rSec)
                    changed = true
                }
                if (remoteNewer) {
                    next = next.copy(
                        canvasEnabled = rsc.optBoolean("enabled", next.canvasEnabled),
                        canvasStyle = rsc.optString("style", next.canvasStyle).ifBlank { next.canvasStyle },
                        canvasShowVisualizer = rsc.optBoolean("showVisualizer", next.canvasShowVisualizer),
                        canvasPreferSpotifyArt = rsc.optBoolean("preferSpotifyArt", next.canvasPreferSpotifyArt),
                    )
                    changed = true
                }
            }

            if (remoteNewer) {
                val rTheme = rs.optString("theme", "").trim().uppercase(Locale.ROOT)
                val themeMode = runCatching { ThemeMode.valueOf(rTheme) }.getOrNull()
                if (themeMode != null && themeMode != next.theme) {
                    next = next.copy(theme = themeMode)
                    changed = true
                }
                if (rs.has("autoCheckUpdates")) {
                    next = next.copy(autoCheckUpdates = rs.optBoolean("autoCheckUpdates", next.autoCheckUpdates))
                    changed = true
                }
                if (rs.has("gdriveAutoSyncLog")) {
                    next = next.copy(gdriveAutoSyncLog = rs.optBoolean("gdriveAutoSyncLog", next.gdriveAutoSyncLog))
                    changed = true
                }
                if (rs.has("gdriveMaxCacheMb")) {
                    val mc = rs.optLong("gdriveMaxCacheMb", next.gdriveMaxCacheMb)
                    if (mc >= 256L) {
                        next = next.copy(gdriveMaxCacheMb = mc)
                        changed = true
                    }
                }
                if (rs.has("gdrivePreloadCount")) {
                    val pc = rs.optInt("gdrivePreloadCount", next.gdrivePreloadCount).coerceIn(0, 10)
                    if (pc != next.gdrivePreloadCount) {
                        next = next.copy(gdrivePreloadCount = pc)
                        changed = true
                    }
                }
                rs.optJSONObject("homeLayout")?.let { rh ->
                    val currentHome = SettingsStore.decodeHomeLayout(next.homeLayoutJson)
                    val secArr = rh.optJSONArray("sections")
                    val parsedSecs = ArrayList<HomeSectionConfig>()
                    val seen = HashSet<String>()
                    if (secArr != null) {
                        for (i in 0 until secArr.length()) {
                            val obj = secArr.optJSONObject(i) ?: continue
                            val id = obj.optString("id", "").trim()
                            // Map Linux section ids cleanly if needed while keeping unknown/known sections
                            val normalizedId = if (id == "pinned_playlists") "playlists" else id
                            if (normalizedId in setOf("hero", "playlists", "quick_picks", "recently_played", "favorites", "hires_tracks") &&
                                seen.add(normalizedId)
                            ) {
                                parsedSecs += HomeSectionConfig(normalizedId, obj.optBoolean("visible", true))
                            }
                        }
                    }
                    for (def in HomeLayoutConfig.DEFAULT_SECTIONS) {
                        if (seen.add(def.id)) parsedSecs += def
                    }
                    val updatedHome = currentHome.copy(
                        sections = parsedSecs,
                        customHeading = rh.optString("customHeading", currentHome.customHeading),
                        showHeroStats = rh.optBoolean("showHeroStats", currentHome.showHeroStats),
                    )
                    next = next.copy(homeLayoutJson = SettingsStore.encodeHomeLayout(updatedHome))
                    changed = true
                }
            }

            return next to changed
        }

        private val AUDIO_EXTS = setOf(
            "flac", "wav", "aiff", "aif", "alac", "m4a", "mp3", "ogg", "opus", "wv", "ape", "dsf", "dff"
        )

        fun isSupportedAudioDriveItem(name: String, mimeType: String): Boolean {
            if (mimeType == DRIVE_FOLDER_MIME) return true
            if (mimeType.startsWith("audio/")) return true
            val dot = name.lastIndexOf('.')
            if (dot < 0 || dot >= name.length - 1) return false
            return name.substring(dot + 1).lowercase(Locale.ROOT) in AUDIO_EXTS
        }

        fun sanitizeId(raw: String): String =
            raw.map { if (it.isLetterOrDigit() || it == '-' || it == '_') it else '_' }.joinToString("")

        fun parseCredentialsJson(raw: String): GoogleClientCredentials {
            val root = JSONObject(raw.trim())
            val obj = root.optJSONObject("installed") ?: root.optJSONObject("web") ?: root
            val cid = obj.optString("client_id").ifBlank { obj.optString("clientId") }.trim()
            require(cid.isNotBlank()) { "Missing `client_id` in credentials JSON" }
            val csec = obj.optString("client_secret").ifBlank { obj.optString("clientSecret") }.trim()
            return GoogleClientCredentials(cid, csec)
        }

        fun isCallbackPath(httpLine: String): Boolean {
            val target = httpLine.split(" ").getOrNull(1) ?: return false
            val path = target.substringBefore('?')
            return path == "/callback" || target.contains("code=") || target.contains("error=")
        }

        fun parseCallbackLine(httpLine: String): Pair<String, String> {
            val parts = httpLine.split(" ")
            val target = parts.getOrNull(1) ?: error("Malformed HTTP callback")
            val query = target.substringAfter('?', "")
            var code = ""
            var state = ""
            var err = ""
            for (pair in query.split('&')) {
                if (pair.isBlank()) continue
                val k = URLDecoder.decode(pair.substringBefore('='), "UTF-8")
                val v = URLDecoder.decode(pair.substringAfter('=', ""), "UTF-8")
                when (k) {
                    "code" -> code = v
                    "state" -> state = v
                    "error" -> err = v
                }
            }
            if (err.isNotBlank()) error("Google authorization declined/failed: $err")
            require(code.isNotBlank()) { "No authorization code returned by Google" }
            return code to state
        }

        private fun generatePkcePair(): Pair<String, String> {
            val bytes = ByteArray(48).also { SecureRandom().nextBytes(it) }
            val verifier = Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
            val digest = MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.US_ASCII))
            val challenge = Base64.encodeToString(digest, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
            return verifier to challenge
        }

        private fun urlEnc(s: String): String = URLEncoder.encode(s, "UTF-8")

        private fun encodeForm(pairs: List<Pair<String, String>>): String =
            pairs.joinToString("&") { (k, v) -> "${urlEnc(k)}=${urlEnc(v)}" }

        private fun formatGoogleError(code: Int, body: String): String {
            return runCatching {
                val obj = JSONObject(body)
                val desc = obj.optString("error_description")
                if (desc.isNotBlank()) return@runCatching "Google API error ($code): $desc"
                val nested = obj.optJSONObject("error")?.optString("message")
                if (!nested.isNullOrBlank()) return@runCatching "Google Drive error ($code): $nested"
                val err = obj.optString("error")
                if (err.isNotBlank()) return@runCatching "Google API error ($code): $err"
                "Google Drive HTTP $code"
            }.getOrDefault("Google Drive HTTP $code")
        }
    }
}
