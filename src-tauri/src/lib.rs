mod audio;
mod gdrive;
mod gemini;
mod lastfm;
mod library;
mod lyrics;
mod models;
mod mpris;
mod spotify;
mod updater;

use audio::AudioEngine;
use models::{
    AppSettings, AudioDevice, EqualizerSettings, GDriveBackupResult, GDriveCredentials, GDriveItem,
    GDriveProfileSyncResult, GDriveRestoreResult, GDriveStatus, GDriveSyncResult, LastFmAuthToken,
    LastFmStatus, ListeningLogEntry, LyricsPayload, PipeWireStatus, PlaybackState, Playlist,
    SpotifyTrackVisual, Track, TrackTechnicalInfo, UpdateInfo,
};
use mpris::MprisHandle;
use std::process::Command;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

struct AppState {
    audio: Arc<AudioEngine>,
    mpris: MprisHandle,
}

#[tauri::command]
fn get_settings() -> AppSettings {
    library::load_app_settings()
}

#[tauri::command]
fn save_settings(settings: AppSettings, state: State<AppState>) -> Result<AppSettings, String> {
    library::save_app_settings(&settings)?;
    library::touch_profile_updated_at();
    let refreshed = library::load_app_settings();
    state.audio.apply_initial_settings(
        refreshed.bit_perfect,
        refreshed.pipewire_auto_rate,
        &refreshed.audio_device,
        refreshed.volume,
        &refreshed.replaygain_mode,
        refreshed.gapless,
        refreshed.eq.clone(),
    );
    Ok(refreshed)
}

#[tauri::command]
async fn pick_music_folder() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        // Try zenity first, then kdialog (both work seamlessly via xdg-desktop-portal on Wayland/Hyprland)
        if let Ok(out) = Command::new("zenity")
            .args([
                "--file-selection",
                "--directory",
                "--title=Select Music Folder",
            ])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Ok(Some(s));
                }
            } else {
                return Ok(None);
            }
        }

        if let Ok(out) = Command::new("kdialog")
            .args(["--getexistingdirectory", "--title", "Select Music Folder"])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Ok(Some(s));
                }
            } else {
                return Ok(None);
            }
        }

        Err("Neither zenity nor kdialog is installed — enter the folder path manually.".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn apply_window_icon(app: &AppHandle, path: &std::path::Path) -> Result<(), String> {
    let (rgba, w, h) = library::load_rgba_icon(path)?;
    if let Some(win) = app.get_webview_window("main") {
        win.set_icon(tauri::image::Image::new_owned(rgba, w, h))
            .map_err(|e| format!("Failed updating window icon: {}", e))?;
    }
    Ok(())
}

async fn pick_local_file(
    title: &'static str,
    zenity_filter: &'static str,
    kdialog_filter: &'static str,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        if let Ok(out) = Command::new("zenity")
            .args([
                "--file-selection",
                &format!("--title={}", title),
                &format!("--file-filter={}", zenity_filter),
            ])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Ok(Some(s));
                }
            } else {
                return Ok(None);
            }
        }

        if let Ok(out) = Command::new("kdialog")
            .args(["--getopenfilename", ".", kdialog_filter])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Ok(Some(s));
                }
            } else {
                return Ok(None);
            }
        }

        Err("Neither zenity nor kdialog is installed.".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_and_set_custom_app_icon(app: AppHandle) -> Result<Option<String>, String> {
    let Some(source_str) = pick_local_file(
        "Select Custom App Icon",
        "Images | *.png *.jpg *.jpeg *.webp *.PNG *.JPG *.JPEG *.WEBP",
        "*.png *.jpg *.jpeg *.webp|Image Files",
    )
    .await?
    else {
        return Ok(None);
    };
    let source_path = std::path::PathBuf::from(source_str);
    let saved_path = tokio::task::spawn_blocking(move || {
        library::save_custom_app_icon_from_file(&source_path)
    })
    .await
    .map_err(|e| e.to_string())??;

    let _ = apply_window_icon(&app, &saved_path);
    let saved_str = saved_path.to_string_lossy().to_string();
    let mut settings = library::load_app_settings();
    settings.custom_app_icon = Some(saved_str.clone());
    library::save_app_settings(&settings)?;
    library::touch_profile_updated_at();
    Ok(Some(saved_str))
}

#[tauri::command]
async fn reset_custom_app_icon(app: AppHandle) -> Result<(), String> {
    tokio::task::spawn_blocking(library::remove_custom_app_icon)
        .await
        .map_err(|e| e.to_string())??;

    let mut settings = library::load_app_settings();
    settings.custom_app_icon = None;
    library::save_app_settings(&settings)?;
    library::touch_profile_updated_at();

    if let Ok(default_img) = image::load_from_memory(include_bytes!("../icons/icon.png")) {
        let rgba = default_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.set_icon(tauri::image::Image::new_owned(rgba.into_raw(), w, h));
        }
    }
    Ok(())
}

#[tauri::command]
async fn get_library() -> Result<Vec<Track>, String> {
    tokio::task::spawn_blocking(library::get_all_tracks)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn scan_library(dirs: Vec<String>, app: AppHandle) -> Result<Vec<Track>, String> {
    let mut settings = library::load_app_settings();
    if !dirs.is_empty() {
        settings.music_dirs = dirs.clone();
        let _ = library::save_app_settings(&settings);
    }
    let target_dirs = if dirs.is_empty() {
        settings.music_dirs
    } else {
        dirs
    };

    tokio::task::spawn_blocking(move || {
        library::scan_directories(&target_dirs, |progress| {
            let _ = app.emit("scan-progress", progress);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_track_technical_info(path: String) -> Result<TrackTechnicalInfo, String> {
    tokio::task::spawn_blocking(move || library::get_track_technical_info(&path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn toggle_favorite(path: String) -> Result<bool, String> {
    let fav = library::toggle_favorite(&path)?;
    library::touch_profile_updated_at();
    Ok(fav)
}

#[tauri::command]
fn record_play(path: String, state: State<AppState>) -> Result<(), String> {
    let (dev, bp) = {
        let st = state.audio.state.lock();
        (st.audio_device.clone(), st.bit_perfect)
    };
    library::record_play_with_context(&path, Some(&dev), bp)
}

#[tauri::command]
async fn get_listening_log(limit: Option<u32>) -> Result<Vec<ListeningLogEntry>, String> {
    tokio::task::spawn_blocking(move || library::get_listening_log(limit))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn delete_listening_log_entry(id: i64) -> Result<(), String> {
    library::delete_listening_log_entry(id)
}

#[tauri::command]
fn clear_listening_log() -> Result<(), String> {
    library::clear_listening_log()
}

#[tauri::command]
async fn export_listening_log(
    format: String,
    from_ts: Option<i64>,
    to_ts: Option<i64>,
    search: Option<String>,
    hires_only: Option<bool>,
    bit_perfect_only: Option<bool>,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let ext = match format.trim().to_lowercase().as_str() {
            "csv" => "csv",
            "json" => "json",
            "markdown" | "md" => "md",
            "m3u8" | "m3u" => "m3u8",
            other => return Err(format!("Unsupported export format: {}", other)),
        };

        let all = library::get_listening_log(None)?;
        let filtered = library::filter_listening_log(
            all,
            from_ts,
            to_ts,
            search.as_deref(),
            hires_only.unwrap_or(false),
            bit_perfect_only.unwrap_or(false),
        );
        let content = library::format_listening_log_export(&filtered, ext)?;

        let base_dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let default_name = format!(
            "symphotific-listening-log-{}.{}",
            library::format_unix_compact_date(now_secs),
            ext
        );
        let default_path = base_dir.join(&default_name);
        let default_str = default_path.to_string_lossy().to_string();

        let chosen_path = if let Ok(out) = Command::new("zenity")
            .args([
                "--file-selection",
                "--save",
                "--confirm-overwrite",
                "--title=Export Listening Log",
                &format!("--filename={}", default_str),
            ])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if s.is_empty() {
                    return Ok(None);
                }
                std::path::PathBuf::from(s)
            } else {
                return Ok(None);
            }
        } else if let Ok(out) = Command::new("kdialog")
            .args(["--getsavefilename", &default_str])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if s.is_empty() {
                    return Ok(None);
                }
                std::path::PathBuf::from(s)
            } else {
                return Ok(None);
            }
        } else {
            default_path
        };

        let final_path = if chosen_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case(ext))
            .unwrap_or(false)
        {
            chosen_path
        } else {
            chosen_path.with_extension(ext)
        };

        std::fs::write(&final_path, content.as_bytes()).map_err(|e| e.to_string())?;
        Ok(Some(final_path.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------- Playlists ----------

#[tauri::command]
fn get_playlists() -> Result<Vec<Playlist>, String> {
    library::get_playlists()
}

#[tauri::command]
fn create_playlist(name: String, description: Option<String>) -> Result<Playlist, String> {
    let pl = library::create_playlist(&name, description.as_deref().unwrap_or(""))?;
    library::touch_profile_updated_at();
    Ok(pl)
}

#[tauri::command]
fn rename_playlist(id: i64, name: String) -> Result<(), String> {
    library::rename_playlist(id, &name)?;
    library::touch_profile_updated_at();
    Ok(())
}

#[tauri::command]
fn delete_playlist(id: i64) -> Result<(), String> {
    library::delete_playlist(id)?;
    library::touch_profile_updated_at();
    Ok(())
}

#[tauri::command]
fn add_tracks_to_playlist(playlist_id: i64, paths: Vec<String>) -> Result<(), String> {
    library::add_tracks_to_playlist(playlist_id, &paths)?;
    library::touch_profile_updated_at();
    Ok(())
}

#[tauri::command]
fn remove_track_from_playlist(playlist_id: i64, path: String) -> Result<(), String> {
    library::remove_track_from_playlist(playlist_id, &path)?;
    library::touch_profile_updated_at();
    Ok(())
}

#[tauri::command]
async fn pick_and_set_playlist_cover(playlist_id: i64) -> Result<Option<String>, String> {
    let Some(source_str) = pick_local_file(
        "Select Playlist Cover Image",
        "Images | *.png *.jpg *.jpeg *.webp *.PNG *.JPG *.JPEG *.WEBP",
        "*.png *.jpg *.jpeg *.webp|Image Files",
    )
    .await?
    else {
        return Ok(None);
    };
    let source_path = std::path::PathBuf::from(source_str);
    let saved = tokio::task::spawn_blocking(move || {
        library::set_playlist_cover_from_file(playlist_id, &source_path)
    })
    .await
    .map_err(|e| e.to_string())??;
    library::touch_profile_updated_at();
    Ok(Some(saved))
}

#[tauri::command]
fn reset_playlist_cover(playlist_id: i64) -> Result<(), String> {
    library::reset_playlist_cover(playlist_id)?;
    library::touch_profile_updated_at();
    Ok(())
}

// ---------- Spotify Web API & Audio Canvas ----------

#[tauri::command]
async fn spotify_test_connection(client_id: String, client_secret: String) -> Result<String, String> {
    spotify::test_spotify_credentials(&client_id, &client_secret).await
}

#[tauri::command]
async fn get_track_canvas_visual(
    track_path: String,
    title: String,
    artist: String,
    album: String,
) -> Result<SpotifyTrackVisual, String> {
    let settings = library::load_app_settings();
    if !settings.spotify_canvas.enabled {
        return Ok(SpotifyTrackVisual::default());
    }
    spotify::fetch_track_visual(
        &track_path,
        &title,
        &artist,
        &album,
        &settings.spotify_canvas.client_id,
        &settings.spotify_canvas.client_secret,
    )
    .await
}

#[tauri::command]
async fn pick_and_set_track_canvas(track_path: String) -> Result<Option<SpotifyTrackVisual>, String> {
    let Some(source_str) = pick_local_file(
        "Select Canvas Video / Animated Artwork",
        "Media | *.mp4 *.webm *.mov *.m4v *.gif *.png *.jpg *.jpeg *.webp *.MP4 *.WEBM *.GIF *.PNG *.JPG",
        "*.mp4 *.webm *.mov *.gif *.png *.jpg *.jpeg *.webp|Video or Image Files",
    )
    .await?
    else {
        return Ok(None);
    };
    let source_path = std::path::PathBuf::from(source_str);
    let track_clone = track_path.clone();
    tokio::task::spawn_blocking(move || library::set_track_canvas_from_file(&track_clone, &source_path))
        .await
        .map_err(|e| e.to_string())??;

    let settings = library::load_app_settings();
    let visual = spotify::fetch_track_visual(
        &track_path,
        "",
        "",
        "",
        &settings.spotify_canvas.client_id,
        &settings.spotify_canvas.client_secret,
    )
    .await?;
    Ok(Some(visual))
}

#[tauri::command]
fn clear_track_canvas(track_path: String) -> Result<(), String> {
    library::clear_track_canvas(&track_path)
}

// ---------- Lyrics ----------

#[tauri::command]
async fn get_lyrics(path: String) -> LyricsPayload {
    tokio::task::spawn_blocking(move || {
        let mut payload = lyrics::load_lyrics_for_track(&path);
        let settings = library::load_app_settings();
        if settings.gemini.enabled && payload.synced && !payload.lines.is_empty() {
            gemini::hydrate_cached_annotations(&mut payload, &settings.gemini.target_language);
        }
        payload
    })
    .await
    .unwrap_or(LyricsPayload {
        synced: false,
        word_synced: false,
        source: "None".to_string(),
        lines: vec![],
        raw_text: String::new(),
        offset_ms: 0,
    })
}

#[tauri::command]
async fn fetch_online_lyrics(
    path: String,
    title: String,
    artist: String,
    album: String,
    duration_ms: u64,
    save_sidecar: bool,
    prefer_word_lyrics: Option<bool>,
    keep_existing_if_no_word: Option<bool>,
) -> Result<LyricsPayload, String> {
    let mut payload = lyrics::fetch_online_lyrics(
        &path,
        &title,
        &artist,
        &album,
        duration_ms,
        save_sidecar,
        prefer_word_lyrics.unwrap_or(true),
        keep_existing_if_no_word.unwrap_or(false),
    )
    .await?;

    let settings = library::load_app_settings();
    if settings.gemini.enabled && payload.synced && !payload.lines.is_empty() {
        gemini::hydrate_cached_annotations(&mut payload, &settings.gemini.target_language);
    }
    Ok(payload)
}

#[tauri::command]
async fn gemini_annotate_lyrics(
    payload: LyricsPayload,
    title: String,
    artist: String,
    force: Option<bool>,
) -> Result<LyricsPayload, String> {
    gemini::annotate_lyrics(payload, &title, &artist, force.unwrap_or(false)).await
}

#[tauri::command]
async fn gemini_test_connection(api_key: String, model: String) -> Result<String, String> {
    gemini::test_connection(&api_key, &model).await
}

#[tauri::command]
fn save_lyrics_offset(path: String, offset_ms: i64) -> Result<(), String> {
    library::set_lyrics_offset(&path, offset_ms)
}

// ---------- Audio / DAC / PipeWire ----------

#[tauri::command]
async fn get_audio_devices() -> Vec<AudioDevice> {
    tokio::task::spawn_blocking(audio::list_audio_devices)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn get_pipewire_status() -> PipeWireStatus {
    tokio::task::spawn_blocking(audio::get_pipewire_status)
        .await
        .unwrap_or(PipeWireStatus {
            available: false,
            clock_rate: None,
            force_rate: None,
            allowed_rates: vec![],
            quantum: None,
            multi_rate_configured: false,
            config_path: String::new(),
        })
}

#[tauri::command]
async fn install_pipewire_bitperfect() -> Result<PipeWireStatus, String> {
    tokio::task::spawn_blocking(audio::install_pipewire_bitperfect_config)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn play_track(
    path: String,
    sample_rate: Option<u32>,
    bit_depth: Option<u8>,
    format: Option<String>,
    state: State<AppState>,
) -> Result<(), String> {
    let (dev, bp) = {
        let st = state.audio.state.lock();
        (st.audio_device.clone(), st.bit_perfect)
    };
    let _ = library::record_play_with_context(&path, Some(&dev), bp);
    state
        .audio
        .play_file(&path, sample_rate, bit_depth, format, None, false)
}

#[tauri::command]
fn set_next_track(
    path: Option<String>,
    sample_rate: Option<u32>,
    bit_depth: Option<u8>,
    format: Option<String>,
    state: State<AppState>,
) {
    state
        .audio
        .set_next_track(path, sample_rate, bit_depth, format);
}

#[tauri::command]
fn toggle_pause(state: State<AppState>) -> bool {
    state.audio.toggle_pause()
}

#[tauri::command]
fn stop_playback(state: State<AppState>) {
    state.audio.stop();
}

#[tauri::command]
fn seek_to(position_ms: u64, state: State<AppState>) {
    state.audio.seek_to(position_ms);
}

#[tauri::command]
fn set_volume(volume: f64, state: State<AppState>) {
    state.audio.set_volume(volume);
    let mut settings = library::load_app_settings();
    settings.volume = volume.clamp(0.0, 100.0);
    let _ = library::save_app_settings(&settings);
}

#[tauri::command]
fn toggle_mute(state: State<AppState>) -> bool {
    state.audio.toggle_mute()
}

#[tauri::command]
fn set_bit_perfect(enabled: bool, state: State<AppState>) {
    state.audio.set_bit_perfect(enabled);
    let mut settings = library::load_app_settings();
    settings.bit_perfect = enabled;
    let _ = library::save_app_settings(&settings);
}

#[tauri::command]
fn set_pipewire_auto_rate(enabled: bool, state: State<AppState>) {
    state.audio.set_pipewire_auto_rate(enabled);
    let mut settings = library::load_app_settings();
    settings.pipewire_auto_rate = enabled;
    let _ = library::save_app_settings(&settings);
}

#[tauri::command]
fn set_gapless(enabled: bool, state: State<AppState>) {
    state.audio.set_gapless(enabled);
    let mut settings = library::load_app_settings();
    settings.gapless = enabled;
    let _ = library::save_app_settings(&settings);
}

#[tauri::command]
fn set_replaygain(mode: String, state: State<AppState>) {
    state.audio.set_replaygain(&mode);
    let mut settings = library::load_app_settings();
    settings.replaygain_mode = mode;
    let _ = library::save_app_settings(&settings);
}

#[tauri::command]
fn set_playback_speed(speed: f64, state: State<AppState>) {
    state.audio.set_playback_speed(speed);
}

#[tauri::command]
fn set_equalizer(eq: EqualizerSettings, state: State<AppState>) {
    state.audio.set_equalizer(eq.clone());
    let mut settings = library::load_app_settings();
    settings.eq = eq;
    let _ = library::save_app_settings(&settings);
}

#[tauri::command]
fn set_audio_device(device_id: String, state: State<AppState>) {
    state.audio.set_audio_device(&device_id);
    let mut settings = library::load_app_settings();
    settings.audio_device = device_id;
    let _ = library::save_app_settings(&settings);
}

#[tauri::command]
fn get_playback_state(state: State<AppState>) -> PlaybackState {
    state.audio.state.lock().clone()
}

#[tauri::command]
fn set_mpris_playback_options(shuffle: bool, repeat_mode: String, state: State<AppState>) {
    state.mpris.set_playback_options(shuffle, &repeat_mode);
}

// ---------- Last.fm ----------

#[tauri::command]
fn lastfm_get_status() -> LastFmStatus {
    lastfm::get_status()
}

#[tauri::command]
async fn lastfm_start_browser_auth(
    api_key: String,
    api_secret: String,
) -> Result<LastFmAuthToken, String> {
    lastfm::start_browser_auth(&api_key, &api_secret).await
}

#[tauri::command]
async fn lastfm_complete_browser_auth(
    api_key: String,
    api_secret: String,
    token: String,
) -> Result<LastFmStatus, String> {
    lastfm::complete_browser_auth(&api_key, &api_secret, &token).await
}

#[tauri::command]
async fn lastfm_login_mobile(
    api_key: String,
    api_secret: String,
    username: String,
    password: String,
) -> Result<LastFmStatus, String> {
    lastfm::login_mobile_session(&api_key, &api_secret, &username, &password).await
}

#[tauri::command]
fn lastfm_disconnect() -> Result<LastFmStatus, String> {
    lastfm::disconnect()
}

#[tauri::command]
async fn lastfm_now_playing(
    artist: String,
    track: String,
    album: String,
    album_artist: String,
    duration_secs: u64,
) -> Result<(), String> {
    lastfm::update_now_playing(&artist, &track, &album, &album_artist, duration_secs).await
}

#[tauri::command]
async fn lastfm_scrobble(
    artist: String,
    track: String,
    album: String,
    album_artist: String,
    duration_secs: u64,
    timestamp: i64,
) -> Result<bool, String> {
    lastfm::scrobble_track(
        &artist,
        &track,
        &album,
        &album_artist,
        duration_secs,
        timestamp,
    )
    .await
}

#[tauri::command]
async fn lastfm_flush_pending() -> Result<u32, String> {
    lastfm::flush_pending_scrobbles().await
}

#[tauri::command]
async fn lastfm_set_love(artist: String, track: String, loved: bool) -> Result<(), String> {
    lastfm::set_track_love(&artist, &track, loved).await
}

// ---------- Google Drive ----------

#[tauri::command]
fn gdrive_get_status() -> GDriveStatus {
    gdrive::get_status()
}

#[tauri::command]
fn gdrive_parse_credentials_json(raw: String) -> Result<GDriveCredentials, String> {
    gdrive::parse_credentials_json(&raw)
}

#[tauri::command]
async fn gdrive_connect(client_id: String, client_secret: String) -> Result<GDriveStatus, String> {
    gdrive::connect_oauth(&client_id, &client_secret).await
}

#[tauri::command]
fn gdrive_disconnect() -> Result<GDriveStatus, String> {
    gdrive::disconnect()
}

#[tauri::command]
async fn gdrive_list_files(
    folder_id: Option<String>,
    search: Option<String>,
) -> Result<Vec<GDriveItem>, String> {
    gdrive::list_files(folder_id.as_deref(), search.as_deref()).await
}

#[tauri::command]
async fn gdrive_list_folder_audio_recursive(folder_id: String) -> Result<Vec<GDriveItem>, String> {
    gdrive::list_folder_audio_recursive(&folder_id).await
}

#[tauri::command]
async fn gdrive_prepare_track(
    file_id: String,
    name: String,
    size_hint: Option<u64>,
    app: AppHandle,
) -> Result<Track, String> {
    gdrive::prepare_track(&file_id, &name, size_hint, &app).await
}

#[tauri::command]
async fn gdrive_preload_track(
    file_id: String,
    name: String,
    size_hint: Option<u64>,
) -> Result<Track, String> {
    gdrive::preload_track(&file_id, &name, size_hint).await
}

#[tauri::command]
async fn gdrive_backup_listening_log() -> Result<GDriveBackupResult, String> {
    gdrive::backup_listening_log().await
}

#[tauri::command]
async fn gdrive_restore_listening_log() -> Result<GDriveRestoreResult, String> {
    gdrive::restore_listening_log().await
}

#[tauri::command]
async fn gdrive_sync_listening_log() -> Result<GDriveSyncResult, String> {
    gdrive::sync_listening_log().await
}

#[tauri::command]
async fn gdrive_sync_profile(app: AppHandle) -> Result<GDriveProfileSyncResult, String> {
    let res = gdrive::sync_cloud_profile().await?;
    if res.pulled_icon {
        let settings = library::load_app_settings();
        if let Some(icon_path) = settings.custom_app_icon.as_deref() {
            let p = std::path::Path::new(icon_path);
            if p.is_file() {
                let _ = apply_window_icon(&app, p);
            }
        }
    }
    Ok(res)
}

#[tauri::command]
fn gdrive_clear_cache() -> Result<GDriveStatus, String> {
    gdrive::clear_cache()
}

// ---------- App Updates ----------

#[tauri::command]
async fn check_for_updates() -> Result<UpdateInfo, String> {
    updater::check_for_updates().await
}

#[tauri::command]
async fn install_app_update(
    download_url: Option<String>,
    file_name: Option<String>,
    release_url: String,
    app: AppHandle,
) -> Result<String, String> {
    updater::download_and_install_update(
        download_url.as_deref(),
        file_name.as_deref(),
        &release_url,
        &app,
    )
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let settings = library::load_app_settings();
    let audio = Arc::new(AudioEngine::new());
    audio.apply_initial_settings(
        settings.bit_perfect,
        settings.pipewire_auto_rate,
        &settings.audio_device,
        settings.volume,
        &settings.replaygain_mode,
        settings.gapless,
        settings.eq,
    );

    let mpris = MprisHandle::new();
    audio.set_mpris(mpris.clone());

    let audio_for_setup = audio.clone();
    let mpris_for_setup = mpris.clone();
    let audio_for_exit = audio.clone();
    let mpris_for_exit = mpris.clone();

    let custom_icon_on_boot = settings.custom_app_icon.clone();
    let app = tauri::Builder::default()
        .manage(AppState {
            audio: audio.clone(),
            mpris: mpris.clone(),
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Some(icon_path) = custom_icon_on_boot.as_deref() {
                let p = std::path::Path::new(icon_path);
                if p.is_file() {
                    let _ = apply_window_icon(&handle, p);
                }
            }
            audio_for_setup.spawn_observer(handle.clone());
            mpris_for_setup.start(audio_for_setup, handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            pick_music_folder,
            pick_and_set_custom_app_icon,
            reset_custom_app_icon,
            get_library,
            scan_library,
            get_track_technical_info,
            toggle_favorite,
            record_play,
            get_listening_log,
            delete_listening_log_entry,
            clear_listening_log,
            export_listening_log,
            get_playlists,
            create_playlist,
            rename_playlist,
            delete_playlist,
            add_tracks_to_playlist,
            remove_track_from_playlist,
            pick_and_set_playlist_cover,
            reset_playlist_cover,
            spotify_test_connection,
            get_track_canvas_visual,
            pick_and_set_track_canvas,
            clear_track_canvas,
            get_lyrics,
            fetch_online_lyrics,
            save_lyrics_offset,
            gemini_annotate_lyrics,
            gemini_test_connection,
            get_audio_devices,
            get_pipewire_status,
            install_pipewire_bitperfect,
            play_track,
            set_next_track,
            toggle_pause,
            stop_playback,
            seek_to,
            set_volume,
            toggle_mute,
            set_bit_perfect,
            set_pipewire_auto_rate,
            set_gapless,
            set_replaygain,
            set_playback_speed,
            set_equalizer,
            set_audio_device,
            get_playback_state,
            set_mpris_playback_options,
            lastfm_get_status,
            lastfm_start_browser_auth,
            lastfm_complete_browser_auth,
            lastfm_login_mobile,
            lastfm_disconnect,
            lastfm_now_playing,
            lastfm_scrobble,
            lastfm_flush_pending,
            lastfm_set_love,
            gdrive_get_status,
            gdrive_parse_credentials_json,
            gdrive_connect,
            gdrive_disconnect,
            gdrive_list_files,
            gdrive_list_folder_audio_recursive,
            gdrive_prepare_track,
            gdrive_preload_track,
            gdrive_backup_listening_log,
            gdrive_restore_listening_log,
            gdrive_sync_listening_log,
            gdrive_sync_profile,
            gdrive_clear_cache,
            check_for_updates,
            install_app_update,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Symphotific");

    app.run(move |app_handle, event| {
        if let RunEvent::Exit = event {
            mpris_for_exit.shutdown();
            audio_for_exit.shutdown();
            let _ = app_handle.state::<AppState>();
        }
    });
}
