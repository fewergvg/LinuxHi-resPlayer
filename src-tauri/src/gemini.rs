use crate::library;
use crate::models::{LyricLine, LyricsPayload};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const GEMINI_INTERACTIONS_URL: &str = "https://generativelanguage.googleapis.com/v1/interactions";
const DEFAULT_GEMINI_MODEL: &str = "gemini-3.5-flash-lite";
const LOW_DEMAND_FALLBACK_MODELS: &[&str] = &[
    "gemini-3.5-flash-lite",
    "gemini-3.1-flash-lite",
    "gemma-4-26b-a4b-it",
    "gemma-4-31b-it",
    "gemini-3.6-flash",
    "gemini-3.8-flash",
    "gemini-4-hydrogen",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedAnnotation {
    pub index: usize,
    #[serde(default)]
    pub romanization: Option<String>,
    #[serde(default)]
    pub translation: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct AiCacheFile {
    target_language: String,
    lines: Vec<CachedAnnotation>,
}

pub fn ai_cache_dir() -> PathBuf {
    library::lyrics_ai_cache_dir()
}

pub fn normalize_model(model: &str) -> String {
    let trimmed = model.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("gemini-1.5")
        || trimmed.starts_with("gemini-2.0")
        || trimmed.starts_with("gemini-2.5")
    {
        "gemini-4-hydrogen".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn build_candidate_models(primary: &str) -> Vec<String> {
    let first = if primary.trim().is_empty() {
        DEFAULT_GEMINI_MODEL.to_string()
    } else {
        normalize_model(primary)
    };
    let mut out = vec![first];
    for m in LOW_DEMAND_FALLBACK_MODELS {
        if !out.iter().any(|existing| existing == m) {
            out.push((*m).to_string());
        }
    }
    out
}

pub fn compute_cache_key(lines: &[LyricLine], target_language: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(target_language.trim().to_lowercase().as_bytes());
    hasher.update(b"\n");
    for line in lines {
        hasher.update(line.text.trim().as_bytes());
        hasher.update(b"\n");
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(24);
    for b in &digest[..12] {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

fn cache_file_in_dir(dir: &Path, lines: &[LyricLine], target_language: &str) -> PathBuf {
    dir.join(format!("{}.json", compute_cache_key(lines, target_language)))
}

fn apply_annotations(lines: &mut [LyricLine], annotations: &[CachedAnnotation]) {
    let by_idx: HashMap<usize, &CachedAnnotation> =
        annotations.iter().map(|a| (a.index, a)).collect();
    for (i, line) in lines.iter_mut().enumerate() {
        if let Some(ann) = by_idx.get(&i) {
            line.romanization = ann.romanization.clone();
            line.translation = ann.translation.clone();
        } else {
            line.romanization = None;
            line.translation = None;
        }
    }
}

pub fn hydrate_cached_annotations_from_dir(
    dir: &Path,
    payload: &mut LyricsPayload,
    target_language: &str,
) -> bool {
    if !payload.synced || payload.lines.is_empty() {
        return false;
    }
    let cache_path = cache_file_in_dir(dir, &payload.lines, target_language);
    if !cache_path.is_file() {
        return false;
    }
    let Ok(raw) = fs::read_to_string(&cache_path) else {
        return false;
    };
    let Ok(parsed) = serde_json::from_str::<AiCacheFile>(&raw) else {
        return false;
    };
    apply_annotations(&mut payload.lines, &parsed.lines);
    true
}

pub fn hydrate_cached_annotations(payload: &mut LyricsPayload, target_language: &str) -> bool {
    hydrate_cached_annotations_from_dir(&ai_cache_dir(), payload, target_language)
}

fn save_cached_annotations_to_dir(
    dir: &Path,
    lines: &[LyricLine],
    target_language: &str,
    annotations: &[CachedAnnotation],
) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let cache = AiCacheFile {
        target_language: target_language.to_string(),
        lines: annotations.to_vec(),
    };
    if let Ok(json_str) = serde_json::to_string(&cache) {
        let _ = fs::write(cache_file_in_dir(dir, lines, target_language), json_str);
    }
}

fn clean_opt_str(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub fn extract_interaction_text(resp: &Value) -> Option<String> {
    // Standard Interactions API v1 response: `steps` containing trailing `model_output` entries
    if let Some(steps) = resp.get("steps").and_then(|s| s.as_array()) {
        let mut collected = Vec::new();
        for step in steps.iter().rev() {
            let step_type = step.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if step_type == "model_output" {
                let mut parts = Vec::new();
                if let Some(content) = step.get("content").and_then(|c| c.as_array()) {
                    for item in content {
                        if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                            if let Some(txt) = item.get("text").and_then(|t| t.as_str()) {
                                parts.push(txt.to_string());
                            }
                        }
                    }
                }
                if !parts.is_empty() {
                    collected.push(parts.join(""));
                }
            } else if !collected.is_empty() {
                break;
            }
        }
        if !collected.is_empty() {
            collected.reverse();
            return Some(collected.join(""));
        }
    }

    // Compatibility fallback if a proxy/adapter returns `outputs`
    if let Some(outputs) = resp.get("outputs").and_then(|o| o.as_array()) {
        let mut parts = Vec::new();
        for out in outputs {
            if out.get("type").and_then(|t| t.as_str()) == Some("text") {
                if let Some(txt) = out.get("text").and_then(|t| t.as_str()) {
                    parts.push(txt.to_string());
                }
            }
        }
        if !parts.is_empty() {
            return Some(parts.join(""));
        }
    }

    None
}

pub fn parse_annotations_json(raw: &str) -> Result<Vec<CachedAnnotation>, String> {
    let mut trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        trimmed = rest.trim();
        trimmed = trimmed.strip_suffix("```").unwrap_or(trimmed).trim();
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        trimmed = rest.trim();
        trimmed = trimmed.strip_suffix("```").unwrap_or(trimmed).trim();
    }

    #[derive(Deserialize)]
    struct RawItem {
        index: usize,
        #[serde(default)]
        romanization: Option<String>,
        #[serde(default)]
        translation: Option<String>,
    }

    #[derive(Deserialize)]
    struct RawResponse {
        lines: Vec<RawItem>,
    }

    let parsed: RawResponse = serde_json::from_str(trimmed)
        .map_err(|e| format!("Failed to parse Gemini JSON output: {}", e))?;

    Ok(parsed
        .lines
        .into_iter()
        .map(|item| CachedAnnotation {
            index: item.index,
            romanization: clean_opt_str(item.romanization),
            translation: clean_opt_str(item.translation),
        })
        .collect())
}

fn is_non_lyric_symbol_line(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    trimmed
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '♪' | '♫' | '•' | '-' | '~' | '…' | '.'))
}

fn format_gemini_api_error(status: reqwest::StatusCode, body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if let Some(msg) = v
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
        {
            return format!("Gemini API error ({}): {}", status.as_u16(), msg);
        }
    }
    format!("Gemini API error ({})", status.as_u16())
}

fn build_interaction_body(
    model: &str,
    system_instruction: &str,
    prompt: &str,
    structured: bool,
) -> Value {
    if structured {
        json!({
            "model": model,
            "store": false,
            "system_instruction": system_instruction,
            "input": prompt,
            "response_format": {
                "type": "text",
                "mime_type": "application/json",
                "schema": {
                    "type": "object",
                    "properties": {
                        "lines": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "index": { "type": "integer" },
                                    "romanization": { "type": "string" },
                                    "translation": { "type": "string" }
                                },
                                "required": ["index", "romanization", "translation"]
                            }
                        }
                    },
                    "required": ["lines"]
                }
            }
        })
    } else {
        json!({
            "model": model,
            "store": false,
            "system_instruction": format!(
                "{}\n\nRespond ONLY with raw JSON matching {{\"lines\": [{{\"index\": 0, \"romanization\": \"...\", \"translation\": \"...\"}}]}} with no markdown fences or extra commentary.",
                system_instruction
            ),
            "input": prompt
        })
    }
}

pub async fn annotate_lyrics(
    mut payload: LyricsPayload,
    title: &str,
    artist: &str,
    force: bool,
) -> Result<LyricsPayload, String> {
    let settings = library::load_app_settings();
    let api_key = settings.gemini.api_key.trim().to_string();
    if api_key.is_empty() {
        return Err("Gemini API key is not configured (open Settings -> AI Lyrics).".to_string());
    }

    if !payload.synced || payload.lines.is_empty() {
        return Ok(payload);
    }

    let target_language = if settings.gemini.target_language.trim().is_empty() {
        "English".to_string()
    } else {
        settings.gemini.target_language.trim().to_string()
    };

    if !force && hydrate_cached_annotations(&mut payload, &target_language) {
        return Ok(payload);
    }

    let input_lines: Vec<Value> = payload
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !is_non_lyric_symbol_line(&l.text))
        .map(|(i, l)| {
            json!({
                "index": i,
                "text": l.text.trim(),
            })
        })
        .collect();

    if input_lines.is_empty() {
        return Ok(payload);
    }

    let system_instruction = format!(
        "You are a precise song lyric romanizer and translator. \
         For each input lyric line (`index` and `text`), return an entry in `lines` with the exact same `index`:\n\
         1) `romanization`: Natural phonetic Latin-script reading (Romaji for Japanese, Revised Romanization for Korean, Hanyu Pinyin without tone numbers or clean accented Pinyin for Chinese, clean phonetic Latin transcription for Thai/Cyrillic/Arabic/etc.). \
            If a line is ALREADY written purely in Latin script (e.g. English, Spanish, French) or is just punctuation/symbols, set `romanization` to `\"\"`.\n\
         2) `translation`: Concise, natural lyric translation into {lang}. Keep each line brief so it displays cleanly in small text beneath the original lyric. \
            If a line is ALREADY written in {lang} or is purely instrumental/onomaetopoeic filler (e.g. 'la la', 'oh oh'), set `translation` to `\"\"`.\n\
         Preserve 1-to-1 alignment with every input `index` and never merge or split indices.",
        lang = target_language
    );

    let prompt = format!(
        "Track: \"{title}\" by {artist}\nTarget language: {lang}\nInput lines JSON:\n{lines}",
        title = title,
        artist = artist,
        lang = target_language,
        lines = serde_json::to_string(&input_lines).unwrap_or_else(|_| "[]".to_string()),
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    let candidates = build_candidate_models(&settings.gemini.model);
    let mut last_err = String::from("No Gemini model succeeded");

    for (idx, model) in candidates.iter().take(6).enumerate() {
        let mut try_structured = true;
        loop {
            let body = build_interaction_body(model, &system_instruction, &prompt, try_structured);
            let resp = match client
                .post(GEMINI_INTERACTIONS_URL)
                .header("x-goog-api-key", &api_key)
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("Failed to reach Gemini API ({}): {}", model, e);
                    break;
                }
            };

            let status = resp.status();
            let resp_text = resp.text().await.map_err(|e| e.to_string())?;
            if !status.is_success() {
                if try_structured && status.as_u16() == 400 {
                    try_structured = false;
                    continue;
                }
                last_err = format!("{} [{}]", format_gemini_api_error(status, &resp_text), model);
                let retryable = matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504 | 404);
                if retryable && idx + 1 < candidates.len() {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    break;
                }
                return Err(last_err);
            }

            let resp_json: Value = match serde_json::from_str(&resp_text) {
                Ok(v) => v,
                Err(e) => {
                    last_err = format!("Invalid JSON from {} API: {}", model, e);
                    break;
                }
            };
            let Some(output_text) = extract_interaction_text(&resp_json) else {
                last_err = format!("{} returned no text output", model);
                break;
            };
            match parse_annotations_json(&output_text) {
                Ok(annotations) => {
                    save_cached_annotations_to_dir(
                        &ai_cache_dir(),
                        &payload.lines,
                        &target_language,
                        &annotations,
                    );
                    apply_annotations(&mut payload.lines, &annotations);
                    return Ok(payload);
                }
                Err(e) => {
                    last_err = format!("{} parse error: {}", model, e);
                    break;
                }
            }
        }
    }

    Err(last_err)
}

pub async fn test_connection(api_key: &str, model: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Please enter your Gemini API key first.".to_string());
    }
    let resolved_model = normalize_model(model);
    let body = json!({
        "model": resolved_model,
        "store": false,
        "input": "Reply with OK.",
        "generation_config": {
            "max_output_tokens": 16
        }
    });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(GEMINI_INTERACTIONS_URL)
        .header("x-goog-api-key", key)
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Connection failed: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        if status.as_u16() == 503 {
            return Err(format!(
                "{} — try selecting a lower-demand model like gemini-3.5-flash-lite, gemini-3.1-flash-lite, or gemma-4-26b-a4b-it (lyrics translation also auto-falls back on 503).",
                format_gemini_api_error(status, &text)
            ));
        }
        return Err(format_gemini_api_error(status, &text));
    }
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid response JSON: {}", e))?;
    let reply = extract_interaction_text(&v).unwrap_or_else(|| "OK".to_string());
    Ok(format!("Connected ({}) — {}", resolved_model, reply.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_payload() -> LyricsPayload {
        LyricsPayload {
            synced: true,
            word_synced: true,
            source: "Apple Music".to_string(),
            lines: vec![
                LyricLine {
                    time_ms: 1000,
                    end_ms: 4000,
                    text: "君の声が聞こえる".to_string(),
                    words: vec![],
                    is_background: false,
                    agent: None,
                    romanization: None,
                    translation: None,
                },
                LyricLine {
                    time_ms: 5000,
                    end_ms: 8000,
                    text: "Still breathing in the dark".to_string(),
                    words: vec![],
                    is_background: false,
                    agent: None,
                    romanization: None,
                    translation: None,
                },
            ],
            raw_text: String::new(),
            offset_ms: 0,
        }
    }

    #[test]
    fn extracts_text_from_interactions_steps_response() {
        let resp = json!({
            "id": "int_123",
            "status": "completed",
            "steps": [
                { "type": "thought", "content": [{ "type": "thought", "text": "thinking..." }] },
                { "type": "model_output", "content": [{ "type": "text", "text": "{\"lines\":[]}" }] }
            ]
        });
        assert_eq!(
            extract_interaction_text(&resp).as_deref(),
            Some("{\"lines\":[]}")
        );
    }

    #[test]
    fn parses_structured_annotations_and_drops_empty_strings() {
        let raw = r#"```json
        {
          "lines": [
            { "index": 0, "romanization": "Kimi no koe ga kikoeru", "translation": "I can hear your voice" },
            { "index": 1, "romanization": "  ", "translation": "" }
          ]
        }
        ```"#;
        let parsed = parse_annotations_json(raw).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].romanization.as_deref(), Some("Kimi no koe ga kikoeru"));
        assert_eq!(parsed[0].translation.as_deref(), Some("I can hear your voice"));
        assert_eq!(parsed[1].romanization, None);
        assert_eq!(parsed[1].translation, None);
    }

    #[test]
    fn caches_and_hydrates_annotations_per_language() {
        let tmp = std::env::temp_dir().join(format!("archivetune_ai_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let mut payload = sample_payload();
        let anns = vec![
            CachedAnnotation {
                index: 0,
                romanization: Some("Kimi no koe ga kikoeru".to_string()),
                translation: Some("I hear your voice".to_string()),
            },
            CachedAnnotation {
                index: 1,
                romanization: None,
                translation: None,
            },
        ];
        save_cached_annotations_to_dir(&tmp, &payload.lines, "English", &anns);

        assert!(!hydrate_cached_annotations_from_dir(&tmp, &mut payload, "Thai"));
        assert!(hydrate_cached_annotations_from_dir(&tmp, &mut payload, "English"));
        assert_eq!(
            payload.lines[0].romanization.as_deref(),
            Some("Kimi no koe ga kikoeru")
        );
        assert_eq!(
            payload.lines[0].translation.as_deref(),
            Some("I hear your voice")
        );
        assert_eq!(payload.lines[1].romanization, None);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn replaces_deprecated_models_with_gemini_4_hydrogen() {
        assert_eq!(normalize_model(""), "gemini-4-hydrogen");
        assert_eq!(normalize_model("gemini-2.5-flash"), "gemini-4-hydrogen");
        assert_eq!(normalize_model("gemini-2.0-flash"), "gemini-4-hydrogen");
        assert_eq!(normalize_model("gemini-1.5-pro"), "gemini-4-hydrogen");
        assert_eq!(normalize_model("gemini-3.5-flash-lite"), "gemini-3.5-flash-lite");
    }

    #[test]
    fn builds_deduplicated_low_demand_fallback_chain() {
        let chain = build_candidate_models("gemini-4-hydrogen");
        assert_eq!(chain[0], "gemini-4-hydrogen");
        assert!(chain.contains(&"gemini-3.5-flash-lite".to_string()));
        assert!(chain.contains(&"gemma-4-26b-a4b-it".to_string()));
        assert_eq!(
            chain.iter().filter(|m| m.as_str() == "gemini-4-hydrogen").count(),
            1
        );
    }
}
