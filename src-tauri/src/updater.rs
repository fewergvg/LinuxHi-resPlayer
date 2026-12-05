use crate::models::{UpdateDownloadProgress, UpdateInfo};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::process::Command;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/fewergvg/Symphotific/releases/latest";
const TAGS_URL: &str = "https://api.github.com/repos/fewergvg/Symphotific/tags?per_page=5";
const RELEASES_HTML_URL: &str = "https://github.com/fewergvg/Symphotific/releases";

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let cleaned = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("0");
    let mut parts = cleaned.split('.');
    let major = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

pub fn parse_github_release_json(raw: &str, current_ver: &str) -> Result<UpdateInfo, String> {
    let v: Value = serde_json::from_str(raw)
        .map_err(|e| format!("Invalid GitHub release JSON: {}", e))?;
    let tag_name = v
        .get("tag_name")
        .and_then(|s| s.as_str())
        .unwrap_or(current_ver);
    let latest_version = tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let release_name = v
        .get("name")
        .and_then(|s| s.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(tag_name)
        .to_string();
    let release_notes = v
        .get("body")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    let release_url = v
        .get("html_url")
        .and_then(|s| s.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(RELEASES_HTML_URL)
        .to_string();
    let published_at = v
        .get("published_at")
        .and_then(|s| s.as_str())
        .map(str::to_string);

    let mut asset_name: Option<String> = None;
    let mut asset_download_url: Option<String> = None;
    let mut asset_size = 0u64;

    if let Some(assets) = v.get("assets").and_then(|a| a.as_array()) {
        let preferred = assets
            .iter()
            .find(|a| {
                a.get("name")
                    .and_then(|n| n.as_str())
                    .is_some_and(|n| n.ends_with(".pkg.tar.zst"))
            })
            .or_else(|| assets.first());

        if let Some(a) = preferred {
            asset_name = a.get("name").and_then(|s| s.as_str()).map(str::to_string);
            asset_download_url = a
                .get("browser_download_url")
                .and_then(|s| s.as_str())
                .map(str::to_string);
            asset_size = a.get("size").and_then(|n| n.as_u64()).unwrap_or(0);
        }
    }

    Ok(UpdateInfo {
        current_version: current_ver.to_string(),
        update_available: is_newer_version(&latest_version, current_ver),
        latest_version,
        release_name,
        release_notes,
        release_url,
        asset_name,
        asset_download_url,
        asset_size,
        published_at,
    })
}

fn build_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!(
            "Symphotific/{} (https://github.com/fewergvg/Symphotific)",
            current_version()
        ))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())
}

pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    let client = build_client(15)?;
    let resp = client
        .get(RELEASES_LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed checking GitHub updates: {}", e))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        let tags_resp = client
            .get(TAGS_URL)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| format!("Failed checking GitHub tags: {}", e))?;
        if tags_resp.status().is_success() {
            let text = tags_resp.text().await.map_err(|e| e.to_string())?;
            if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&text) {
                if let Some(first) = arr.first() {
                    let tag = first
                        .get("name")
                        .and_then(|s| s.as_str())
                        .unwrap_or(current_version());
                    let ver = tag.trim().trim_start_matches(['v', 'V']).to_string();
                    let cur = current_version();
                    return Ok(UpdateInfo {
                        current_version: cur.to_string(),
                        update_available: is_newer_version(&ver, cur),
                        latest_version: ver,
                        release_name: format!("Symphotific {}", tag),
                        release_notes: String::new(),
                        release_url: format!(
                            "https://github.com/fewergvg/Symphotific/releases/tag/{}",
                            tag
                        ),
                        asset_name: None,
                        asset_download_url: None,
                        asset_size: 0,
                        published_at: None,
                    });
                }
            }
        }
        let cur = current_version();
        return Ok(UpdateInfo {
            current_version: cur.to_string(),
            latest_version: cur.to_string(),
            update_available: false,
            release_name: format!("v{}", cur),
            release_notes: String::new(),
            release_url: RELEASES_HTML_URL.to_string(),
            asset_name: None,
            asset_download_url: None,
            asset_size: 0,
            published_at: None,
        });
    }

    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("GitHub update check returned HTTP {}", status.as_u16()));
    }

    parse_github_release_json(&text, current_version())
}

pub async fn download_and_install_update(
    download_url: Option<&str>,
    file_name: Option<&str>,
    release_url: &str,
    app: &AppHandle,
) -> Result<String, String> {
    let Some(url) = download_url.map(str::trim).filter(|s| !s.is_empty()) else {
        let _ = Command::new("xdg-open").arg(release_url).spawn();
        return Ok("Opened GitHub Releases page in your browser.".to_string());
    };

    let clean_name = file_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("symphotific-update.pkg.tar.zst")
        .to_string();

    if !clean_name.ends_with(".pkg.tar.zst") {
        let _ = Command::new("xdg-open").arg(release_url).spawn();
        return Ok("Opened GitHub Releases page in your browser.".to_string());
    }

    let downloads_dir = dirs::download_dir()
        .or_else(dirs::cache_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    fs::create_dir_all(&downloads_dir).map_err(|e| e.to_string())?;
    let target_path = downloads_dir.join(&clean_name);
    let part_path = downloads_dir.join(format!("{}.part", clean_name));

    let client = build_client(300)?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading update package: {}", e))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Update download failed (HTTP {})", status.as_u16()));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let mut file = File::create(&part_path).map_err(|e| e.to_string())?;
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now() - Duration::from_millis(200);

    let _ = app.emit(
        "update-download-progress",
        UpdateDownloadProgress {
            file_name: clean_name.clone(),
            downloaded_bytes: 0,
            total_bytes,
        },
    );

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download interrupted: {}", e))?
    {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if last_emit.elapsed() >= Duration::from_millis(100) {
            let _ = app.emit(
                "update-download-progress",
                UpdateDownloadProgress {
                    file_name: clean_name.clone(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                },
            );
            last_emit = Instant::now();
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    if target_path.exists() {
        let _ = fs::remove_file(&target_path);
    }
    fs::rename(&part_path, &target_path).map_err(|e| e.to_string())?;

    let _ = app.emit(
        "update-download-progress",
        UpdateDownloadProgress {
            file_name: clean_name.clone(),
            downloaded_bytes: downloaded,
            total_bytes: total_bytes.max(downloaded),
        },
    );

    let pkg_str = target_path.to_string_lossy().to_string();
    let install_res = tokio::task::spawn_blocking(move || {
        Command::new("pkexec")
            .args(["pacman", "-U", "--noconfirm", &pkg_str])
            .output()
    })
    .await
    .map_err(|e| e.to_string())?;

    match install_res {
        Ok(out) if out.status.success() => Ok(format!(
            "Updated Symphotific ({})! Restart Symphotific to launch the new version.",
            clean_name
        )),
        _ => Ok(format!(
            "Downloaded {} to {}. Install with: sudo pacman -U \"{}\"",
            clean_name,
            target_path.display(),
            target_path.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_accurately() {
        assert_eq!(parse_semver("v0.3.2"), (0, 3, 2));
        assert_eq!(parse_semver("0.3.1-rc1"), (0, 3, 1));
        assert!(is_newer_version("v0.3.2", "0.3.1"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("v0.3.1", "0.3.1"));
        assert!(!is_newer_version("0.3.0", "0.3.1"));
    }

    #[test]
    fn parses_github_release_json_and_picks_arch_asset() {
        let json = r#"{
            "tag_name": "v0.4.0",
            "name": "Symphotific v0.4.0",
            "body": "- Better DAC sync",
            "html_url": "https://github.com/fewergvg/Symphotific/releases/tag/v0.4.0",
            "published_at": "2026-12-06T00:00:00Z",
            "assets": [
                {
                    "name": "Symphotific-0.4.0-android.apk",
                    "browser_download_url": "https://example.com/app.apk",
                    "size": 70000000
                },
                {
                    "name": "archivetune-linux-0.4.0-1-x86_64.pkg.tar.zst",
                    "browser_download_url": "https://example.com/pkg.tar.zst",
                    "size": 8400000
                }
            ]
        }"#;

        let info = parse_github_release_json(json, "0.3.1").unwrap();
        assert!(info.update_available);
        assert_eq!(info.latest_version, "0.4.0");
        assert_eq!(
            info.asset_name.as_deref(),
            Some("archivetune-linux-0.4.0-1-x86_64.pkg.tar.zst")
        );
        assert_eq!(
            info.asset_download_url.as_deref(),
            Some("https://example.com/pkg.tar.zst")
        );
        assert_eq!(info.asset_size, 8_400_000);
    }
}
