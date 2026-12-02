use crate::library;
use crate::models::{LastFmAuthToken, LastFmStatus};
use serde_json::Value;
use std::collections::BTreeMap;
use std::process::Command;
use std::time::Duration;

const LASTFM_ENDPOINT: &str = "https://ws.audioscrobbler.com/2.0/";

// ---------- RFC 1321 MD5 (Pure Rust) ----------

pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee,
        0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be,
        0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa,
        0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
        0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05,
        0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039,
        0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
        0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    let mut msg = data.to_vec();
    let orig_bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&orig_bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            *word = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }

        let mut a = a0;
        let mut b = b0;
        let mut c = c0;
        let mut d = d0;

        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }

        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for val in [a0, b0, c0, d0] {
        for byte in val.to_le_bytes() {
            out.push_str(&format!("{:02x}", byte));
        }
    }
    out
}

pub fn sign_params(params: &BTreeMap<String, String>, api_secret: &str) -> String {
    let mut sig_input = String::new();
    for (k, v) in params {
        if k == "format" || k == "callback" {
            continue;
        }
        sig_input.push_str(k);
        sig_input.push_str(v);
    }
    sig_input.push_str(api_secret.trim());
    md5_hex(sig_input.as_bytes())
}

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("ArchiveTuneLinux/0.2.0 (https://github.com/rukamori/ArchiveTune)")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())
}

#[derive(Debug)]
struct LastFmApiError {
    code: Option<i64>,
    message: String,
}

impl LastFmApiError {
    fn is_invalid_session(&self) -> bool {
        self.code == Some(9) || self.code == Some(4)
    }
}

async fn call_get(
    params: BTreeMap<String, String>,
    api_secret: &str,
) -> Result<Value, LastFmApiError> {
    let mut signed = params;
    let sig = sign_params(&signed, api_secret);
    signed.insert("api_sig".to_string(), sig);
    signed.insert("format".to_string(), "json".to_string());

    let client = build_client().map_err(|m| LastFmApiError {
        code: None,
        message: m,
    })?;
    let resp = client
        .get(LASTFM_ENDPOINT)
        .query(&signed)
        .send()
        .await
        .map_err(|e| LastFmApiError {
            code: None,
            message: format!("Network error: {}", e),
        })?;

    parse_lastfm_response(resp).await
}

fn encode_form_urlencoded(params: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (idx, (k, v)) in params.iter().enumerate() {
        if idx > 0 {
            out.push('&');
        }
        push_pct_encoded(&mut out, k);
        out.push('=');
        push_pct_encoded(&mut out, v);
    }
    out
}

fn push_pct_encoded(out: &mut String, input: &str) {
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
}

async fn call_post(
    params: BTreeMap<String, String>,
    api_secret: &str,
) -> Result<Value, LastFmApiError> {
    let mut signed = params;
    let sig = sign_params(&signed, api_secret);
    signed.insert("api_sig".to_string(), sig);
    signed.insert("format".to_string(), "json".to_string());

    let client = build_client().map_err(|m| LastFmApiError {
        code: None,
        message: m,
    })?;
    let body = encode_form_urlencoded(&signed);
    let resp = client
        .post(LASTFM_ENDPOINT)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| LastFmApiError {
            code: None,
            message: format!("Network error: {}", e),
        })?;

    parse_lastfm_response(resp).await
}

async fn parse_lastfm_response(resp: reqwest::Response) -> Result<Value, LastFmApiError> {
    let status = resp.status();
    let json: Value = resp.json().await.map_err(|e| LastFmApiError {
        code: None,
        message: format!("Invalid Last.fm response ({}): {}", status, e),
    })?;

    if let Some(code) = json.get("error").and_then(|c| c.as_i64()) {
        let msg = json
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("Unknown Last.fm error")
            .to_string();
        return Err(LastFmApiError {
            code: Some(code),
            message: format!("Last.fm error {}: {}", code, msg),
        });
    }

    if !status.is_success() {
        return Err(LastFmApiError {
            code: None,
            message: format!("Last.fm HTTP {}", status),
        });
    }

    Ok(json)
}

pub fn get_status() -> LastFmStatus {
    let settings = library::load_app_settings();
    let connected = settings
        .lastfm
        .session_key
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
        && !settings.lastfm.api_key.trim().is_empty()
        && !settings.lastfm.api_secret.trim().is_empty();

    LastFmStatus {
        connected,
        username: settings.lastfm.username,
        pending_scrobbles: library::count_pending_scrobbles(),
    }
}

pub async fn start_browser_auth(
    api_key: &str,
    api_secret: &str,
) -> Result<LastFmAuthToken, String> {
    let key = api_key.trim().to_string();
    let secret = api_secret.trim().to_string();
    if key.is_empty() || secret.is_empty() {
        return Err("Last.fm API Key and API Secret are required".to_string());
    }

    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "auth.getToken".to_string());
    params.insert("api_key".to_string(), key.clone());

    let res = call_get(params, &secret).await.map_err(|e| e.message)?;
    let token = res
        .get("token")
        .and_then(|t| t.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Last.fm did not return an auth token".to_string())?
        .to_string();

    let mut settings = library::load_app_settings();
    settings.lastfm.api_key = key.clone();
    settings.lastfm.api_secret = secret;
    let _ = library::save_app_settings(&settings);

    let auth_url = format!(
        "https://www.last.fm/api/auth/?api_key={}&token={}",
        key, token
    );
    let _ = Command::new("xdg-open").arg(&auth_url).spawn();

    Ok(LastFmAuthToken { token, auth_url })
}

pub async fn complete_browser_auth(
    api_key: &str,
    api_secret: &str,
    token: &str,
) -> Result<LastFmStatus, String> {
    let key = api_key.trim().to_string();
    let secret = api_secret.trim().to_string();
    let tok = token.trim().to_string();
    if key.is_empty() || secret.is_empty() || tok.is_empty() {
        return Err("API Key, API Secret, and auth token are required".to_string());
    }

    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "auth.getSession".to_string());
    params.insert("api_key".to_string(), key.clone());
    params.insert("token".to_string(), tok);

    let res = call_get(params, &secret).await.map_err(|e| e.message)?;
    persist_session_response(&key, &secret, &res)
}

pub async fn login_mobile_session(
    api_key: &str,
    api_secret: &str,
    username: &str,
    password: &str,
) -> Result<LastFmStatus, String> {
    let key = api_key.trim().to_string();
    let secret = api_secret.trim().to_string();
    let user = username.trim().to_string();
    if key.is_empty() || secret.is_empty() || user.is_empty() || password.is_empty() {
        return Err("API Key, API Secret, Username, and Password are all required".to_string());
    }

    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "auth.getMobileSession".to_string());
    params.insert("api_key".to_string(), key.clone());
    params.insert("username".to_string(), user);
    params.insert("password".to_string(), password.to_string());

    let res = call_post(params, &secret).await.map_err(|e| e.message)?;
    persist_session_response(&key, &secret, &res)
}

fn persist_session_response(
    api_key: &str,
    api_secret: &str,
    res: &Value,
) -> Result<LastFmStatus, String> {
    let session = res
        .get("session")
        .ok_or_else(|| "Last.fm response missing session object".to_string())?;
    let sk = session
        .get("key")
        .and_then(|k| k.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Last.fm response missing session key".to_string())?
        .to_string();
    let name = session
        .get("name")
        .and_then(|n| n.as_str())
        .map(|s| s.to_string());

    let mut settings = library::load_app_settings();
    settings.lastfm.enabled = true;
    settings.lastfm.api_key = api_key.to_string();
    settings.lastfm.api_secret = api_secret.to_string();
    settings.lastfm.session_key = Some(sk);
    settings.lastfm.username = name;
    library::save_app_settings(&settings)?;

    Ok(get_status())
}

pub fn disconnect() -> Result<LastFmStatus, String> {
    let mut settings = library::load_app_settings();
    settings.lastfm.session_key = None;
    settings.lastfm.username = None;
    library::save_app_settings(&settings)?;
    Ok(get_status())
}

fn active_credentials(settings: &crate::models::AppSettings) -> Option<(String, String, String)> {
    if !settings.lastfm.enabled {
        return None;
    }
    let key = settings.lastfm.api_key.trim();
    let secret = settings.lastfm.api_secret.trim();
    let sk = settings.lastfm.session_key.as_deref()?.trim();
    if key.is_empty() || secret.is_empty() || sk.is_empty() {
        return None;
    }
    Some((key.to_string(), secret.to_string(), sk.to_string()))
}

pub async fn update_now_playing(
    artist: &str,
    track: &str,
    album: &str,
    album_artist: &str,
    duration_secs: u64,
) -> Result<(), String> {
    let settings = library::load_app_settings();
    if !settings.lastfm.send_now_playing {
        return Ok(());
    }
    let Some((key, secret, sk)) = active_credentials(&settings) else {
        return Ok(());
    };
    if artist.trim().is_empty() || track.trim().is_empty() {
        return Ok(());
    }

    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "track.updateNowPlaying".to_string());
    params.insert("api_key".to_string(), key);
    params.insert("sk".to_string(), sk);
    params.insert("artist".to_string(), artist.trim().to_string());
    params.insert("track".to_string(), track.trim().to_string());
    if !album.trim().is_empty() && album.trim() != "Unknown Album" {
        params.insert("album".to_string(), album.trim().to_string());
    }
    if !album_artist.trim().is_empty() && album_artist.trim() != "Unknown Artist" {
        params.insert("albumArtist".to_string(), album_artist.trim().to_string());
    }
    if duration_secs > 0 {
        params.insert("duration".to_string(), duration_secs.to_string());
    }

    call_post(params, &secret).await.map_err(|e| e.message)?;
    Ok(())
}

pub async fn scrobble_track(
    artist: &str,
    track: &str,
    album: &str,
    album_artist: &str,
    duration_secs: u64,
    timestamp: i64,
) -> Result<bool, String> {
    let settings = library::load_app_settings();
    let Some((key, secret, sk)) = active_credentials(&settings) else {
        return Ok(false);
    };
    if artist.trim().is_empty() || track.trim().is_empty() {
        return Ok(false);
    }

    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "track.scrobble".to_string());
    params.insert("api_key".to_string(), key);
    params.insert("sk".to_string(), sk);
    params.insert("artist[0]".to_string(), artist.trim().to_string());
    params.insert("track[0]".to_string(), track.trim().to_string());
    params.insert("timestamp[0]".to_string(), timestamp.to_string());
    if !album.trim().is_empty() && album.trim() != "Unknown Album" {
        params.insert("album[0]".to_string(), album.trim().to_string());
    }
    if !album_artist.trim().is_empty() && album_artist.trim() != "Unknown Artist" {
        params.insert(
            "albumArtist[0]".to_string(),
            album_artist.trim().to_string(),
        );
    }
    if duration_secs > 0 {
        params.insert("duration[0]".to_string(), duration_secs.to_string());
    }

    match call_post(params, &secret).await {
        Ok(_) => {
            let _ = flush_pending_scrobbles().await;
            Ok(true)
        }
        Err(e) => {
            if !e.is_invalid_session() {
                let _ = library::enqueue_pending_scrobble(
                    artist.trim(),
                    track.trim(),
                    album.trim(),
                    album_artist.trim(),
                    duration_secs,
                    timestamp,
                );
            }
            Err(e.message)
        }
    }
}

pub async fn flush_pending_scrobbles() -> Result<u32, String> {
    let settings = library::load_app_settings();
    let Some((key, secret, sk)) = active_credentials(&settings) else {
        return Ok(0);
    };

    let batch = library::get_pending_scrobbles(50)?;
    if batch.is_empty() {
        return Ok(0);
    }

    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "track.scrobble".to_string());
    params.insert("api_key".to_string(), key);
    params.insert("sk".to_string(), sk);

    let mut ids = Vec::with_capacity(batch.len());
    for (i, item) in batch.iter().enumerate() {
        ids.push(item.id);
        params.insert(format!("artist[{}]", i), item.artist.clone());
        params.insert(format!("track[{}]", i), item.track.clone());
        params.insert(format!("timestamp[{}]", i), item.timestamp.to_string());
        if !item.album.is_empty() && item.album != "Unknown Album" {
            params.insert(format!("album[{}]", i), item.album.clone());
        }
        if !item.album_artist.is_empty() && item.album_artist != "Unknown Artist" {
            params.insert(format!("albumArtist[{}]", i), item.album_artist.clone());
        }
        if item.duration_secs > 0 {
            params.insert(format!("duration[{}]", i), item.duration_secs.to_string());
        }
    }

    call_post(params, &secret).await.map_err(|e| e.message)?;
    library::delete_pending_scrobbles(&ids)?;
    Ok(ids.len() as u32)
}

pub async fn set_track_love(artist: &str, track: &str, loved: bool) -> Result<(), String> {
    let settings = library::load_app_settings();
    if !settings.lastfm.sync_love {
        return Ok(());
    }
    let Some((key, secret, sk)) = active_credentials(&settings) else {
        return Ok(());
    };
    if artist.trim().is_empty() || track.trim().is_empty() {
        return Ok(());
    }

    let mut params = BTreeMap::new();
    params.insert(
        "method".to_string(),
        if loved {
            "track.love".to_string()
        } else {
            "track.unlove".to_string()
        },
    );
    params.insert("api_key".to_string(), key);
    params.insert("sk".to_string(), sk);
    params.insert("artist".to_string(), artist.trim().to_string());
    params.insert("track".to_string(), track.trim().to_string());

    call_post(params, &secret).await.map_err(|e| e.message)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_rfc1321_md5_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }

    #[test]
    fn signs_lastfm_params_sorted_excluding_format() {
        let mut params = BTreeMap::new();
        params.insert("track".to_string(), "怪獣の花唄".to_string());
        params.insert("artist".to_string(), "Vaundy".to_string());
        params.insert("method".to_string(), "track.updateNowPlaying".to_string());
        params.insert("api_key".to_string(), "mykey123".to_string());
        params.insert("format".to_string(), "json".to_string());

        let sig = sign_params(&params, "secret456");
        let expected_raw = "api_keymykey123artistVaundymethodtrack.updateNowPlayingtrack怪獣の花唄secret456";
        assert_eq!(sig, md5_hex(expected_raw.as_bytes()));
        assert_eq!(sig.len(), 32);
    }
}
