export interface Track {
  id: number;
  path: string;
  title: string;
  artist: string;
  album: string;
  albumArtist: string;
  genre: string | null;
  trackNumber: number | null;
  discNumber: number | null;
  year: number | null;
  durationMs: number;
  sampleRate: number | null;
  bitDepth: number | null;
  channels: number | null;
  bitrateKbps: number | null;
  format: string;
  fileSize: number;
  coverPath: string | null;
  accentColor: string | null;
  hasLyrics: boolean;
  isFavorite: boolean;
  playCount: number;
  lastPlayed: number | null;
  dateAdded: number;
  replaygainTrack: number | null;
  replaygainAlbum: number | null;
}

export interface TrackTechnicalInfo {
  path: string;
  fileSize: number;
  format: string;
  sampleRate: number | null;
  bitDepth: number | null;
  channels: number | null;
  bitrateKbps: number | null;
  durationMs: number;
  isLossless: boolean;
  isHiRes: boolean;
  replaygainTrack: number | null;
  replaygainAlbum: number | null;
  tags: [string, string][];
}

export interface Playlist {
  id: number;
  name: string;
  description: string;
  createdAt: number;
  trackCount: number;
  totalDurationMs: number;
  coverPath: string | null;
  customCoverPath?: string | null;
  trackPaths: string[];
}

export interface ScanProgress {
  total: number;
  processed: number;
  addedOrUpdated: number;
  currentFile: string;
  done: boolean;
}

export interface LyricWord {
  timeMs: number;
  endMs: number;
  text: string;
}

export interface LyricLine {
  timeMs: number;
  endMs: number;
  text: string;
  words: LyricWord[];
  isBackground?: boolean;
  agent?: string | null;
  romanization?: string | null;
  translation?: string | null;
}

export interface LyricsPayload {
  synced: boolean;
  wordSynced: boolean;
  source: string;
  lines: LyricLine[];
  rawText: string;
  offsetMs: number;
}

export interface DacCapabilities {
  cardNumber: number;
  deviceNumber: number;
  cardName: string;
  isUsbDac: boolean;
  usbId: string | null;
  supportedRates: number[];
  supportedFormats: string[];
  supportsDsd: boolean;
}

export interface AudioDevice {
  id: string;
  name: string;
  description: string;
  backend: string;
  isHardwareDirect: boolean;
  isUsbDac: boolean;
  dacInfo: DacCapabilities | null;
}

export interface HardwareOutputParams {
  cardDevice: string;
  access: string | null;
  format: string | null;
  sampleRate: number | null;
  channels: number | null;
  periodSize: number | null;
  bufferSize: number | null;
}

export interface PipeWireStatus {
  available: boolean;
  clockRate: number | null;
  forceRate: number | null;
  allowedRates: number[];
  quantum: number | null;
  multiRateConfigured: boolean;
  configPath: string;
}

export interface EqualizerSettings {
  enabled: boolean;
  preset: string;
  preampDb: number;
  bands: number[];
}

export interface SignalPathStatus {
  status: "bit-perfect" | "lossless" | "resampled" | "dsp" | "idle" | string;
  summary: string;
  sourceSampleRate: number | null;
  sourceBitDepth: number | null;
  sourceFormat: string | null;
  decoderSampleRate: number | null;
  decoderFormat: string | null;
  outputSampleRate: number | null;
  outputFormat: string | null;
  hardwareSampleRate: number | null;
  hardwareFormat: string | null;
  hardwareDevice: string | null;
  dspActive: boolean;
  dspDetails: string[];
  resampled: boolean;
  exclusiveMode: boolean;
}

export interface PlaybackState {
  playing: boolean;
  paused: boolean;
  positionMs: number;
  durationMs: number;
  volume: number;
  muted: boolean;
  bitPerfect: boolean;
  pipewireAutoRate: boolean;
  gapless: boolean;
  replaygainMode: string;
  playbackSpeed: number;
  audioDevice: string;
  currentAo: string;
  outputSampleRate: number | null;
  outputFormat: string | null;
  outputChannels: string | null;
  decoderSampleRate: number | null;
  decoderFormat: string | null;
  codec: string | null;
  audioBitrate: number | null;
  currentPath: string | null;
  nextPath: string | null;
  hardwareParams: HardwareOutputParams | null;
  signalPath: SignalPathStatus;
  eq: EqualizerSettings;
  error: string | null;
}

export interface LastFmSettings {
  enabled: boolean;
  apiKey: string;
  apiSecret: string;
  sessionKey: string | null;
  username: string | null;
  sendNowPlaying: boolean;
  syncLove: boolean;
  scrobblePercent: number;
}

export interface LastFmAuthToken {
  token: string;
  authUrl: string;
}

export interface LastFmStatus {
  connected: boolean;
  username: string | null;
  pendingScrobbles: number;
}

export interface GeminiLyricsSettings {
  enabled: boolean;
  apiKey: string;
  model: string;
  targetLanguage: string;
  showRomanization: boolean;
  showTranslation: boolean;
  autoGenerate: boolean;
}

export interface GoogleDriveSettings {
  clientId: string;
  clientSecret: string;
  accessToken: string | null;
  refreshToken: string | null;
  tokenExpiresAt: number | null;
  userEmail: string | null;
  userName: string | null;
  backupFolderId: string | null;
  backupFileId: string | null;
  profileFileId?: string | null;
  profileUpdatedAt?: number;
  lastBackupAt: number | null;
  lastBackupCount: number | null;
  autoBackupLog: boolean;
  maxCacheMb: number;
  preloadCount?: number;
}

export interface GDriveCredentials {
  clientId: string;
  clientSecret: string;
}

export interface GDriveStatus {
  connected: boolean;
  hasOauthClient: boolean;
  userEmail: string | null;
  userName: string | null;
  lastBackupAt: number | null;
  lastBackupCount: number | null;
  cacheBytes: number;
  cachedFiles: number;
}

export interface GDriveItem {
  id: string;
  name: string;
  mimeType: string;
  isFolder: boolean;
  size: number;
  modifiedTime: string | null;
  cached: boolean;
  cachedPath: string | null;
}

export interface GDriveBackupResult {
  fileId: string;
  fileName: string;
  entryCount: number;
  backedUpAt: number;
}

export interface GDriveRestoreResult {
  added: number;
  skipped: number;
  total: number;
}

export interface GDriveSyncResult {
  pulled: number;
  pushed: number;
  total: number;
  syncedAt: number;
  fileName: string;
}

export interface GDriveProfileSyncResult {
  pulledSettings: boolean;
  pulledPlaylists: number;
  pulledIcon: boolean;
  pushed: boolean;
  syncedAt: number;
  fileName: string;
}

export interface GDriveDownloadProgress {
  fileId: string;
  name: string;
  downloadedBytes: number;
  totalBytes: number;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseName: string;
  releaseNotes: string;
  releaseUrl: string;
  assetName: string | null;
  assetDownloadUrl: string | null;
  assetSize: number;
  publishedAt: string | null;
}

export interface UpdateDownloadProgress {
  fileName: string;
  downloadedBytes: number;
  totalBytes: number;
}

export type HomeSectionId =
  | "hero"
  | "pinned_playlists"
  | "quick_picks"
  | "recently_played"
  | "favorites"
  | "hires_albums"
  | "recent_albums";

export interface HomeSectionConfig {
  id: HomeSectionId;
  visible: boolean;
}

export interface HomeLayoutSettings {
  sections: HomeSectionConfig[];
  pinnedPlaylistIds: number[];
  customHeading: string;
  showHeroStats: boolean;
  compactCards: boolean;
}

export type SpotifyCanvasStyle =
  | "aurora"
  | "visualizer"
  | "spotify-backdrop"
  | "vinyl-pulse"
  | "minimal";

export interface SpotifyCanvasSettings {
  enabled: boolean;
  clientId: string;
  clientSecret: string;
  style: SpotifyCanvasStyle;
  intensity: number;
  showVisualizer: boolean;
  preferSpotifyArt: boolean;
}

export interface SpotifyTrackVisual {
  matched: boolean;
  spotifyTrackId: string | null;
  spotifyUrl: string | null;
  trackName: string | null;
  artistName: string | null;
  albumArtUrl: string | null;
  artistImageUrl: string | null;
  genres: string[];
  popularity: number | null;
  tempo: number | null;
  energy: number | null;
  valence: number | null;
  customCanvasPath: string | null;
  customCanvasType: "video" | "image" | null;
}

export interface AppSettings {
  musicDirs: string[];
  theme: ThemeMode;
  dynamicColors: boolean;
  bitPerfect: boolean;
  pipewireAutoRate: boolean;
  audioDevice: string;
  volume: number;
  replaygainMode: string;
  gapless: boolean;
  eq: EqualizerSettings;
  lrclibFallback: boolean;
  preferWordLyrics: boolean;
  autoSaveLrc: boolean;
  lyricsFontSize: number;
  lyricsCenterAlign: boolean;
  lastfm: LastFmSettings;
  gemini: GeminiLyricsSettings;
  gdrive: GoogleDriveSettings;
  customAppIcon: string | null;
  autoCheckUpdates: boolean;
  homeLayout: HomeLayoutSettings;
  spotifyCanvas: SpotifyCanvasSettings;
}

export interface ListeningLogEntry {
  id: number;
  trackPath: string;
  title: string;
  artist: string;
  album: string;
  albumArtist: string;
  durationMs: number;
  sampleRate: number | null;
  bitDepth: number | null;
  format: string;
  coverPath: string | null;
  audioDevice: string | null;
  bitPerfect: boolean;
  playedAt: number;
}

export type ThemeMode = "dark" | "amoled" | "light";
export type NavTab = "home" | "library" | "nowPlaying" | "audio" | "drive" | "log" | "settings";
export type LibrarySubTab = "tracks" | "albums" | "artists" | "folders" | "playlists";
export type RepeatMode = "off" | "all" | "one";
export type QualityFilter = "all" | "hires" | "lossless" | "lyrics" | "favorites";
export type TrackSortKey = "default" | "title" | "artist" | "album" | "quality" | "duration" | "plays" | "recent";
