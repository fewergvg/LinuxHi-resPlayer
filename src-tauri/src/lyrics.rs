use crate::library;
use crate::models::{LyricLine, LyricWord, LyricsPayload};
use base64::Engine as _;
use flate2::read::ZlibDecoder;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibResponse {
    #[serde(default)]
    instrumental: bool,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BetterLyricsResponse {
    ttml: Option<String>,
}

#[derive(Debug, Deserialize)]
struct KugouSearchResponse {
    #[serde(default)]
    candidates: Vec<KugouCandidate>,
}

#[derive(Debug, Deserialize)]
struct KugouCandidate {
    id: String,
    accesskey: String,
    #[serde(default)]
    duration: u64,
    #[serde(default)]
    song: String,
    #[serde(default)]
    singer: String,
}

#[derive(Debug, Deserialize)]
struct KugouDownloadResponse {
    content: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct LrcRedSearchResponse {
    #[serde(default)]
    hits: Vec<LrcRedHit>,
}

#[derive(Debug, Clone, Deserialize)]
struct LrcRedHit {
    isrc: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    album: String,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default, rename = "byModel")]
    by_model: bool,
}

fn cache_json_for_track(track_path: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(track_path.as_bytes());
    let hash = format!("{:x}", hasher.finalize());
    library::lyrics_cache_dir().join(format!("{}.json", &hash[..24]))
}

fn legacy_cache_lrc_for_track(track_path: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(track_path.as_bytes());
    let hash = format!("{:x}", hasher.finalize());
    library::lyrics_cache_dir().join(format!("{}.lrc", &hash[..24]))
}

fn empty_payload(source: &str, offset_ms: i64) -> LyricsPayload {
    LyricsPayload {
        synced: false,
        word_synced: false,
        source: source.to_string(),
        lines: vec![],
        raw_text: String::new(),
        offset_ms,
    }
}

pub fn load_lyrics_for_track(track_path: &str) -> LyricsPayload {
    let audio_path = Path::new(track_path);
    let saved_offset = library::get_lyrics_offset(track_path);

    let apply_offset = |mut p: LyricsPayload| -> LyricsPayload {
        if saved_offset != 0 {
            p.offset_ms = saved_offset;
        }
        p
    };

    // 1. Check sidecar .ttml (word-by-word Apple Music format)
    let ttml_path = audio_path.with_extension("ttml");
    if ttml_path.is_file() {
        if let Ok(content) = fs::read_to_string(&ttml_path) {
            let parsed = parse_ttml(&content, "Sidecar .ttml");
            if !parsed.lines.is_empty() {
                return apply_offset(parsed);
            }
        }
    }

    // 2. Check sidecar .krc (word-by-word KuGou format)
    let krc_path = audio_path.with_extension("krc");
    if krc_path.is_file() {
        if let Ok(bytes) = fs::read(&krc_path) {
            if let Ok(decoded) = decode_krc_bytes(&bytes) {
                let parsed = parse_krc(&decoded, "Sidecar .krc");
                if !parsed.lines.is_empty() {
                    return apply_offset(parsed);
                }
            }
        }
    }

    // 3. Collect local .lrc and embedded tag lyrics
    let mut local_best: Option<LyricsPayload> = None;

    let lrc_path = audio_path.with_extension("lrc");
    if lrc_path.is_file() {
        if let Ok(content) = fs::read_to_string(&lrc_path) {
            let parsed = parse_lrc(&content, "Sidecar .lrc");
            if parsed.word_synced {
                return apply_offset(parsed);
            }
            if !parsed.lines.is_empty() || !parsed.raw_text.trim().is_empty() {
                local_best = Some(parsed);
            }
        }
    }

    if local_best.as_ref().is_none_or(|p| !p.word_synced) {
        if let Ok(tagged_file) = Probe::open(audio_path).and_then(|p| p.read()) {
            'tag_loop: for tag in tagged_file.tags() {
                for item in tag.get_items(&ItemKey::Lyrics) {
                    if let Some(val) = item.value().text() {
                        if !val.trim().is_empty() {
                            let parsed = parse_auto(val, "Embedded Tag");
                            if parsed.word_synced {
                                return apply_offset(parsed);
                            }
                            if local_best.is_none() {
                                local_best = Some(parsed);
                            }
                            break 'tag_loop;
                        }
                    }
                }
                for key_name in [
                    "SYNCEDLYRICS",
                    "LYRICS",
                    "UNSYNCEDLYRICS",
                    "LYRICS:SYNCED",
                    "USLT",
                ] {
                    for item in tag.items() {
                        if let ItemKey::Unknown(ref k) = item.key() {
                            if k.eq_ignore_ascii_case(key_name) {
                                if let Some(val) = item.value().text() {
                                    if !val.trim().is_empty() {
                                        let parsed =
                                            parse_auto(val, &format!("Embedded ({})", key_name));
                                        if parsed.word_synced {
                                            return apply_offset(parsed);
                                        }
                                        if local_best.is_none() {
                                            local_best = Some(parsed);
                                        }
                                        break 'tag_loop;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. Check structured JSON cache (preserves word_synced TTML/KRC results)
    let json_cache = cache_json_for_track(track_path);
    if json_cache.is_file() {
        if let Ok(raw) = fs::read_to_string(&json_cache) {
            if let Ok(cached_payload) = serde_json::from_str::<LyricsPayload>(&raw) {
                if cached_payload.word_synced
                    || (local_best.is_none()
                        && (!cached_payload.lines.is_empty()
                            || !cached_payload.raw_text.trim().is_empty()))
                {
                    return apply_offset(cached_payload);
                }
            }
        }
    }

    // 5. Legacy .lrc cache
    if local_best.is_none() {
        let cached_lrc = legacy_cache_lrc_for_track(track_path);
        if cached_lrc.is_file() {
            if let Ok(content) = fs::read_to_string(&cached_lrc) {
                let parsed = parse_lrc(&content, "LRCLIB (Cached)");
                if !parsed.lines.is_empty() || !parsed.raw_text.trim().is_empty() {
                    return apply_offset(parsed);
                }
            }
        }
    }

    local_best
        .map(apply_offset)
        .unwrap_or_else(|| empty_payload("None", saved_offset))
}

fn save_payload_to_cache(track_path: &str, payload: &LyricsPayload, save_sidecar: bool) {
    let cache_dir = library::lyrics_cache_dir();
    if fs::create_dir_all(&cache_dir).is_ok() {
        if let Ok(json_str) = serde_json::to_string(payload) {
            let _ = fs::write(cache_json_for_track(track_path), json_str);
        }
    }

    if save_sidecar && payload.synced && !payload.lines.is_empty() {
        let lrc_path = Path::new(track_path).with_extension("lrc");
        let enhanced = serialize_enhanced_lrc(payload);
        let _ = fs::write(lrc_path, enhanced);
    }
}

pub async fn fetch_online_lyrics(
    track_path: &str,
    title: &str,
    artist: &str,
    album: &str,
    duration_ms: u64,
    save_sidecar: bool,
    prefer_word_lyrics: bool,
    keep_existing_if_no_word: bool,
) -> Result<LyricsPayload, String> {
    let client = reqwest::Client::builder()
        .user_agent("Symphotific/0.4.2 (https://github.com/fewergvg/Symphotific)")
        .timeout(Duration::from_secs(9))
        .build()
        .map_err(|e| e.to_string())?;

    let saved_offset = library::get_lyrics_offset(track_path);
    let apply_offset = |mut p: LyricsPayload| -> LyricsPayload {
        if saved_offset != 0 {
            p.offset_ms = saved_offset;
        }
        p
    };

    let clean_title = clean_metadata_title(title);
    let primary_artist = artist
        .split([',', '&', '、', '/'])
        .next()
        .unwrap_or(artist)
        .trim()
        .to_string();

    // 1. Primary provider: lrc.red (Word-timed TTML -> Enhanced LRC)
    if let Some(lrc_red_payload) =
        try_fetch_lrc_red(&client, track_path, &clean_title, &primary_artist, album, duration_ms)
            .await
    {
        if lrc_red_payload.word_synced || !keep_existing_if_no_word {
            let final_p = apply_offset(lrc_red_payload);
            save_payload_to_cache(track_path, &final_p, save_sidecar);
            return Ok(final_p);
        }
    }

    // 2. Word-by-word fallbacks (BetterLyrics Apple Music TTML -> KuGou KRC)
    if prefer_word_lyrics {
        if let Some(ttml_payload) =
            try_fetch_betterlyrics(&client, &clean_title, &primary_artist, album, duration_ms).await
        {
            if ttml_payload.word_synced || !keep_existing_if_no_word {
                let final_p = apply_offset(ttml_payload);
                save_payload_to_cache(track_path, &final_p, save_sidecar);
                return Ok(final_p);
            }
        }

        if let Some(krc_payload) =
            try_fetch_kugou_krc(&client, &clean_title, &primary_artist, duration_ms).await
        {
            if krc_payload.word_synced || !keep_existing_if_no_word {
                let final_p = apply_offset(krc_payload);
                save_payload_to_cache(track_path, &final_p, save_sidecar);
                return Ok(final_p);
            }
        }
    }

    // If caller only wanted an upgrade from line-synced to word-synced, keep existing local lyrics
    if keep_existing_if_no_word {
        return Ok(load_lyrics_for_track(track_path));
    }

    // 3. Fallback to LRCLIB (line-synced or plain)
    if let Some(lrclib_payload) =
        try_fetch_lrclib(&client, title, artist, album, duration_ms).await
    {
        let final_p = apply_offset(lrclib_payload);
        save_payload_to_cache(track_path, &final_p, save_sidecar);
        return Ok(final_p);
    }

    Ok(empty_payload("Not Found", saved_offset))
}

fn normalize_lrc_red_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn extract_isrc_from_file(track_path: &str) -> Option<String> {
    let p = Path::new(track_path);
    if !p.is_file() {
        return None;
    }
    let tagged = Probe::open(p).ok()?.read().ok()?;
    for tag in tagged.tags() {
        if let Some(val) = tag.get_string(&ItemKey::Isrc) {
            let cleaned: String = val
                .trim()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .map(|c| c.to_ascii_uppercase())
                .collect();
            if cleaned.len() == 12 {
                return Some(cleaned);
            }
        }
    }
    None
}

fn select_best_lrc_red_hit<'a>(
    hits: &'a [LrcRedHit],
    title: &str,
    artist: &str,
    album: &str,
    duration_ms: u64,
) -> Option<&'a LrcRedHit> {
    let req_title = normalize_lrc_red_text(title);
    let req_artist = normalize_lrc_red_text(artist);
    let req_album = normalize_lrc_red_text(album);
    let variant_tokens = ["remix", "acoustic", "sped up", "slowed", "live", "instrumental", "karaoke"];

    let mut best_hit: Option<&LrcRedHit> = None;
    let mut best_score: i32 = i32::MIN;

    for hit in hits {
        if hit.isrc.trim().is_empty() {
            continue;
        }
        let h_title = normalize_lrc_red_text(&hit.title);
        let h_artist = normalize_lrc_red_text(&hit.artist);
        let h_album = normalize_lrc_red_text(&hit.album);
        let mut score: i32 = 0;

        if !req_title.is_empty() {
            if h_title == req_title {
                score += 50;
            } else if h_title.contains(&req_title) || req_title.contains(&h_title) {
                score += 25;
            } else {
                score -= 25;
            }
            for kw in variant_tokens {
                if h_title.contains(kw) && !req_title.contains(kw) {
                    score -= 18;
                }
            }
        }

        if !req_artist.is_empty() {
            if h_artist == req_artist {
                score += 35;
            } else if h_artist.contains(&req_artist) || req_artist.contains(&h_artist) {
                score += 25;
            } else {
                score -= 20;
            }
        }

        if !req_album.is_empty() && !h_album.is_empty() {
            if h_album == req_album || h_album.contains(&req_album) || req_album.contains(&h_album) {
                score += 12;
            }
        }

        if duration_ms > 0 {
            if let Some(d_secs) = hit.duration {
                let hit_ms = (d_secs * 1000.0).round() as u64;
                let diff = hit_ms.abs_diff(duration_ms);
                if diff <= 2_000 {
                    score += 25;
                } else if diff <= 5_000 {
                    score += 14;
                } else if diff <= 10_000 {
                    score += 5;
                } else if diff > 20_000 {
                    score -= 20;
                }
            }
        }

        if !hit.by_model {
            score += 8;
        }

        if score > best_score {
            best_score = score;
            best_hit = Some(hit);
        }
    }

    if best_score >= 35 {
        best_hit
    } else {
        None
    }
}

async fn fetch_lrc_red_by_isrc(
    client: &reqwest::Client,
    isrc: &str,
) -> Option<LyricsPayload> {
    let client_id = concat!("Symphotific/", env!("CARGO_PKG_VERSION"));
    let ttml_url = format!("https://lrc.red/s/{}.ttml", isrc);
    if let Ok(resp) = client
        .get(&ttml_url)
        .header("X-Client-ID", client_id)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(body) = resp.text().await {
                if !body.trim().is_empty() {
                    let parsed = parse_ttml(&body, "lrc.red");
                    if !parsed.lines.is_empty() {
                        return Some(LyricsPayload {
                            source: if parsed.word_synced {
                                "lrc.red (Word)".to_string()
                            } else {
                                "lrc.red".to_string()
                            },
                            ..parsed
                        });
                    }
                }
            }
        }
    }

    let lrc_url = format!("https://lrc.red/s/{}.lrc", isrc);
    if let Ok(resp) = client
        .get(&lrc_url)
        .header("X-Client-ID", client_id)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(body) = resp.text().await {
                if !body.trim().is_empty() {
                    let parsed = parse_lrc(&body, "lrc.red");
                    if !parsed.lines.is_empty() {
                        return Some(LyricsPayload {
                            source: if parsed.word_synced {
                                "lrc.red (Word)".to_string()
                            } else {
                                "lrc.red".to_string()
                            },
                            ..parsed
                        });
                    }
                }
            }
        }
    }

    None
}

async fn try_fetch_lrc_red(
    client: &reqwest::Client,
    track_path: &str,
    title: &str,
    artist: &str,
    album: &str,
    duration_ms: u64,
) -> Option<LyricsPayload> {
    let isrc_from_tag = tokio::task::spawn_blocking({
        let p = track_path.to_string();
        move || extract_isrc_from_file(&p)
    })
    .await
    .ok()
    .flatten();

    if let Some(isrc) = isrc_from_tag {
        if let Some(payload) = fetch_lrc_red_by_isrc(client, &isrc).await {
            return Some(payload);
        }
    }

    let clean_artist = artist
        .take_if_valid_artist()
        .map(str::to_string)
        .unwrap_or_default();
    let mut queries = Vec::new();
    if !clean_artist.is_empty() {
        queries.push(format!("{} {}", clean_artist, title.trim()));
    }
    if !title.trim().is_empty() {
        queries.push(title.trim().to_string());
    }

    let client_id = concat!("Symphotific/", env!("CARGO_PKG_VERSION"));
    for q in queries {
        let Ok(resp) = client
            .get("https://lrc.red/search.json")
            .header("X-Client-ID", client_id)
            .query(&[("q", q.as_str())])
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(search_res) = resp.json::<LrcRedSearchResponse>().await else {
            continue;
        };
        if let Some(hit) = select_best_lrc_red_hit(&search_res.hits, title, &clean_artist, album, duration_ms) {
            if let Some(payload) = fetch_lrc_red_by_isrc(client, &hit.isrc).await {
                return Some(payload);
            }
        }
    }

    None
}

trait ValidArtistExt {
    fn take_if_valid_artist(&self) -> Option<&str>;
}

impl ValidArtistExt for str {
    fn take_if_valid_artist(&self) -> Option<&str> {
        let t = self.trim();
        if t.is_empty()
            || t.eq_ignore_ascii_case("Unknown Artist")
            || t.eq_ignore_ascii_case("Google Drive")
        {
            None
        } else {
            Some(t)
        }
    }
}

async fn try_fetch_betterlyrics(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    album: &str,
    duration_ms: u64,
) -> Option<LyricsPayload> {
    let duration_secs = (duration_ms as f64 / 1000.0).round() as u64;
    let resp = client
        .get("https://lyrics-api.boidu.dev/getLyrics")
        .query(&[
            ("s", title),
            ("a", artist),
            ("al", album),
            ("d", &duration_secs.to_string()),
        ])
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let body = resp.json::<BetterLyricsResponse>().await.ok()?;
    let ttml = body.ttml?;
    if ttml.trim().is_empty() {
        return None;
    }

    let parsed = parse_ttml(&ttml, "BetterLyrics (Word)");
    if parsed.lines.is_empty() {
        return None;
    }
    Some(LyricsPayload {
        source: if parsed.word_synced {
            "Apple Music / BetterLyrics".to_string()
        } else {
            "BetterLyrics".to_string()
        },
        ..parsed
    })
}

async fn try_fetch_kugou_krc(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    duration_ms: u64,
) -> Option<LyricsPayload> {
    let keyword = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{} - {}", artist, title)
    };

    let mut params = vec![
        ("ver", "1".to_string()),
        ("man", "yes".to_string()),
        ("client", "pc".to_string()),
        ("keyword", keyword),
    ];
    if duration_ms > 0 {
        params.push(("duration", duration_ms.to_string()));
    }

    let search_resp = client
        .get("https://lyrics.kugou.com/search")
        .query(&params)
        .send()
        .await
        .ok()?;
    if !search_resp.status().is_success() {
        return None;
    }
    let search_data = search_resp.json::<KugouSearchResponse>().await.ok()?;
    if search_data.candidates.is_empty() {
        return None;
    }

    let title_lower = title.to_lowercase();
    let artist_lower = artist.to_lowercase();

    let best = search_data.candidates.iter().min_by_key(|c| {
        let dur_diff = if duration_ms > 0 && c.duration > 0 {
            c.duration.abs_diff(duration_ms)
        } else {
            2000
        };
        let title_penalty = if c.song.to_lowercase().contains(&title_lower)
            || title_lower.contains(&c.song.to_lowercase())
        {
            0u64
        } else {
            15000
        };
        let artist_penalty = if !artist_lower.is_empty()
            && (c.singer.to_lowercase().contains(&artist_lower)
                || artist_lower.contains(&c.singer.to_lowercase()))
        {
            0u64
        } else {
            4000
        };
        dur_diff + title_penalty + artist_penalty
    })?;

    if duration_ms > 0 && best.duration > 0 && best.duration.abs_diff(duration_ms) > 15_000 {
        return None;
    }

    let dl_resp = client
        .get("https://lyrics.kugou.com/download")
        .query(&[
            ("ver", "1"),
            ("client", "pc"),
            ("id", &best.id),
            ("accesskey", &best.accesskey),
            ("fmt", "krc"),
            ("charset", "utf8"),
        ])
        .send()
        .await
        .ok()?;
    if !dl_resp.status().is_success() {
        return None;
    }
    let dl_data = dl_resp.json::<KugouDownloadResponse>().await.ok()?;
    let b64 = dl_data.content?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    let krc_text = decode_krc_bytes(&raw).ok()?;
    let parsed = parse_krc(&krc_text, "KuGou (Word)");
    if parsed.lines.is_empty() {
        return None;
    }
    Some(parsed)
}

async fn try_fetch_lrclib(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    album: &str,
    duration_ms: u64,
) -> Option<LyricsPayload> {
    let duration_secs = (duration_ms as f64 / 1000.0).round() as u64;
    let mut reply: Option<LrcLibResponse> = None;

    if let Ok(resp) = client
        .get("https://lrclib.net/api/get")
        .query(&[
            ("track_name", title),
            ("artist_name", artist),
            ("album_name", album),
            ("duration", &duration_secs.to_string()),
        ])
        .send()
        .await
    {
        if resp.status().is_success() {
            reply = resp.json::<LrcLibResponse>().await.ok();
        }
    }

    if reply.is_none() {
        if let Ok(resp) = client
            .get("https://lrclib.net/api/search")
            .query(&[("track_name", title), ("artist_name", artist)])
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(list) = resp.json::<Vec<LrcLibResponse>>().await {
                    reply = list
                        .iter()
                        .find(|r| r.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()))
                        .or_else(|| list.first())
                        .map(|r| LrcLibResponse {
                            instrumental: r.instrumental,
                            synced_lyrics: r.synced_lyrics.clone(),
                            plain_lyrics: r.plain_lyrics.clone(),
                        });
                }
            }
        }
    }

    let found = reply?;
    if found.instrumental {
        return Some(LyricsPayload {
            synced: false,
            word_synced: false,
            source: "LRCLIB (Instrumental)".to_string(),
            lines: vec![],
            raw_text: "♪ Instrumental track ♪".to_string(),
            offset_ms: 0,
        });
    }

    let content = found
        .synced_lyrics
        .filter(|s| !s.trim().is_empty())
        .or_else(|| found.plain_lyrics.filter(|s| !s.trim().is_empty()))?;

    Some(parse_lrc(&content, "LRCLIB"))
}

fn clean_metadata_title(title: &str) -> String {
    let mut out = title.trim().to_string();
    for suffix in [
        " (Remastered)",
        " - Remastered",
        " (Deluxe)",
        " (Explicit)",
        " [Explicit]",
    ] {
        if let Some(stripped) = out.strip_suffix(suffix) {
            out = stripped.trim().to_string();
        }
    }
    out
}

pub fn parse_auto(content: &str, source: &str) -> LyricsPayload {
    let trimmed = content.trim_start();
    if trimmed.starts_with("<tt") || trimmed.contains("<body") && trimmed.contains("<p ") {
        let p = parse_ttml(content, source);
        if !p.lines.is_empty() {
            return p;
        }
    }
    parse_lrc(content, source)
}

// ---------- KuGou KRC Decoder & Parser ----------

pub fn decode_krc_bytes(raw: &[u8]) -> Result<String, String> {
    if raw.len() < 5 || &raw[..4] != b"krc1" {
        return Err("Invalid KRC header".to_string());
    }
    const KRC_KEY: [u8; 16] = [
        64, 71, 97, 119, 94, 50, 116, 71, 81, 54, 49, 45, 206, 210, 110, 105,
    ];
    let xored: Vec<u8> = raw[4..]
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ KRC_KEY[i % 16])
        .collect();
    let mut decoder = ZlibDecoder::new(&xored[..]);
    let mut out = String::new();
    decoder
        .read_to_string(&mut out)
        .map_err(|e| format!("KRC inflate error: {}", e))?;
    Ok(out)
}

pub fn parse_krc(content: &str, source: &str) -> LyricsPayload {
    let mut lines: Vec<LyricLine> = Vec::new();
    let mut tag_offset_ms: i64 = 0;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if !line.starts_with('[') {
            continue;
        }
        let Some(close) = line.find(']') else {
            continue;
        };
        let header = &line[1..close];
        if let Some(off) = header.strip_prefix("offset:") {
            if let Ok(v) = off.trim().parse::<i64>() {
                tag_offset_ms = v;
            }
            continue;
        }
        let Some((start_s, dur_s)) = header.split_once(',') else {
            continue;
        };
        let (Ok(line_start), Ok(line_dur)) = (
            start_s.trim().parse::<u64>(),
            dur_s.trim().parse::<u64>(),
        ) else {
            continue;
        };

        let body = &line[close + 1..];
        let mut words: Vec<LyricWord> = Vec::new();
        let mut plain = String::new();
        let mut cursor = body;

        while let Some(open_ang) = cursor.find('<') {
            let after_open = &cursor[open_ang + 1..];
            let Some(close_ang) = after_open.find('>') else {
                break;
            };
            let meta = &after_open[..close_ang];
            let rest = &after_open[close_ang + 1..];
            let next_open = rest.find('<').unwrap_or(rest.len());
            let token_text = &rest[..next_open];

            let mut parts = meta.split(',');
            let offset_ms = parts
                .next()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let word_dur = parts
                .next()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(150);

            let abs_start = line_start + offset_ms;
            let abs_end = abs_start + word_dur.max(60);

            if !token_text.is_empty() {
                plain.push_str(token_text);
                words.push(LyricWord {
                    time_ms: abs_start,
                    end_ms: abs_end,
                    text: token_text.to_string(),
                });
            }

            cursor = &rest[next_open..];
        }

        let clean_plain = plain.trim().to_string();
        if clean_plain.is_empty() && words.is_empty() {
            continue;
        }

        lines.push(LyricLine {
            time_ms: line_start,
            end_ms: line_start + line_dur.max(200),
            text: clean_plain,
            words,
            is_background: false,
            agent: None,
            romanization: None,
            translation: None,
        });
    }

    lines.sort_by_key(|l| l.time_ms);
    let word_synced = lines.iter().any(|l| !l.words.is_empty());
    let synced = !lines.is_empty();
    let raw_text = lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    LyricsPayload {
        synced,
        word_synced,
        source: source.to_string(),
        lines,
        raw_text,
        offset_ms: tag_offset_ms,
    }
}

// ---------- Apple Music TTML Parser ----------

fn parse_ttml_time(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(ms_str) = s.strip_suffix("ms") {
        return ms_str.trim().parse::<f64>().ok().map(|v| v.round() as u64);
    }
    if let Some(sec_str) = s.strip_suffix('s') {
        return sec_str
            .trim()
            .parse::<f64>()
            .ok()
            .map(|v| (v * 1000.0).round() as u64);
    }
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        1 => parts[0]
            .parse::<f64>()
            .ok()
            .map(|v| (v * 1000.0).round() as u64),
        2 => {
            let m = parts[0].parse::<f64>().ok()?;
            let sec = parts[1].parse::<f64>().ok()?;
            Some(((m * 60.0 + sec) * 1000.0).round() as u64)
        }
        3 => {
            let h = parts[0].parse::<f64>().ok()?;
            let m = parts[1].parse::<f64>().ok()?;
            let sec = parts[2].parse::<f64>().ok()?;
            Some(((h * 3600.0 + m * 60.0 + sec) * 1000.0).round() as u64)
        }
        _ => None,
    }
}

fn extract_xml_attr(attrs: &str, names: &[&str]) -> Option<String> {
    for name in names {
        let needle_dq = format!("{}=\"", name);
        if let Some(idx) = attrs.find(&needle_dq) {
            let rest = &attrs[idx + needle_dq.len()..];
            if let Some(end) = rest.find('"') {
                return Some(rest[..end].to_string());
            }
        }
        let needle_sq = format!("{}='", name);
        if let Some(idx) = attrs.find(&needle_sq) {
            let rest = &attrs[idx + needle_sq.len()..];
            if let Some(end) = rest.find('\'') {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
}

fn strip_xml_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    unescape_xml(&out)
}

pub fn parse_ttml(content: &str, source: &str) -> LyricsPayload {
    let mut lines: Vec<LyricLine> = Vec::new();
    let mut rest = content;

    while let Some(p_start) = rest.find("<p") {
        let after_p = &rest[p_start + 2..];
        let next_char = after_p.chars().next().unwrap_or(' ');
        if !next_char.is_whitespace() && next_char != '>' {
            rest = after_p;
            continue;
        }
        let Some(tag_close) = after_p.find('>') else {
            break;
        };
        let attrs = &after_p[..tag_close];
        let after_open = &after_p[tag_close + 1..];

        let Some(p_end) = after_open.find("</p>") else {
            break;
        };
        let inner = &after_open[..p_end];
        rest = &after_open[p_end + 4..];

        let begin_ms = extract_xml_attr(attrs, &["begin"]).and_then(|s| parse_ttml_time(&s));
        let Some(line_start) = begin_ms else {
            continue;
        };
        let line_end = extract_xml_attr(attrs, &["end"])
            .and_then(|s| parse_ttml_time(&s))
            .unwrap_or(line_start + 3000);
        let agent = extract_xml_attr(attrs, &["ttm:agent", "agent"]);
        let is_bg = extract_xml_attr(attrs, &["ttm:role", "role"]).as_deref() == Some("x-bg");

        // Parse <span begin="..." end="...">syllable</span> tokens, preserving spaces between spans
        let mut words: Vec<LyricWord> = Vec::new();
        let mut cursor = inner;
        let mut pending_prefix = String::new();

        while let Some(span_pos) = cursor.find("<span") {
            let before = strip_xml_tags(&cursor[..span_pos]);
            if !before.is_empty() {
                if before.chars().all(|c| c.is_whitespace()) {
                    if let Some(last) = words.last_mut() {
                        last.text.push_str(&before);
                    } else {
                        pending_prefix.push_str(&before);
                    }
                } else if let Some(last) = words.last_mut() {
                    last.text.push_str(&before);
                } else {
                    pending_prefix.push_str(&before);
                }
            }

            let after_span = &cursor[span_pos + 5..];
            let Some(span_open_end) = after_span.find('>') else {
                break;
            };
            let span_attrs = &after_span[..span_open_end];
            let span_body_start = &after_span[span_open_end + 1..];

            let span_begin =
                extract_xml_attr(span_attrs, &["begin"]).and_then(|s| parse_ttml_time(&s));
            let span_end =
                extract_xml_attr(span_attrs, &["end"]).and_then(|s| parse_ttml_time(&s));

            if let Some(w_start) = span_begin {
                // Leaf timed span: grab up to its closing </span>
                if let Some(close_span) = span_body_start.find("</span>") {
                    let word_raw = strip_xml_tags(&span_body_start[..close_span]);
                    let mut text = String::new();
                    if !pending_prefix.is_empty() {
                        text.push_str(&pending_prefix);
                        pending_prefix.clear();
                    }
                    text.push_str(&word_raw);
                    if !text.is_empty() {
                        words.push(LyricWord {
                            time_ms: w_start,
                            end_ms: span_end.unwrap_or(w_start + 350).max(w_start + 40),
                            text,
                        });
                    }
                    cursor = &span_body_start[close_span + 7..];
                    continue;
                }
            }

            // Wrapper span (e.g. <span ttm:role="x-bg">): descend into children
            cursor = span_body_start;
        }

        let trailing = strip_xml_tags(cursor);
        if !trailing.is_empty() {
            if let Some(last) = words.last_mut() {
                last.text.push_str(&trailing);
            }
        }

        let clean_text = if !words.is_empty() {
            words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<String>()
                .trim()
                .to_string()
        } else {
            strip_xml_tags(inner).trim().to_string()
        };

        if clean_text.is_empty() && words.is_empty() {
            continue;
        }

        lines.push(LyricLine {
            time_ms: line_start,
            end_ms: line_end.max(line_start + 200),
            text: clean_text,
            words,
            is_background: is_bg,
            agent,
            romanization: None,
            translation: None,
        });
    }

    lines.sort_by_key(|l| l.time_ms);
    let word_synced = lines.iter().any(|l| !l.words.is_empty());
    let synced = !lines.is_empty();
    let raw_text = lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    LyricsPayload {
        synced,
        word_synced,
        source: source.to_string(),
        lines,
        raw_text,
        offset_ms: 0,
    }
}

// ---------- Standard & Enhanced LRC Parser + Serializer ----------

fn parse_timestamp(tag: &str) -> Option<u64> {
    let trimmed = tag.trim();
    let colon = trimmed.find(':')?;
    let mins: u64 = trimmed[..colon].trim().parse().ok()?;
    let sec_part = trimmed[colon + 1..].trim();
    let secs: f64 = sec_part.replace(',', ".").parse().ok()?;
    Some(((mins as f64 * 60.0 + secs) * 1000.0).round() as u64)
}

fn parse_word_tokens(text: &str) -> (String, Vec<LyricWord>) {
    let mut words = Vec::new();
    let mut plain = String::new();
    let mut rest = text;

    while let Some(start) = rest.find('<') {
        let before = &rest[..start];
        if !before.is_empty() {
            plain.push_str(before);
        }
        let after_start = &rest[start + 1..];
        if let Some(end) = after_start.find('>') {
            let ts_str = &after_start[..end];
            if let Some(ms) = parse_timestamp(ts_str) {
                let remaining = &after_start[end + 1..];
                let next_tag = remaining.find('<').unwrap_or(remaining.len());
                let word_text = &remaining[..next_tag];
                words.push(LyricWord {
                    time_ms: ms,
                    end_ms: ms + 400,
                    text: word_text.to_string(),
                });
                plain.push_str(word_text);
                rest = &remaining[next_tag..];
                continue;
            }
        }
        plain.push('<');
        rest = after_start;
    }
    plain.push_str(rest);

    if words.is_empty() {
        (text.trim().to_string(), vec![])
    } else {
        for i in 0..words.len() {
            if i + 1 < words.len() {
                let next_start = words[i + 1].time_ms;
                words[i].end_ms = next_start.max(words[i].time_ms + 80);
            }
        }
        (plain.trim().to_string(), words)
    }
}

pub fn parse_lrc(content: &str, source: &str) -> LyricsPayload {
    let mut lines: Vec<LyricLine> = Vec::new();
    let mut plain_lines: Vec<String> = Vec::new();
    let mut tag_offset_ms: i64 = 0;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        let mut timestamps: Vec<u64> = Vec::new();
        let mut cursor = line;

        while cursor.starts_with('[') {
            if let Some(close) = cursor.find(']') {
                let inner = &cursor[1..close];
                if let Some(ms) = parse_timestamp(inner) {
                    timestamps.push(ms);
                    cursor = cursor[close + 1..].trim_start();
                    continue;
                } else {
                    if let Some(off) = inner.strip_prefix("offset:") {
                        if let Ok(parsed_off) = off.trim().parse::<i64>() {
                            tag_offset_ms = parsed_off;
                        }
                    }
                    cursor = "";
                    break;
                }
            } else {
                break;
            }
        }

        if !timestamps.is_empty() {
            let (clean_text, words) = parse_word_tokens(cursor);
            for ts in timestamps {
                let line_end = words
                    .last()
                    .map(|w| w.end_ms.max(ts + 500))
                    .unwrap_or(ts + 3000);
                lines.push(LyricLine {
                    time_ms: ts,
                    end_ms: line_end,
                    text: clean_text.clone(),
                    words: words.clone(),
                    is_background: false,
                    agent: None,
                    romanization: None,
                    translation: None,
                });
            }
        } else if !cursor.is_empty() && !line.starts_with('[') {
            plain_lines.push(line.to_string());
        }
    }

    lines.sort_by_key(|l| l.time_ms);

    for i in 0..lines.len() {
        let next_start = lines.get(i + 1).map(|n| n.time_ms);
        if let Some(ns) = next_start {
            if lines[i].words.is_empty() {
                lines[i].end_ms = ns.max(lines[i].time_ms + 300);
            } else {
                let updated_end = if let Some(last_w) = lines[i].words.last_mut() {
                    last_w.end_ms = ns.min(last_w.time_ms + 1200).max(last_w.time_ms + 150);
                    Some(last_w.end_ms)
                } else {
                    None
                };
                if let Some(end_ms) = updated_end {
                    lines[i].end_ms = lines[i].end_ms.max(end_ms);
                }
            }
        }
    }

    let word_synced = lines.iter().any(|l| !l.words.is_empty());
    let synced = !lines.is_empty();
    let raw_text = if synced {
        lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        plain_lines.join("\n")
    };

    LyricsPayload {
        synced,
        word_synced,
        source: source.to_string(),
        lines,
        raw_text,
        offset_ms: tag_offset_ms,
    }
}

fn format_lrc_ts(ms: u64) -> String {
    let mins = ms / 60000;
    let secs = (ms % 60000) / 1000;
    let centis = (ms % 1000) / 10;
    format!("{:02}:{:02}.{:02}", mins, secs, centis)
}

pub fn serialize_enhanced_lrc(payload: &LyricsPayload) -> String {
    let mut out = String::new();
    for line in &payload.lines {
        out.push('[');
        out.push_str(&format_lrc_ts(line.time_ms));
        out.push(']');
        if !line.words.is_empty() {
            for w in &line.words {
                out.push('<');
                out.push_str(&format_lrc_ts(w.time_ms));
                out.push('>');
                out.push_str(&w.text);
            }
        } else {
            out.push_str(&line.text);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_enhanced_lrc() {
        let sample = "\
[ti:18]
[ar:One Direction]
[offset:250]
[00:14.61]I got a heart, and I got a soul
[00:22.78][01:02.50]Repeated chorus
[00:30.00]<00:30.00>We <00:30.40>made <00:30.80>a start
";
        let res = parse_lrc(sample, "test");
        assert!(res.synced);
        assert!(res.word_synced);
        assert_eq!(res.offset_ms, 250);
        assert_eq!(res.lines.len(), 4);
        assert_eq!(res.lines[0].time_ms, 14610);
        assert_eq!(res.lines[2].words.len(), 3);
        assert_eq!(res.lines[2].words[0].end_ms, 30400);
        assert_eq!(res.lines[3].time_ms, 62500);
    }

    #[test]
    fn parses_apple_music_word_ttml() {
        let ttml = r#"<tt xmlns="http://www.w3.org/ns/ttml" itunes:timing="Word">
  <body>
    <div>
      <p begin="7.373" end="11.246" ttm:agent="v1"><span begin="7.373" end="7.559">i</span> <span begin="7.559" end="8.147">didn't</span> <span begin="9.215" end="9.686">un</span><span begin="9.686" end="10.118">der</span><span begin="10.118" end="10.721">stand</span></p>
    </div>
  </body>
</tt>"#;
        let res = parse_ttml(ttml, "TTML");
        assert!(res.synced);
        assert!(res.word_synced);
        assert_eq!(res.lines.len(), 1);
        assert_eq!(res.lines[0].text, "i didn't understand");
        assert_eq!(res.lines[0].words.len(), 5);
        assert_eq!(res.lines[0].words[0].text, "i ");
        assert_eq!(res.lines[0].words[0].time_ms, 7373);
        assert_eq!(res.lines[0].words[0].end_ms, 7559);
        assert_eq!(res.lines[0].words[2].text, "un");
        assert_eq!(res.lines[0].words[3].text, "der");
        assert_eq!(res.lines[0].words[4].text, "stand");
    }

    #[test]
    fn parses_kugou_krc_word_timings() {
        let krc = "[id:$00000000]\n[ti:Test]\n[783,3003]<0,207,0>思<208,336,0>い<544,200,0>出\n";
        let res = parse_krc(krc, "KuGou (Word)");
        assert!(res.synced);
        assert!(res.word_synced);
        assert_eq!(res.lines.len(), 1);
        assert_eq!(res.lines[0].time_ms, 783);
        assert_eq!(res.lines[0].end_ms, 3786);
        assert_eq!(res.lines[0].text, "思い出");
        assert_eq!(res.lines[0].words.len(), 3);
        assert_eq!(res.lines[0].words[1].time_ms, 991);
        assert_eq!(res.lines[0].words[1].end_ms, 1327);
    }

    #[test]
    fn scores_lrc_red_hits_and_parses_lrc_red_ttml() {
        let json = r#"{
            "hits": [
                {
                    "isrc": "AUUM71800963",
                    "title": "Be Alright",
                    "artist": "Dean Lewis",
                    "album": "Be Alright (Acoustic) - Single",
                    "duration": 196.373,
                    "byModel": true
                },
                {
                    "isrc": "AUUM71800255",
                    "title": "Be Alright",
                    "artist": "Dean Lewis",
                    "album": "A Place We Knew",
                    "duration": 196.373
                },
                {
                    "isrc": "AUUM71800964",
                    "title": "Be Alright (Acoustic)",
                    "artist": "Dean Lewis",
                    "album": "Be Alright (Acoustic) - Single",
                    "duration": 197.972
                }
            ]
        }"#;
        let parsed: LrcRedSearchResponse = serde_json::from_str(json).unwrap();
        let best = select_best_lrc_red_hit(
            &parsed.hits,
            "Be Alright",
            "Dean Lewis",
            "A Place We Knew",
            196_370,
        )
        .unwrap();
        assert_eq!(best.isrc, "AUUM71800255");

        let ttml = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:lrc="http://lrc.red/lyric-ttml-internal" lrc:timing="Word"><body dur="3:58.640"><div begin="19.764" end="59.300"><p begin="19.764" end="21.900" lrc:key="L1"><span begin="19.764" end="20.105">When</span> <span begin="20.105" end="20.326">you were</span> <span begin="20.326" end="20.607">here</span></p></div></body></tt>"#;
        let payload = parse_ttml(ttml, "lrc.red");
        assert!(payload.synced);
        assert!(payload.word_synced);
        assert_eq!(payload.lines.len(), 1);
        assert_eq!(payload.lines[0].time_ms, 19_764);
        assert_eq!(payload.lines[0].text, "When you were here");
        assert_eq!(payload.lines[0].words.len(), 3);
        assert_eq!(payload.lines[0].words[0].text, "When ");
    }
}
