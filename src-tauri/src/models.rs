use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub duration_ms: u64,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub format: String,
    pub file_size: u64,
    pub cover_path: Option<String>,
    pub accent_color: Option<String>,
    pub has_lyrics: bool,
    pub is_favorite: bool,
    pub play_count: u32,
    pub last_played: Option<i64>,
    pub date_added: i64,
    pub replaygain_track: Option<f64>,
    pub replaygain_album: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningLogEntry {
    pub id: i64,
    pub track_path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub duration_ms: u64,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub format: String,
    pub cover_path: Option<String>,
    pub audio_device: Option<String>,
    pub bit_perfect: bool,
    pub played_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackTechnicalInfo {
    pub path: String,
    pub file_size: u64,
    pub format: String,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub duration_ms: u64,
    pub is_lossless: bool,
    pub is_hi_res: bool,
    pub replaygain_track: Option<f64>,
    pub replaygain_album: Option<f64>,
    pub tags: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub created_at: i64,
    pub track_count: u32,
    pub total_duration_ms: u64,
    pub cover_path: Option<String>,
    #[serde(default)]
    pub custom_cover_path: Option<String>,
    pub track_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub total: usize,
    pub processed: usize,
    pub added_or_updated: usize,
    pub current_file: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricWord {
    pub time_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub words: Vec<LyricWord>,
    #[serde(default)]
    pub is_background: bool,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub romanization: Option<String>,
    #[serde(default)]
    pub translation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPayload {
    pub synced: bool,
    #[serde(default)]
    pub word_synced: bool,
    pub source: String,
    pub lines: Vec<LyricLine>,
    pub raw_text: String,
    pub offset_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DacCapabilities {
    pub card_number: u32,
    pub device_number: u32,
    pub card_name: String,
    pub is_usb_dac: bool,
    pub usb_id: Option<String>,
    pub supported_rates: Vec<u32>,
    pub supported_formats: Vec<String>,
    pub supports_dsd: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub description: String,
    pub backend: String, // "alsa-direct" | "pipewire" | "pulse" | "alsa" | "auto" | "other"
    pub is_hardware_direct: bool,
    pub is_usb_dac: bool,
    pub dac_info: Option<DacCapabilities>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareOutputParams {
    pub card_device: String,
    pub access: Option<String>,
    pub format: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub period_size: Option<u32>,
    pub buffer_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipeWireStatus {
    pub available: bool,
    pub clock_rate: Option<u32>,
    pub force_rate: Option<u32>,
    pub allowed_rates: Vec<u32>,
    pub quantum: Option<u32>,
    pub multi_rate_configured: bool,
    pub config_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqualizerSettings {
    pub enabled: bool,
    pub preset: String,
    pub preamp_db: f64,
    /// 10 bands: 32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000 Hz (-12.0..+12.0 dB)
    pub bands: Vec<f64>,
}

impl Default for EqualizerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: "Flat".to_string(),
            preamp_db: 0.0,
            bands: vec![0.0; 10],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalPathStatus {
    pub status: String, // "bit-perfect" | "lossless" | "resampled" | "dsp" | "idle"
    pub summary: String,
    pub source_sample_rate: Option<u32>,
    pub source_bit_depth: Option<u8>,
    pub source_format: Option<String>,
    pub decoder_sample_rate: Option<u32>,
    pub decoder_format: Option<String>,
    pub output_sample_rate: Option<u32>,
    pub output_format: Option<String>,
    pub hardware_sample_rate: Option<u32>,
    pub hardware_format: Option<String>,
    pub hardware_device: Option<String>,
    pub dsp_active: bool,
    pub dsp_details: Vec<String>,
    pub resampled: bool,
    pub exclusive_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub playing: bool,
    pub paused: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f64,
    pub muted: bool,
    pub bit_perfect: bool,
    pub pipewire_auto_rate: bool,
    pub gapless: bool,
    pub replaygain_mode: String, // "no" | "track" | "album"
    pub playback_speed: f64,
    pub audio_device: String,
    pub current_ao: String,
    pub output_sample_rate: Option<u32>,
    pub output_format: Option<String>,
    pub output_channels: Option<String>,
    pub decoder_sample_rate: Option<u32>,
    pub decoder_format: Option<String>,
    pub codec: Option<String>,
    pub audio_bitrate: Option<u64>,
    pub current_path: Option<String>,
    pub next_path: Option<String>,
    pub hardware_params: Option<HardwareOutputParams>,
    pub signal_path: SignalPathStatus,
    pub eq: EqualizerSettings,
    pub error: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_scrobble_percent() -> u8 {
    50
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LastFmSettings {
    pub enabled: bool,
    pub api_key: String,
    pub api_secret: String,
    pub session_key: Option<String>,
    pub username: Option<String>,
    pub send_now_playing: bool,
    pub sync_love: bool,
    pub scrobble_percent: u8,
}

impl Default for LastFmSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            api_key: String::new(),
            api_secret: String::new(),
            session_key: None,
            username: None,
            send_now_playing: true,
            sync_love: true,
            scrobble_percent: default_scrobble_percent(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastFmAuthToken {
    pub token: String,
    pub auth_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastFmStatus {
    pub connected: bool,
    pub username: Option<String>,
    pub pending_scrobbles: u32,
}

fn default_gemini_model() -> String {
    "gemini-4-hydrogen".to_string()
}

fn default_target_language() -> String {
    "English".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeminiLyricsSettings {
    pub enabled: bool,
    pub api_key: String,
    #[serde(default = "default_gemini_model")]
    pub model: String,
    #[serde(default = "default_target_language")]
    pub target_language: String,
    pub show_romanization: bool,
    pub show_translation: bool,
    pub auto_generate: bool,
}

impl Default for GeminiLyricsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            api_key: String::new(),
            model: default_gemini_model(),
            target_language: default_target_language(),
            show_romanization: true,
            show_translation: true,
            auto_generate: true,
        }
    }
}

fn default_max_cache_mb() -> u64 {
    2048
}

fn default_preload_count() -> u8 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GoogleDriveSettings {
    pub client_id: String,
    pub client_secret: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub token_expires_at: Option<i64>,
    pub user_email: Option<String>,
    pub user_name: Option<String>,
    pub backup_folder_id: Option<String>,
    pub backup_file_id: Option<String>,
    #[serde(default)]
    pub profile_file_id: Option<String>,
    #[serde(default)]
    pub profile_updated_at: i64,
    pub last_backup_at: Option<i64>,
    pub last_backup_count: Option<u32>,
    #[serde(default = "default_true")]
    pub auto_backup_log: bool,
    #[serde(default = "default_max_cache_mb")]
    pub max_cache_mb: u64,
    #[serde(default = "default_preload_count")]
    pub preload_count: u8,
}

impl Default for GoogleDriveSettings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            client_secret: String::new(),
            access_token: None,
            refresh_token: None,
            token_expires_at: None,
            user_email: None,
            user_name: None,
            backup_folder_id: None,
            backup_file_id: None,
            profile_file_id: None,
            profile_updated_at: 0,
            last_backup_at: None,
            last_backup_count: None,
            auto_backup_log: true,
            max_cache_mb: default_max_cache_mb(),
            preload_count: default_preload_count(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveCredentials {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveStatus {
    pub connected: bool,
    pub has_oauth_client: bool,
    pub user_email: Option<String>,
    pub user_name: Option<String>,
    pub last_backup_at: Option<i64>,
    pub last_backup_count: Option<u32>,
    pub cache_bytes: u64,
    pub cached_files: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveItem {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub is_folder: bool,
    pub size: u64,
    pub modified_time: Option<String>,
    pub cached: bool,
    pub cached_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveBackupResult {
    pub file_id: String,
    pub file_name: String,
    pub entry_count: usize,
    pub backed_up_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveRestoreResult {
    pub added: usize,
    pub skipped: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveSyncResult {
    pub pulled: usize,
    pub pushed: usize,
    pub total: usize,
    pub synced_at: i64,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveProfileSyncResult {
    pub pulled_settings: bool,
    pub pulled_playlists: usize,
    pub pulled_icon: bool,
    pub pushed: bool,
    pub synced_at: i64,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GDriveDownloadProgress {
    pub file_id: String,
    pub name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_size: u64,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    pub file_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeSectionConfig {
    pub id: String,
    #[serde(default = "default_true")]
    pub visible: bool,
}

pub fn default_home_sections() -> Vec<HomeSectionConfig> {
    [
        "hero",
        "pinned_playlists",
        "quick_picks",
        "recently_played",
        "favorites",
        "hires_albums",
        "recent_albums",
    ]
    .into_iter()
    .map(|id| HomeSectionConfig {
        id: id.to_string(),
        visible: true,
    })
    .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HomeLayoutSettings {
    #[serde(default = "default_home_sections")]
    pub sections: Vec<HomeSectionConfig>,
    pub pinned_playlist_ids: Vec<i64>,
    pub custom_heading: String,
    #[serde(default = "default_true")]
    pub show_hero_stats: bool,
    pub compact_cards: bool,
}

impl Default for HomeLayoutSettings {
    fn default() -> Self {
        Self {
            sections: default_home_sections(),
            pinned_playlist_ids: Vec::new(),
            custom_heading: String::new(),
            show_hero_stats: true,
            compact_cards: false,
        }
    }
}

fn default_canvas_style() -> String {
    "aurora".to_string()
}

fn default_canvas_intensity() -> f64 {
    0.75
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpotifyCanvasSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub client_id: String,
    pub client_secret: String,
    #[serde(default = "default_canvas_style")]
    pub style: String,
    #[serde(default = "default_canvas_intensity")]
    pub intensity: f64,
    #[serde(default = "default_true")]
    pub show_visualizer: bool,
    #[serde(default = "default_true")]
    pub prefer_spotify_art: bool,
}

impl Default for SpotifyCanvasSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            client_id: String::new(),
            client_secret: String::new(),
            style: default_canvas_style(),
            intensity: default_canvas_intensity(),
            show_visualizer: true,
            prefer_spotify_art: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyTrackVisual {
    pub matched: bool,
    pub spotify_track_id: Option<String>,
    pub spotify_url: Option<String>,
    pub track_name: Option<String>,
    pub artist_name: Option<String>,
    pub album_art_url: Option<String>,
    pub artist_image_url: Option<String>,
    pub genres: Vec<String>,
    pub popularity: Option<u32>,
    pub tempo: Option<f64>,
    pub energy: Option<f64>,
    pub valence: Option<f64>,
    pub custom_canvas_path: Option<String>,
    pub custom_canvas_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub music_dirs: Vec<String>,
    pub theme: String, // "dark" | "amoled" | "light"
    pub dynamic_colors: bool,
    pub bit_perfect: bool,
    pub pipewire_auto_rate: bool,
    pub audio_device: String,
    pub volume: f64,
    pub replaygain_mode: String,
    pub gapless: bool,
    pub eq: EqualizerSettings,
    pub lrclib_fallback: bool,
    #[serde(default = "default_true")]
    pub prefer_word_lyrics: bool,
    pub auto_save_lrc: bool,
    pub lyrics_font_size: u32,
    pub lyrics_center_align: bool,
    #[serde(default)]
    pub lastfm: LastFmSettings,
    #[serde(default)]
    pub gemini: GeminiLyricsSettings,
    #[serde(default)]
    pub gdrive: GoogleDriveSettings,
    #[serde(default)]
    pub custom_app_icon: Option<String>,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub home_layout: HomeLayoutSettings,
    #[serde(default)]
    pub spotify_canvas: SpotifyCanvasSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        let default_dir = dirs::audio_dir()
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| std::path::PathBuf::from("/"))
                    .join("Music")
            })
            .to_string_lossy()
            .to_string();
        Self {
            music_dirs: vec![default_dir],
            theme: "dark".to_string(),
            dynamic_colors: true,
            bit_perfect: true,
            pipewire_auto_rate: false,
            audio_device: "auto".to_string(),
            volume: 100.0,
            replaygain_mode: "no".to_string(),
            gapless: true,
            eq: EqualizerSettings::default(),
            lrclib_fallback: true,
            prefer_word_lyrics: true,
            auto_save_lrc: false,
            lyrics_font_size: 24,
            lyrics_center_align: false,
            lastfm: LastFmSettings::default(),
            gemini: GeminiLyricsSettings::default(),
            gdrive: GoogleDriveSettings::default(),
            custom_app_icon: None,
            auto_check_updates: true,
            home_layout: HomeLayoutSettings::default(),
            spotify_canvas: SpotifyCanvasSettings::default(),
        }
    }
}
