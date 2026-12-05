import { useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  LibrarySubTab,
  Playlist,
  QualityFilter,
  Track,
  TrackSortKey,
} from "../types";
import {
  formatAudioSpec,
  formatLongDuration,
  formatSampleRate,
  formatTime,
  gdriveUriToTrack,
  isHiResTrack,
  isLosslessTrack,
  isSameTrackOrDriveItem,
  trackQualityScore,
} from "../utils";
import {
  ArrowLeft,
  Cloud,
  Disc3,
  Folder,
  FolderSync,
  Heart,
  ImagePlus,
  Info,
  ListMusic,
  ListPlus,
  Pencil,
  Play,
  Plus,
  RotateCcw,
  Search,
  Shuffle,
  Trash2,
  User,
} from "lucide-react";

interface Props {
  tracks: Track[];
  playlists: Playlist[];
  currentTrack: Track | null;
  subTab: LibrarySubTab;
  selectedAlbum: string | null;
  selectedArtist: string | null;
  selectedPlaylistId: number | null;
  scanning: boolean;
  onChangeSubTab: (tab: LibrarySubTab) => void;
  onSelectAlbum: (album: string | null) => void;
  onSelectArtist: (artist: string | null) => void;
  onSelectPlaylist: (id: number | null) => void;
  onPlayList: (list: Track[], index: number) => void;
  onPlayNext: (track: Track) => void;
  onAddToQueue: (tracks: Track[]) => void;
  onToggleFavorite: (path: string) => void;
  onOpenTrackInfo: (track: Track) => void;
  onCreatePlaylist: (name: string) => void;
  onDeletePlaylist: (id: number) => void;
  onRenamePlaylist: (id: number, name: string) => void;
  onPickPlaylistCover: (id: number) => void;
  onResetPlaylistCover: (id: number) => void;
  onAddTracksToPlaylist: (playlistId: number, paths: string[]) => void;
  onRemoveFromPlaylist: (playlistId: number, path: string) => void;
  onRescan: () => void;
}

export function LibraryView({
  tracks,
  playlists,
  currentTrack,
  subTab,
  selectedAlbum,
  selectedArtist,
  selectedPlaylistId,
  scanning,
  onChangeSubTab,
  onSelectAlbum,
  onSelectArtist,
  onSelectPlaylist,
  onPlayList,
  onPlayNext,
  onAddToQueue,
  onToggleFavorite,
  onOpenTrackInfo,
  onCreatePlaylist,
  onDeletePlaylist,
  onRenamePlaylist,
  onPickPlaylistCover,
  onResetPlaylistCover,
  onAddTracksToPlaylist,
  onRemoveFromPlaylist,
  onRescan,
}: Props) {
  const [search, setSearch] = useState("");
  const [qualityFilter, setQualityFilter] = useState<QualityFilter>("all");
  const [sortKey, setSortKey] = useState<TrackSortKey>("default");
  const [selectedFolder, setSelectedFolder] = useState<string | null>(null);
  const [newPlaylistName, setNewPlaylistName] = useState("");
  const [creatingPlaylist, setCreatingPlaylist] = useState(false);
  const [renamingPlaylist, setRenamingPlaylist] = useState(false);
  const [renamePlaylistInput, setRenamePlaylistInput] = useState("");
  const [playlistMenuTrack, setPlaylistMenuTrack] = useState<string | null>(null);

  const trackByPath = useMemo(() => {
    const map = new Map<string, Track>();
    for (const t of tracks) map.set(t.path, t);
    return map;
  }, [tracks]);

  const filteredSongs = useMemo(() => {
    const q = search.trim().toLowerCase();
    let list = tracks.filter((t) => {
      if (qualityFilter === "hires" && !isHiResTrack(t)) return false;
      if (qualityFilter === "lossless" && !isLosslessTrack(t)) return false;
      if (qualityFilter === "lyrics" && !t.hasLyrics) return false;
      if (qualityFilter === "favorites" && !t.isFavorite) return false;
      if (!q) return true;
      return (
        t.title.toLowerCase().includes(q) ||
        t.artist.toLowerCase().includes(q) ||
        t.album.toLowerCase().includes(q) ||
        (t.genre?.toLowerCase().includes(q) ?? false)
      );
    });

    if (sortKey !== "default") {
      list = [...list].sort((a, b) => {
        switch (sortKey) {
          case "title":
            return a.title.localeCompare(b.title);
          case "artist":
            return a.artist.localeCompare(b.artist);
          case "album":
            return a.album.localeCompare(b.album);
          case "quality":
            return trackQualityScore(b) - trackQualityScore(a);
          case "duration":
            return b.durationMs - a.durationMs;
          case "plays":
            return b.playCount - a.playCount;
          case "recent":
            return b.dateAdded - a.dateAdded;
          default:
            return 0;
        }
      });
    }
    return list;
  }, [tracks, search, qualityFilter, sortKey]);

  const albums = useMemo(() => {
    const map = new Map<
      string,
      {
        album: string;
        artist: string;
        coverPath: string | null;
        year: number | null;
        tracks: Track[];
        maxSr: number;
        maxBd: number;
        isHiRes: boolean;
      }
    >();
    for (const t of tracks) {
      const ex = map.get(t.album);
      if (ex) {
        ex.tracks.push(t);
        if (!ex.coverPath && t.coverPath) ex.coverPath = t.coverPath;
        if (!ex.year && t.year) ex.year = t.year;
        if ((t.sampleRate ?? 0) > ex.maxSr) ex.maxSr = t.sampleRate ?? 0;
        if ((t.bitDepth ?? 0) > ex.maxBd) ex.maxBd = t.bitDepth ?? 0;
        if (isHiResTrack(t)) ex.isHiRes = true;
      } else {
        map.set(t.album, {
          album: t.album,
          artist: t.albumArtist || t.artist,
          coverPath: t.coverPath,
          year: t.year,
          tracks: [t],
          maxSr: t.sampleRate ?? 0,
          maxBd: t.bitDepth ?? 0,
          isHiRes: isHiResTrack(t),
        });
      }
    }
    const q = search.trim().toLowerCase();
    return Array.from(map.values())
      .filter(
        (a) => !q || a.album.toLowerCase().includes(q) || a.artist.toLowerCase().includes(q)
      )
      .sort((a, b) => a.album.localeCompare(b.album));
  }, [tracks, search]);

  const artists = useMemo(() => {
    const map = new Map<
      string,
      { name: string; tracks: Track[]; albums: Set<string>; coverPath: string | null }
    >();
    for (const t of tracks) {
      const name = t.albumArtist || t.artist;
      const ex = map.get(name);
      if (ex) {
        ex.tracks.push(t);
        ex.albums.add(t.album);
        if (!ex.coverPath && t.coverPath) ex.coverPath = t.coverPath;
      } else {
        map.set(name, {
          name,
          tracks: [t],
          albums: new Set([t.album]),
          coverPath: t.coverPath,
        });
      }
    }
    const q = search.trim().toLowerCase();
    return Array.from(map.values())
      .filter((a) => !q || a.name.toLowerCase().includes(q))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [tracks, search]);

  const folders = useMemo(() => {
    const map = new Map<string, Track[]>();
    for (const t of tracks) {
      const lastSlash = t.path.lastIndexOf("/");
      const dir = lastSlash > 0 ? t.path.slice(0, lastSlash) : "/";
      const arr = map.get(dir);
      if (arr) arr.push(t);
      else map.set(dir, [t]);
    }
    const q = search.trim().toLowerCase();
    return Array.from(map.entries())
      .filter(([dir]) => !q || dir.toLowerCase().includes(q))
      .sort((a, b) => a[0].localeCompare(b[0]));
  }, [tracks, search]);

  const renderTrackRows = (list: Track[], playlistIdToRemove?: number) => (
    <div className="track-list">
      {list.map((track, idx) => {
        const isActive = isSameTrackOrDriveItem(currentTrack?.path, track.path);
        const hiRes = isHiResTrack(track);
        const isDriveTrack = track.path.startsWith("gdrive://");
        return (
          <div
            key={`${track.path}-${idx}`}
            className={`track-row ${isActive ? "active" : ""}`}
            onClick={() => onPlayList(list, idx)}
          >
            <div className="cover-thumb">
              {track.coverPath ? (
                <img src={convertFileSrc(track.coverPath)} alt="" loading="lazy" />
              ) : isDriveTrack ? (
                <Cloud size={18} color="var(--accent)" />
              ) : (
                <Disc3 size={20} color="var(--text-muted)" />
              )}
            </div>

            <div style={{ minWidth: 0 }}>
              <div className="track-title">
                {track.trackNumber ? (
                  <span style={{ color: "var(--text-muted)", marginRight: 6, fontWeight: 500 }}>
                    {track.trackNumber}.
                  </span>
                ) : null}
                {track.title}
              </div>
              <div className="track-sub">{track.artist}</div>
            </div>

            <div className="track-sub track-album-col">{track.album}</div>

            <div style={{ display: "flex", alignItems: "center", gap: 5, flexWrap: "nowrap" }}>
              <span className={`badge ${hiRes ? "hires" : isLosslessTrack(track) ? "accent" : ""}`}>
                {formatAudioSpec(track)}
              </span>
            </div>

            <div
              className="track-row-actions"
              onClick={(e) => e.stopPropagation()}
            >
              <span className="track-dur">
                {track.hasLyrics ? "LRC • " : ""}
                {track.durationMs > 0 ? formatTime(track.durationMs) : "Cloud"}
              </span>
              <button
                className={`icon-btn xs ${track.isFavorite ? "fav" : ""}`}
                title="Favorite"
                onClick={() => onToggleFavorite(track.path)}
              >
                <Heart size={14} fill={track.isFavorite ? "currentColor" : "none"} />
              </button>
              <button
                className="icon-btn xs"
                title="Play Next"
                onClick={() => onPlayNext(track)}
              >
                <ListPlus size={14} />
              </button>
              <div style={{ position: "relative" }}>
                <button
                  className="icon-btn xs"
                  title="Add to Playlist"
                  onClick={() =>
                    setPlaylistMenuTrack(playlistMenuTrack === track.path ? null : track.path)
                  }
                >
                  <Plus size={14} />
                </button>
                {playlistMenuTrack === track.path && (
                  <div className="popover-menu right">
                    <div className="popover-title">Add to Playlist</div>
                    {playlists.length === 0 ? (
                      <div style={{ padding: "6px 10px", fontSize: 12, color: "var(--text-muted)" }}>
                        Create a playlist in Playlists tab first
                      </div>
                    ) : (
                      playlists.map((pl) => (
                        <button
                          key={pl.id}
                          className="popover-item"
                          onClick={() => {
                            onAddTracksToPlaylist(pl.id, [track.path]);
                            setPlaylistMenuTrack(null);
                          }}
                        >
                          {pl.name}
                        </button>
                      ))
                    )}
                    <button
                      className="popover-item"
                      onClick={() => {
                        onAddToQueue([track]);
                        setPlaylistMenuTrack(null);
                      }}
                    >
                      Append to Queue
                    </button>
                  </div>
                )}
              </div>
              <button
                className="icon-btn xs"
                title="Track Audio Specs & Tags"
                onClick={() => onOpenTrackInfo(track)}
              >
                <Info size={14} />
              </button>
              {playlistIdToRemove !== undefined && (
                <button
                  className="icon-btn xs"
                  title="Remove from playlist"
                  onClick={() => onRemoveFromPlaylist(playlistIdToRemove, track.path)}
                >
                  <Trash2 size={14} />
                </button>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );

  // ---------- Detail Views ----------
  if (selectedAlbum) {
    const albumObj = albums.find((a) => a.album === selectedAlbum);
    const albumTracks = (albumObj?.tracks ?? tracks.filter((t) => t.album === selectedAlbum)).sort(
      (a, b) =>
        (a.discNumber ?? 1) - (b.discNumber ?? 1) ||
        (a.trackNumber ?? 9999) - (b.trackNumber ?? 9999)
    );
    const totalMs = albumTracks.reduce((s, t) => s + t.durationMs, 0);

    return (
      <div className="detail-view">
        <button className="pill-btn sm" onClick={() => onSelectAlbum(null)}>
          <ArrowLeft size={14} />
          Back to Library
        </button>

        <div className="detail-hero">
          <div className="detail-cover">
            {albumObj?.coverPath ? (
              <img src={convertFileSrc(albumObj.coverPath)} alt="" />
            ) : (
              <Disc3 size={64} color="var(--text-muted)" />
            )}
          </div>
          <div className="detail-meta">
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginBottom: 6 }}>
              {albumObj?.isHiRes && <span className="badge hires">HI-RES LOSSLESS</span>}
              {albumObj && albumObj.maxSr > 0 && (
                <span className="badge accent">
                  {albumObj.maxBd ? `${albumObj.maxBd}-bit / ` : ""}
                  {formatSampleRate(albumObj.maxSr)}
                </span>
              )}
              {albumObj?.year && <span className="badge">{albumObj.year}</span>}
            </div>
            <h1 className="detail-title">{selectedAlbum}</h1>
            <div className="detail-sub">
              {albumObj?.artist || "Various Artists"} • {albumTracks.length} tracks •{" "}
              {formatLongDuration(totalMs)}
            </div>
            <div style={{ display: "flex", gap: 10, marginTop: 16, flexWrap: "wrap" }}>
              <button
                className="pill-btn primary"
                onClick={() => onPlayList(albumTracks, 0)}
              >
                <Play size={15} fill="currentColor" />
                Play Album
              </button>
              <button
                className="pill-btn"
                onClick={() => {
                  const sh = [...albumTracks].sort(() => Math.random() - 0.5);
                  onPlayList(sh, 0);
                }}
              >
                <Shuffle size={15} />
                Shuffle
              </button>
              <button
                className="pill-btn"
                onClick={() => onAddToQueue(albumTracks)}
              >
                <ListPlus size={15} />
                Add to Queue
              </button>
            </div>
          </div>
        </div>

        {renderTrackRows(albumTracks)}
      </div>
    );
  }

  if (selectedArtist) {
    const artistTracks = tracks.filter(
      (t) => t.albumArtist === selectedArtist || t.artist === selectedArtist
    );
    const artistAlbums = albums.filter((a) => a.artist === selectedArtist);
    return (
      <div className="detail-view">
        <button className="pill-btn sm" onClick={() => onSelectArtist(null)}>
          <ArrowLeft size={14} />
          Back to Artists
        </button>

        <div className="detail-hero compact">
          <div className="artist-avatar lg">
            {artistTracks[0]?.coverPath ? (
              <img src={convertFileSrc(artistTracks[0].coverPath)} alt="" />
            ) : (
              <User size={44} color="var(--text-muted)" />
            )}
          </div>
          <div className="detail-meta">
            <h1 className="detail-title">{selectedArtist}</h1>
            <div className="detail-sub">
              {artistAlbums.length} albums • {artistTracks.length} tracks
            </div>
            <div style={{ display: "flex", gap: 10, marginTop: 14 }}>
              <button className="pill-btn primary" onClick={() => onPlayList(artistTracks, 0)}>
                <Play size={15} fill="currentColor" />
                Play All
              </button>
              <button
                className="pill-btn"
                onClick={() =>
                  onPlayList([...artistTracks].sort(() => Math.random() - 0.5), 0)
                }
              >
                <Shuffle size={15} />
                Shuffle
              </button>
            </div>
          </div>
        </div>

        {artistAlbums.length > 0 && (
          <div style={{ marginBottom: 24 }}>
            <h3 style={{ marginBottom: 12, fontSize: 16 }}>Albums</h3>
            <div className="albums-grid">
              {artistAlbums.map((a) => (
                <div
                  key={a.album}
                  className="album-card"
                  onClick={() => {
                    onSelectArtist(null);
                    onSelectAlbum(a.album);
                  }}
                >
                  <div className="album-art-lg">
                    {a.coverPath ? (
                      <img src={convertFileSrc(a.coverPath)} alt="" loading="lazy" />
                    ) : (
                      <Disc3 size={40} color="var(--text-muted)" />
                    )}
                  </div>
                  <div className="track-title">{a.album}</div>
                  <div className="track-sub">{a.tracks.length} tracks</div>
                </div>
              ))}
            </div>
          </div>
        )}

        <h3 style={{ marginBottom: 10, fontSize: 16 }}>All Tracks</h3>
        {renderTrackRows(artistTracks)}
      </div>
    );
  }

  if (selectedPlaylistId !== null) {
    const isFavoritesSmart = selectedPlaylistId === -1;
    const favTracks = tracks.filter((t) => t.isFavorite);
    const pl = playlists.find((p) => p.id === selectedPlaylistId);
    const plTracks = isFavoritesSmart
      ? favTracks
      : (pl?.trackPaths
          .map((p) => trackByPath.get(p) ?? gdriveUriToTrack(p))
          .filter(Boolean) as Track[]) ?? [];

    return (
      <div className="detail-view">
        <button
          className="pill-btn sm"
          onClick={() => {
            setRenamingPlaylist(false);
            onSelectPlaylist(null);
          }}
        >
          <ArrowLeft size={14} />
          Back to Playlists
        </button>

        <div className="detail-hero compact">
          <div
            className={`detail-cover sm ${!isFavoritesSmart && pl ? "editable-cover" : ""}`}
            title={!isFavoritesSmart && pl ? "Click to upload custom playlist cover" : undefined}
            onClick={() => {
              if (!isFavoritesSmart && pl) onPickPlaylistCover(pl.id);
            }}
          >
            {isFavoritesSmart ? (
              <Heart size={48} color="var(--accent)" fill="var(--accent)" />
            ) : pl?.coverPath ? (
              <img src={convertFileSrc(pl.coverPath)} alt="" />
            ) : (
              <ListMusic size={48} color="var(--text-muted)" />
            )}
            {!isFavoritesSmart && pl && (
              <span className="editable-cover-badge">
                <ImagePlus size={13} />
                Cover
              </span>
            )}
          </div>
          <div className="detail-meta">
            {!isFavoritesSmart && pl && renamingPlaylist ? (
              <form
                style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap", marginBottom: 6 }}
                onSubmit={(e) => {
                  e.preventDefault();
                  if (renamePlaylistInput.trim()) {
                    onRenamePlaylist(pl.id, renamePlaylistInput.trim());
                    setRenamingPlaylist(false);
                  }
                }}
              >
                <div className="search-box">
                  <input
                    autoFocus
                    value={renamePlaylistInput}
                    onChange={(e) => setRenamePlaylistInput(e.target.value)}
                    placeholder="Playlist name..."
                  />
                </div>
                <button type="submit" className="pill-btn primary sm">Save</button>
                <button
                  type="button"
                  className="pill-btn sm"
                  onClick={() => setRenamingPlaylist(false)}
                >
                  Cancel
                </button>
              </form>
            ) : (
              <h1 className="detail-title">{isFavoritesSmart ? "Liked Songs" : pl?.name || "Playlist"}</h1>
            )}
            <div className="detail-sub">
              {plTracks.length} tracks •{" "}
              {formatLongDuration(plTracks.reduce((s, t) => s + t.durationMs, 0))}
              {!isFavoritesSmart && pl?.customCoverPath ? " • Custom Cover" : ""}
            </div>
            <div style={{ display: "flex", gap: 8, marginTop: 14, flexWrap: "wrap" }}>
              <button
                className="pill-btn primary"
                disabled={plTracks.length === 0}
                onClick={() => onPlayList(plTracks, 0)}
              >
                <Play size={15} fill="currentColor" />
                Play
              </button>
              <button
                className="pill-btn"
                disabled={plTracks.length === 0}
                onClick={() => onPlayList([...plTracks].sort(() => Math.random() - 0.5), 0)}
              >
                <Shuffle size={15} />
                Shuffle
              </button>
              {!isFavoritesSmart && pl && (
                <>
                  <button
                    className="pill-btn"
                    onClick={() => onPickPlaylistCover(pl.id)}
                  >
                    <ImagePlus size={14} />
                    {pl.customCoverPath ? "Change Cover" : "Set Cover"}
                  </button>
                  {pl.customCoverPath && (
                    <button
                      className="pill-btn"
                      onClick={() => onResetPlaylistCover(pl.id)}
                    >
                      <RotateCcw size={14} />
                      Reset Cover
                    </button>
                  )}
                  <button
                    className="pill-btn"
                    onClick={() => {
                      setRenamePlaylistInput(pl.name);
                      setRenamingPlaylist(true);
                    }}
                  >
                    <Pencil size={14} />
                    Rename
                  </button>
                  <button
                    className="pill-btn"
                    onClick={() => {
                      onDeletePlaylist(pl.id);
                      onSelectPlaylist(null);
                    }}
                  >
                    <Trash2 size={14} />
                    Delete Playlist
                  </button>
                </>
              )}
            </div>
          </div>
        </div>

        {plTracks.length === 0 ? (
          <div style={{ padding: 40, textAlign: "center", color: "var(--text-muted)" }}>
            {isFavoritesSmart
              ? "Click the heart icon on any track to add it to Liked Songs."
              : "No tracks in this playlist yet. Use the + button on any track in Songs to add it here."}
          </div>
        ) : (
          renderTrackRows(plTracks, isFavoritesSmart ? undefined : selectedPlaylistId)
        )}
      </div>
    );
  }

  // ---------- Main Library Tabs ----------
  return (
    <div className="library-view">
      <div className="top-bar">
        <div className="page-title">Library</div>

        <div className="segmented-tabs">
          {(
            [
              ["tracks", "Songs"],
              ["albums", "Albums"],
              ["artists", "Artists"],
              ["folders", "Folders"],
              ["playlists", "Playlists"],
            ] as [LibrarySubTab, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              className={`seg-btn ${subTab === id ? "active" : ""}`}
              onClick={() => onChangeSubTab(id)}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="search-box">
          <Search size={15} color="var(--text-muted)" />
          <input
            placeholder={`Search ${subTab}...`}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>

        <button className="pill-btn primary" onClick={onRescan} disabled={scanning}>
          <FolderSync size={15} className={scanning ? "spin" : ""} />
          {scanning ? "Scanning..." : `Rescan (${tracks.length})`}
        </button>
      </div>

      {subTab === "tracks" && (
        <>
          <div className="filter-bar">
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
              {(
                [
                  ["all", "All"],
                  ["hires", "Hi-Res"],
                  ["lossless", "Lossless"],
                  ["lyrics", "Has Lyrics"],
                  ["favorites", "Favorites"],
                ] as [QualityFilter, string][]
              ).map(([id, label]) => (
                <button
                  key={id}
                  className={`chip-btn ${qualityFilter === id ? "active" : ""}`}
                  onClick={() => setQualityFilter(id)}
                >
                  {label}
                </button>
              ))}
            </div>

            <div style={{ display: "flex", alignItems: "center", gap: 8, marginLeft: "auto" }}>
              <select
                className="m3-select"
                value={sortKey}
                onChange={(e) => setSortKey(e.target.value as TrackSortKey)}
              >
                <option value="default">Sort: Album Order</option>
                <option value="title">Sort: Title</option>
                <option value="artist">Sort: Artist</option>
                <option value="album">Sort: Album</option>
                <option value="quality">Sort: Highest Quality</option>
                <option value="plays">Sort: Most Played</option>
                <option value="duration">Sort: Duration</option>
                <option value="recent">Sort: Recently Added</option>
              </select>

              <button
                className="pill-btn sm"
                disabled={filteredSongs.length === 0}
                onClick={() =>
                  onPlayList([...filteredSongs].sort(() => Math.random() - 0.5), 0)
                }
              >
                <Shuffle size={14} />
                Shuffle ({filteredSongs.length})
              </button>
            </div>
          </div>

          {filteredSongs.length === 0 ? (
            <div style={{ padding: 48, textAlign: "center", color: "var(--text-muted)" }}>
              No tracks match your filter.
            </div>
          ) : (
            renderTrackRows(filteredSongs)
          )}
        </>
      )}

      {subTab === "albums" && (
        <div className="albums-grid">
          {albums.map((a) => (
            <div
              key={a.album}
              className="album-card"
              onClick={() => onSelectAlbum(a.album)}
            >
              <div className="album-art-lg">
                {a.coverPath ? (
                  <img src={convertFileSrc(a.coverPath)} alt="" loading="lazy" />
                ) : (
                  <Disc3 size={44} color="var(--text-muted)" />
                )}
                {a.isHiRes && (
                  <span className="album-hires-tag">
                    {a.maxBd >= 24 ? `${a.maxBd}-BIT` : "HI-RES"}
                  </span>
                )}
              </div>
              <div className="track-title">{a.album}</div>
              <div className="track-sub">
                {a.artist} • {a.tracks.length} tracks
              </div>
            </div>
          ))}
        </div>
      )}

      {subTab === "artists" && (
        <div className="albums-grid">
          {artists.map((a) => (
            <div
              key={a.name}
              className="album-card artist-card"
              onClick={() => onSelectArtist(a.name)}
            >
              <div className="artist-avatar">
                {a.coverPath ? (
                  <img src={convertFileSrc(a.coverPath)} alt="" loading="lazy" />
                ) : (
                  <User size={40} color="var(--text-muted)" />
                )}
              </div>
              <div className="track-title" style={{ textAlign: "center" }}>
                {a.name}
              </div>
              <div className="track-sub" style={{ textAlign: "center" }}>
                {a.albums.size} albums • {a.tracks.length} tracks
              </div>
            </div>
          ))}
        </div>
      )}

      {subTab === "folders" && (
        <div>
          {selectedFolder ? (
            <div>
              <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 14 }}>
                <button className="pill-btn sm" onClick={() => setSelectedFolder(null)}>
                  <ArrowLeft size={14} />
                  All Folders
                </button>
                <code style={{ fontSize: 13, color: "var(--text-muted)" }}>{selectedFolder}</code>
              </div>
              {renderTrackRows(folders.find(([d]) => d === selectedFolder)?.[1] ?? [])}
            </div>
          ) : (
            <div className="folder-cards-grid">
              {folders.map(([dir, dirTracks]) => {
                const folderName = dir.split("/").pop() || dir;
                return (
                  <div
                    key={dir}
                    className="folder-card"
                    onClick={() => setSelectedFolder(dir)}
                  >
                    <Folder size={24} color="var(--accent)" />
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div className="track-title">{folderName}</div>
                      <div className="track-sub">{dir}</div>
                    </div>
                    <span className="badge">{dirTracks.length}</span>
                    <button
                      className="icon-btn sm"
                      title="Play Folder"
                      onClick={(e) => {
                        e.stopPropagation();
                        onPlayList(dirTracks, 0);
                      }}
                    >
                      <Play size={14} fill="currentColor" />
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {subTab === "playlists" && (
        <div>
          <div style={{ display: "flex", gap: 10, marginBottom: 16, alignItems: "center" }}>
            {!creatingPlaylist ? (
              <button className="pill-btn primary" onClick={() => setCreatingPlaylist(true)}>
                <Plus size={15} />
                New Playlist
              </button>
            ) : (
              <form
                style={{ display: "flex", gap: 8, alignItems: "center" }}
                onSubmit={(e) => {
                  e.preventDefault();
                  if (newPlaylistName.trim()) {
                    onCreatePlaylist(newPlaylistName.trim());
                    setNewPlaylistName("");
                    setCreatingPlaylist(false);
                  }
                }}
              >
                <div className="search-box">
                  <input
                    autoFocus
                    placeholder="Playlist name..."
                    value={newPlaylistName}
                    onChange={(e) => setNewPlaylistName(e.target.value)}
                  />
                </div>
                <button type="submit" className="pill-btn primary">
                  Create
                </button>
                <button
                  type="button"
                  className="pill-btn"
                  onClick={() => setCreatingPlaylist(false)}
                >
                  Cancel
                </button>
              </form>
            )}
          </div>

          <div className="albums-grid">
            {/* Smart Liked Songs Playlist */}
            <div className="album-card" onClick={() => onSelectPlaylist(-1)}>
              <div className="album-art-lg liked-cover">
                <Heart size={48} color="var(--accent)" fill="var(--accent)" />
              </div>
              <div className="track-title">Liked Songs</div>
              <div className="track-sub">
                {tracks.filter((t) => t.isFavorite).length} favorites
              </div>
            </div>

            {playlists.map((pl) => (
              <div
                key={pl.id}
                className="album-card"
                onClick={() => onSelectPlaylist(pl.id)}
              >
                <div className="album-art-lg">
                  {pl.coverPath ? (
                    <img src={convertFileSrc(pl.coverPath)} alt="" loading="lazy" />
                  ) : (
                    <ListMusic size={44} color="var(--text-muted)" />
                  )}
                </div>
                <div className="track-title">{pl.name}</div>
                <div className="track-sub">
                  {pl.trackCount} tracks • {formatLongDuration(pl.totalDurationMs)}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
