# Symphotific

**Developer:** fewergvg  
**Repository:** https://github.com/fewergvg/Symphotific

A local-first & cloud-capable, bit-perfect audiophile music player for Arch Linux, built with **Tauri v2**, **React**, **TypeScript**, and **Rust** (`mpv` IPC + ALSA / PipeWire DAC control), inspired by [ArchiveTune](https://github.com/rukamori/ArchiveTune).

## Features

- **Bit-Perfect & USB DAC Playback**
  - Direct ALSA hardware output (`alsa/hw:*`) with exclusive mode, disabled resampling (`--alsa-resample=no`), and unity gain.
  - Native PipeWire integration with automatic per-track sample-rate switching (`pw-metadata clock.force-rate`) and one-click multi-rate PipeWire config (`99-archivetune-bitperfect.conf`).
  - Clean audio output stop/reopen on sample-rate or bit-depth changes to avoid clock-switch noise and forced resampling.
  - Live **Signal Path** modal reading `/proc/asound/card*/pcm*p/sub0/hw_params` and USB DAC capabilities.
  - Weak gapless playback for matching sample rates and bit depths, plus optional 10-band parametric EQ and ReplayGain when Bit-Perfect mode is off.
- **Fast Local Library**
  - Parallel async audio scanner (`FLAC`, `WAV`, `AIFF`, `ALAC`, `MP3`, `OGG`, `Opus`, `WavPack`, `APE`, `DSF`/`DFF`) backed by SQLite WAL (`~/.local/share/archivetune/library.db`).
  - Cached album artwork (`~/.cache/archivetune/covers/`) with Material You dynamic palette extraction.
  - Playlists, favorites, play history, and detailed technical metadata inspector.
- **Word-by-Word Synced Lyrics + Gemini AI Annotation**
  - Supports Apple Music TTML (`BetterLyrics`), KuGou KRC, Enhanced LRC, embedded lyric tags, and LRCLIB fallback.
  - Flicker-free 60fps word-by-word karaoke sweep, duet alignment, background vocals, per-track timing offset, and click-to-seek.
  - Optional **Gemini AI** phonetic romanization & translation subtitles below lyrics with automatic 503/429 low-demand model fallback and disk caching (`~/.cache/archivetune/lyrics_ai/`).
- **Listening Log & Multi-Format Export**
  - Full chronological play log with KPI stats, top artists/tracks, time/Hi-Res/Bit-Perfect filters, and native export to **CSV**, **JSON**, **Markdown**, and **M3U8**.
- **Google Account Login & Automatic Cross-Device Sync + Drive Streaming**
  - Desktop OAuth 2.0 + PKCE login (`127.0.0.1` loopback), supporting saved credentials or `SYMPHOTIFIC_GOOGLE_CLIENT_ID` / `SYMPHOTIFIC_GOOGLE_CLIENT_SECRET` env vars.
  - Stream and cache FLAC / Hi-Res audio directly from Google Drive (`~/.cache/archivetune/gdrive_audio/`).
  - **Automatic bidirectional multi-device sync** (`Symphotific Backups/symphotific-listening-log-sync.json`): pulls remote plays on startup, merges across different device paths/metadata without duplicates, pushes new plays 20s after playback, and syncs every 5 minutes.
- **Scrobbling & Desktop Integration**
  - **Linux MPRIS2 D-Bus** (`org.mpris.MediaPlayer2.archivetune`) for **Pano Scrobbler**, `playerctl`, Waybar, and desktop media keys.
  - **Built-in Last.fm API 2.0** integration (Browser OAuth, Mobile Session, Now Playing, Scrobbling, Love sync, and offline SQLite retry queue).

## Dependencies (Arch Linux)

Runtime:
- `mpv`
- `webkit2gtk-4.1`
- `gtk3`
- `alsa-utils`
- Optional: `pipewire` (for `pw-metadata` dynamic rate switching), `zenity` or `kdialog` (for folder picker & export save dialog)

Build:
- `rust`, `cargo`, `nodejs`, `npm`

## Build & Install (Arch Linux)

Use `BUILDDIR=/tmp/archivetune-makepkg` so `makepkg` does not collide with the project's `src/` directory:

```bash
BUILDDIR=/tmp/archivetune-makepkg makepkg -f
rm -rf /tmp/archivetune-makepkg
sudo pacman -U archivetune-linux-*.pkg.tar.zst
```

### Manual Release Build

```bash
npm install
npm run build
cd src-tauri
cargo build --release --features custom-protocol
```

### Development Mode

```bash
npm install
npm run tauri dev
```

### Tests

```bash
cd src-tauri
cargo test
```

## License

See [LICENSE](LICENSE).
