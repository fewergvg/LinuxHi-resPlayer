import { AudioDevice, EqualizerSettings, PipeWireStatus, PlaybackState, Track } from "../types";
import { EQ_BAND_LABELS, EQ_PRESETS, formatSampleRate } from "../utils";
import { SignalPathDiagram } from "./SignalPathModal";
import {
  CheckCircle2,
  Cpu,
  Gauge,
  RefreshCw,
  ShieldCheck,
  Sliders,
  Speaker,
  TriangleAlert,
  Usb,
  Volume2,
  VolumeX,
  Wrench,
  Zap,
} from "lucide-react";

interface Props {
  playback: PlaybackState;
  currentTrack: Track | null;
  devices: AudioDevice[];
  pipewire: PipeWireStatus | null;
  refreshingDevices: boolean;
  onRefreshDevices: () => void;
  onSelectDevice: (deviceId: string) => void;
  onToggleBitPerfect: (enabled: boolean) => void;
  onTogglePipeWireAutoRate: (enabled: boolean) => void;
  onInstallPipeWireConfig: () => void;
  onToggleGapless: (enabled: boolean) => void;
  onSetVolume: (vol: number) => void;
  onToggleMute: () => void;
  onSetReplayGain: (mode: string) => void;
  onSetSpeed: (speed: number) => void;
  onUpdateEq: (eq: EqualizerSettings) => void;
}

export function AudioDacCenter({
  playback,
  currentTrack,
  devices,
  pipewire,
  refreshingDevices,
  onRefreshDevices,
  onSelectDevice,
  onToggleBitPerfect,
  onTogglePipeWireAutoRate,
  onInstallPipeWireConfig,
  onToggleGapless,
  onSetVolume,
  onToggleMute,
  onSetReplayGain,
  onSetSpeed,
  onUpdateEq,
}: Props) {
  const directDevices = devices.filter((d) => d.isHardwareDirect);
  const systemDevices = devices.filter((d) => !d.isHardwareDirect);

  const handleBandChange = (idx: number, val: number) => {
    const nextBands = [...(playback.eq.bands.length === 10 ? playback.eq.bands : Array(10).fill(0))];
    nextBands[idx] = val;
    onUpdateEq({
      ...playback.eq,
      enabled: true,
      preset: "Custom",
      bands: nextBands,
    });
  };

  const applyPreset = (name: string) => {
    const preset = EQ_PRESETS[name];
    if (!preset) return;
    onUpdateEq({
      enabled: name !== "Flat" ? true : playback.eq.enabled,
      preset: name,
      preampDb: preset.preampDb,
      bands: [...preset.bands],
    });
  };

  return (
    <div className="audio-center">
      <div className="top-bar">
        <div>
          <div className="page-title">Audio &amp; DAC Engine</div>
          <div className="track-sub">
            Bit-perfect playback, exclusive ALSA hardware DACs, PipeWire rate matching &amp; DSP
          </div>
        </div>
        <button className="pill-btn" onClick={onRefreshDevices} disabled={refreshingDevices}>
          <RefreshCw size={15} className={refreshingDevices ? "spin" : ""} />
          {refreshingDevices ? "Scanning DACs..." : "Refresh DACs"}
        </button>
      </div>

      {playback.error && (
        <div className="error-banner">
          <TriangleAlert size={16} />
          <div style={{ flex: 1 }}>
            <strong>Audio Output Error:</strong> {playback.error}
            {playback.audioDevice.startsWith("alsa/hw:") && (
              <div style={{ fontSize: 12, marginTop: 4, opacity: 0.85 }}>
                Tip: If PipeWire is currently holding this ALSA device, pause other system audio, switch to a dedicated USB DAC, or use <code>auto</code> with PipeWire Auto-Rate enabled.
              </div>
            )}
          </div>
          {playback.audioDevice !== "auto" && (
            <button className="pill-btn sm" onClick={() => onSelectDevice("auto")}>
              Switch to Auto
            </button>
          )}
        </div>
      )}

      <div className="audio-grid-two">
        {/* Left: Signal Path */}
        <div className="card">
          <div className="card-heading">
            <ShieldCheck size={18} color="var(--accent)" />
            <span>Live Signal Path</span>
          </div>
          <SignalPathDiagram playback={playback} track={currentTrack} />
        </div>

        {/* Right: Master Bit-Perfect & PipeWire Controls */}
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <div className="card">
            <div className="setting-row">
              <div style={{ flex: 1 }}>
                <div className="setting-title">Bit-Perfect Direct Mode</div>
                <div className="setting-desc">
                  Bypasses resamplers, ReplayGain, EQ, and software volume scaling (locks 100% unity gain). Enables ALSA exclusive access when an <code>alsa/hw:</code> DAC is selected.
                </div>
              </div>
              <button
                className={`m3-switch ${playback.bitPerfect ? "on" : ""}`}
                onClick={() => onToggleBitPerfect(!playback.bitPerfect)}
                aria-label="Toggle Bit-Perfect Mode"
              >
                <span className="m3-switch-thumb" />
              </button>
            </div>

            <div className="divider" />

            <div className="setting-row">
              <div style={{ flex: 1 }}>
                <div className="setting-title">True Gapless Playback</div>
                <div className="setting-desc">
                  Pre-queues matching sample-rate tracks for 0 ms gapless playback; cleanly closes and reopens the DAC whenever sample rate or bit depth changes.
                </div>
              </div>
              <button
                className={`m3-switch ${playback.gapless ? "on" : ""}`}
                onClick={() => onToggleGapless(!playback.gapless)}
                aria-label="Toggle Gapless Playback"
              >
                <span className="m3-switch-thumb" />
              </button>
            </div>

            {!playback.bitPerfect && (
              <>
                <div className="divider" />
                <div style={{ display: "flex", alignItems: "center", gap: 12, paddingTop: 4 }}>
                  <button className="icon-btn sm" onClick={onToggleMute} title="Mute">
                    {playback.muted || playback.volume === 0 ? (
                      <VolumeX size={16} />
                    ) : (
                      <Volume2 size={16} />
                    )}
                  </button>
                  <input
                    type="range"
                    className="m3-slider"
                    min={0}
                    max={100}
                    value={playback.muted ? 0 : playback.volume}
                    onChange={(e) => onSetVolume(Number(e.target.value))}
                  />
                  <span className="badge" style={{ minWidth: 52, justifyContent: "center" }}>
                    {playback.muted ? "MUTE" : `${Math.round(playback.volume)}%`}
                  </span>
                </div>
              </>
            )}
          </div>

          {/* PipeWire Dynamic Sample Rate Card */}
          <div className="card">
            <div className="card-heading">
              <Zap size={18} color="var(--accent)" />
              <span>PipeWire Native Sample-Rate Switching</span>
              {pipewire?.available && (
                <span
                  className={`badge ${pipewire.multiRateConfigured ? "lossless" : ""}`}
                  style={{ marginLeft: "auto" }}
                >
                  {pipewire.multiRateConfigured ? "Multi-Rate Ready" : "Fixed Rate"}
                </span>
              )}
            </div>

            {pipewire?.available ? (
              <>
                <div className="setting-row" style={{ marginTop: 10 }}>
                  <div style={{ flex: 1 }}>
                    <div className="setting-title">Auto-Match PipeWire Clock per Track</div>
                    <div className="setting-desc">
                      Automatically switches PipeWire&apos;s clock via <code>pw-metadata clock.force-rate</code> to match each FLAC&apos;s exact rate (44.1 / 88.2 / 96 / 192 kHz) without locking ALSA exclusively.
                    </div>
                  </div>
                  <button
                    className={`m3-switch ${playback.pipewireAutoRate ? "on" : ""}`}
                    onClick={() => onTogglePipeWireAutoRate(!playback.pipewireAutoRate)}
                    aria-label="Toggle PipeWire Auto Rate"
                  >
                    <span className="m3-switch-thumb" />
                  </button>
                </div>

                <div className="pw-meta-row">
                  <div className="telemetry-item">
                    <div className="telemetry-label">Active Clock</div>
                    <div className="telemetry-value">
                      {formatSampleRate(pipewire.forceRate || pipewire.clockRate)}
                    </div>
                  </div>
                  <div className="telemetry-item">
                    <div className="telemetry-label">Quantum</div>
                    <div className="telemetry-value">
                      {pipewire.quantum ? `${pipewire.quantum} smp` : "—"}
                    </div>
                  </div>
                  <div className="telemetry-item">
                    <div className="telemetry-label">Allowed Rates</div>
                    <div className="telemetry-value" style={{ fontSize: 12 }}>
                      {pipewire.allowedRates.length > 0
                        ? pipewire.allowedRates.map((r) => `${r / 1000}k`).join(", ")
                        : "48k only"}
                    </div>
                  </div>
                </div>

                {!pipewire.multiRateConfigured && (
                  <div className="pw-action-box">
                    <div style={{ fontSize: 12, color: "var(--text-muted)", flex: 1 }}>
                      PipeWire is currently locked to <strong>48 kHz</strong>, resampling 44.1 kHz CD &amp; Hi-Res FLACs. Install Symphotific&apos;s user config to enable native 44.1–384 kHz switching:
                    </div>
                    <button className="pill-btn primary sm" onClick={onInstallPipeWireConfig}>
                      <Wrench size={14} />
                      Enable Multi-Rate Config
                    </button>
                  </div>
                )}
              </>
            ) : (
              <div className="track-sub" style={{ marginTop: 8 }}>
                PipeWire metadata unavailable — ALSA Direct Hardware devices can be selected below.
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Output Devices & USB DACs */}
      <div className="card">
        <div className="card-heading" style={{ marginBottom: 4 }}>
          <Speaker size={18} color="var(--accent)" />
          <span>Hardware DACs &amp; Audio Output Devices</span>
        </div>
        <div className="track-sub" style={{ marginBottom: 14 }}>
          Choose a <strong>Direct Hardware ALSA DAC (<code>alsa/hw:X,Y</code>)</strong> for exclusive bit-perfect hardware passthrough, or <strong>Auto / PipeWire</strong> for shared desktop audio with native clock switching.
        </div>

        {directDevices.length > 0 && (
          <div className="device-group">
            <div className="device-group-label">
              <Usb size={14} />
              ALSA Direct Hardware DACs (Exclusive Bit-Perfect)
            </div>
            {directDevices.map((dev) => {
              const selected = playback.audioDevice === dev.id;
              return (
                <div
                  key={dev.id}
                  className={`device-row ${selected ? "selected" : ""}`}
                  onClick={() => onSelectDevice(dev.id)}
                >
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                      <span style={{ fontWeight: 700, fontSize: 14 }}>{dev.name}</span>
                      {dev.isUsbDac && <span className="badge hires">USB DAC</span>}
                      <span className="badge accent">ALSA Direct</span>
                      {dev.dacInfo?.supportsDsd && <span className="badge lossless">DSD</span>}
                    </div>
                    <div className="track-sub" style={{ marginTop: 3 }}>
                      <code>{dev.id}</code>
                      {dev.dacInfo?.usbId ? ` • USB ID ${dev.dacInfo.usbId}` : ""}
                      {dev.dacInfo?.supportedFormats.length
                        ? ` • ${dev.dacInfo.supportedFormats.slice(0, 4).join(", ")}`
                        : ""}
                    </div>
                    {dev.dacInfo && dev.dacInfo.supportedRates.length > 0 && (
                      <div className="rate-chips">
                        {dev.dacInfo.supportedRates.map((r) => (
                          <span key={r} className="rate-chip">
                            {formatSampleRate(r)}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                  {selected && <CheckCircle2 size={20} color="var(--accent)" />}
                </div>
              );
            })}
          </div>
        )}

        <div className="device-group" style={{ marginTop: 16 }}>
          <div className="device-group-label">
            <Cpu size={14} />
            PipeWire &amp; System Audio Outputs
          </div>
          {systemDevices.map((dev) => {
            const selected = playback.audioDevice === dev.id;
            return (
              <div
                key={dev.id}
                className={`device-row ${selected ? "selected" : ""}`}
                onClick={() => onSelectDevice(dev.id)}
              >
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span style={{ fontWeight: 600, fontSize: 14 }}>{dev.name || dev.id}</span>
                    <span className="badge">{dev.backend.toUpperCase()}</span>
                  </div>
                  <div className="track-sub" style={{ marginTop: 2 }}>
                    <code>{dev.description}</code>
                  </div>
                </div>
                {selected && <CheckCircle2 size={20} color="var(--accent)" />}
              </div>
            );
          })}
        </div>
      </div>

      {/* 10-Band Audiophile Equalizer & ReplayGain */}
      <div className={`card ${playback.bitPerfect ? "card-bypassed" : ""}`}>
        <div className="card-heading" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Sliders size={18} color="var(--accent)" />
            <span>10-Band Audiophile Equalizer &amp; DSP</span>
            {playback.bitPerfect && (
              <span className="badge lossless">Bypassed — Bit-Perfect Active</span>
            )}
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <button
              className={`pill-btn sm ${playback.eq.enabled && !playback.bitPerfect ? "primary" : ""}`}
              disabled={playback.bitPerfect}
              onClick={() =>
                onUpdateEq({ ...playback.eq, enabled: !playback.eq.enabled })
              }
            >
              {playback.eq.enabled ? "EQ On" : "EQ Off"}
            </button>
          </div>
        </div>

        {playback.bitPerfect && (
          <div className="bypass-note">
            Disable <strong>Bit-Perfect Direct Mode</strong> above to activate the 10-band Equalizer, ReplayGain loudness normalization, software volume, or playback speed.
          </div>
        )}

        <div className="eq-presets">
          {Object.keys(EQ_PRESETS).map((presetName) => (
            <button
              key={presetName}
              disabled={playback.bitPerfect}
              className={`chip-btn ${playback.eq.preset === presetName ? "active" : ""}`}
              onClick={() => applyPreset(presetName)}
            >
              {presetName}
            </button>
          ))}
        </div>

        <div className="eq-sliders-grid">
          <div className="eq-band preamp">
            <span className="eq-val">
              {playback.eq.preampDb > 0 ? "+" : ""}
              {playback.eq.preampDb.toFixed(1)}
            </span>
            <input
              type="range"
              className="eq-range"
              min={-12}
              max={12}
              step={0.5}
              disabled={playback.bitPerfect}
              value={playback.eq.preampDb}
              onChange={(e) =>
                onUpdateEq({
                  ...playback.eq,
                  enabled: true,
                  preset: "Custom",
                  preampDb: Number(e.target.value),
                })
              }
            />
            <span className="eq-freq">Pre</span>
          </div>

          {EQ_BAND_LABELS.map((label, idx) => {
            const val = playback.eq.bands[idx] ?? 0;
            return (
              <div key={label} className="eq-band">
                <span className="eq-val">
                  {val > 0 ? "+" : ""}
                  {val.toFixed(1)}
                </span>
                <input
                  type="range"
                  className="eq-range"
                  min={-12}
                  max={12}
                  step={0.5}
                  disabled={playback.bitPerfect}
                  value={val}
                  onChange={(e) => handleBandChange(idx, Number(e.target.value))}
                />
                <span className="eq-freq">{label}</span>
              </div>
            );
          })}
        </div>

        <div className="divider" style={{ margin: "16px 0" }} />

        <div className="dsp-extras-row">
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <span style={{ fontSize: 13, fontWeight: 600 }}>ReplayGain:</span>
            {["no", "track", "album"].map((mode) => (
              <button
                key={mode}
                disabled={playback.bitPerfect}
                className={`chip-btn ${playback.replaygainMode === mode ? "active" : ""}`}
                onClick={() => onSetReplayGain(mode)}
              >
                {mode === "no" ? "Off" : mode === "track" ? "Track Gain" : "Album Gain"}
              </button>
            ))}
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Gauge size={15} color="var(--text-muted)" />
            <span style={{ fontSize: 13, fontWeight: 600 }}>Speed:</span>
            {[0.75, 1.0, 1.25, 1.5].map((sp) => (
              <button
                key={sp}
                disabled={playback.bitPerfect}
                className={`chip-btn ${Math.abs(playback.playbackSpeed - sp) < 0.02 ? "active" : ""}`}
                onClick={() => onSetSpeed(sp)}
              >
                {sp}x
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
