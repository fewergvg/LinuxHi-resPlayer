import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  LyricsPayload,
  PlaybackState,
  RepeatMode,
  SpotifyCanvasSettings,
  SpotifyCanvasStyle,
  SpotifyTrackVisual,
  Track,
} from "../types";
import { formatAudioSpec, formatTime, isHiResTrack } from "../utils";
import { AudioCanvas } from "./AudioCanvas";
import { SyncedLyrics } from "./SyncedLyrics";
import {
  Check,
  ChevronDown,
  Disc3,
  ExternalLink,
  Film,
  Heart,
  Info,
  ListMusic,
  Lock,
  Maximize2,
  Minimize2,
  Pause,
  Play,
  Repeat,
  Repeat1,
  ShieldCheck,
  Shuffle,
  SkipBack,
  SkipForward,
  Sparkles,
  Timer,
  Trash2,
  Volume2,
  VolumeX,
} from "lucide-react";

interface Props {
  track: Track | null;
  playback: PlaybackState;
  lyrics: LyricsPayload | null;
  loadingLyrics: boolean;
  lyricsOffsetMs: number;
  lyricsFontSize: number;
  lyricsCenterAlign: boolean;
  shuffle: boolean;
  repeatMode: RepeatMode;
  sleepRemainingSec: number | null;
  spotifyCanvas: SpotifyCanvasSettings;
  trackVisual: SpotifyTrackVisual | null;
  onUpdateSpotifyCanvas: (next: SpotifyCanvasSettings) => void;
  onPickTrackCanvas: () => void;
  onClearTrackCanvas: () => void;
  onTogglePause: () => void;
  onPrev: () => void;
  onNext: () => void;
  onSeek: (ms: number) => void;
  onToggleShuffle: () => void;
  onCycleRepeat: () => void;
  onToggleFavorite: (path: string) => void;
  onSetVolume: (v: number) => void;
  onToggleMute: () => void;
  onOpenQueue: () => void;
  onOpenSignalPath: () => void;
  onOpenTrackInfo: (t: Track) => void;
  onOffsetChange: (ms: number) => void;
  onFetchOnlineLyrics: () => void;
  aiLyricsLoading: boolean;
  showRomanization: boolean;
  showTranslation: boolean;
  hasGeminiKey: boolean;
  onGenerateAiLyrics: (force?: boolean) => void;
  onToggleLyricsAlign: () => void;
  onSetSleepTimer: (minutes: number | null) => void;
}

const CANVAS_STYLES: { id: SpotifyCanvasStyle; label: string }[] = [
  { id: "aurora", label: "Aurora" },
  { id: "visualizer", label: "Visualizer" },
  { id: "spotify-backdrop", label: "Backdrop" },
  { id: "vinyl-pulse", label: "Pulse" },
  { id: "minimal", label: "Minimal" },
];

export function NowPlayingView({
  track,
  playback,
  lyrics,
  loadingLyrics,
  lyricsOffsetMs,
  lyricsFontSize,
  lyricsCenterAlign,
  shuffle,
  repeatMode,
  sleepRemainingSec,
  spotifyCanvas,
  trackVisual,
  onUpdateSpotifyCanvas,
  onPickTrackCanvas,
  onClearTrackCanvas,
  onTogglePause,
  onPrev,
  onNext,
  onSeek,
  onToggleShuffle,
  onCycleRepeat,
  onToggleFavorite,
  onSetVolume,
  onToggleMute,
  onOpenQueue,
  onOpenSignalPath,
  onOpenTrackInfo,
  onOffsetChange,
  onFetchOnlineLyrics,
  aiLyricsLoading,
  showRomanization,
  showTranslation,
  hasGeminiKey,
  onGenerateAiLyrics,
  onToggleLyricsAlign,
  onSetSleepTimer,
}: Props) {
  const [draggingPos, setDraggingPos] = useState<number | null>(null);
  const [showSleepMenu, setShowSleepMenu] = useState(false);
  const [showCanvasStyleMenu, setShowCanvasStyleMenu] = useState(false);
  const [canvasFullscreen, setCanvasFullscreen] = useState(false);
  const canvasMenuRef = useRef<HTMLDivElement | null>(null);

  const durationMs = Math.max(1, playback.durationMs || track?.durationMs || 1);
  const displayPos = draggingPos !== null ? draggingPos : playback.positionMs;
  const progressPct = Math.min(100, Math.max(0, (displayPos / durationMs) * 100));

  useEffect(() => {
    setDraggingPos(null);
  }, [track?.path]);

  useEffect(() => {
    if (!showCanvasStyleMenu) return;
    const onPointerDown = (e: MouseEvent) => {
      if (canvasMenuRef.current && !canvasMenuRef.current.contains(e.target as Node)) {
        setShowCanvasStyleMenu(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    return () => window.removeEventListener("mousedown", onPointerDown);
  }, [showCanvasStyleMenu]);

  const sp = playback.signalPath;
  const spColor =
    sp.status === "bit-perfect"
      ? "#34d399"
      : sp.status === "lossless"
        ? "#38bdf8"
        : sp.status === "dsp"
          ? "#c084fc"
          : sp.status === "resampled"
            ? "#fbbf24"
            : "var(--text-muted)";

  const isPlayingActive = playback.playing && !playback.paused;

  const activeLyricLine = useMemo(() => {
    if (!lyrics?.synced || !lyrics.lines.length) return null;
    const pos = playback.positionMs + lyricsOffsetMs;
    for (let i = lyrics.lines.length - 1; i >= 0; i--) {
      if (pos + 120 >= lyrics.lines[i].timeMs) {
        return lyrics.lines[i];
      }
    }
    return null;
  }, [lyrics, playback.positionMs, lyricsOffsetMs]);

  const displayArtUrl = useMemo(() => {
    if (
      spotifyCanvas.enabled &&
      spotifyCanvas.preferSpotifyArt &&
      trackVisual?.matched &&
      !track?.coverPath
    ) {
      return trackVisual.albumArtUrl || trackVisual.artistImageUrl || null;
    }
    return track?.coverPath ? convertFileSrc(track.coverPath) : trackVisual?.albumArtUrl || null;
  }, [spotifyCanvas, trackVisual, track?.coverPath]);

  const hasCustomCanvas = Boolean(trackVisual?.customCanvasPath);

  return (
    <div className={`now-playing-shell ${canvasFullscreen ? "canvas-theater" : ""}`}>
      {spotifyCanvas.enabled ? (
        <AudioCanvas
          track={track}
          visual={trackVisual}
          settings={spotifyCanvas}
          isPlaying={isPlayingActive}
          positionMs={playback.positionMs}
          fullscreen={canvasFullscreen}
        />
      ) : (
        track?.coverPath && (
          <div
            className="np-ambient-bg"
            style={{ backgroundImage: `url("${convertFileSrc(track.coverPath)}")` }}
          />
        )
      )}

      {canvasFullscreen ? (
        <div className="canvas-fullscreen-overlay">
          <div className="canvas-fullscreen-top">
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <span className="badge accent">
                <Sparkles size={12} /> Audio Canvas
              </span>
              {trackVisual?.matched && (
                <span className="badge lossless">
                  Spotify Match
                  {trackVisual.tempo ? ` • ${Math.round(trackVisual.tempo)} BPM` : ""}
                </span>
              )}
              {hasCustomCanvas && <span className="badge hires">Custom Loop</span>}
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              {track && (
                <button className="pill-btn sm" onClick={onPickTrackCanvas}>
                  <Film size={14} />
                  {hasCustomCanvas ? "Change Media" : "Custom Loop"}
                </button>
              )}
              <button
                className="pill-btn sm primary"
                onClick={() => setCanvasFullscreen(false)}
              >
                <Minimize2 size={14} />
                Exit Fullscreen
              </button>
            </div>
          </div>

          <div className="canvas-fullscreen-center">
            <div className={`np-cover canvas-hero ${isPlayingActive ? "playing" : "paused"}`}>
              {displayArtUrl ? (
                <img src={displayArtUrl} alt={track?.album || ""} />
              ) : (
                <Disc3 size={92} color="var(--text-muted)" />
              )}
            </div>
            <div className="canvas-fullscreen-meta">
              <div className="np-title" style={{ fontSize: 30, textAlign: "center" }}>
                {track?.title || "Nothing Playing"}
              </div>
              <div className="np-artist" style={{ fontSize: 16, textAlign: "center" }}>
                {track ? `${track.artist} — ${track.album}` : ""}
              </div>
              {activeLyricLine && (
                <div className="canvas-live-lyric">
                  <div>{activeLyricLine.text}</div>
                  {showTranslation && activeLyricLine.translation && (
                    <div className="canvas-live-lyric-sub">{activeLyricLine.translation}</div>
                  )}
                </div>
              )}
            </div>
          </div>

          <div className="canvas-fullscreen-bottom">
            <div className="seek-wrap">
              <div className="seek-track-outer">
                <div className="seek-track-fill" style={{ width: `${progressPct}%` }} />
                <input
                  type="range"
                  className="seek-slider"
                  min={0}
                  max={durationMs}
                  value={displayPos}
                  onChange={(e) => setDraggingPos(Number(e.target.value))}
                  onMouseUp={() => {
                    if (draggingPos !== null) {
                      onSeek(draggingPos);
                      setDraggingPos(null);
                    }
                  }}
                />
              </div>
              <div className="time-row">
                <span>{formatTime(displayPos)}</span>
                <span>-{formatTime(Math.max(0, durationMs - displayPos))}</span>
              </div>
            </div>
            <div className="controls-row">
              <button
                className={`icon-btn ${shuffle ? "active" : ""}`}
                onClick={onToggleShuffle}
              >
                <Shuffle size={18} />
              </button>
              <button className="icon-btn" onClick={onPrev}>
                <SkipBack size={22} />
              </button>
              <button
                className={`play-btn expressive ${isPlayingActive ? "playing" : ""}`}
                onClick={onTogglePause}
              >
                {isPlayingActive ? (
                  <Pause size={26} fill="currentColor" />
                ) : (
                  <Play size={26} fill="currentColor" style={{ marginLeft: 2 }} />
                )}
              </button>
              <button className="icon-btn" onClick={onNext}>
                <SkipForward size={22} />
              </button>
              <button
                className={`icon-btn ${repeatMode !== "off" ? "active" : ""}`}
                onClick={onCycleRepeat}
              >
                {repeatMode === "one" ? <Repeat1 size={18} /> : <Repeat size={18} />}
              </button>
            </div>
          </div>
        </div>
      ) : (
        <div className="now-playing-grid">
          <div className="np-left">
            <div className={`np-cover ${isPlayingActive ? "playing" : "paused"}`}>
              {displayArtUrl ? (
                <img src={displayArtUrl} alt={track?.album || ""} />
              ) : (
                <Disc3 size={84} color="var(--text-muted)" />
              )}
            </div>

            <div className="np-meta-bar">
              <div style={{ minWidth: 0, flex: 1 }}>
                <div className="np-title">{track?.title || "Nothing Playing"}</div>
                <div className="np-artist">
                  {track ? `${track.artist} — ${track.album}` : "Pick a lossless track from your library"}
                </div>
              </div>
              {track && (
                <div style={{ display: "flex", gap: 6 }}>
                  <button
                    className={`icon-btn sm ${track.isFavorite ? "fav" : ""}`}
                    title={track.isFavorite ? "Remove from Favorites" : "Add to Favorites"}
                    onClick={() => onToggleFavorite(track.path)}
                  >
                    <Heart size={18} fill={track.isFavorite ? "currentColor" : "none"} />
                  </button>
                  <button
                    className="icon-btn sm"
                    title="Track technical metadata"
                    onClick={() => onOpenTrackInfo(track)}
                  >
                    <Info size={18} />
                  </button>
                </div>
              )}
            </div>

            {/* Interactive Audiophile Spec & Signal Path Badges */}
            {track && (
              <div className="np-badges-row">
                {isHiResTrack(track) && <span className="badge hires">HI-RES</span>}
                <span className="badge accent">
                  {formatAudioSpec(track)}
                  {track.bitrateKbps ? ` • ${track.bitrateKbps} kbps` : ""}
                </span>
                <button
                  className="signal-pill-btn"
                  onClick={onOpenSignalPath}
                  title="Inspect live audiophile signal path"
                >
                  <span className="signal-dot sm" style={{ background: spColor }} />
                  <ShieldCheck size={13} color={spColor} />
                  <span style={{ color: spColor }}>
                    {sp.status === "bit-perfect"
                      ? "BIT-PERFECT"
                      : sp.status === "lossless"
                        ? "LOSSLESS"
                        : sp.status === "resampled"
                          ? "RESAMPLED"
                          : sp.status === "dsp"
                            ? "DSP"
                            : "SIGNAL PATH"}
                  </span>
                </button>
              </div>
            )}

            {/* Audio Canvas Control Strip */}
            <div className="canvas-control-strip">
              <button
                className={`pill-btn sm ${spotifyCanvas.enabled ? "primary" : ""}`}
                onClick={() =>
                  onUpdateSpotifyCanvas({
                    ...spotifyCanvas,
                    enabled: !spotifyCanvas.enabled,
                  })
                }
                title="Toggle animated Audio Canvas background & visualizer"
              >
                <Sparkles size={13} />
                Canvas {spotifyCanvas.enabled ? "On" : "Off"}
              </button>

              {spotifyCanvas.enabled && (
                <>
                  <div className="canvas-style-dropdown" ref={canvasMenuRef}>
                    <button
                      type="button"
                      className="pill-btn sm canvas-style-trigger"
                      aria-expanded={showCanvasStyleMenu}
                      onClick={() => setShowCanvasStyleMenu((v) => !v)}
                      title="Canvas Visual Mode"
                    >
                      <span>
                        {CANVAS_STYLES.find((st) => st.id === spotifyCanvas.style)?.label || "Aurora"}
                      </span>
                      <ChevronDown size={13} />
                    </button>

                    {showCanvasStyleMenu && (
                      <div className="popover-menu canvas-style-menu" role="listbox">
                        <div className="popover-title">Canvas Style</div>
                        {CANVAS_STYLES.map((st) => {
                          const selected = spotifyCanvas.style === st.id;
                          return (
                            <button
                              key={st.id}
                              type="button"
                              role="option"
                              aria-selected={selected}
                              className={`popover-item ${selected ? "active" : ""}`}
                              onClick={() => {
                                onUpdateSpotifyCanvas({
                                  ...spotifyCanvas,
                                  style: st.id,
                                });
                                setShowCanvasStyleMenu(false);
                              }}
                            >
                              <span>{st.label}</span>
                              {selected && <Check size={13} />}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  {track && (
                    <button
                      className="pill-btn sm"
                      onClick={onPickTrackCanvas}
                      title="Attach a looping .mp4, .webm, .gif, or artwork as custom Canvas for this song"
                    >
                      <Film size={13} />
                      {hasCustomCanvas ? "Change Loop" : "Custom Canvas"}
                    </button>
                  )}

                  {hasCustomCanvas && (
                    <button
                      className="icon-btn xs"
                      onClick={onClearTrackCanvas}
                      title="Remove custom track canvas"
                    >
                      <Trash2 size={13} />
                    </button>
                  )}

                  <button
                    className="icon-btn xs"
                    onClick={() => setCanvasFullscreen(true)}
                    title="Fullscreen Audio Canvas"
                  >
                    <Maximize2 size={14} />
                  </button>
                </>
              )}

              {trackVisual?.matched && trackVisual.spotifyUrl && (
                <a
                  href={trackVisual.spotifyUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="pill-btn sm"
                  style={{ textDecoration: "none" }}
                  title={
                    trackVisual.genres.length > 0
                      ? `Spotify: ${trackVisual.genres.join(", ")}`
                      : "Matched via Spotify API"
                  }
                >
                  <ExternalLink size={12} />
                  Spotify{trackVisual.tempo ? ` • ${Math.round(trackVisual.tempo)} BPM` : ""}
                </a>
              )}
            </div>

            {/* Expressive Seek Slider */}
            <div className="seek-wrap">
              <div className="seek-track-outer">
                <div className="seek-track-fill" style={{ width: `${progressPct}%` }} />
                <input
                  type="range"
                  className="seek-slider"
                  min={0}
                  max={durationMs}
                  value={displayPos}
                  onChange={(e) => setDraggingPos(Number(e.target.value))}
                  onMouseUp={() => {
                    if (draggingPos !== null) {
                      onSeek(draggingPos);
                      setDraggingPos(null);
                    }
                  }}
                  onTouchEnd={() => {
                    if (draggingPos !== null) {
                      onSeek(draggingPos);
                      setDraggingPos(null);
                    }
                  }}
                  onKeyUp={() => {
                    if (draggingPos !== null) {
                      onSeek(draggingPos);
                      setDraggingPos(null);
                    }
                  }}
                />
              </div>
              <div className="time-row">
                <span>{formatTime(displayPos)}</span>
                <span>-{formatTime(Math.max(0, durationMs - displayPos))}</span>
              </div>
            </div>

            {/* Expressive Material 3 Transport Controls */}
            <div className="controls-row">
              <button
                className={`icon-btn ${shuffle ? "active" : ""}`}
                onClick={onToggleShuffle}
                title="Shuffle"
              >
                <Shuffle size={18} />
              </button>
              <button className="icon-btn" onClick={onPrev} title="Previous">
                <SkipBack size={21} />
              </button>
              <button
                className={`play-btn expressive ${isPlayingActive ? "playing" : ""}`}
                onClick={onTogglePause}
                title={isPlayingActive ? "Pause" : "Play"}
              >
                {isPlayingActive ? (
                  <Pause size={26} fill="currentColor" />
                ) : (
                  <Play size={26} fill="currentColor" style={{ marginLeft: 2 }} />
                )}
              </button>
              <button className="icon-btn" onClick={onNext} title="Next">
                <SkipForward size={21} />
              </button>
              <button
                className={`icon-btn ${repeatMode !== "off" ? "active" : ""}`}
                onClick={onCycleRepeat}
                title={`Repeat: ${repeatMode}`}
              >
                {repeatMode === "one" ? <Repeat1 size={18} /> : <Repeat size={18} />}
              </button>
            </div>

            {/* Bottom Utility Bar: Volume / Bit-Perfect Lock, Sleep Timer, Queue */}
            <div className="np-footer-bar">
              {playback.bitPerfect ? (
                <button
                  className="bitperfect-vol-pill"
                  onClick={onOpenSignalPath}
                  title="Volume locked to 100% unity gain in Bit-Perfect mode. Use your DAC/Amp hardware volume."
                >
                  <Lock size={13} />
                  <span>DAC Hardware Volume (0 dB)</span>
                </button>
              ) : (
                <div className="np-volume-wrap">
                  <button className="icon-btn xs" onClick={onToggleMute} title="Mute">
                    {playback.muted || playback.volume === 0 ? (
                      <VolumeX size={15} />
                    ) : (
                      <Volume2 size={15} />
                    )}
                  </button>
                  <input
                    type="range"
                    className="m3-slider sm"
                    min={0}
                    max={100}
                    value={playback.muted ? 0 : playback.volume}
                    onChange={(e) => onSetVolume(Number(e.target.value))}
                  />
                  <span className="vol-pct">{Math.round(playback.volume)}%</span>
                </div>
              )}

              <div style={{ display: "flex", alignItems: "center", gap: 6, position: "relative" }}>
                <button
                  className={`icon-btn sm ${sleepRemainingSec !== null ? "active" : ""}`}
                  title="Sleep Timer"
                  onClick={() => setShowSleepMenu((v) => !v)}
                >
                  <Timer size={16} />
                </button>
                {sleepRemainingSec !== null && (
                  <span className="badge accent">{formatTime(sleepRemainingSec * 1000)}</span>
                )}

                {showSleepMenu && (
                  <div className="popover-menu">
                    <div className="popover-title">Sleep Timer</div>
                    {[15, 30, 45, 60].map((m) => (
                      <button
                        key={m}
                        className="popover-item"
                        onClick={() => {
                          onSetSleepTimer(m);
                          setShowSleepMenu(false);
                        }}
                      >
                        {m} minutes
                      </button>
                    ))}
                    {sleepRemainingSec !== null && (
                      <button
                        className="popover-item danger"
                        onClick={() => {
                          onSetSleepTimer(null);
                          setShowSleepMenu(false);
                        }}
                      >
                        Cancel timer
                      </button>
                    )}
                  </div>
                )}

                <button className="icon-btn sm" title="Up Next Queue (Q)" onClick={onOpenQueue}>
                  <ListMusic size={16} />
                </button>
              </div>
            </div>
          </div>

          <SyncedLyrics
            track={track}
            lyrics={lyrics}
            loadingLyrics={loadingLyrics}
            aiLyricsLoading={aiLyricsLoading}
            showRomanization={showRomanization}
            showTranslation={showTranslation}
            hasGeminiKey={hasGeminiKey}
            positionMs={playback.positionMs}
            isPlaying={isPlayingActive}
            playbackSpeed={playback.playbackSpeed}
            offsetMs={lyricsOffsetMs}
            fontSize={lyricsFontSize}
            centerAlign={lyricsCenterAlign}
            onOffsetChange={onOffsetChange}
            onSeek={onSeek}
            onFetchOnline={onFetchOnlineLyrics}
            onGenerateAiLyrics={onGenerateAiLyrics}
            onToggleAlign={onToggleLyricsAlign}
          />
        </div>
      )}
    </div>
  );
}
