import { RepeatMode, Track } from "./types";

const LOSSLESS_SET = new Set(["FLAC", "WAV", "AIFF", "AIF", "ALAC", "WV", "APE", "DSF", "DFF"]);

export function formatTime(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  if (h > 0) {
    return `${h}:${m.toString().padStart(2, "0")}:${s.toString().padStart(2, "0")}`;
  }
  return `${m}:${s.toString().padStart(2, "0")}`;
}

export function formatLongDuration(ms: number): string {
  const totalMin = Math.floor(ms / 60000);
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  if (h > 0) return `${h}h ${m}m`;
  return `${m} min`;
}

export function formatSampleRate(hz: number | null | undefined): string {
  if (!hz) return "—";
  const khz = hz / 1000;
  return Number.isInteger(khz) ? `${khz} kHz` : `${khz.toFixed(1)} kHz`;
}

export function formatAudioSpec(track: Pick<Track, "format" | "bitDepth" | "sampleRate">): string {
  const parts = [track.format];
  if (track.bitDepth) parts.push(`${track.bitDepth}-bit`);
  if (track.sampleRate) parts.push(formatSampleRate(track.sampleRate));
  return parts.join(" • ");
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function isLosslessTrack(track: Pick<Track, "format">): boolean {
  return LOSSLESS_SET.has(track.format.toUpperCase());
}

export function isHiResTrack(track: Pick<Track, "format" | "sampleRate" | "bitDepth">): boolean {
  return (
    isLosslessTrack(track) &&
    ((track.sampleRate ?? 0) > 48000 || (track.bitDepth ?? 0) >= 24)
  );
}

export function trackQualityScore(t: Track): number {
  const sr = t.sampleRate ?? 0;
  const bd = t.bitDepth ?? 16;
  const losslessBonus = isLosslessTrack(t) ? 10_000_000 : 0;
  return losslessBonus + bd * 100_000 + sr;
}

export function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return [139, 147, 255];
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if ([r, g, b].some(Number.isNaN)) return [139, 147, 255];
  return [r, g, b];
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  let h = 0;
  let s = 0;
  const l = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case r:
        h = ((g - b) / d + (g < b ? 6 : 0)) / 6;
        break;
      case g:
        h = ((b - r) / d + 2) / 6;
        break;
      case b:
        h = ((r - g) / d + 4) / 6;
        break;
    }
  }
  return [Math.round(h * 360), Math.round(s * 100), Math.round(l * 100)];
}

/**
 * Derives Material 3 Expressive dynamic CSS custom properties from an artwork seed hex color.
 */
export function applyMaterialYouPalette(seedHex: string, theme: "dark" | "amoled" | "light") {
  const [r, g, b] = hexToRgb(seedHex);
  const [h, s] = rgbToHsl(r, g, b);
  const clampedS = Math.max(38, Math.min(82, s));
  const root = document.documentElement;

  if (theme === "light") {
    root.style.setProperty("--accent", `hsl(${h}, ${clampedS}%, 44%)`);
    root.style.setProperty("--accent-strong", `hsl(${h}, ${clampedS}%, 36%)`);
    root.style.setProperty("--accent-on", "#ffffff");
    root.style.setProperty("--accent-soft", `hsla(${h}, ${clampedS}%, 48%, 0.14)`);
    root.style.setProperty("--accent-container", `hsl(${h}, ${Math.min(70, clampedS)}%, 90%)`);
    root.style.setProperty("--on-accent-container", `hsl(${h}, ${clampedS}%, 22%)`);
    root.style.setProperty("--surface-tint", `hsla(${h}, ${Math.min(50, clampedS)}%, 55%, 0.08)`);
  } else {
    root.style.setProperty("--accent", `hsl(${h}, ${clampedS}%, 72%)`);
    root.style.setProperty("--accent-strong", `hsl(${h}, ${Math.min(90, clampedS + 8)}%, 62%)`);
    root.style.setProperty("--accent-on", `hsl(${h}, ${clampedS}%, 12%)`);
    root.style.setProperty("--accent-soft", `hsla(${h}, ${clampedS}%, 68%, 0.18)`);
    root.style.setProperty("--accent-container", `hsla(${h}, ${Math.min(60, clampedS)}%, 32%, 0.45)`);
    root.style.setProperty("--on-accent-container", `hsl(${h}, ${clampedS}%, 90%)`);
    root.style.setProperty("--surface-tint", `hsla(${h}, ${Math.min(55, clampedS)}%, 50%, 0.12)`);
  }
}

export function getGreeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return "Late night listening";
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

export const EQ_BAND_LABELS = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

export const EQ_PRESETS: Record<string, { preampDb: number; bands: number[] }> = {
  Flat: { preampDb: 0, bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  "Harman Target": { preampDb: -2.0, bands: [3.5, 2.5, 1.0, -0.5, 0, 0.5, 1.5, 2.5, 1.5, 0.5] },
  "Bass Boost": { preampDb: -3.5, bands: [5.5, 4.5, 3.0, 1.0, 0, 0, 0, 0.5, 1.0, 0.5] },
  "Vocal Presence": { preampDb: -1.5, bands: [-1.0, -0.5, 0, 1.5, 3.0, 3.5, 2.5, 1.0, 0, -0.5] },
  "Warm Analog": { preampDb: -1.5, bands: [2.5, 2.0, 1.5, 0.5, 0, -0.5, -1.0, -1.5, -1.5, -2.0] },
  Acoustic: { preampDb: -1.5, bands: [1.5, 1.0, 0.5, 0, 0.5, 1.0, 2.0, 2.5, 2.0, 1.5] },
  "Treble Sparkle": { preampDb: -2.0, bands: [0, 0, 0, 0, 0, 0.5, 1.5, 3.0, 4.0, 4.5] },
  Electronic: { preampDb: -3.0, bands: [4.5, 3.5, 1.5, -1.0, -0.5, 0.5, 1.5, 2.5, 3.5, 3.0] },
};

export function gdriveUriToTrack(uri: string): Track | null {
  if (!uri.startsWith("gdrive://")) return null;
  const rest = uri.slice("gdrive://".length);
  const slash = rest.indexOf("/");
  const fileName = slash >= 0 ? rest.slice(slash + 1) : rest;
  const parts = fileName.split(".");
  const ext = parts.length > 1 ? parts[parts.length - 1].toUpperCase() : "AUDIO";
  const title = parts.length > 1 ? parts.slice(0, -1).join(".") : fileName;
  return {
    id: 0,
    path: uri,
    title: title || fileName || "Google Drive Track",
    artist: "Google Drive",
    album: "Google Drive",
    albumArtist: "Google Drive",
    genre: null,
    trackNumber: null,
    discNumber: null,
    year: null,
    durationMs: 0,
    sampleRate: null,
    bitDepth: null,
    channels: null,
    bitrateKbps: null,
    format: ext,
    fileSize: 0,
    coverPath: null,
    accentColor: null,
    hasLyrics: false,
    isFavorite: false,
    playCount: 0,
    lastPlayed: null,
    dateAdded: 0,
    replaygainTrack: null,
    replaygainAlbum: null,
  };
}

export function isSameTrackOrDriveItem(
  activePath: string | null | undefined,
  trackPath: string
): boolean {
  if (!activePath) return false;
  if (activePath === trackPath) return true;
  if (!trackPath.startsWith("gdrive://")) return false;
  const rest = trackPath.slice("gdrive://".length);
  const slash = rest.indexOf("/");
  const fileId = slash >= 0 ? rest.slice(0, slash) : rest;
  if (!fileId) return false;
  const safeId = fileId.replace(/[^A-Za-z0-9_-]/g, "_");
  const idx = activePath.lastIndexOf("/");
  const base = idx >= 0 ? activePath.slice(idx + 1) : activePath;
  return base.startsWith(`${safeId}.`);
}

export function selectUpcomingDriveIndices(
  queue: Track[],
  currentIndex: number,
  preloadCount: number,
  shuffle: boolean,
  repeatMode: RepeatMode
): number[] {
  const count = Math.max(0, Math.min(10, Math.floor(preloadCount)));
  if (count === 0 || queue.length === 0 || currentIndex < 0 || currentIndex >= queue.length) {
    return [];
  }
  if (shuffle || repeatMode === "one") {
    return [];
  }
  const indices: number[] = [];
  const seen = new Set<number>([currentIndex]);
  for (let step = 1; step <= count; step++) {
    let cand = currentIndex + step;
    if (cand >= queue.length) {
      if (repeatMode === "all") {
        cand = cand % queue.length;
      } else {
        break;
      }
    }
    if (seen.has(cand)) break;
    seen.add(cand);
    if (queue[cand]?.path.startsWith("gdrive://")) {
      indices.push(cand);
    }
  }
  return indices;
}
