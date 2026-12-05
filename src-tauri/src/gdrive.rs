use crate::library;
use crate::models::{
    AppSettings, GDriveBackupResult, GDriveCredentials, GDriveDownloadProgress, GDriveItem,
    GDriveProfileSyncResult, GDriveRestoreResult, GDriveStatus, GDriveSyncResult,
    GeminiLyricsSettings, HomeSectionConfig, LastFmSettings, ListeningLogEntry, Playlist,
    SpotifyCanvasSettings, Track,
};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";
const DRIVE_FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const BACKUP_FOLDER_NAME: &str = "Symphotific Backups";
const LEGACY_BACKUP_FOLDER_NAME: &str = "ArchiveTune Backups";
const BACKUP_FILE_NAME: &str = "symphotific-listening-log-sync.json";
const LEGACY_BACKUP_FILE_NAME: &str = "archivetune-listening-log-backup.json";
const PROFILE_SYNC_FILE_NAME: &str = "symphotific-profile-sync.json";
const MAX_SYNC_IMAGE_BYTES: usize = 1_500_000;

static SYNC_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));
static DOWNLOAD_LOCKS: Lazy<Mutex<HashMap<String, Arc<Mutex<()>>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

async fn lock_for_drive_file(safe_id: &str) -> Arc<Mutex<()>> {
    let mut map = DOWNLOAD_LOCKS.lock().await;
    map.entry(safe_id.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

const DRIVE_AUDIO_EXTS: &[&str] = &[
    "flac", "wav", "aiff", "aif", "alac", "m4a", "mp3", "ogg", "opus", "wv", "ape", "dsf", "dff",
];

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn push_pct_encoded(out: &mut String, input: &str) {
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
}

fn encode_form(pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        push_pct_encoded(&mut out, k);
        out.push('=');
        push_pct_encoded(&mut out, v);
    }
    out
}

fn pct_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                        out.push(val);
                        i += 3;
                        continue;
                    }
                }
                out.push(bytes[i]);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    if let Ok(mut f) = File::open("/dev/urandom") {
        if f.read_exact(&mut buf).is_ok() {
            return buf;
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(123456789);
    let pid = std::process::id() as u128;
    let mut hasher = Sha256::new();
    hasher.update(nanos.to_le_bytes());
    hasher.update(pid.to_le_bytes());
    let digest = hasher.finalize();
    for (i, b) in buf.iter_mut().enumerate() {
        *b = digest[i % digest.len()].wrapping_add(i as u8);
    }
    buf
}

pub fn generate_pkce_pair() -> (String, String) {
    let bytes = random_bytes(48);
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

pub fn parse_credentials_json(raw: &str) -> Result<GDriveCredentials, String> {
    let v: Value = serde_json::from_str(raw.trim())
        .map_err(|e| format!("Invalid credentials JSON: {}", e))?;
    let obj = v
        .get("installed")
        .or_else(|| v.get("web"))
        .unwrap_or(&v);
    let client_id = obj
        .get("client_id")
        .or_else(|| obj.get("clientId"))
        .and_then(|s| s.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Missing `client_id` in credentials JSON".to_string())?
        .to_string();
    let client_secret = obj
        .get("client_secret")
        .or_else(|| obj.get("clientSecret"))
        .and_then(|s| s.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    Ok(GDriveCredentials {
        client_id,
        client_secret,
    })
}

pub fn parse_oauth_callback_request(http_req: &str) -> Result<(String, String), String> {
    let first_line = http_req
        .lines()
        .next()
        .ok_or_else(|| "Empty OAuth callback request".to_string())?;
    let target = first_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| "Malformed HTTP callback line".to_string())?;
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut err: Option<String> = None;

    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let key = pct_decode(k);
        let val = pct_decode(v);
        match key.as_str() {
            "code" if !val.is_empty() => code = Some(val),
            "state" => state = Some(val),
            "error" if !val.is_empty() => err = Some(val),
            _ => {}
        }
    }

    if let Some(e) = err {
        return Err(format!("Google authorization declined/failed: {}", e));
    }
    let code = code.ok_or_else(|| "No authorization code returned by Google".to_string())?;
    let state = state.unwrap_or_default();
    Ok((code, state))
}

pub fn is_supported_audio_drive_item(name: &str, mime_type: &str) -> bool {
    if mime_type == DRIVE_FOLDER_MIME {
        return true;
    }
    if mime_type.starts_with("audio/") {
        return true;
    }
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_lowercase();
            DRIVE_AUDIO_EXTS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn cache_path_for_drive_file(file_id: &str, name: &str) -> PathBuf {
    let safe_id = sanitize_id(file_id);
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            e.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        })
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| "audio".to_string());
    library::gdrive_audio_cache_dir().join(format!("{}.{}", safe_id, ext))
}

fn find_cached_file_map() -> (HashMap<String, PathBuf>, u64, u32) {
    let dir = library::gdrive_audio_cache_dir();
    let mut map = HashMap::new();
    let mut total_bytes = 0u64;
    let mut count = 0u32;

    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) == Some("part") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                total_bytes += meta.len();
                count += 1;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                map.insert(stem.to_string(), path);
            }
        }
    }
    (map, total_bytes, count)
}

fn prune_cache_if_needed(max_cache_mb: u64, keep_path: &Path) {
    let max_bytes = max_cache_mb.max(256).saturating_mul(1024 * 1024);
    let dir = library::gdrive_audio_cache_dir();
    let Ok(rd) = fs::read_dir(&dir) else {
        return;
    };

    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()) == Some("part") {
            continue;
        }
        if let Ok(m) = entry.metadata() {
            let len = m.len();
            let modified = m.modified().unwrap_or(UNIX_EPOCH);
            total = total.saturating_add(len);
            files.push((p, len, modified));
        }
    }

    if total <= max_bytes {
        return;
    }

    files.sort_by_key(|(_, _, t)| *t);
    for (p, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if p == keep_path {
            continue;
        }
        if fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn drive_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Symphotific/0.4.2")
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())
}

fn env_oauth_client() -> (Option<String>, Option<String>) {
    let env_id = std::env::var("SYMPHOTIFIC_GOOGLE_CLIENT_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            option_env!("SYMPHOTIFIC_GOOGLE_CLIENT_ID")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    let env_secret = std::env::var("SYMPHOTIFIC_GOOGLE_CLIENT_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            option_env!("SYMPHOTIFIC_GOOGLE_CLIENT_SECRET")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
    (env_id, env_secret)
}

pub fn resolve_oauth_client(input_id: &str, input_secret: &str) -> (String, String) {
    let settings = library::load_app_settings();
    let (env_id, env_secret) = env_oauth_client();

    let trimmed_id = input_id.trim();
    let saved_id = settings.gdrive.client_id.trim();
    let trimmed_secret = input_secret.trim();
    let saved_secret = settings.gdrive.client_secret.trim();

    if !trimmed_id.is_empty() {
        let secret = if !trimmed_secret.is_empty() {
            trimmed_secret.to_string()
        } else if saved_id == trimmed_id && !saved_secret.is_empty() {
            saved_secret.to_string()
        } else if env_id.as_deref() == Some(trimmed_id) {
            env_secret.unwrap_or_default()
        } else {
            String::new()
        };
        return (trimmed_id.to_string(), secret);
    }

    if !saved_id.is_empty() {
        let secret = if !trimmed_secret.is_empty() {
            trimmed_secret.to_string()
        } else if !saved_secret.is_empty() {
            saved_secret.to_string()
        } else if env_id.as_deref() == Some(saved_id) {
            env_secret.unwrap_or_default()
        } else {
            String::new()
        };
        return (saved_id.to_string(), secret);
    }

    if let Some(eid) = env_id {
        let secret = if !trimmed_secret.is_empty() {
            trimmed_secret.to_string()
        } else {
            env_secret.unwrap_or_default()
        };
        return (eid, secret);
    }

    (String::new(), trimmed_secret.to_string())
}

fn format_google_error(status: reqwest::StatusCode, body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if let Some(desc) = v.get("error_description").and_then(|s| s.as_str()) {
            return format!("Google API error ({}): {}", status.as_u16(), desc);
        }
        if let Some(msg) = v
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|s| s.as_str())
        {
            return format!("Google Drive error ({}): {}", status.as_u16(), msg);
        }
        if let Some(err) = v.get("error").and_then(|s| s.as_str()) {
            return format!("Google API error ({}): {}", status.as_u16(), err);
        }
    }
    format!("Google Drive HTTP {}", status.as_u16())
}

pub fn get_status() -> GDriveStatus {
    let settings = library::load_app_settings();
    let g = settings.gdrive;
    let (resolved_cid, _) = resolve_oauth_client("", "");
    let has_oauth_client = !resolved_cid.is_empty();
    let now = unix_now();
    let has_valid_access = g
        .access_token
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
        && g.token_expires_at.is_none_or(|exp| exp > now + 30);
    let connected = has_oauth_client
        && (g
            .refresh_token
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || has_valid_access);
    let (_, cache_bytes, cached_files) = find_cached_file_map();
    GDriveStatus {
        connected,
        has_oauth_client,
        user_email: g.user_email,
        user_name: g.user_name,
        last_backup_at: g.last_backup_at,
        last_backup_count: g.last_backup_count,
        cache_bytes,
        cached_files,
    }
}

pub fn disconnect() -> Result<GDriveStatus, String> {
    let mut settings = library::load_app_settings();
    settings.gdrive.access_token = None;
    settings.gdrive.refresh_token = None;
    settings.gdrive.token_expires_at = None;
    settings.gdrive.user_email = None;
    settings.gdrive.user_name = None;
    library::save_app_settings(&settings)?;
    Ok(get_status())
}

pub fn clear_cache() -> Result<GDriveStatus, String> {
    let dir = library::gdrive_audio_cache_dir();
    if dir.is_dir() {
        let _ = fs::remove_dir_all(&dir);
    }
    Ok(get_status())
}

pub async fn connect_oauth(client_id: &str, client_secret: &str) -> Result<GDriveStatus, String> {
    let (cid, csec) = resolve_oauth_client(client_id, client_secret);
    if cid.is_empty() {
        return Err("Google OAuth Client ID is required".to_string());
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind local OAuth callback port: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{}/callback", port);

    let (verifier, challenge) = generate_pkce_pair();
    let state = URL_SAFE_NO_PAD.encode(random_bytes(16));
    let scopes = "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file";

    let auth_query = encode_form(&[
        ("client_id", &cid),
        ("redirect_uri", &redirect_uri),
        ("response_type", "code"),
        ("scope", scopes),
        ("access_type", "offline"),
        ("include_granted_scopes", "true"),
        ("prompt", "select_account consent"),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("state", &state),
    ]);
    let auth_url = format!("{}?{}", GOOGLE_AUTH_URL, auth_query);

    let _ = Command::new("xdg-open").arg(&auth_url).spawn();

    let (mut socket, _) = tokio::time::timeout(Duration::from_secs(180), listener.accept())
        .await
        .map_err(|_| "Timed out waiting for Google sign-in in browser (180s)".to_string())?
        .map_err(|e| format!("OAuth callback accept failed: {}", e))?;

    let mut buf = vec![0u8; 8192];
    let n = tokio::time::timeout(Duration::from_secs(10), socket.read(&mut buf))
        .await
        .map_err(|_| "Timed out reading OAuth callback".to_string())?
        .map_err(|e| e.to_string())?;
    let req_str = String::from_utf8_lossy(&buf[..n]).to_string();
    let parsed = parse_oauth_callback_request(&req_str);

    let (html_status, html_body) = match &parsed {
        Ok((_, got_state)) if got_state == &state => (
            "200 OK",
            "<html><body style='font-family:system-ui;background:#0f1117;color:#eef0f8;display:grid;place-items:center;height:100vh;margin:0'><div style='text-align:center'><h2>Symphotific Signed In with Google</h2><p>You can close this tab and return to Symphotific.</p></div></body></html>",
        ),
        _ => (
            "400 Bad Request",
            "<html><body style='font-family:system-ui;background:#0f1117;color:#fca5a5;display:grid;place-items:center;height:100vh;margin:0'><div style='text-align:center'><h2>Google Sign-In Failed</h2><p>Return to Symphotific for details.</p></div></body></html>",
        ),
    };
    let http_resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html_status,
        html_body.len(),
        html_body
    );
    let _ = socket.write_all(http_resp.as_bytes()).await;
    let _ = socket.shutdown().await;

    let (code, got_state) = parsed?;
    if got_state != state {
        return Err("OAuth state mismatch — please try connecting again".to_string());
    }

    let client = drive_http_client(20)?;
    let mut form_pairs: Vec<(&str, &str)> = vec![
        ("code", &code),
        ("client_id", &cid),
        ("redirect_uri", &redirect_uri),
        ("grant_type", "authorization_code"),
        ("code_verifier", &verifier),
    ];
    if !csec.is_empty() {
        form_pairs.push(("client_secret", &csec));
    }

    let token_resp = client
        .post(GOOGLE_TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(encode_form(&form_pairs))
        .send()
        .await
        .map_err(|e| format!("Token exchange network error: {}", e))?;

    let token_status = token_resp.status();
    let token_text = token_resp.text().await.map_err(|e| e.to_string())?;
    if !token_status.is_success() {
        return Err(format_google_error(token_status, &token_text));
    }

    let tok_json: Value =
        serde_json::from_str(&token_text).map_err(|e| format!("Invalid token JSON: {}", e))?;
    let access_token = tok_json
        .get("access_token")
        .and_then(|s| s.as_str())
        .ok_or_else(|| "Google did not return an access_token".to_string())?
        .to_string();
    let refresh_token = tok_json
        .get("refresh_token")
        .and_then(|s| s.as_str())
        .map(str::to_string);
    let expires_in = tok_json
        .get("expires_in")
        .and_then(|n| n.as_i64())
        .unwrap_or(3600);

    // Fetch Google Drive account identity
    let mut user_email: Option<String> = None;
    let mut user_name: Option<String> = None;
    if let Ok(about_resp) = client
        .get(format!("{}/about", DRIVE_API_BASE))
        .bearer_auth(&access_token)
        .query(&[("fields", "user(displayName,emailAddress)")])
        .send()
        .await
    {
        if about_resp.status().is_success() {
            if let Ok(about_json) = about_resp.json::<Value>().await {
                user_name = about_json
                    .pointer("/user/displayName")
                    .and_then(|s| s.as_str())
                    .map(str::to_string);
                user_email = about_json
                    .pointer("/user/emailAddress")
                    .and_then(|s| s.as_str())
                    .map(str::to_string);
            }
        }
    }

    let mut settings = library::load_app_settings();
    settings.gdrive.client_id = cid;
    settings.gdrive.client_secret = csec;
    settings.gdrive.access_token = Some(access_token);
    if let Some(rt) = refresh_token {
        settings.gdrive.refresh_token = Some(rt);
    }
    settings.gdrive.token_expires_at = Some(unix_now() + expires_in);
    if user_email.is_some() {
        settings.gdrive.user_email = user_email;
    }
    if user_name.is_some() {
        settings.gdrive.user_name = user_name;
    }
    library::save_app_settings(&settings)?;
    Ok(get_status())
}

async fn ensure_access_token() -> Result<String, String> {
    let settings = library::load_app_settings();
    let g = settings.gdrive.clone();
    let now = unix_now();
    if let (Some(tok), Some(exp)) = (&g.access_token, g.token_expires_at) {
        if !tok.is_empty() && exp > now + 60 {
            return Ok(tok.clone());
        }
    }

    let refresh_token = g
        .refresh_token
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Google account is not signed in. Sign in from Drive or Settings.".to_string())?
        .to_string();
    let (cid, csec) = resolve_oauth_client(&g.client_id, &g.client_secret);
    if cid.is_empty() {
        return Err("Google OAuth Client ID is missing.".to_string());
    }

    let client = drive_http_client(20)?;
    let mut pairs: Vec<(&str, &str)> = vec![
        ("client_id", &cid),
        ("refresh_token", &refresh_token),
        ("grant_type", "refresh_token"),
    ];
    if !csec.is_empty() {
        pairs.push(("client_secret", &csec));
    }

    let resp = client
        .post(GOOGLE_TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(encode_form(&pairs))
        .send()
        .await
        .map_err(|e| format!("Failed to refresh Google token: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format_google_error(status, &text));
    }

    let tok_json: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid refresh JSON: {}", e))?;
    let new_token = tok_json
        .get("access_token")
        .and_then(|s| s.as_str())
        .ok_or_else(|| "No access_token in refresh response".to_string())?
        .to_string();
    let expires_in = tok_json
        .get("expires_in")
        .and_then(|n| n.as_i64())
        .unwrap_or(3600);

    let mut updated = library::load_app_settings();
    updated.gdrive.access_token = Some(new_token.clone());
    updated.gdrive.token_expires_at = Some(unix_now() + expires_in);
    let _ = library::save_app_settings(&updated);

    Ok(new_token)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDriveFile {
    id: String,
    name: String,
    mime_type: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    modified_time: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFilesListResponse {
    #[serde(default)]
    files: Vec<RawDriveFile>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn canonical_gdrive_uri(file_id: &str, name: &str) -> String {
    format!("gdrive://{}/{}", file_id, name)
}

async fn list_query_all_pages(
    client: &reqwest::Client,
    token: &str,
    q_str: &str,
    max_pages: usize,
) -> Result<Vec<RawDriveFile>, String> {
    let mut all_files = Vec::new();
    let mut page_token: Option<String> = None;

    for _ in 0..max_pages.max(1) {
        let mut req = client
            .get(format!("{}/files", DRIVE_API_BASE))
            .bearer_auth(token)
            .query(&[
                ("q", q_str),
                ("pageSize", "1000"),
                ("fields", "nextPageToken,files(id,name,mimeType,size,modifiedTime)"),
                ("supportsAllDrives", "true"),
                ("includeItemsFromAllDrives", "true"),
                ("orderBy", "folder,name_natural"),
            ]);
        if let Some(ref pt) = page_token {
            req = req.query(&[("pageToken", pt.as_str())]);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Failed to list Google Drive files: {}", e))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format_google_error(status, &text));
        }

        let parsed: RawFilesListResponse =
            serde_json::from_str(&text).map_err(|e| format!("Invalid Drive list JSON: {}", e))?;
        all_files.extend(parsed.files);

        match parsed.next_page_token {
            Some(tok) if !tok.is_empty() => page_token = Some(tok),
            _ => break,
        }
    }

    Ok(all_files)
}

fn raw_file_to_drive_item(f: RawDriveFile, cached_map: &HashMap<String, PathBuf>) -> GDriveItem {
    let is_folder = f.mime_type == DRIVE_FOLDER_MIME;
    let safe_id = sanitize_id(&f.id);
    let cached_path = if !is_folder {
        cached_map
            .get(&safe_id)
            .map(|p| p.to_string_lossy().to_string())
    } else {
        None
    };
    GDriveItem {
        id: f.id,
        name: f.name,
        mime_type: f.mime_type,
        is_folder,
        size: f.size.and_then(|s| s.parse::<u64>().ok()).unwrap_or(0),
        modified_time: f.modified_time,
        cached: cached_path.is_some(),
        cached_path,
    }
}

pub async fn list_files(
    folder_id: Option<&str>,
    search: Option<&str>,
) -> Result<Vec<GDriveItem>, String> {
    let token = ensure_access_token().await?;
    let client = drive_http_client(25)?;

    let q_str = if let Some(term) = search.map(str::trim).filter(|s| !s.is_empty()) {
        let escaped = term.replace('\\', "\\\\").replace('\'', "\\'");
        format!("trashed = false and name contains '{}'", escaped)
    } else {
        let parent = folder_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("root");
        let escaped_parent = parent.replace('\'', "\\'");
        format!("'{}' in parents and trashed = false", escaped_parent)
    };

    let raw_files = list_query_all_pages(&client, &token, &q_str, 5).await?;
    let (cached_map, _, _) = find_cached_file_map();

    let mut items: Vec<GDriveItem> = raw_files
        .into_iter()
        .filter(|f| is_supported_audio_drive_item(&f.name, &f.mime_type))
        .map(|f| raw_file_to_drive_item(f, &cached_map))
        .collect();

    items.sort_by(|a, b| {
        b.is_folder
            .cmp(&a.is_folder)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(items)
}

pub async fn list_folder_audio_recursive(folder_id: &str) -> Result<Vec<GDriveItem>, String> {
    const MAX_FOLDERS: usize = 500;
    const MAX_TRACKS: usize = 10_000;

    let token = ensure_access_token().await?;
    let client = drive_http_client(45)?;
    let (cached_map, _, _) = find_cached_file_map();

    let start_id = {
        let trimmed = folder_id.trim();
        if trimmed.is_empty() {
            "root".to_string()
        } else {
            trimmed.to_string()
        }
    };

    let mut queue = VecDeque::new();
    let mut visited = HashSet::new();
    queue.push_back(start_id.clone());
    visited.insert(start_id);

    let mut collected = Vec::new();
    let mut scanned_folders = 0usize;

    while let Some(fid) = queue.pop_front() {
        if scanned_folders >= MAX_FOLDERS || collected.len() >= MAX_TRACKS {
            break;
        }
        scanned_folders += 1;

        let escaped_parent = fid.replace('\\', "\\\\").replace('\'', "\\'");
        let q_str = format!("'{}' in parents and trashed = false", escaped_parent);
        let raw_files = list_query_all_pages(&client, &token, &q_str, 10).await?;

        let mut subfolders = Vec::new();
        let mut tracks = Vec::new();

        for f in raw_files {
            if f.mime_type == DRIVE_FOLDER_MIME {
                subfolders.push(f);
            } else if is_supported_audio_drive_item(&f.name, &f.mime_type) {
                tracks.push(raw_file_to_drive_item(f, &cached_map));
            }
        }

        subfolders.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        tracks.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

        for t in tracks {
            collected.push(t);
            if collected.len() >= MAX_TRACKS {
                break;
            }
        }

        for sf in subfolders {
            if visited.len() >= MAX_FOLDERS {
                break;
            }
            if visited.insert(sf.id.clone()) {
                queue.push_back(sf.id);
            }
        }
    }

    Ok(collected)
}

pub async fn prepare_track(
    file_id: &str,
    name: &str,
    size_hint: Option<u64>,
    app: &AppHandle,
) -> Result<Track, String> {
    prepare_track_inner(file_id, name, size_hint, Some(app)).await
}

pub async fn preload_track(
    file_id: &str,
    name: &str,
    size_hint: Option<u64>,
) -> Result<Track, String> {
    prepare_track_inner(file_id, name, size_hint, None).await
}

async fn prepare_track_inner(
    file_id: &str,
    name: &str,
    size_hint: Option<u64>,
    app: Option<&AppHandle>,
) -> Result<Track, String> {
    let cache_dir = library::gdrive_audio_cache_dir();
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;

    let safe_id = sanitize_id(file_id);
    let file_lock = lock_for_drive_file(&safe_id).await;
    let _file_guard = file_lock.lock().await;

    let (existing_map, _, _) = find_cached_file_map();
    let cache_path = existing_map
        .get(&safe_id)
        .cloned()
        .unwrap_or_else(|| cache_path_for_drive_file(file_id, name));

    let already_cached = cache_path
        .metadata()
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false);

    if !already_cached {
        let token = ensure_access_token().await?;
        let client = drive_http_client(300)?;
        let mut resp = client
            .get(format!("{}/files/{}", DRIVE_API_BASE, file_id))
            .bearer_auth(&token)
            .query(&[("alt", "media"), ("supportsAllDrives", "true")])
            .send()
            .await
            .map_err(|e| format!("Failed to stream from Google Drive: {}", e))?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(format_google_error(status, &err_body));
        }

        let total_bytes = resp.content_length().or(size_hint).unwrap_or(0);
        let part_path = cache_path.with_extension("part");
        let mut out_file = File::create(&part_path).map_err(|e| e.to_string())?;
        let mut downloaded = 0u64;
        let mut last_emit = Instant::now() - Duration::from_millis(200);

        if let Some(app_handle) = app {
            let _ = app_handle.emit(
                "gdrive-download-progress",
                GDriveDownloadProgress {
                    file_id: file_id.to_string(),
                    name: name.to_string(),
                    downloaded_bytes: 0,
                    total_bytes,
                },
            );
        }

        while let Some(chunk) = match resp.chunk().await {
            Ok(c) => c,
            Err(e) => {
                drop(out_file);
                let _ = fs::remove_file(&part_path);
                return Err(format!("Download interrupted: {}", e));
            }
        } {
            if let Err(e) = out_file.write_all(&chunk) {
                drop(out_file);
                let _ = fs::remove_file(&part_path);
                return Err(e.to_string());
            }
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            if let Some(app_handle) = app {
                if last_emit.elapsed() >= Duration::from_millis(100) {
                    let _ = app_handle.emit(
                        "gdrive-download-progress",
                        GDriveDownloadProgress {
                            file_id: file_id.to_string(),
                            name: name.to_string(),
                            downloaded_bytes: downloaded,
                            total_bytes,
                        },
                    );
                    last_emit = Instant::now();
                }
            }
        }
        if let Err(e) = out_file.flush() {
            drop(out_file);
            let _ = fs::remove_file(&part_path);
            return Err(e.to_string());
        }
        drop(out_file);

        if let Err(e) = fs::rename(&part_path, &cache_path) {
            let _ = fs::remove_file(&part_path);
            return Err(e.to_string());
        }
        if let Some(app_handle) = app {
            let _ = app_handle.emit(
                "gdrive-download-progress",
                GDriveDownloadProgress {
                    file_id: file_id.to_string(),
                    name: name.to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes: total_bytes.max(downloaded),
                },
            );
        }

        let max_mb = library::load_app_settings().gdrive.max_cache_mb;
        prune_cache_if_needed(max_mb, &cache_path);
    }

    let probe_path = cache_path.clone();
    let probe_name = name.to_string();
    tokio::task::spawn_blocking(move || library::probe_audio_file_as_track(&probe_path, Some(&probe_name)))
        .await
        .map_err(|e| e.to_string())
}

pub fn build_multipart_related_body(
    metadata_json: &str,
    content_type: &str,
    payload_bytes: &[u8],
    boundary: &str,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(metadata_json.len() + payload_bytes.len() + 256);
    body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
    body.extend_from_slice(b"Content-Type: application/json; charset=UTF-8\r\n\r\n");
    body.extend_from_slice(metadata_json.as_bytes());
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
    body.extend_from_slice(format!("Content-Type: {}\r\n\r\n", content_type).as_bytes());
    body.extend_from_slice(payload_bytes);
    body.extend_from_slice(format!("\r\n--{}--", boundary).as_bytes());
    body
}

async fn search_folder_by_name(
    client: &reqwest::Client,
    token: &str,
    folder_name: &str,
) -> Result<Option<String>, String> {
    let q = format!(
        "name = '{}' and mimeType = '{}' and trashed = false",
        folder_name, DRIVE_FOLDER_MIME
    );
    let search_resp = client
        .get(format!("{}/files", DRIVE_API_BASE))
        .bearer_auth(token)
        .query(&[("q", q.as_str()), ("fields", "files(id)")])
        .send()
        .await
        .map_err(|e| format!("Failed searching Drive backup folder: {}", e))?;
    if search_resp.status().is_success() {
        if let Ok(list) = search_resp.json::<RawFilesListResponse>().await {
            return Ok(list.files.first().map(|f| f.id.clone()));
        }
    }
    Ok(None)
}

async fn find_or_create_backup_folder(client: &reqwest::Client, token: &str) -> Result<String, String> {
    let settings = library::load_app_settings();
    if let Some(fid) = settings.gdrive.backup_folder_id.as_deref().filter(|s| !s.is_empty()) {
        if let Ok(check) = client
            .get(format!("{}/files/{}", DRIVE_API_BASE, fid))
            .bearer_auth(token)
            .query(&[("fields", "id,trashed")])
            .send()
            .await
        {
            if check.status().is_success() {
                if let Ok(v) = check.json::<Value>().await {
                    if !v.get("trashed").and_then(|t| t.as_bool()).unwrap_or(false) {
                        return Ok(fid.to_string());
                    }
                }
            }
        }
    }

    if let Some(existing) = search_folder_by_name(client, token, BACKUP_FOLDER_NAME).await? {
        return Ok(existing);
    }
    if let Some(legacy) = search_folder_by_name(client, token, LEGACY_BACKUP_FOLDER_NAME).await? {
        return Ok(legacy);
    }

    let create_resp = client
        .post(format!("{}/files", DRIVE_API_BASE))
        .bearer_auth(token)
        .json(&json!({
            "name": BACKUP_FOLDER_NAME,
            "mimeType": DRIVE_FOLDER_MIME
        }))
        .send()
        .await
        .map_err(|e| format!("Failed creating Drive backup folder: {}", e))?;
    let status = create_resp.status();
    let text = create_resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format_google_error(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    v.get("id")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .ok_or_else(|| "Drive did not return created folder ID".to_string())
}

async fn search_file_by_name(
    client: &reqwest::Client,
    token: &str,
    file_name: &str,
    folder_id: Option<&str>,
) -> Option<String> {
    let q = if let Some(fid) = folder_id {
        format!(
            "name = '{}' and '{}' in parents and trashed = false",
            file_name, fid
        )
    } else {
        format!("name = '{}' and trashed = false", file_name)
    };
    let resp = client
        .get(format!("{}/files", DRIVE_API_BASE))
        .bearer_auth(token)
        .query(&[
            ("q", q.as_str()),
            ("fields", "files(id)"),
            ("orderBy", "modifiedTime desc"),
        ])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let list: RawFilesListResponse = resp.json().await.ok()?;
    list.files.first().map(|f| f.id.clone())
}

async fn find_existing_backup_file_id(
    client: &reqwest::Client,
    token: &str,
    folder_id: Option<&str>,
) -> Option<String> {
    let settings = library::load_app_settings();
    if let Some(file_id) = settings.gdrive.backup_file_id.as_deref().filter(|s| !s.is_empty()) {
        if let Ok(check) = client
            .get(format!("{}/files/{}", DRIVE_API_BASE, file_id))
            .bearer_auth(token)
            .query(&[("fields", "id,trashed")])
            .send()
            .await
        {
            if check.status().is_success() {
                if let Ok(v) = check.json::<Value>().await {
                    if !v.get("trashed").and_then(|t| t.as_bool()).unwrap_or(false) {
                        return Some(file_id.to_string());
                    }
                }
            }
        }
    }

    for name in [BACKUP_FILE_NAME, LEGACY_BACKUP_FILE_NAME] {
        if let Some(fid) = folder_id {
            if let Some(id) = search_file_by_name(client, token, name, Some(fid)).await {
                return Some(id);
            }
        }
        if let Some(id) = search_file_by_name(client, token, name, None).await {
            return Some(id);
        }
    }
    None
}

pub fn count_entries_missing_from_remote(
    local: &[ListeningLogEntry],
    remote: &[ListeningLogEntry],
) -> usize {
    let mut remote_paths: HashSet<(String, i64)> = HashSet::with_capacity(remote.len());
    let mut remote_metas: HashSet<(i64, String, String)> = HashSet::with_capacity(remote.len());
    for e in remote {
        remote_paths.insert((e.track_path.clone(), e.played_at));
        if let Some(mk) = library::listening_log_meta_key(e) {
            remote_metas.insert(mk);
        }
    }

    local
        .iter()
        .filter(|e| {
            let path_hit = remote_paths.contains(&(e.track_path.clone(), e.played_at));
            let meta_hit = library::listening_log_meta_key(e)
                .as_ref()
                .is_some_and(|mk| remote_metas.contains(mk));
            !path_hit && !meta_hit
        })
        .count()
}

#[derive(Deserialize)]
struct BackupDoc {
    entries: Vec<ListeningLogEntry>,
}

async fn upload_sync_file(
    client: &reqwest::Client,
    token: &str,
    folder_id: &str,
    existing_file_id: Option<&str>,
    entries: &[ListeningLogEntry],
) -> Result<String, String> {
    let payload_str = library::format_listening_log_export(entries, "json")?;
    let boundary = "symphotific_drive_sync_boundary";
    let (url, method_is_patch, meta_json) = if let Some(fid) = existing_file_id {
        (
            format!("{}/files/{}?uploadType=multipart", DRIVE_UPLOAD_BASE, fid),
            true,
            json!({ "name": BACKUP_FILE_NAME }).to_string(),
        )
    } else {
        (
            format!("{}/files?uploadType=multipart", DRIVE_UPLOAD_BASE),
            false,
            json!({
                "name": BACKUP_FILE_NAME,
                "parents": [folder_id]
            })
            .to_string(),
        )
    };

    let body = build_multipart_related_body(
        &meta_json,
        "application/json",
        payload_str.as_bytes(),
        boundary,
    );
    let content_type_header = format!("multipart/related; boundary={}", boundary);

    let req = if method_is_patch {
        client.patch(&url)
    } else {
        client.post(&url)
    };
    let resp = req
        .bearer_auth(token)
        .header("Content-Type", content_type_header)
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Failed uploading backup to Google Drive: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format_google_error(status, &text));
    }

    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    v.get("id")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .or_else(|| existing_file_id.map(str::to_string))
        .ok_or_else(|| "Google Drive upload succeeded without returning file ID".to_string())
}

pub async fn sync_listening_log() -> Result<GDriveSyncResult, String> {
    let _guard = SYNC_LOCK.lock().await;
    let token = ensure_access_token().await?;
    let client = drive_http_client(45)?;
    let folder_id = find_or_create_backup_folder(&client, &token).await?;
    let existing_file_id =
        find_existing_backup_file_id(&client, &token, Some(&folder_id)).await;

    let mut pulled = 0usize;
    let mut remote_entries: Vec<ListeningLogEntry> = Vec::new();
    let mut downloaded_remote = false;

    if let Some(ref fid) = existing_file_id {
        let resp = client
            .get(format!("{}/files/{}", DRIVE_API_BASE, fid))
            .bearer_auth(&token)
            .query(&[("alt", "media")])
            .send()
            .await
            .map_err(|e| format!("Failed downloading sync log from Google Drive: {}", e))?;

        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format_google_error(status, &text));
        }

        if let Ok(doc) = serde_json::from_str::<BackupDoc>(&text) {
            remote_entries = doc.entries;
            downloaded_remote = true;
            if !remote_entries.is_empty() {
                let to_merge = remote_entries.clone();
                let (added, _skipped, _total) =
                    tokio::task::spawn_blocking(move || library::merge_listening_log_entries(&to_merge))
                        .await
                        .map_err(|e| e.to_string())??;
                pulled = added;
            }
        }
    }

    let local_entries = tokio::task::spawn_blocking(|| library::get_listening_log(None))
        .await
        .map_err(|e| e.to_string())??;

    let missing_on_remote = if existing_file_id.is_none() || !downloaded_remote {
        local_entries.len()
    } else {
        count_entries_missing_from_remote(&local_entries, &remote_entries)
    };

    let (file_id, pushed) = if existing_file_id.is_none() || !downloaded_remote || missing_on_remote > 0 {
        let id = upload_sync_file(
            &client,
            &token,
            &folder_id,
            existing_file_id.as_deref(),
            &local_entries,
        )
        .await?;
        (id, missing_on_remote)
    } else {
        (existing_file_id.unwrap_or_default(), 0)
    };

    let synced_at = unix_now();
    let mut updated = library::load_app_settings();
    updated.gdrive.backup_folder_id = Some(folder_id);
    if !file_id.is_empty() {
        updated.gdrive.backup_file_id = Some(file_id);
    }
    updated.gdrive.last_backup_at = Some(synced_at);
    updated.gdrive.last_backup_count = Some(local_entries.len() as u32);
    let _ = library::save_app_settings(&updated);

    Ok(GDriveSyncResult {
        pulled,
        pushed,
        total: local_entries.len(),
        synced_at,
        file_name: BACKUP_FILE_NAME.to_string(),
    })
}

pub async fn backup_listening_log() -> Result<GDriveBackupResult, String> {
    let sync = sync_listening_log().await?;
    let settings = library::load_app_settings();
    Ok(GDriveBackupResult {
        file_id: settings.gdrive.backup_file_id.unwrap_or_default(),
        file_name: sync.file_name,
        entry_count: sync.total,
        backed_up_at: sync.synced_at,
    })
}

pub async fn restore_listening_log() -> Result<GDriveRestoreResult, String> {
    let token = ensure_access_token().await?;
    let client = drive_http_client(45)?;
    let folder_id = find_or_create_backup_folder(&client, &token).await.ok();
    let file_id = find_existing_backup_file_id(&client, &token, folder_id.as_deref())
        .await
        .ok_or_else(|| {
            format!(
                "No `{}` or legacy backup file found in Google Drive.",
                BACKUP_FILE_NAME
            )
        })?;

    let resp = client
        .get(format!("{}/files/{}", DRIVE_API_BASE, file_id))
        .bearer_auth(&token)
        .query(&[("alt", "media")])
        .send()
        .await
        .map_err(|e| format!("Failed downloading backup from Google Drive: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format_google_error(status, &text));
    }

    let doc: BackupDoc = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid backup JSON in Google Drive: {}", e))?;

    let entries = doc.entries;
        let (added, skipped, total) =
            tokio::task::spawn_blocking(move || library::merge_listening_log_entries(&entries))
                .await
                .map_err(|e| e.to_string())??;

        Ok(GDriveRestoreResult {
            added,
            skipped,
            total,
        })
}

// ---------- Cloud Profile Sync (API Keys, IDs, Settings, Home Layout, Playlists & Covers, App Icon) ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudHomeLayout {
    pub sections: Vec<HomeSectionConfig>,
    pub pinned_playlist_names: Vec<String>,
    pub custom_heading: String,
    pub show_hero_stats: bool,
    pub compact_cards: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudProfileSettings {
    pub theme: String,
    pub auto_check_updates: Option<bool>,
    pub gdrive_auto_sync_log: Option<bool>,
    pub gdrive_max_cache_mb: Option<u64>,
    pub gdrive_preload_count: Option<u8>,
    pub gemini: Option<GeminiLyricsSettings>,
    pub spotify_canvas: Option<SpotifyCanvasSettings>,
    pub lastfm: Option<LastFmSettings>,
    pub home_layout: Option<CloudHomeLayout>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudPlaylistItem {
    pub name: String,
    pub description: String,
    pub created_at: i64,
    pub track_paths: Vec<String>,
    pub cover_png_base64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudProfileDoc {
    pub app: String,
    pub developer: String,
    pub schema_version: u32,
    pub updated_at: i64,
    pub settings: CloudProfileSettings,
    pub favorites: Vec<String>,
    pub playlists: Vec<CloudPlaylistItem>,
    pub custom_app_icon_png_base64: Option<String>,
}

fn fill_str_if_blank(local: &mut String, remote: &str, remote_newer: bool) -> bool {
    let r = remote.trim();
    if r.is_empty() {
        return false;
    }
    if local.trim().is_empty() || (remote_newer && local.trim() != r) {
        *local = r.to_string();
        return true;
    }
    false
}

fn fill_opt_if_none(local: &mut Option<String>, remote: &Option<String>, remote_newer: bool) -> bool {
    let Some(r) = remote.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    if local.as_deref().map(str::trim).unwrap_or("").is_empty() || (remote_newer && local.as_deref() != Some(r)) {
        *local = Some(r.to_string());
        return true;
    }
    false
}

pub fn merge_cloud_profile_settings(
    local: &AppSettings,
    local_updated_at: i64,
    remote: &CloudProfileDoc,
) -> (AppSettings, bool) {
    let mut next = local.clone();
    let mut changed = false;
    let remote_newer = local_updated_at == 0 || remote.updated_at > local_updated_at;

    // 1. Always fill blank API keys / IDs / secrets from remote; adopt remote changes when remote is newer
    if let Some(ref rg) = remote.settings.gemini {
        if fill_str_if_blank(&mut next.gemini.api_key, &rg.api_key, remote_newer) {
            changed = true;
        }
        if remote_newer {
            if !rg.model.trim().is_empty() && next.gemini.model != rg.model {
                next.gemini.model = rg.model.clone();
                changed = true;
            }
            if !rg.target_language.trim().is_empty() && next.gemini.target_language != rg.target_language {
                next.gemini.target_language = rg.target_language.clone();
                changed = true;
            }
            if next.gemini.enabled != rg.enabled
                || next.gemini.show_romanization != rg.show_romanization
                || next.gemini.show_translation != rg.show_translation
                || next.gemini.auto_generate != rg.auto_generate
            {
                next.gemini.enabled = rg.enabled;
                next.gemini.show_romanization = rg.show_romanization;
                next.gemini.show_translation = rg.show_translation;
                next.gemini.auto_generate = rg.auto_generate;
                changed = true;
            }
        }
    }

    if let Some(ref rs) = remote.settings.spotify_canvas {
        if fill_str_if_blank(&mut next.spotify_canvas.client_id, &rs.client_id, remote_newer) {
            changed = true;
        }
        if fill_str_if_blank(&mut next.spotify_canvas.client_secret, &rs.client_secret, remote_newer) {
            changed = true;
        }
        if remote_newer {
            if !rs.style.trim().is_empty() && next.spotify_canvas.style != rs.style {
                next.spotify_canvas.style = rs.style.clone();
                changed = true;
            }
            if next.spotify_canvas.enabled != rs.enabled
                || next.spotify_canvas.show_visualizer != rs.show_visualizer
                || next.spotify_canvas.prefer_spotify_art != rs.prefer_spotify_art
                || (next.spotify_canvas.intensity - rs.intensity).abs() > 0.01
            {
                next.spotify_canvas.enabled = rs.enabled;
                next.spotify_canvas.show_visualizer = rs.show_visualizer;
                next.spotify_canvas.prefer_spotify_art = rs.prefer_spotify_art;
                if rs.intensity > 0.05 {
                    next.spotify_canvas.intensity = rs.intensity;
                }
                changed = true;
            }
        }
    }

    if let Some(ref rl) = remote.settings.lastfm {
        if fill_str_if_blank(&mut next.lastfm.api_key, &rl.api_key, remote_newer) {
            changed = true;
        }
        if fill_str_if_blank(&mut next.lastfm.api_secret, &rl.api_secret, remote_newer) {
            changed = true;
        }
        if fill_opt_if_none(&mut next.lastfm.session_key, &rl.session_key, remote_newer) {
            changed = true;
        }
        if fill_opt_if_none(&mut next.lastfm.username, &rl.username, remote_newer) {
            changed = true;
        }
        if remote_newer {
            next.lastfm.enabled = rl.enabled;
            next.lastfm.send_now_playing = rl.send_now_playing;
            next.lastfm.sync_love = rl.sync_love;
            if rl.scrobble_percent > 0 {
                next.lastfm.scrobble_percent = rl.scrobble_percent;
            }
            changed = true;
        }
    }

    // 2. General preferences & Home layout when remote is newer
    if remote_newer {
        let rt = remote.settings.theme.trim().to_lowercase();
        if matches!(rt.as_str(), "dark" | "amoled" | "light") && next.theme != rt {
            next.theme = rt;
            changed = true;
        }
        if let Some(acu) = remote.settings.auto_check_updates {
            if next.auto_check_updates != acu {
                next.auto_check_updates = acu;
                changed = true;
            }
        }
        if let Some(asl) = remote.settings.gdrive_auto_sync_log {
            if next.gdrive.auto_backup_log != asl {
                next.gdrive.auto_backup_log = asl;
                changed = true;
            }
        }
        if let Some(mc) = remote.settings.gdrive_max_cache_mb {
            if mc >= 256 && next.gdrive.max_cache_mb != mc {
                next.gdrive.max_cache_mb = mc;
                changed = true;
            }
        }
        if let Some(pc) = remote.settings.gdrive_preload_count {
            let clamped = pc.min(10);
            if next.gdrive.preload_count != clamped {
                next.gdrive.preload_count = clamped;
                changed = true;
            }
        }
        if let Some(ref rh) = remote.settings.home_layout {
            if !rh.sections.is_empty() {
                let mut merged_sections = Vec::new();
                let mut seen = HashSet::new();
                for s in &rh.sections {
                    if !s.id.trim().is_empty() && seen.insert(s.id.clone()) {
                        merged_sections.push(s.clone());
                    }
                }
                for def in crate::models::default_home_sections() {
                    if seen.insert(def.id.clone()) {
                        merged_sections.push(def);
                    }
                }
                next.home_layout.sections = merged_sections;
            }
            next.home_layout.custom_heading = rh.custom_heading.clone();
            next.home_layout.show_hero_stats = rh.show_hero_stats;
            next.home_layout.compact_cards = rh.compact_cards;
            changed = true;
        }
    }

    (next, changed)
}

async fn find_existing_profile_file_id(
    client: &reqwest::Client,
    token: &str,
    folder_id: &str,
) -> Option<String> {
    let settings = library::load_app_settings();
    if let Some(fid) = settings.gdrive.profile_file_id.as_deref().filter(|s| !s.is_empty()) {
        if let Ok(check) = client
            .get(format!("{}/files/{}", DRIVE_API_BASE, fid))
            .bearer_auth(token)
            .query(&[("fields", "id,trashed")])
            .send()
            .await
        {
            if check.status().is_success() {
                if let Ok(v) = check.json::<Value>().await {
                    if !v.get("trashed").and_then(|t| t.as_bool()).unwrap_or(false) {
                        return Some(fid.to_string());
                    }
                }
            }
        }
    }
    if let Some(id) = search_file_by_name(client, token, PROFILE_SYNC_FILE_NAME, Some(folder_id)).await {
        return Some(id);
    }
    search_file_by_name(client, token, PROFILE_SYNC_FILE_NAME, None).await
}

async fn upload_drive_json_file(
    client: &reqwest::Client,
    token: &str,
    folder_id: &str,
    existing_file_id: Option<&str>,
    file_name: &str,
    payload_str: &str,
) -> Result<String, String> {
    let boundary = "symphotific_drive_json_boundary";
    let (url, method_is_patch, meta_json) = if let Some(fid) = existing_file_id {
        (
            format!("{}/files/{}?uploadType=multipart", DRIVE_UPLOAD_BASE, fid),
            true,
            json!({ "name": file_name }).to_string(),
        )
    } else {
        (
            format!("{}/files?uploadType=multipart", DRIVE_UPLOAD_BASE),
            false,
            json!({
                "name": file_name,
                "parents": [folder_id]
            })
            .to_string(),
        )
    };

    let body = build_multipart_related_body(
        &meta_json,
        "application/json",
        payload_str.as_bytes(),
        boundary,
    );
    let content_type_header = format!("multipart/related; boundary={}", boundary);
    let req = if method_is_patch {
        client.patch(&url)
    } else {
        client.post(&url)
    };
    let resp = req
        .bearer_auth(token)
        .header("Content-Type", content_type_header)
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Failed uploading {} to Google Drive: {}", file_name, e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format_google_error(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    v.get("id")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .or_else(|| existing_file_id.map(str::to_string))
        .ok_or_else(|| "Google Drive upload succeeded without returning file ID".to_string())
}

fn encode_small_file_base64(path: Option<&str>) -> Option<String> {
    let p = path?;
    let bytes = fs::read(p).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_SYNC_IMAGE_BYTES {
        return None;
    }
    Some(STANDARD.encode(bytes))
}

fn build_cloud_profile_doc(
    settings: &AppSettings,
    playlists: &[Playlist],
    favorites: &[String],
    updated_at: i64,
) -> CloudProfileDoc {
    let id_to_name: HashMap<i64, String> = playlists.iter().map(|p| (p.id, p.name.clone())).collect();
    let pinned_names: Vec<String> = settings
        .home_layout
        .pinned_playlist_ids
        .iter()
        .filter_map(|id| id_to_name.get(id).cloned())
        .collect();

    let cloud_playlists = playlists
        .iter()
        .map(|p| CloudPlaylistItem {
            name: p.name.clone(),
            description: p.description.clone(),
            created_at: p.created_at,
            track_paths: p.track_paths.clone(),
            cover_png_base64: encode_small_file_base64(p.custom_cover_path.as_deref()),
        })
        .collect();

    CloudProfileDoc {
        app: "Symphotific".to_string(),
        developer: "fewergvg".to_string(),
        schema_version: 1,
        updated_at,
        settings: CloudProfileSettings {
            theme: settings.theme.clone(),
            auto_check_updates: Some(settings.auto_check_updates),
            gdrive_auto_sync_log: Some(settings.gdrive.auto_backup_log),
            gdrive_max_cache_mb: Some(settings.gdrive.max_cache_mb),
            gdrive_preload_count: Some(settings.gdrive.preload_count.min(10)),
            gemini: Some(settings.gemini.clone()),
            spotify_canvas: Some(settings.spotify_canvas.clone()),
            lastfm: Some(settings.lastfm.clone()),
            home_layout: Some(CloudHomeLayout {
                sections: settings.home_layout.sections.clone(),
                pinned_playlist_names: pinned_names,
                custom_heading: settings.home_layout.custom_heading.clone(),
                show_hero_stats: settings.home_layout.show_hero_stats,
                compact_cards: settings.home_layout.compact_cards,
            }),
        },
        favorites: favorites.to_vec(),
        playlists: cloud_playlists,
        custom_app_icon_png_base64: encode_small_file_base64(settings.custom_app_icon.as_deref()),
    }
}

pub async fn sync_cloud_profile() -> Result<GDriveProfileSyncResult, String> {
    let _guard = SYNC_LOCK.lock().await;
    let token = ensure_access_token().await?;
    let client = drive_http_client(45)?;
    let folder_id = find_or_create_backup_folder(&client, &token).await?;
    let existing_file_id = find_existing_profile_file_id(&client, &token, &folder_id).await;

    let mut remote_doc: Option<CloudProfileDoc> = None;
    if let Some(ref fid) = existing_file_id {
        let resp = client
            .get(format!("{}/files/{}", DRIVE_API_BASE, fid))
            .bearer_auth(&token)
            .query(&[("alt", "media")])
            .send()
            .await
            .map_err(|e| format!("Failed downloading cloud profile from Google Drive: {}", e))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status.is_success() {
            if let Ok(parsed) = serde_json::from_str::<CloudProfileDoc>(&text) {
                remote_doc = Some(parsed);
            }
        }
    }

    let local_settings = library::load_app_settings();
    let local_updated_at = local_settings.gdrive.profile_updated_at;
    let remote_updated_at = remote_doc.as_ref().map(|d| d.updated_at).unwrap_or(0);
    let remote_newer = local_updated_at == 0 || remote_updated_at > local_updated_at;

    let mut pulled_settings = false;
    let mut pulled_playlists = 0usize;
    let mut pulled_icon = false;
    let mut next_settings = local_settings.clone();

    if let Some(ref rdoc) = remote_doc {
        let (merged, s_changed) = merge_cloud_profile_settings(&local_settings, local_updated_at, rdoc);
        next_settings = merged;
        pulled_settings = s_changed;

        // Custom App Icon restore
        if let Some(ref b64) = rdoc.custom_app_icon_png_base64 {
            let need_icon = next_settings
                .custom_app_icon
                .as_deref()
                .map(|p| !Path::new(p).is_file())
                .unwrap_or(true)
                || remote_newer;
            if need_icon {
                if let Ok(bytes) = STANDARD.decode(b64.trim()) {
                    if let Ok(saved_path) = tokio::task::spawn_blocking(move || library::save_custom_app_icon_bytes(&bytes))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    {
                        next_settings.custom_app_icon = Some(saved_path.to_string_lossy().to_string());
                        pulled_icon = true;
                        pulled_settings = true;
                    }
                }
            }
        }

        // Playlists & custom covers merge
        if !rdoc.playlists.is_empty() {
            let remote_pls = rdoc.playlists.clone();
            let count = tokio::task::spawn_blocking(move || -> Result<usize, String> {
                let mut local_pls = library::get_playlists()?;
                let mut added_count = 0usize;
                for rpl in remote_pls {
                    let key = rpl.name.trim().to_lowercase();
                    if key.is_empty() {
                        continue;
                    }
                    let existing_opt = local_pls
                        .iter()
                        .find(|p| p.name.trim().to_lowercase() == key)
                        .cloned();
                    let target_pl = match existing_opt {
                        Some(p) => p,
                        None => {
                            let created = library::create_playlist(&rpl.name, &rpl.description)?;
                            local_pls.push(created.clone());
                            added_count += 1;
                            created
                        }
                    };
                    let existing_set: HashSet<String> = target_pl.track_paths.iter().cloned().collect();
                    let missing_paths: Vec<String> = rpl
                        .track_paths
                        .into_iter()
                        .filter(|p| !existing_set.contains(p))
                        .collect();
                    if !missing_paths.is_empty() {
                        library::add_tracks_to_playlist(target_pl.id, &missing_paths)?;
                    }
                    if let Some(ref cover_b64) = rpl.cover_png_base64 {
                        let need_cover = target_pl
                            .custom_cover_path
                            .as_deref()
                            .map(|cp| !Path::new(cp).is_file())
                            .unwrap_or(true)
                            || remote_newer;
                        if need_cover {
                            if let Ok(bytes) = STANDARD.decode(cover_b64.trim()) {
                                let _ = library::save_playlist_cover_bytes(target_pl.id, &bytes);
                            }
                        }
                    }
                }
                Ok(added_count)
            })
            .await
            .map_err(|e| e.to_string())??;
            pulled_playlists = count;
        }

        // Favorites merge
        if !rdoc.favorites.is_empty() {
            let favs = rdoc.favorites.clone();
            let _ = tokio::task::spawn_blocking(move || library::mark_favorites(&favs)).await;
        }

        // Resolve pinnedPlaylistNames -> pinnedPlaylistIds when remote is newer
        if remote_newer {
            if let Some(ref rh) = rdoc.settings.home_layout {
                if !rh.pinned_playlist_names.is_empty() {
                    let latest_pls = tokio::task::spawn_blocking(library::get_playlists)
                        .await
                        .map_err(|e| e.to_string())??;
                    let name_map: HashMap<String, i64> = latest_pls
                        .into_iter()
                        .map(|p| (p.name.trim().to_lowercase(), p.id))
                        .collect();
                    next_settings.home_layout.pinned_playlist_ids = rh
                        .pinned_playlist_names
                        .iter()
                        .filter_map(|n| name_map.get(&n.trim().to_lowercase()).copied())
                        .collect();
                    pulled_settings = true;
                } else if !next_settings.home_layout.pinned_playlist_ids.is_empty() {
                    next_settings.home_layout.pinned_playlist_ids.clear();
                    pulled_settings = true;
                }
            }
        }
    }

    let final_playlists = tokio::task::spawn_blocking(library::get_playlists)
        .await
        .map_err(|e| e.to_string())??;
    let mut fav_set: HashSet<String> = tokio::task::spawn_blocking(library::get_favorite_paths)
        .await
        .map_err(|e| e.to_string())??
        .into_iter()
        .collect();
    if let Some(ref rdoc) = remote_doc {
        for f in &rdoc.favorites {
            fav_set.insert(f.clone());
        }
    }
    let merged_favs: Vec<String> = fav_set.into_iter().collect();

    let now_secs = unix_now();
    let effective_updated_at = remote_updated_at.max(local_updated_at).max(1);
    let mut doc_to_upload = build_cloud_profile_doc(&next_settings, &final_playlists, &merged_favs, effective_updated_at);
    // Keep remote custom icon if local didn't have one (or vice versa already decoded above)
    if doc_to_upload.custom_app_icon_png_base64.is_none() {
        doc_to_upload.custom_app_icon_png_base64 = remote_doc.as_ref().and_then(|d| d.custom_app_icon_png_base64.clone());
    }

    let should_push = match remote_doc {
        None => true,
        Some(ref rdoc) => {
            local_updated_at > rdoc.updated_at
                || (rdoc.settings.gemini.as_ref().map(|g| g.api_key.trim().is_empty()).unwrap_or(true)
                    && !next_settings.gemini.api_key.trim().is_empty())
                || (rdoc.settings.spotify_canvas.as_ref().map(|s| s.client_id.trim().is_empty()).unwrap_or(true)
                    && !next_settings.spotify_canvas.client_id.trim().is_empty())
                || (rdoc.settings.lastfm.as_ref().map(|l| l.api_key.trim().is_empty()).unwrap_or(true)
                    && !next_settings.lastfm.api_key.trim().is_empty())
                || doc_to_upload.playlists.len() > rdoc.playlists.len()
                || doc_to_upload.favorites.len() > rdoc.favorites.len()
                || (rdoc.custom_app_icon_png_base64.is_none() && doc_to_upload.custom_app_icon_png_base64.is_some())
        }
    };

    let mut final_file_id = existing_file_id.clone();
    let mut pushed = false;
    if should_push {
        if local_updated_at > remote_updated_at {
            doc_to_upload.updated_at = local_updated_at;
        } else if doc_to_upload.updated_at == 0 {
            doc_to_upload.updated_at = now_secs;
        }
        let json_payload = serde_json::to_string_pretty(&doc_to_upload).map_err(|e| e.to_string())?;
        let new_id = upload_drive_json_file(
            &client,
            &token,
            &folder_id,
            existing_file_id.as_deref(),
            PROFILE_SYNC_FILE_NAME,
            &json_payload,
        )
        .await?;
        final_file_id = Some(new_id);
        pushed = true;
    }

    next_settings.gdrive.backup_folder_id = Some(folder_id);
    if let Some(ref fid) = final_file_id {
        next_settings.gdrive.profile_file_id = Some(fid.clone());
    }
    next_settings.gdrive.profile_updated_at = doc_to_upload.updated_at.max(next_settings.gdrive.profile_updated_at);
    let _ = library::save_app_settings(&next_settings);

    Ok(GDriveProfileSyncResult {
        pulled_settings,
        pulled_playlists,
        pulled_icon,
        pushed,
        synced_at: now_secs,
        file_name: PROFILE_SYNC_FILE_NAME.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_pkce_s256_challenge() {
        let (verifier, challenge) = generate_pkce_pair();
        assert!(verifier.len() >= 43);
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, expected);
    }

    #[test]
    fn parses_google_desktop_credentials_json() {
        let raw = r#"{
            "installed": {
                "client_id": "123456-abc.apps.googleusercontent.com",
                "client_secret": "GOCSPX-secret123",
                "redirect_uris": ["http://localhost"]
            }
        }"#;
        let creds = parse_credentials_json(raw).unwrap();
        assert_eq!(creds.client_id, "123456-abc.apps.googleusercontent.com");
        assert_eq!(creds.client_secret, "GOCSPX-secret123");
    }

    #[test]
    fn parses_oauth_callback_request_query() {
        let req = "GET /callback?state=xyz123&code=4%2F0AfJohX%2Babc&scope=drive HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        let (code, state) = parse_oauth_callback_request(req).unwrap();
        assert_eq!(code, "4/0AfJohX+abc");
        assert_eq!(state, "xyz123");

        let denied = "GET /callback?error=access_denied HTTP/1.1\r\n";
        assert!(parse_oauth_callback_request(denied).is_err());
    }

    #[test]
    fn recognizes_supported_drive_audio_files() {
        assert!(is_supported_audio_drive_item("Albums", DRIVE_FOLDER_MIME));
        assert!(is_supported_audio_drive_item("01 Track.flac", "application/octet-stream"));
        assert!(is_supported_audio_drive_item("song", "audio/flac"));
        assert!(!is_supported_audio_drive_item("notes.txt", "text/plain"));
    }

    #[test]
    fn builds_multipart_related_upload_body() {
        let body = build_multipart_related_body(
            r#"{"name":"backup.json"}"#,
            "application/json",
            b"{\"entries\":[]}",
            "test_boundary",
        );
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("--test_boundary\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{\"name\":\"backup.json\"}\r\n"));
        assert!(text.contains("--test_boundary\r\nContent-Type: application/json\r\n\r\n{\"entries\":[]}\r\n--test_boundary--"));
    }

    #[test]
    fn counts_local_entries_missing_from_remote_cross_device() {
        let local = vec![
            ListeningLogEntry {
                id: 1,
                track_path: "/home/linux/Music/Song1.flac".to_string(),
                title: "Song One".to_string(),
                artist: "Artist A".to_string(),
                album: "Album 1".to_string(),
                album_artist: "Artist A".to_string(),
                duration_ms: 200_000,
                sample_rate: Some(96_000),
                bit_depth: Some(24),
                format: "FLAC".to_string(),
                cover_path: None,
                audio_device: None,
                bit_perfect: true,
                played_at: 1_700_000_100,
            },
            ListeningLogEntry {
                id: 2,
                track_path: "/home/linux/Music/Song2.flac".to_string(),
                title: "Song Two".to_string(),
                artist: "Artist B".to_string(),
                album: "Album 2".to_string(),
                album_artist: "Artist B".to_string(),
                duration_ms: 180_000,
                sample_rate: Some(44_100),
                bit_depth: Some(16),
                format: "FLAC".to_string(),
                cover_path: None,
                audio_device: None,
                bit_perfect: true,
                played_at: 1_700_000_200,
            },
        ];

        // Same Song One recorded on another device with different path & casing
        let remote = vec![ListeningLogEntry {
            id: 99,
            track_path: "/storage/emulated/0/Music/Song1.flac".to_string(),
            title: "song one ".to_string(),
            artist: "artist a".to_string(),
            album: "Album 1".to_string(),
            album_artist: "Artist A".to_string(),
            duration_ms: 200_000,
            sample_rate: Some(96_000),
            bit_depth: Some(24),
            format: "FLAC".to_string(),
            cover_path: None,
            audio_device: None,
            bit_perfect: false,
            played_at: 1_700_000_100,
        }];

        assert_eq!(count_entries_missing_from_remote(&local, &remote), 1);
    }

    #[test]
    fn deserializes_files_list_with_next_page_token() {
        let json = r#"{
            "nextPageToken": "tok_page_2",
            "files": [
                {"id": "f1", "name": "01 Intro.flac", "mimeType": "audio/flac", "size": "12345"}
            ]
        }"#;
        let parsed: RawFilesListResponse = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.next_page_token.as_deref(), Some("tok_page_2"));
        assert_eq!(parsed.files.len(), 1);
        assert_eq!(parsed.files[0].name, "01 Intro.flac");
    }

    #[test]
    fn builds_canonical_gdrive_uri() {
        assert_eq!(
            canonical_gdrive_uri("abc123XYZ", "01 Track.flac"),
            "gdrive://abc123XYZ/01 Track.flac"
        );
    }

    #[test]
    fn merges_cloud_profile_keys_and_settings_without_wiping_local() {
        let mut local = AppSettings::default();
        local.music_dirs = vec!["/home/user/Lossless".to_string()];
        local.spotify_canvas.client_id = "existing-id".to_string();

        let remote = CloudProfileDoc {
            app: "Symphotific".to_string(),
            developer: "fewergvg".to_string(),
            schema_version: 1,
            updated_at: 1_796_463_000,
            settings: CloudProfileSettings {
                theme: "amoled".to_string(),
                auto_check_updates: Some(true),
                gemini: Some(GeminiLyricsSettings {
                    enabled: true,
                    api_key: "AIzaRemoteGemini".to_string(),
                    model: "gemini-3.5-flash-lite".to_string(),
                    target_language: "Japanese".to_string(),
                    show_romanization: true,
                    show_translation: true,
                    auto_generate: true,
                }),
                spotify_canvas: Some(SpotifyCanvasSettings {
                    enabled: true,
                    client_id: "".to_string(),
                    client_secret: "remote-sp-secret".to_string(),
                    style: "visualizer".to_string(),
                    intensity: 0.9,
                    show_visualizer: true,
                    prefer_spotify_art: true,
                }),
                home_layout: Some(CloudHomeLayout {
                    sections: crate::models::default_home_sections(),
                    pinned_playlist_names: vec!["Late Night FLAC".to_string()],
                    custom_heading: "Studio Deck".to_string(),
                    show_hero_stats: false,
                    compact_cards: true,
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let (merged, changed) = merge_cloud_profile_settings(&local, 0, &remote);
        assert!(changed);
        assert_eq!(merged.music_dirs, vec!["/home/user/Lossless".to_string()]);
        assert_eq!(merged.theme, "amoled");
        assert_eq!(merged.gemini.api_key, "AIzaRemoteGemini");
        assert_eq!(merged.spotify_canvas.client_id, "existing-id"); // not overwritten by blank remote
        assert_eq!(merged.spotify_canvas.client_secret, "remote-sp-secret");
        assert_eq!(merged.spotify_canvas.style, "visualizer");
        assert_eq!(merged.home_layout.custom_heading, "Studio Deck");
        assert!(!merged.home_layout.show_hero_stats);
        assert!(merged.home_layout.compact_cards);
    }

    #[test]
    fn merges_and_clamps_gdrive_preload_count() {
        let local = AppSettings::default();
        assert_eq!(local.gdrive.preload_count, 1);

        let remote = CloudProfileDoc {
            app: "Symphotific".to_string(),
            developer: "fewergvg".to_string(),
            schema_version: 1,
            updated_at: 1_796_500_000,
            settings: CloudProfileSettings {
                gdrive_preload_count: Some(25),
                ..Default::default()
            },
            ..Default::default()
        };

        let (merged, changed) = merge_cloud_profile_settings(&local, 0, &remote);
        assert!(changed);
        assert_eq!(merged.gdrive.preload_count, 10);
    }
}
