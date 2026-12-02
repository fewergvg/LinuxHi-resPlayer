import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Track } from "../types";
import { formatAudioSpec, formatTime } from "../utils";
import {
  ArrowDown,
  ArrowUp,
  Disc3,
  ListMusic,
  ListPlus,
  Trash2,
  X,
} from "lucide-react";

interface Props {
  open: boolean;
  queue: Track[];
  currentIdx: number;
  onClose: () => void;
  onJump: (index: number) => void;
  onRemove: (index: number) => void;
  onMove: (from: number, to: number) => void;
  onClear: () => void;
  onSaveAsPlaylist: (name: string) => void;
}

export function QueueDrawer({
  open,
  queue,
  currentIdx,
  onClose,
  onJump,
  onRemove,
  onMove,
  onClear,
  onSaveAsPlaylist,
}: Props) {
  const [saving, setSaving] = useState(false);
  const [playlistName, setPlaylistName] = useState("");

  if (!open) return null;

  const totalRemainingMs = queue
    .slice(Math.max(0, currentIdx))
    .reduce((acc, t) => acc + t.durationMs, 0);

  return (
    <div className="drawer-backdrop" onClick={onClose}>
      <aside className="queue-drawer" onClick={(e) => e.stopPropagation()}>
        <div className="drawer-header">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <ListMusic size={19} color="var(--accent)" />
            <div>
              <div style={{ fontWeight: 700, fontSize: 16 }}>Up Next Queue</div>
              <div className="track-sub">
                {queue.length} tracks • {formatTime(totalRemainingMs)} remaining
              </div>
            </div>
          </div>
          <button className="icon-btn sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="drawer-actions">
          {!saving ? (
            <>
              <button
                className="pill-btn sm"
                disabled={queue.length === 0}
                onClick={() => setSaving(true)}
              >
                <ListPlus size={14} />
                Save as Playlist
              </button>
              <button
                className="pill-btn sm"
                disabled={queue.length === 0}
                onClick={onClear}
              >
                <Trash2 size={14} />
                Clear
              </button>
            </>
          ) : (
            <form
              style={{ display: "flex", gap: 8, width: "100%" }}
              onSubmit={(e) => {
                e.preventDefault();
                if (playlistName.trim()) {
                  onSaveAsPlaylist(playlistName.trim());
                  setPlaylistName("");
                  setSaving(false);
                }
              }}
            >
              <input
                className="inline-input"
                autoFocus
                placeholder="Playlist name..."
                value={playlistName}
                onChange={(e) => setPlaylistName(e.target.value)}
              />
              <button type="submit" className="pill-btn primary sm">
                Save
              </button>
              <button
                type="button"
                className="pill-btn sm"
                onClick={() => setSaving(false)}
              >
                Cancel
              </button>
            </form>
          )}
        </div>

        <div className="drawer-list">
          {queue.length === 0 ? (
            <div style={{ padding: 36, textAlign: "center", color: "var(--text-muted)" }}>
              Queue is empty. Play a song or album to populate the queue.
            </div>
          ) : (
            queue.map((t, i) => {
              const isCurrent = i === currentIdx;
              return (
                <div
                  key={`${t.path}-${i}`}
                  className={`queue-row ${isCurrent ? "active" : ""}`}
                >
                  <div
                    className="queue-row-main"
                    onClick={() => onJump(i)}
                  >
                    <div className="cover-thumb sm">
                      {t.coverPath ? (
                        <img src={convertFileSrc(t.coverPath)} alt="" loading="lazy" />
                      ) : (
                        <Disc3 size={16} color="var(--text-muted)" />
                      )}
                    </div>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div className="track-title" style={{ fontSize: 13 }}>
                        {t.title}
                      </div>
                      <div className="track-sub">
                        {t.artist} • {formatAudioSpec(t)}
                      </div>
                    </div>
                  </div>
                  <div className="queue-row-controls">
                    <button
                      className="icon-btn xs"
                      disabled={i === 0}
                      title="Move up"
                      onClick={() => onMove(i, i - 1)}
                    >
                      <ArrowUp size={13} />
                    </button>
                    <button
                      className="icon-btn xs"
                      disabled={i === queue.length - 1}
                      title="Move down"
                      onClick={() => onMove(i, i + 1)}
                    >
                      <ArrowDown size={13} />
                    </button>
                    <button
                      className="icon-btn xs"
                      title="Remove from queue"
                      onClick={() => onRemove(i)}
                    >
                      <X size={13} />
                    </button>
                  </div>
                </div>
              );
            })
          )}
        </div>
      </aside>
    </div>
  );
}
