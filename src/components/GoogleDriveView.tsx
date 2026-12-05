import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AppSettings,
  GDriveCredentials,
  GDriveDownloadProgress,
  GDriveItem,
  GDriveStatus,
  Playlist,
  Track,
} from "../types";
import { formatFileSize } from "../utils";
import {
  CheckCircle2,
  ChevronRight,
  Cloud,
  CloudDownload,
  CloudOff,
  CloudUpload,
  Folder,
  FolderPlus,
  HardDrive,
  ListMusic,
  Music,
  Play,
  Plus,
  RefreshCw,
  Search,
  Trash2,
} from "lucide-react";

interface FolderCrumb {
  id: string;
  name: string;
}

type PlaylistTarget = { playlistId: number } | { newPlaylistName: string };

interface Props {
  settings: AppSettings;
  status: GDriveStatus | null;
  downloadProgress: GDriveDownloadProgress | null;
  currentTrack: Track | null;
  playlists: Playlist[];
  syncingDrive: boolean;
  onSignedIn: (st: GDriveStatus) => Promise<void>;
  onStatusChange: (st: GDriveStatus) => void;
  onPlayDriveItems: (items: GDriveItem[], startIndex: number) => void;
  onAddDriveItemsToQueue: (items: GDriveItem[]) => void;
  onAddDriveFolderToPlaylist: (
    folderId: string,
    folderName: string,
    target: PlaylistTarget
  ) => Promise<void>;
  onAddDriveItemsToPlaylist: (
    items: GDriveItem[],
    target: PlaylistTarget
  ) => Promise<void>;
  onSyncLog: () => Promise<void>;
  onRestoreLog: () => Promise<void>;
  onShowToast: (msg: string) => void;
}

function makeVirtualTrackPreview(item: GDriveItem): string {
  const parts = item.name.split(".");
  return parts.length > 1 ? parts[parts.length - 1].toUpperCase() : "AUDIO";
}

function formatBackupTime(unixSecs: number | null): string {
  if (!unixSecs) return "Never";
  return new Date(unixSecs * 1000).toLocaleString();
}

export function GoogleDriveView({
  settings,
  status,
  downloadProgress,
  currentTrack,
  playlists,
  syncingDrive,
  onSignedIn,
  onStatusChange,
  onPlayDriveItems,
  onAddDriveItemsToQueue,
  onAddDriveFolderToPlaylist,
  onAddDriveItemsToPlaylist,
  onSyncLog,
  onRestoreLog,
  onShowToast,
}: Props) {
  const [credsJson, setCredsJson] = useState("");
  const [clientId, setClientId] = useState(settings.gdrive?.clientId || "");
  const [clientSecret, setClientSecret] = useState(settings.gdrive?.clientSecret || "");
  const [authBusy, setAuthBusy] = useState(false);
  const [authMsg, setAuthMsg] = useState<{ text: string; isError?: boolean } | null>(null);

  const [breadcrumbs, setBreadcrumbs] = useState<FolderCrumb[]>([
    { id: "root", name: "My Drive" },
  ]);
  const [items, setItems] = useState<GDriveItem[]>([]);
  const [loadingFiles, setLoadingFiles] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [activeSearch, setActiveSearch] = useState("");
  const [backupBusy, setBackupBusy] = useState(false);
  const [playlistMenuKey, setPlaylistMenuKey] = useState<string | null>(null);
  const [addingToPlaylist, setAddingToPlaylist] = useState(false);

  const runPlaylistAction = async (fn: () => Promise<void>) => {
    setPlaylistMenuKey(null);
    setAddingToPlaylist(true);
    try {
      await fn();
    } finally {
      setAddingToPlaylist(false);
    }
  };

  const renderPlaylistPopover = (
    suggestedNewName: string,
    onSelectTarget: (target: PlaylistTarget) => Promise<void>
  ) => (
    <div
      className="popover-menu right"
      onClick={(e) => e.stopPropagation()}
    >
      <div className="popover-title">Add to Playlist</div>
      <button
        className="popover-item"
        disabled={addingToPlaylist}
        onClick={() => runPlaylistAction(() => onSelectTarget({ newPlaylistName: suggestedNewName }))}
      >
        + New Playlist: &ldquo;{suggestedNewName}&rdquo;
      </button>
      {playlists.length > 0 && <div className="divider" style={{ margin: "4px 0" }} />}
      {playlists.map((pl) => (
        <button
          key={pl.id}
          className="popover-item"
          disabled={addingToPlaylist}
          onClick={() => runPlaylistAction(() => onSelectTarget({ playlistId: pl.id }))}
        >
          {pl.name} ({pl.trackCount})
        </button>
      ))}
    </div>
  );

  useEffect(() => {
    setClientId(settings.gdrive?.clientId || "");
    setClientSecret(settings.gdrive?.clientSecret || "");
  }, [settings.gdrive?.clientId, settings.gdrive?.clientSecret]);

  const currentFolder = breadcrumbs[breadcrumbs.length - 1] || { id: "root", name: "My Drive" };
  const connected = Boolean(status?.connected);

  const loadFolder = useCallback(
    async (folderId: string, query: string) => {
      if (!connected) return;
      setLoadingFiles(true);
      try {
        const res = await invoke<GDriveItem[]>("gdrive_list_files", {
          folderId: query.trim() ? null : folderId,
          search: query.trim() ? query.trim() : null,
        });
        setItems(res);
      } catch (e) {
        onShowToast(`Google Drive error: ${e}`);
      } finally {
        setLoadingFiles(false);
      }
    },
    [connected, onShowToast]
  );

  useEffect(() => {
    if (connected) {
      loadFolder(currentFolder.id, activeSearch);
    } else {
      setItems([]);
    }
  }, [connected, currentFolder.id, activeSearch, loadFolder]);

  const handleParseCredsJson = async (rawText: string) => {
    setCredsJson(rawText);
    if (!rawText.trim().startsWith("{")) return;
    try {
      const parsed = await invoke<GDriveCredentials>("gdrive_parse_credentials_json", {
        raw: rawText,
      });
      setClientId(parsed.clientId);
      setClientSecret(parsed.clientSecret);
      setAuthMsg({ text: "Parsed Google OAuth Desktop credentials successfully." });
    } catch (e) {
      setAuthMsg({ text: String(e), isError: true });
    }
  };

  const handleConnect = async () => {
    const effectiveHasClient = Boolean(clientId.trim() || status?.hasOauthClient);
    if (!effectiveHasClient) {
      setAuthMsg({ text: "Enter your Google OAuth Client ID first.", isError: true });
      return;
    }
    setAuthBusy(true);
    setAuthMsg({
      text: "Browser opened — sign into Google to connect Drive & sync your listening log...",
    });
    try {
      const next = await invoke<GDriveStatus>("gdrive_connect", {
        clientId: clientId.trim(),
        clientSecret: clientSecret.trim(),
      });
      setAuthMsg(null);
      await onSignedIn(next);
    } catch (e) {
      setAuthMsg({ text: String(e), isError: true });
    } finally {
      setAuthBusy(false);
    }
  };

  const handleDisconnect = async () => {
    try {
      const next = await invoke<GDriveStatus>("gdrive_disconnect");
      onStatusChange(next);
      setBreadcrumbs([{ id: "root", name: "My Drive" }]);
      setSearchQuery("");
      setActiveSearch("");
      onShowToast("Disconnected from Google Drive");
    } catch (e) {
      onShowToast(`Disconnect failed: ${e}`);
    }
  };

  const handleClearCache = async () => {
    try {
      const next = await invoke<GDriveStatus>("gdrive_clear_cache");
      onStatusChange(next);
      await loadFolder(currentFolder.id, activeSearch);
      onShowToast("Cleared Google Drive audio cache");
    } catch (e) {
      onShowToast(`Failed to clear cache: ${e}`);
    }
  };

  const folders = items.filter((i) => i.isFolder);
  const audioFiles = items.filter((i) => !i.isFolder);

  return (
    <div className="drive-view">
      {/* Header */}
      <div className="top-bar" style={{ flexWrap: "wrap", gap: 12 }}>
        <div>
          <div className="page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <Cloud size={22} color="var(--accent)" />
            <span>Google Drive</span>
            <span className={`badge ${connected ? "lossless" : ""}`}>
              {connected ? status?.userEmail || "Connected" : "Not Linked"}
            </span>
          </div>
          <div className="track-sub">
            Stream lossless music from Google Drive in bit-perfect quality &amp; back up your Listening Log
          </div>
        </div>

        {connected && (
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <button
              className="pill-btn primary"
              disabled={backupBusy || syncingDrive}
              onClick={async () => {
                setBackupBusy(true);
                try {
                  await onSyncLog();
                } finally {
                  setBackupBusy(false);
                }
              }}
            >
              <RefreshCw size={15} className={backupBusy || syncingDrive ? "spin" : ""} />
              {backupBusy || syncingDrive ? "Syncing..." : "Sync Log Now"}
            </button>

            <button
              className="pill-btn"
              disabled={backupBusy || syncingDrive}
              onClick={async () => {
                setBackupBusy(true);
                try {
                  await onRestoreLog();
                } finally {
                  setBackupBusy(false);
                }
              }}
            >
              <CloudDownload size={15} />
              Restore Log
            </button>

            <button className="pill-btn" onClick={handleDisconnect}>
              <CloudOff size={15} />
              Sign Out
            </button>
          </div>
        )}
      </div>

      {/* Download progress banner */}
      {downloadProgress && (
        <div className="scan-banner">
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12.5, fontWeight: 600 }}>
            <span>Buffering from Google Drive: {downloadProgress.name}</span>
            <span>
              {formatFileSize(downloadProgress.downloadedBytes)}
              {downloadProgress.totalBytes > 0
                ? ` / ${formatFileSize(downloadProgress.totalBytes)}`
                : ""}
            </span>
          </div>
          <div className="scan-progress-track">
            <div
              className="scan-progress-fill"
              style={{
                width: `${
                  downloadProgress.totalBytes > 0
                    ? Math.min(
                        100,
                        (downloadProgress.downloadedBytes / downloadProgress.totalBytes) * 100
                      )
                    : 40
                }%`,
              }}
            />
          </div>
        </div>
      )}

      {!connected ? (
        <div className="card" style={{ maxWidth: 760 }}>
          <div className="card-heading">
            <Cloud size={18} color="var(--accent)" />
            <span>Sign in with Google (Cross-Device Log Sync &amp; Drive Music)</span>
          </div>

          <div
            className="track-sub"
            style={{ whiteSpace: "normal", lineHeight: 1.55, marginTop: 10, fontSize: 13 }}
          >
            Sign in with your Google Account to automatically pull and push your Symphotific Listening Log across any device, and stream lossless music from Google Drive.
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 12, marginTop: 14 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
              <button
                className="pill-btn primary lg"
                disabled={authBusy || (!clientId.trim() && !status?.hasOauthClient)}
                onClick={handleConnect}
              >
                <CheckCircle2 size={16} />
                {authBusy ? "Waiting for Browser Sign-In..." : "Sign in with Google"}
              </button>
              {status?.hasOauthClient && (
                <span className="badge lossless">OAuth Client Ready — 1-Click Sign-In</span>
              )}
            </div>

            <details open={!status?.hasOauthClient} style={{ marginTop: 4 }}>
              <summary
                className="track-sub"
                style={{ cursor: "pointer", fontWeight: 600, userSelect: "none" }}
              >
                {status?.hasOauthClient
                  ? "Advanced: Custom Google OAuth Credentials"
                  : "Google OAuth Desktop Credentials Setup (First-Time)"}
              </summary>
              <div style={{ display: "flex", flexDirection: "column", gap: 10, marginTop: 10 }}>
                <div
                  className="track-sub"
                  style={{ whiteSpace: "normal", lineHeight: 1.55, fontSize: 12.5 }}
                >
                  1. In <strong>Google Cloud Console</strong>, enable the <strong>Google Drive API</strong>.<br />
                  2. Create an <strong>OAuth Client ID → Desktop app</strong> credential.<br />
                  3. Paste your downloaded <code>credentials.json</code> (or enter Client ID &amp; Secret manually).
                </div>
                <textarea
                  className="lastfm-input"
                  rows={4}
                  placeholder='Paste Google OAuth Desktop credentials.json here (optional helper)...'
                  value={credsJson}
                  onChange={(e) => handleParseCredsJson(e.target.value)}
                />
                <div className="lastfm-form-grid">
                  <input
                    className="lastfm-input"
                    placeholder="Google OAuth Client ID (...apps.googleusercontent.com)"
                    value={clientId}
                    onChange={(e) => setClientId(e.target.value)}
                  />
                  <input
                    className="lastfm-input"
                    type="password"
                    placeholder="Google OAuth Client Secret"
                    value={clientSecret}
                    onChange={(e) => setClientSecret(e.target.value)}
                  />
                </div>
              </div>
            </details>

            {authMsg && (
              <div className={`lastfm-status-msg ${authMsg.isError ? "error" : ""}`}>
                {authMsg.text}
              </div>
            )}
          </div>
        </div>
      ) : (
        <>
          {/* Cloud Status & Cache Bar */}
          <div className="drive-status-strip">
            <div className="drive-status-pill">
              <CloudUpload size={15} color="var(--accent)" />
              <span>
                Last cross-device sync: <strong>{formatBackupTime(status?.lastBackupAt ?? null)}</strong>
                {status?.lastBackupCount !== null && status?.lastBackupCount !== undefined
                  ? ` (${status.lastBackupCount} plays)`
                  : ""}
              </span>
            </div>

            <div className="drive-status-pill">
              <HardDrive size={15} color="var(--accent)" />
              <span>
                Audio cache:{" "}
                <strong>
                  {formatFileSize(status?.cacheBytes ?? 0)} ({status?.cachedFiles ?? 0} tracks)
                </strong>
              </span>
              {(status?.cachedFiles ?? 0) > 0 && (
                <button
                  className="icon-btn xs"
                  title="Clear cached Google Drive audio files"
                  onClick={handleClearCache}
                >
                  <Trash2 size={13} />
                </button>
              )}
            </div>
          </div>

          {/* Breadcrumbs + Search + Actions */}
          <div className="filter-bar">
            <div className="drive-breadcrumbs">
              {breadcrumbs.map((crumb, idx) => (
                <button
                  key={crumb.id}
                  className={`filter-chip ${
                    idx === breadcrumbs.length - 1 && !activeSearch ? "active" : ""
                  }`}
                  onClick={() => {
                    setActiveSearch("");
                    setSearchQuery("");
                    setBreadcrumbs((prev) => prev.slice(0, idx + 1));
                  }}
                >
                  {idx > 0 && <ChevronRight size={13} />}
                  <span>{crumb.name}</span>
                </button>
              ))}
              {activeSearch && (
                <span className="badge accent">Search: "{activeSearch}"</span>
              )}
            </div>

            <div className="search-box" style={{ flex: 1, minWidth: 220 }}>
              <Search size={15} color="var(--text-muted)" />
              <input
                placeholder="Search all audio files in Google Drive (press Enter)..."
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    setActiveSearch(searchQuery.trim());
                  } else if (e.key === "Escape") {
                    setSearchQuery("");
                    setActiveSearch("");
                  }
                }}
              />
            </div>

            {activeSearch && (
              <button
                className="pill-btn sm"
                onClick={() => {
                  setSearchQuery("");
                  setActiveSearch("");
                }}
              >
                Clear Search
              </button>
            )}

            <button
              className="pill-btn sm"
              disabled={loadingFiles}
              onClick={() => loadFolder(currentFolder.id, activeSearch)}
            >
              <RefreshCw size={14} className={loadingFiles ? "spin" : ""} />
              Refresh
            </button>

            {audioFiles.length > 0 && (
              <>
                <button
                  className="pill-btn primary sm"
                  onClick={() => onPlayDriveItems(audioFiles, 0)}
                >
                  <Play size={14} fill="currentColor" />
                  Play Folder ({audioFiles.length})
                </button>
                <button
                  className="pill-btn sm"
                  onClick={() => onAddDriveItemsToQueue(audioFiles)}
                >
                  <ListMusic size={14} />
                  Queue All
                </button>
              </>
            )}

            {((!activeSearch && (folders.length > 0 || audioFiles.length > 0)) ||
              (activeSearch && audioFiles.length > 0)) && (
              <div style={{ position: "relative" }}>
                <button
                  className="pill-btn sm"
                  disabled={addingToPlaylist}
                  onClick={() =>
                    setPlaylistMenuKey(
                      playlistMenuKey === "current-folder" ? null : "current-folder"
                    )
                  }
                  title={
                    activeSearch
                      ? "Add search results to a playlist"
                      : "Recursively add this entire Google Drive folder (including subfolders) to a playlist"
                  }
                >
                  <FolderPlus size={14} />
                  {addingToPlaylist
                    ? "Adding..."
                    : activeSearch
                      ? "Add Results to Playlist"
                      : "Add Folder to Playlist"}
                </button>
                {playlistMenuKey === "current-folder" &&
                  renderPlaylistPopover(
                    activeSearch ? `Drive: ${activeSearch}` : currentFolder.name,
                    (target) =>
                      activeSearch
                        ? onAddDriveItemsToPlaylist(audioFiles, target)
                        : onAddDriveFolderToPlaylist(currentFolder.id, currentFolder.name, target)
                  )}
              </div>
            )}
          </div>

          {loadingFiles ? (
            <div className="empty-state-card">
              <div className="spinner" />
              <div className="track-sub">Loading files from Google Drive...</div>
            </div>
          ) : folders.length === 0 && audioFiles.length === 0 ? (
            <div className="empty-state-card">
              <Cloud size={40} opacity={0.35} />
              <div style={{ fontWeight: 700 }}>No folders or supported audio files here</div>
              <div className="track-sub">
                Supports FLAC, WAV, AIFF, ALAC/M4A, DSF/DFF, Opus, OGG, MP3, APE, WavPack.
              </div>
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
              {folders.length > 0 && (
                <div>
                  <div className="section-label" style={{ marginBottom: 8 }}>
                    Folders ({folders.length})
                  </div>
                  <div className="drive-folders-grid">
                    {folders.map((folder) => {
                      const menuId = `folder:${folder.id}`;
                      return (
                        <div
                          key={folder.id}
                          className="drive-folder-card"
                          onClick={() => {
                            setPlaylistMenuKey(null);
                            setActiveSearch("");
                            setSearchQuery("");
                            setBreadcrumbs((prev) => [
                              ...prev,
                              { id: folder.id, name: folder.name },
                            ]);
                          }}
                        >
                          <Folder size={19} color="var(--accent)" />
                          <span className="track-title" style={{ flex: 1 }}>
                            {folder.name}
                          </span>
                          <div
                            style={{ position: "relative" }}
                            onClick={(e) => e.stopPropagation()}
                          >
                            <button
                              className="icon-btn xs"
                              title={`Add "${folder.name}" folder to playlist`}
                              disabled={addingToPlaylist}
                              onClick={() =>
                                setPlaylistMenuKey(playlistMenuKey === menuId ? null : menuId)
                              }
                            >
                              <Plus size={14} />
                            </button>
                            {playlistMenuKey === menuId &&
                              renderPlaylistPopover(folder.name, (target) =>
                                onAddDriveFolderToPlaylist(folder.id, folder.name, target)
                              )}
                          </div>
                          <ChevronRight size={15} color="var(--text-muted)" />
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              {audioFiles.length > 0 && (
                <div>
                  <div className="section-label" style={{ marginBottom: 8 }}>
                    Audio Tracks ({audioFiles.length})
                  </div>
                  <div className="track-list">
                    {audioFiles.map((file, idx) => {
                      const isPlayingThis = Boolean(
                        currentTrack &&
                          file.cachedPath &&
                          currentTrack.path === file.cachedPath
                      );
                      return (
                        <div
                          key={file.id}
                          className={`drive-file-row ${isPlayingThis ? "active" : ""}`}
                          onClick={() => onPlayDriveItems(audioFiles, idx)}
                        >
                          <div className="cover-thumb sm">
                            <Music size={17} color={file.cached ? "var(--accent)" : "var(--text-muted)"} />
                          </div>

                          <div style={{ minWidth: 0 }}>
                            <div className="track-title">{file.name}</div>
                            <div className="track-sub">
                              {formatFileSize(file.size)}
                              {file.cached ? " • Cached locally for bit-perfect playback" : " • Stream from Google Drive"}
                            </div>
                          </div>

                          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                            <span className="badge accent">{makeVirtualTrackPreview(file)}</span>
                            {file.cached && <span className="badge lossless">Cached</span>}
                          </div>

                          <div
                            style={{ display: "flex", alignItems: "center", gap: 4 }}
                            onClick={(e) => e.stopPropagation()}
                          >
                            <button
                              className="icon-btn sm"
                              title="Add to queue"
                              onClick={() => onAddDriveItemsToQueue([file])}
                            >
                              <ListMusic size={15} />
                            </button>
                            <div style={{ position: "relative" }}>
                              <button
                                className="icon-btn sm"
                                title="Add track to playlist"
                                disabled={addingToPlaylist}
                                onClick={() => {
                                  const menuId = `file:${file.id}`;
                                  setPlaylistMenuKey(playlistMenuKey === menuId ? null : menuId);
                                }}
                              >
                                <Plus size={15} />
                              </button>
                              {playlistMenuKey === `file:${file.id}` &&
                                renderPlaylistPopover(currentFolder.name, (target) =>
                                  onAddDriveItemsToPlaylist([file], target)
                                )}
                            </div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
}
