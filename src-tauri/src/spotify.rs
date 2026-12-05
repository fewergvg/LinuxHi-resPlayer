use crate::library;
use crate::models::SpotifyTrackVisual;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SPOTIFY_TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const SPOTIFY_API_BASE: &str = "https://api.spotify.com/v1";

#[derive(Clone)]
struct CachedToken {
    client_id: String,
    token: String,
    expires_at: i64,
}

static TOKEN_CACHE: Lazy<Mutex<Option<CachedToken>>> = Lazy::new(|| Mutex::new(None));
static VISUAL_CACHE: Lazy<Mutex<HashMap<String, SpotifyTrackVisual>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn spotify_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Symphotific/0.4.1 (https://github.com/fewergvg/Symphotific)")
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

pub async fn get_access_token(client_id: &str, client_secret: &str) -> Result<String, String> {
    let cid = client_id.trim();
    let csec = client_secret.trim();
    if cid.is_empty() || csec.is_empty() {
        return Err("Spotify Client ID and Client Secret are required".to_string());
    }

    let now = now_secs();
    {
        let guard = TOKEN_CACHE.lock();
        if let Some(cached) = guard.as_ref() {
            if cached.client_id == cid && cached.expires_at > now + 30 {
                return Ok(cached.token.clone());
            }
        }
    }

    let basic = STANDARD.encode(format!("{}:{}", cid, csec));
    let client = spotify_http_client()?;
    let resp = client
        .post(SPOTIFY_TOKEN_URL)
        .header("Authorization", format!("Basic {}", basic))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("grant_type=client_credentials")
        .send()
        .await
        .map_err(|e| format!("Spotify auth request failed: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("Spotify auth rejected (HTTP {}): {}", status, text));
    }

    let json: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid Spotify token JSON: {}", e))?;
    let token = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Spotify response missing access_token".to_string())?
        .to_string();
    let expires_in = json
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);

    *TOKEN_CACHE.lock() = Some(CachedToken {
        client_id: cid.to_string(),
        token: token.clone(),
        expires_at: now + expires_in,
    });
    Ok(token)
}

pub async fn test_spotify_credentials(client_id: &str, client_secret: &str) -> Result<String, String> {
    let token = get_access_token(client_id, client_secret).await?;
    let client = spotify_http_client()?;
    let resp = client
        .get(format!("{}/search", SPOTIFY_API_BASE))
        .bearer_auth(&token)
        .query(&[("q", "track:Nujabes"), ("type", "track"), ("limit", "1")])
        .send()
        .await
        .map_err(|e| format!("Spotify search test failed: {}", e))?;
    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Spotify API test failed (HTTP {}): {}", code, body));
    }
    Ok("Connected to Spotify Web API (Catalog + Artist Visuals ready)".to_string())
}

#[derive(Debug, Clone)]
pub(crate) struct ParsedSpotifyTrack {
    pub id: String,
    pub name: String,
    pub artist_name: String,
    pub artist_id: Option<String>,
    pub spotify_url: Option<String>,
    pub album_art_url: Option<String>,
    pub popularity: Option<u32>,
}

pub(crate) fn parse_spotify_search_json(json: &Value) -> Option<ParsedSpotifyTrack> {
    let items = json.get("tracks")?.get("items")?.as_array()?;
    let first = items.first()?;
    let id = first.get("id")?.as_str()?.to_string();
    let name = first
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let artists = first.get("artists").and_then(|v| v.as_array());
    let first_artist = artists.and_then(|a| a.first());
    let artist_name = first_artist
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let artist_id = first_artist
        .and_then(|a| a.get("id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let spotify_url = first
        .get("external_urls")
        .and_then(|u| u.get("spotify"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let album_art_url = first
        .get("album")
        .and_then(|a| a.get("images"))
        .and_then(|imgs| imgs.as_array())
        .and_then(|arr| arr.first())
        .and_then(|img| img.get("url"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let popularity = first
        .get("popularity")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32);

    Some(ParsedSpotifyTrack {
        id,
        name,
        artist_name,
        artist_id,
        spotify_url,
        album_art_url,
        popularity,
    })
}

pub(crate) fn parse_spotify_artist_json(json: &Value) -> (Option<String>, Vec<String>) {
    let image_url = json
        .get("images")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|img| img.get("url"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let genres = json
        .get("genres")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|g| g.as_str().map(|s| s.to_string()))
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    (image_url, genres)
}

async fn search_track(
    client: &reqwest::Client,
    token: &str,
    query: &str,
) -> Option<ParsedSpotifyTrack> {
    let resp = client
        .get(format!("{}/search", SPOTIFY_API_BASE))
        .bearer_auth(token)
        .query(&[("q", query), ("type", "track"), ("limit", "3")])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    parse_spotify_search_json(&val)
}

pub async fn fetch_track_visual(
    track_path: &str,
    title: &str,
    artist: &str,
    _album: &str,
    client_id: &str,
    client_secret: &str,
) -> Result<SpotifyTrackVisual, String> {
    let custom = library::get_track_canvas(track_path).ok().flatten();
    let cache_key = format!(
        "{}|{}|{}",
        client_id.trim(),
        artist.trim().to_lowercase(),
        title.trim().to_lowercase()
    );

    if let Some(cached) = VISUAL_CACHE.lock().get(&cache_key).cloned() {
        let mut merged = cached;
        if let Some((path, kind)) = custom {
            merged.custom_canvas_path = Some(path);
            merged.custom_canvas_type = Some(kind);
        } else {
            merged.custom_canvas_path = None;
            merged.custom_canvas_type = None;
        }
        return Ok(merged);
    }

    let mut visual = SpotifyTrackVisual::default();
    if let Some((path, kind)) = custom.clone() {
        visual.custom_canvas_path = Some(path);
        visual.custom_canvas_type = Some(kind);
    }

    let cid = client_id.trim();
    let csec = client_secret.trim();
    if cid.is_empty() || csec.is_empty() || title.trim().is_empty() {
        return Ok(visual);
    }

    let token = get_access_token(cid, csec).await?;
    let client = spotify_http_client()?;

    let clean_title = title.trim();
    let clean_artist = artist.trim();
    let strict_query = if !clean_artist.is_empty() && clean_artist != "Unknown Artist" {
        format!("track:\"{}\" artist:\"{}\"", clean_title, clean_artist)
    } else {
        clean_title.to_string()
    };

    let matched = match search_track(&client, &token, &strict_query).await {
        Some(t) => Some(t),
        None => {
            let fallback_query = if !clean_artist.is_empty() && clean_artist != "Unknown Artist" {
                format!("{} {}", clean_title, clean_artist)
            } else {
                clean_title.to_string()
            };
            search_track(&client, &token, &fallback_query).await
        }
    };

    if let Some(m) = matched {
        visual.matched = true;
        visual.spotify_track_id = Some(m.id.clone());
        visual.spotify_url = m.spotify_url;
        visual.track_name = Some(m.name);
        visual.artist_name = Some(m.artist_name);
        visual.album_art_url = m.album_art_url;
        visual.popularity = m.popularity;

        if let Some(aid) = m.artist_id {
            if let Ok(resp) = client
                .get(format!("{}/artists/{}", SPOTIFY_API_BASE, aid))
                .bearer_auth(&token)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        let (img, genres) = parse_spotify_artist_json(&val);
                        visual.artist_image_url = img;
                        visual.genres = genres;
                    }
                }
            }
        }

        // Best-effort audio features (newer Spotify developer apps may return 403)
        if let Ok(resp) = client
            .get(format!("{}/audio-features/{}", SPOTIFY_API_BASE, m.id))
            .bearer_auth(&token)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    visual.tempo = val.get("tempo").and_then(|v| v.as_f64());
                    visual.energy = val.get("energy").and_then(|v| v.as_f64());
                    visual.valence = val.get("valence").and_then(|v| v.as_f64());
                }
            }
        }

        let mut store_copy = visual.clone();
        store_copy.custom_canvas_path = None;
        store_copy.custom_canvas_type = None;
        VISUAL_CACHE.lock().insert(cache_key, store_copy);
    }

    Ok(visual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spotify_search_and_artist_visual_json() {
        let search_json: Value = serde_json::json!({
            "tracks": {
                "items": [{
                    "id": "6habFhsOp2NvshLv26DqMb",
                    "name": "Aruarian Dance",
                    "popularity": 74,
                    "external_urls": { "spotify": "https://open.spotify.com/track/6habFhsOp2NvshLv26DqMb" },
                    "artists": [{ "id": "3Rq3Ywv9n9v", "name": "Nujabes" }],
                    "album": {
                        "images": [
                            { "url": "https://i.scdn.co/image/album640", "width": 640, "height": 640 }
                        ]
                    }
                }]
            }
        });
        let artist_json: Value = serde_json::json!({
            "images": [{ "url": "https://i.scdn.co/image/artist640", "width": 640, "height": 640 }],
            "genres": ["japanese chillhop", "instrumental hip hop"]
        });

        let parsed = parse_spotify_search_json(&search_json).unwrap();
        assert_eq!(parsed.id, "6habFhsOp2NvshLv26DqMb");
        assert_eq!(parsed.artist_name, "Nujabes");
        assert_eq!(parsed.album_art_url.as_deref(), Some("https://i.scdn.co/image/album640"));
        assert_eq!(parsed.popularity, Some(74));

        let (img, genres) = parse_spotify_artist_json(&artist_json);
        assert_eq!(img.as_deref(), Some("https://i.scdn.co/image/artist640"));
        assert_eq!(genres, vec!["japanese chillhop", "instrumental hip hop"]);
    }
}
