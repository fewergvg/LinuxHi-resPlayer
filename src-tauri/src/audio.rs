use crate::models::{
    AudioDevice, DacCapabilities, EqualizerSettings, HardwareOutputParams, PipeWireStatus,
    PlaybackState, SignalPathStatus,
};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const EQ_FREQS: [u32; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

#[derive(Default, Clone)]
struct SourceSpec {
    sample_rate: Option<u32>,
    bit_depth: Option<u8>,
    format: Option<String>,
}

pub struct AudioEngine {
    socket_path: String,
    child: Mutex<Option<Child>>,
    pub state: Arc<Mutex<PlaybackState>>,
    source_spec: Arc<Mutex<SourceSpec>>,
    next_source_spec: Arc<Mutex<Option<SourceSpec>>>,
    stderr_lines: Arc<Mutex<VecDeque<String>>>,
    pending_seek_ms: Arc<Mutex<Option<u64>>>,
    pending_pause_after_load: Arc<Mutex<bool>>,
    generation: Arc<AtomicU64>,
    req_counter: AtomicU64,
    pw_forced_rate: Arc<Mutex<bool>>,
    last_pw_rate: Arc<Mutex<Option<u32>>>,
    is_switching: Arc<AtomicBool>,
    mpris: Arc<Mutex<Option<crate::mpris::MprisHandle>>>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let pid = std::process::id();
        let socket_path = format!("/tmp/archivetune-mpv-{}.sock", pid);
        let state = PlaybackState {
            playing: false,
            paused: false,
            position_ms: 0,
            duration_ms: 0,
            volume: 100.0,
            muted: false,
            bit_perfect: true,
            pipewire_auto_rate: false,
            gapless: true,
            replaygain_mode: "no".to_string(),
            playback_speed: 1.0,
            audio_device: "auto".to_string(),
            current_ao: String::new(),
            output_sample_rate: None,
            output_format: None,
            output_channels: None,
            decoder_sample_rate: None,
            decoder_format: None,
            codec: None,
            audio_bitrate: None,
            current_path: None,
            next_path: None,
            hardware_params: None,
            signal_path: default_idle_signal_path(),
            eq: EqualizerSettings::default(),
            error: None,
        };
        Self {
            socket_path,
            child: Mutex::new(None),
            state: Arc::new(Mutex::new(state)),
            source_spec: Arc::new(Mutex::new(SourceSpec::default())),
            next_source_spec: Arc::new(Mutex::new(None)),
            stderr_lines: Arc::new(Mutex::new(VecDeque::with_capacity(32))),
            pending_seek_ms: Arc::new(Mutex::new(None)),
            pending_pause_after_load: Arc::new(Mutex::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            req_counter: AtomicU64::new(1),
            pw_forced_rate: Arc::new(Mutex::new(false)),
            last_pw_rate: Arc::new(Mutex::new(None)),
            is_switching: Arc::new(AtomicBool::new(false)),
            mpris: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_mpris(&self, handle: crate::mpris::MprisHandle) {
        *self.mpris.lock() = Some(handle);
    }

    fn notify_mpris(&self) {
        if let Some(m) = self.mpris.lock().as_ref() {
            m.notify_state_changed();
        }
    }

    fn notify_mpris_seeked(&self, pos_ms: u64) {
        if let Some(m) = self.mpris.lock().as_ref() {
            m.notify_seeked(pos_ms);
        }
    }

    pub fn has_loaded_track(&self) -> bool {
        self.state.lock().current_path.is_some()
    }

    pub fn apply_initial_settings(
        &self,
        bit_perfect: bool,
        pipewire_auto_rate: bool,
        audio_device: &str,
        volume: f64,
        replaygain_mode: &str,
        gapless: bool,
        eq: EqualizerSettings,
    ) {
        let mut resolved_device = if audio_device.trim().is_empty() {
            "auto".to_string()
        } else {
            audio_device.to_string()
        };
        if let Some(suffix) = resolved_device.strip_prefix("pulse/") {
            if get_pipewire_status().available {
                resolved_device = format!("pipewire/{}", suffix);
            }
        }
        let mut st = self.state.lock();
        st.bit_perfect = bit_perfect;
        st.pipewire_auto_rate = pipewire_auto_rate;
        st.audio_device = resolved_device;
        st.volume = volume.clamp(0.0, 100.0);
        st.replaygain_mode = replaygain_mode.to_string();
        st.gapless = gapless;
        st.eq = eq;
    }

    pub fn ensure_started(&self) -> Result<(), String> {
        let mut child_guard = self.child.lock();
        if let Some(ref mut c) = *child_guard {
            if let Ok(None) = c.try_wait() {
                if Path::new(&self.socket_path).exists() {
                    return Ok(());
                }
            }
        }

        let _ = fs::remove_file(&self.socket_path);
        self.stderr_lines.lock().clear();

        let st = self.state.lock().clone();

        let mut cmd = Command::new("mpv");
        cmd.arg("--idle=yes")
            .arg("--no-video")
            .arg("--term-status-msg=")
            .arg("--audio-display=no")
            .arg("--no-config")
            .arg("--msg-level=all=warn,ao=info")
            .arg("--alsa-resample=no")
            .arg("--pipewire-buffer=native")
            .arg("--audio-client-name=Symphotific")
            .arg(format!(
                "--gapless-audio={}",
                if st.gapless { "weak" } else { "no" }
            ))
            .arg(format!("--input-ipc-server={}", self.socket_path))
            .arg(format!("--audio-device={}", st.audio_device));

        if st.bit_perfect {
            cmd.arg("--audio-samplerate=0")
                .arg("--af=")
                .arg("--replaygain=no")
                .arg("--audio-pitch-correction=no")
                .arg("--speed=1.0")
                .arg("--volume=100")
                .arg("--mute=no");
            if st.audio_device.starts_with("alsa/hw:") {
                cmd.arg("--audio-exclusive=yes")
                    .arg("--audio-wait-open=0.15");
            }
        } else {
            cmd.arg(format!("--volume={}", st.volume))
                .arg(format!("--mute={}", if st.muted { "yes" } else { "no" }))
                .arg(format!("--replaygain={}", st.replaygain_mode))
                .arg(format!("--speed={:.2}", st.playback_speed.clamp(0.5, 2.0)));
            let af = build_eq_filter(&st.eq);
            if !af.is_empty() {
                cmd.arg(format!("--af={}", af));
            }
        }

        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start mpv (is mpv installed?): {}", e))?;

        if let Some(stdout) = child.stdout.take() {
            spawn_mpv_log_reader(stdout, self.stderr_lines.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_mpv_log_reader(stderr, self.stderr_lines.clone());
        }

        *child_guard = Some(child);
        drop(child_guard);

        for _ in 0..80 {
            if Path::new(&self.socket_path).exists() {
                if UnixStream::connect(&self.socket_path).is_ok() {
                    self.generation.fetch_add(1, Ordering::SeqCst);
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let err_tail = self.recent_stderr_summary();
        Err(if err_tail.is_empty() {
            "mpv started but IPC socket did not become ready".to_string()
        } else {
            format!("mpv failed to initialize: {}", err_tail)
        })
    }

    fn recent_stderr_summary(&self) -> String {
        let buf = self.stderr_lines.lock();
        buf.iter()
            .rev()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ")
    }

    fn send_ipc(&self, command: Value) -> Option<Value> {
        let req_id = self.req_counter.fetch_add(1, Ordering::Relaxed);
        let payload = json!({
            "command": command,
            "request_id": req_id
        });
        let mut stream = UnixStream::connect(&self.socket_path).ok()?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
        let msg = format!("{}\n", payload);
        stream.write_all(msg.as_bytes()).ok()?;

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        for _ in 0..32 {
            line.clear();
            if reader.read_line(&mut line).ok()? == 0 {
                break;
            }
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if v.get("request_id").and_then(|r| r.as_u64()) == Some(req_id) {
                    return Some(v);
                }
            }
        }
        None
    }

    fn set_prop(&self, name: &str, val: Value) {
        let _ = self.send_ipc(json!(["set_property", name, val]));
    }

    fn maybe_apply_pipewire_rate(&self, sample_rate: Option<u32>) -> bool {
        let (pw_auto, audio_device) = {
            let st = self.state.lock();
            (st.pipewire_auto_rate, st.audio_device.clone())
        };
        if !pw_auto || audio_device.starts_with("alsa/hw:") {
            return false;
        }
        let valid_sr = sample_rate.filter(|&sr| (8000..=768000).contains(&sr));
        let Some(sr) = valid_sr else {
            self.reset_pipewire_forced_rate();
            return false;
        };
        if *self.last_pw_rate.lock() == Some(sr) {
            return false;
        }
        let status = Command::new("pw-metadata")
            .args(["-n", "settings", "0", "clock.force-rate", &sr.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if status.map(|s| s.success()).unwrap_or(false) {
            *self.pw_forced_rate.lock() = true;
            *self.last_pw_rate.lock() = Some(sr);
            return true;
        }
        false
    }

    pub fn reset_pipewire_forced_rate(&self) {
        if *self.pw_forced_rate.lock() {
            let _ = Command::new("pw-metadata")
                .args(["-n", "settings", "0", "clock.force-rate", "0"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            *self.pw_forced_rate.lock() = false;
        }
        *self.last_pw_rate.lock() = None;
    }

    pub fn play_file(
        &self,
        path: &str,
        source_sample_rate: Option<u32>,
        source_bit_depth: Option<u8>,
        source_format: Option<String>,
        start_ms: Option<u64>,
        start_paused: bool,
    ) -> Result<(), String> {
        if !Path::new(path).is_file() {
            return Err(format!("Audio file not found: {}", path));
        }

        let source_sample_rate = source_sample_rate.filter(|&sr| (8000..=768000).contains(&sr));
        self.ensure_started()?;

        let prev_spec = self.source_spec.lock().clone();
        let (was_active, cur_out_sr, audio_device, pw_auto) = {
            let st = self.state.lock();
            (
                st.playing,
                st.output_sample_rate,
                st.audio_device.clone(),
                st.pipewire_auto_rate,
            )
        };
        let rate_changed = source_sample_rate != prev_spec.sample_rate
            || (source_sample_rate.is_some() && cur_out_sr != source_sample_rate);
        let depth_changed = source_bit_depth != prev_spec.bit_depth;
        let is_alsa_hw = audio_device.starts_with("alsa/hw:");
        let need_clean_reopen =
            was_active && (rate_changed || depth_changed || is_alsa_hw || (pw_auto && source_sample_rate.is_some()));

        if need_clean_reopen {
            self.is_switching.store(true, Ordering::SeqCst);
            let _ = self.send_ipc(json!(["stop"]));
            for _ in 0..25 {
                let is_idle = self
                    .send_ipc(json!(["get_property", "idle-active"]))
                    .and_then(|v| v.get("data").and_then(|d| d.as_bool()))
                    .unwrap_or(false);
                if is_idle {
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            std::thread::sleep(Duration::from_millis(40));
        }

        let pw_changed = self.maybe_apply_pipewire_rate(source_sample_rate);
        if pw_changed {
            std::thread::sleep(Duration::from_millis(50));
        }

        *self.source_spec.lock() = SourceSpec {
            sample_rate: source_sample_rate,
            bit_depth: source_bit_depth,
            format: source_format,
        };
        *self.next_source_spec.lock() = None;
        *self.pending_seek_ms.lock() = start_ms.filter(|&ms| ms > 250);
        *self.pending_pause_after_load.lock() = start_paused;
        self.stderr_lines.lock().clear();

        {
            let mut st = self.state.lock();
            st.current_path = Some(path.to_string());
            st.next_path = None;
            st.playing = true;
            st.paused = start_paused;
            st.position_ms = start_ms.unwrap_or(0);
            st.output_sample_rate = None;
            st.output_format = None;
            st.decoder_sample_rate = None;
            st.decoder_format = None;
            st.hardware_params = None;
            st.error = None;
        }

        self.apply_audio_settings_to_mpv();
        self.set_prop("pause", json!(start_paused));

        let res = self.send_ipc(json!(["loadfile", path, "replace"]));
        self.is_switching.store(false, Ordering::SeqCst);

        match res {
            Some(v) if v.get("error").and_then(|e| e.as_str()) == Some("success") => {
                self.notify_mpris();
                Ok(())
            }
            Some(v) => {
                let err = v
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("unknown error");
                let msg = format!("mpv loadfile error: {}", err);
                self.state.lock().error = Some(msg.clone());
                self.notify_mpris();
                Err(msg)
            }
            None => {
                let msg = "Failed to communicate with mpv IPC".to_string();
                self.state.lock().error = Some(msg.clone());
                self.notify_mpris();
                Err(msg)
            }
        }
    }

    pub fn set_next_track(
        &self,
        next_path: Option<String>,
        sample_rate: Option<u32>,
        bit_depth: Option<u8>,
        format: Option<String>,
    ) {
        let sample_rate = sample_rate.filter(|&sr| (8000..=768000).contains(&sr));
        let current_spec = self.source_spec.lock().clone();
        let can_gapless_prequeue = {
            let st = self.state.lock();
            st.gapless
                && sample_rate.is_some()
                && sample_rate == current_spec.sample_rate
                && bit_depth == current_spec.bit_depth
        };

        // Remove any previously queued item beyond index 0 if mpv is running
        if let Some(count_val) = self
            .send_ipc(json!(["get_property", "playlist-count"]))
            .and_then(|v| v.get("data").and_then(|d| d.as_u64()))
        {
            if count_val > 1 {
                for idx in (1..count_val).rev() {
                    let _ = self.send_ipc(json!(["playlist-remove", idx]));
                }
            }
        }

        if !can_gapless_prequeue {
            self.state.lock().next_path = None;
            *self.next_source_spec.lock() = None;
            return;
        }

        if let Some(path) = next_path {
            if Path::new(&path).is_file() {
                self.state.lock().next_path = Some(path.clone());
                *self.next_source_spec.lock() = Some(SourceSpec {
                    sample_rate,
                    bit_depth,
                    format,
                });
                let _ = self.send_ipc(json!(["loadfile", path, "append"]));
                return;
            }
        }

        self.state.lock().next_path = None;
        *self.next_source_spec.lock() = None;
    }

    pub fn play(&self) {
        let (should_unpause, reload_path) = {
            let mut st = self.state.lock();
            if st.playing && st.paused {
                st.paused = false;
                (true, None)
            } else if !st.playing {
                (false, st.current_path.clone())
            } else {
                (false, None)
            }
        };

        if let Some(path) = reload_path {
            let spec = self.source_spec.lock().clone();
            let _ = self.play_file(
                &path,
                spec.sample_rate,
                spec.bit_depth,
                spec.format,
                None,
                false,
            );
            return;
        }

        if should_unpause {
            self.set_prop("pause", json!(false));
            self.notify_mpris();
        }
    }

    pub fn pause(&self) {
        let should_pause = {
            let mut st = self.state.lock();
            if st.playing && !st.paused {
                st.paused = true;
                true
            } else {
                false
            }
        };
        if should_pause {
            self.set_prop("pause", json!(true));
            self.notify_mpris();
        }
    }

    pub fn toggle_pause(&self) -> bool {
        let (paused, current_path, was_idle) = {
            let mut st = self.state.lock();
            if !st.playing && st.current_path.is_some() {
                (false, st.current_path.clone(), true)
            } else {
                st.paused = !st.paused;
                (st.paused, None, false)
            }
        };

        if was_idle {
            if let Some(path) = current_path {
                let spec = self.source_spec.lock().clone();
                let _ = self.play_file(&path, spec.sample_rate, spec.bit_depth, spec.format, None, false);
                return false;
            }
        }

        self.set_prop("pause", json!(paused));
        self.notify_mpris();
        paused
    }

    pub fn stop(&self) {
        let _ = self.send_ipc(json!(["stop"]));
        self.reset_pipewire_forced_rate();
        {
            let mut st = self.state.lock();
            st.playing = false;
            st.paused = false;
            st.position_ms = 0;
            st.hardware_params = None;
            st.signal_path = default_idle_signal_path();
        }
        self.notify_mpris();
    }

    pub fn seek_to(&self, position_ms: u64) {
        let secs = position_ms as f64 / 1000.0;
        let _ = self.send_ipc(json!(["seek", secs, "absolute"]));
        self.state.lock().position_ms = position_ms;
        self.notify_mpris_seeked(position_ms);
    }

    pub fn set_volume(&self, volume: f64) {
        let clamped = volume.clamp(0.0, 100.0);
        let bit_perfect = {
            let mut st = self.state.lock();
            st.volume = clamped;
            if clamped > 0.0 {
                st.muted = false;
            }
            st.bit_perfect
        };
        if !bit_perfect {
            self.set_prop("volume", json!(clamped));
            if clamped > 0.0 {
                self.set_prop("mute", json!(false));
            }
        }
        self.notify_mpris();
    }

    pub fn toggle_mute(&self) -> bool {
        let (muted, bit_perfect) = {
            let mut st = self.state.lock();
            if st.bit_perfect {
                return false;
            }
            st.muted = !st.muted;
            (st.muted, st.bit_perfect)
        };
        if !bit_perfect {
            self.set_prop("mute", json!(muted));
            self.notify_mpris();
        }
        muted
    }

    pub fn set_bit_perfect(&self, enabled: bool) {
        let should_restart;
        {
            let mut st = self.state.lock();
            should_restart = st.audio_device.starts_with("alsa/hw:") && st.bit_perfect != enabled;
            st.bit_perfect = enabled;
            if enabled {
                st.muted = false;
                st.playback_speed = 1.0;
            }
        }
        if should_restart {
            self.restart_and_resume();
        } else {
            self.apply_audio_settings_to_mpv();
        }
        self.notify_mpris();
    }

    pub fn set_pipewire_auto_rate(&self, enabled: bool) {
        let is_playing = {
            let mut st = self.state.lock();
            st.pipewire_auto_rate = enabled;
            st.playing
        };
        if !enabled {
            self.reset_pipewire_forced_rate();
        }
        if is_playing {
            self.restart_and_resume();
        } else if enabled {
            let sr = self.source_spec.lock().sample_rate;
            self.maybe_apply_pipewire_rate(sr);
        }
    }

    pub fn set_gapless(&self, enabled: bool) {
        {
            let mut st = self.state.lock();
            st.gapless = enabled;
        }
        self.set_prop("gapless-audio", json!(if enabled { "weak" } else { "no" }));
    }

    pub fn set_replaygain(&self, mode: &str) {
        let valid = match mode {
            "track" | "album" => mode.to_string(),
            _ => "no".to_string(),
        };
        let bit_perfect = {
            let mut st = self.state.lock();
            st.replaygain_mode = valid.clone();
            st.bit_perfect
        };
        if !bit_perfect {
            self.set_prop("replaygain", json!(valid));
        }
    }

    pub fn set_playback_speed(&self, speed: f64) {
        let clamped = speed.clamp(0.5, 2.0);
        let bit_perfect = {
            let mut st = self.state.lock();
            if st.bit_perfect {
                st.playback_speed = 1.0;
                return;
            }
            st.playback_speed = clamped;
            st.bit_perfect
        };
        if !bit_perfect {
            self.set_prop("speed", json!(clamped));
            self.notify_mpris();
        }
    }

    pub fn set_equalizer(&self, eq: EqualizerSettings) {
        let bit_perfect = {
            let mut st = self.state.lock();
            st.eq = eq;
            st.bit_perfect
        };
        if !bit_perfect {
            self.apply_audio_settings_to_mpv();
        }
    }

    pub fn set_audio_device(&self, device_id: &str) {
        {
            let mut st = self.state.lock();
            st.audio_device = device_id.to_string();
            st.error = None;
        }
        if device_id.starts_with("alsa/hw:") {
            self.reset_pipewire_forced_rate();
        }
        self.restart_and_resume();
    }

    fn restart_and_resume(&self) {
        let (current_path, was_playing, pos_ms, next_path) = {
            let st = self.state.lock();
            (
                st.current_path.clone(),
                st.playing && !st.paused,
                st.position_ms,
                st.next_path.clone(),
            )
        };

        self.kill_mpv();

        if let Err(e) = self.ensure_started() {
            self.state.lock().error = Some(e);
            return;
        }

        if let Some(path) = current_path {
            let spec = self.source_spec.lock().clone();
            let _ = self.play_file(
                &path,
                spec.sample_rate,
                spec.bit_depth,
                spec.format,
                Some(pos_ms),
                !was_playing,
            );
            if let Some(np) = next_path {
                let nspec = self.next_source_spec.lock().clone().unwrap_or_default();
                self.set_next_track(Some(np), nspec.sample_rate, nspec.bit_depth, nspec.format);
            }
        }
    }

    fn apply_audio_settings_to_mpv(&self) {
        let st = self.state.lock().clone();
        self.set_prop("audio-device", json!(st.audio_device));
        self.set_prop("gapless-audio", json!(if st.gapless { "weak" } else { "no" }));

        if st.bit_perfect {
            self.set_prop("audio-samplerate", json!(0));
            self.set_prop("af", json!(""));
            self.set_prop("replaygain", json!("no"));
            self.set_prop("audio-pitch-correction", json!("no"));
            self.set_prop("speed", json!(1.0));
            self.set_prop("volume", json!(100));
            self.set_prop("mute", json!(false));
            self.set_prop(
                "audio-exclusive",
                json!(if st.audio_device.starts_with("alsa/hw:") {
                    "yes"
                } else {
                    "no"
                }),
            );
        } else {
            self.set_prop("audio-exclusive", json!("no"));
            self.set_prop("volume", json!(st.volume));
            self.set_prop("mute", json!(st.muted));
            self.set_prop("replaygain", json!(st.replaygain_mode));
            self.set_prop("audio-pitch-correction", json!("yes"));
            self.set_prop("speed", json!(st.playback_speed.clamp(0.5, 2.0)));
            let af = build_eq_filter(&st.eq);
            self.set_prop("af", json!(af));
        }
    }

    pub fn kill_mpv(&self) {
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = fs::remove_file(&self.socket_path);
    }

    pub fn shutdown(&self) {
        self.kill_mpv();
        self.reset_pipewire_forced_rate();
    }

    pub fn spawn_observer(&self, app: AppHandle) {
        let socket_path = self.socket_path.clone();
        let state = self.state.clone();
        let source_spec = self.source_spec.clone();
        let next_source_spec = self.next_source_spec.clone();
        let stderr_lines = self.stderr_lines.clone();
        let pending_seek_ms = self.pending_seek_ms.clone();
        let pending_pause_after_load = self.pending_pause_after_load.clone();
        let generation = self.generation.clone();
        let is_switching = self.is_switching.clone();
        let mpris = self.mpris.clone();

        std::thread::spawn(move || loop {
            if !Path::new(&socket_path).exists() {
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }

            let conn_gen = generation.load(Ordering::SeqCst);
            let stream = match UnixStream::connect(&socket_path) {
                Ok(s) => s,
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                }
            };

            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
            let mut writer = match stream.try_clone() {
                Ok(w) => w,
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                }
            };

            let props = [
                (1, "time-pos"),
                (2, "duration"),
                (3, "pause"),
                (4, "idle-active"),
                (5, "audio-params"),
                (6, "audio-out-params"),
                (7, "audio-codec-name"),
                (8, "current-ao"),
                (9, "audio-bitrate"),
                (10, "path"),
                (11, "playlist-pos"),
            ];

            let mut sub_ok = true;
            for (id, name) in props {
                let msg = format!("{}\n", json!({ "command": ["observe_property", id, name] }));
                if writer.write_all(msg.as_bytes()).is_err() {
                    sub_ok = false;
                    break;
                }
            }
            if !sub_ok {
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }

            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            let mut last_emit = Instant::now() - Duration::from_secs(1);
            let mut last_hw_poll = Instant::now() - Duration::from_secs(2);
            let mut dirty = false;

            loop {
                if generation.load(Ordering::SeqCst) != conn_gen {
                    break;
                }

                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        // mpv closed socket
                        break;
                    }
                    Ok(_) => {
                        if let Ok(v) = serde_json::from_str::<Value>(&line) {
                            let event = v.get("event").and_then(|e| e.as_str()).unwrap_or("");
                            let mut force_emit = false;
                            let mut mpris_dirty = false;

                            match event {
                                "property-change" => {
                                    let name = v.get("name").and_then(|n| n.as_str()).unwrap_or("");
                                    let data = v.get("data");
                                    let mut st = state.lock();

                                    match name {
                                        "time-pos" => {
                                            if let Some(pos) = data.and_then(|d| d.as_f64()) {
                                                st.position_ms = (pos.max(0.0) * 1000.0).round() as u64;
                                                dirty = true;
                                            }
                                        }
                                        "duration" => {
                                            if let Some(dur) = data.and_then(|d| d.as_f64()) {
                                                let new_dur = (dur.max(0.0) * 1000.0).round() as u64;
                                                let prev_dur = st.duration_ms;
                                                st.duration_ms = new_dur;
                                                if prev_dur == 0 || prev_dur.abs_diff(new_dur) > 1000 {
                                                    mpris_dirty = true;
                                                }
                                                dirty = true;
                                            }
                                        }
                                        "pause" => {
                                            if let Some(p) = data.and_then(|d| d.as_bool()) {
                                                st.paused = p;
                                                force_emit = true;
                                                mpris_dirty = true;
                                            }
                                        }
                                        "idle-active" => {
                                            if let Some(idle) = data.and_then(|d| d.as_bool()) {
                                                if idle {
                                                    if is_switching.load(Ordering::SeqCst) {
                                                        continue;
                                                    }
                                                    st.playing = false;
                                                    st.hardware_params = None;
                                                    st.signal_path = default_idle_signal_path();
                                                } else {
                                                    st.playing = true;
                                                }
                                                force_emit = true;
                                                mpris_dirty = true;
                                            }
                                        }
                                        "audio-params" => {
                                            if let Some(obj) = data.and_then(|d| d.as_object()) {
                                                st.decoder_sample_rate = obj
                                                    .get("samplerate")
                                                    .and_then(|x| x.as_u64())
                                                    .map(|x| x as u32);
                                                st.decoder_format = obj
                                                    .get("format")
                                                    .and_then(|x| x.as_str())
                                                    .map(|s| s.to_string());
                                                if st.output_sample_rate.is_none() {
                                                    st.output_sample_rate = st.decoder_sample_rate;
                                                }
                                                if st.output_format.is_none() {
                                                    st.output_format = st.decoder_format.clone();
                                                }
                                                if let Some(ch) = obj
                                                    .get("hr-channels")
                                                    .and_then(|x| x.as_str())
                                                {
                                                    st.output_channels = Some(ch.to_string());
                                                }
                                                let spec = source_spec.lock().clone();
                                                st.signal_path = compute_signal_path(&st, &spec);
                                                force_emit = true;
                                            }
                                        }
                                        "audio-out-params" => {
                                            if let Some(obj) = data.and_then(|d| d.as_object()) {
                                                st.output_sample_rate = obj
                                                    .get("samplerate")
                                                    .and_then(|x| x.as_u64())
                                                    .map(|x| x as u32);
                                                st.output_format = obj
                                                    .get("format")
                                                    .and_then(|x| x.as_str())
                                                    .map(|s| s.to_string());
                                                if let Some(ch) = obj
                                                    .get("hr-channels")
                                                    .and_then(|x| x.as_str())
                                                {
                                                    st.output_channels = Some(ch.to_string());
                                                }
                                                let hw = read_active_hw_params(&st.audio_device);
                                                st.hardware_params = hw;
                                                let spec = source_spec.lock().clone();
                                                st.signal_path = compute_signal_path(&st, &spec);
                                                force_emit = true;
                                            }
                                        }
                                        "audio-codec-name" => {
                                            if let Some(c) = data.and_then(|d| d.as_str()) {
                                                st.codec = Some(c.to_string());
                                                dirty = true;
                                            }
                                        }
                                        "current-ao" => {
                                            if let Some(ao) = data.and_then(|d| d.as_str()) {
                                                st.current_ao = ao.to_string();
                                                let hw = read_active_hw_params(&st.audio_device);
                                                st.hardware_params = hw;
                                                let spec = source_spec.lock().clone();
                                                st.signal_path = compute_signal_path(&st, &spec);
                                                force_emit = true;
                                            }
                                        }
                                        "audio-bitrate" => {
                                            if let Some(br) = data.and_then(|d| d.as_f64()) {
                                                st.audio_bitrate = Some(br.round() as u64);
                                                dirty = true;
                                            }
                                        }
                                        "playlist-pos" => {
                                            if let Some(pos) = data.and_then(|d| d.as_i64()) {
                                                if pos == 1 {
                                                    // Gapless transition into pre-queued next track!
                                                    let advanced_path = st.next_path.take();
                                                    if let Some(np) = advanced_path {
                                                        st.current_path = Some(np.clone());
                                                        st.position_ms = 0;
                                                        if let Some(ns) = next_source_spec.lock().take() {
                                                            *source_spec.lock() = ns;
                                                        }
                                                        // Remove finished track 0 so playlist stays clean
                                                        let rm = format!("{}\n", json!({ "command": ["playlist-remove", 0] }));
                                                        let _ = writer.write_all(rm.as_bytes());
                                                        drop(st);
                                                        let _ = app.emit("gapless-advanced", np);
                                                        force_emit = true;
                                                        mpris_dirty = true;
                                                    }
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                "file-loaded" => {
                                    // Apply any pending seek/pause cleanly now that file is loaded
                                    if let Some(ms) = pending_seek_ms.lock().take() {
                                        let secs = ms as f64 / 1000.0;
                                        let cmd = format!(
                                            "{}\n",
                                            json!({ "command": ["seek", secs, "absolute"] })
                                        );
                                        let _ = writer.write_all(cmd.as_bytes());
                                    }
                                    if *pending_pause_after_load.lock() {
                                        *pending_pause_after_load.lock() = false;
                                        let cmd = format!(
                                            "{}\n",
                                            json!({ "command": ["set_property", "pause", true] })
                                        );
                                        let _ = writer.write_all(cmd.as_bytes());
                                    }
                                    let mut st = state.lock();
                                    st.playing = true;
                                    st.error = None;
                                    st.hardware_params = read_active_hw_params(&st.audio_device);
                                    let spec = source_spec.lock().clone();
                                    st.signal_path = compute_signal_path(&st, &spec);
                                    force_emit = true;
                                    mpris_dirty = true;
                                }
                                "end-file" => {
                                    let reason = v
                                        .get("reason")
                                        .and_then(|r| r.as_str())
                                        .unwrap_or("");
                                    if reason == "stop" {
                                        // Clean internal stop during rate/device switch; do not advance or error
                                    } else if reason == "eof" {
                                        let has_gapless_next = {
                                            let st = state.lock();
                                            st.gapless && st.next_path.is_some()
                                        };
                                        if !has_gapless_next {
                                            {
                                                let mut st = state.lock();
                                                st.playing = false;
                                                st.position_ms = st.duration_ms;
                                            }
                                            let _ = app.emit("track-ended", ());
                                            force_emit = true;
                                            mpris_dirty = true;
                                        }
                                    } else if reason == "error" {
                                        let file_err = v
                                            .get("file_error")
                                            .and_then(|e| e.as_str())
                                            .unwrap_or("audio playback error");
                                        let stderr_tail: String = stderr_lines
                                            .lock()
                                            .iter()
                                            .rev()
                                            .take(3)
                                            .cloned()
                                            .collect::<Vec<_>>()
                                            .into_iter()
                                            .rev()
                                            .collect::<Vec<_>>()
                                            .join(" | ");
                                        let full_err = if stderr_tail.is_empty() {
                                            format!("Playback error: {}", file_err)
                                        } else {
                                            format!("{}: {}", file_err, stderr_tail)
                                        };
                                        let mut st = state.lock();
                                        st.playing = false;
                                        st.error = Some(full_err);
                                        force_emit = true;
                                        mpris_dirty = true;
                                    }
                                }
                                _ => {}
                            }

                            if mpris_dirty {
                                if let Some(m) = mpris.lock().as_ref() {
                                    m.notify_state_changed();
                                }
                            }

                            if force_emit || (dirty && last_emit.elapsed() >= Duration::from_millis(65))
                            {
                                let snapshot = state.lock().clone();
                                let _ = app.emit("playback-state", snapshot);
                                last_emit = Instant::now();
                                dirty = false;
                            }
                        }
                    }
                    Err(ref e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut =>
                    {
                        // Periodically refresh kernel ALSA hw_params (~1.5s) while playing
                        if last_hw_poll.elapsed() >= Duration::from_millis(1500) {
                            last_hw_poll = Instant::now();
                            let mut st = state.lock();
                            if st.playing && !st.paused {
                                let hw = read_active_hw_params(&st.audio_device);
                                if hw.as_ref().map(|h| (&h.sample_rate, &h.format))
                                    != st.hardware_params.as_ref().map(|h| (&h.sample_rate, &h.format))
                                {
                                    st.hardware_params = hw;
                                    let spec = source_spec.lock().clone();
                                    st.signal_path = compute_signal_path(&st, &spec);
                                    let snapshot = st.clone();
                                    drop(st);
                                    let _ = app.emit("playback-state", snapshot);
                                    last_emit = Instant::now();
                                }
                            }
                        }
                        if dirty && last_emit.elapsed() >= Duration::from_millis(65) {
                            let snapshot = state.lock().clone();
                            let _ = app.emit("playback-state", snapshot);
                            last_emit = Instant::now();
                            dirty = false;
                        }
                    }
                    Err(_) => {
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(120));
        });
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn default_idle_signal_path() -> SignalPathStatus {
    SignalPathStatus {
        status: "idle".to_string(),
        summary: "Idle — select a local track to begin playback".to_string(),
        source_sample_rate: None,
        source_bit_depth: None,
        source_format: None,
        decoder_sample_rate: None,
        decoder_format: None,
        output_sample_rate: None,
        output_format: None,
        hardware_sample_rate: None,
        hardware_format: None,
        hardware_device: None,
        dsp_active: false,
        dsp_details: vec![],
        resampled: false,
        exclusive_mode: false,
    }
}

fn compute_signal_path(st: &PlaybackState, src: &SourceSpec) -> SignalPathStatus {
    if !st.playing && st.current_path.is_none() {
        return default_idle_signal_path();
    }

    let mut dsp_details = Vec::new();
    if !st.bit_perfect {
        if st.volume < 99.5 {
            dsp_details.push(format!("Software Volume ({:.0}%)", st.volume));
        }
        if st.eq.enabled {
            dsp_details.push(format!("10-Band EQ ({})", st.eq.preset));
        }
        if st.replaygain_mode != "no" {
            dsp_details.push(format!("ReplayGain ({})", st.replaygain_mode));
        }
        if (st.playback_speed - 1.0).abs() > 0.01 {
            dsp_details.push(format!("Speed ({:.2}x)", st.playback_speed));
        }
    }
    let dsp_active = !dsp_details.is_empty();

    let src_sr = src.sample_rate.or(st.decoder_sample_rate);
    let out_sr = st.output_sample_rate;
    let hw_sr = st.hardware_params.as_ref().and_then(|h| h.sample_rate);
    let hw_fmt = st.hardware_params.as_ref().and_then(|h| h.format.clone());
    let hw_dev = st.hardware_params.as_ref().map(|h| h.card_device.clone());

    let resampled_by_ao = match (src_sr, out_sr) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    };
    let resampled_by_hw = match (src_sr, hw_sr) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    };
    let resampled = resampled_by_ao || resampled_by_hw;
    let exclusive = st.bit_perfect && st.audio_device.starts_with("alsa/hw:");

    let (status, summary) = if !st.playing {
        ("idle".to_string(), "Playback stopped".to_string())
    } else if dsp_active {
        (
            "dsp".to_string(),
            format!("DSP Active ({})", dsp_details.join(", ")),
        )
    } else if resampled {
        let target_sr = hw_sr.or(out_sr).unwrap_or(0);
        let src_rate = src_sr.unwrap_or(0);
        (
            "resampled".to_string(),
            format!(
                "Resampled ({:.1} kHz → {:.1} kHz) — enable PipeWire Auto-Rate or ALSA Direct hw: DAC",
                src_rate as f64 / 1000.0,
                target_sr as f64 / 1000.0
            ),
        )
    } else if st.bit_perfect && exclusive {
        (
            "bit-perfect".to_string(),
            "Bit-Perfect Exclusive Hardware DAC (ALSA Direct)".to_string(),
        )
    } else if st.bit_perfect && hw_sr.is_some() && hw_sr == src_sr {
        (
            "bit-perfect".to_string(),
            format!(
                "Bit-Perfect Verified ({:.1} kHz hardware lock)",
                hw_sr.unwrap_or(0) as f64 / 1000.0
            ),
        )
    } else if st.bit_perfect {
        (
            "lossless".to_string(),
            "Lossless Native Path (No Resampling or DSP)".to_string(),
        )
    } else {
        (
            "lossless".to_string(),
            "Lossless Output (Software Mixer Ready)".to_string(),
        )
    };

    SignalPathStatus {
        status,
        summary,
        source_sample_rate: src_sr,
        source_bit_depth: src.bit_depth,
        source_format: src.format.clone().or_else(|| st.codec.clone()),
        decoder_sample_rate: st.decoder_sample_rate,
        decoder_format: st.decoder_format.clone(),
        output_sample_rate: out_sr,
        output_format: st.output_format.clone(),
        hardware_sample_rate: hw_sr,
        hardware_format: hw_fmt,
        hardware_device: hw_dev,
        dsp_active,
        dsp_details,
        resampled,
        exclusive_mode: exclusive,
    }
}

pub fn build_eq_filter(eq: &EqualizerSettings) -> String {
    if !eq.enabled {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    if eq.preamp_db.abs() > 0.05 {
        parts.push(format!("volume={:.1}dB", eq.preamp_db.clamp(-12.0, 12.0)));
    }
    for (i, &freq) in EQ_FREQS.iter().enumerate() {
        let gain = eq.bands.get(i).copied().unwrap_or(0.0).clamp(-12.0, 12.0);
        if gain.abs() > 0.05 {
            parts.push(format!("equalizer=f={}:t=o:w=1:g={:.1}", freq, gain));
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("lavfi=[{}]", parts.join(","))
    }
}

pub fn read_active_hw_params(preferred_device: &str) -> Option<HardwareOutputParams> {
    // If preferred is alsa/hw:X,Y, check that exact subdevice first
    if let Some(rest) = preferred_device.strip_prefix("alsa/hw:") {
        let mut parts = rest.split(',');
        if let (Some(card), Some(dev)) = (parts.next(), parts.next()) {
            let path = format!("/proc/asound/card{}/pcm{}p/sub0/hw_params", card.trim(), dev.trim());
            if let Some(p) = parse_hw_params_file(&path, &format!("hw:{},{}", card.trim(), dev.trim()))
            {
                return Some(p);
            }
        }
    }

    // Otherwise scan /proc/asound/card*/pcm*p/sub*/hw_params for any active playback stream
    let asound = fs::read_dir("/proc/asound").ok()?;
    for card_entry in asound.flatten() {
        let cname = card_entry.file_name().to_string_lossy().to_string();
        if !cname.starts_with("card") || !cname[4..].chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let card_num = &cname[4..];
        let Ok(pcms) = fs::read_dir(card_entry.path()) else {
            continue;
        };
        for pcm_entry in pcms.flatten() {
            let pname = pcm_entry.file_name().to_string_lossy().to_string();
            if !pname.starts_with("pcm") || !pname.ends_with('p') {
                continue;
            }
            let dev_num = &pname[3..pname.len() - 1];
            let sub_path = pcm_entry.path().join("sub0").join("hw_params");
            if let Some(sub_str) = sub_path.to_str() {
                if let Some(p) =
                    parse_hw_params_file(sub_str, &format!("hw:{},{}", card_num, dev_num))
                {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn parse_hw_params_file(path: &str, card_device: &str) -> Option<HardwareOutputParams> {
    let content = fs::read_to_string(path).ok()?;
    let trimmed = content.trim();
    if trimmed.is_empty() || trimmed == "closed" {
        return None;
    }

    let mut params = HardwareOutputParams {
        card_device: card_device.to_string(),
        access: None,
        format: None,
        sample_rate: None,
        channels: None,
        period_size: None,
        buffer_size: None,
    };

    for line in trimmed.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            match key {
                "access" => params.access = Some(val.to_string()),
                "format" => params.format = Some(val.to_string()),
                "channels" => params.channels = val.parse::<u32>().ok(),
                "rate" => {
                    // Format: "48000 (48000/1)"
                    if let Some(first) = val.split_whitespace().next() {
                        params.sample_rate = first.parse::<u32>().ok();
                    }
                }
                "period_size" => params.period_size = val.parse::<u32>().ok(),
                "buffer_size" => params.buffer_size = val.parse::<u32>().ok(),
                _ => {}
            }
        }
    }

    Some(params)
}

fn inspect_dac_capabilities(card: u32, device: u32, card_name: &str) -> DacCapabilities {
    let card_dir = format!("/proc/asound/card{}", card);
    let usb_id = fs::read_to_string(format!("{}/usbid", card_dir))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let is_usb_dac = usb_id.is_some() || Path::new(&format!("{}/stream0", card_dir)).exists();

    let mut rates_set: HashSet<u32> = HashSet::new();
    let mut formats_set: HashSet<String> = HashSet::new();
    let mut supports_dsd = false;

    // Parse USB DAC stream0 capabilities
    if let Ok(stream0) = fs::read_to_string(format!("{}/stream0", card_dir)) {
        let mut in_playback = false;
        for line in stream0.lines() {
            let t = line.trim();
            if t.starts_with("Playback:") {
                in_playback = true;
                continue;
            }
            if t.starts_with("Capture:") {
                in_playback = false;
                continue;
            }
            if !in_playback {
                continue;
            }
            if let Some(fmt) = t.strip_prefix("Format:") {
                let f = fmt.trim().to_string();
                if f.contains("DSD") || f.contains("SPECIAL") {
                    supports_dsd = true;
                }
                formats_set.insert(f);
            } else if let Some(rates_str) = t.strip_prefix("Rates:") {
                for tok in rates_str.split(|c: char| c == ',' || c.is_whitespace()) {
                    if let Ok(r) = tok.trim().parse::<u32>() {
                        if r >= 8000 {
                            rates_set.insert(r);
                        }
                    }
                }
            }
        }
    }

    // Fallback for HDA-Intel codecs: inspect /proc/asound/cardX/codec#*
    if rates_set.is_empty() {
        if let Ok(entries) = fs::read_dir(&card_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with("codec#") {
                    if let Ok(text) = fs::read_to_string(e.path()) {
                        for line in text.lines() {
                            let t = line.trim();
                            if t.starts_with("rates [") {
                                if let Some((_, after)) = t.split_once("]:") {
                                    for tok in after.split_whitespace() {
                                        if let Ok(r) = tok.parse::<u32>() {
                                            rates_set.insert(r);
                                        }
                                    }
                                }
                            } else if t.starts_with("bits [") {
                                if let Some((_, after)) = t.split_once("]:") {
                                    for tok in after.split_whitespace() {
                                        formats_set.insert(format!("{}-bit", tok));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut supported_rates: Vec<u32> = rates_set.into_iter().collect();
    supported_rates.sort();
    let mut supported_formats: Vec<String> = formats_set.into_iter().collect();
    supported_formats.sort();

    DacCapabilities {
        card_number: card,
        device_number: device,
        card_name: card_name.to_string(),
        is_usb_dac,
        usb_id,
        supported_rates,
        supported_formats,
        supports_dsd,
    }
}

pub fn list_audio_devices() -> Vec<AudioDevice> {
    let mut devices = Vec::new();
    let mut seen = HashSet::new();

    // 1. Enumerate ALSA Direct Hardware DACs first via `aplay -l` (prioritize USB DACs & Direct Hardware)
    if let Ok(out) = Command::new("aplay").arg("-l").output() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            if line.starts_with("card ") {
                // Example: card 1: Generic_1 [HD-Audio Generic], device 0: ALC287 Analog [ALC287 Analog]
                if let (Some(card_part), Some(dev_idx)) =
                    (line.split(':').next(), line.find("device "))
                {
                    let card_num_str = card_part.trim_start_matches("card ").trim();
                    let dev_part = &line[dev_idx + 7..];
                    if let Some(dev_num_str) = dev_part.split(':').next() {
                        let card_num = card_num_str.parse::<u32>().unwrap_or(0);
                        let dev_num = dev_num_str.trim().parse::<u32>().unwrap_or(0);
                        let hw_id = format!("alsa/hw:{},{}", card_num, dev_num);
                        if seen.insert(hw_id.clone()) {
                            let clean_name = dev_part
                                .split_once(':')
                                .map(|(_, rest)| rest.trim())
                                .unwrap_or(line);
                            let card_label = line
                                .split_once(':')
                                .and_then(|(_, r)| r.split(", device ").next())
                                .unwrap_or("")
                                .trim();
                            let dac_info = inspect_dac_capabilities(card_num, dev_num, card_label);
                            let is_usb = dac_info.is_usb_dac;
                            let rates_hint = if !dac_info.supported_rates.is_empty() {
                                let max_khz = *dac_info.supported_rates.last().unwrap_or(&48000) as f64
                                    / 1000.0;
                                format!(" • up to {:.1} kHz", max_khz)
                            } else {
                                String::new()
                            };
                            devices.push(AudioDevice {
                                id: hw_id.clone(),
                                name: if is_usb {
                                    format!("USB DAC: {} ({})", card_label, clean_name)
                                } else {
                                    format!("{} — {}", card_label, clean_name)
                                },
                                description: format!(
                                    "Exclusive bit-perfect ALSA direct ({}){}",
                                    hw_id, rates_hint
                                ),
                                backend: "alsa-direct".to_string(),
                                is_hardware_direct: true,
                                is_usb_dac: is_usb,
                                dac_info: Some(dac_info),
                            });
                        }
                    }
                }
            }
        }
    }

    // 2. Enumerate PipeWire / Auto / System outputs from mpv (skip noisy virtual ALSA resampling plugins)
    let skip_prefixes = [
        "alsa/lavrate",
        "alsa/samplerate",
        "alsa/speex",
        "alsa/upmix",
        "alsa/vdownmix",
        "alsa/oss",
        "alsa/usbstream",
        "alsa/surround",
        "openal",
        "sdl",
        "sndio",
    ];

    if let Ok(out) = Command::new("mpv").arg("--audio-device=help").output() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut parsed: Vec<(String, String)> = Vec::new();
        let mut has_bare_pipewire = false;
        let mut pipewire_suffixes: HashSet<String> = HashSet::new();

        for line in stdout.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix('\'') {
                if let Some(end_quote) = rest.find('\'') {
                    let id = rest[..end_quote].to_string();
                    if skip_prefixes.iter().any(|p| id.starts_with(p)) {
                        continue;
                    }
                    let desc = rest[end_quote + 1..]
                        .trim()
                        .trim_start_matches('(')
                        .trim_end_matches(')')
                        .to_string();
                    if id == "pipewire" {
                        has_bare_pipewire = true;
                    } else if let Some(suffix) = id.strip_prefix("pipewire/") {
                        pipewire_suffixes.insert(suffix.to_string());
                    }
                    parsed.push((id, desc));
                }
            }
        }

        for (id, desc) in parsed {
            if id == "pulse" && has_bare_pipewire {
                continue;
            }
            if let Some(suffix) = id.strip_prefix("pulse/") {
                if pipewire_suffixes.contains(suffix) {
                    continue;
                }
            }
            let backend = if id == "auto" {
                "auto"
            } else if id.starts_with("pipewire") {
                "pipewire"
            } else if id.starts_with("pulse") {
                "pulse"
            } else if id.starts_with("alsa/hw:") {
                "alsa-direct"
            } else if id.starts_with("alsa") {
                "alsa"
            } else {
                "other"
            };
            if seen.insert(id.clone()) {
                devices.push(AudioDevice {
                    name: if id == "auto" {
                        "System Default (Auto / PipeWire)".to_string()
                    } else {
                        desc
                    },
                    description: id.clone(),
                    id,
                    backend: backend.to_string(),
                    is_hardware_direct: backend == "alsa-direct",
                    is_usb_dac: false,
                    dac_info: None,
                });
            }
        }
    }

    // Sort: USB DACs first, then Auto/PipeWire, then ALSA Direct hardware, then others
    devices.sort_by_key(|d| {
        if d.is_usb_dac {
            0
        } else if d.id == "auto" {
            1
        } else if d.backend == "pipewire" {
            2
        } else if d.is_hardware_direct {
            3
        } else {
            4
        }
    });

    devices
}

pub fn get_pipewire_status() -> PipeWireStatus {
    let config_path = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("pipewire/pipewire.conf.d/99-archivetune-bitperfect.conf");

    let mut status = PipeWireStatus {
        available: false,
        clock_rate: None,
        force_rate: None,
        allowed_rates: vec![],
        quantum: None,
        multi_rate_configured: config_path.exists(),
        config_path: config_path.to_string_lossy().to_string(),
    };

    let Ok(out) = Command::new("pw-metadata").args(["-n", "settings"]).output() else {
        return status;
    };
    if !out.status.success() {
        return status;
    }

    status.available = true;
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if let Some(val) = extract_pw_meta_value(line, "clock.rate") {
            status.clock_rate = val.parse::<u32>().ok();
        } else if let Some(val) = extract_pw_meta_value(line, "clock.force-rate") {
            status.force_rate = val.parse::<u32>().ok().filter(|&r| r > 0);
        } else if let Some(val) = extract_pw_meta_value(line, "clock.quantum") {
            status.quantum = val.parse::<u32>().ok();
        } else if let Some(val) = extract_pw_meta_value(line, "clock.allowed-rates") {
            let rates: Vec<u32> = val
                .trim_matches(|c| c == '[' || c == ']')
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter_map(|s| s.trim().parse::<u32>().ok())
                .collect();
            if !rates.is_empty() {
                status.allowed_rates = rates;
            }
        }
    }
    if status.allowed_rates.len() >= 4 {
        status.multi_rate_configured = true;
    }
    status
}

fn extract_pw_meta_value(line: &str, key: &str) -> Option<String> {
    let key_token = format!("key:'{}'", key);
    if !line.contains(&key_token) {
        return None;
    }
    let val_idx = line.find("value:'")?;
    let rest = &line[val_idx + 7..];
    let end = rest.find('\'')?;
    Some(rest[..end].to_string())
}

pub fn install_pipewire_bitperfect_config() -> Result<PipeWireStatus, String> {
    let config_dir = dirs::config_dir()
        .ok_or_else(|| "Could not resolve ~/.config directory".to_string())?
        .join("pipewire/pipewire.conf.d");
    fs::create_dir_all(&config_dir).map_err(|e| e.to_string())?;

    let config_file = config_dir.join("99-archivetune-bitperfect.conf");
    let content = r#"# Generated by Symphotific (by fewergvg) for bit-perfect dynamic sample-rate switching
context.properties = {
    default.clock.rate          = 48000
    default.clock.allowed-rates = [ 44100 48000 88200 96000 176400 192000 352800 384000 ]
}
"#;
    fs::write(&config_file, content).map_err(|e| e.to_string())?;

    // Try applying allowed-rates live via pw-metadata as well if supported
    let _ = Command::new("pw-metadata")
        .args([
            "-n",
            "settings",
            "0",
            "clock.allowed-rates",
            "[ 44100 48000 88200 96000 176400 192000 352800 384000 ]",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    Ok(get_pipewire_status())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_lavfi_equalizer_filter() {
        let mut eq = EqualizerSettings::default();
        assert_eq!(build_eq_filter(&eq), "");

        eq.enabled = true;
        eq.preamp_db = -2.0;
        eq.bands[0] = 3.5;
        eq.bands[5] = 1.5;
        let filter = build_eq_filter(&eq);
        assert!(filter.starts_with("lavfi=["));
        assert!(filter.contains("volume=-2.0dB"));
        assert!(filter.contains("equalizer=f=32:t=o:w=1:g=3.5"));
        assert!(filter.contains("equalizer=f=1000:t=o:w=1:g=1.5"));
    }

    #[test]
    fn discovers_audio_devices_and_pipewire() {
        let devices = list_audio_devices();
        assert!(!devices.is_empty(), "expected at least one audio device");
        assert!(devices.iter().any(|d| d.id == "auto"));
        let pw = get_pipewire_status();
        assert!(!pw.config_path.is_empty());
    }

    #[test]
    fn mpv_engine_starts_and_accepts_ipc() {
        let engine = AudioEngine::new();
        engine
            .ensure_started()
            .expect("mpv should start cleanly in bit-perfect mode");
        let resp = engine
            .send_ipc(json!(["get_property", "mpv-version"]))
            .expect("IPC socket should respond");
        assert_eq!(resp.get("error").and_then(|e| e.as_str()), Some("success"));
        engine.apply_audio_settings_to_mpv();
        engine.shutdown();
    }

    #[test]
    fn mpv_switches_sample_rate_without_resampling() {
        let engine = AudioEngine::new();

        // Verify pulse/ device upgrades to native pipewire/ when PipeWire is present
        engine.apply_initial_settings(
            true,
            true,
            "pulse/alsa_output.test-dac",
            100.0,
            "no",
            true,
            EqualizerSettings::default(),
        );
        if get_pipewire_status().available {
            assert_eq!(engine.state.lock().audio_device, "pipewire/alsa_output.test-dac");
        }

        // Verify list_audio_devices deduplicates pulse/ entries when pipewire/ exists
        let devices = list_audio_devices();
        let pw_suffixes: HashSet<String> = devices
            .iter()
            .filter_map(|d| d.id.strip_prefix("pipewire/").map(|s| s.to_string()))
            .collect();
        for d in &devices {
            if let Some(suffix) = d.id.strip_prefix("pulse/") {
                assert!(
                    !pw_suffixes.contains(suffix),
                    "duplicate pulse/ device {} should be filtered when pipewire/ exists",
                    d.id
                );
            }
        }

        // Verify set_next_track only pre-queues when sample rate AND bit depth match
        let temp_next = std::env::temp_dir().join("archivetune-next-rate-test.flac");
        let _ = fs::write(&temp_next, b"");
        let next_str = temp_next.to_string_lossy().to_string();

        *engine.source_spec.lock() = SourceSpec {
            sample_rate: Some(44100),
            bit_depth: Some(16),
            format: Some("FLAC".to_string()),
        };

        // Different sample rate (96 kHz vs 44.1 kHz) must NOT pre-queue
        engine.set_next_track(Some(next_str.clone()), Some(96000), Some(24), Some("FLAC".to_string()));
        assert!(engine.state.lock().next_path.is_none());

        // Different bit depth (24-bit vs 16-bit at 44.1 kHz) must NOT pre-queue
        engine.set_next_track(Some(next_str.clone()), Some(44100), Some(24), Some("FLAC".to_string()));
        assert!(engine.state.lock().next_path.is_none());

        // Exact match (44.1 kHz / 16-bit) MUST pre-queue for gapless playback
        engine.set_next_track(Some(next_str.clone()), Some(44100), Some(16), Some("FLAC".to_string()));
        assert_eq!(engine.state.lock().next_path.as_deref(), Some(next_str.as_str()));

        let _ = fs::remove_file(&temp_next);
    }
}

fn spawn_mpv_log_reader<R: std::io::Read + Send + 'static>(
    stream: R,
    lines_buf: Arc<Mutex<VecDeque<String>>>,
) {
    std::thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            let mut buf = lines_buf.lock();
            if buf.len() >= 32 {
                buf.pop_front();
            }
            buf.push_back(trimmed);
        }
    });
}
