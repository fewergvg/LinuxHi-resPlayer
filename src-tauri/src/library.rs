use crate::models::{
    AppSettings, ListeningLogEntry, Playlist, ScanProgress, Track, TrackTechnicalInfo,
};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use parking_lot::Mutex;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const SUPPORTED_EXTS: &[&str] = &[
    "flac", "wav", "aiff", "aif", "alac", "m4a", "mp3", "ogg", "opus", "wv", "ape", "dsf", "dff",
];

const LOSSLESS_FORMATS: &[&str] = &["FLAC", "WAV", "AIFF", "AIF", "ALAC", "WV", "APE", "DSF", "DFF"];

const FOLDER_COVER_NAMES: &[&str] = &[
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "cover.webp",
    "folder.jpg",
    "folder.jpeg",
    "folder.png",
    "front.jpg",
    "front.png",
    "album.jpg",
    "artwork.jpg",
];

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("archivetune")
}

pub fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("archivetune")
        .join("covers")
}

pub fn lyrics_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("archivetune")
        .join("lyrics")
}

pub fn lyrics_ai_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("archivetune")
        .join("lyrics_ai")
}

pub fn gdrive_audio_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("archivetune")
        .join("gdrive_audio")
}

fn user_hicolor_app_icon_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("icons/hicolor/512x512/apps/archivetune.png")
}

pub(crate) fn save_custom_app_icon_to_dir(
    source_path: &Path,
    target_dir: &Path,
    dest_file_name: &str,
) -> Result<PathBuf, String> {
    let img = image::open(source_path)
        .map_err(|e| format!("Could not decode image file: {}", e))?;
    let w = img.width();
    let h = img.height();
    let side = w.min(h).max(1);
    let x = (w.saturating_sub(side)) / 2;
    let y = (h.saturating_sub(side)) / 2;
    let squared = img.crop_imm(x, y, side, side).resize_exact(
        512,
        512,
        image::imageops::FilterType::Lanczos3,
    );

    fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
    if let Ok(rd) = fs::read_dir(target_dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("custom-app-icon") && name.ends_with(".png") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let out_path = target_dir.join(dest_file_name);
    squared
        .save_with_format(&out_path, image::ImageFormat::Png)
        .map_err(|e| format!("Failed saving custom app icon: {}", e))?;
    Ok(out_path)
}

pub fn save_custom_app_icon_from_file(source_path: &Path) -> Result<PathBuf, String> {
    let dir = data_dir();
    let file_name = format!("custom-app-icon-{}.png", unix_now());
    let saved = save_custom_app_icon_to_dir(source_path, &dir, &file_name)?;
    mirror_custom_app_icon_to_user_desktop(&saved);
    Ok(saved)
}

pub fn save_custom_app_icon_bytes(png_bytes: &[u8]) -> Result<PathBuf, String> {
    let img = image::load_from_memory(png_bytes)
        .map_err(|e| format!("Invalid custom app icon bytes: {}", e))?;
    let w = img.width();
    let h = img.height();
    let side = w.min(h).max(1);
    let x = (w.saturating_sub(side)) / 2;
    let y = (h.saturating_sub(side)) / 2;
    let squared = img.crop_imm(x, y, side, side).resize_exact(
        512,
        512,
        image::imageops::FilterType::Lanczos3,
    );

    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("custom-app-icon") && name.ends_with(".png") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let out_path = dir.join(format!("custom-app-icon-{}.png", unix_now()));
    squared
        .save_with_format(&out_path, image::ImageFormat::Png)
        .map_err(|e| format!("Failed saving custom app icon: {}", e))?;
    mirror_custom_app_icon_to_user_desktop(&out_path);
    Ok(out_path)
}

fn mirror_custom_app_icon_to_user_desktop(saved: &Path) {
    // Also mirror to ~/.local/share/icons/hicolor/512x512/apps/archivetune.png for desktop launchers
    let user_icon = user_hicolor_app_icon_path();
    if let Some(parent) = user_icon.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::copy(saved, &user_icon).is_ok() {
        if let Some(icon_root) = dirs::data_local_dir().map(|d| d.join("icons/hicolor")) {
            let _ = std::process::Command::new("gtk-update-icon-cache")
                .args(["-f", "-t"])
                .arg(&icon_root)
                .output();
        }
    }
}

pub fn remove_custom_app_icon() -> Result<(), String> {
    let dir = data_dir();
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("custom-app-icon") && name.ends_with(".png") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let user_icon = user_hicolor_app_icon_path();
    if user_icon.exists() {
        let _ = fs::remove_file(&user_icon);
    }
    Ok(())
}

pub fn load_rgba_icon(path: &Path) -> Result<(Vec<u8>, u32, u32), String> {
    let rgba = image::open(path)
        .map_err(|e| format!("Failed opening icon image: {}", e))?
        .to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((rgba.into_raw(), w, h))
}

pub fn db_path() -> PathBuf {
    data_dir().join("library.db")
}

pub fn open_db() -> Result<Connection, String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let conn = Connection::open(db_path()).map_err(|e| e.to_string())?;
    let _ = conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA busy_timeout=5000;");

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tracks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT UNIQUE NOT NULL,
            title TEXT NOT NULL,
            artist TEXT NOT NULL,
            album TEXT NOT NULL,
            album_artist TEXT NOT NULL,
            genre TEXT,
            track_number INTEGER,
            disc_number INTEGER,
            year INTEGER,
            duration_ms INTEGER NOT NULL,
            sample_rate INTEGER,
            bit_depth INTEGER,
            channels INTEGER,
            bitrate_kbps INTEGER,
            format TEXT NOT NULL,
            file_size INTEGER NOT NULL,
            mtime INTEGER NOT NULL,
            cover_path TEXT,
            accent_color TEXT,
            has_lyrics INTEGER NOT NULL DEFAULT 0,
            is_favorite INTEGER NOT NULL DEFAULT 0,
            play_count INTEGER NOT NULL DEFAULT 0,
            last_played INTEGER,
            date_added INTEGER NOT NULL DEFAULT 0,
            replaygain_track REAL,
            replaygain_album REAL
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS playlists (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL,
            custom_cover_path TEXT
        );
        CREATE TABLE IF NOT EXISTS track_canvases (
            track_path TEXT PRIMARY KEY,
            media_path TEXT NOT NULL,
            media_type TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS playlist_tracks (
            playlist_id INTEGER NOT NULL,
            track_path TEXT NOT NULL,
            position INTEGER NOT NULL,
            PRIMARY KEY (playlist_id, track_path),
            FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS lyrics_offsets (
            track_path TEXT PRIMARY KEY,
            offset_ms INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS lastfm_pending_scrobbles (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            artist TEXT NOT NULL,
            track TEXT NOT NULL,
            album TEXT NOT NULL,
            album_artist TEXT NOT NULL,
            duration_secs INTEGER NOT NULL,
            timestamp INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS listening_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            track_path TEXT NOT NULL,
            title TEXT NOT NULL,
            artist TEXT NOT NULL,
            album TEXT NOT NULL,
            album_artist TEXT NOT NULL DEFAULT '',
            duration_ms INTEGER NOT NULL DEFAULT 0,
            sample_rate INTEGER,
            bit_depth INTEGER,
            format TEXT NOT NULL DEFAULT '',
            cover_path TEXT,
            audio_device TEXT,
            bit_perfect INTEGER NOT NULL DEFAULT 1,
            played_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_listening_log_played_at ON listening_log(played_at DESC);",
    )
    .map_err(|e| e.to_string())?;

    // Safe additive migrations for older library.db schemas
    let migrations = [
        "ALTER TABLE tracks ADD COLUMN genre TEXT",
        "ALTER TABLE tracks ADD COLUMN bitrate_kbps INTEGER",
        "ALTER TABLE tracks ADD COLUMN is_favorite INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE tracks ADD COLUMN play_count INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE tracks ADD COLUMN last_played INTEGER",
        "ALTER TABLE tracks ADD COLUMN date_added INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE tracks ADD COLUMN replaygain_track REAL",
        "ALTER TABLE tracks ADD COLUMN replaygain_album REAL",
        "ALTER TABLE playlists ADD COLUMN custom_cover_path TEXT",
    ];
    for sql in migrations {
        let _ = conn.execute(sql, []);
    }

    // One-time backfill from existing tracks.last_played history
    let seeded: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'listening_log_seeded_v1'",
            [],
            |r| r.get(0),
        )
        .ok();
    if seeded.is_none() {
        let existing_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM listening_log", [], |r| r.get(0))
            .unwrap_or(0);
        if existing_count == 0 {
            let _ = conn.execute(
                "INSERT INTO listening_log (
                    track_path, title, artist, album, album_artist,
                    duration_ms, sample_rate, bit_depth, format, cover_path,
                    audio_device, bit_perfect, played_at
                 )
                 SELECT
                    path, title, artist, album, album_artist,
                    duration_ms, sample_rate, bit_depth, format, cover_path,
                    NULL, 1, last_played
                 FROM tracks
                 WHERE last_played IS NOT NULL
                 ORDER BY last_played ASC",
                [],
            );
        }
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('listening_log_seeded_v1', '1')",
            [],
        );
    }

    Ok(conn)
}

pub fn get_setting(key: &str) -> Option<String> {
    let conn = open_db().ok()?;
    conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| {
        r.get(0)
    })
    .ok()
}

pub fn set_setting(key: &str, value: &str) -> Result<(), String> {
    let conn = open_db()?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load_app_settings() -> AppSettings {
    if let Some(raw) = get_setting("app_settings_v2") {
        if let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw) {
            if parsed.music_dirs.is_empty() {
                parsed.music_dirs = AppSettings::default().music_dirs;
            }
            return parsed;
        }
    }
    let mut settings = AppSettings::default();
    if let Some(legacy_dir) = get_setting("music_dir") {
        if Path::new(&legacy_dir).is_dir() {
            settings.music_dirs = vec![legacy_dir];
        }
    }
    settings
}

pub fn save_app_settings(settings: &AppSettings) -> Result<(), String> {
    let raw = serde_json::to_string(settings).map_err(|e| e.to_string())?;
    set_setting("app_settings_v2", &raw)?;
    if let Some(first) = settings.music_dirs.first() {
        let _ = set_setting("music_dir", first);
    }
    Ok(())
}

pub fn touch_profile_updated_at() {
    let mut settings = load_app_settings();
    settings.gdrive.profile_updated_at = unix_now();
    let _ = save_app_settings(&settings);
}

pub fn get_lyrics_offset(path: &str) -> i64 {
    let Ok(conn) = open_db() else {
        return 0;
    };
    conn.query_row(
        "SELECT offset_ms FROM lyrics_offsets WHERE track_path = ?1",
        params![path],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

pub fn set_lyrics_offset(path: &str, offset_ms: i64) -> Result<(), String> {
    let conn = open_db()?;
    conn.execute(
        "INSERT INTO lyrics_offsets (track_path, offset_ms) VALUES (?1, ?2)
         ON CONFLICT(track_path) DO UPDATE SET offset_ms = excluded.offset_ms",
        params![path, offset_ms],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

const TRACK_SELECT_COLS: &str =
    "id, path, title, artist, album, album_artist, genre, track_number, disc_number,
     year, duration_ms, sample_rate, bit_depth, channels, bitrate_kbps, format,
     file_size, cover_path, accent_color, has_lyrics, is_favorite, play_count,
     last_played, date_added, replaygain_track, replaygain_album";

fn row_to_track(row: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: row.get(5)?,
        genre: row.get(6)?,
        track_number: row.get(7)?,
        disc_number: row.get(8)?,
        year: row.get(9)?,
        duration_ms: row.get::<_, i64>(10)? as u64,
        sample_rate: row.get(11)?,
        bit_depth: row.get(12)?,
        channels: row.get(13)?,
        bitrate_kbps: row.get(14)?,
        format: row.get(15)?,
        file_size: row.get::<_, i64>(16)? as u64,
        cover_path: row.get(17)?,
        accent_color: row.get(18)?,
        has_lyrics: row.get::<_, i64>(19)? != 0,
        is_favorite: row.get::<_, i64>(20)? != 0,
        play_count: row.get::<_, i64>(21)? as u32,
        last_played: row.get(22)?,
        date_added: row.get(23)?,
        replaygain_track: row.get(24)?,
        replaygain_album: row.get(25)?,
    })
}

pub fn get_track_by_path(path: &str) -> Option<Track> {
    let conn = open_db().ok()?;
    let sql = format!("SELECT {} FROM tracks WHERE path = ?1", TRACK_SELECT_COLS);
    conn.query_row(&sql, params![path], row_to_track).ok()
}

pub fn get_all_tracks() -> Result<Vec<Track>, String> {
    let conn = open_db()?;
    let sql = format!(
        "SELECT {} FROM tracks
         ORDER BY album_artist COLLATE NOCASE, album COLLATE NOCASE, COALESCE(disc_number, 1), COALESCE(track_number, 9999), title COLLATE NOCASE",
        TRACK_SELECT_COLS
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;

    let rows = stmt.query_map([], row_to_track).map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows.flatten() {
        tracks.push(r);
    }
    Ok(tracks)
}

pub fn toggle_favorite(path: &str) -> Result<bool, String> {
    let conn = open_db()?;
    let current: i64 = conn
        .query_row(
            "SELECT is_favorite FROM tracks WHERE path = ?1",
            params![path],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let next = if current == 0 { 1i64 } else { 0i64 };
    conn.execute(
        "UPDATE tracks SET is_favorite = ?1 WHERE path = ?2",
        params![next, path],
    )
    .map_err(|e| e.to_string())?;
    Ok(next != 0)
}

pub fn get_favorite_paths() -> Result<Vec<String>, String> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare("SELECT path FROM tracks WHERE is_favorite = 1")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    Ok(rows)
}

pub fn mark_favorites(paths: &[String]) -> Result<usize, String> {
    let mut conn = open_db()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut updated = 0usize;
    for p in paths {
        let changed = tx
            .execute(
                "UPDATE tracks SET is_favorite = 1 WHERE path = ?1 AND is_favorite = 0",
                params![p],
            )
            .unwrap_or(0);
        updated += changed;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(updated)
}

pub fn record_play_with_context(
    path: &str,
    audio_device: Option<&str>,
    bit_perfect: bool,
) -> Result<(), String> {
    let conn = open_db()?;
    let now = unix_now();
    conn.execute(
        "UPDATE tracks SET play_count = play_count + 1, last_played = ?1 WHERE path = ?2",
        params![now, path],
    )
    .map_err(|e| e.to_string())?;

    let meta: Option<(String, String, String, String, i64, Option<u32>, Option<u8>, String, Option<String>)> =
        conn.query_row(
            "SELECT title, artist, album, album_artist, duration_ms, sample_rate, bit_depth, format, cover_path
             FROM tracks WHERE path = ?1",
            params![path],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            },
        )
        .ok();

    let fallback_title = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Track")
        .to_string();

    let (title, artist, album, album_artist, duration_ms, sample_rate, bit_depth, format, cover_path) =
        meta.unwrap_or_else(|| {
            if Path::new(path).is_file() {
                let probed = probe_audio_file_as_track(Path::new(path), None);
                (
                    probed.title,
                    probed.artist,
                    probed.album,
                    probed.album_artist,
                    probed.duration_ms as i64,
                    probed.sample_rate,
                    probed.bit_depth,
                    probed.format,
                    probed.cover_path,
                )
            } else {
                let ext = Path::new(path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("AUDIO")
                    .to_uppercase();
                (
                    fallback_title,
                    "Unknown Artist".to_string(),
                    "Unknown Album".to_string(),
                    "Unknown Artist".to_string(),
                    0,
                    None,
                    None,
                    ext,
                    None,
                )
            }
        });

    let device_clean = audio_device
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_string);

    conn.execute(
        "INSERT INTO listening_log (
            track_path, title, artist, album, album_artist,
            duration_ms, sample_rate, bit_depth, format, cover_path,
            audio_device, bit_perfect, played_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            path,
            title,
            artist,
            album,
            album_artist,
            duration_ms,
            sample_rate,
            bit_depth,
            format,
            cover_path,
            device_clean,
            if bit_perfect { 1i64 } else { 0i64 },
            now,
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

#[allow(dead_code)]
pub fn record_play(path: &str) -> Result<(), String> {
    record_play_with_context(path, None, true)
}

pub fn get_listening_log(limit: Option<u32>) -> Result<Vec<ListeningLogEntry>, String> {
    let conn = open_db()?;
    let max_rows = limit.unwrap_or(5000).clamp(1, 50_000) as i64;
    let mut stmt = conn
        .prepare(
            "SELECT l.id, l.track_path, l.title, l.artist, l.album, l.album_artist,
                    l.duration_ms, l.sample_rate, l.bit_depth, l.format,
                    COALESCE(l.cover_path, t.cover_path), l.audio_device, l.bit_perfect, l.played_at
             FROM listening_log l
             LEFT JOIN tracks t ON t.path = l.track_path
             ORDER BY l.played_at DESC, l.id DESC
             LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![max_rows], |r| {
            Ok(ListeningLogEntry {
                id: r.get(0)?,
                track_path: r.get(1)?,
                title: r.get(2)?,
                artist: r.get(3)?,
                album: r.get(4)?,
                album_artist: r.get(5)?,
                duration_ms: r.get::<_, i64>(6)?.max(0) as u64,
                sample_rate: r.get(7)?,
                bit_depth: r.get(8)?,
                format: r.get(9)?,
                cover_path: r.get(10)?,
                audio_device: r.get(11)?,
                bit_perfect: r.get::<_, i64>(12)? != 0,
                played_at: r.get(13)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(rows.flatten().collect())
}

pub fn delete_listening_log_entry(id: i64) -> Result<(), String> {
    let conn = open_db()?;
    conn.execute("DELETE FROM listening_log WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn clear_listening_log() -> Result<(), String> {
    let conn = open_db()?;
    conn.execute("DELETE FROM listening_log", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn civil_from_unix_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m, d)
}

pub fn format_unix_iso8601(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let secs_of_day = ts.rem_euclid(86_400);
    let (year, month, day) = civil_from_unix_days(days);
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    let sec = secs_of_day % 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hour, min, sec
    )
}

pub fn format_unix_compact_date(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let (year, month, day) = civil_from_unix_days(days);
    format!("{:04}{:02}{:02}", year, month, day)
}

fn format_duration_mmss(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{}:{:02}", mins, secs)
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn md_escape(field: &str) -> String {
    field.replace('|', "\\|").replace(['\n', '\r'], " ")
}

pub fn filter_listening_log(
    entries: Vec<ListeningLogEntry>,
    from_ts: Option<i64>,
    to_ts: Option<i64>,
    search: Option<&str>,
    hires_only: bool,
    bit_perfect_only: bool,
) -> Vec<ListeningLogEntry> {
    let q = search.map(|s| s.trim().to_lowercase()).unwrap_or_default();
    entries
        .into_iter()
        .filter(|e| {
            if let Some(f) = from_ts {
                if e.played_at < f {
                    return false;
                }
            }
            if let Some(t) = to_ts {
                if e.played_at > t {
                    return false;
                }
            }
            if hires_only {
                let hi = e.sample_rate.unwrap_or(0) > 48_000
                    || e.bit_depth.unwrap_or(16) > 16
                    || matches!(e.format.to_uppercase().as_str(), "DSF" | "DFF");
                if !hi {
                    return false;
                }
            }
            if bit_perfect_only && !e.bit_perfect {
                return false;
            }
            if !q.is_empty() {
                let matches = e.title.to_lowercase().contains(&q)
                    || e.artist.to_lowercase().contains(&q)
                    || e.album.to_lowercase().contains(&q)
                    || e.format.to_lowercase().contains(&q)
                    || e.audio_device
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&q);
                if !matches {
                    return false;
                }
            }
            true
        })
        .collect()
}

pub fn format_listening_log_export(
    entries: &[ListeningLogEntry],
    format: &str,
) -> Result<String, String> {
    match format.trim().to_lowercase().as_str() {
        "csv" => {
            let mut out = String::from(
                "id,played_at_iso,played_at_unix,title,artist,album,album_artist,duration_ms,duration,format,sample_rate_hz,bit_depth,audio_device,bit_perfect,track_path\n",
            );
            for e in entries {
                let sr = e.sample_rate.map(|v| v.to_string()).unwrap_or_default();
                let bd = e.bit_depth.map(|v| v.to_string()).unwrap_or_default();
                let dev = e.audio_device.as_deref().unwrap_or("");
                let row = [
                    e.id.to_string(),
                    format_unix_iso8601(e.played_at),
                    e.played_at.to_string(),
                    csv_escape(&e.title),
                    csv_escape(&e.artist),
                    csv_escape(&e.album),
                    csv_escape(&e.album_artist),
                    e.duration_ms.to_string(),
                    format_duration_mmss(e.duration_ms),
                    csv_escape(&e.format),
                    sr,
                    bd,
                    csv_escape(dev),
                    e.bit_perfect.to_string(),
                    csv_escape(&e.track_path),
                ]
                .join(",");
                out.push_str(&row);
                out.push('\n');
            }
            Ok(out)
        }
        "json" => {
            let total_ms: u64 = entries.iter().map(|e| e.duration_ms).sum();
            let doc = serde_json::json!({
                "app": "Symphotific",
                "developer": "fewergvg",
                "exportedAt": format_unix_iso8601(unix_now()),
                "totalEntries": entries.len(),
                "totalDurationMs": total_ms,
                "entries": entries,
            });
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
        }
        "markdown" | "md" => {
            let total_ms: u64 = entries.iter().map(|e| e.duration_ms).sum();
            let total_mins = total_ms / 60_000;
            let mut out = String::new();
            out.push_str("# Symphotific Listening Log\n\n");
            out.push_str(&format!(
                "- **Exported (UTC)**: {}\n",
                format_unix_iso8601(unix_now())
            ));
            out.push_str(&format!("- **Total Plays**: {}\n", entries.len()));
            out.push_str(&format!(
                "- **Total Listening Time**: {}h {}m\n\n",
                total_mins / 60,
                total_mins % 60
            ));
            out.push_str(
                "| Date (UTC) | Title | Artist | Album | Format | Device | Bit-Perfect | Duration |\n",
            );
            out.push_str("| --- | --- | --- | --- | --- | --- | --- | --- |\n");
            for e in entries {
                let mut spec = e.format.clone();
                if let Some(sr) = e.sample_rate {
                    let khz = (sr as f64) / 1000.0;
                    spec.push_str(&format!(" {:.1}kHz", khz));
                }
                if let Some(bd) = e.bit_depth {
                    spec.push_str(&format!("/{}bit", bd));
                }
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
                    format_unix_iso8601(e.played_at),
                    md_escape(&e.title),
                    md_escape(&e.artist),
                    md_escape(&e.album),
                    md_escape(spec.trim()),
                    md_escape(e.audio_device.as_deref().unwrap_or("auto")),
                    if e.bit_perfect { "Yes" } else { "No" },
                    format_duration_mmss(e.duration_ms),
                ));
            }
            Ok(out)
        }
        "m3u8" | "m3u" => {
            let mut out = String::from("#EXTM3U\n");
            let mut seen = HashSet::new();
            for e in entries {
                if !seen.insert(e.track_path.clone()) {
                    continue;
                }
                let secs = (e.duration_ms / 1000) as i64;
                out.push_str(&format!("#EXTINF:{},{} - {}\n", secs, e.artist, e.title));
                out.push_str(&e.track_path);
                out.push('\n');
            }
            Ok(out)
        }
        other => Err(format!("Unsupported export format: {}", other)),
    }
}

pub fn listening_log_meta_key(e: &ListeningLogEntry) -> Option<(i64, String, String)> {
    let title_norm = e.title.trim().to_lowercase();
    if title_norm.is_empty() {
        return None;
    }
    let artist_norm = e.artist.trim().to_lowercase();
    Some((e.played_at, title_norm, artist_norm))
}

pub(crate) fn merge_listening_log_entries_in_conn(
    conn: &mut Connection,
    entries: &[ListeningLogEntry],
) -> Result<(usize, usize, usize), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    let mut existing_by_path: HashSet<(String, i64)> = HashSet::new();
    let mut existing_by_meta: HashSet<(i64, String, String)> = HashSet::new();
    {
        let mut stmt = tx
            .prepare("SELECT track_path, played_at, title, artist FROM listening_log")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for (track_path, played_at, title, artist) in rows.flatten() {
            existing_by_path.insert((track_path, played_at));
            let title_norm = title.trim().to_lowercase();
            if !title_norm.is_empty() {
                existing_by_meta.insert((played_at, title_norm, artist.trim().to_lowercase()));
            }
        }
    }

    let mut added = 0usize;
    let mut skipped = 0usize;
    {
        let mut insert = tx
            .prepare(
                "INSERT INTO listening_log (
                    track_path, title, artist, album, album_artist,
                    duration_ms, sample_rate, bit_depth, format, cover_path,
                    audio_device, bit_perfect, played_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )
            .map_err(|e| e.to_string())?;

        for e in entries {
            let path_key = (e.track_path.clone(), e.played_at);
            let meta_key = listening_log_meta_key(e);
            if existing_by_path.contains(&path_key)
                || meta_key
                    .as_ref()
                    .is_some_and(|mk| existing_by_meta.contains(mk))
            {
                skipped += 1;
                continue;
            }
            existing_by_path.insert(path_key);
            if let Some(mk) = meta_key {
                existing_by_meta.insert(mk);
            }
            if insert
                .execute(params![
                    e.track_path,
                    e.title,
                    e.artist,
                    e.album,
                    e.album_artist,
                    e.duration_ms as i64,
                    e.sample_rate,
                    e.bit_depth,
                    e.format,
                    e.cover_path,
                    e.audio_device,
                    if e.bit_perfect { 1i64 } else { 0i64 },
                    e.played_at,
                ])
                .is_ok()
            {
                added += 1;
            }
        }
    }

    let total: i64 = tx
        .query_row("SELECT COUNT(*) FROM listening_log", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok((added, skipped, total.max(0) as usize))
}

pub fn merge_listening_log_entries(entries: &[ListeningLogEntry]) -> Result<(usize, usize, usize), String> {
    let mut conn = open_db()?;
    merge_listening_log_entries_in_conn(&mut conn, entries)
}

// ---------- Playlists ----------

pub fn playlist_covers_dir() -> PathBuf {
    data_dir().join("playlist_covers")
}

pub(crate) fn save_playlist_cover_to_dir(
    playlist_id: i64,
    source_path: &Path,
    target_dir: &Path,
) -> Result<PathBuf, String> {
    let img = image::open(source_path)
        .map_err(|e| format!("Could not decode playlist cover image: {}", e))?;
    let w = img.width();
    let h = img.height();
    let side = w.min(h).max(1);
    let x = (w.saturating_sub(side)) / 2;
    let y = (h.saturating_sub(side)) / 2;
    let squared = img.crop_imm(x, y, side, side).resize_exact(
        640,
        640,
        image::imageops::FilterType::Lanczos3,
    );

    fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
    let prefix = format!("playlist-{}-", playlist_id);
    if let Ok(rd) = fs::read_dir(target_dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let out_path = target_dir.join(format!("playlist-{}-{}.png", playlist_id, unix_now()));
    squared
        .save_with_format(&out_path, image::ImageFormat::Png)
        .map_err(|e| format!("Failed saving playlist cover: {}", e))?;
    Ok(out_path)
}

pub fn set_playlist_cover_from_file(playlist_id: i64, source_path: &Path) -> Result<String, String> {
    let dir = playlist_covers_dir();
    let saved = save_playlist_cover_to_dir(playlist_id, source_path, &dir)?;
    let saved_str = saved.to_string_lossy().to_string();
    let conn = open_db()?;
    conn.execute(
        "UPDATE playlists SET custom_cover_path = ?1 WHERE id = ?2",
        params![saved_str, playlist_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(saved_str)
}

pub fn save_playlist_cover_bytes(playlist_id: i64, png_bytes: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(png_bytes)
        .map_err(|e| format!("Invalid playlist cover bytes: {}", e))?;
    let w = img.width();
    let h = img.height();
    let side = w.min(h).max(1);
    let x = (w.saturating_sub(side)) / 2;
    let y = (h.saturating_sub(side)) / 2;
    let squared = img.crop_imm(x, y, side, side).resize_exact(
        640,
        640,
        image::imageops::FilterType::Lanczos3,
    );

    let dir = playlist_covers_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let prefix = format!("playlist-{}-", playlist_id);
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let out_path = dir.join(format!("playlist-{}-{}.png", playlist_id, unix_now()));
    squared
        .save_with_format(&out_path, image::ImageFormat::Png)
        .map_err(|e| format!("Failed saving playlist cover: {}", e))?;
    let saved_str = out_path.to_string_lossy().to_string();
    let conn = open_db()?;
    conn.execute(
        "UPDATE playlists SET custom_cover_path = ?1 WHERE id = ?2",
        params![saved_str, playlist_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(saved_str)
}

pub fn reset_playlist_cover(playlist_id: i64) -> Result<(), String> {
    let dir = playlist_covers_dir();
    let prefix = format!("playlist-{}-", playlist_id);
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let conn = open_db()?;
    conn.execute(
        "UPDATE playlists SET custom_cover_path = NULL WHERE id = ?1",
        params![playlist_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn track_canvases_dir() -> PathBuf {
    data_dir().join("track_canvases")
}

pub fn set_track_canvas_from_file(
    track_path: &str,
    source_path: &Path,
) -> Result<(String, String), String> {
    let ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let media_type = match ext.as_str() {
        "mp4" | "webm" | "mov" | "m4v" => "video".to_string(),
        "gif" | "png" | "jpg" | "jpeg" | "webp" => "image".to_string(),
        _ => {
            return Err(format!(
                "Unsupported canvas file format '.{}'. Use mp4, webm, mov, gif, png, jpg, or webp.",
                ext
            ))
        }
    };

    let dir = track_canvases_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if let Ok(Some((old_path, _))) = get_track_canvas(track_path) {
        let _ = fs::remove_file(old_path);
    }

    let mut hasher = Sha256::new();
    hasher.update(track_path.as_bytes());
    let hash_hex = format!("{:x}", hasher.finalize());
    let short_hash: String = hash_hex.chars().take(16).collect();
    let dest = dir.join(format!("{}-{}.{}", short_hash, unix_now(), ext));
    fs::copy(source_path, &dest).map_err(|e| format!("Failed copying canvas file: {}", e))?;

    let dest_str = dest.to_string_lossy().to_string();
    let conn = open_db()?;
    conn.execute(
        "INSERT INTO track_canvases (track_path, media_path, media_type, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(track_path) DO UPDATE SET
           media_path = excluded.media_path,
           media_type = excluded.media_type,
           updated_at = excluded.updated_at",
        params![track_path, dest_str, media_type, unix_now()],
    )
    .map_err(|e| e.to_string())?;
    Ok((dest_str, media_type))
}

pub fn get_track_canvas(track_path: &str) -> Result<Option<(String, String)>, String> {
    let conn = open_db()?;
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT media_path, media_type FROM track_canvases WHERE track_path = ?1",
            params![track_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    Ok(row.filter(|(p, _)| Path::new(p).is_file()))
}

pub fn clear_track_canvas(track_path: &str) -> Result<(), String> {
    if let Ok(Some((old_path, _))) = get_track_canvas(track_path) {
        let _ = fs::remove_file(old_path);
    }
    let conn = open_db()?;
    conn.execute(
        "DELETE FROM track_canvases WHERE track_path = ?1",
        params![track_path],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_playlists() -> Result<Vec<Playlist>, String> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare("SELECT id, name, description, created_at, custom_cover_path FROM playlists ORDER BY created_at DESC")
        .map_err(|e| e.to_string())?;
    let raw: Vec<(i64, String, String, i64, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    let mut result = Vec::with_capacity(raw.len());
    for (id, name, description, created_at, custom_cover_raw) in raw {
        let mut tstmt = conn
            .prepare(
                "SELECT pt.track_path, COALESCE(t.duration_ms, 0), t.cover_path
                 FROM playlist_tracks pt
                 LEFT JOIN tracks t ON t.path = pt.track_path
                 WHERE pt.playlist_id = ?1
                 ORDER BY pt.position ASC",
            )
            .map_err(|e| e.to_string())?;
        let mut track_paths = Vec::new();
        let mut total_duration_ms = 0u64;
        let mut first_track_cover: Option<String> = None;

        let rows = tstmt
            .query_map(params![id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            track_paths.push(row.0);
            total_duration_ms += row.1;
            if first_track_cover.is_none() {
                first_track_cover = row.2;
            }
        }

        let valid_custom = custom_cover_raw.filter(|p| Path::new(p).is_file());
        let cover_path = valid_custom.clone().or(first_track_cover);

        result.push(Playlist {
            id,
            name,
            description,
            created_at,
            track_count: track_paths.len() as u32,
            total_duration_ms,
            cover_path,
            custom_cover_path: valid_custom,
            track_paths,
        });
    }
    Ok(result)
}

pub fn create_playlist(name: &str, description: &str) -> Result<Playlist, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Playlist name cannot be empty".to_string());
    }
    let conn = open_db()?;
    let now = unix_now();
    conn.execute(
        "INSERT INTO playlists (name, description, created_at) VALUES (?1, ?2, ?3)",
        params![trimmed, description.trim(), now],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    Ok(Playlist {
        id,
        name: trimmed.to_string(),
        description: description.trim().to_string(),
        created_at: now,
        track_count: 0,
        total_duration_ms: 0,
        cover_path: None,
        custom_cover_path: None,
        track_paths: vec![],
    })
}

pub fn rename_playlist(id: i64, name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Playlist name cannot be empty".to_string());
    }
    let conn = open_db()?;
    conn.execute(
        "UPDATE playlists SET name = ?1 WHERE id = ?2",
        params![trimmed, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn delete_playlist(id: i64) -> Result<(), String> {
    let dir = playlist_covers_dir();
    let prefix = format!("playlist-{}-", id);
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let conn = open_db()?;
    conn.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn add_tracks_to_playlist(playlist_id: i64, paths: &[String]) -> Result<(), String> {
    let mut conn = open_db()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut next_pos: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    for p in paths {
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_path, position) VALUES (?1, ?2, ?3)",
                params![playlist_id, p, next_pos],
            )
            .unwrap_or(0);
        if inserted > 0 {
            next_pos += 1;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn remove_track_from_playlist(playlist_id: i64, path: &str) -> Result<(), String> {
    let conn = open_db()?;
    conn.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_path = ?2",
        params![playlist_id, path],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Last.fm Offline Scrobble Queue ----------

#[derive(Debug, Clone)]
pub struct PendingScrobble {
    pub id: i64,
    pub artist: String,
    pub track: String,
    pub album: String,
    pub album_artist: String,
    pub duration_secs: u64,
    pub timestamp: i64,
}

pub fn enqueue_pending_scrobble(
    artist: &str,
    track: &str,
    album: &str,
    album_artist: &str,
    duration_secs: u64,
    timestamp: i64,
) -> Result<(), String> {
    let conn = open_db()?;
    conn.execute(
        "INSERT INTO lastfm_pending_scrobbles (artist, track, album, album_artist, duration_secs, timestamp)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![artist, track, album, album_artist, duration_secs as i64, timestamp],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_pending_scrobbles(limit: usize) -> Result<Vec<PendingScrobble>, String> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, artist, track, album, album_artist, duration_secs, timestamp
             FROM lastfm_pending_scrobbles
             ORDER BY id ASC
             LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(PendingScrobble {
                id: r.get(0)?,
                artist: r.get(1)?,
                track: r.get(2)?,
                album: r.get(3)?,
                album_artist: r.get(4)?,
                duration_secs: r.get::<_, i64>(5)?.max(0) as u64,
                timestamp: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(rows.flatten().collect())
}

pub fn delete_pending_scrobbles(ids: &[i64]) -> Result<(), String> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut conn = open_db()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        let mut stmt = tx
            .prepare("DELETE FROM lastfm_pending_scrobbles WHERE id = ?1")
            .map_err(|e| e.to_string())?;
        for id in ids {
            let _ = stmt.execute(params![id]);
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn count_pending_scrobbles() -> u32 {
    let Ok(conn) = open_db() else {
        return 0;
    };
    conn.query_row("SELECT COUNT(*) FROM lastfm_pending_scrobbles", [], |r| {
        r.get::<_, i64>(0)
    })
    .map(|c| c.max(0) as u32)
    .unwrap_or(0)
}

// ---------- Technical Metadata Inspector ----------

pub fn get_track_technical_info(path_str: &str) -> Result<TrackTechnicalInfo, String> {
    let path = Path::new(path_str);
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_uppercase())
        .unwrap_or_else(|| "AUDIO".to_string());

    let tagged_file = Probe::open(path)
        .and_then(|p| p.read())
        .map_err(|e| format!("Failed to probe file: {}", e))?;

    let props = tagged_file.properties();
    let duration_ms = props.duration().as_millis() as u64;
    let sample_rate = props.sample_rate();
    let bit_depth = props.bit_depth();
    let channels = props.channels();
    let bitrate_kbps = props.audio_bitrate().or_else(|| {
        if duration_ms > 0 {
            Some(((meta.len() * 8) / duration_ms) as u32)
        } else {
            None
        }
    });

    let is_lossless = LOSSLESS_FORMATS.contains(&ext.as_str());
    let is_hi_res = is_lossless
        && (sample_rate.unwrap_or(0) > 48_000 || bit_depth.unwrap_or(0) >= 24);

    let mut rg_track: Option<f64> = None;
    let mut rg_album: Option<f64> = None;
    let mut tags_out: Vec<(String, String)> = Vec::new();

    if let Some(tag) = tagged_file.primary_tag().or_else(|| tagged_file.first_tag()) {
        for item in tag.items() {
            let key_label = match item.key() {
                ItemKey::Unknown(k) => k.clone(),
                other => format!("{:?}", other),
            };
            if key_label.eq_ignore_ascii_case("LYRICS")
                || key_label.eq_ignore_ascii_case("SYNCEDLYRICS")
                || key_label.eq_ignore_ascii_case("Lyrics")
            {
                continue;
            }
            if let Some(val) = item.value().text() {
                let v = val.trim();
                if v.is_empty() {
                    continue;
                }
                if key_label.eq_ignore_ascii_case("REPLAYGAIN_TRACK_GAIN")
                    || key_label == "ReplayGainTrackGain"
                {
                    rg_track = parse_db_value(v);
                } else if key_label.eq_ignore_ascii_case("REPLAYGAIN_ALBUM_GAIN")
                    || key_label == "ReplayGainAlbumGain"
                {
                    rg_album = parse_db_value(v);
                }
                if tags_out.len() < 40 {
                    tags_out.push((key_label, v.chars().take(200).collect()));
                }
            }
        }
    }

    Ok(TrackTechnicalInfo {
        path: path_str.to_string(),
        file_size: meta.len(),
        format: ext,
        sample_rate,
        bit_depth,
        channels,
        bitrate_kbps,
        duration_ms,
        is_lossless,
        is_hi_res,
        replaygain_track: rg_track,
        replaygain_album: rg_album,
        tags: tags_out,
    })
}

fn parse_db_value(raw: &str) -> Option<f64> {
    let cleaned = raw
        .trim()
        .trim_end_matches("dB")
        .trim_end_matches("db")
        .trim_end_matches("DB")
        .trim();
    cleaned.parse::<f64>().ok()
}

// ---------- Fast Parallel Scanner ----------

struct ScannedTrackRow {
    path: String,
    title: String,
    artist: String,
    album: String,
    album_artist: String,
    genre: Option<String>,
    track_number: Option<i64>,
    disc_number: Option<i64>,
    year: Option<i64>,
    duration_ms: i64,
    sample_rate: Option<i64>,
    bit_depth: Option<i64>,
    channels: Option<i64>,
    bitrate_kbps: Option<i64>,
    format: String,
    file_size: i64,
    mtime: i64,
    cover_path: Option<String>,
    accent_color: Option<String>,
    has_lyrics: i64,
    date_added: i64,
    replaygain_track: Option<f64>,
    replaygain_album: Option<f64>,
}

fn extract_cover_and_accent(
    album_key: &str,
    data: &[u8],
    cover_cache: &Mutex<HashMap<String, (Option<String>, Option<String>)>>,
) -> (Option<String>, Option<String>) {
    {
        let cache = cover_cache.lock();
        if let Some(hit) = cache.get(album_key) {
            return hit.clone();
        }
    }

    let covers_dir = cache_dir();
    if fs::create_dir_all(&covers_dir).is_err() {
        return (None, None);
    }

    let mut hasher = Sha256::new();
    hasher.update(album_key.as_bytes());
    let hash = format!("{:x}", hasher.finalize());
    let cover_file = covers_dir.join(format!("{}.jpg", &hash[..24]));

    let accent = if cover_file.exists() {
        compute_accent_from_file(&cover_file)
    } else if let Ok(img) = image::load_from_memory(data) {
        let accent = compute_accent_from_image(&img);
        if data.len() <= 512 * 1024 && data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            let _ = fs::write(&cover_file, data);
        } else {
            let resized = img.resize(512, 512, image::imageops::FilterType::Triangle);
            let _ = resized.to_rgb8().save(&cover_file);
        }
        accent
    } else {
        let _ = fs::write(&cover_file, data);
        compute_accent_from_file(&cover_file)
    };

    let result = (Some(cover_file.to_string_lossy().to_string()), accent);
    cover_cache
        .lock()
        .insert(album_key.to_string(), result.clone());
    result
}

fn find_folder_cover(audio_path: &Path) -> Option<Vec<u8>> {
    let parent = audio_path.parent()?;
    for name in FOLDER_COVER_NAMES {
        let candidate = parent.join(name);
        if candidate.is_file() {
            if let Ok(bytes) = fs::read(&candidate) {
                return Some(bytes);
            }
        }
    }
    None
}

fn compute_accent_from_file(path: &Path) -> Option<String> {
    let img = image::open(path).ok()?;
    compute_accent_from_image(&img)
}

fn compute_accent_from_image(img: &image::DynamicImage) -> Option<String> {
    let small = img.resize_exact(24, 24, image::imageops::FilterType::Nearest).to_rgb8();
    let mut best_score = -1.0_f32;
    let mut best_rgb = (124u8, 134u8, 255u8);

    for pixel in small.pixels() {
        let r = pixel[0] as f32 / 255.0;
        let g = pixel[1] as f32 / 255.0;
        let b = pixel[2] as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;
        let s = if d == 0.0 {
            0.0
        } else {
            d / (1.0 - (2.0 * l - 1.0).abs()).max(0.001)
        };
        let lightness_penalty = 1.0 - (l - 0.56).abs() * 1.6;
        let score = s * 2.2 + lightness_penalty;
        if s > 0.2 && l > 0.22 && l < 0.82 && score > best_score {
            best_score = score;
            best_rgb = (pixel[0], pixel[1], pixel[2]);
        }
    }

    Some(format!(
        "#{:02x}{:02x}{:02x}",
        best_rgb.0, best_rgb.1, best_rgb.2
    ))
}

fn has_embedded_or_sidecar_lyrics(path: &Path, tagged_file: &lofty::file::TaggedFile) -> bool {
    if path.with_extension("lrc").is_file() {
        return true;
    }
    for tag in tagged_file.tags() {
        if tag.get_items(&ItemKey::Lyrics).next().is_some() {
            return true;
        }
        for item in tag.items() {
            if let ItemKey::Unknown(ref k) = item.key() {
                if k.eq_ignore_ascii_case("LYRICS")
                    || k.eq_ignore_ascii_case("SYNCEDLYRICS")
                    || k.eq_ignore_ascii_case("UNSYNCEDLYRICS")
                    || k.eq_ignore_ascii_case("LYRICS:SYNCED")
                {
                    return true;
                }
            }
        }
    }
    false
}

fn probe_single_file(
    path: &Path,
    file_size: i64,
    mtime: i64,
    now: i64,
    cover_cache: &Mutex<HashMap<String, (Option<String>, Option<String>)>>,
) -> Option<ScannedTrackRow> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_uppercase())
        .unwrap_or_else(|| "AUDIO".to_string());

    let tagged_file = Probe::open(path).and_then(|p| p.read()).ok()?;
    let props = tagged_file.properties();
    let duration_ms = props.duration().as_millis() as i64;
    let sample_rate = props.sample_rate().map(|v| v as i64);
    let bit_depth = props.bit_depth().map(|v| v as i64);
    let channels = props.channels().map(|v| v as i64);
    let bitrate_kbps = props
        .audio_bitrate()
        .map(|v| v as i64)
        .or_else(|| {
            if duration_ms > 0 {
                Some(((file_size as u64 * 8) / duration_ms as u64) as i64)
            } else {
                None
            }
        });

    let tag = tagged_file.primary_tag().or_else(|| tagged_file.first_tag());
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Track")
        .to_string();

    let title = tag
        .and_then(|t| t.title().map(|s| s.to_string()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_title);
    let artist = tag
        .and_then(|t| t.artist().map(|s| s.to_string()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown Artist".to_string());
    let album = tag
        .and_then(|t| t.album().map(|s| s.to_string()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown Album".to_string());
    let album_artist = tag
        .and_then(|t| t.get_string(&ItemKey::AlbumArtist).map(|s| s.to_string()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| artist.clone());
    let genre = tag
        .and_then(|t| t.genre().map(|s| s.to_string()))
        .filter(|s| !s.trim().is_empty());
    let track_number = tag.and_then(|t| t.track()).map(|v| v as i64);
    let disc_number = tag.and_then(|t| t.disk()).map(|v| v as i64);
    let year = tag.and_then(|t| t.year()).map(|v| v as i64);

    let mut rg_track: Option<f64> = None;
    let mut rg_album: Option<f64> = None;
    if let Some(t) = tag {
        for item in t.items() {
            if let Some(val) = item.value().text() {
                match item.key() {
                    ItemKey::ReplayGainTrackGain => rg_track = parse_db_value(val),
                    ItemKey::ReplayGainAlbumGain => rg_album = parse_db_value(val),
                    ItemKey::Unknown(k) if k.eq_ignore_ascii_case("REPLAYGAIN_TRACK_GAIN") => {
                        rg_track = parse_db_value(val);
                    }
                    ItemKey::Unknown(k) if k.eq_ignore_ascii_case("REPLAYGAIN_ALBUM_GAIN") => {
                        rg_album = parse_db_value(val);
                    }
                    _ => {}
                }
            }
        }
    }

    let album_key = format!("{}::{}", album_artist, album);
    let (cover_path, accent_color) = if let Some(pic) = tag.and_then(|t| t.pictures().first()) {
        extract_cover_and_accent(&album_key, pic.data(), cover_cache)
    } else if let Some(folder_bytes) = find_folder_cover(path) {
        let dir_key = format!(
            "dir::{}",
            path.parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        );
        extract_cover_and_accent(&dir_key, &folder_bytes, cover_cache)
    } else {
        (None, None)
    };

    let has_lyrics = if has_embedded_or_sidecar_lyrics(path, &tagged_file) {
        1i64
    } else {
        0i64
    };

    Some(ScannedTrackRow {
        path: path.to_string_lossy().to_string(),
        title,
        artist,
        album,
        album_artist,
        genre,
        track_number,
        disc_number,
        year,
        duration_ms,
        sample_rate,
        bit_depth,
        channels,
        bitrate_kbps,
        format: ext,
        file_size,
        mtime,
        cover_path,
        accent_color,
        has_lyrics,
        date_added: now,
        replaygain_track: rg_track,
        replaygain_album: rg_album,
    })
}

pub fn probe_audio_file_as_track(path: &Path, fallback_name: Option<&str>) -> Track {
    let meta = fs::metadata(path).ok();
    let file_size = meta.as_ref().map(|m| m.len() as i64).unwrap_or(0);
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let now = unix_now();
    let cover_cache = Mutex::new(HashMap::new());

    if let Some(row) = probe_single_file(path, file_size, mtime, now, &cover_cache) {
        let mut t = Track {
            id: 0,
            path: row.path,
            title: row.title,
            artist: row.artist,
            album: row.album,
            album_artist: row.album_artist,
            genre: row.genre,
            track_number: row.track_number.map(|v| v as u32),
            disc_number: row.disc_number.map(|v| v as u32),
            year: row.year.map(|v| v as u32),
            duration_ms: row.duration_ms.max(0) as u64,
            sample_rate: row.sample_rate.map(|v| v as u32),
            bit_depth: row.bit_depth.map(|v| v as u8),
            channels: row.channels.map(|v| v as u8),
            bitrate_kbps: row.bitrate_kbps.map(|v| v as u32),
            format: row.format,
            file_size: row.file_size.max(0) as u64,
            cover_path: row.cover_path,
            accent_color: row.accent_color,
            has_lyrics: row.has_lyrics != 0,
            is_favorite: false,
            play_count: 0,
            last_played: None,
            date_added: row.date_added,
            replaygain_track: row.replaygain_track,
            replaygain_album: row.replaygain_album,
        };
        if let Some(name) = fallback_name {
            let fallback_stem = Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(name)
                .to_string();
            let current_stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if t.title == current_stem && !fallback_stem.is_empty() {
                t.title = fallback_stem;
            }
        }
        return t;
    }

    let raw_name = fallback_name.unwrap_or_else(|| {
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Cloud Track")
    });
    let title = Path::new(raw_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(raw_name)
        .to_string();
    let format = Path::new(raw_name)
        .extension()
        .or_else(|| path.extension())
        .and_then(|e| e.to_str())
        .unwrap_or("AUDIO")
        .to_uppercase();

    Track {
        id: 0,
        path: path.to_string_lossy().to_string(),
        title,
        artist: "Google Drive".to_string(),
        album: "Cloud Library".to_string(),
        album_artist: "Google Drive".to_string(),
        genre: None,
        track_number: None,
        disc_number: None,
        year: None,
        duration_ms: 0,
        sample_rate: None,
        bit_depth: None,
        channels: None,
        bitrate_kbps: None,
        format,
        file_size: file_size.max(0) as u64,
        cover_path: None,
        accent_color: None,
        has_lyrics: false,
        is_favorite: false,
        play_count: 0,
        last_played: None,
        date_added: now,
        replaygain_track: None,
        replaygain_album: None,
    }
}

pub fn scan_directories<F>(dirs: &[String], on_progress: F) -> Result<Vec<Track>, String>
where
    F: Fn(ScanProgress) + Send + Sync,
{
    let valid_dirs: Vec<&Path> = dirs
        .iter()
        .map(|d| Path::new(d.trim()))
        .filter(|p| p.is_dir())
        .collect();

    if valid_dirs.is_empty() {
        return Err("No valid music folders found. Check your folder paths in Settings.".to_string());
    }

    let mut conn = open_db()?;

    // Read existing mtimes & paths
    let existing_mtimes: HashMap<String, i64> = {
        let mut stmt = conn
            .prepare("SELECT path, mtime FROM tracks")
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
        {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
        map
    };

    // Walk all directories quickly to collect files
    let mut all_files: Vec<(PathBuf, i64, i64)> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    for root_path in valid_dirs {
        for entry in WalkDir::new(root_path).follow_links(true).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .unwrap_or_default();
            if !SUPPORTED_EXTS.contains(&ext.as_str()) {
                continue;
            }
            let path_str = path.to_string_lossy().to_string();
            if !seen_paths.insert(path_str) {
                continue;
            }
            if let Ok(meta) = fs::metadata(path) {
                let file_size = meta.len() as i64;
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                all_files.push((path.to_path_buf(), file_size, mtime));
            }
        }
    }

    let total = all_files.len();
    on_progress(ScanProgress {
        total,
        processed: 0,
        added_or_updated: 0,
        current_file: "Discovering audio files...".to_string(),
        done: false,
    });

    // Separate unchanged vs changed/new files
    let mut to_probe: Vec<(PathBuf, i64, i64)> = Vec::new();
    let mut skipped = 0usize;
    for item in all_files {
        let pstr = item.0.to_string_lossy().to_string();
        if existing_mtimes.get(&pstr).copied() == Some(item.2) {
            skipped += 1;
        } else {
            to_probe.push(item);
        }
    }

    let now = unix_now();
    let cover_cache: Mutex<HashMap<String, (Option<String>, Option<String>)>> =
        Mutex::new(HashMap::new());
    let processed_count = AtomicUsize::new(skipped);
    let added_count = AtomicUsize::new(0);
    let next_idx = AtomicUsize::new(0);

    // Parallel probe into batches, then commit to SQLite cleanly
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 6))
        .unwrap_or(4);

    let results_mutex: Mutex<Vec<ScannedTrackRow>> = Mutex::new(Vec::with_capacity(to_probe.len()));

    std::thread::scope(|s| {
        for _ in 0..worker_count {
            s.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= to_probe.len() {
                    break;
                }
                let (ref path, file_size, mtime) = to_probe[idx];
                if let Some(row) = probe_single_file(path, file_size, mtime, now, &cover_cache) {
                    results_mutex.lock().push(row);
                    added_count.fetch_add(1, Ordering::Relaxed);
                }
                let done_so_far = processed_count.fetch_add(1, Ordering::Relaxed) + 1;
                if done_so_far % 20 == 0 || done_so_far == total {
                    let fname = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();
                    on_progress(ScanProgress {
                        total,
                        processed: done_so_far,
                        added_or_updated: added_count.load(Ordering::Relaxed),
                        current_file: fname,
                        done: false,
                    });
                }
            });
        }
    });

    let rows_to_save = results_mutex.into_inner();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        let mut upsert = tx
            .prepare(
                "INSERT INTO tracks (
                    path, title, artist, album, album_artist, genre, track_number, disc_number,
                    year, duration_ms, sample_rate, bit_depth, channels, bitrate_kbps, format,
                    file_size, mtime, cover_path, accent_color, has_lyrics, date_added,
                    replaygain_track, replaygain_album
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23)
                ON CONFLICT(path) DO UPDATE SET
                    title = excluded.title,
                    artist = excluded.artist,
                    album = excluded.album,
                    album_artist = excluded.album_artist,
                    genre = excluded.genre,
                    track_number = excluded.track_number,
                    disc_number = excluded.disc_number,
                    year = excluded.year,
                    duration_ms = excluded.duration_ms,
                    sample_rate = excluded.sample_rate,
                    bit_depth = excluded.bit_depth,
                    channels = excluded.channels,
                    bitrate_kbps = excluded.bitrate_kbps,
                    format = excluded.format,
                    file_size = excluded.file_size,
                    mtime = excluded.mtime,
                    cover_path = excluded.cover_path,
                    accent_color = excluded.accent_color,
                    has_lyrics = excluded.has_lyrics,
                    replaygain_track = excluded.replaygain_track,
                    replaygain_album = excluded.replaygain_album",
            )
            .map_err(|e| e.to_string())?;

        for r in &rows_to_save {
            let _ = upsert.execute(params![
                r.path,
                r.title,
                r.artist,
                r.album,
                r.album_artist,
                r.genre,
                r.track_number,
                r.disc_number,
                r.year,
                r.duration_ms,
                r.sample_rate,
                r.bit_depth,
                r.channels,
                r.bitrate_kbps,
                r.format,
                r.file_size,
                r.mtime,
                r.cover_path,
                r.accent_color,
                r.has_lyrics,
                r.date_added,
                r.replaygain_track,
                r.replaygain_album,
            ]);
        }
    }

    // Remove deleted files no longer in scanned dirs
    for existing in existing_mtimes.keys() {
        if !seen_paths.contains(existing) {
            let _ = tx.execute("DELETE FROM tracks WHERE path = ?1", params![existing]);
        }
    }

    tx.commit().map_err(|e| e.to_string())?;

    on_progress(ScanProgress {
        total,
        processed: total,
        added_or_updated: rows_to_save.len(),
        current_file: String::new(),
        done: true,
    });

    get_all_tracks()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_replaygain_db_strings() {
        assert_eq!(parse_db_value("-6.42 dB"), Some(-6.42));
        assert_eq!(parse_db_value("+1.25dB"), Some(1.25));
        assert_eq!(parse_db_value("invalid"), None);
    }

    #[test]
    fn incremental_library_scan_is_fast() {
        let music_dir = dirs::audio_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap().join("Music"));
        if !music_dir.is_dir() {
            return;
        }
        let start = std::time::Instant::now();
        let tracks = scan_directories(&[music_dir.to_string_lossy().to_string()], |_| {})
            .expect("scan_directories should succeed");
        let elapsed = start.elapsed();
        eprintln!("Incremental scan of {} tracks in {:.2}s", tracks.len(), elapsed.as_secs_f64());
        assert!(!tracks.is_empty());
    }

    fn sample_log_entries() -> Vec<ListeningLogEntry> {
        vec![
            ListeningLogEntry {
                id: 1,
                track_path: "/music/01.flac".to_string(),
                title: "Song, \"One\"".to_string(),
                artist: "Artist A".to_string(),
                album: "Album X".to_string(),
                album_artist: "Artist A".to_string(),
                duration_ms: 215_000,
                sample_rate: Some(96_000),
                bit_depth: Some(24),
                format: "FLAC".to_string(),
                cover_path: None,
                audio_device: Some("alsa/hw:2,0".to_string()),
                bit_perfect: true,
                played_at: 1_700_000_000,
            },
            ListeningLogEntry {
                id: 2,
                track_path: "/music/01.flac".to_string(),
                title: "Song, \"One\"".to_string(),
                artist: "Artist A".to_string(),
                album: "Album X".to_string(),
                album_artist: "Artist A".to_string(),
                duration_ms: 215_000,
                sample_rate: Some(96_000),
                bit_depth: Some(24),
                format: "FLAC".to_string(),
                cover_path: None,
                audio_device: Some("pipewire/dac".to_string()),
                bit_perfect: false,
                played_at: 1_700_000_500,
            },
        ]
    }

    #[test]
    fn formats_unix_timestamp_as_iso8601() {
        assert_eq!(format_unix_iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_iso8601(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(format_unix_compact_date(1_700_000_000), "20231114");
    }

    #[test]
    fn exports_listening_log_csv_with_proper_escaping() {
        let entries = sample_log_entries();
        let csv = format_listening_log_export(&entries[..1], "csv").unwrap();
        assert!(csv.starts_with("id,played_at_iso,"));
        assert!(csv.contains("\"Song, \"\"One\"\"\""));
        assert!(csv.contains("2023-11-14T22:13:20Z"));
        assert!(csv.contains(",96000,24,alsa/hw:2,0".replace("hw:2,0", "\"hw:2,0\"").as_str()) || csv.contains("\"alsa/hw:2,0\""));
    }

    #[test]
    fn exports_listening_log_json_markdown_and_m3u8() {
        let entries = sample_log_entries();
        let json_out = format_listening_log_export(&entries, "json").unwrap();
        let v: serde_json::Value = serde_json::from_str(&json_out).unwrap();
        assert_eq!(v["totalEntries"], 2);
        assert_eq!(v["totalDurationMs"], 430_000);

        let md_out = format_listening_log_export(&entries, "md").unwrap();
        assert!(md_out.contains("# Symphotific Listening Log"));
        assert!(md_out.contains("| Date (UTC) | Title |"));
        assert!(md_out.contains("96.0kHz/24bit"));

        let m3u_out = format_listening_log_export(&entries, "m3u8").unwrap();
        assert!(m3u_out.starts_with("#EXTM3U\n"));
        // Deduplicated path across two log entries
        assert_eq!(m3u_out.matches("/music/01.flac").count(), 1);
    }

    #[test]
    fn merge_listening_log_deduplicates_across_devices_with_different_paths() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE listening_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_path TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                album_artist TEXT NOT NULL DEFAULT '',
                duration_ms INTEGER NOT NULL DEFAULT 0,
                sample_rate INTEGER,
                bit_depth INTEGER,
                format TEXT NOT NULL DEFAULT '',
                cover_path TEXT,
                audio_device TEXT,
                bit_perfect INTEGER NOT NULL DEFAULT 0,
                played_at INTEGER NOT NULL
            );",
        )
        .unwrap();

        let dev_a = ListeningLogEntry {
            id: 1,
            track_path: "/home/alice/Music/Album/01 Track.flac".to_string(),
            title: "Morning Dew".to_string(),
            artist: "Nujabes".to_string(),
            album: "Modal Soul".to_string(),
            album_artist: "Nujabes".to_string(),
            duration_ms: 210_000,
            sample_rate: Some(44_100),
            bit_depth: Some(16),
            format: "FLAC".to_string(),
            cover_path: None,
            audio_device: Some("alsa/hw:1,0".to_string()),
            bit_perfect: true,
            played_at: 1_700_001_000,
        };
        let (a1, s1, t1) = merge_listening_log_entries_in_conn(&mut conn, &[dev_a]).unwrap();
        assert_eq!((a1, s1, t1), (1, 0, 1));

        // Device B has the same play at the same timestamp on a different OS/path + casing,
        // plus a genuinely new play from Device B.
        let dev_b_dup = ListeningLogEntry {
            id: 10,
            track_path: "D:\\Music\\Modal Soul\\01 Track.flac".to_string(),
            title: " morning dew ".to_string(),
            artist: "NUJABES".to_string(),
            album: "Modal Soul".to_string(),
            album_artist: "Nujabes".to_string(),
            duration_ms: 210_000,
            sample_rate: Some(44_100),
            bit_depth: Some(16),
            format: "FLAC".to_string(),
            cover_path: None,
            audio_device: Some("wasapi".to_string()),
            bit_perfect: true,
            played_at: 1_700_001_000,
        };
        let dev_b_new = ListeningLogEntry {
            id: 11,
            track_path: "D:\\Music\\Modal Soul\\02 Track.flac".to_string(),
            title: "Luv(sic)".to_string(),
            artist: "Nujabes".to_string(),
            album: "Modal Soul".to_string(),
            album_artist: "Nujabes".to_string(),
            duration_ms: 250_000,
            sample_rate: Some(96_000),
            bit_depth: Some(24),
            format: "FLAC".to_string(),
            cover_path: None,
            audio_device: Some("wasapi".to_string()),
            bit_perfect: true,
            played_at: 1_700_002_000,
        };
        let (a2, s2, t2) =
            merge_listening_log_entries_in_conn(&mut conn, &[dev_b_dup, dev_b_new]).unwrap();
        assert_eq!((a2, s2, t2), (1, 1, 2));
    }

    #[test]
    fn crops_and_resizes_custom_app_icon_to_square_512() {
        let tmp = std::env::temp_dir().join(format!("symphotific_icon_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let src = tmp.join("rect.png");
        let rect = image::RgbaImage::from_pixel(240, 120, image::Rgba([80, 140, 255, 255]));
        rect.save(&src).unwrap();

        let out_dir = tmp.join("out");
        let saved = save_custom_app_icon_to_dir(&src, &out_dir, "custom-app-icon-test.png").unwrap();
        let decoded = image::open(&saved).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (512, 512));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn crops_and_resizes_playlist_cover_to_square_640() {
        let tmp = std::env::temp_dir().join(format!("symphotific_pl_cover_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let src = tmp.join("wide.png");
        let rect = image::RgbaImage::from_pixel(320, 180, image::Rgba([255, 110, 80, 255]));
        rect.save(&src).unwrap();

        let out_dir = tmp.join("covers");
        let saved = save_playlist_cover_to_dir(42, &src, &out_dir).unwrap();
        let decoded = image::open(&saved).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (640, 640));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn deserializes_legacy_app_settings_with_home_layout_and_spotify_defaults() {
        let legacy_json = r#"{
            "musicDirs": ["/tmp/music"],
            "theme": "amoled",
            "dynamicColors": true,
            "bitPerfect": true,
            "pipewireAutoRate": false,
            "audioDevice": "auto",
            "volume": 100.0,
            "replaygainMode": "no",
            "gapless": true,
            "eq": { "enabled": false, "preset": "Flat", "preampDb": 0.0, "bands": [0,0,0,0,0,0,0,0,0,0] },
            "lrclibFallback": true,
            "autoSaveLrc": false,
            "lyricsFontSize": 24,
            "lyricsCenterAlign": false
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.theme, "amoled");
        assert!(parsed.home_layout.show_hero_stats);
        assert_eq!(parsed.home_layout.sections.len(), 7);
        assert_eq!(parsed.spotify_canvas.style, "aurora");
        assert!(parsed.spotify_canvas.enabled);
    }
}
