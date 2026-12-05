import { useEffect, useRef } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { SpotifyCanvasSettings, SpotifyTrackVisual, Track } from "../types";

interface Props {
  track: Track | null;
  visual: SpotifyTrackVisual | null;
  settings: SpotifyCanvasSettings;
  isPlaying: boolean;
  positionMs: number;
  fullscreen?: boolean;
}

export function AudioCanvas({
  track,
  visual,
  settings,
  isPlaying,
  positionMs,
  fullscreen = false,
}: Props) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const posRef = useRef(positionMs);
  posRef.current = positionMs;

  const tempo = visual?.tempo ?? 108;
  const energy = visual?.energy ?? 0.65;
  const intensity = Math.max(0.15, Math.min(1, settings.intensity || 0.75));
  const style = settings.style || "aurora";

  // Resolve active backdrop media
  const hasCustomVideo = Boolean(visual?.customCanvasPath && visual.customCanvasType === "video");
  const hasCustomImage = Boolean(visual?.customCanvasPath && visual.customCanvasType === "image");

  const spotifyImage =
    settings.preferSpotifyArt && visual?.matched
      ? visual.artistImageUrl || visual.albumArtUrl || null
      : null;
  const localCoverUrl = track?.coverPath ? convertFileSrc(track.coverPath) : null;
  const imageBackdropUrl = hasCustomImage && visual?.customCanvasPath
    ? convertFileSrc(visual.customCanvasPath)
    : spotifyImage || localCoverUrl;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !settings.enabled) return;
    if (style === "minimal" && !settings.showVisualizer) return;

    let rafId = 0;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const accent = track?.accentColor || "#7c86ff";
    const startTime = performance.now();

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const w = Math.max(1, Math.floor(rect.width * dpr));
      const h = Math.max(1, Math.floor(rect.height * dpr));
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
    };
    resize();
    window.addEventListener("resize", resize);

    const draw = (now: number) => {
      resize();
      const w = canvas.width;
      const h = canvas.height;
      ctx.clearRect(0, 0, w, h);

      const elapsed = isPlaying ? (now - startTime) * 0.001 + posRef.current * 0.001 : posRef.current * 0.001;
      const beatHz = (tempo / 60) * 0.5;
      const pulse = 0.5 + 0.5 * Math.sin(elapsed * Math.PI * 2 * beatHz);

      // Ambient aurora ribbons / glow
      if (style === "aurora" || style === "spotify-backdrop" || style === "vinyl-pulse") {
        const orbs = style === "spotify-backdrop" ? 2 : 3;
        for (let i = 0; i < orbs; i++) {
          const angle = elapsed * (0.28 + i * 0.12) + i * 2.1;
          const cx = w * (0.5 + 0.28 * Math.cos(angle));
          const cy = h * (0.48 + 0.22 * Math.sin(angle * 0.85));
          const rad = Math.max(w, h) * (0.34 + 0.08 * pulse) * (0.75 + energy * 0.35);
          const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, rad);
          const alpha = Math.min(0.42, (0.14 + 0.16 * intensity) * (isPlaying ? 1 : 0.6));
          if (i === 0) {
            grad.addColorStop(0, `${accent}${Math.round(alpha * 255).toString(16).padStart(2, "0")}`);
          } else if (i === 1) {
            grad.addColorStop(0, `rgba(56, 189, 248, ${alpha.toFixed(3)})`);
          } else {
            grad.addColorStop(0, `rgba(192, 132, 252, ${alpha.toFixed(3)})`);
          }
          grad.addColorStop(1, "rgba(0,0,0,0)");
          ctx.fillStyle = grad;
          ctx.fillRect(0, 0, w, h);
        }
      }

      if (style === "vinyl-pulse" && isPlaying) {
        const cx = w * 0.5;
        const cy = h * 0.5;
        const baseR = Math.min(w, h) * (fullscreen ? 0.24 : 0.18);
        for (let r = 0; r < 4; r++) {
          const phase = ((elapsed * 0.45 + r * 0.25) % 1);
          const radius = baseR + phase * baseR * (0.9 + energy * 0.5);
          ctx.beginPath();
          ctx.arc(cx, cy, radius, 0, Math.PI * 2);
          ctx.strokeStyle = `rgba(255,255,255,${((1 - phase) * 0.18 * intensity).toFixed(3)})`;
          ctx.lineWidth = Math.max(1.5, w * 0.002);
          ctx.stroke();
        }
      }

      // Spectrum visualizer ribbon along the bottom
      if (settings.showVisualizer && (style === "visualizer" || style === "aurora" || style === "spotify-backdrop" || fullscreen)) {
        const barCount = fullscreen ? 72 : 54;
        const gap = Math.max(3, w * 0.004);
        const barW = Math.max(2, (w - gap * (barCount + 1)) / barCount);
        const maxBarH = h * (style === "visualizer" ? 0.32 : fullscreen ? 0.16 : 0.12) * intensity;

        for (let i = 0; i < barCount; i++) {
          const norm = i / barCount;
          const wave1 = Math.sin(elapsed * (3.2 + energy * 3.5) + i * 0.42);
          const wave2 = Math.cos(elapsed * (2.1 + beatHz * 2) - i * 0.27);
          const envelope = Math.sin(norm * Math.PI);
          const amp = isPlaying
            ? (0.22 + 0.78 * Math.abs(wave1 * 0.6 + wave2 * 0.4)) * (0.45 + energy * 0.55) * (0.4 + 0.6 * envelope)
            : 0.06;
          const bh = Math.max(4, maxBarH * amp);
          const x = gap + i * (barW + gap);
          const y = h - bh - (fullscreen ? 16 : 6);
          const alpha = (style === "visualizer" ? 0.52 : 0.34) * intensity;
          ctx.fillStyle = `rgba(255, 255, 255, ${alpha.toFixed(3)})`;
          ctx.beginPath();
          ctx.roundRect(x, y, barW, bh, barW * 0.5);
          ctx.fill();
        }
      }

      if (isPlaying) {
        rafId = requestAnimationFrame(draw);
      }
    };

    if (isPlaying) {
      rafId = requestAnimationFrame(draw);
    } else {
      draw(performance.now());
    }

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("resize", resize);
    };
  }, [settings.enabled, settings.showVisualizer, style, intensity, isPlaying, tempo, energy, track?.accentColor, fullscreen]);

  if (!settings.enabled) return null;

  const isSharpCanvas =
    hasCustomVideo ||
    hasCustomImage ||
    (style === "spotify-backdrop" && Boolean(imageBackdropUrl)) ||
    fullscreen;

  return (
    <div
      className={`audio-canvas-layer ${isPlaying ? "playing" : "paused"} ${fullscreen ? "fullscreen" : ""}`}
      aria-hidden="true"
    >
      {hasCustomVideo && visual?.customCanvasPath ? (
        <video
          key={visual.customCanvasPath}
          className={`audio-canvas-media ${fullscreen ? "sharp" : "soft"}`}
          src={convertFileSrc(visual.customCanvasPath)}
          autoPlay
          loop
          muted
          playsInline
        />
      ) : imageBackdropUrl ? (
        <div
          className={`audio-canvas-bg ${isSharpCanvas ? "motion-sharp" : "motion-blur"} ${isPlaying ? "animating" : ""}`}
          style={{
            backgroundImage: `url("${imageBackdropUrl}")`,
            opacity: hasCustomImage
              ? Math.min(0.85, 0.45 + intensity * 0.4)
              : style === "spotify-backdrop"
                ? Math.min(0.65, 0.32 + intensity * 0.32)
                : Math.min(0.45, 0.2 + intensity * 0.25),
          }}
        />
      ) : null}

      <div className={`audio-canvas-scrim ${fullscreen ? "fullscreen" : ""}`} />
      <canvas ref={canvasRef} className="audio-canvas-fx" />
    </div>
  );
}
