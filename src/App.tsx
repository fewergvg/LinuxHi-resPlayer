import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AppSettings,
  AudioDevice,
  EqualizerSettings,
  LibrarySubTab,
  LyricsPayload,
  NavTab,
  PipeWireStatus,
  PlaybackState,
  Playlist,
  RepeatMode,
  ScanProgress,
  Track,
} from "./types";
import { applyMaterialYouPalette, formatAudioSpec } from "./utils";
import { HomeView } from "./components/HomeView";
import { LibraryView } from "./components/LibraryView";
import { NowPlayingView } from "./components/NowPlayingView";
import { AudioDacCenter } from "./components/AudioDacCenter";
import { SettingsView } from "./components/SettingsView";
import { QueueDrawer } from "./components/QueueDrawer";
import { SignalPathModal } from "./components/SignalPathModal";
import { TrackInfoModal } from "./components/TrackInfoModal";
import {
  Disc3,
  Headphones,
  Heart,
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
  Sparkles,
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
};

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

  const [queueOpen, setQueueOpen] = useState(false);
  const [signalPathOpen, setSignalPathOpen] = useState(false);
  const [inspectTrack, setInspectTrack] = useState<Track | null>(null);
  const [sleepRemainingSec, setSleepRemainingSec] = useState<number | null>(null);
  const [toast, setToast] = useState<string | null>(null);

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
  tracksRef.current = tracks;
  queueRef.current = queue;
  queueIdxRef.current = queueIdx;
  shuffleRef.current = shuffle;
  repeatRef.current = repeatMode;
  playbackRef.current = playback;
  settingsRef.current = settings;
  activeTrackPathRef.current = currentTrack?.path ?? null;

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
      invoke("set_next_track", {
        path: nextTrack?.path ?? null,
        sampleRate: nextTrack?.sampleRate ?? null,
        bitDepth: nextTrack?.bitDepth ?? null,
        format: nextTrack?.format ?? null,
      }).catch(() => {});
    },
    []
  );

  const playTrackNow = useCallback(
    async (track: Track, q: Track[], idx: number) => {
      try {
        await invoke("play_track", {
          path: track.path,
          sampleRate: track.sampleRate,
          bitDepth: track.bitDepth,
          format: track.format,
        });
        // Update local play count optimistically
        const now = Math.floor(Date.now() / 1000);
        setTracks((prev) =>
          prev.map((t) =>
            t.path === track.path ? { ...t, playCount: t.playCount + 1, lastPlayed: now } : t
          )
        );
        notifyTrackStarted(track);
        syncGaplessNext(q, idx, shuffleRef.current, repeatRef.current);
      } catch (e) {
        showToast(`Playback failed: ${e}`);
      }
    },
    [notifyTrackStarted, showToast, syncGaplessNext]
  );

  const playFromList = useCallback(
    async (list: Track[], index: number) => {
      if (index < 0 || index >= list.length) return;
      setQueue(list);
      setQueueIdx(index);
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
      const [loadedSettings, cachedTracks, loadedPlaylists, devs, pw, pb] = await Promise.all([
        invoke<AppSettings>("get_settings"),
        invoke<Track[]>("get_library"),
        invoke<Playlist[]>("get_playlists"),
        invoke<AudioDevice[]>("get_audio_devices"),
        invoke<PipeWireStatus>("get_pipewire_status"),
        invoke<PlaybackState>("get_playback_state"),
      ]);
      if (!active) return;
      setSettings(loadedSettings);
      setPlaylists(loadedPlaylists);
      setDevices(devs);
      setPipewire(pw);
      setPlayback(pb);

      if (loadedSettings.lastfm?.enabled && loadedSettings.lastfm?.sessionKey) {
        invoke("lastfm_flush_pending").catch(() => {});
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
          invoke("record_play", { path: nextPath }).catch(() => {});
          if (q[nextIdx]) {
            notifyTrackStarted(q[nextIdx]);
          }
          syncGaplessNext(q, nextIdx, shuffleRef.current, repeatRef.current);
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
      } else {
        unlisteners.push(u1, u2, u3, u4, u5, u6, u7, u8, u9);
      }
    })();

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  }, [handleNext, handlePrev, notifyTrackStarted, playFromList, playTrackNow, syncGaplessNext]);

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
    } catch (e) {
      showToast(`Error: ${e}`);
    }
  };

  const handleUpdateSettings = async (next: AppSettings) => {
    setSettings(next);
    try {
      await invoke("save_settings", { settings: next });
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
    showToast(`Queued "${track.title}" to play next`);
  };

  const handleAddToQueue = (items: Track[]) => {
    setQueue((prev) => [...prev, ...items]);
    showToast(`Added ${items.length} track${items.length === 1 ? "" : "s"} to queue`);
  };

  const handleCreatePlaylist = async (name: string) => {
    try {
      await invoke("create_playlist", { name, description: "" });
      const updated = await invoke<Playlist[]>("get_playlists");
      setPlaylists(updated);
      showToast(`Created playlist "${name}"`);
    } catch (e) {
      showToast(`Error: ${e}`);
    }
  };

  const handleDeletePlaylist = async (id: number) => {
    await invoke("delete_playlist", { id });
    setPlaylists(await invoke<Playlist[]>("get_playlists"));
    showToast("Playlist deleted");
  };

  const handleAddTracksToPlaylist = async (playlistId: number, paths: string[]) => {
    await invoke("add_tracks_to_playlist", { playlistId, paths });
    setPlaylists(await invoke<Playlist[]>("get_playlists"));
    showToast("Added to playlist");
  };

  const handleRemoveFromPlaylist = async (playlistId: number, path: string) => {
    await invoke("remove_track_from_playlist", { playlistId, path });
    setPlaylists(await invoke<Playlist[]>("get_playlists"));
  };

  const handleSaveQueueAsPlaylist = async (name: string) => {
    try {
      const created = await invoke<Playlist>("create_playlist", { name, description: "" });
      await invoke("add_tracks_to_playlist", {
        playlistId: created.id,
        paths: queue.map((t) => t.path),
      });
      setPlaylists(await invoke<Playlist[]>("get_playlists"));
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
          title="ArchiveTune Linux"
          onClick={() => setTab("home")}
        >
          <Sparkles size={20} />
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
          className={`rail-btn ${tab === "settings" ? "active" : ""}`}
          onClick={() => setTab("settings")}
        >
          <span className="rail-pill">
            <Settings size={20} />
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
        {tab === "home" && (
          <HomeView
            tracks={tracks}
            currentTrack={currentTrack}
            playback={playback}
            scanning={scanning}
            scanProgress={scanProgress}
            onPlayList={playFromList}
            onOpenAlbum={(album) => {
              setSelectedAlbum(album);
              setLibrarySubTab("albums");
              setTab("library");
            }}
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

        {tab === "settings" && (
          <SettingsView
            settings={settings}
            trackCount={tracks.length}
            scanning={scanning}
            scanProgress={scanProgress}
            onUpdateSettings={handleUpdateSettings}
            onRefreshSettings={async () => {
              const latest = await invoke<AppSettings>("get_settings");
              setSettings(latest);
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
          if (from === queueIdx) setQueueIdx(to);
          else if (from < queueIdx && to >= queueIdx) setQueueIdx((idx) => idx - 1);
          else if (from > queueIdx && to <= queueIdx) setQueueIdx((idx) => idx + 1);
        }}
        onClear={() => {
          setQueue([]);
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
