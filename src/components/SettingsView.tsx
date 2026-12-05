import { useEffect, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import {
  AppSettings,
  GDriveStatus,
  LastFmAuthToken,
  LastFmStatus,
  ScanProgress,
  SpotifyCanvasStyle,
  ThemeMode,
  UpdateDownloadProgress,
  UpdateInfo,
} from "../types";
import { formatFileSize } from "../utils";
import {
  ArrowDownToLine,
  CheckCircle2,
  Cloud,
  ExternalLink,
  Eye,
  EyeOff,
  FolderOpen,
  FolderPlus,
  FolderSync,
  ImagePlus,
  Info,
  Keyboard,
  Languages,
  LogOut,
  Moon,
  Palette,
  Radio,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Sun,
  Trash2,
  Type,
} from "lucide-react";

interface Props {
  settings: AppSettings;
  trackCount: number;
  scanning: boolean;
  scanProgress: ScanProgress | null;
  gdriveStatus: GDriveStatus | null;
  syncingDrive: boolean;
  updateInfo: UpdateInfo | null;
  checkingUpdates: boolean;
  installingUpdate: boolean;
  updateProgress: UpdateDownloadProgress | null;
  onCheckForUpdates: () => Promise<void>;
  onInstallUpdate: () => Promise<void>;
  onSyncDriveLog: () => Promise<void>;
  onGoogleSignedIn: (st: GDriveStatus) => Promise<void>;
  onGoogleSignOut: () => Promise<void>;
  onOpenDrive: () => void;
  onUpdateSettings: (next: AppSettings) => void;
  onRefreshSettings: () => Promise<void>;
  onUploadAppIcon: () => Promise<void>;
  onResetAppIcon: () => Promise<void>;
  onScanDirs: (dirs: string[]) => void;
}

export function SettingsView({
  settings,
  trackCount,
  scanning,
  scanProgress,
  gdriveStatus,
  syncingDrive,
  updateInfo,
  checkingUpdates,
  installingUpdate,
  updateProgress,
  onCheckForUpdates,
  onInstallUpdate,
  onSyncDriveLog,
  onGoogleSignedIn,
  onGoogleSignOut,
  onOpenDrive,
  onUpdateSettings,
  onRefreshSettings,
  onUploadAppIcon,
  onResetAppIcon,
  onScanDirs,
}: Props) {
  const [newDir, setNewDir] = useState("");
  const [pickerMsg, setPickerMsg] = useState<string | null>(null);

  // Last.fm state
  const [lfmStatus, setLfmStatus] = useState<LastFmStatus | null>(null);
  const [lfmAuthMode, setLfmAuthMode] = useState<"browser" | "password">("browser");
  const [apiKey, setApiKey] = useState(settings.lastfm?.apiKey || "");
  const [apiSecret, setApiSecret] = useState(settings.lastfm?.apiSecret || "");
  const [lfmUsername, setLfmUsername] = useState("");
  const [lfmPassword, setLfmPassword] = useState("");
  const [pendingToken, setPendingToken] = useState<LastFmAuthToken | null>(null);
  const [lfmBusy, setLfmBusy] = useState(false);
  const [lfmMsg, setLfmMsg] = useState<{ text: string; isError?: boolean } | null>(null);

  // Gemini AI Lyrics state
  const [geminiKeyInput, setGeminiKeyInput] = useState(settings.gemini?.apiKey || "");
  const [showGeminiKey, setShowGeminiKey] = useState(false);
  const [geminiBusy, setGeminiBusy] = useState(false);
  const [geminiMsg, setGeminiMsg] = useState<{ text: string; isError?: boolean } | null>(null);
  const [googleAuthBusy, setGoogleAuthBusy] = useState(false);
  const [googleAuthErr, setGoogleAuthErr] = useState<string | null>(null);

  // Spotify Web API & Audio Canvas state
  const [spotifyClientId, setSpotifyClientId] = useState(settings.spotifyCanvas?.clientId || "");
  const [spotifyClientSecret, setSpotifyClientSecret] = useState(
    settings.spotifyCanvas?.clientSecret || ""
  );
  const [showSpotifySecret, setShowSpotifySecret] = useState(false);
  const [spotifyBusy, setSpotifyBusy] = useState(false);
  const [spotifyMsg, setSpotifyMsg] = useState<{ text: string; isError?: boolean } | null>(null);

  const gdriveConnected = Boolean(gdriveStatus?.connected);
  const gdriveEmail = gdriveStatus?.userEmail ?? null;
  const gdriveName = gdriveStatus?.userName ?? null;

  useEffect(() => {
    setApiKey(settings.lastfm?.apiKey || "");
    setApiSecret(settings.lastfm?.apiSecret || "");
  }, [settings.lastfm?.apiKey, settings.lastfm?.apiSecret]);

  useEffect(() => {
    setGeminiKeyInput(settings.gemini?.apiKey || "");
  }, [settings.gemini?.apiKey]);

  useEffect(() => {
    setSpotifyClientId(settings.spotifyCanvas?.clientId || "");
    setSpotifyClientSecret(settings.spotifyCanvas?.clientSecret || "");
  }, [settings.spotifyCanvas?.clientId, settings.spotifyCanvas?.clientSecret]);

  useEffect(() => {
    invoke<LastFmStatus>("lastfm_get_status")
      .then(setLfmStatus)
      .catch(() => {});
  }, []);

  const addDir = (dir: string) => {
    const trimmed = dir.trim();
    if (!trimmed) return;
    if (settings.musicDirs.includes(trimmed)) return;
    const nextDirs = [...settings.musicDirs, trimmed];
    onUpdateSettings({ ...settings, musicDirs: nextDirs });
    setNewDir("");
    onScanDirs(nextDirs);
  };

  const removeDir = (dir: string) => {
    const nextDirs = settings.musicDirs.filter((d) => d !== dir);
    onUpdateSettings({ ...settings, musicDirs: nextDirs });
    if (nextDirs.length > 0) {
      onScanDirs(nextDirs);
    }
  };

  const handleBrowse = async () => {
    setPickerMsg(null);
    try {
      const picked = await invoke<string | null>("pick_music_folder");
      if (picked) {
        addDir(picked);
      }
    } catch (e) {
      setPickerMsg(String(e));
    }
  };

  const themes: { id: ThemeMode; label: string; desc: string; icon: React.ReactNode }[] = [
    { id: "dark", label: "Dark", desc: "Expressive slate tonal dark", icon: <Moon size={18} /> },
    { id: "amoled", label: "AMOLED Black", desc: "Pure #000000 OLED contrast", icon: <Sparkles size={18} /> },
    { id: "light", label: "Light", desc: "Clean Material You daylight", icon: <Sun size={18} /> },
  ];

  const handleStartBrowserAuth = async () => {
    setLfmBusy(true);
    setLfmMsg(null);
    try {
      const tok = await invoke<LastFmAuthToken>("lastfm_start_browser_auth", {
        apiKey,
        apiSecret,
      });
      setPendingToken(tok);
      setLfmMsg({
        text: "Approve Symphotific in your browser, then click '2. Complete Sign-In'.",
      });
    } catch (e) {
      setLfmMsg({ text: String(e), isError: true });
    } finally {
      setLfmBusy(false);
    }
  };

  const handleCompleteBrowserAuth = async () => {
    if (!pendingToken) return;
    setLfmBusy(true);
    setLfmMsg(null);
    try {
      const st = await invoke<LastFmStatus>("lastfm_complete_browser_auth", {
        apiKey,
        apiSecret,
        token: pendingToken.token,
      });
      setLfmStatus(st);
      setPendingToken(null);
      await onRefreshSettings();
      setLfmMsg({ text: `Connected to Last.fm as ${st.username || "user"}!` });
    } catch (e) {
      setLfmMsg({ text: String(e), isError: true });
    } finally {
      setLfmBusy(false);
    }
  };

  const handlePasswordLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setLfmBusy(true);
    setLfmMsg(null);
    try {
      const st = await invoke<LastFmStatus>("lastfm_login_mobile", {
        apiKey,
        apiSecret,
        username: lfmUsername,
        password: lfmPassword,
      });
      setLfmStatus(st);
      setLfmPassword("");
      await onRefreshSettings();
      setLfmMsg({ text: `Connected to Last.fm as ${st.username || lfmUsername}!` });
    } catch (err) {
      setLfmMsg({ text: String(err), isError: true });
    } finally {
      setLfmBusy(false);
    }
  };

  const handleDisconnectLastFm = async () => {
    setLfmBusy(true);
    setLfmMsg(null);
    try {
      const st = await invoke<LastFmStatus>("lastfm_disconnect");
      setLfmStatus(st);
      setPendingToken(null);
      await onRefreshSettings();
      setLfmMsg({ text: "Disconnected from Last.fm." });
    } catch (e) {
      setLfmMsg({ text: String(e), isError: true });
    } finally {
      setLfmBusy(false);
    }
  };

  const handleFlushPending = async () => {
    setLfmBusy(true);
    setLfmMsg(null);
    try {
      const count = await invoke<number>("lastfm_flush_pending");
      const st = await invoke<LastFmStatus>("lastfm_get_status");
      setLfmStatus(st);
      setLfmMsg({
        text:
          count > 0
            ? `Uploaded ${count} queued offline scrobble${count === 1 ? "" : "s"} to Last.fm.`
            : "No pending scrobbles to upload.",
      });
    } catch (e) {
      setLfmMsg({ text: String(e), isError: true });
    } finally {
      setLfmBusy(false);
    }
  };

  const isLfmConnected = Boolean(lfmStatus?.connected || settings.lastfm?.sessionKey);
  const pendingCount = lfmStatus?.pendingScrobbles ?? 0;

  const geminiCfg = settings.gemini || {
    enabled: true,
    apiKey: "",
    model: "gemini-4-hydrogen",
    targetLanguage: "English",
    showRomanization: true,
    showTranslation: true,
    autoGenerate: true,
  };
  const hasGeminiKey = Boolean(geminiCfg.apiKey?.trim());

  const handleSaveGeminiKey = () => {
    const cleaned = geminiKeyInput.trim();
    onUpdateSettings({
      ...settings,
      gemini: { ...geminiCfg, apiKey: cleaned },
    });
    setGeminiMsg({
      text: cleaned
        ? "Gemini API key saved."
        : "Gemini API key cleared.",
    });
  };

  const handleTestGeminiKey = async () => {
    const keyToTest = geminiKeyInput.trim() || geminiCfg.apiKey.trim();
    if (!keyToTest) {
      setGeminiMsg({ text: "Enter your Gemini API key first.", isError: true });
      return;
    }
    setGeminiBusy(true);
    setGeminiMsg(null);
    if (keyToTest !== geminiCfg.apiKey) {
      onUpdateSettings({
        ...settings,
        gemini: { ...geminiCfg, apiKey: keyToTest },
      });
    }
    try {
      const res = await invoke<string>("gemini_test_connection", {
        apiKey: keyToTest,
        model: geminiCfg.model || "gemini-4-hydrogen",
      });
      setGeminiMsg({ text: res });
    } catch (e) {
      setGeminiMsg({ text: String(e), isError: true });
    } finally {
      setGeminiBusy(false);
    }
  };

  const spotifyCfg = settings.spotifyCanvas || {
    enabled: true,
    clientId: "",
    clientSecret: "",
    style: "aurora" as SpotifyCanvasStyle,
    intensity: 0.75,
    showVisualizer: true,
    preferSpotifyArt: true,
  };
  const hasSpotifyKeys = Boolean(
    spotifyCfg.clientId?.trim() && spotifyCfg.clientSecret?.trim()
  );

  const handleSaveAndTestSpotify = async () => {
    const cid = spotifyClientId.trim();
    const csec = spotifyClientSecret.trim();
    onUpdateSettings({
      ...settings,
      spotifyCanvas: { ...spotifyCfg, clientId: cid, clientSecret: csec },
    });
    if (!cid || !csec) {
      setSpotifyMsg({
        text: "Spotify API credentials cleared. Audio Canvas still works with local visuals & custom video/GIF loops.",
      });
      return;
    }
    setSpotifyBusy(true);
    setSpotifyMsg(null);
    try {
      const msg = await invoke<string>("spotify_test_connection", {
        clientId: cid,
        clientSecret: csec,
      });
      setSpotifyMsg({ text: msg });
    } catch (e) {
      setSpotifyMsg({ text: String(e), isError: true });
    } finally {
      setSpotifyBusy(false);
    }
  };

  return (
    <div className="settings-hub">
      <div className="top-bar">
        <div>
          <div className="page-title">Settings</div>
          <div className="track-sub">Library folders, Material 3 Expressive appearance &amp; lyrics</div>
        </div>
      </div>

      {/* Music Library Folders */}
      <div className="card">
        <div className="card-heading" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <FolderOpen size={18} color="var(--accent)" />
            <span>Local Music Folders ({trackCount} tracks indexed)</span>
          </div>
          <button
            className="pill-btn primary sm"
            disabled={scanning}
            onClick={() => onScanDirs(settings.musicDirs)}
          >
            <FolderSync size={14} className={scanning ? "spin" : ""} />
            {scanning ? "Scanning..." : "Rescan All"}
          </button>
        </div>

        {scanning && scanProgress && (
          <div className="scan-banner" style={{ marginTop: 12 }}>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, fontWeight: 600 }}>
              <span>
                Probing audio files ({scanProgress.processed} / {scanProgress.total})
              </span>
              <span>{scanProgress.addedOrUpdated} updated</span>
            </div>
            <div className="scan-progress-track">
              <div
                className="scan-progress-fill"
                style={{
                  width: `${
                    scanProgress.total > 0
                      ? Math.min(100, (scanProgress.processed / scanProgress.total) * 100)
                      : 15
                  }%`,
                }}
              />
            </div>
          </div>
        )}

        <div className="folder-list">
          {settings.musicDirs.map((dir) => (
            <div key={dir} className="folder-row">
              <code style={{ flex: 1, fontSize: 13 }}>{dir}</code>
              {settings.musicDirs.length > 1 && (
                <button
                  className="icon-btn xs"
                  title="Remove folder"
                  onClick={() => removeDir(dir)}
                >
                  <Trash2 size={14} />
                </button>
              )}
            </div>
          ))}
        </div>

        <div style={{ display: "flex", gap: 10, marginTop: 12, flexWrap: "wrap" }}>
          <div className="search-box" style={{ flex: 1, minWidth: 220 }}>
            <input
              placeholder="/path/to/your/FLAC/folder"
              value={newDir}
              onChange={(e) => setNewDir(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") addDir(newDir);
              }}
            />
          </div>
          <button className="pill-btn" onClick={() => addDir(newDir)} disabled={!newDir.trim()}>
            <FolderPlus size={15} />
            Add Path
          </button>
          <button className="pill-btn" onClick={handleBrowse}>
            <FolderOpen size={15} />
            Browse...
          </button>
        </div>

        {pickerMsg && (
          <div className="track-sub" style={{ marginTop: 8, color: "#fbbf24" }}>
            {pickerMsg}
          </div>
        )}
      </div>

      {/* Appearance & Material You */}
      <div className="card">
        <div className="card-heading">
          <Palette size={18} color="var(--accent)" />
          <span>Appearance &amp; Material 3 Expressive</span>
        </div>

        <div className="theme-cards-grid">
          {themes.map((t) => (
            <button
              key={t.id}
              className={`theme-choice-card ${settings.theme === t.id ? "selected" : ""}`}
              onClick={() => onUpdateSettings({ ...settings, theme: t.id })}
            >
              <div className="theme-choice-icon">{t.icon}</div>
              <div style={{ fontWeight: 700, fontSize: 14 }}>{t.label}</div>
              <div className="track-sub">{t.desc}</div>
            </button>
          ))}
        </div>

        <div className="divider" style={{ margin: "16px 0" }} />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Dynamic Artwork Palette (Material You)</div>
            <div className="setting-desc">
              Adapts accent colors, containers, and ambient highlights dynamically from the currently playing album cover.
            </div>
          </div>
          <button
            className={`m3-switch ${settings.dynamicColors ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ ...settings, dynamicColors: !settings.dynamicColors })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" style={{ margin: "16px 0" }} />

        <div className="setting-row">
          <div style={{ display: "flex", alignItems: "center", gap: 14, flex: 1 }}>
            <div
              style={{
                width: 52,
                height: 52,
                borderRadius: 14,
                overflow: "hidden",
                flexShrink: 0,
                background: "var(--accent-container, rgba(124,134,255,0.16))",
                display: "grid",
                placeItems: "center",
                color: "var(--accent)",
                border: "1px solid var(--border)",
              }}
            >
              <img
                src={settings.customAppIcon ? convertFileSrc(settings.customAppIcon) : "/app-icon.png"}
                alt="Custom App Icon"
                style={{ width: "100%", height: "100%", objectFit: "cover" }}
              />
            </div>
            <div>
              <div className="setting-title">Custom App Icon</div>
              <div className="setting-desc">
                Upload your own PNG/JPG/WebP image to replace the window, sidebar badge, and desktop launcher icon.
              </div>
            </div>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <button className="pill-btn sm primary" onClick={() => onUploadAppIcon()}>
              <ImagePlus size={14} />
              Upload App Icon
            </button>
            {settings.customAppIcon && (
              <button className="pill-btn sm" onClick={() => onResetAppIcon()}>
                <RotateCcw size={14} />
                Reset
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Synced Lyrics Preferences */}
      <div className="card">
        <div className="card-heading">
          <Type size={18} color="var(--accent)" />
          <span>Synced Lyrics</span>
        </div>

        <div className="setting-row" style={{ marginTop: 12 }}>
          <div style={{ flex: 1 }}>
            <div className="setting-title">Prefer Word-by-Word Synced Lyrics</div>
            <div className="setting-desc">
              Automatically upgrades line-synced tracks to syllable/word-by-word karaoke lyrics via <code>lrc.red</code> (primary), Apple Music TTML (BetterLyrics), and KuGou KRC when available.
            </div>
          </div>
          <button
            className={`m3-switch ${settings.preferWordLyrics ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                preferWordLyrics: !settings.preferWordLyrics,
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Online Lyrics Providers (lrc.red / TTML / KRC / LRCLIB)</div>
            <div className="setting-desc">
              Automatically fetch synced lyrics online from <strong>lrc.red</strong> (primary) and fallback providers when a track has no embedded tags or sidecar <code>.ttml</code> / <code>.lrc</code> file.
            </div>
          </div>
          <button
            className={`m3-switch ${settings.lrclibFallback ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ ...settings, lrclibFallback: !settings.lrclibFallback })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Save Fetched Lyrics as Sidecar .lrc</div>
            <div className="setting-desc">
              Writes fetched LRCLIB lyrics next to your audio file as <code>track.lrc</code> for 100% offline reuse.
            </div>
          </div>
          <button
            className={`m3-switch ${settings.autoSaveLrc ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ ...settings, autoSaveLrc: !settings.autoSaveLrc })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Lyrics Font Size ({settings.lyricsFontSize}px)</div>
            <div className="setting-desc">Adjust readability for waterfall synced lyrics.</div>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10, width: 200 }}>
            <input
              type="range"
              className="m3-slider"
              min={18}
              max={34}
              value={settings.lyricsFontSize}
              onChange={(e) =>
                onUpdateSettings({ ...settings, lyricsFontSize: Number(e.target.value) })
              }
            />
          </div>
        </div>
      </div>

      {/* AI Lyrics Romanization & Translation (Gemini) */}
      <div className="card">
        <div className="card-heading" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Languages size={18} color="var(--accent)" />
            <span>AI Lyrics Translation &amp; Romanization (Gemini)</span>
            <span className={`badge ${hasGeminiKey ? "lossless" : ""}`}>
              {hasGeminiKey ? "Configured" : "API Key Needed"}
            </span>
          </div>
        </div>

        <div className="setting-row" style={{ marginTop: 12 }}>
          <div style={{ flex: 1 }}>
            <div className="setting-title">Enable AI Romanization &amp; Translation</div>
            <div className="setting-desc">
              Generates small phonetic reading (Romaji / Pinyin / Revised Romanization) and natural translation below each synced lyric line using your Gemini API key. Cached locally in <code>~/.cache/archivetune/lyrics_ai/</code>.
            </div>
          </div>
          <button
            className={`m3-switch ${geminiCfg.enabled ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                gemini: { ...geminiCfg, enabled: !geminiCfg.enabled },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div style={{ display: "flex", flexDirection: "column", gap: 10, marginTop: 8 }}>
          <div className="track-sub" style={{ whiteSpace: "normal" }}>
            Get a Gemini API key from Google AI Studio and paste it below.
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <input
              className="lastfm-input"
              style={{ flex: 1, minWidth: 240 }}
              type={showGeminiKey ? "text" : "password"}
              placeholder="Gemini API Key (AIza...)"
              value={geminiKeyInput}
              onChange={(e) => setGeminiKeyInput(e.target.value)}
            />
            <button
              type="button"
              className="icon-btn"
              title={showGeminiKey ? "Hide API key" : "Show API key"}
              onClick={() => setShowGeminiKey((v) => !v)}
            >
              {showGeminiKey ? <EyeOff size={16} /> : <Eye size={16} />}
            </button>
            <button
              type="button"
              className="pill-btn primary"
              onClick={handleSaveGeminiKey}
            >
              Save Key
            </button>
            <button
              type="button"
              className="pill-btn"
              disabled={geminiBusy || !(geminiKeyInput.trim() || hasGeminiKey)}
              onClick={handleTestGeminiKey}
            >
              {geminiBusy ? "Testing..." : "Test Key"}
            </button>
          </div>
        </div>

        <div className="divider" style={{ marginTop: 14 }} />

        <div className="lastfm-form-grid" style={{ marginTop: 10 }}>
          <label style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <span className="setting-title" style={{ fontSize: 13 }}>Gemini Model</span>
            <select
              className="lastfm-input"
              value={geminiCfg.model}
              onChange={(e) =>
                onUpdateSettings({
                  ...settings,
                  gemini: { ...geminiCfg, model: e.target.value },
                })
              }
            >
              <option value="gemini-3.5-flash-lite">gemini-3.5-flash-lite (Lowest Demand / Fastest)</option>
              <option value="gemini-3.1-flash-lite">gemini-3.1-flash-lite (Ultra-Fast Lite)</option>
              <option value="gemma-4-26b-a4b-it">gemma-4-26b-a4b-it (Gemma 4 MoE — Low Demand)</option>
              <option value="gemma-4-31b-it">gemma-4-31b-it (Gemma 4 Dense 31B — Low Demand)</option>
              <option value="gemini-3.6-flash">gemini-3.6-flash (Stable Flash 3.6)</option>
              <option value="gemini-3.7-flash">gemini-3.7-flash (Stable Flash 3.7)</option>
              <option value="gemini-3.8-flash">gemini-3.8-flash (Flash 3.8)</option>
              <option value="gemini-4-hydrogen">gemini-4-hydrogen (Gemini 4 Balanced)</option>
              <option value="gemini-4-argon">gemini-4-argon (Gemini 4 Argon)</option>
              <option value="gemini-4-neon">gemini-4-neon (Gemini 4 Highest Quality)</option>
            </select>
          </label>

          <label style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <span className="setting-title" style={{ fontSize: 13 }}>Translation Language</span>
            <select
              className="lastfm-input"
              value={geminiCfg.targetLanguage}
              onChange={(e) =>
                onUpdateSettings({
                  ...settings,
                  gemini: { ...geminiCfg, targetLanguage: e.target.value },
                })
              }
            >
              {[
                "English",
                "Thai",
                "Japanese",
                "Korean",
                "Chinese (Simplified)",
                "Chinese (Traditional)",
                "Spanish",
                "French",
                "German",
                "Vietnamese",
                "Indonesian",
                "Russian",
                "Portuguese",
              ].map((lang) => (
                <option key={lang} value={lang}>
                  {lang}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div className="divider" style={{ marginTop: 14 }} />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Show Romanization Under Lyrics</div>
            <div className="setting-desc">
              Displays small phonetic transcription under non-Latin lyrics (Japanese, Korean, Chinese, Thai, etc.).
            </div>
          </div>
          <button
            className={`m3-switch ${geminiCfg.showRomanization ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                gemini: { ...geminiCfg, showRomanization: !geminiCfg.showRomanization },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Show Translation Under Lyrics</div>
            <div className="setting-desc">
              Displays concise translation under lyrics in your chosen target language.
            </div>
          </div>
          <button
            className={`m3-switch ${geminiCfg.showTranslation ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                gemini: { ...geminiCfg, showTranslation: !geminiCfg.showTranslation },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Auto-Generate When Lyrics Load</div>
            <div className="setting-desc">
              Automatically annotates synced lyrics once per song using your saved Gemini API key (or trigger manually from the Lyrics header).
            </div>
          </div>
          <button
            className={`m3-switch ${geminiCfg.autoGenerate ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                gemini: { ...geminiCfg, autoGenerate: !geminiCfg.autoGenerate },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        {geminiMsg && (
          <div className={`lastfm-status-msg ${geminiMsg.isError ? "error" : ""}`}>
            {geminiMsg.text}
          </div>
        )}
      </div>

      {/* Spotify API & Audio Canvas */}
      <div className="card">
        <div className="card-heading" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Sparkles size={18} color="var(--accent)" />
            <span>Spotify API &amp; Audio Canvas</span>
            <span className={`badge ${hasSpotifyKeys ? "lossless" : ""}`}>
              {hasSpotifyKeys ? "Spotify Linked" : "Visual Engine Only"}
            </span>
          </div>
        </div>

        <div className="setting-row" style={{ marginTop: 12 }}>
          <div style={{ flex: 1 }}>
            <div className="setting-title">Enable Audio Canvas</div>
            <div className="setting-desc">
              Renders animated Audio Canvas motion &amp; beat-reactive visuals in Now Playing. With your official Spotify API Client ID &amp; Secret, Symphotific fetches track matching, high-res artist backdrops, and tempo/energy metadata (you can also attach any custom <code>.mp4</code>/<code>.webm</code>/<code>.gif</code> Canvas loop directly on Now Playing).
            </div>
          </div>
          <button
            className={`m3-switch ${spotifyCfg.enabled ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                spotifyCanvas: { ...spotifyCfg, enabled: !spotifyCfg.enabled },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div style={{ display: "flex", flexDirection: "column", gap: 10, marginTop: 8 }}>
          <div className="track-sub" style={{ whiteSpace: "normal" }}>
            Spotify Web API Client Credentials (never sent to third parties; token stays in memory).
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <input
              className="lastfm-input"
              style={{ flex: 1, minWidth: 200 }}
              placeholder="Spotify Client ID"
              value={spotifyClientId}
              onChange={(e) => setSpotifyClientId(e.target.value)}
            />
            <input
              className="lastfm-input"
              style={{ flex: 1, minWidth: 200 }}
              type={showSpotifySecret ? "text" : "password"}
              placeholder="Spotify Client Secret"
              value={spotifyClientSecret}
              onChange={(e) => setSpotifyClientSecret(e.target.value)}
            />
            <button
              type="button"
              className="icon-btn"
              title={showSpotifySecret ? "Hide secret" : "Show secret"}
              onClick={() => setShowSpotifySecret((v) => !v)}
            >
              {showSpotifySecret ? <EyeOff size={16} /> : <Eye size={16} />}
            </button>
            <button
              type="button"
              className="pill-btn primary"
              disabled={spotifyBusy}
              onClick={handleSaveAndTestSpotify}
            >
              {spotifyBusy ? "Testing..." : "Save & Test Spotify API"}
            </button>
          </div>
        </div>

        <div className="divider" style={{ marginTop: 14 }} />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Default Canvas Visual Style</div>
            <div className="setting-desc">Choose the animated canvas look on Now Playing.</div>
          </div>
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            {(
              [
                ["aurora", "Aurora"],
                ["visualizer", "Visualizer"],
                ["spotify-backdrop", "Spotify Backdrop"],
                ["vinyl-pulse", "Vinyl Pulse"],
                ["minimal", "Minimal"],
              ] as [SpotifyCanvasStyle, string][]
            ).map(([id, label]) => (
              <button
                key={id}
                className={`pill-btn sm ${spotifyCfg.style === id ? "primary" : ""}`}
                onClick={() =>
                  onUpdateSettings({
                    ...settings,
                    spotifyCanvas: { ...spotifyCfg, style: id },
                  })
                }
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Prefer Spotify Artist Backdrop Artwork</div>
            <div className="setting-desc">
              Uses official Spotify artist/album artwork for Canvas motion when matched.
            </div>
          </div>
          <button
            className={`m3-switch ${spotifyCfg.preferSpotifyArt ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                spotifyCanvas: { ...spotifyCfg, preferSpotifyArt: !spotifyCfg.preferSpotifyArt },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">Show Canvas Visualizer Ribbon</div>
            <div className="setting-desc">Displays smooth reactive bars synced with tempo &amp; energy.</div>
          </div>
          <button
            className={`m3-switch ${spotifyCfg.showVisualizer ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                spotifyCanvas: { ...spotifyCfg, showVisualizer: !spotifyCfg.showVisualizer },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">
              Canvas Motion Intensity ({Math.round((spotifyCfg.intensity ?? 0.75) * 100)}%)
            </div>
            <div className="setting-desc">Adjust glow opacity and visualizer height.</div>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10, width: 200 }}>
            <input
              type="range"
              className="m3-slider"
              min={20}
              max={100}
              step={5}
              value={Math.round((spotifyCfg.intensity ?? 0.75) * 100)}
              onChange={(e) =>
                onUpdateSettings({
                  ...settings,
                  spotifyCanvas: {
                    ...spotifyCfg,
                    intensity: Number(e.target.value) / 100,
                  },
                })
              }
            />
          </div>
        </div>

        {spotifyMsg && (
          <div className={`lastfm-status-msg ${spotifyMsg.isError ? "error" : ""}`}>
            {spotifyMsg.text}
          </div>
        )}
      </div>

      {/* Google Account & Cross-Device Log Sync */}
      <div className="card">
        <div className="card-heading" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Cloud size={18} color="var(--accent)" />
            <span>Google Account &amp; Cross-Device Log Sync</span>
            <span className={`badge ${gdriveConnected ? "lossless" : ""}`}>
              {gdriveConnected
                ? gdriveName
                  ? `${gdriveName} (${gdriveEmail || "Signed In"})`
                  : gdriveEmail || "Signed In"
                : "Signed Out"}
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            {gdriveConnected ? (
              <>
                <button
                  className="pill-btn sm primary"
                  disabled={syncingDrive}
                  onClick={() => onSyncDriveLog()}
                >
                  <RefreshCw size={14} className={syncingDrive ? "spin" : ""} />
                  {syncingDrive ? "Syncing..." : "Sync Now"}
                </button>
                <button className="pill-btn sm" onClick={onOpenDrive}>
                  Open Drive
                </button>
                <button className="pill-btn sm" onClick={() => onGoogleSignOut()}>
                  <LogOut size={14} />
                  Sign Out
                </button>
              </>
            ) : gdriveStatus?.hasOauthClient ? (
              <>
                <button
                  className="pill-btn sm primary"
                  disabled={googleAuthBusy}
                  onClick={async () => {
                    setGoogleAuthBusy(true);
                    setGoogleAuthErr(null);
                    try {
                      const next = await invoke<GDriveStatus>("gdrive_connect", {
                        clientId: settings.gdrive?.clientId || "",
                        clientSecret: settings.gdrive?.clientSecret || "",
                      });
                      await onGoogleSignedIn(next);
                    } catch (e) {
                      setGoogleAuthErr(String(e));
                    } finally {
                      setGoogleAuthBusy(false);
                    }
                  }}
                >
                  <CheckCircle2 size={14} />
                  {googleAuthBusy ? "Signing In..." : "Sign in with Google"}
                </button>
                <button className="pill-btn sm" onClick={onOpenDrive}>
                  Drive Setup
                </button>
              </>
            ) : (
              <button className="pill-btn sm primary" onClick={onOpenDrive}>
                Sign in with Google
              </button>
            )}
          </div>
        </div>

        <div className="setting-row" style={{ marginTop: 12 }}>
          <div style={{ flex: 1 }}>
            <div className="setting-title">Automatic Cloud Profile &amp; Listening Log Sync</div>
            <div className="setting-desc">
              Automatically syncs your API keys &amp; IDs (Gemini, Spotify, Last.fm), settings, Home screen layout, playlists &amp; custom covers, custom app icon (<code>symphotific-profile-sync.json</code>), and listening history (<code>symphotific-listening-log-sync.json</code>) to <code>Symphotific Backups/</code> in Google Drive so signing in on a new device restores everything.
            </div>
          </div>
          <button
            className={`m3-switch ${settings.gdrive?.autoBackupLog ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                gdrive: {
                  ...settings.gdrive,
                  autoBackupLog: !(settings.gdrive?.autoBackupLog ?? true),
                },
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        {gdriveConnected && gdriveStatus?.lastBackupAt && (
          <>
            <div className="divider" />
            <div className="setting-row">
              <div style={{ flex: 1 }}>
                <div className="setting-title">Last Synced</div>
                <div className="setting-desc">
                  {new Date(gdriveStatus.lastBackupAt * 1000).toLocaleString()} •{" "}
                  {gdriveStatus.lastBackupCount ?? 0} total plays synced across devices
                </div>
              </div>
            </div>
          </>
        )}

        {googleAuthErr && (
          <div className="lastfm-status-msg error" style={{ marginTop: 10 }}>
            {googleAuthErr}
          </div>
        )}

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">
              Max Google Drive Audio Cache ({Math.round((settings.gdrive?.maxCacheMb ?? 2048) / 1024 * 10) / 10} GB)
            </div>
            <div className="setting-desc">
              Streamed FLAC/hi-res files are cached locally in <code>~/.cache/archivetune/gdrive_audio/</code> so DAC sample-rate switching and seeking remain bit-perfect.
            </div>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10, width: 200 }}>
            <input
              type="range"
              className="m3-slider"
              min={512}
              max={8192}
              step={256}
              value={settings.gdrive?.maxCacheMb ?? 2048}
              onChange={(e) =>
                onUpdateSettings({
                  ...settings,
                  gdrive: {
                    ...settings.gdrive,
                    maxCacheMb: Number(e.target.value),
                  },
                })
              }
            />
          </div>
        </div>

        <div className="divider" />

        <div className="setting-row">
          <div style={{ flex: 1 }}>
            <div className="setting-title">
              Preload Next Google Drive Tracks (
              {(settings.gdrive?.preloadCount ?? 1) === 0
                ? "Off"
                : `${settings.gdrive?.preloadCount ?? 1} track${(settings.gdrive?.preloadCount ?? 1) === 1 ? "" : "s"}`}
              )
            </div>
            <div className="setting-desc">
              Automatically pre-downloads upcoming Google Drive queue tracks in the background for instant, gapless transitions (synced across devices).
            </div>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10, width: 200 }}>
            <input
              type="range"
              className="m3-slider"
              min={0}
              max={10}
              step={1}
              value={settings.gdrive?.preloadCount ?? 1}
              onChange={(e) =>
                onUpdateSettings({
                  ...settings,
                  gdrive: {
                    ...settings.gdrive,
                    preloadCount: Number(e.target.value),
                  },
                })
              }
            />
          </div>
        </div>
      </div>

      {/* Last.fm Scrobbling */}
      <div className="card">
        <div className="card-heading" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Radio size={18} color="var(--accent)" />
            <span>Last.fm Scrobbling</span>
            <span className={`badge ${isLfmConnected ? "lossless" : ""}`}>
              {isLfmConnected
                ? `Connected as ${lfmStatus?.username || settings.lastfm?.username || "Last.fm User"}`
                : "Disconnected"}
            </span>
          </div>

          {pendingCount > 0 && (
            <button
              className="pill-btn sm"
              disabled={lfmBusy || !isLfmConnected}
              onClick={handleFlushPending}
            >
              <RefreshCw size={13} className={lfmBusy ? "spin" : ""} />
              Flush {pendingCount} Pending
            </button>
          )}
        </div>

        {!isLfmConnected ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 12, marginTop: 14 }}>
            <div className="track-sub" style={{ whiteSpace: "normal", lineHeight: 1.45 }}>
              Create a free API account at <code>last.fm/api/account/create</code> and paste your API Key &amp; Shared Secret below.
            </div>

            <div className="lastfm-form-grid">
              <input
                className="lastfm-input"
                placeholder="Last.fm API Key"
                value={apiKey}
                onChange={(e) => setApiKey(e.target.value)}
              />
              <input
                className="lastfm-input"
                type="password"
                placeholder="Last.fm API Secret"
                value={apiSecret}
                onChange={(e) => setApiSecret(e.target.value)}
              />
            </div>

            <div className="segmented-tabs" style={{ alignSelf: "flex-start" }}>
              <button
                type="button"
                className={`seg-btn ${lfmAuthMode === "browser" ? "active" : ""}`}
                onClick={() => setLfmAuthMode("browser")}
              >
                Browser OAuth
              </button>
              <button
                type="button"
                className={`seg-btn ${lfmAuthMode === "password" ? "active" : ""}`}
                onClick={() => setLfmAuthMode("password")}
              >
                Username &amp; Password
              </button>
            </div>

            {lfmAuthMode === "browser" ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className="pill-btn primary"
                    disabled={lfmBusy || !apiKey.trim() || !apiSecret.trim()}
                    onClick={handleStartBrowserAuth}
                  >
                    <ExternalLink size={14} />
                    1. Open Last.fm Auth
                  </button>
                  <button
                    type="button"
                    className="pill-btn"
                    disabled={lfmBusy || !pendingToken}
                    onClick={handleCompleteBrowserAuth}
                  >
                    <CheckCircle2 size={14} />
                    2. Complete Sign-In
                  </button>
                </div>

                {pendingToken && (
                  <div className="path-box">
                    <span className="track-sub">Auth URL:</span>
                    <code>{pendingToken.authUrl}</code>
                  </div>
                )}
              </div>
            ) : (
              <form
                onSubmit={handlePasswordLogin}
                style={{ display: "flex", flexDirection: "column", gap: 10 }}
              >
                <div className="lastfm-form-grid">
                  <input
                    className="lastfm-input"
                    placeholder="Last.fm Username"
                    value={lfmUsername}
                    onChange={(e) => setLfmUsername(e.target.value)}
                  />
                  <input
                    className="lastfm-input"
                    type="password"
                    placeholder="Last.fm Password (never stored)"
                    value={lfmPassword}
                    onChange={(e) => setLfmPassword(e.target.value)}
                  />
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                  <button
                    type="submit"
                    className="pill-btn primary"
                    disabled={
                      lfmBusy ||
                      !apiKey.trim() ||
                      !apiSecret.trim() ||
                      !lfmUsername.trim() ||
                      !lfmPassword
                    }
                  >
                    Sign In
                  </button>
                  <span className="track-sub">Only the session token is saved; your password is never stored.</span>
                </div>
              </form>
            )}
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", marginTop: 14 }}>
            <div className="lastfm-account-bar">
              <div>
                <div style={{ fontWeight: 700, fontSize: 14 }}>
                  Signed in as {lfmStatus?.username || settings.lastfm?.username}
                </div>
                <div className="track-sub">
                  Offline scrobble queue: {pendingCount} pending
                </div>
              </div>
              <button
                className="pill-btn sm"
                disabled={lfmBusy}
                onClick={handleDisconnectLastFm}
              >
                <LogOut size={14} />
                Disconnect
              </button>
            </div>

            <div className="divider" />

            <div className="setting-row">
              <div style={{ flex: 1 }}>
                <div className="setting-title">Enable Scrobbling</div>
                <div className="setting-desc">
                  Scrobbles tracks longer than 30 seconds once played past your threshold (queued offline if unreachable).
                </div>
              </div>
              <button
                className={`m3-switch ${settings.lastfm.enabled ? "on" : ""}`}
                onClick={() =>
                  onUpdateSettings({
                    ...settings,
                    lastfm: { ...settings.lastfm, enabled: !settings.lastfm.enabled },
                  })
                }
              >
                <span className="m3-switch-thumb" />
              </button>
            </div>

            <div className="divider" />

            <div className="setting-row">
              <div style={{ flex: 1 }}>
                <div className="setting-title">Send Now Playing</div>
                <div className="setting-desc">
                  Updates your live &quot;Scrobbling now&quot; status on Last.fm when a track starts.
                </div>
              </div>
              <button
                className={`m3-switch ${settings.lastfm.sendNowPlaying ? "on" : ""}`}
                onClick={() =>
                  onUpdateSettings({
                    ...settings,
                    lastfm: {
                      ...settings.lastfm,
                      sendNowPlaying: !settings.lastfm.sendNowPlaying,
                    },
                  })
                }
              >
                <span className="m3-switch-thumb" />
              </button>
            </div>

            <div className="divider" />

            <div className="setting-row">
              <div style={{ flex: 1 }}>
                <div className="setting-title">Sync Favorites → Last.fm Love</div>
                <div className="setting-desc">
                  Automatically loves or unloves tracks on Last.fm when you toggle Favorite.
                </div>
              </div>
              <button
                className={`m3-switch ${settings.lastfm.syncLove ? "on" : ""}`}
                onClick={() =>
                  onUpdateSettings({
                    ...settings,
                    lastfm: { ...settings.lastfm, syncLove: !settings.lastfm.syncLove },
                  })
                }
              >
                <span className="m3-switch-thumb" />
              </button>
            </div>

            <div className="divider" />

            <div className="setting-row">
              <div style={{ flex: 1 }}>
                <div className="setting-title">
                  Scrobble Threshold ({settings.lastfm.scrobblePercent}%)
                </div>
                <div className="setting-desc">
                  Percentage of track duration (capped at 4 minutes per Last.fm rules) before scrobbling.
                </div>
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 10, width: 200 }}>
                <input
                  type="range"
                  className="m3-slider"
                  min={30}
                  max={95}
                  step={5}
                  value={settings.lastfm.scrobblePercent}
                  onChange={(e) =>
                    onUpdateSettings({
                      ...settings,
                      lastfm: {
                        ...settings.lastfm,
                        scrobblePercent: Number(e.target.value),
                      },
                    })
                  }
                />
              </div>
            </div>
          </div>
        )}

        {lfmMsg && (
          <div className={`lastfm-status-msg ${lfmMsg.isError ? "error" : ""}`}>
            {lfmMsg.text}
          </div>
        )}
      </div>

      {/* Keyboard Shortcuts */}
      <div className="card">
        <div className="card-heading">
          <Keyboard size={18} color="var(--accent)" />
          <span>Keyboard Shortcuts</span>
        </div>
        <div className="shortcuts-grid">
          {[
            ["Space", "Play / Pause"],
            ["← / →", "Seek -5s / +5s"],
            ["N / P", "Next / Previous track"],
            ["↑ / ↓", "Volume up / down (non bit-perfect)"],
            ["M", "Mute / Unmute"],
            ["F", "Favorite current track"],
            ["Q", "Toggle Up Next Queue"],
            ["L", "Open Now Playing & Lyrics"],
            ["D", "Open Google Drive & Sync"],
            ["H", "Open Listening Log"],
          ].map(([key, label]) => (
            <div key={key} className="shortcut-item">
              <kbd>{key}</kbd>
              <span>{label}</span>
            </div>
          ))}
        </div>
      </div>

      {/* Updates & About Symphotific */}
      <div className="card">
        <div className="card-heading" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Info size={18} color="var(--accent)" />
            <span>About &amp; Updates — Symphotific</span>
            <span className="badge accent">v0.4.2</span>
            {updateInfo && (
              <span className={`badge ${updateInfo.updateAvailable ? "hires" : "lossless"}`}>
                {updateInfo.updateAvailable
                  ? `Update available: v${updateInfo.latestVersion}`
                  : "Up to date"}
              </span>
            )}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <button
              className="pill-btn sm"
              disabled={checkingUpdates || installingUpdate}
              onClick={() => onCheckForUpdates()}
            >
              <RefreshCw size={13} className={checkingUpdates ? "spin" : ""} />
              {checkingUpdates ? "Checking..." : "Check for Updates"}
            </button>
            {updateInfo?.updateAvailable && (
              <button
                className="pill-btn sm primary"
                disabled={installingUpdate}
                onClick={() => onInstallUpdate()}
              >
                <ArrowDownToLine size={13} />
                {installingUpdate ? "Updating..." : `Update to v${updateInfo.latestVersion}`}
              </button>
            )}
            <a
              href="https://github.com/fewergvg/Symphotific"
              target="_blank"
              rel="noreferrer"
              className="pill-btn sm"
              style={{ textDecoration: "none" }}
            >
              <ExternalLink size={13} />
              GitHub
            </a>
          </div>
        </div>

        <div className="setting-row" style={{ marginTop: 12 }}>
          <div style={{ flex: 1 }}>
            <div className="setting-title">Automatically Check for Updates on Startup</div>
            <div className="setting-desc">
              Checks GitHub Releases (<code>fewergvg/Symphotific</code>) for new Arch Linux versions when launching.
            </div>
          </div>
          <button
            className={`m3-switch ${settings.autoCheckUpdates ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                ...settings,
                autoCheckUpdates: !(settings.autoCheckUpdates ?? true),
              })
            }
          >
            <span className="m3-switch-thumb" />
          </button>
        </div>

        {updateInfo?.updateAvailable && (
          <>
            <div className="divider" />
            <div style={{ marginTop: 10, display: "flex", flexDirection: "column", gap: 6 }}>
              <div className="setting-title" style={{ fontSize: 13.5 }}>
                {updateInfo.releaseName}
              </div>
              {updateInfo.releaseNotes && (
                <div className="track-sub" style={{ whiteSpace: "pre-line", lineHeight: 1.45 }}>
                  {updateInfo.releaseNotes.slice(0, 320)}
                  {updateInfo.releaseNotes.length > 320 ? "..." : ""}
                </div>
              )}
              {updateProgress && (
                <div style={{ marginTop: 6 }}>
                  <div className="track-sub" style={{ marginBottom: 4 }}>
                    Downloading {updateProgress.fileName}:{" "}
                    {formatFileSize(updateProgress.downloadedBytes)}
                    {updateProgress.totalBytes > 0
                      ? ` / ${formatFileSize(updateProgress.totalBytes)}`
                      : ""}
                  </div>
                  <div className="scan-progress-track">
                    <div
                      className="scan-progress-fill"
                      style={{
                        width: `${
                          updateProgress.totalBytes > 0
                            ? Math.min(
                                100,
                                (updateProgress.downloadedBytes / updateProgress.totalBytes) * 100
                              )
                            : 40
                        }%`,
                      }}
                    />
                  </div>
                </div>
              )}
            </div>
          </>
        )}

        <div className="divider" style={{ margin: "12px 0" }} />

        <div className="setting-row">
          <div style={{ display: "flex", alignItems: "center", gap: 12, flex: 1 }}>
            <div
              style={{
                width: 40,
                height: 40,
                borderRadius: 12,
                overflow: "hidden",
                background: "var(--accent-container, rgba(124,134,255,0.16))",
                display: "grid",
                placeItems: "center",
                color: "var(--accent)",
              }}
            >
              <img
                src={settings.customAppIcon ? convertFileSrc(settings.customAppIcon) : "/app-icon.png"}
                alt="Symphotific"
                style={{ width: "100%", height: "100%", objectFit: "cover" }}
              />
            </div>
            <div>
              <div className="setting-title">Developer: fewergvg</div>
              <div className="setting-desc">
                Symphotific — Bit-perfect Hi-Res local &amp; cloud music player with word-synced lyrics, Gemini AI annotations, and cross-device Google sync.
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
