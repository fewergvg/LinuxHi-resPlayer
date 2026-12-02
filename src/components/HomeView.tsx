import { useMemo } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { PlaybackState, ScanProgress, Track } from "../types";
import {
  formatAudioSpec,
  formatLongDuration,
  getGreeting,
  isHiResTrack,
  isLosslessTrack,
} from "../utils";
import {
  Disc3,
  FolderSync,
  Heart,
  Play,
  ShieldCheck,
  Shuffle,
  Sparkles,
} from "lucide-react";

interface Props {
  tracks: Track[];
  currentTrack: Track | null;
  playback: PlaybackState;
  scanning: boolean;
  scanProgress: ScanProgress | null;
  onPlayList: (list: Track[], index: number) => void;
  onOpenAlbum: (album: string) => void;
  onOpenAudioCenter: () => void;
  onRescan: () => void;
  onToggleFavorite: (path: string) => void;
}

interface AlbumShelfItem {
  album: string;
  artist: string;
  coverPath: string | null;
  count: number;
  maxSampleRate: number;
  maxBitDepth: number;
  latestAdded: number;
  isHiRes: boolean;
}

export function HomeView({
  tracks,
  currentTrack,
  playback,
  scanning,
  scanProgress,
  onPlayList,
  onOpenAlbum,
  onOpenAudioCenter,
  onRescan,
  onToggleFavorite,
}: Props) {
  const stats = useMemo(() => {
    let totalMs = 0;
    let hiResCount = 0;
    let losslessCount = 0;
    let favCount = 0;
    for (const t of tracks) {
      totalMs += t.durationMs;
      if (isHiResTrack(t)) hiResCount++;
      if (isLosslessTrack(t)) losslessCount++;
      if (t.isFavorite) favCount++;
    }
    return { totalMs, hiResCount, losslessCount, favCount };
  }, [tracks]);

  const quickPicks = useMemo(() => {
    const favorites = tracks.filter((t) => t.isFavorite);
    const mostPlayed = [...tracks]
      .filter((t) => t.playCount > 0)
      .sort((a, b) => b.playCount - a.playCount);
    const hiRes = tracks.filter((t) => isHiResTrack(t));
    const merged: Track[] = [];
    const seen = new Set<string>();
    for (const pool of [favorites, mostPlayed, hiRes, tracks]) {
      for (const t of pool) {
        if (merged.length >= 12) break;
        if (seen.add(t.path)) merged.push(t);
      }
    }
    return merged;
  }, [tracks]);

  const recentlyPlayed = useMemo(() => {
    return [...tracks]
      .filter((t) => t.lastPlayed !== null)
      .sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0))
      .slice(0, 12);
  }, [tracks]);

  const albums = useMemo<AlbumShelfItem[]>(() => {
    const map = new Map<string, AlbumShelfItem>();
    for (const t of tracks) {
      const existing = map.get(t.album);
      const hiRes = isHiResTrack(t);
      if (existing) {
        existing.count += 1;
        if (!existing.coverPath && t.coverPath) existing.coverPath = t.coverPath;
        if ((t.sampleRate ?? 0) > existing.maxSampleRate) existing.maxSampleRate = t.sampleRate ?? 0;
        if ((t.bitDepth ?? 0) > existing.maxBitDepth) existing.maxBitDepth = t.bitDepth ?? 0;
        if (t.dateAdded > existing.latestAdded) existing.latestAdded = t.dateAdded;
        if (hiRes) existing.isHiRes = true;
      } else {
        map.set(t.album, {
          album: t.album,
          artist: t.albumArtist || t.artist,
          coverPath: t.coverPath,
          count: 1,
          maxSampleRate: t.sampleRate ?? 0,
          maxBitDepth: t.bitDepth ?? 0,
          latestAdded: t.dateAdded,
          isHiRes: hiRes,
        });
      }
    }
    return Array.from(map.values());
  }, [tracks]);

  const hiResAlbums = useMemo(
    () => albums.filter((a) => a.isHiRes).slice(0, 10),
    [albums]
  );

  const recentAlbums = useMemo(
    () => [...albums].sort((a, b) => b.latestAdded - a.latestAdded).slice(0, 10),
    [albums]
  );

  const handleShuffleAll = () => {
    if (tracks.length === 0) return;
    const shuffled = [...tracks].sort(() => Math.random() - 0.5);
    onPlayList(shuffled, 0);
  };

  return (
    <div className="home-view">
      {/* Expressive Hero Header */}
      <section className="home-hero">
        <div style={{ flex: 1, minWidth: 260 }}>
          <div className="home-greeting-kicker">
            <Sparkles size={14} />
            ARCHIVETUNE LOCAL AUDIOPHILE
          </div>
          <h1 className="home-greeting">{getGreeting()}</h1>
          <div className="home-stats-row">
            <span className="badge accent">{tracks.length} Tracks</span>
            <span className="badge lossless">{stats.losslessCount} Lossless</span>
            {stats.hiResCount > 0 && (
              <span className="badge hires">{stats.hiResCount} Hi-Res</span>
            )}
            <span className="badge">{formatLongDuration(stats.totalMs)}</span>
          </div>
        </div>

        <div className="home-hero-actions">
          <button
            className="pill-btn primary lg"
            disabled={tracks.length === 0}
            onClick={handleShuffleAll}
          >
            <Shuffle size={16} />
            Shuffle Library
          </button>
          <button className="pill-btn lg" onClick={onOpenAudioCenter}>
            <ShieldCheck size={16} color={playback.bitPerfect ? "#34d399" : "var(--text-muted)"} />
            {playback.bitPerfect ? "Bit-Perfect On" : "DSP / Mixer"}
          </button>
          <button className="pill-btn lg" onClick={onRescan} disabled={scanning}>
            <FolderSync size={16} className={scanning ? "spin" : ""} />
            {scanning ? "Scanning..." : "Rescan"}
          </button>
        </div>
      </section>

      {scanning && scanProgress && (
        <div className="scan-banner">
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 13, fontWeight: 600 }}>
            <span>
              Scanning local audio library ({scanProgress.processed} / {scanProgress.total})
            </span>
            <span>
              {scanProgress.total > 0
                ? `${Math.round((scanProgress.processed / scanProgress.total) * 100)}%`
                : "..."}
            </span>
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
          {scanProgress.currentFile && (
            <div className="track-sub">{scanProgress.currentFile}</div>
          )}
        </div>
      )}

      {tracks.length === 0 && !scanning ? (
        <div className="empty-state-card">
          <Disc3 size={48} color="var(--accent)" />
          <h2>Your Local Library is Empty</h2>
          <p className="track-sub" style={{ maxWidth: 420, whiteSpace: "normal" }}>
            Click <strong>Rescan</strong> to index your FLAC, WAV, ALAC, and local music folders with lossless metadata &amp; synced lyrics.
          </p>
          <button className="pill-btn primary" onClick={onRescan}>
            <FolderSync size={16} />
            Scan Music Library Now
          </button>
        </div>
      ) : (
        <>
          {/* Quick Picks Grid (ArchiveTune signature) */}
          {quickPicks.length > 0 && (
            <section className="home-section">
              <div className="section-header">
                <h2>Quick Picks</h2>
                <button
                  className="text-btn"
                  onClick={() => onPlayList(quickPicks, 0)}
                >
                  Play all
                </button>
              </div>
              <div className="quick-picks-grid">
                {quickPicks.map((track, idx) => {
                  const isActive = currentTrack?.path === track.path;
                  return (
                    <div
                      key={track.path}
                      className={`quick-pick-card ${isActive ? "active" : ""}`}
                      onClick={() => onPlayList(quickPicks, idx)}
                    >
                      <div className="cover-thumb">
                        {track.coverPath ? (
                          <img src={convertFileSrc(track.coverPath)} alt="" loading="lazy" />
                        ) : (
                          <Disc3 size={20} color="var(--text-muted)" />
                        )}
                      </div>
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div className="track-title">{track.title}</div>
                        <div className="track-sub">
                          {track.artist} • {formatAudioSpec(track)}
                        </div>
                      </div>
                      <button
                        className={`icon-btn xs ${track.isFavorite ? "fav" : ""}`}
                        title="Toggle Favorite"
                        onClick={(e) => {
                          e.stopPropagation();
                          onToggleFavorite(track.path);
                        }}
                      >
                        <Heart size={14} fill={track.isFavorite ? "currentColor" : "none"} />
                      </button>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {/* Recently Played */}
          {recentlyPlayed.length > 0 && (
            <section className="home-section">
              <div className="section-header">
                <h2>Recently Played</h2>
                <button
                  className="text-btn"
                  onClick={() => onPlayList(recentlyPlayed, 0)}
                >
                  Play all
                </button>
              </div>
              <div className="shelf-scroll">
                {recentlyPlayed.map((t, idx) => (
                  <div
                    key={t.path}
                    className="shelf-card"
                    onClick={() => onPlayList(recentlyPlayed, idx)}
                  >
                    <div className="album-art-lg">
                      {t.coverPath ? (
                        <img src={convertFileSrc(t.coverPath)} alt="" loading="lazy" />
                      ) : (
                        <Disc3 size={40} color="var(--text-muted)" />
                      )}
                      <div className="shelf-play-fab">
                        <Play size={16} fill="currentColor" />
                      </div>
                    </div>
                    <div className="track-title">{t.title}</div>
                    <div className="track-sub">{t.artist}</div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* Hi-Res Lossless Showcase */}
          {hiResAlbums.length > 0 && (
            <section className="home-section">
              <div className="section-header">
                <h2>Hi-Res &amp; 24-bit Lossless Albums</h2>
              </div>
              <div className="shelf-scroll">
                {hiResAlbums.map((a) => (
                  <div
                    key={a.album}
                    className="shelf-card"
                    onClick={() => onOpenAlbum(a.album)}
                  >
                    <div className="album-art-lg">
                      {a.coverPath ? (
                        <img src={convertFileSrc(a.coverPath)} alt="" loading="lazy" />
                      ) : (
                        <Disc3 size={40} color="var(--text-muted)" />
                      )}
                      <span className="album-hires-tag">
                        {a.maxBitDepth >= 24 ? `${a.maxBitDepth}-BIT` : "HI-RES"}
                      </span>
                    </div>
                    <div className="track-title">{a.album}</div>
                    <div className="track-sub">
                      {a.artist} • {a.count} tracks
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* Albums Shelf */}
          {recentAlbums.length > 0 && (
            <section className="home-section">
              <div className="section-header">
                <h2>Albums in Your Archive</h2>
              </div>
              <div className="shelf-scroll">
                {recentAlbums.map((a) => (
                  <div
                    key={a.album}
                    className="shelf-card"
                    onClick={() => onOpenAlbum(a.album)}
                  >
                    <div className="album-art-lg">
                      {a.coverPath ? (
                        <img src={convertFileSrc(a.coverPath)} alt="" loading="lazy" />
                      ) : (
                        <Disc3 size={40} color="var(--text-muted)" />
                      )}
                    </div>
                    <div className="track-title">{a.album}</div>
                    <div className="track-sub">
                      {a.artist} • {a.count} tracks
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}
        </>
      )}
    </div>
  );
}
