import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AppSettings,
  AudioDevice,
  EqualizerSettings,
  GDriveDownloadProgress,
  GDriveItem,
  GDriveProfileSyncResult,
  GDriveRestoreResult,
  GDriveStatus,
  GDriveSyncResult,
  HomeLayoutSettings,
  LibrarySubTab,
  ListeningLogEntry,
  LyricsPayload,
  NavTab,
  PipeWireStatus,
  PlaybackState,
  Playlist,
  RepeatMode,
  ScanProgress,
  SpotifyTrackVisual,
  Track,
  UpdateDownloadProgress,
  UpdateInfo,
} from "./types";
import { applyMaterialYouPalette, formatAudioSpec, formatFileSize, gdriveUriToTrack, selectUpcomingDriveIndices } from "./utils";
import { HomeView } from "./components/HomeView";
import { LibraryView } from "./components/LibraryView";
import { NowPlayingView } from "./components/NowPlayingView";
import { AudioDacCenter } from "./components/AudioDacCenter";
import { GoogleDriveView } from "./components/GoogleDriveView";
import { ListeningLogView } from "./components/ListeningLogView";
import { SettingsView } from "./components/SettingsView";
import { QueueDrawer } from "./components/QueueDrawer";
import { SignalPathModal } from "./components/SignalPathModal";
import { TrackInfoModal } from "./components/TrackInfoModal";
import {
  Cloud,
  Disc3,
  Headphones,
  Heart,
  History,
  Home,
  Library,
  ListMusic,
  Moon,
  Pause,
  Play,
  Settings,
  ShieldCheck,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Sun,
} from "lucide-react";

const DEFAULT_PLAYBACK: PlaybackState = {
  playing: false,
  paused: false,
  positionMs: 0,
  durationMs: 0,
  volume: 100,
  muted: false,
  bitPerfect: true,
  pipewireAutoRate: false,
  gapless: true,
  replaygainMode: "no",
  playbackSpeed: 1.0,
  audioDevice: "auto",
  currentAo: "",
  outputSampleRate: null,
  outputFormat: null,
  outputChannels: null,
  decoderSampleRate: null,
  decoderFormat: null,
  codec: null,
  audioBitrate: null,
  currentPath: null,
  nextPath: null,
  hardwareParams: null,
  signalPath: {
    status: "idle",
    summary: "Idle — select a local track to begin playback",
    sourceSampleRate: null,
    sourceBitDepth: null,
    sourceFormat: null,
    decoderSampleRate: null,
    decoderFormat: null,
    outputSampleRate: null,
    outputFormat: null,
    hardwareSampleRate: null,
    hardwareFormat: null,
    hardwareDevice: null,
    dspActive: false,
    dspDetails: [],
    resampled: false,
    exclusiveMode: false,
  },
  eq: { enabled: false, preset: "Flat", preampDb: 0, bands: Array(10).fill(0) },
  error: null,
};

const DEFAULT_SETTINGS: AppSettings = {
  musicDirs: [],
  theme: "dark",
  dynamicColors: true,
  bitPerfect: true,
  pipewireAutoRate: false,
  audioDevice: "auto",
  volume: 100,
  replaygainMode: "no",
  gapless: true,
  eq: { enabled: false, preset: "Flat", preampDb: 0, bands: Array(10).fill(0) },
  lrclibFallback: true,
  preferWordLyrics: true,
  autoSaveLrc: false,
  lyricsFontSize: 24,
  lyricsCenterAlign: false,
  lastfm: {
    enabled: true,
    apiKey: "",
    apiSecret: "",
    sessionKey: null,
    username: null,
    sendNowPlaying: true,
    syncLove: true,
    scrobblePercent: 50,
  },
  gemini: {
    enabled: true,
    apiKey: "",
    model: "gemini-4-hydrogen",
    targetLanguage: "English",
    showRomanization: true,
    showTranslation: true,
    autoGenerate: true,
  },
  gdrive: {
    clientId: "",
    clientSecret: "",
    accessToken: null,
    refreshToken: null,
    tokenExpiresAt: null,
    userEmail: null,
    userName: null,
    backupFolderId: null,
    backupFileId: null,
    lastBackupAt: null,
    lastBackupCount: null,
    autoBackupLog: true,
    maxCacheMb: 2048,
    preloadCount: 1,
  },
  customAppIcon: null,
  autoCheckUpdates: true,
  homeLayout: {
    sections: [
      { id: "hero", visible: true },
      { id: "pinned_playlists", visible: true },
      { id: "quick_picks", visible: true },
      { id: "recently_played", visible: true },
      { id: "favorites", visible: true },
      { id: "hires_albums", visible: true },
      { id: "recent_albums", visible: true },
    ],
    pinnedPlaylistIds: [],
    customHeading: "",
    showHeroStats: true,
    compactCards: false,
  },
  spotifyCanvas: {
    enabled: true,
    clientId: "",
    clientSecret: "",
    style: "aurora",
    intensity: 0.75,
    showVisualizer: true,
    preferSpotifyArt: true,
  },
};

function driveItemToVirtualTrack(item: GDriveItem): Track {
  const parts = item.name.split(".");
  const ext = parts.length > 1 ? parts[parts.length - 1].toUpperCase() : "AUDIO";
  const title = parts.length > 1 ? parts.slice(0, -1).join(".") : item.name;
  return {
    id: 0,
    path: item.cachedPath || `gdrive://${item.id}/${item.name}`,
    title,
    artist: "Google Drive",
    album: "Cloud Library",
    albumArtist: "Google Drive",
    genre: null,
    trackNumber: null,
    discNumber: null,
    year: null,
    durationMs: 0,
    sampleRate: null,
    bitDepth: null,
    channels: null,
    bitrateKbps: null,
    format: ext,
    fileSize: item.size,
    coverPath: null,
    accentColor: null,
    hasLyrics: false,
    isFavorite: false,
    playCount: 0,
    lastPlayed: null,
    dateAdded: 0,
    replaygainTrack: null,
    replaygainAlbum: null,
  };
}

export default function App() {
  const [tab, setTab] = useState<NavTab>("home");
  const [librarySubTab, setLibrarySubTab] = useState<LibrarySubTab>("tracks");
  const [selectedAlbum, setSelectedAlbum] = useState<string | null>(null);
  const [selectedArtist, setSelectedArtist] = useState<string | null>(null);
  const [selectedPlaylistId, setSelectedPlaylistId] = useState<number | null>(null);

  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [tracks, setTracks] = useState<Track[]>([]);
  const [playlists, setPlaylists] = useState<Playlist[]>([]);
  const [scanning, setScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgress | null>(null);

  const [queue, setQueue] = useState<Track[]>([]);
  const [queueVersion, setQueueVersion] = useState(0);
  const [queueIdx, setQueueIdx] = useState<number>(-1);
  const [shuffle, setShuffle] = useState(false);
  const [repeatMode, setRepeatMode] = useState<RepeatMode>("off");

  const [playback, setPlayback] = useState<PlaybackState>(DEFAULT_PLAYBACK);
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [pipewire, setPipewire] = useState<PipeWireStatus | null>(null);
  const [refreshingDevices, setRefreshingDevices] = useState(false);

  const [lyrics, setLyrics] = useState<LyricsPayload | null>(null);
  const [loadingLyrics, setLoadingLyrics] = useState(false);
  const [aiLyricsLoading, setAiLyricsLoading] = useState(false);
  const [lyricsOffsetMs, setLyricsOffsetMs] = useState(0);

  const [listeningLog, setListeningLog] = useState<ListeningLogEntry[]>([]);
  const [loadingLog, setLoadingLog] = useState(false);

  const [gdriveStatus, setGdriveStatus] = useState<GDriveStatus | null>(null);
  const [gdriveProgress, setGdriveProgress] = useState<GDriveDownloadProgress | null>(null);
  const [syncingDriveLog, setSyncingDriveLog] = useState(false);

  const [queueOpen, setQueueOpen] = useState(false);
  const [signalPathOpen, setSignalPathOpen] = useState(false);
  const [inspectTrack, setInspectTrack] = useState<Track | null>(null);
  const [sleepRemainingSec, setSleepRemainingSec] = useState<number | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateDownloadProgress | null>(null);
  const [updateBannerDismissed, setUpdateBannerDismissed] = useState(false);
  const [trackVisual, setTrackVisual] = useState<SpotifyTrackVisual | null>(null);

  const currentTrack = queueIdx >= 0 && queueIdx < queue.length ? queue[queueIdx] : null;

  // Refs so Tauri event listeners never go stale or leak on re-render
  const tracksRef = useRef(tracks);
  const queueRef = useRef(queue);
  const queueIdxRef = useRef(queueIdx);
  const shuffleRef = useRef(shuffle);
  const repeatRef = useRef(repeatMode);
  const playbackRef = useRef(playback);
  const settingsRef = useRef(settings);
  const scrobbleStateRef = useRef<{ path: string; startedAt: number; scrobbled: boolean } | null>(
    null
  );
  const activeTrackPathRef = useRef<string | null>(null);
  const aiRequestedKeyRef = useRef<string | null>(null);
  const tabRef = useRef(tab);
  const gdriveStatusRef = useRef(gdriveStatus);
  const syncingDriveRef = useRef(false);
  const syncDebounceTimerRef = useRef<number | null>(null);
  const profileDebounceTimerRef = useRef<number | null>(null);
  const bufferingCurrentRef = useRef(false);
  const preloadRunIdRef = useRef(0);
  tracksRef.current = tracks;
  queueRef.current = queue;
  queueIdxRef.current = queueIdx;
  shuffleRef.current = shuffle;
  repeatRef.current = repeatMode;
  playbackRef.current = playback;
  settingsRef.current = settings;
  activeTrackPathRef.current = currentTrack?.path ?? null;
  tabRef.current = tab;
  gdriveStatusRef.current = gdriveStatus;

  const refreshListeningLog = useCallback(async () => {
    setLoadingLog(true);
    try {
      const rows = await invoke<ListeningLogEntry[]>("get_listening_log", { limit: 5000 });
      setListeningLog(rows);
    } catch {
      // ignore
    } finally {
      setLoadingLog(false);
    }
  }, []);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 3000);
  }, []);

  const notifyTrackStarted = useCallback((track: Track) => {
    scrobbleStateRef.current = {
      path: track.path,
      startedAt: Math.floor(Date.now() / 1000),
      scrobbled: false,
    };
    const lf = settingsRef.current.lastfm;
    if (lf?.enabled && lf.sendNowPlaying && lf.sessionKey) {
      invoke("lastfm_now_playing", {
        artist: track.artist,
        track: track.title,
        album: track.album,
        albumArtist: track.albumArtist,
        durationSecs: Math.round(track.durationMs / 1000),
      }).catch(() => {});
    }
  }, []);

  // Apply theme & Material You dynamic palette
  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
    const seed =
      settings.dynamicColors && currentTrack?.accentColor
        ? currentTrack.accentColor
        : "#7c86ff";
    applyMaterialYouPalette(seed, settings.theme);
  }, [settings.theme, settings.dynamicColors, currentTrack?.accentColor]);

  // Compute & pre-queue next track for true gapless playback
  const computeNextIndex = useCallback(
    (q: Track[], idx: number, isShuffle: boolean, rep: RepeatMode, autoEnd: boolean): number => {
      if (q.length === 0) return -1;
      if (autoEnd && rep === "one" && idx >= 0) return idx;
      if (isShuffle && q.length > 1) {
        let next = Math.floor(Math.random() * q.length);
        if (next === idx) next = (idx + 1) % q.length;
        return next;
      }
      const next = idx + 1;
      if (next >= q.length) {
        if (rep === "all" || !autoEnd) return 0;
        return -1;
      }
      return next;
    },
    []
  );

  const syncGaplessNext = useCallback(
    (q: Track[], idx: number, isShuffle: boolean, rep: RepeatMode) => {
      if (isShuffle || idx < 0 || idx >= q.length) {
        invoke("set_next_track", {
          path: null,
          sampleRate: null,
          bitDepth: null,
          format: null,
        }).catch(() => {});
        return;
      }
      const nextIdx =
        rep === "one"
          ? idx
          : idx + 1 < q.length
            ? idx + 1
            : rep === "all"
              ? 0
              : -1;
      const nextTrack = nextIdx >= 0 ? q[nextIdx] : null;
      const gaplessPath =
        nextTrack && !nextTrack.path.startsWith("gdrive://") ? nextTrack.path : null;
      invoke("set_next_track", {
        path: gaplessPath,
        sampleRate: gaplessPath ? nextTrack?.sampleRate ?? null : null,
        bitDepth: gaplessPath ? nextTrack?.bitDepth ?? null : null,
        format: gaplessPath ? nextTrack?.format ?? null : null,
      }).catch(() => {});
    },
    []
  );

  const syncDriveLog = useCallback(
    async (opts?: { silent?: boolean; forceConnected?: boolean }) => {
      if (!opts?.forceConnected && !gdriveStatusRef.current?.connected) {
        return;
      }
      if (syncingDriveRef.current) return;
      syncingDriveRef.current = true;
      setSyncingDriveLog(true);
      try {
        const [profileRes, logRes] = await Promise.all([
          invoke<GDriveProfileSyncResult>("gdrive_sync_profile").catch(() => null),
          invoke<GDriveSyncResult>("gdrive_sync_listening_log"),
        ]);

        if (profileRes && (profileRes.pulledSettings || profileRes.pulledPlaylists > 0 || profileRes.pulledIcon)) {
          const [latestSettings, latestPlaylists] = await Promise.all([
            invoke<AppSettings>("get_settings").catch(() => null),
            invoke<Playlist[]>("get_playlists").catch(() => null),
          ]);
          if (latestSettings) setSettings(latestSettings);
          if (latestPlaylists) setPlaylists(latestPlaylists);
        }

        const nextStatus = await invoke<GDriveStatus>("gdrive_get_status").catch(() => null);
        if (nextStatus) setGdriveStatus(nextStatus);
        if (logRes.pulled > 0 || tabRef.current === "log") {
          refreshListeningLog();
        }
        if (!opts?.silent) {
          const restoredBits: string[] = [];
          if (profileRes?.pulledSettings) restoredBits.push("keys/settings");
          if (profileRes && profileRes.pulledPlaylists > 0) {
            restoredBits.push(`${profileRes.pulledPlaylists} playlist${profileRes.pulledPlaylists === 1 ? "" : "s"}`);
          }
          if (profileRes?.pulledIcon) restoredBits.push("app icon");
          if (restoredBits.length > 0) {
            showToast(`Restored ${restoredBits.join(", ")} & synced log (${logRes.total} plays)`);
          } else if (logRes.pulled > 0 || logRes.pushed > 0 || profileRes?.pushed) {
            showToast(
              `Synced profile & log with Google Drive (${logRes.pulled} pulled, ${logRes.pushed} pushed • ${logRes.total} total)`
            );
          } else {
            showToast(`Google Drive profile & log up to date (${logRes.total} plays)`);
          }
        } else if (logRes.pulled > 0 || profileRes?.pulledSettings || (profileRes?.pulledPlaylists ?? 0) > 0) {
          showToast("Synced settings, playlists & listening log from Google Drive");
        }
      } catch (e) {
        if (!opts?.silent) {
          showToast(`Google Drive sync failed: ${e}`);
        }
      } finally {
        syncingDriveRef.current = false;
        setSyncingDriveLog(false);
      }
    },
    [refreshListeningLog, showToast]
  );

  const scheduleAutoSyncDriveLog = useCallback(() => {
    if (!gdriveStatusRef.current?.connected || !settingsRef.current.gdrive?.autoBackupLog) {
      return;
    }
    if (syncDebounceTimerRef.current !== null) {
      window.clearTimeout(syncDebounceTimerRef.current);
    }
    syncDebounceTimerRef.current = window.setTimeout(() => {
      syncDebounceTimerRef.current = null;
      syncDriveLog({ silent: true });
    }, 20_000);
  }, [syncDriveLog]);

  const scheduleAutoSyncProfile = useCallback(() => {
    if (!gdriveStatusRef.current?.connected || !settingsRef.current.gdrive?.autoBackupLog) {
      return;
    }
    if (profileDebounceTimerRef.current !== null) {
      window.clearTimeout(profileDebounceTimerRef.current);
    }
    profileDebounceTimerRef.current = window.setTimeout(() => {
      profileDebounceTimerRef.current = null;
      invoke<GDriveProfileSyncResult>("gdrive_sync_profile").catch(() => {});
    }, 3500);
  }, []);

  const triggerDrivePreload = useCallback(
    (overrideQueue?: Track[], overrideIdx?: number) => {
      if (!gdriveStatusRef.current?.connected || bufferingCurrentRef.current) {
        return;
      }
      const count = settingsRef.current.gdrive?.preloadCount ?? 1;
      const q = overrideQueue ?? queueRef.current;
      const idx = overrideIdx ?? queueIdxRef.current;
      const targets = selectUpcomingDriveIndices(
        q,
        idx,
        count,
        shuffleRef.current,
        repeatRef.current
      );
      const runId = ++preloadRunIdRef.current;
      if (targets.length === 0) return;

      void (async () => {
        for (const targetIdx of targets) {
          if (preloadRunIdRef.current !== runId || bufferingCurrentRef.current) {
            break;
          }
          const latestTrack = queueRef.current[targetIdx];
          if (!latestTrack || !latestTrack.path.startsWith("gdrive://")) {
            continue;
          }
          const rest = latestTrack.path.slice("gdrive://".length);
          const slash = rest.indexOf("/");
          const fileId = slash >= 0 ? rest.slice(0, slash) : rest;
          const fileName = slash >= 0 ? rest.slice(slash + 1) : latestTrack.title;
          try {
            const resolved = await invoke<Track>("gdrive_preload_track", {
              fileId,
              name: fileName,
              sizeHint: latestTrack.fileSize > 0 ? latestTrack.fileSize : null,
            });
            if (preloadRunIdRef.current !== runId) {
              break;
            }
            setQueue((prev) =>
              prev.map((item) => (item.path === latestTrack.path ? resolved : item))
            );
            invoke<GDriveStatus>("gdrive_get_status")
              .then(setGdriveStatus)
              .catch(() => {});
          } catch {
            // Skip failed preload track silently and try the remaining ones
          }
        }
      })();
    },
    []
  );

  const playTrackNow = useCallback(
    async (track: Track, q: Track[], idx: number) => {
      try {
        let resolved = track;
        let activeQueue = q;
        if (track.path.startsWith("gdrive://")) {
          const rest = track.path.slice("gdrive://".length);
          const slash = rest.indexOf("/");
          const fileId = slash >= 0 ? rest.slice(0, slash) : rest;
          const fileName = slash >= 0 ? rest.slice(slash + 1) : track.title;
          bufferingCurrentRef.current = true;
          try {
            showToast(`Buffering "${fileName}" from Google Drive...`);
            resolved = await invoke<Track>("gdrive_prepare_track", {
              fileId,
              name: fileName,
              sizeHint: track.fileSize > 0 ? track.fileSize : null,
            });
          } finally {
            bufferingCurrentRef.current = false;
          }
          setGdriveProgress(null);
          activeQueue = q.map((item, i) => (i === idx ? resolved : item));
          setQueue((prev) =>
            prev.map((item) => (item.path === track.path ? resolved : item))
          );
          invoke<GDriveStatus>("gdrive_get_status")
            .then(setGdriveStatus)
            .catch(() => {});
        }

        await invoke("play_track", {
          path: resolved.path,
          sampleRate: resolved.sampleRate,
          bitDepth: resolved.bitDepth,
          format: resolved.format,
        });
        // Update local play count optimistically
        const now = Math.floor(Date.now() / 1000);
        setTracks((prev) =>
          prev.map((t) =>
            t.path === resolved.path ? { ...t, playCount: t.playCount + 1, lastPlayed: now } : t
          )
        );
        notifyTrackStarted(resolved);
        syncGaplessNext(activeQueue, idx, shuffleRef.current, repeatRef.current);
        triggerDrivePreload(activeQueue, idx);
        if (tabRef.current === "log") {
          refreshListeningLog();
        }
        scheduleAutoSyncDriveLog();
      } catch (e) {
        setGdriveProgress(null);
        showToast(`Playback failed: ${e}`);
      }
    },
    [
      notifyTrackStarted,
      refreshListeningLog,
      scheduleAutoSyncDriveLog,
      showToast,
      syncGaplessNext,
      triggerDrivePreload,
    ]
  );

  const playFromList = useCallback(
    async (list: Track[], index: number) => {
      if (index < 0 || index >= list.length) return;
      setQueue(list);
      setQueueIdx(index);
      setQueueVersion((v) => v + 1);
      await playTrackNow(list[index], list, index);
    },
    [playTrackNow]
  );

  const handleNext = useCallback(
    async (fromAutoEnd = false) => {
      const q = queueRef.current;
      const idx = queueIdxRef.current;
      const nextIdx = computeNextIndex(q, idx, shuffleRef.current, repeatRef.current, fromAutoEnd);
      if (nextIdx < 0 || nextIdx >= q.length) return;
      setQueueIdx(nextIdx);
      await playTrackNow(q[nextIdx], q, nextIdx);
    },
    [computeNextIndex, playTrackNow]
  );

  const handlePrev = useCallback(async () => {
    const q = queueRef.current;
    const idx = queueIdxRef.current;
    if (q.length === 0) return;
    if (playbackRef.current.positionMs > 3000) {
      await invoke("seek_to", { positionMs: 0 });
      return;
    }
    const prevIdx = idx - 1 < 0 ? q.length - 1 : idx - 1;
    setQueueIdx(prevIdx);
    await playTrackNow(q[prevIdx], q, prevIdx);
  }, [playTrackNow]);

  const handleScan = useCallback(
    async (dirsOverride?: string[]) => {
      const targetDirs = dirsOverride ?? settings.musicDirs;
      setScanning(true);
      setScanProgress({
        total: 0,
        processed: 0,
        addedOrUpdated: 0,
        currentFile: "Starting scan...",
        done: false,
      });
      try {
        const scanned = await invoke<Track[]>("scan_library", { dirs: targetDirs });
        setTracks(scanned);
        showToast(`Library ready — ${scanned.length} local tracks indexed`);
      } catch (e) {
        showToast(`Scan error: ${e}`);
      } finally {
        setScanning(false);
        setScanProgress(null);
      }
    },
    [settings.musicDirs, showToast]
  );

  const refreshDevices = useCallback(async () => {
    setRefreshingDevices(true);
    try {
      const [devs, pw] = await Promise.all([
        invoke<AudioDevice[]>("get_audio_devices"),
        invoke<PipeWireStatus>("get_pipewire_status"),
      ]);
      setDevices(devs);
      setPipewire(pw);
    } finally {
      setRefreshingDevices(false);
    }
  }, []);

  // Initial app bootstrap
  useEffect(() => {
    let active = true;
    (async () => {
      const [loadedSettings, cachedTracks, loadedPlaylists, devs, pw, pb, gdStatus] = await Promise.all([
        invoke<AppSettings>("get_settings"),
        invoke<Track[]>("get_library"),
        invoke<Playlist[]>("get_playlists"),
        invoke<AudioDevice[]>("get_audio_devices"),
        invoke<PipeWireStatus>("get_pipewire_status"),
        invoke<PlaybackState>("get_playback_state"),
        invoke<GDriveStatus>("gdrive_get_status").catch(() => null),
      ]);
      if (!active) return;
      setSettings(loadedSettings);
      setPlaylists(loadedPlaylists);
      setDevices(devs);
      setPipewire(pw);
      setPlayback(pb);
      if (gdStatus) setGdriveStatus(gdStatus);

      if (loadedSettings.lastfm?.enabled && loadedSettings.lastfm?.sessionKey) {
        invoke("lastfm_flush_pending").catch(() => {});
      }

      if (gdStatus?.connected && loadedSettings.gdrive?.autoBackupLog) {
        syncDriveLog({ silent: true, forceConnected: true });
      }

      if (loadedSettings.autoCheckUpdates !== false) {
        invoke<UpdateInfo>("check_for_updates")
          .then((info) => {
            if (!active) return;
            setUpdateInfo(info);
          })
          .catch(() => {});
      }

      if (cachedTracks.length > 0) {
        setTracks(cachedTracks);
      } else if (loadedSettings.musicDirs.length > 0) {
        // Trigger fast async non-blocking initial scan!
        setScanning(true);
        try {
          const scanned = await invoke<Track[]>("scan_library", {
            dirs: loadedSettings.musicDirs,
          });
          if (active) setTracks(scanned);
        } catch (e) {
          if (active) showToast(`Initial scan failed: ${e}`);
        } finally {
          if (active) {
            setScanning(false);
            setScanProgress(null);
          }
        }
      }
    })();
    return () => {
      active = false;
    };
  }, [showToast]);

  // Register Tauri events ONCE cleanly (no leaks!)
  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];

    (async () => {
      const u1 = await listen<PlaybackState>("playback-state", (e) => {
        setPlayback(e.payload);
      });
      const u2 = await listen("track-ended", () => {
        handleNext(true);
      });
      const u3 = await listen<string>("gapless-advanced", (e) => {
        const nextPath = e.payload;
        const q = queueRef.current;
        const cur = queueIdxRef.current;
        let nextIdx = cur + 1;
        if (nextIdx >= q.length || q[nextIdx]?.path !== nextPath) {
          nextIdx = q.findIndex((t) => t.path === nextPath);
        }
        if (nextIdx >= 0) {
          setQueueIdx(nextIdx);
          invoke("record_play", { path: nextPath })
            .then(() => {
              if (tabRef.current === "log") refreshListeningLog();
              scheduleAutoSyncDriveLog();
            })
            .catch(() => {});
          if (q[nextIdx]) {
            notifyTrackStarted(q[nextIdx]);
          }
          syncGaplessNext(q, nextIdx, shuffleRef.current, repeatRef.current);
          triggerDrivePreload(q, nextIdx);
        }
      });
      const u4 = await listen<ScanProgress>("scan-progress", (e) => {
        setScanProgress(e.payload);
      });
      const u5 = await listen("mpris-next", () => {
        handleNext(false);
      });
      const u6 = await listen("mpris-prev", () => {
        handlePrev();
      });
      const u7 = await listen("mpris-play", () => {
        const q = queueRef.current;
        const idx = queueIdxRef.current;
        if (q.length > 0) {
          const targetIdx = idx >= 0 && idx < q.length ? idx : 0;
          setQueueIdx(targetIdx);
          playTrackNow(q[targetIdx], q, targetIdx);
        } else if (tracksRef.current.length > 0) {
          playFromList(tracksRef.current, 0);
        }
      });
      const u8 = await listen<boolean>("mpris-shuffle", (e) => {
        setShuffle(Boolean(e.payload));
      });
      const u9 = await listen<string>("mpris-loop-status", (e) => {
        const mapped: RepeatMode =
          e.payload === "Track" ? "one" : e.payload === "Playlist" ? "all" : "off";
        setRepeatMode(mapped);
      });
      const u10 = await listen<GDriveDownloadProgress>("gdrive-download-progress", (e) => {
        setGdriveProgress(e.payload);
      });
      const u11 = await listen<UpdateDownloadProgress>("update-download-progress", (e) => {
        setUpdateProgress(e.payload);
      });

      if (disposed) {
        u1();
        u2();
        u3();
        u4();
        u5();
        u6();
        u7();
        u8();
        u9();
        u10();
        u11();
      } else {
        unlisteners.push(u1, u2, u3, u4, u5, u6, u7, u8, u9, u10, u11);
      }
    })();

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  }, [handleNext, handlePrev, notifyTrackStarted, playFromList, playTrackNow, syncGaplessNext, triggerDrivePreload]);

  // Scrobble active track to Last.fm once playback crosses configured threshold
  useEffect(() => {
    if (!currentTrack || !playback.playing || playback.paused) return;
    if (!settings.lastfm?.enabled || !settings.lastfm?.sessionKey) return;
    if (currentTrack.durationMs < 30_000) return;

    const st = scrobbleStateRef.current;
    if (!st || st.path !== currentTrack.path || st.scrobbled) return;

    const pct = Math.max(30, Math.min(95, settings.lastfm.scrobblePercent || 50));
    const thresholdMs = Math.min(240_000, Math.round((currentTrack.durationMs * pct) / 100));
    if (playback.positionMs >= thresholdMs) {
      st.scrobbled = true;
      invoke("lastfm_scrobble", {
        artist: currentTrack.artist,
        track: currentTrack.title,
        album: currentTrack.album,
        albumArtist: currentTrack.albumArtist,
        durationSecs: Math.round(currentTrack.durationMs / 1000),
        timestamp: st.startedAt,
      }).catch(() => {});
    }
  }, [
    playback.positionMs,
    playback.playing,
    playback.paused,
    currentTrack?.path,
    settings.lastfm?.enabled,
    settings.lastfm?.sessionKey,
    settings.lastfm?.scrobblePercent,
  ]);

  // Keep gapless next track synced when shuffle/repeat/queue changes
  useEffect(() => {
    if (queueIdx >= 0 && queue.length > 0) {
      syncGaplessNext(queue, queueIdx, shuffle, repeatMode);
    }
  }, [queue, queueIdx, shuffle, repeatMode, syncGaplessNext]);

  // Preload upcoming Google Drive tracks when queue structure, index, playback mode, or preload count changes
  useEffect(() => {
    if (queueIdx >= 0 && queueRef.current.length > 0) {
      triggerDrivePreload();
    }
  }, [queueVersion, queueIdx, shuffle, repeatMode, settings.gdrive?.preloadCount, gdriveStatus?.connected, triggerDrivePreload]);

  // Sync shuffle and repeat mode to MPRIS2 D-Bus properties
  useEffect(() => {
    invoke("set_mpris_playback_options", { shuffle, repeatMode }).catch(() => {});
  }, [shuffle, repeatMode]);

  // Load lyrics on track change (+ word-by-word upgrade & LRCLIB fallback)
  const handleFetchOnlineLyrics = useCallback(async () => {
    if (!currentTrack) return;
    setLoadingLyrics(true);
    try {
      const fetched = await invoke<LyricsPayload>("fetch_online_lyrics", {
        path: currentTrack.path,
        title: currentTrack.title,
        artist: currentTrack.artist,
        album: currentTrack.album,
        durationMs: currentTrack.durationMs,
        saveSidecar: settings.autoSaveLrc,
        preferWordLyrics: true,
        keepExistingIfNoWord: false,
      });
      setLyrics(fetched);
      setLyricsOffsetMs(fetched.offsetMs);
      if (fetched.synced || fetched.rawText) {
        showToast(
          fetched.wordSynced
            ? `Loaded word-synced lyrics (${fetched.source})`
            : `Loaded lyrics from ${fetched.source}`
        );
      } else {
        showToast("No lyrics found online for this track");
      }
    } catch (e) {
      showToast(`Lyrics lookup failed: ${e}`);
    } finally {
      setLoadingLyrics(false);
    }
  }, [currentTrack, settings.autoSaveLrc, showToast]);

  useEffect(() => {
    if (!currentTrack) {
      setLyrics(null);
      setLyricsOffsetMs(0);
      return;
    }
    let cancelled = false;
    setLoadingLyrics(false);
    invoke<LyricsPayload>("get_lyrics", { path: currentTrack.path }).then(async (res) => {
      if (cancelled) return;
      setLyrics(res);
      setLyricsOffsetMs(res.offsetMs);
      const empty = !res.synced && !res.rawText.trim();
      const shouldUpgradeToWord =
        settings.preferWordLyrics && !res.wordSynced && settings.lrclibFallback;

      if ((empty && settings.lrclibFallback) || shouldUpgradeToWord) {
        if (empty) setLoadingLyrics(true);
        try {
          const online = await invoke<LyricsPayload>("fetch_online_lyrics", {
            path: currentTrack.path,
            title: currentTrack.title,
            artist: currentTrack.artist,
            album: currentTrack.album,
            durationMs: currentTrack.durationMs,
            saveSidecar: settings.autoSaveLrc,
            preferWordLyrics: settings.preferWordLyrics,
            keepExistingIfNoWord: !empty,
          });
          if (!cancelled && (online.wordSynced || empty)) {
            setLyrics(online);
            setLyricsOffsetMs(online.offsetMs);
          }
        } catch {
          // Silently keep local lyrics if offline
        } finally {
          if (!cancelled) setLoadingLyrics(false);
        }
      }
    });
    return () => {
      cancelled = true;
    };
  }, [currentTrack?.path, settings.preferWordLyrics, settings.lrclibFallback, settings.autoSaveLrc]);

  // Fetch Spotify visual / custom Audio Canvas metadata on track change
  useEffect(() => {
    if (!currentTrack || !settings.spotifyCanvas?.enabled) {
      setTrackVisual(null);
      return;
    }
    let cancelled = false;
    invoke<SpotifyTrackVisual>("get_track_canvas_visual", {
      trackPath: currentTrack.path,
      title: currentTrack.title,
      artist: currentTrack.artist,
      album: currentTrack.album,
    })
      .then((res) => {
        if (!cancelled) setTrackVisual(res);
      })
      .catch(() => {
        if (!cancelled) setTrackVisual(null);
      });
    return () => {
      cancelled = true;
    };
  }, [
    currentTrack?.path,
    currentTrack?.title,
    currentTrack?.artist,
    currentTrack?.album,
    settings.spotifyCanvas?.enabled,
    settings.spotifyCanvas?.clientId,
    settings.spotifyCanvas?.clientSecret,
  ]);

  const handleGenerateAiLyrics = useCallback(
    async (force = false) => {
      if (!currentTrack || !lyrics?.synced || lyrics.lines.length === 0) return;
      if (!settings.gemini?.apiKey?.trim()) {
        showToast("Add your Gemini API key in Settings -> AI Lyrics (Gemini)");
        return;
      }
      const targetPath = currentTrack.path;
      const key = `${targetPath}::${lyrics.source}::${settings.gemini.targetLanguage}::${settings.gemini.model}`;
      aiRequestedKeyRef.current = key;
      setAiLyricsLoading(true);
      try {
        const annotated = await invoke<LyricsPayload>("gemini_annotate_lyrics", {
          payload: lyrics,
          title: currentTrack.title,
          artist: currentTrack.artist,
          force,
        });
        if (activeTrackPathRef.current === targetPath) {
          setLyrics(annotated);
          showToast(`AI romanization & translation ready (${settings.gemini.targetLanguage})`);
        }
      } catch (e) {
        if (activeTrackPathRef.current === targetPath) {
          showToast(`Gemini lyrics error: ${e}`);
        }
      } finally {
        if (activeTrackPathRef.current === targetPath) {
          setAiLyricsLoading(false);
        }
      }
    },
    [
      currentTrack,
      lyrics,
      settings.gemini?.apiKey,
      settings.gemini?.targetLanguage,
      settings.gemini?.model,
      showToast,
    ]
  );

  // Auto-generate Gemini romanization & translation when enabled & API key is set
  useEffect(() => {
    if (!currentTrack || !lyrics?.synced || lyrics.lines.length === 0) return;
    if (!settings.gemini?.enabled || !settings.gemini?.autoGenerate) return;
    if (!settings.gemini?.apiKey?.trim()) return;
    if (loadingLyrics) return;

    const reqKey = `${currentTrack.path}::${lyrics.source}::${settings.gemini.targetLanguage}::${settings.gemini.model}`;
    if (aiRequestedKeyRef.current === reqKey) return;

    let cancelled = false;
    const targetPath = currentTrack.path;
    const timerId = window.setTimeout(async () => {
      if (cancelled || activeTrackPathRef.current !== targetPath) return;
      aiRequestedKeyRef.current = reqKey;
      setAiLyricsLoading(true);
      try {
        const annotated = await invoke<LyricsPayload>("gemini_annotate_lyrics", {
          payload: lyrics,
          title: currentTrack.title,
          artist: currentTrack.artist,
          force: false,
        });
        if (!cancelled && activeTrackPathRef.current === targetPath) {
          setLyrics(annotated);
        }
      } catch {
        // Silent fallback on auto-run; manual AI button surfaces detailed errors
      } finally {
        if (!cancelled && activeTrackPathRef.current === targetPath) {
          setAiLyricsLoading(false);
        }
      }
    }, 150);

    return () => {
      cancelled = true;
      window.clearTimeout(timerId);
    };
  }, [
    currentTrack?.path,
    lyrics?.source,
    lyrics?.synced,
    lyrics?.lines.length,
    loadingLyrics,
    settings.gemini?.enabled,
    settings.gemini?.autoGenerate,
    settings.gemini?.apiKey,
    settings.gemini?.targetLanguage,
    settings.gemini?.model,
  ]);

  // Sleep timer countdown
  useEffect(() => {
    if (sleepRemainingSec === null) return;
    if (sleepRemainingSec <= 0) {
      invoke("toggle_pause").catch(() => {});
      setSleepRemainingSec(null);
      showToast("Sleep timer reached — playback paused");
      return;
    }
    const id = window.setTimeout(() => {
      setSleepRemainingSec((s) => (s !== null ? s - 1 : null));
    }, 1000);
    return () => window.clearTimeout(id);
  }, [sleepRemainingSec, showToast]);

  // Global keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        return;
      }

      if (e.code === "Space") {
        e.preventDefault();
        invoke("toggle_pause");
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        invoke("seek_to", { positionMs: playbackRef.current.positionMs + 5000 });
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        invoke("seek_to", {
          positionMs: Math.max(0, playbackRef.current.positionMs - 5000),
        });
      } else if (e.key === "ArrowUp" && !playbackRef.current.bitPerfect) {
        e.preventDefault();
        invoke("set_volume", { volume: Math.min(100, playbackRef.current.volume + 5) });
      } else if (e.key === "ArrowDown" && !playbackRef.current.bitPerfect) {
        e.preventDefault();
        invoke("set_volume", { volume: Math.max(0, playbackRef.current.volume - 5) });
      } else if (e.key === "n" || e.key === "N") {
        handleNext(false);
      } else if (e.key === "p" || e.key === "P") {
        handlePrev();
      } else if (e.key === "m" || e.key === "M") {
        invoke("toggle_mute");
      } else if (e.key === "q" || e.key === "Q") {
        setQueueOpen((v) => !v);
      } else if (e.key === "l" || e.key === "L") {
        setTab("nowPlaying");
      } else if (e.key === "d" || e.key === "D") {
        setTab("drive");
      } else if (e.key === "h" || e.key === "H") {
        setTab("log");
      } else if ((e.key === "f" || e.key === "F") && currentTrack) {
        handleToggleFavorite(currentTrack.path);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [currentTrack, handleNext, handlePrev]);

  const handleToggleFavorite = async (path: string) => {
    try {
      const nextFav = await invoke<boolean>("toggle_favorite", { path });
      const targetTrack = tracks.find((t) => t.path === path) || queue.find((t) => t.path === path);
      setTracks((prev) =>
        prev.map((t) => (t.path === path ? { ...t, isFavorite: nextFav } : t))
      );
      setQueue((prev) =>
        prev.map((t) => (t.path === path ? { ...t, isFavorite: nextFav } : t))
      );
      if (
        targetTrack &&
        settings.lastfm?.enabled &&
        settings.lastfm?.syncLove &&
        settings.lastfm?.sessionKey
      ) {
        invoke("lastfm_set_love", {
          artist: targetTrack.artist,
          track: targetTrack.title,
          loved: nextFav,
        }).catch(() => {});
      }
      scheduleAutoSyncProfile();
    } catch (e) {
      showToast(`Error: ${e}`);
    }
  };

  const handleUpdateSettings = async (next: AppSettings) => {
    setSettings(next);
    try {
      const saved = await invoke<AppSettings>("save_settings", { settings: next });
      setSettings(saved);
      scheduleAutoSyncProfile();
    } catch (e) {
      showToast(`Could not save settings: ${e}`);
    }
  };

  const handleLyricsOffsetChange = (nextMs: number) => {
    setLyricsOffsetMs(nextMs);
    if (currentTrack) {
      invoke("save_lyrics_offset", { path: currentTrack.path, offsetMs: nextMs }).catch(() => {});
    }
  };

  const handlePlayNext = (track: Track) => {
    setQueue((prev) => {
      if (prev.length === 0) return [track];
      const next = [...prev];
      next.splice(Math.max(0, queueIdx + 1), 0, track);
      return next;
    });
    setQueueVersion((v) => v + 1);
    showToast(`Queued "${track.title}" to play next`);
  };

  const handleAddToQueue = (items: Track[]) => {
    setQueue((prev) => [...prev, ...items]);
    setQueueVersion((v) => v + 1);
    showToast(`Added ${items.length} track${items.length === 1 ? "" : "s"} to queue`);
  };

  const handleCreatePlaylist = async (name: string) => {
    try {
      await invoke("create_playlist", { name, description: "" });
      const updated = await invoke<Playlist[]>("get_playlists");
      setPlaylists(updated);
      showToast(`Created playlist "${name}"`);
      scheduleAutoSyncProfile();
    } catch (e) {
      showToast(`Error: ${e}`);
    }
  };

  const handleDeletePlaylist = async (id: number) => {
    await invoke("delete_playlist", { id });
    setPlaylists(await invoke<Playlist[]>("get_playlists"));
    showToast("Playlist deleted");
    scheduleAutoSyncProfile();
  };

  const handleAddTracksToPlaylist = async (playlistId: number, paths: string[]) => {
    await invoke("add_tracks_to_playlist", { playlistId, paths });
    setPlaylists(await invoke<Playlist[]>("get_playlists"));
    showToast("Added to playlist");
    scheduleAutoSyncProfile();
  };

  const handleRemoveFromPlaylist = async (playlistId: number, path: string) => {
    await invoke("remove_track_from_playlist", { playlistId, path });
    setPlaylists(await invoke<Playlist[]>("get_playlists"));
    scheduleAutoSyncProfile();
  };

  const handleRenamePlaylist = async (id: number, name: string) => {
    try {
      await invoke("rename_playlist", { id, name });
      setPlaylists(await invoke<Playlist[]>("get_playlists"));
      showToast(`Renamed playlist to "${name}"`);
      scheduleAutoSyncProfile();
    } catch (e) {
      showToast(`Failed renaming playlist: ${e}`);
    }
  };

  const handlePickPlaylistCover = async (playlistId: number) => {
    try {
      const picked = await invoke<string | null>("pick_and_set_playlist_cover", { playlistId });
      if (picked) {
        setPlaylists(await invoke<Playlist[]>("get_playlists"));
        showToast("Playlist cover updated");
        scheduleAutoSyncProfile();
      }
    } catch (e) {
      showToast(`Failed setting playlist cover: ${e}`);
    }
  };

  const handleResetPlaylistCover = async (playlistId: number) => {
    try {
      await invoke("reset_playlist_cover", { playlistId });
      setPlaylists(await invoke<Playlist[]>("get_playlists"));
      showToast("Reset playlist cover to default");
      scheduleAutoSyncProfile();
    } catch (e) {
      showToast(`Failed resetting playlist cover: ${e}`);
    }
  };

  const handlePlayPlaylist = (pl: Playlist) => {
    const byPath = new Map(tracks.map((t) => [t.path, t]));
    const resolved = pl.trackPaths
      .map((p) => byPath.get(p) ?? gdriveUriToTrack(p))
      .filter(Boolean) as Track[];
    if (resolved.length > 0) {
      playFromList(resolved, 0);
    } else {
      showToast("This playlist has no tracks yet");
    }
  };

  const handlePickTrackCanvas = async () => {
    if (!currentTrack) return;
    try {
      const updated = await invoke<SpotifyTrackVisual | null>("pick_and_set_track_canvas", {
        trackPath: currentTrack.path,
      });
      if (updated) {
        setTrackVisual(updated);
        showToast("Custom Audio Canvas applied");
      }
    } catch (e) {
      showToast(`Failed setting custom Canvas: ${e}`);
    }
  };

  const handleClearTrackCanvas = async () => {
    if (!currentTrack) return;
    try {
      await invoke("clear_track_canvas", { trackPath: currentTrack.path });
      const refreshed = await invoke<SpotifyTrackVisual>("get_track_canvas_visual", {
        trackPath: currentTrack.path,
        title: currentTrack.title,
        artist: currentTrack.artist,
        album: currentTrack.album,
      });
      setTrackVisual(refreshed);
      showToast("Custom Canvas removed");
    } catch (e) {
      showToast(`Failed removing custom Canvas: ${e}`);
    }
  };

  useEffect(() => {
    if (tab === "log") {
      refreshListeningLog();
    }
  }, [tab, refreshListeningLog]);

  const handlePlayLogEntry = async (entry: ListeningLogEntry) => {
    const idx = tracks.findIndex((t) => t.path === entry.trackPath);
    if (idx >= 0) {
      await playFromList(tracks, idx);
      return;
    }
    try {
      await invoke("play_track", {
        path: entry.trackPath,
        sampleRate: entry.sampleRate,
        bitDepth: entry.bitDepth,
        format: entry.format,
      });
      if (tabRef.current === "log") refreshListeningLog();
    } catch (e) {
      showToast(`Playback failed: ${e}`);
    }
  };

  const handleDeleteLogEntry = async (id: number) => {
    try {
      await invoke("delete_listening_log_entry", { id });
      setListeningLog((prev) => prev.filter((e) => e.id !== id));
    } catch (e) {
      showToast(`Failed to remove log entry: ${e}`);
    }
  };

  const handleClearListeningLog = async () => {
    try {
      await invoke("clear_listening_log");
      setListeningLog([]);
      showToast("Listening log cleared");
    } catch (e) {
      showToast(`Failed to clear log: ${e}`);
    }
  };

  const handleExportListeningLog = async (opts: {
    format: "csv" | "json" | "md" | "m3u8";
    fromTs: number | null;
    search: string;
    hiresOnly: boolean;
    bitPerfectOnly: boolean;
  }) => {
    try {
      const savedPath = await invoke<string | null>("export_listening_log", {
        format: opts.format,
        fromTs: opts.fromTs,
        toTs: null,
        search: opts.search.trim() ? opts.search : null,
        hiresOnly: opts.hiresOnly,
        bitPerfectOnly: opts.bitPerfectOnly,
      });
      if (savedPath) {
        showToast(`Exported listening log to ${savedPath}`);
      }
    } catch (e) {
      showToast(`Export failed: ${e}`);
    }
  };

  const handleSyncDriveLog = useCallback(async () => {
    await syncDriveLog({ silent: false });
  }, [syncDriveLog]);

  const handleGoogleSignedIn = useCallback(
    async (nextStatus: GDriveStatus) => {
      setGdriveStatus(nextStatus);
      gdriveStatusRef.current = nextStatus;
      try {
        const latest = await invoke<AppSettings>("get_settings");
        setSettings(latest);
      } catch {
        // ignore
      }
      showToast(`Signed in as ${nextStatus.userEmail || "Google User"}`);
      if (nextStatus.connected) {
        await syncDriveLog({ silent: false, forceConnected: true });
      }
    },
    [showToast, syncDriveLog]
  );

  const handleGoogleSignOut = useCallback(async () => {
    try {
      const next = await invoke<GDriveStatus>("gdrive_disconnect");
      setGdriveStatus(next);
      showToast("Signed out from Google");
    } catch (e) {
      showToast(`Sign out failed: ${e}`);
    }
  }, [showToast]);

  const handleCheckForUpdates = useCallback(
    async (silent = false) => {
      setCheckingUpdates(true);
      try {
        const info = await invoke<UpdateInfo>("check_for_updates");
        setUpdateInfo(info);
        if (info.updateAvailable) {
          setUpdateBannerDismissed(false);
          if (!silent) {
            showToast(`Update available: Symphotific v${info.latestVersion}`);
          }
        } else if (!silent) {
          showToast(`Symphotific v${info.currentVersion} is up to date`);
        }
      } catch (e) {
        if (!silent) {
          showToast(`Update check failed: ${e}`);
        }
      } finally {
        setCheckingUpdates(false);
      }
    },
    [showToast]
  );

  const handleInstallUpdate = useCallback(async () => {
    if (!updateInfo) return;
    setInstallingUpdate(true);
    setUpdateProgress(null);
    try {
      const msg = await invoke<string>("install_app_update", {
        downloadUrl: updateInfo.assetDownloadUrl,
        fileName: updateInfo.assetName,
        releaseUrl: updateInfo.releaseUrl,
      });
      showToast(msg);
    } catch (e) {
      showToast(`Update failed: ${e}`);
    } finally {
      setInstallingUpdate(false);
      setUpdateProgress(null);
    }
  }, [updateInfo, showToast]);

  const handleRestoreFromDrive = async () => {
    try {
      const res = await invoke<GDriveRestoreResult>("gdrive_restore_listening_log");
      await refreshListeningLog();
      showToast(
        `Restored ${res.added} new log entries from Google Drive (${res.skipped} already present)`
      );
    } catch (e) {
      showToast(`Google Drive restore failed: ${e}`);
    }
  };

  // Periodic background cross-device sync (every 5 minutes while signed in)
  useEffect(() => {
    if (!gdriveStatus?.connected || !settings.gdrive?.autoBackupLog) return;
    const id = window.setInterval(() => {
      syncDriveLog({ silent: true });
    }, 5 * 60 * 1000);
    return () => window.clearInterval(id);
  }, [gdriveStatus?.connected, settings.gdrive?.autoBackupLog, syncDriveLog]);

  // Clear pending post-play sync timer on unmount
  useEffect(() => {
    return () => {
      if (syncDebounceTimerRef.current !== null) {
        window.clearTimeout(syncDebounceTimerRef.current);
      }
      if (profileDebounceTimerRef.current !== null) {
        window.clearTimeout(profileDebounceTimerRef.current);
      }
    };
  }, []);

  const handlePlayDriveItems = async (items: GDriveItem[], startIndex: number) => {
    const queueTracks = items.map(driveItemToVirtualTrack);
    await playFromList(queueTracks, startIndex);
  };

  const handleAddDriveItemsToQueue = (items: GDriveItem[]) => {
    const tracksToAdd = items.map(driveItemToVirtualTrack);
    handleAddToQueue(tracksToAdd);
  };

  const handleAddDriveItemsToPlaylist = async (
    items: GDriveItem[],
    target: { playlistId: number } | { newPlaylistName: string }
  ) => {
    const audioOnly = items.filter((item) => !item.isFolder);
    if (audioOnly.length === 0) {
      showToast("No supported Google Drive audio tracks to add");
      return;
    }
    const uris = audioOnly.map((item) => `gdrive://${item.id}/${item.name}`);
    try {
      let playlistId: number;
      let playlistName: string;
      if ("newPlaylistName" in target) {
        const created = await invoke<Playlist>("create_playlist", {
          name: target.newPlaylistName,
          description: "Synced from Google Drive",
        });
        playlistId = created.id;
        playlistName = created.name;
      } else {
        playlistId = target.playlistId;
        playlistName =
          playlists.find((p) => p.id === playlistId)?.name || "Playlist";
      }
      await invoke("add_tracks_to_playlist", { playlistId, paths: uris });
      setPlaylists(await invoke<Playlist[]>("get_playlists"));
      scheduleAutoSyncProfile();
      showToast(
        `Added ${uris.length} Google Drive track${uris.length === 1 ? "" : "s"} to "${playlistName}"`
      );
    } catch (e) {
      showToast(`Failed adding Google Drive tracks to playlist: ${e}`);
    }
  };

  const handleAddDriveFolderToPlaylist = async (
    folderId: string,
    folderName: string,
    target: { playlistId: number } | { newPlaylistName: string }
  ) => {
    showToast(`Scanning Google Drive folder "${folderName}"...`);
    try {
      const audioItems = await invoke<GDriveItem[]>("gdrive_list_folder_audio_recursive", {
        folderId,
      });
      if (audioItems.length === 0) {
        showToast(`No supported audio files found in "${folderName}"`);
        return;
      }
      await handleAddDriveItemsToPlaylist(audioItems, target);
    } catch (e) {
      showToast(`Failed scanning Google Drive folder: ${e}`);
    }
  };

  const handleSaveQueueAsPlaylist = async (name: string) => {
    try {
      const created = await invoke<Playlist>("create_playlist", { name, description: "" });
      await invoke("add_tracks_to_playlist", {
        playlistId: created.id,
        paths: queue.map((t) => t.path),
      });
      setPlaylists(await invoke<Playlist[]>("get_playlists"));
      scheduleAutoSyncProfile();
      showToast(`Saved queue as "${name}"`);
    } catch (e) {
      showToast(`Error: ${e}`);
    }
  };

  const cycleTheme = () => {
    const nextTheme =
      settings.theme === "dark" ? "amoled" : settings.theme === "amoled" ? "light" : "dark";
    handleUpdateSettings({ ...settings, theme: nextTheme });
  };

  const miniProgressPct =
    currentTrack && (playback.durationMs || currentTrack.durationMs) > 0
      ? Math.min(
          100,
          (playback.positionMs / (playback.durationMs || currentTrack.durationMs)) * 100
        )
      : 0;

  const isPlayingActive = playback.playing && !playback.paused;

  return (
    <div className="app-shell">
      {/* Expressive Material 3 Navigation Rail */}
      <aside className="nav-rail">
        <button
          className="brand-badge"
          title="Symphotific — by fewergvg"
          onClick={() => setTab("home")}
        >
          <img
            src={settings.customAppIcon ? convertFileSrc(settings.customAppIcon) : "/app-icon.png"}
            alt="Symphotific"
          />
        </button>

        <button
          className={`rail-btn ${tab === "home" ? "active" : ""}`}
          onClick={() => setTab("home")}
        >
          <span className="rail-pill">
            <Home size={20} />
          </span>
          Home
        </button>

        <button
          className={`rail-btn ${tab === "library" ? "active" : ""}`}
          onClick={() => setTab("library")}
        >
          <span className="rail-pill">
            <Library size={20} />
          </span>
          Library
        </button>

        <button
          className={`rail-btn ${tab === "nowPlaying" ? "active" : ""}`}
          onClick={() => setTab("nowPlaying")}
        >
          <span className="rail-pill">
            <Headphones size={20} />
          </span>
          Player
        </button>

        <button
          className={`rail-btn ${tab === "audio" ? "active" : ""}`}
          onClick={() => setTab("audio")}
        >
          <span className="rail-pill">
            <SlidersHorizontal size={20} />
          </span>
          Audio
        </button>

        <button
          className={`rail-btn ${tab === "drive" ? "active" : ""}`}
          onClick={() => setTab("drive")}
          title={
            gdriveStatus?.connected
              ? `Google Sync: ${gdriveStatus.userEmail || "Connected"} (D)`
              : "Sign in with Google & Drive (D)"
          }
        >
          <span className="rail-pill" style={{ position: "relative" }}>
            <Cloud size={20} />
            {gdriveStatus?.connected && (
              <span
                style={{
                  position: "absolute",
                  top: 4,
                  right: 10,
                  width: 7,
                  height: 7,
                  borderRadius: "50%",
                  background: syncingDriveLog ? "#fbbf24" : "#34d399",
                  boxShadow: "0 0 0 2px var(--bg-rail, #11131a)",
                }}
              />
            )}
          </span>
          Drive
        </button>

        <button
          className={`rail-btn ${tab === "log" ? "active" : ""}`}
          onClick={() => setTab("log")}
          title="Listening Log (H)"
        >
          <span className="rail-pill">
            <History size={20} />
          </span>
          Log
        </button>

        <button
          className={`rail-btn ${tab === "settings" ? "active" : ""}`}
          onClick={() => setTab("settings")}
          title={
            updateInfo?.updateAvailable
              ? `Settings — Update v${updateInfo.latestVersion} available`
              : "Settings"
          }
        >
          <span className="rail-pill" style={{ position: "relative" }}>
            <Settings size={20} />
            {updateInfo?.updateAvailable && (
              <span
                style={{
                  position: "absolute",
                  top: 4,
                  right: 10,
                  width: 7,
                  height: 7,
                  borderRadius: "50%",
                  background: "var(--accent)",
                  boxShadow: "0 0 0 2px var(--bg-rail, #11131a)",
                }}
              />
            )}
          </span>
          Settings
        </button>

        <div className="rail-spacer" />

        <button
          className="rail-btn"
          onClick={() => setQueueOpen(true)}
          title="Up Next Queue (Q)"
        >
          <span className="rail-pill">
            <ListMusic size={19} />
          </span>
          Queue
        </button>

        <button className="rail-btn" onClick={cycleTheme} title={`Theme: ${settings.theme}`}>
          <span className="rail-pill">
            {settings.theme === "light" ? <Sun size={18} /> : <Moon size={18} />}
          </span>
          {settings.theme}
        </button>
      </aside>

      {/* Main Content Workspace */}
      <main className={`main-area ${tab === "nowPlaying" ? "no-pad" : ""}`}>
        {updateInfo?.updateAvailable && !updateBannerDismissed && (
          <div
            className="scan-banner"
            style={{
              margin: tab === "nowPlaying" ? "12px 16px 0" : "0 0 14px",
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 12,
              flexWrap: "wrap",
            }}
          >
            <div style={{ minWidth: 200 }}>
              <div style={{ fontWeight: 700, fontSize: 13.5 }}>
                Update available: Symphotific v{updateInfo.latestVersion} (current: v{updateInfo.currentVersion})
              </div>
              {updateProgress && (
                <div className="track-sub" style={{ marginTop: 2 }}>
                  Downloading {updateProgress.fileName}:{" "}
                  {formatFileSize(updateProgress.downloadedBytes)}
                  {updateProgress.totalBytes > 0
                    ? ` / ${formatFileSize(updateProgress.totalBytes)}`
                    : ""}
                </div>
              )}
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <button
                className="pill-btn primary sm"
                disabled={installingUpdate}
                onClick={handleInstallUpdate}
              >
                {installingUpdate ? "Updating..." : "Update Now"}
              </button>
              <button
                className="pill-btn sm"
                onClick={() => setUpdateBannerDismissed(true)}
              >
                Dismiss
              </button>
            </div>
          </div>
        )}
        {tab === "home" && (
          <HomeView
            tracks={tracks}
            playlists={playlists}
            homeLayout={settings.homeLayout || DEFAULT_SETTINGS.homeLayout}
            currentTrack={currentTrack}
            playback={playback}
            scanning={scanning}
            scanProgress={scanProgress}
            onUpdateHomeLayout={(nextLayout: HomeLayoutSettings) =>
              handleUpdateSettings({ ...settings, homeLayout: nextLayout })
            }
            onPlayList={playFromList}
            onOpenAlbum={(album) => {
              setSelectedAlbum(album);
              setLibrarySubTab("albums");
              setTab("library");
            }}
            onOpenPlaylist={(playlistId) => {
              setSelectedPlaylistId(playlistId);
              setLibrarySubTab("playlists");
              setTab("library");
            }}
            onPlayPlaylist={handlePlayPlaylist}
            onPickPlaylistCover={handlePickPlaylistCover}
            onOpenAudioCenter={() => setTab("audio")}
            onRescan={() => handleScan()}
            onToggleFavorite={handleToggleFavorite}
          />
        )}

        {tab === "library" && (
          <LibraryView
            tracks={tracks}
            playlists={playlists}
            currentTrack={currentTrack}
            subTab={librarySubTab}
            selectedAlbum={selectedAlbum}
            selectedArtist={selectedArtist}
            selectedPlaylistId={selectedPlaylistId}
            scanning={scanning}
            onChangeSubTab={(st) => {
              setSelectedAlbum(null);
              setSelectedArtist(null);
              setSelectedPlaylistId(null);
              setLibrarySubTab(st);
            }}
            onSelectAlbum={setSelectedAlbum}
            onSelectArtist={setSelectedArtist}
            onSelectPlaylist={setSelectedPlaylistId}
            onPlayList={playFromList}
            onPlayNext={handlePlayNext}
            onAddToQueue={handleAddToQueue}
            onToggleFavorite={handleToggleFavorite}
            onOpenTrackInfo={setInspectTrack}
            onCreatePlaylist={handleCreatePlaylist}
            onDeletePlaylist={handleDeletePlaylist}
            onRenamePlaylist={handleRenamePlaylist}
            onPickPlaylistCover={handlePickPlaylistCover}
            onResetPlaylistCover={handleResetPlaylistCover}
            onAddTracksToPlaylist={handleAddTracksToPlaylist}
            onRemoveFromPlaylist={handleRemoveFromPlaylist}
            onRescan={() => handleScan()}
          />
        )}

        {tab === "nowPlaying" && (
          <NowPlayingView
            track={currentTrack}
            playback={playback}
            lyrics={lyrics}
            loadingLyrics={loadingLyrics}
            lyricsOffsetMs={lyricsOffsetMs}
            lyricsFontSize={settings.lyricsFontSize}
            lyricsCenterAlign={settings.lyricsCenterAlign}
            shuffle={shuffle}
            repeatMode={repeatMode}
            sleepRemainingSec={sleepRemainingSec}
            spotifyCanvas={settings.spotifyCanvas || DEFAULT_SETTINGS.spotifyCanvas}
            trackVisual={trackVisual}
            onUpdateSpotifyCanvas={(nextCanvas) =>
              handleUpdateSettings({ ...settings, spotifyCanvas: nextCanvas })
            }
            onPickTrackCanvas={handlePickTrackCanvas}
            onClearTrackCanvas={handleClearTrackCanvas}
            onTogglePause={() => invoke("toggle_pause")}
            onPrev={handlePrev}
            onNext={() => handleNext(false)}
            onSeek={(ms) => invoke("seek_to", { positionMs: ms })}
            onToggleShuffle={() => setShuffle((s) => !s)}
            onCycleRepeat={() =>
              setRepeatMode((r) => (r === "off" ? "all" : r === "all" ? "one" : "off"))
            }
            onToggleFavorite={handleToggleFavorite}
            onSetVolume={(volume) => invoke("set_volume", { volume })}
            onToggleMute={() => invoke("toggle_mute")}
            onOpenQueue={() => setQueueOpen(true)}
            onOpenSignalPath={() => setSignalPathOpen(true)}
            onOpenTrackInfo={setInspectTrack}
            onOffsetChange={handleLyricsOffsetChange}
            onFetchOnlineLyrics={handleFetchOnlineLyrics}
            aiLyricsLoading={aiLyricsLoading}
            showRomanization={Boolean(
              settings.gemini?.enabled && settings.gemini?.showRomanization
            )}
            showTranslation={Boolean(
              settings.gemini?.enabled && settings.gemini?.showTranslation
            )}
            hasGeminiKey={Boolean(settings.gemini?.apiKey?.trim())}
            onGenerateAiLyrics={handleGenerateAiLyrics}
            onToggleLyricsAlign={() =>
              handleUpdateSettings({
                ...settings,
                lyricsCenterAlign: !settings.lyricsCenterAlign,
              })
            }
            onSetSleepTimer={(mins) => {
              setSleepRemainingSec(mins === null ? null : mins * 60);
              showToast(mins ? `Sleep timer set for ${mins} minutes` : "Sleep timer cancelled");
            }}
          />
        )}

        {tab === "audio" && (
          <AudioDacCenter
            playback={playback}
            currentTrack={currentTrack}
            devices={devices}
            pipewire={pipewire}
            refreshingDevices={refreshingDevices}
            onRefreshDevices={refreshDevices}
            onSelectDevice={async (deviceId) => {
              await invoke("set_audio_device", { deviceId });
              showToast(`Audio output set to ${deviceId}`);
            }}
            onToggleBitPerfect={async (enabled) => {
              await invoke("set_bit_perfect", { enabled });
              setSettings((s) => ({ ...s, bitPerfect: enabled }));
              showToast(enabled ? "Bit-Perfect Mode Enabled" : "Software Mixer & EQ Unlocked");
            }}
            onTogglePipeWireAutoRate={async (enabled) => {
              await invoke("set_pipewire_auto_rate", { enabled });
              setSettings((s) => ({ ...s, pipewireAutoRate: enabled }));
              refreshDevices();
            }}
            onInstallPipeWireConfig={async () => {
              try {
                const updated = await invoke<PipeWireStatus>("install_pipewire_bitperfect");
                setPipewire(updated);
                showToast("PipeWire multi-rate config installed! Restart PipeWire or log in again to persist.");
              } catch (e) {
                showToast(`Failed to write PipeWire config: ${e}`);
              }
            }}
            onToggleGapless={async (enabled) => {
              await invoke("set_gapless", { enabled });
              setSettings((s) => ({ ...s, gapless: enabled }));
            }}
            onSetVolume={(volume) => invoke("set_volume", { volume })}
            onToggleMute={() => invoke("toggle_mute")}
            onSetReplayGain={async (mode) => {
              await invoke("set_replaygain", { mode });
              setSettings((s) => ({ ...s, replaygainMode: mode }));
            }}
            onSetSpeed={(speed) => invoke("set_playback_speed", { speed })}
            onUpdateEq={async (eq: EqualizerSettings) => {
              await invoke("set_equalizer", { eq });
              setSettings((s) => ({ ...s, eq }));
            }}
          />
        )}

        {tab === "drive" && (
          <GoogleDriveView
            settings={settings}
            status={gdriveStatus}
            downloadProgress={gdriveProgress}
            currentTrack={currentTrack}
            playlists={playlists}
            syncingDrive={syncingDriveLog}
            onSignedIn={handleGoogleSignedIn}
            onStatusChange={setGdriveStatus}
            onPlayDriveItems={handlePlayDriveItems}
            onAddDriveItemsToQueue={handleAddDriveItemsToQueue}
            onAddDriveFolderToPlaylist={handleAddDriveFolderToPlaylist}
            onAddDriveItemsToPlaylist={handleAddDriveItemsToPlaylist}
            onSyncLog={handleSyncDriveLog}
            onRestoreLog={handleRestoreFromDrive}
            onShowToast={showToast}
          />
        )}

        {tab === "log" && (
          <ListeningLogView
            entries={listeningLog}
            loading={loadingLog}
            tracks={tracks}
            currentTrack={currentTrack}
            driveConnected={Boolean(gdriveStatus?.connected)}
            driveEmail={gdriveStatus?.userEmail ?? null}
            lastSyncedAt={gdriveStatus?.lastBackupAt ?? null}
            syncingDrive={syncingDriveLog}
            autoSyncEnabled={Boolean(settings.gdrive?.autoBackupLog)}
            onRefresh={refreshListeningLog}
            onPlayEntry={handlePlayLogEntry}
            onDeleteEntry={handleDeleteLogEntry}
            onClearAll={handleClearListeningLog}
            onExport={handleExportListeningLog}
            onSyncWithDrive={handleSyncDriveLog}
            onRestoreFromDrive={handleRestoreFromDrive}
            onOpenDrive={() => setTab("drive")}
          />
        )}

        {tab === "settings" && (
          <SettingsView
            settings={settings}
            trackCount={tracks.length}
            scanning={scanning}
            scanProgress={scanProgress}
            gdriveStatus={gdriveStatus}
            syncingDrive={syncingDriveLog}
            updateInfo={updateInfo}
            checkingUpdates={checkingUpdates}
            installingUpdate={installingUpdate}
            updateProgress={updateProgress}
            onCheckForUpdates={() => handleCheckForUpdates(false)}
            onInstallUpdate={handleInstallUpdate}
            onSyncDriveLog={handleSyncDriveLog}
            onGoogleSignedIn={handleGoogleSignedIn}
            onGoogleSignOut={handleGoogleSignOut}
            onOpenDrive={() => setTab("drive")}
            onUpdateSettings={handleUpdateSettings}
            onRefreshSettings={async () => {
              const latest = await invoke<AppSettings>("get_settings");
              setSettings(latest);
            }}
            onUploadAppIcon={async () => {
              try {
                const nextIcon = await invoke<string | null>("pick_and_set_custom_app_icon");
                if (nextIcon) {
                  setSettings((s) => ({ ...s, customAppIcon: nextIcon }));
                  showToast("Custom app icon updated");
                  scheduleAutoSyncProfile();
                }
              } catch (e) {
                showToast(`Failed updating app icon: ${e}`);
              }
            }}
            onResetAppIcon={async () => {
              try {
                await invoke("reset_custom_app_icon");
                setSettings((s) => ({ ...s, customAppIcon: null }));
                showToast("Restored default Symphotific icon");
                scheduleAutoSyncProfile();
              } catch (e) {
                showToast(`Failed resetting app icon: ${e}`);
              }
            }}
            onScanDirs={(dirs) => handleScan(dirs)}
          />
        )}
      </main>

      {/* Expressive Persistent Mini-Player */}
      {tab !== "nowPlaying" && currentTrack && (
        <footer className="mini-player">
          <div className="mini-progress-bar">
            <div className="mini-progress-fill" style={{ width: `${miniProgressPct}%` }} />
          </div>

          <div
            className="mini-track-info"
            onClick={() => setTab("nowPlaying")}
            title="Open Now Playing & Synced Lyrics"
          >
            <div className="cover-thumb">
              {currentTrack.coverPath ? (
                <img src={convertFileSrc(currentTrack.coverPath)} alt="" />
              ) : (
                <Disc3 size={20} color="var(--text-muted)" />
              )}
            </div>
            <div style={{ minWidth: 0 }}>
              <div className="track-title">{currentTrack.title}</div>
              <div className="track-sub">
                {currentTrack.artist} • {formatAudioSpec(currentTrack)}
              </div>
            </div>
          </div>

          <div className="controls-row">
            <button
              className={`icon-btn sm ${currentTrack.isFavorite ? "fav" : ""}`}
              title="Favorite"
              onClick={() => handleToggleFavorite(currentTrack.path)}
            >
              <Heart size={16} fill={currentTrack.isFavorite ? "currentColor" : "none"} />
            </button>
            <button className="icon-btn sm" onClick={handlePrev} title="Previous">
              <SkipBack size={18} />
            </button>
            <button
              className={`play-btn mini ${isPlayingActive ? "playing" : ""}`}
              onClick={() => invoke("toggle_pause")}
              title={isPlayingActive ? "Pause" : "Play"}
            >
              {isPlayingActive ? (
                <Pause size={18} fill="currentColor" />
              ) : (
                <Play size={18} fill="currentColor" style={{ marginLeft: 1 }} />
              )}
            </button>
            <button className="icon-btn sm" onClick={() => handleNext(false)} title="Next">
              <SkipForward size={18} />
            </button>
          </div>

          <div className="mini-right-tools">
            <button
              className="signal-pill-btn sm"
              onClick={() => setSignalPathOpen(true)}
              title={playback.signalPath.summary}
            >
              <ShieldCheck
                size={13}
                color={
                  playback.signalPath.status === "bit-perfect"
                    ? "#34d399"
                    : playback.signalPath.status === "resampled"
                      ? "#fbbf24"
                      : "var(--accent)"
                }
              />
              <span>
                {playback.signalPath.status === "bit-perfect"
                  ? "Bit-Perfect"
                  : playback.signalPath.status === "resampled"
                    ? "Resampled"
                    : playback.bitPerfect
                      ? "Lossless"
                      : "DSP"}
              </span>
            </button>

            <button
              className="icon-btn sm"
              title="Up Next Queue"
              onClick={() => setQueueOpen(true)}
            >
              <ListMusic size={17} />
            </button>
          </div>
        </footer>
      )}

      {/* Drawers, Modals & Toasts */}
      <QueueDrawer
        open={queueOpen}
        queue={queue}
        currentIdx={queueIdx}
        onClose={() => setQueueOpen(false)}
        onJump={(i) => {
          setQueueIdx(i);
          playTrackNow(queue[i], queue, i);
        }}
        onRemove={(i) => {
          setQueue((prev) => prev.filter((_, idx) => idx !== i));
          setQueueVersion((v) => v + 1);
          if (i < queueIdx) setQueueIdx((idx) => idx - 1);
          else if (i === queueIdx) setQueueIdx((idx) => Math.min(idx, queue.length - 2));
        }}
        onMove={(from, to) => {
          if (to < 0 || to >= queue.length) return;
          setQueue((prev) => {
            const copy = [...prev];
            const [item] = copy.splice(from, 1);
            copy.splice(to, 0, item);
            return copy;
          });
          setQueueVersion((v) => v + 1);
          if (from === queueIdx) setQueueIdx(to);
          else if (from < queueIdx && to >= queueIdx) setQueueIdx((idx) => idx - 1);
          else if (from > queueIdx && to <= queueIdx) setQueueIdx((idx) => idx + 1);
        }}
        onClear={() => {
          preloadRunIdRef.current++;
          setQueue([]);
          setQueueVersion((v) => v + 1);
          setQueueIdx(-1);
          invoke("stop_playback").catch(() => {});
        }}
        onSaveAsPlaylist={handleSaveQueueAsPlaylist}
      />

      <SignalPathModal
        open={signalPathOpen}
        playback={playback}
        track={currentTrack}
        onClose={() => setSignalPathOpen(false)}
        onOpenAudioCenter={() => setTab("audio")}
      />

      <TrackInfoModal track={inspectTrack} onClose={() => setInspectTrack(null)} />

      {toast && <div className="toast-pill">{toast}</div>}
    </div>
  );
}
