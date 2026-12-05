use crate::audio::AudioEngine;
use crate::library;
use crate::models::Track;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::interface;
use zbus::zvariant::{ObjectPath, OwnedValue, Str, Value};

const MPRIS_OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const MPRIS_BUS_NAME: &str = "org.mpris.MediaPlayer2.archivetune";

#[derive(Debug)]
enum MprisEvent {
    Sync,
    Seeked(i64),
    Shutdown,
}

struct MprisInner {
    tx: Mutex<Option<UnboundedSender<MprisEvent>>>,
    shuffle: AtomicBool,
    loop_status: Mutex<String>,
}

#[derive(Clone)]
pub struct MprisHandle {
    inner: Arc<MprisInner>,
}

impl MprisHandle {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(MprisInner {
                tx: Mutex::new(None),
                shuffle: AtomicBool::new(false),
                loop_status: Mutex::new("None".to_string()),
            }),
        }
    }

    pub fn notify_state_changed(&self) {
        if let Some(tx) = self.inner.tx.lock().as_ref() {
            let _ = tx.send(MprisEvent::Sync);
        }
    }

    pub fn notify_seeked(&self, position_ms: u64) {
        if let Some(tx) = self.inner.tx.lock().as_ref() {
            let pos_us = (position_ms as i64).saturating_mul(1000);
            let _ = tx.send(MprisEvent::Seeked(pos_us));
        }
    }

    pub fn set_playback_options(&self, shuffle: bool, repeat_mode: &str) {
        let loop_str = match repeat_mode {
            "one" => "Track",
            "all" => "Playlist",
            _ => "None",
        };
        self.inner.shuffle.store(shuffle, Ordering::Relaxed);
        *self.inner.loop_status.lock() = loop_str.to_string();
        self.notify_state_changed();
    }

    pub fn shutdown(&self) {
        if let Some(tx) = self.inner.tx.lock().take() {
            let _ = tx.send(MprisEvent::Shutdown);
        }
    }

    pub fn start(&self, audio: Arc<AudioEngine>, app: AppHandle) {
        let inner = self.inner.clone();
        let handle = self.clone();

        tauri::async_runtime::spawn(async move {
            let (tx, mut rx) = unbounded_channel::<MprisEvent>();
            *inner.tx.lock() = Some(tx);

            let initial = build_initial_cache(&audio, &inner);
            let cache = Arc::new(Mutex::new(initial));

            let root = MprisRoot { app: app.clone() };
            let player = MprisPlayer {
                audio: audio.clone(),
                app: app.clone(),
                inner: inner.clone(),
                handle: handle.clone(),
                cache: cache.clone(),
            };

            let conn = match zbus::connection::Builder::session() {
                Ok(b) => match b
                    .serve_at(MPRIS_OBJECT_PATH, root)
                    .and_then(|b| b.serve_at(MPRIS_OBJECT_PATH, player))
                {
                    Ok(b) => match b.build().await {
                        Ok(c) => c,
                        Err(e) => {
                            eprintln!("Symphotific MPRIS2: failed to connect to session bus: {}", e);
                            return;
                        }
                    },
                    Err(e) => {
                        eprintln!("Symphotific MPRIS2: failed to register interfaces: {}", e);
                        return;
                    }
                },
                Err(e) => {
                    eprintln!("Symphotific MPRIS2: session bus unavailable: {}", e);
                    return;
                }
            };

            let name_ok = match conn
                .request_name_with_flags(MPRIS_BUS_NAME, RequestNameFlags::DoNotQueue.into())
                .await
            {
                Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => true,
                Ok(_) | Err(_) => {
                    let instance_name =
                        format!("{}.instance{}", MPRIS_BUS_NAME, std::process::id());
                    conn.request_name_with_flags(
                        instance_name.as_str(),
                        RequestNameFlags::DoNotQueue.into(),
                    )
                    .await
                    .is_ok()
                }
            };

            if !name_ok {
                eprintln!("Symphotific MPRIS2: failed to acquire D-Bus well-known name");
                return;
            }

            let Ok(iface_ref) = conn
                .object_server()
                .interface::<_, MprisPlayer>(MPRIS_OBJECT_PATH)
                .await
            else {
                eprintln!("Symphotific MPRIS2: Player interface missing on object server");
                return;
            };

            let mut cached_track_path: Option<String> = None;
            let mut cached_track: Option<Track> = None;

            while let Some(ev) = rx.recv().await {
                match ev {
                    MprisEvent::Shutdown => break,
                    MprisEvent::Seeked(pos_us) => {
                        let _ = MprisPlayer::seeked(iface_ref.signal_emitter(), pos_us).await;
                    }
                    MprisEvent::Sync => {
                        let st = audio.state.lock().clone();
                        let new_status = playback_status_str(&st).to_string();
                        let active_path = if new_status == "Stopped" {
                            None
                        } else {
                            st.current_path.clone()
                        };

                        if active_path != cached_track_path {
                            cached_track = active_path.as_deref().and_then(lookup_track_for_mpris);
                            cached_track_path = active_path.clone();
                        }

                        let new_meta = if new_status == "Stopped" {
                            HashMap::new()
                        } else {
                            build_mpris_metadata(
                                cached_track.as_ref(),
                                active_path.as_deref(),
                                st.duration_ms,
                            )
                        };

                        let new_track_id = active_path
                            .as_deref()
                            .map(make_track_object_path);
                        let new_volume = if st.bit_perfect {
                            1.0
                        } else if st.muted {
                            0.0
                        } else {
                            (st.volume / 100.0).clamp(0.0, 1.0)
                        };
                        let new_rate = if st.bit_perfect {
                            1.0
                        } else {
                            st.playback_speed.clamp(0.5, 2.0)
                        };
                        let new_shuffle = inner.shuffle.load(Ordering::Relaxed);
                        let new_loop = inner.loop_status.lock().clone();

                        let (
                            status_changed,
                            meta_changed,
                            volume_changed,
                            rate_changed,
                            shuffle_changed,
                            loop_changed,
                        ) = {
                            let mut c = cache.lock();
                            let s_chg = c.playback_status != new_status;
                            let m_chg = c.metadata_key != (active_path.clone(), st.duration_ms, cached_track.as_ref().map(|t| t.title.clone()))
                                || c.playback_status == "Stopped" && new_status != "Stopped"
                                || c.playback_status != "Stopped" && new_status == "Stopped";
                            let v_chg = (c.volume - new_volume).abs() > 0.001;
                            let r_chg = (c.rate - new_rate).abs() > 0.001;
                            let sh_chg = c.shuffle != new_shuffle;
                            let l_chg = c.loop_status != new_loop;

                            if s_chg {
                                c.playback_status = new_status;
                            }
                            if m_chg {
                                c.metadata = new_meta;
                                c.metadata_key = (
                                    active_path,
                                    st.duration_ms,
                                    cached_track.as_ref().map(|t| t.title.clone()),
                                );
                                c.current_track_id = new_track_id;
                            }
                            if v_chg {
                                c.volume = new_volume;
                            }
                            if r_chg {
                                c.rate = new_rate;
                            }
                            if sh_chg {
                                c.shuffle = new_shuffle;
                            }
                            if l_chg {
                                c.loop_status = new_loop;
                            }
                            (s_chg, m_chg, v_chg, r_chg, sh_chg, l_chg)
                        };

                        let emitter = iface_ref.signal_emitter();
                        let player_ref = iface_ref.get().await;
                        if m_chg_should_emit(meta_changed) {
                            let _ = player_ref.metadata_changed(emitter).await;
                        }
                        if status_changed {
                            let _ = player_ref.playback_status_changed(emitter).await;
                        }
                        if volume_changed {
                            let _ = player_ref.volume_changed(emitter).await;
                        }
                        if rate_changed {
                            let _ = player_ref.rate_changed(emitter).await;
                        }
                        if shuffle_changed {
                            let _ = player_ref.shuffle_changed(emitter).await;
                        }
                        if loop_changed {
                            let _ = player_ref.loop_status_changed(emitter).await;
                        }
                    }
                }
            }

            drop(iface_ref);
            drop(conn);
        });
    }
}

#[inline]
fn m_chg_should_emit(changed: bool) -> bool {
    changed
}

fn playback_status_str(st: &crate::models::PlaybackState) -> &'static str {
    if !st.playing {
        "Stopped"
    } else if st.paused {
        "Paused"
    } else {
        "Playing"
    }
}

struct MprisPlayerCache {
    playback_status: String,
    metadata: HashMap<String, OwnedValue>,
    metadata_key: (Option<String>, u64, Option<String>),
    current_track_id: Option<String>,
    volume: f64,
    rate: f64,
    shuffle: bool,
    loop_status: String,
}

fn lookup_track_for_mpris(path: &str) -> Option<Track> {
    library::get_track_by_path(path).or_else(|| {
        Path::new(path)
            .is_file()
            .then(|| library::probe_audio_file_as_track(Path::new(path), None))
    })
}

fn build_initial_cache(audio: &AudioEngine, inner: &MprisInner) -> MprisPlayerCache {
    let st = audio.state.lock().clone();
    let status = playback_status_str(&st).to_string();
    let track = st
        .current_path
        .as_deref()
        .and_then(lookup_track_for_mpris);
    let metadata = if status == "Stopped" {
        HashMap::new()
    } else {
        build_mpris_metadata(track.as_ref(), st.current_path.as_deref(), st.duration_ms)
    };
    MprisPlayerCache {
        playback_status: status,
        metadata,
        metadata_key: (
            st.current_path.clone(),
            st.duration_ms,
            track.as_ref().map(|t| t.title.clone()),
        ),
        current_track_id: st.current_path.as_deref().map(make_track_object_path),
        volume: if st.bit_perfect {
            1.0
        } else if st.muted {
            0.0
        } else {
            (st.volume / 100.0).clamp(0.0, 1.0)
        },
        rate: if st.bit_perfect {
            1.0
        } else {
            st.playback_speed.clamp(0.5, 2.0)
        },
        shuffle: inner.shuffle.load(Ordering::Relaxed),
        loop_status: inner.loop_status.lock().clone(),
    }
}

pub fn make_track_object_path(path: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{:02x}", b));
    }
    format!("/org/archivetune/track/{}", hex)
}

pub fn file_path_to_uri(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 16);
    out.push_str("file://");
    for &b in path.as_bytes() {
        let is_safe = b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'.' | b'_' | b'~');
        if is_safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn build_mpris_metadata(
    track: Option<&Track>,
    fallback_path: Option<&str>,
    fallback_duration_ms: u64,
) -> HashMap<String, OwnedValue> {
    let mut map = HashMap::new();
    let effective_path = track
        .map(|t| t.path.as_str())
        .or(fallback_path)
        .unwrap_or("");

    if effective_path.is_empty() {
        return map;
    }

    let track_id_str = make_track_object_path(effective_path);
    if let Ok(obj_path) = ObjectPath::try_from(track_id_str.as_str()) {
        if let Ok(v) = OwnedValue::try_from(Value::from(obj_path)) {
            map.insert("mpris:trackid".to_string(), v);
        }
    }

    let duration_ms = track
        .map(|t| t.duration_ms)
        .filter(|&d| d > 0)
        .unwrap_or(fallback_duration_ms);
    if duration_ms > 0 {
        let length_us = (duration_ms as i64).saturating_mul(1000);
        map.insert("mpris:length".to_string(), OwnedValue::from(length_us));
    }

    map.insert(
        "xesam:url".to_string(),
        OwnedValue::from(Str::from(file_path_to_uri(effective_path))),
    );

    if let Some(t) = track {
        if !t.title.trim().is_empty() {
            map.insert(
                "xesam:title".to_string(),
                OwnedValue::from(Str::from(t.title.as_str())),
            );
        }
        let artist = if t.artist.trim().is_empty() {
            "Unknown Artist"
        } else {
            t.artist.as_str()
        };
        if let Ok(v) = OwnedValue::try_from(Value::from(vec![artist.to_string()])) {
            map.insert("xesam:artist".to_string(), v);
        }
        if !t.album.trim().is_empty() {
            map.insert(
                "xesam:album".to_string(),
                OwnedValue::from(Str::from(t.album.as_str())),
            );
        }
        if !t.album_artist.trim().is_empty() {
            if let Ok(v) =
                OwnedValue::try_from(Value::from(vec![t.album_artist.clone()]))
            {
                map.insert("xesam:albumArtist".to_string(), v);
            }
        }
        if let Some(num) = t.track_number.filter(|&n| n > 0) {
            map.insert("xesam:trackNumber".to_string(), OwnedValue::from(num as i32));
        }
        if let Some(disc) = t.disc_number.filter(|&d| d > 0) {
            map.insert("xesam:discNumber".to_string(), OwnedValue::from(disc as i32));
        }
        if let Some(ref genre) = t.genre {
            if !genre.trim().is_empty() {
                if let Ok(v) = OwnedValue::try_from(Value::from(vec![genre.clone()])) {
                    map.insert("xesam:genre".to_string(), v);
                }
            }
        }
        if let Some(ref cover) = t.cover_path {
            if !cover.trim().is_empty() && Path::new(cover).exists() {
                map.insert(
                    "mpris:artUrl".to_string(),
                    OwnedValue::from(Str::from(file_path_to_uri(cover))),
                );
            }
        }
    } else {
        let filename_title = Path::new(effective_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown Track");
        map.insert(
            "xesam:title".to_string(),
            OwnedValue::from(Str::from(filename_title)),
        );
    }

    map
}

struct MprisRoot {
    app: AppHandle,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl MprisRoot {
    async fn raise(&self) {
        if let Some(win) = self.app.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }

    async fn quit(&self) {
        self.app.exit(0);
    }

    #[zbus(property)]
    async fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_set_fullscreen(&self) -> bool {
        false
    }

    #[zbus(property)]
    async fn fullscreen(&self) -> bool {
        false
    }

    #[zbus(property)]
    async fn set_fullscreen(&self, _val: bool) -> zbus::fdo::Result<()> {
        Ok(())
    }

    #[zbus(property)]
    async fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    async fn identity(&self) -> &str {
        "Symphotific"
    }

    #[zbus(property)]
    async fn desktop_entry(&self) -> &str {
        "archivetune"
    }

    #[zbus(property)]
    async fn supported_uri_schemes(&self) -> Vec<String> {
        vec!["file".to_string()]
    }

    #[zbus(property)]
    async fn supported_mime_types(&self) -> Vec<String> {
        vec![
            "audio/flac",
            "audio/x-flac",
            "audio/wav",
            "audio/x-wav",
            "audio/aiff",
            "audio/x-aiff",
            "audio/mp4",
            "audio/x-m4a",
            "audio/mpeg",
            "audio/ogg",
            "audio/opus",
            "audio/x-wavpack",
            "audio/x-ape",
            "audio/dsd",
        ]
        .into_iter()
        .map(|s| s.to_string())
        .collect()
    }
}

struct MprisPlayer {
    audio: Arc<AudioEngine>,
    app: AppHandle,
    inner: Arc<MprisInner>,
    handle: MprisHandle,
    cache: Arc<Mutex<MprisPlayerCache>>,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl MprisPlayer {
    async fn next(&self) {
        let _ = self.app.emit("mpris-next", ());
    }

    async fn previous(&self) {
        let _ = self.app.emit("mpris-prev", ());
    }

    async fn pause(&self) {
        self.audio.pause();
    }

    async fn play_pause(&self) {
        if self.audio.has_loaded_track() {
            self.audio.toggle_pause();
        } else {
            let _ = self.app.emit("mpris-play", ());
        }
    }

    async fn play(&self) {
        if self.audio.has_loaded_track() {
            self.audio.play();
        } else {
            let _ = self.app.emit("mpris-play", ());
        }
    }

    async fn stop(&self) {
        self.audio.stop();
    }

    async fn seek(&self, offset_us: i64) {
        let (pos_ms, dur_ms) = {
            let st = self.audio.state.lock();
            (st.position_ms, st.duration_ms)
        };
        let delta_ms = offset_us / 1000;
        let max_ms = if dur_ms > 0 { dur_ms as i64 } else { i64::MAX };
        let target_ms = (pos_ms as i64).saturating_add(delta_ms).clamp(0, max_ms) as u64;
        self.audio.seek_to(target_ms);
    }

    async fn set_position(&self, track_id: ObjectPath<'_>, position_us: i64) {
        if position_us < 0 {
            return;
        }
        let matches = {
            let c = self.cache.lock();
            c.current_track_id.as_deref() == Some(track_id.as_str())
        };
        if !matches {
            return;
        }
        self.audio.seek_to((position_us / 1000) as u64);
    }

    async fn open_uri(&self, _uri: &str) {}

    #[zbus(signal)]
    async fn seeked(emitter: &zbus::object_server::SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    async fn playback_status(&self) -> String {
        self.cache.lock().playback_status.clone()
    }

    #[zbus(property)]
    async fn loop_status(&self) -> String {
        self.cache.lock().loop_status.clone()
    }

    #[zbus(property)]
    async fn set_loop_status(&self, status: String) -> zbus::fdo::Result<()> {
        match status.as_str() {
            "None" | "Track" | "Playlist" => {
                *self.inner.loop_status.lock() = status.clone();
                let _ = self.app.emit("mpris-loop-status", status);
                self.handle.notify_state_changed();
                Ok(())
            }
            _ => Err(zbus::fdo::Error::InvalidArgs(format!(
                "Invalid LoopStatus: {}",
                status
            ))),
        }
    }

    #[zbus(property)]
    async fn rate(&self) -> f64 {
        self.cache.lock().rate
    }

    #[zbus(property)]
    async fn set_rate(&self, rate: f64) -> zbus::fdo::Result<()> {
        if rate <= 0.0 {
            return Err(zbus::fdo::Error::InvalidArgs(
                "Playback rate must be positive".to_string(),
            ));
        }
        self.audio.set_playback_speed(rate);
        Ok(())
    }

    #[zbus(property)]
    async fn shuffle(&self) -> bool {
        self.cache.lock().shuffle
    }

    #[zbus(property)]
    async fn set_shuffle(&self, shuffle: bool) -> zbus::fdo::Result<()> {
        self.inner.shuffle.store(shuffle, Ordering::Relaxed);
        let _ = self.app.emit("mpris-shuffle", shuffle);
        self.handle.notify_state_changed();
        Ok(())
    }

    #[zbus(property)]
    async fn metadata(&self) -> HashMap<String, OwnedValue> {
        self.cache.lock().metadata.clone()
    }

    #[zbus(property)]
    async fn volume(&self) -> f64 {
        self.cache.lock().volume
    }

    #[zbus(property)]
    async fn set_volume(&self, volume: f64) -> zbus::fdo::Result<()> {
        self.audio.set_volume((volume.clamp(0.0, 1.0)) * 100.0);
        Ok(())
    }

    #[zbus(property(emits_changed_signal = "false"))]
    async fn position(&self) -> i64 {
        (self.audio.state.lock().position_ms as i64).saturating_mul(1000)
    }

    #[zbus(property)]
    async fn minimum_rate(&self) -> f64 {
        0.5
    }

    #[zbus(property)]
    async fn maximum_rate(&self) -> f64 {
        2.0
    }

    #[zbus(property)]
    async fn can_go_next(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_go_previous(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_seek(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_control(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track() -> Track {
        Track {
            id: 1,
            path: "/home/user/Music/Hi-Res Album/01 Track #1 (24bit).flac".to_string(),
            title: "Track #1".to_string(),
            artist: "Artist A, Artist B".to_string(),
            album: "Hi-Res Album".to_string(),
            album_artist: "Artist A".to_string(),
            genre: Some("Electronic".to_string()),
            track_number: Some(1),
            disc_number: Some(2),
            year: Some(2025),
            duration_ms: 215_432,
            sample_rate: Some(96_000),
            bit_depth: Some(24),
            channels: Some(2),
            bitrate_kbps: Some(2800),
            format: "FLAC".to_string(),
            file_size: 42_000_000,
            cover_path: None,
            accent_color: None,
            has_lyrics: false,
            is_favorite: false,
            play_count: 0,
            last_played: None,
            date_added: 0,
            replaygain_track: None,
            replaygain_album: None,
        }
    }

    #[test]
    fn test_track_object_path_is_valid_dbus_path() {
        let p = make_track_object_path("/home/user/Music/01 Hello World (Live) [FLAC].flac");
        assert!(p.starts_with("/org/archivetune/track/"));
        assert!(ObjectPath::try_from(p.as_str()).is_ok());
    }

    #[test]
    fn test_file_path_to_uri_encodes_spaces_and_symbols() {
        let uri = file_path_to_uri("/home/user/Music/Café #1 (24bit)/01 Song.flac");
        assert_eq!(
            uri,
            "file:///home/user/Music/Caf%C3%A9%20%231%20%2824bit%29/01%20Song.flac"
        );
    }

    #[test]
    fn test_build_mpris_metadata_fields() {
        let track = sample_track();
        let meta = build_mpris_metadata(Some(&track), Some(&track.path), track.duration_ms);
        assert!(meta.contains_key("mpris:trackid"));
        assert_eq!(
            i64::try_from(meta.get("mpris:length").unwrap().clone()).unwrap(),
            215_432_000
        );
        assert_eq!(
            String::try_from(meta.get("xesam:title").unwrap().clone()).unwrap(),
            "Track #1"
        );
        assert_eq!(
            Vec::<String>::try_from(meta.get("xesam:artist").unwrap().clone()).unwrap(),
            vec!["Artist A, Artist B".to_string()]
        );
        assert_eq!(
            String::try_from(meta.get("xesam:album").unwrap().clone()).unwrap(),
            "Hi-Res Album"
        );
        assert_eq!(
            Vec::<String>::try_from(meta.get("xesam:albumArtist").unwrap().clone()).unwrap(),
            vec!["Artist A".to_string()]
        );
        assert_eq!(
            i32::try_from(meta.get("xesam:trackNumber").unwrap().clone()).unwrap(),
            1
        );
        assert_eq!(
            i32::try_from(meta.get("xesam:discNumber").unwrap().clone()).unwrap(),
            2
        );
        assert_eq!(
            Vec::<String>::try_from(meta.get("xesam:genre").unwrap().clone()).unwrap(),
            vec!["Electronic".to_string()]
        );
        assert!(meta.contains_key("xesam:url"));
        assert!(!meta.contains_key("mpris:artUrl"));
    }

    struct SmokeRoot;

    #[interface(name = "org.mpris.MediaPlayer2")]
    impl SmokeRoot {
        #[zbus(property)]
        async fn identity(&self) -> &str {
            "Symphotific"
        }

        #[zbus(property)]
        async fn desktop_entry(&self) -> &str {
            "archivetune"
        }
    }

    #[test]
    fn test_session_bus_properties_get_all_smoke() {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            return;
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let bus_name = format!("org.mpris.MediaPlayer2.archivetune_test_{}", std::process::id());
            let Ok(server) = zbus::connection::Builder::session()
                .and_then(|b| b.serve_at(MPRIS_OBJECT_PATH, SmokeRoot))
            else {
                return;
            };
            let Ok(server) = server.build().await else {
                return;
            };
            if server.request_name(bus_name.as_str()).await.is_err() {
                return;
            }
            let client = zbus::Connection::session().await.unwrap();
            let reply = client
                .call_method(
                    Some(bus_name.as_str()),
                    MPRIS_OBJECT_PATH,
                    Some("org.freedesktop.DBus.Properties"),
                    "GetAll",
                    &("org.mpris.MediaPlayer2",),
                )
                .await
                .unwrap();
            let props: HashMap<String, OwnedValue> = reply.body().deserialize().unwrap();
            assert_eq!(
                String::try_from(props.get("Identity").unwrap().clone()).unwrap(),
                "Symphotific"
            );
            assert_eq!(
                String::try_from(props.get("DesktopEntry").unwrap().clone()).unwrap(),
                "archivetune"
            );
        });
    }
}
