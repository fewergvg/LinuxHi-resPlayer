import { PlaybackState, Track } from "../types";
import { formatSampleRate } from "../utils";
import {
  AudioLines,
  CheckCircle2,
  Cpu,
  Disc3,
  ShieldCheck,
  Sliders,
  Sparkles,
  Speaker,
  TriangleAlert,
  X,
} from "lucide-react";

interface CardProps {
  playback: PlaybackState;
  track: Track | null;
  compact?: boolean;
}

export function SignalPathDiagram({ playback, track, compact }: CardProps) {
  const sp = playback.signalPath;
  const hw = playback.hardwareParams;

  const statusMeta = (() => {
    switch (sp.status) {
      case "bit-perfect":
        return {
          color: "#34d399",
          label: "BIT-PERFECT",
          icon: <ShieldCheck size={16} />,
        };
      case "lossless":
        return {
          color: "#38bdf8",
          label: "LOSSLESS",
          icon: <CheckCircle2 size={16} />,
        };
      case "dsp":
        return {
          color: "#c084fc",
          label: "DSP ACTIVE",
          icon: <Sliders size={16} />,
        };
      case "resampled":
        return {
          color: "#fbbf24",
          label: "RESAMPLED",
          icon: <TriangleAlert size={16} />,
        };
      default:
        return {
          color: "var(--text-muted)",
          label: "IDLE",
          icon: <AudioLines size={16} />,
        };
    }
  })();

  const stages = [
    {
      icon: <Disc3 size={16} />,
      title: "Source File",
      primary: track
        ? `${track.format} • ${track.bitDepth ? `${track.bitDepth}-bit / ` : ""}${formatSampleRate(track.sampleRate)}`
        : sp.sourceFormat || "No track loaded",
      secondary: track?.bitrateKbps
        ? `${track.bitrateKbps} kbps • ${track.channels === 2 ? "Stereo" : `${track.channels ?? 2}ch`}`
        : "Local storage",
      dotColor: "#34d399",
    },
    {
      icon: <Cpu size={16} />,
      title: "Lossless Decoder (mpv / FFmpeg)",
      primary: sp.decoderSampleRate
        ? `${(playback.codec || sp.sourceFormat || "PCM").toUpperCase()} → ${sp.decoderFormat || "native"} @ ${formatSampleRate(sp.decoderSampleRate)}`
        : "Standby",
      secondary: playback.gapless ? "Gapless buffer active" : "Standard decoding",
      dotColor: "#38bdf8",
    },
    {
      icon: <Sparkles size={16} />,
      title: "Processing & Volume",
      primary: playback.bitPerfect
        ? "Bypassed — Unity Gain (100% / 0 dB)"
        : sp.dspActive
          ? sp.dspDetails.join(" • ")
          : "Transparent (No active filters)",
      secondary: playback.bitPerfect
        ? "Resampler, EQ, ReplayGain & software mixer disabled"
        : "Software DSP & mixer path enabled",
      dotColor: playback.bitPerfect ? "#34d399" : sp.dspActive ? "#c084fc" : "#38bdf8",
    },
    {
      icon: <Speaker size={16} />,
      title: sp.exclusiveMode ? "ALSA Direct Exclusive Output" : `Output Backend (${playback.currentAo || "Auto"})`,
      primary: sp.outputSampleRate
        ? `${sp.outputFormat || "native"} @ ${formatSampleRate(sp.outputSampleRate)} (${playback.outputChannels || "stereo"})`
        : playback.audioDevice,
      secondary: playback.audioDevice,
      dotColor: sp.resampled ? "#fbbf24" : "#34d399",
    },
    {
      icon: <AudioLines size={16} />,
      title: "Kernel Hardware DAC Clock",
      primary: hw
        ? `${hw.cardDevice} • ${hw.format || "PCM"} @ ${formatSampleRate(hw.sampleRate)}`
        : "No active ALSA playback subdevice detected",
      secondary: hw
        ? `Access: ${hw.access || "MMAP"} • Period: ${hw.periodSize ?? "—"} / Buffer: ${hw.bufferSize ?? "—"}`
        : "Verified live via /proc/asound/card*/pcm*/hw_params",
      dotColor:
        hw && sp.sourceSampleRate && hw.sampleRate === sp.sourceSampleRate
          ? "#34d399"
          : hw && sp.resampled
            ? "#fbbf24"
            : "var(--text-muted)",
    },
  ];

  return (
    <div className={`signal-path-box ${compact ? "compact" : ""}`}>
      <div className="signal-path-banner" style={{ borderColor: `${statusMeta.color}44` }}>
        <span className="signal-dot" style={{ background: statusMeta.color, boxShadow: `0 0 12px ${statusMeta.color}` }} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 6, color: statusMeta.color, fontWeight: 800, fontSize: 12, letterSpacing: "0.06em" }}>
            {statusMeta.icon}
            {statusMeta.label}
          </div>
          <div style={{ fontSize: 13, color: "var(--text)", marginTop: 2 }}>{sp.summary}</div>
        </div>
      </div>

      <div className="signal-stages">
        {stages.map((st, idx) => (
          <div key={st.title} className="signal-stage">
            <div className="signal-rail">
              <div className="signal-node" style={{ borderColor: st.dotColor, color: st.dotColor }}>
                {st.icon}
              </div>
              {idx < stages.length - 1 && <div className="signal-line" />}
            </div>
            <div className="signal-stage-body">
              <div className="signal-stage-title">{st.title}</div>
              <div className="signal-stage-primary">{st.primary}</div>
              <div className="signal-stage-sub">{st.secondary}</div>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

interface ModalProps {
  open: boolean;
  playback: PlaybackState;
  track: Track | null;
  onClose: () => void;
  onOpenAudioCenter: () => void;
}

export function SignalPathModal({
  open,
  playback,
  track,
  onClose,
  onOpenAudioCenter,
}: ModalProps) {
  if (!open) return null;
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div>
            <div style={{ fontSize: 18, fontWeight: 700 }}>Audiophile Signal Path</div>
            <div className="track-sub">End-to-end sample rate & hardware DAC verification</div>
          </div>
          <button className="icon-btn sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <SignalPathDiagram playback={playback} track={track} />

        <div className="modal-footer">
          <button
            className="pill-btn primary"
            onClick={() => {
              onClose();
              onOpenAudioCenter();
            }}
          >
            Open Audio & DAC Center
          </button>
          <button className="pill-btn" onClick={onClose}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
