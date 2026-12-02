import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AppSettings,
  LastFmAuthToken,
  LastFmStatus,
  ScanProgress,
  ThemeMode,
} from "../types";
import {
  CheckCircle2,
  ExternalLink,
  FolderOpen,
  FolderPlus,
  FolderSync,
  Keyboard,
  LogOut,
  Moon,
  Palette,
  Radio,
  RefreshCw,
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
  onUpdateSettings: (next: AppSettings) => void;
  onRefreshSettings: () => Promise<void>;
  onScanDirs: (dirs: string[]) => void;
}

export function SettingsView({
  settings,
  trackCount,
  scanning,
  scanProgress,
  onUpdateSettings,
  onRefreshSettings,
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

  useEffect(() => {
    setApiKey(settings.lastfm?.apiKey || "");
    setApiSecret(settings.lastfm?.apiSecret || "");
  }, [settings.lastfm?.apiKey, settings.lastfm?.apiSecret]);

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
        text: "Approve ArchiveTune in your browser, then click '2. Complete Sign-In'.",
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
              Automatically upgrades line-synced tracks to syllable/word-by-word karaoke lyrics via Apple Music TTML (BetterLyrics) and KuGou KRC when available.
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
            <div className="setting-title">Online Lyrics Fallback (TTML / KRC / LRCLIB)</div>
            <div className="setting-desc">
              Automatically fetch synced lyrics online when a track has no embedded tags or sidecar <code>.ttml</code> / <code>.lrc</code> file.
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
          ].map(([key, label]) => (
            <div key={key} className="shortcut-item">
              <kbd>{key}</kbd>
              <span>{label}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
