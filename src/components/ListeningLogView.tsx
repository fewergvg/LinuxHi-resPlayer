import { useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ListeningLogEntry, Track } from "../types";
import {
  formatAudioSpec,
  formatLongDuration,
  formatTime,
  isHiResTrack,
  isLosslessTrack,
} from "../utils";
import {
  Clock,
  CloudDownload,
  CloudUpload,
  Disc3,
  Download,
  History,
  RefreshCw,
  Search,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";

type TimeRange = "all" | "today" | "7d" | "30d";
type ExportFormat = "csv" | "json" | "md" | "m3u8";

interface ExportOptions {
  format: ExportFormat;
  fromTs: number | null;
  search: string;
  hiresOnly: boolean;
  bitPerfectOnly: boolean;
}

interface Props {
  entries: ListeningLogEntry[];
  loading: boolean;
  tracks: Track[];
  currentTrack: Track | null;
  driveConnected: boolean;
  driveEmail: string | null;
  lastSyncedAt: number | null;
  syncingDrive: boolean;
  autoSyncEnabled: boolean;
  onRefresh: () => void;
  onPlayEntry: (entry: ListeningLogEntry) => void;
  onDeleteEntry: (id: number) => void;
  onClearAll: () => void;
  onExport: (opts: ExportOptions) => Promise<void>;
  onSyncWithDrive: () => Promise<void>;
  onRestoreFromDrive: () => Promise<void>;
  onOpenDrive: () => void;
}

function getTimeCutoffUnix(range: TimeRange): number | null {
  if (range === "all") return null;
  const now = new Date();
  if (range === "today") {
    const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    return Math.floor(start.getTime() / 1000);
  }
  const days = range === "7d" ? 7 : 30;
  return Math.floor(Date.now() / 1000) - days * 86_400;
}

function formatDayLabel(playedAtUnix: number): string {
  const date = new Date(playedAtUnix * 1000);
  const now = new Date();
  const todayKey = `${now.getFullYear()}-${now.getMonth()}-${now.getDate()}`;
  const yest = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  const yestKey = `${yest.getFullYear()}-${yest.getMonth()}-${yest.getDate()}`;
  const key = `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;
  if (key === todayKey) return "Today";
  if (key === yestKey) return "Yesterday";
  return date.toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    year: date.getFullYear() === now.getFullYear() ? undefined : "numeric",
  });
}

function formatClockTime(playedAtUnix: number): string {
  return new Date(playedAtUnix * 1000).toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function ListeningLogView({
  entries,
  loading,
  tracks,
  currentTrack,
  driveConnected,
  driveEmail,
  lastSyncedAt,
  syncingDrive,
  autoSyncEnabled,
  onRefresh,
  onPlayEntry,
  onDeleteEntry,
  onClearAll,
  onExport,
  onSyncWithDrive,
  onRestoreFromDrive,
  onOpenDrive,
}: Props) {
  const [range, setRange] = useState<TimeRange>("all");
  const [search, setSearch] = useState("");
  const [hiresOnly, setHiresOnly] = useState(false);
  const [bitPerfectOnly, setBitPerfectOnly] = useState(false);
  const [exportFormat, setExportFormat] = useState<ExportFormat>("csv");
  const [exporting, setExporting] = useState(false);
  const [driveBusy, setDriveBusy] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);

  const trackCoverFallback = useMemo(() => {
    const map = new Map<string, string>();
    for (const t of tracks) {
      if (t.coverPath) map.set(t.path, t.coverPath);
    }
    return map;
  }, [tracks]);

  const fromTs = useMemo(() => getTimeCutoffUnix(range), [range]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return entries.filter((e) => {
      if (fromTs !== null && e.playedAt < fromTs) return false;
      if (hiresOnly && !isHiResTrack(e)) return false;
      if (bitPerfectOnly && !e.bitPerfect) return false;
      if (q) {
        const hit =
          e.title.toLowerCase().includes(q) ||
          e.artist.toLowerCase().includes(q) ||
          e.album.toLowerCase().includes(q) ||
          e.format.toLowerCase().includes(q) ||
          (e.audioDevice || "").toLowerCase().includes(q);
        if (!hit) return false;
      }
      return true;
    });
  }, [entries, fromTs, hiresOnly, bitPerfectOnly, search]);

  const summary = useMemo(() => {
    let totalMs = 0;
    let hiResPlays = 0;
    let losslessPlays = 0;
    let bitPerfectPlays = 0;
    const uniqueTracks = new Set<string>();
    const artistCounts = new Map<string, { artist: string; count: number; ms: number }>();
    const trackCounts = new Map<
      string,
      { title: string; artist: string; count: number; entry: ListeningLogEntry }
    >();

    for (const e of filtered) {
      totalMs += e.durationMs;
      if (isHiResTrack(e)) hiResPlays++;
      if (isLosslessTrack(e)) losslessPlays++;
      if (e.bitPerfect) bitPerfectPlays++;
      uniqueTracks.add(e.trackPath);

      const aKey = e.artist || "Unknown Artist";
      const prevA = artistCounts.get(aKey);
      if (prevA) {
        prevA.count += 1;
        prevA.ms += e.durationMs;
      } else {
        artistCounts.set(aKey, { artist: aKey, count: 1, ms: e.durationMs });
      }

      const prevT = trackCounts.get(e.trackPath);
      if (prevT) {
        prevT.count += 1;
      } else {
        trackCounts.set(e.trackPath, {
          title: e.title,
          artist: e.artist,
          count: 1,
          entry: e,
        });
      }
    }

    const topArtists = Array.from(artistCounts.values())
      .sort((a, b) => b.count - a.count || b.ms - a.ms)
      .slice(0, 5);
    const topTracks = Array.from(trackCounts.values())
      .sort((a, b) => b.count - a.count)
      .slice(0, 5);

    return {
      totalMs,
      hiResPlays,
      losslessPlays,
      bitPerfectPlays,
      uniqueTracks: uniqueTracks.size,
      uniqueArtists: artistCounts.size,
      topArtists,
      topTracks,
    };
  }, [filtered]);

  const groupedByDay = useMemo(() => {
    const groups: {
      dayKey: string;
      label: string;
      totalMs: number;
      items: ListeningLogEntry[];
    }[] = [];
    const indexByDay = new Map<string, number>();

    for (const e of filtered) {
      const d = new Date(e.playedAt * 1000);
      const dayKey = `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
      const existingIdx = indexByDay.get(dayKey);
      if (existingIdx !== undefined) {
        groups[existingIdx].items.push(e);
        groups[existingIdx].totalMs += e.durationMs;
      } else {
        indexByDay.set(dayKey, groups.length);
        groups.push({
          dayKey,
          label: formatDayLabel(e.playedAt),
          totalMs: e.durationMs,
          items: [e],
        });
      }
    }
    return groups;
  }, [filtered]);

  const handleExportClick = async () => {
    setExporting(true);
    try {
      await onExport({
        format: exportFormat,
        fromTs,
        search,
        hiresOnly,
        bitPerfectOnly,
      });
    } finally {
      setExporting(false);
    }
  };

  const handleClearClick = () => {
    if (!confirmClear) {
      setConfirmClear(true);
      window.setTimeout(() => setConfirmClear(false), 3500);
      return;
    }
    setConfirmClear(false);
    onClearAll();
  };

  return (
    <div className="log-view">
      {/* Header + Export Controls */}
      <div className="top-bar" style={{ flexWrap: "wrap", gap: 12 }}>
        <div>
          <div className="page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <History size={22} color="var(--accent)" />
            <span>Listening Log</span>
            {driveConnected && (
              <span className="badge lossless" title={driveEmail || "Google Sync Active"}>
                {syncingDrive
                  ? "Syncing..."
                  : autoSyncEnabled
                    ? `Auto-Sync (${driveEmail || "Google"})`
                    : `Google (${driveEmail || "Linked"})`}
              </span>
            )}
          </div>
          <div className="track-sub">
            {filtered.length} play{filtered.length === 1 ? "" : "s"} •{" "}
            {formatLongDuration(summary.totalMs)} total
            {driveConnected && lastSyncedAt
              ? ` • Synced ${new Date(lastSyncedAt * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`
              : ""}
          </div>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <select
            className="lastfm-input"
            style={{ padding: "8px 12px", fontSize: 12.5, fontWeight: 600 }}
            value={exportFormat}
            onChange={(e) => setExportFormat(e.target.value as ExportFormat)}
            title="Select export format"
          >
            <option value="csv">CSV (.csv)</option>
            <option value="json">JSON (.json)</option>
            <option value="md">Markdown (.md)</option>
            <option value="m3u8">M3U8 Playlist (.m3u8)</option>
          </select>

          <button
            className="pill-btn primary"
            disabled={filtered.length === 0 || exporting}
            onClick={handleExportClick}
            title="Export filtered listening log to file"
          >
            <Download size={15} />
            {exporting ? "Exporting..." : "Export"}
          </button>

          {driveConnected ? (
            <>
              <button
                className="pill-btn"
                disabled={driveBusy || syncingDrive}
                onClick={async () => {
                  setDriveBusy(true);
                  try {
                    await onSyncWithDrive();
                  } finally {
                    setDriveBusy(false);
                  }
                }}
                title="2-way sync listening log with Google Drive across all devices"
              >
                <RefreshCw size={14} className={driveBusy || syncingDrive ? "spin" : ""} />
                {driveBusy || syncingDrive ? "Syncing..." : "Sync Now"}
              </button>
              <button
                className="pill-btn"
                disabled={driveBusy || syncingDrive}
                onClick={async () => {
                  setDriveBusy(true);
                  try {
                    await onRestoreFromDrive();
                  } finally {
                    setDriveBusy(false);
                  }
                }}
                title="Pull & merge listening log from Google Drive"
              >
                <CloudDownload size={14} />
                Restore
              </button>
            </>
          ) : (
            <button
              className="pill-btn"
              onClick={onOpenDrive}
              title="Sign in with Google to automatically sync your listening log across devices"
            >
              <CloudUpload size={14} />
              Sign in with Google
            </button>
          )}

          <button className="pill-btn" onClick={onRefresh} disabled={loading} title="Refresh log">
            <RefreshCw size={14} className={loading ? "spin" : ""} />
            Refresh
          </button>

          {entries.length > 0 && (
            <button
              className={`pill-btn ${confirmClear ? "danger" : ""}`}
              onClick={handleClearClick}
              title="Clear listening history"
            >
              <Trash2 size={14} />
              {confirmClear ? "Click to Confirm" : "Clear"}
            </button>
          )}
        </div>
      </div>

      {/* KPI Summary Cards */}
      <div className="log-stats-grid">
        <div className="log-stat-card">
          <div className="log-stat-label">Total Plays</div>
          <div className="log-stat-value">{filtered.length}</div>
          <div className="track-sub">{summary.uniqueTracks} unique tracks</div>
        </div>

        <div className="log-stat-card">
          <div className="log-stat-label">Listening Time</div>
          <div className="log-stat-value">{formatLongDuration(summary.totalMs)}</div>
          <div className="track-sub">{summary.uniqueArtists} artists</div>
        </div>

        <div className="log-stat-card">
          <div className="log-stat-label">Lossless / Hi-Res</div>
          <div className="log-stat-value">
            {filtered.length > 0
              ? `${Math.round((summary.losslessPlays / filtered.length) * 100)}%`
              : "—"}
          </div>
          <div className="track-sub">{summary.hiResPlays} Hi-Res plays</div>
        </div>

        <div className="log-stat-card">
          <div className="log-stat-label">Bit-Perfect Sessions</div>
          <div className="log-stat-value">
            {filtered.length > 0
              ? `${Math.round((summary.bitPerfectPlays / filtered.length) * 100)}%`
              : "—"}
          </div>
          <div className="track-sub">{summary.bitPerfectPlays} bit-perfect plays</div>
        </div>
      </div>

      {/* Top Artists & Top Tracks */}
      {filtered.length > 0 && (
        <div className="log-charts-grid">
          <div className="card">
            <div className="card-heading">
              <Sparkles size={16} color="var(--accent)" />
              <span>Top Artists</span>
            </div>
            <div className="log-bars-list">
              {summary.topArtists.map((a) => {
                const max = summary.topArtists[0]?.count || 1;
                const pct = Math.max(8, Math.round((a.count / max) * 100));
                return (
                  <div key={a.artist} className="log-bar-row">
                    <div className="log-bar-meta">
                      <span className="track-title" style={{ fontSize: 13 }}>
                        {a.artist}
                      </span>
                      <span className="track-sub">
                        {a.count} play{a.count === 1 ? "" : "s"} • {formatLongDuration(a.ms)}
                      </span>
                    </div>
                    <div className="log-bar-track">
                      <div className="log-bar-fill" style={{ width: `${pct}%` }} />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          <div className="card">
            <div className="card-heading">
              <Clock size={16} color="var(--accent)" />
              <span>Most Played Tracks</span>
            </div>
            <div className="log-bars-list">
              {summary.topTracks.map((t) => {
                const max = summary.topTracks[0]?.count || 1;
                const pct = Math.max(8, Math.round((t.count / max) * 100));
                return (
                  <div
                    key={t.entry.trackPath}
                    className="log-bar-row clickable"
                    onClick={() => onPlayEntry(t.entry)}
                    title="Click to play"
                  >
                    <div className="log-bar-meta">
                      <span className="track-title" style={{ fontSize: 13 }}>
                        {t.title} — <span style={{ color: "var(--text-muted)" }}>{t.artist}</span>
                      </span>
                      <span className="track-sub">
                        {t.count} play{t.count === 1 ? "" : "s"}
                      </span>
                    </div>
                    <div className="log-bar-track">
                      <div className="log-bar-fill" style={{ width: `${pct}%` }} />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* Filter Bar */}
      <div className="filter-bar">
        <div className="segmented-tabs">
          {(
            [
              ["all", "All Time"],
              ["today", "Today"],
              ["7d", "7 Days"],
              ["30d", "30 Days"],
            ] as [TimeRange, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              className={`seg-btn ${range === id ? "active" : ""}`}
              onClick={() => setRange(id)}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="search-box" style={{ flex: 1, minWidth: 220 }}>
          <Search size={15} color="var(--text-muted)" />
          <input
            placeholder="Search title, artist, album, format, device..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>

        <button
          className={`filter-chip ${hiresOnly ? "active" : ""}`}
          onClick={() => setHiresOnly((v) => !v)}
        >
          Hi-Res Only
        </button>
        <button
          className={`filter-chip ${bitPerfectOnly ? "active" : ""}`}
          onClick={() => setBitPerfectOnly((v) => !v)}
        >
          Bit-Perfect Only
        </button>
      </div>

      {/* Chronological Timeline */}
      {groupedByDay.length === 0 ? (
        <div className="empty-state-card">
          <History size={42} opacity={0.35} />
          <div style={{ fontWeight: 700, fontSize: 16 }}>
            {entries.length === 0 ? "No listening history yet" : "No entries match your filters"}
          </div>
          <div className="track-sub">
            {entries.length === 0
              ? "Play any track to start recording your audiophile listening log."
              : "Try clearing your search query or expanding the timeframe."}
          </div>
        </div>
      ) : (
        <div className="log-timeline">
          {groupedByDay.map((group) => (
            <div key={group.dayKey} className="log-day-group">
              <div className="log-day-header">
                <span style={{ fontWeight: 700, fontSize: 14 }}>{group.label}</span>
                <span className="track-sub">
                  {group.items.length} play{group.items.length === 1 ? "" : "s"} •{" "}
                  {formatLongDuration(group.totalMs)}
                </span>
              </div>

              <div className="track-list">
                {group.items.map((entry) => {
                  const cover = entry.coverPath || trackCoverFallback.get(entry.trackPath) || null;
                  const active = currentTrack?.path === entry.trackPath;
                  const hiRes = isHiResTrack(entry);

                  return (
                    <div
                      key={entry.id}
                      className={`log-row ${active ? "active" : ""}`}
                      onClick={() => onPlayEntry(entry)}
                    >
                      <div className="cover-thumb sm">
                        {cover ? (
                          <img src={convertFileSrc(cover)} alt="" loading="lazy" />
                        ) : (
                          <Disc3 size={18} color="var(--text-muted)" />
                        )}
                      </div>

                      <div style={{ minWidth: 0 }}>
                        <div className="track-title">{entry.title}</div>
                        <div className="track-sub">
                          {entry.artist} — {entry.album}
                        </div>
                      </div>

                      <div className="log-badges">
                        {hiRes && <span className="badge hires">HI-RES</span>}
                        <span className="badge accent">{formatAudioSpec(entry)}</span>
                        {entry.bitPerfect && (
                          <span className="badge lossless" title={entry.audioDevice || "Bit-Perfect"}>
                            <ShieldCheck size={11} />
                            Bit-Perfect
                          </span>
                        )}
                      </div>

                      <div className="log-time">
                        <span>{formatClockTime(entry.playedAt)}</span>
                        <span className="track-dur">{formatTime(entry.durationMs)}</span>
                      </div>

                      <button
                        className="icon-btn xs log-del-btn"
                        title="Remove from log"
                        onClick={(e) => {
                          e.stopPropagation();
                          onDeleteEntry(entry.id);
                        }}
                      >
                        <Trash2 size={14} />
                      </button>
                    </div>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
