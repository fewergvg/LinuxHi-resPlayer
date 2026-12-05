import { useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  HomeLayoutSettings,
  HomeSectionConfig,
  HomeSectionId,
  PlaybackState,
  Playlist,
  ScanProgress,
  Track,
} from "../types";
import {
  formatAudioSpec,
  formatLongDuration,
  getGreeting,
  isHiResTrack,
  isLosslessTrack,
} from "../utils";
import {
  ArrowDown,
  ArrowUp,
  Check,
  Disc3,
  Eye,
  EyeOff,
  FolderSync,
  Heart,
  ImagePlus,
  ListMusic,
  Pencil,
  Play,
  RotateCcw,
  ShieldCheck,
  Shuffle,
  Sparkles,
} from "lucide-react";

interface Props {
  tracks: Track[];
  playlists: Playlist[];
  homeLayout: HomeLayoutSettings;
  currentTrack: Track | null;
  playback: PlaybackState;
  scanning: boolean;
  scanProgress: ScanProgress | null;
  onUpdateHomeLayout: (next: HomeLayoutSettings) => void;
  onPlayList: (list: Track[], index: number) => void;
  onOpenAlbum: (album: string) => void;
  onOpenPlaylist: (playlistId: number) => void;
  onPlayPlaylist: (playlist: Playlist) => void;
  onPickPlaylistCover: (playlistId: number) => void;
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

const SECTION_LABELS: Record<HomeSectionId, string> = {
  hero: "Greeting & Hero Banner",
  pinned_playlists: "Playlists Shelf",
  quick_picks: "Quick Picks",
  recently_played: "Recently Played",
  favorites: "Liked Songs",
  hires_albums: "Hi-Res & 24-bit Albums",
  recent_albums: "Recent Albums",
};

const DEFAULT_SECTIONS: HomeSectionConfig[] = [
  { id: "hero", visible: true },
  { id: "pinned_playlists", visible: true },
  { id: "quick_picks", visible: true },
  { id: "recently_played", visible: true },
  { id: "favorites", visible: true },
  { id: "hires_albums", visible: true },
  { id: "recent_albums", visible: true },
];

export function HomeView({
  tracks,
  playlists,
  homeLayout,
  currentTrack,
  playback,
  scanning,
  scanProgress,
  onUpdateHomeLayout,
  onPlayList,
  onOpenAlbum,
  onOpenPlaylist,
  onPlayPlaylist,
  onPickPlaylistCover,
  onOpenAudioCenter,
  onRescan,
  onToggleFavorite,
}: Props) {
  const [editMode, setEditMode] = useState(false);

  const normalizedSections = useMemo<HomeSectionConfig[]>(() => {
    const existing = homeLayout.sections?.length ? [...homeLayout.sections] : [...DEFAULT_SECTIONS];
    const seen = new Set(existing.map((s) => s.id));
    for (const def of DEFAULT_SECTIONS) {
      if (!seen.has(def.id)) existing.push(def);
    }
    return existing;
  }, [homeLayout.sections]);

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

  const favoriteTracks = useMemo(
    () => tracks.filter((t) => t.isFavorite).slice(0, 12),
    [tracks]
  );

  const recentlyPlayed = useMemo(() => {
    return [...tracks]
      .filter((t) => t.lastPlayed !== null)
      .sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0))
      .slice(0, 12);
  }, [tracks]);

  const displayedPlaylists = useMemo(() => {
    const pinned = homeLayout.pinnedPlaylistIds || [];
    if (pinned.length === 0) return playlists;
    const byId = new Map(playlists.map((p) => [p.id, p]));
    return pinned.map((id) => byId.get(id)).filter(Boolean) as Playlist[];
  }, [playlists, homeLayout.pinnedPlaylistIds]);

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

  const moveSection = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= normalizedSections.length) return;
    const next = [...normalizedSections];
    const [moved] = next.splice(index, 1);
    next.splice(target, 0, moved);
    onUpdateHomeLayout({ ...homeLayout, sections: next });
  };

  const toggleSectionVisible = (id: HomeSectionId) => {
    const next = normalizedSections.map((s) =>
      s.id === id ? { ...s, visible: !s.visible } : s
    );
    onUpdateHomeLayout({ ...homeLayout, sections: next });
  };

  const togglePinnedPlaylist = (playlistId: number) => {
    const current = homeLayout.pinnedPlaylistIds || [];
    const exists = current.includes(playlistId);
    const nextPinned = exists
      ? current.filter((id) => id !== playlistId)
      : [...current, playlistId];
    onUpdateHomeLayout({ ...homeLayout, pinnedPlaylistIds: nextPinned });
  };

  const movePinnedPlaylist = (playlistId: number, delta: -1 | 1) => {
    const current = homeLayout.pinnedPlaylistIds || [];
    const idx = current.indexOf(playlistId);
    const target = idx + delta;
    if (idx < 0 || target < 0 || target >= current.length) return;
    const next = [...current];
    const [moved] = next.splice(idx, 1);
    next.splice(target, 0, moved);
    onUpdateHomeLayout({ ...homeLayout, pinnedPlaylistIds: next });
  };

  const resetHomeDefaults = () => {
    onUpdateHomeLayout({
      sections: DEFAULT_SECTIONS,
      pinnedPlaylistIds: [],
      customHeading: "",
      showHeroStats: true,
      compactCards: false,
    });
  };

  const renderSection = (sec: HomeSectionConfig) => {
    if (!sec.visible) return null;

    switch (sec.id) {
      case "hero":
        return (
          <section key="hero" className="home-hero">
            <div style={{ flex: 1, minWidth: 260 }}>
              <div className="home-greeting-kicker">
                <Sparkles size={14} />
                SYMPHOTIFIC • BY FEWERGVG
              </div>
              <h1 className="home-greeting">
                {homeLayout.customHeading?.trim() ? homeLayout.customHeading.trim() : getGreeting()}
              </h1>
              {homeLayout.showHeroStats !== false && (
                <div className="home-stats-row">
                  <span className="badge accent">{tracks.length} Tracks</span>
                  <span className="badge lossless">{stats.losslessCount} Lossless</span>
                  {stats.hiResCount > 0 && (
                    <span className="badge hires">{stats.hiResCount} Hi-Res</span>
                  )}
                  <span className="badge">{formatLongDuration(stats.totalMs)}</span>
                </div>
              )}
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
              <button
                className={`pill-btn lg ${editMode ? "primary" : ""}`}
                onClick={() => setEditMode((v) => !v)}
              >
                {editMode ? <Check size={16} /> : <Pencil size={16} />}
                {editMode ? "Done Editing" : "Edit Home"}
              </button>
            </div>
          </section>
        );

      case "pinned_playlists":
        if (displayedPlaylists.length === 0) return null;
        return (
          <section key="pinned_playlists" className="home-section">
            <div className="section-header">
              <h2>
                {homeLayout.pinnedPlaylistIds?.length ? "Pinned Playlists" : "Your Playlists"}
              </h2>
            </div>
            <div className={`shelf-scroll ${homeLayout.compactCards ? "compact" : ""}`}>
              {displayedPlaylists.map((pl) => (
                <div
                  key={pl.id}
                  className={`shelf-card ${homeLayout.compactCards ? "compact" : ""}`}
                  onClick={() => onOpenPlaylist(pl.id)}
                >
                  <div className="album-art-lg">
                    {pl.coverPath ? (
                      <img src={convertFileSrc(pl.coverPath)} alt={pl.name} loading="lazy" />
                    ) : (
                      <ListMusic size={42} color="var(--text-muted)" />
                    )}
                    <div
                      className="shelf-play-fab"
                      title="Play Playlist"
                      onClick={(e) => {
                        e.stopPropagation();
                        onPlayPlaylist(pl);
                      }}
                    >
                      <Play size={16} fill="currentColor" />
                    </div>
                    {editMode && (
                      <button
                        className="cover-edit-chip"
                        title="Change playlist cover"
                        onClick={(e) => {
                          e.stopPropagation();
                          onPickPlaylistCover(pl.id);
                        }}
                      >
                        <ImagePlus size={13} />
                        Cover
                      </button>
                    )}
                  </div>
                  <div className="track-title">{pl.name}</div>
                  <div className="track-sub">
                    {pl.trackCount} tracks • {formatLongDuration(pl.totalDurationMs)}
                  </div>
                </div>
              ))}
            </div>
          </section>
        );

      case "quick_picks":
        if (quickPicks.length === 0) return null;
        return (
          <section key="quick_picks" className="home-section">
            <div className="section-header">
              <h2>Quick Picks</h2>
              <button className="text-btn" onClick={() => onPlayList(quickPicks, 0)}>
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
        );

      case "recently_played":
        if (recentlyPlayed.length === 0) return null;
        return (
          <section key="recently_played" className="home-section">
            <div className="section-header">
              <h2>Recently Played</h2>
              <button className="text-btn" onClick={() => onPlayList(recentlyPlayed, 0)}>
                Play all
              </button>
            </div>
            <div className={`shelf-scroll ${homeLayout.compactCards ? "compact" : ""}`}>
              {recentlyPlayed.map((t, idx) => (
                <div
                  key={t.path}
                  className={`shelf-card ${homeLayout.compactCards ? "compact" : ""}`}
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
        );

      case "favorites":
        if (favoriteTracks.length === 0) return null;
        return (
          <section key="favorites" className="home-section">
            <div className="section-header">
              <h2>Liked Songs</h2>
              <button className="text-btn" onClick={() => onPlayList(favoriteTracks, 0)}>
                Play all
              </button>
            </div>
            <div className={`shelf-scroll ${homeLayout.compactCards ? "compact" : ""}`}>
              {favoriteTracks.map((t, idx) => (
                <div
                  key={t.path}
                  className={`shelf-card ${homeLayout.compactCards ? "compact" : ""}`}
                  onClick={() => onPlayList(favoriteTracks, idx)}
                >
                  <div className="album-art-lg">
                    {t.coverPath ? (
                      <img src={convertFileSrc(t.coverPath)} alt="" loading="lazy" />
                    ) : (
                      <Heart size={36} color="var(--accent)" fill="var(--accent)" />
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
        );

      case "hires_albums":
        if (hiResAlbums.length === 0) return null;
        return (
          <section key="hires_albums" className="home-section">
            <div className="section-header">
              <h2>Hi-Res &amp; 24-bit Lossless Albums</h2>
            </div>
            <div className={`shelf-scroll ${homeLayout.compactCards ? "compact" : ""}`}>
              {hiResAlbums.map((a) => (
                <div
                  key={a.album}
                  className={`shelf-card ${homeLayout.compactCards ? "compact" : ""}`}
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
        );

      case "recent_albums":
        if (recentAlbums.length === 0) return null;
        return (
          <section key="recent_albums" className="home-section">
            <div className="section-header">
              <h2>Albums in Your Archive</h2>
            </div>
            <div className={`shelf-scroll ${homeLayout.compactCards ? "compact" : ""}`}>
              {recentAlbums.map((a) => (
                <div
                  key={a.album}
                  className={`shelf-card ${homeLayout.compactCards ? "compact" : ""}`}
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
        );
    }
  };

  const heroVisible = normalizedSections.some((s) => s.id === "hero" && s.visible);

  return (
    <div className="home-view">
      {!heroVisible && (
        <div style={{ display: "flex", justifyContent: "flex-end" }}>
          <button
            className={`pill-btn sm ${editMode ? "primary" : ""}`}
            onClick={() => setEditMode((v) => !v)}
          >
            {editMode ? <Check size={14} /> : <Pencil size={14} />}
            {editMode ? "Done Editing Home" : "Edit Home"}
          </button>
        </div>
      )}

      {editMode && (
        <section className="home-editor-panel">
          <div className="section-header" style={{ flexWrap: "wrap", gap: 10 }}>
            <div>
              <h2 style={{ fontSize: 17 }}>Customize Home Screen</h2>
              <div className="track-sub">
                Reorder sections, hide/show shelves, pin playlists, or customize the greeting banner.
              </div>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button className="pill-btn sm" onClick={resetHomeDefaults}>
                <RotateCcw size={13} />
                Reset Default
              </button>
              <button className="pill-btn sm primary" onClick={() => setEditMode(false)}>
                <Check size={13} />
                Done
              </button>
            </div>
          </div>

          <div className="home-editor-row">
            <input
              className="lastfm-input"
              style={{ flex: 1, minWidth: 220 }}
              placeholder="Custom Home heading (leave blank for greeting)"
              value={homeLayout.customHeading || ""}
              onChange={(e) =>
                onUpdateHomeLayout({ ...homeLayout, customHeading: e.target.value })
              }
            />
            <button
              className={`pill-btn sm ${homeLayout.showHeroStats !== false ? "primary" : ""}`}
              onClick={() =>
                onUpdateHomeLayout({
                  ...homeLayout,
                  showHeroStats: !(homeLayout.showHeroStats !== false),
                })
              }
            >
              Hero Stats: {homeLayout.showHeroStats !== false ? "Shown" : "Hidden"}
            </button>
            <button
              className={`pill-btn sm ${homeLayout.compactCards ? "primary" : ""}`}
              onClick={() =>
                onUpdateHomeLayout({
                  ...homeLayout,
                  compactCards: !homeLayout.compactCards,
                })
              }
            >
              Compact Shelf Cards: {homeLayout.compactCards ? "On" : "Off"}
            </button>
          </div>

          <div className="home-editor-grid">
            <div className="home-editor-box">
              <div className="setting-title" style={{ marginBottom: 8 }}>
                Sections Order &amp; Visibility
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                {normalizedSections.map((sec, idx) => (
                  <div key={sec.id} className="home-section-item">
                    <span style={{ fontWeight: 600, fontSize: 13, flex: 1 }}>
                      {SECTION_LABELS[sec.id] || sec.id}
                    </span>
                    <button
                      className="icon-btn xs"
                      disabled={idx === 0}
                      onClick={() => moveSection(idx, -1)}
                      title="Move up"
                    >
                      <ArrowUp size={13} />
                    </button>
                    <button
                      className="icon-btn xs"
                      disabled={idx === normalizedSections.length - 1}
                      onClick={() => moveSection(idx, 1)}
                      title="Move down"
                    >
                      <ArrowDown size={13} />
                    </button>
                    <button
                      className={`pill-btn sm ${sec.visible ? "primary" : ""}`}
                      onClick={() => toggleSectionVisible(sec.id)}
                      title={sec.visible ? "Hide section" : "Show section"}
                    >
                      {sec.visible ? <Eye size={13} /> : <EyeOff size={13} />}
                      {sec.visible ? "Visible" : "Hidden"}
                    </button>
                  </div>
                ))}
              </div>
            </div>

            <div className="home-editor-box">
              <div className="setting-title" style={{ marginBottom: 6 }}>
                Pinned Playlists ({homeLayout.pinnedPlaylistIds?.length ? "Selected" : "Showing All"})
              </div>
              <div className="track-sub" style={{ marginBottom: 8, whiteSpace: "normal" }}>
                Click playlists to pin/unpin on Home. Leave none pinned to show all playlists.
              </div>
              {playlists.length === 0 ? (
                <div className="track-sub">No playlists yet — create one in Library → Playlists.</div>
              ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  {playlists.map((pl) => {
                    const isPinned = (homeLayout.pinnedPlaylistIds || []).includes(pl.id);
                    const pinnedIdx = (homeLayout.pinnedPlaylistIds || []).indexOf(pl.id);
                    return (
                      <div key={pl.id} className="home-section-item">
                        <button
                          className={`pill-btn sm ${isPinned ? "primary" : ""}`}
                          style={{ flex: 1, justifyContent: "flex-start" }}
                          onClick={() => togglePinnedPlaylist(pl.id)}
                        >
                          <ListMusic size={13} />
                          <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>
                            {pl.name} ({pl.trackCount})
                          </span>
                        </button>
                        {isPinned && (
                          <>
                            <button
                              className="icon-btn xs"
                              disabled={pinnedIdx <= 0}
                              onClick={() => movePinnedPlaylist(pl.id, -1)}
                              title="Move left"
                            >
                              <ArrowUp size={13} />
                            </button>
                            <button
                              className="icon-btn xs"
                              disabled={pinnedIdx >= (homeLayout.pinnedPlaylistIds?.length || 1) - 1}
                              onClick={() => movePinnedPlaylist(pl.id, 1)}
                              title="Move right"
                            >
                              <ArrowDown size={13} />
                            </button>
                          </>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </section>
      )}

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

      {tracks.length === 0 && playlists.length === 0 && !scanning ? (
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
        normalizedSections.map((sec) => renderSection(sec))
      )}
    </div>
  );
}
