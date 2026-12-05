import { useEffect, useRef, useState } from "react";
import { LyricLine, LyricWord, LyricsPayload, Track } from "../types";
import {
  AlignCenter,
  AlignLeft,
  CloudDownload,
  Languages,
  Minus,
  Music2,
  Plus,
  RotateCcw,
  Sparkles,
} from "lucide-react";

interface Props {
  track: Track | null;
  lyrics: LyricsPayload | null;
  loadingLyrics: boolean;
  aiLyricsLoading: boolean;
  showRomanization: boolean;
  showTranslation: boolean;
  hasGeminiKey: boolean;
  positionMs: number;
  isPlaying: boolean;
  playbackSpeed?: number;
  offsetMs: number;
  fontSize: number;
  centerAlign: boolean;
  onOffsetChange: (next: number) => void;
  onSeek: (ms: number) => void;
  onFetchOnline: () => void;
  onGenerateAiLyrics: (force?: boolean) => void;
  onToggleAlign: () => void;
}

function findActiveIndex(lines: LyricLine[], effectivePos: number): number {
  let idx = -1;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].timeMs <= effectivePos + 40) {
      idx = i;
    } else {
      break;
    }
  }
  return idx;
}

function computeWordPct(word: LyricWord, effectivePos: number): number {
  if (effectivePos >= word.endMs) return 100;
  if (effectivePos <= word.timeMs) return 0;
  const dur = Math.max(60, word.endMs - word.timeMs);
  return Math.min(100, Math.max(0, ((effectivePos - word.timeMs) / dur) * 100));
}

export function SyncedLyrics({
  track,
  lyrics,
  loadingLyrics,
  aiLyricsLoading,
  showRomanization,
  showTranslation,
  hasGeminiKey,
  positionMs,
  isPlaying,
  playbackSpeed = 1.0,
  offsetMs,
  fontSize,
  centerAlign,
  onOffsetChange,
  onSeek,
  onFetchOnline,
  onGenerateAiLyrics,
  onToggleAlign,
}: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const lineRefs = useRef<(HTMLDivElement | null)[]>([]);
  const wordFillRefs = useRef<(HTMLSpanElement | null)[]>([]);
  const lastUnfillRef = useRef<number[]>([]);

  const [userScrolling, setUserScrolling] = useState(false);
  const scrollTimerRef = useRef<number | null>(null);
  const [activeIndex, setActiveIndex] = useState(-1);

  // Monotonic playback clock refs (zero 60fps React re-renders)
  const anchorPosRef = useRef(positionMs);
  const anchorTimeRef = useRef(performance.now());
  const lastPosRef = useRef(positionMs);
  const rateAdjustRef = useRef(1.0);
  const prevTrackPathRef = useRef<string | null>(track?.path ?? null);

  const isPlayingRef = useRef(isPlaying);
  const playbackSpeedRef = useRef(playbackSpeed);
  const offsetMsRef = useRef(offsetMs);
  const lyricsRef = useRef(lyrics);
  const activeIndexRef = useRef(activeIndex);

  isPlayingRef.current = isPlaying;
  playbackSpeedRef.current = playbackSpeed;
  offsetMsRef.current = offsetMs;
  lyricsRef.current = lyrics;
  activeIndexRef.current = activeIndex;

  const paintActiveLineWords = (effectivePos: number) => {
    const curLyrics = lyricsRef.current;
    const idx = activeIndexRef.current;
    if (!curLyrics?.synced || idx < 0 || idx >= curLyrics.lines.length) return;
    const line = curLyrics.lines[idx];
    if (!line.words.length) return;

    for (let wi = 0; wi < line.words.length; wi++) {
      const el = wordFillRefs.current[wi];
      if (!el) continue;
      const pct = computeWordPct(line.words[wi], effectivePos);
      const unfill = Math.min(100, Math.max(0, 100 - pct));
      const prev = lastUnfillRef.current[wi];
      if (prev !== undefined && Math.abs(prev - unfill) < 0.05) {
        continue;
      }
      lastUnfillRef.current[wi] = unfill;
      el.style.setProperty("--unfill", `${unfill.toFixed(2)}%`);
    }
  };

  const syncActiveAndPaint = (posMs: number) => {
    const curLyrics = lyricsRef.current;
    const effectivePos = Math.max(0, posMs + offsetMsRef.current);
    const nextIdx =
      curLyrics?.synced && curLyrics.lines.length > 0
        ? findActiveIndex(curLyrics.lines, effectivePos)
        : -1;
    if (nextIdx !== activeIndexRef.current) {
      activeIndexRef.current = nextIdx;
      lastUnfillRef.current = [];
      setActiveIndex(nextIdx);
    }
    paintActiveLineWords(effectivePos);
  };

  // Sync incoming mpv IPC position updates monotonically without snapping backward
  useEffect(() => {
    const now = performance.now();
    const trackPath = track?.path ?? null;
    const trackChanged = prevTrackPathRef.current !== trackPath;
    prevTrackPathRef.current = trackPath;

    if (
      trackChanged ||
      !isPlayingRef.current ||
      Math.abs(positionMs - lastPosRef.current) > 350
    ) {
      anchorPosRef.current = positionMs;
      anchorTimeRef.current = now;
      lastPosRef.current = positionMs;
      rateAdjustRef.current = 1.0;
      syncActiveAndPaint(positionMs);
      return;
    }

    const drift = positionMs - lastPosRef.current;
    anchorPosRef.current = lastPosRef.current;
    anchorTimeRef.current = now;

    if (drift > 0) {
      anchorPosRef.current = lastPosRef.current + drift * 0.35;
      lastPosRef.current = anchorPosRef.current;
      rateAdjustRef.current = Math.min(1.15, 1 + drift / 500);
    } else if (drift < 0) {
      rateAdjustRef.current = Math.max(0.75, 1 + drift / 450);
    } else {
      rateAdjustRef.current = 1.0;
    }
  }, [positionMs, track?.path]);

  // Single persistent 60fps animation loop for direct DOM sweep
  useEffect(() => {
    if (!isPlaying || !lyrics?.synced) {
      syncActiveAndPaint(lastPosRef.current);
      return;
    }

    let rafId = 0;
    const tick = () => {
      const now = performance.now();
      const raw =
        anchorPosRef.current +
        Math.max(0, now - anchorTimeRef.current) *
          playbackSpeedRef.current *
          rateAdjustRef.current;
      const nextPos = Math.max(
        lastPosRef.current,
        Math.min(anchorPosRef.current + 450, raw)
      );
      lastPosRef.current = nextPos;
      syncActiveAndPaint(nextPos);
      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [isPlaying, lyrics]);

  // Repaint cleanly when active line, offset, or lyrics change
  useEffect(() => {
    wordFillRefs.current.length =
      lyrics?.synced && activeIndex >= 0 && activeIndex < lyrics.lines.length
        ? lyrics.lines[activeIndex].words.length
        : 0;
    lastUnfillRef.current = [];
    syncActiveAndPaint(lastPosRef.current);
  }, [activeIndex, offsetMs, lyrics]);

  useEffect(() => {
    if (activeIndex < 0 || userScrolling) return;
    const el = lineRefs.current[activeIndex];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [activeIndex, userScrolling]);

  useEffect(() => {
    setUserScrolling(false);
    setActiveIndex(-1);
    activeIndexRef.current = -1;
    lastUnfillRef.current = [];
    if (containerRef.current) {
      containerRef.current.scrollTop = 0;
    }
  }, [track?.path]);

  const seekAndSnap = (targetMs: number) => {
    const clamped = Math.max(0, targetMs);
    setUserScrolling(false);
    anchorPosRef.current = clamped;
    anchorTimeRef.current = performance.now();
    lastPosRef.current = clamped;
    rateAdjustRef.current = 1.0;
    syncActiveAndPaint(clamped);
    onSeek(clamped);
  };

  const handleManualScroll = () => {
    setUserScrolling(true);
    if (scrollTimerRef.current) {
      window.clearTimeout(scrollTimerRef.current);
    }
    scrollTimerRef.current = window.setTimeout(() => {
      setUserScrolling(false);
    }, 3500);
  };

  const hasLyricsContent = Boolean(lyrics && (lyrics.synced || lyrics.rawText.trim().length > 0));
  const hasAiAnnotations = Boolean(
    lyrics?.lines.some((l) => l.romanization || l.translation)
  );
  const initialEffectivePos = Math.max(0, lastPosRef.current + offsetMs);

  return (
    <div className="lyrics-card">
      <div className="lyrics-header">
        <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0, flexWrap: "wrap" }}>
          <Sparkles size={15} color="var(--accent)" />
          <span style={{ fontWeight: 700, fontSize: 14 }}>Lyrics</span>
          {lyrics && lyrics.source !== "None" && lyrics.source !== "Not Found" && (
            <span className={`badge ${lyrics.wordSynced ? "hires" : "accent"}`}>
              {lyrics.wordSynced ? "Word-Synced" : lyrics.synced ? "Line-Synced" : "Plain"} •{" "}
              {lyrics.source.includes("lrc.red") ? (
                <>
                  <a
                    href="https://lrc.red"
                    target="_blank"
                    rel="noreferrer"
                    style={{ color: "inherit", textDecoration: "underline" }}
                  >
                    lrc.red
                  </a>
                  {lyrics.source.replace("lrc.red", "")}
                </>
              ) : (
                lyrics.source
              )}
            </span>
          )}
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <button
            className="icon-btn sm"
            title={centerAlign ? "Left align lyrics" : "Center align lyrics"}
            onClick={onToggleAlign}
          >
            {centerAlign ? <AlignCenter size={14} /> : <AlignLeft size={14} />}
          </button>

          {lyrics?.synced && (
            <>
              <button
                className="icon-btn sm"
                title="Delay lyrics -0.2s"
                onClick={() => onOffsetChange(offsetMs - 200)}
              >
                <Minus size={14} />
              </button>
              <button
                className="badge clickable"
                style={{ minWidth: 62, justifyContent: "center" }}
                title="Reset lyrics offset"
                onClick={() => onOffsetChange(0)}
              >
                {offsetMs >= 0 ? "+" : ""}
                {(offsetMs / 1000).toFixed(1)}s
              </button>
              <button
                className="icon-btn sm"
                title="Advance lyrics +0.2s"
                onClick={() => onOffsetChange(offsetMs + 200)}
              >
                <Plus size={14} />
              </button>
            </>
          )}

          {track && lyrics?.synced && lyrics.lines.length > 0 && (
            <button
              className={`pill-btn sm ${hasAiAnnotations ? "active" : ""}`}
              title={
                hasGeminiKey
                  ? hasAiAnnotations
                    ? "Regenerate AI romanization & translation (Gemini)"
                    : "Generate AI romanization & translation (Gemini)"
                  : "Configure Gemini API key in Settings to generate romanization & translation"
              }
              onClick={() => onGenerateAiLyrics(hasAiAnnotations)}
              disabled={aiLyricsLoading}
            >
              <Languages size={13} className={aiLyricsLoading ? "spin" : ""} />
              {aiLyricsLoading ? "AI..." : hasAiAnnotations ? "AI ✓" : "AI Translate"}
            </button>
          )}

          {track && (
            <button
              className={`pill-btn sm ${!lyrics?.wordSynced ? "primary" : ""}`}
              title="Fetch word-by-word lyrics (lrc.red / Apple Music TTML / KuGou KRC / LRCLIB)"
              onClick={onFetchOnline}
              disabled={loadingLyrics}
            >
              <CloudDownload size={13} />
              {loadingLyrics ? "Syncing..." : lyrics?.wordSynced ? "Refresh" : "Word Sync"}
            </button>
          )}
        </div>
      </div>

      <div
        className={`lyrics-scroll ${centerAlign ? "centered" : ""}`}
        ref={containerRef}
        onWheel={handleManualScroll}
      >
        {loadingLyrics && !hasLyricsContent ? (
          <div className="lyrics-empty">
            <div className="spinner" />
            <div>Fetching word-by-word lyrics...</div>
          </div>
        ) : !hasLyricsContent ? (
          <div className="lyrics-empty">
            <Music2 size={38} opacity={0.35} />
            <div style={{ fontWeight: 600, color: "var(--text)" }}>
              {track ? "No local lyrics found" : "No track playing"}
            </div>
            <div style={{ fontSize: 13 }}>
              {track
                ? "Add a sidecar .ttml / .krc / .lrc file or fetch word-synced lyrics online."
                : "Select any FLAC or local audio track to see word-by-word lyrics here."}
            </div>
            {track && (
              <button className="pill-btn primary" onClick={onFetchOnline}>
                <CloudDownload size={15} />
                Fetch Word-Synced Lyrics
              </button>
            )}
          </div>
        ) : lyrics!.synced ? (
          <div className="lyrics-lines-wrap">
            {lyrics!.lines.map((line, i) => {
              const isActive = i === activeIndex;
              const isPast = activeIndex >= 0 && i < activeIndex;
              const dist = activeIndex >= 0 ? Math.abs(i - activeIndex) : 2;
              const lineOpacity = isActive ? 1 : Math.max(0.22, 0.56 - dist * 0.08);
              const isDuetRight = !centerAlign && line.agent === "v2";

              return (
                <div
                  key={`${line.timeMs}-${i}`}
                  ref={(el) => {
                    lineRefs.current[i] = el;
                  }}
                  style={{
                    fontSize: line.isBackground ? `${Math.max(15, fontSize - 5)}px` : `${fontSize}px`,
                    opacity: lineOpacity,
                  }}
                  className={`lyric-line ${isActive ? "active" : isPast ? "past" : ""} ${
                    isDuetRight ? "duet-right" : ""
                  } ${line.isBackground ? "bg-vocal" : ""}`}
                  onClick={() => seekAndSnap(line.timeMs - offsetMs)}
                >
                  <div className="lyric-line-main">
                    {isActive && line.words.length > 0
                      ? line.words.map((w, wi) => {
                          const initialPct = computeWordPct(w, initialEffectivePos);
                          const initialUnfill = Math.min(100, Math.max(0, 100 - initialPct));

                          return (
                            <span
                              key={wi}
                              className="lyric-word"
                              onClick={(e) => {
                                e.stopPropagation();
                                seekAndSnap(w.timeMs - offsetMs);
                              }}
                            >
                              <span className="lyric-word-base">{w.text}</span>
                              <span
                                aria-hidden="true"
                                ref={(el) => {
                                  wordFillRefs.current[wi] = el;
                                }}
                                className="lyric-word-fill"
                                style={
                                  {
                                    "--unfill": `${initialUnfill.toFixed(2)}%`,
                                  } as React.CSSProperties
                                }
                              >
                                {w.text}
                              </span>
                            </span>
                          );
                        })
                      : line.text || "♪ ♪ ♪"}
                  </div>
                  {showRomanization && line.romanization && (
                    <div className="lyric-sub lyric-romaji">{line.romanization}</div>
                  )}
                  {showTranslation && line.translation && (
                    <div className="lyric-sub lyric-translation">{line.translation}</div>
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          <pre className="lyrics-plain" style={{ fontSize: `${Math.max(15, fontSize - 6)}px` }}>
            {lyrics!.rawText}
          </pre>
        )}

        {userScrolling && lyrics?.synced && (
          <button
            className="lyrics-resync-pill"
            onClick={() => {
              setUserScrolling(false);
              if (activeIndex >= 0 && lineRefs.current[activeIndex]) {
                lineRefs.current[activeIndex]?.scrollIntoView({
                  behavior: "smooth",
                  block: "center",
                });
              }
            }}
          >
            <RotateCcw size={13} />
            Sync to current line
          </button>
        )}
      </div>
    </div>
  );
}
