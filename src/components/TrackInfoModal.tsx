import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Track, TrackTechnicalInfo } from "../types";
import { formatFileSize, formatSampleRate, formatTime } from "../utils";
import { Disc3, FileAudio, X } from "lucide-react";

interface Props {
  track: Track | null;
  onClose: () => void;
}

export function TrackInfoModal({ track, onClose }: Props) {
  const [info, setInfo] = useState<TrackTechnicalInfo | null>(null);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (!track) return;
    setLoading(true);
    setErr(null);
    invoke<TrackTechnicalInfo>("get_track_technical_info", { path: track.path })
      .then(setInfo)
      .catch((e) => setErr(String(e)))
      .finally(() => setLoading(false));
  }, [track?.path]);

  if (!track) return null;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-sheet wide" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
            <FileAudio size={20} color="var(--accent)" />
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 17, fontWeight: 700 }} className="truncate">
                {track.title}
              </div>
              <div className="track-sub">
                {track.artist} — {track.album}
              </div>
            </div>
          </div>
          <button className="icon-btn sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        {loading && (
          <div style={{ padding: 32, textAlign: "center", color: "var(--text-muted)" }}>
            Inspecting audio headers and metadata...
          </div>
        )}

        {err && <div className="error-banner">{err}</div>}

        {info && (
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <span className="badge accent">{info.format}</span>
              {info.isHiRes && <span className="badge hires">HI-RES AUDIO</span>}
              {info.isLossless && <span className="badge lossless">LOSSLESS</span>}
              {info.replaygainTrack !== null && (
                <span className="badge">
                  RG Track: {info.replaygainTrack > 0 ? "+" : ""}
                  {info.replaygainTrack.toFixed(2)} dB
                </span>
              )}
              {info.replaygainAlbum !== null && (
                <span className="badge">
                  RG Album: {info.replaygainAlbum > 0 ? "+" : ""}
                  {info.replaygainAlbum.toFixed(2)} dB
                </span>
              )}
            </div>

            <div className="telemetry-grid">
              <div className="telemetry-item">
                <div className="telemetry-label">Sample Rate</div>
                <div className="telemetry-value">{formatSampleRate(info.sampleRate)}</div>
              </div>
              <div className="telemetry-item">
                <div className="telemetry-label">Bit Depth</div>
                <div className="telemetry-value">
                  {info.bitDepth ? `${info.bitDepth}-bit` : "Lossy / Variable"}
                </div>
              </div>
              <div className="telemetry-item">
                <div className="telemetry-label">Bitrate</div>
                <div className="telemetry-value">
                  {info.bitrateKbps ? `${info.bitrateKbps} kbps` : "—"}
                </div>
              </div>
              <div className="telemetry-item">
                <div className="telemetry-label">Channels</div>
                <div className="telemetry-value">
                  {info.channels === 2 ? "2 (Stereo)" : info.channels ?? "—"}
                </div>
              </div>
              <div className="telemetry-item">
                <div className="telemetry-label">Duration</div>
                <div className="telemetry-value">{formatTime(info.durationMs)}</div>
              </div>
              <div className="telemetry-item">
                <div className="telemetry-label">File Size</div>
                <div className="telemetry-value">{formatFileSize(info.fileSize)}</div>
              </div>
            </div>

            <div className="path-box">
              <Disc3 size={14} color="var(--text-muted)" />
              <code>{info.path}</code>
            </div>

            {info.tags.length > 0 && (
              <div className="tags-table">
                {info.tags.map(([k, v], i) => (
                  <div key={`${k}-${i}`} className="tags-row">
                    <span className="tags-key">{k}</span>
                    <span className="tags-val">{v}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
