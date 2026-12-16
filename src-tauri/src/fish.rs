//! Fish Audio text-to-speech: `POST https://api.fish.audio/v1/tts`.
//! The key goes only in the Authorization header and is never put in an error message.

use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;

const URL: &str = "https://api.fish.audio/v1/tts";
const MODELS_URL: &str = "https://api.fish.audio/model";
const PAGE_SIZE: u32 = 5;
const ATTEMPTS: u64 = 3;

/// JSON body for one scene. `reference_id` (the voice) is left out when blank.
pub fn request_body(text: &str, voice_id: &str) -> Value {
    let mut body = json!({ "text": text, "format": "mp3" });
    let voice = voice_id.trim();
    if !voice.is_empty() {
        body["reference_id"] = Value::String(voice.to_string());
    }
    body
}

pub fn explain_status(status: u16) -> String {
    match status {
        401 => "API key Fish Audio salah atau belum diisi. Periksa di Pengaturan.".to_string(),
        402 => "Kredit habis: saldo Fish Audio tidak cukup.".to_string(),
        403 => "Akses ditolak Fish Audio. Model atau suara ini tidak boleh dipakai dengan key ini."
            .to_string(),
        422 => "Permintaan ditolak Fish Audio. Periksa voice ID dan teks narasi.".to_string(),
        429 => "Terlalu banyak permintaan ke Fish Audio. Coba lagi sebentar lagi.".to_string(),
        503 => "Fish Audio sedang sibuk. Coba lagi sebentar lagi.".to_string(),
        other => format!("Fish Audio mengembalikan kode {other}."),
    }
}

/// Rate limits and overload are worth another try; everything else is not.
pub fn should_retry(status: u16) -> bool {
    matches!(status, 429 | 503)
}

/// Returns the mp3 bytes for `text`. Retries up to 3 times on 429/503 and network errors.
pub fn synthesize(key: &str, model: &str, text: &str, voice_id: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .into();
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        let sent = agent
            .post(URL)
            .header("Authorization", format!("Bearer {key}"))
            .header("model", model)
            .send_json(request_body(text, voice_id));
        match sent {
            Ok(mut response) => {
                let status = response.status().as_u16();
                if status == 200 {
                    return response
                        .body_mut()
                        .with_config()
                        .limit(100 * 1024 * 1024)
                        .read_to_vec()
                        .map_err(|e| format!("Gagal menerima audio dari Fish Audio: {e}"));
                }
                last = explain_status(status);
                if !should_retry(status) {
                    return Err(last);
                }
            }
            Err(e) => last = format!("Tidak bisa terhubung ke Fish Audio: {e}"),
        }
        if attempt < ATTEMPTS {
            std::thread::sleep(Duration::from_secs(2 * attempt));
        }
    }
    Err(last)
}

/// One voice from the public Fish Audio library.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Voice {
    pub id: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    /// Link to a short example recording, when the voice has one.
    pub sample_url: Option<String>,
    pub likes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VoicePage {
    pub voices: Vec<Voice>,
    pub has_more: bool,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Reads the `GET /model` answer. Entries without an id are dropped.
pub fn parse_voices(reply: &Value) -> Result<VoicePage, String> {
    let items = reply["items"]
        .as_array()
        .ok_or("Daftar suara dari Fish Audio tidak terbaca")?;
    let voices = items
        .iter()
        .filter_map(|m| {
            let id = m["_id"].as_str().filter(|s| !s.is_empty())?;
            let sample_url = m["samples"]
                .as_array()
                .and_then(|s| {
                    s.iter()
                        .find_map(|x| x["audio"].as_str().filter(|a| !a.is_empty()))
                })
                .map(str::to_string);
            Some(Voice {
                id: id.to_string(),
                title: m["title"].as_str().unwrap_or(id).to_string(),
                description: m["description"].as_str().unwrap_or("").to_string(),
                tags: strings(&m["tags"]),
                sample_url,
                likes: m["like_count"].as_u64().unwrap_or(0),
            })
        })
        .collect();
    Ok(VoicePage {
        voices,
        has_more: reply["has_more"].as_bool().unwrap_or(false),
    })
}

/// Searches the public voice library (no API key needed). `language` is a code such as
/// "id" or "en"; blank means any. `page` starts at 1.
pub fn list_voices(query: &str, language: &str, page: u32) -> Result<VoicePage, String> {
    list_voices_from(MODELS_URL, query, language, page)
}

fn list_voices_from(
    url: &str,
    query: &str,
    language: &str,
    page: u32,
) -> Result<VoicePage, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let mut request = agent
        .get(url)
        .query("page_size", PAGE_SIZE.to_string())
        .query("page_number", page.max(1).to_string())
        .query("sort_by", "score");
    if !query.trim().is_empty() {
        request = request.query("title", query.trim());
    }
    if !language.trim().is_empty() {
        request = request.query("language", language.trim());
    }
    let mut response = request
        .call()
        .map_err(|e| format!("Tidak bisa terhubung ke Fish Audio: {e}"))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(explain_status(status));
    }
    let reply: Value = response
        .body_mut()
        .read_json()
        .map_err(|e| format!("Daftar suara dari Fish Audio tidak terbaca: {e}"))?;
    parse_voices(&reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_voices_with_first_sample_and_skips_entries_without_id() {
        let reply = json!({
            "total": 3, "has_more": true,
            "items": [
                {"_id": "abc", "title": "Rina", "description": "Ramah",
                 "tags": ["female", "Indonesian"], "like_count": 7,
                 "samples": [{"audio": ""}, {"audio": "https://x/y.mp3", "text": "Halo"}]},
                {"title": "tanpa id"},
                {"_id": "def", "samples": []}
            ]
        });
        let page = parse_voices(&reply).unwrap();
        assert!(page.has_more);
        assert_eq!(page.voices.len(), 2);
        assert_eq!(page.voices[0].id, "abc");
        assert_eq!(page.voices[0].tags, vec!["female", "Indonesian"]);
        assert_eq!(
            page.voices[0].sample_url.as_deref(),
            Some("https://x/y.mp3")
        );
        assert_eq!(page.voices[0].likes, 7);
        assert_eq!(page.voices[1].title, "def", "falls back to the id");
        assert_eq!(page.voices[1].sample_url, None);
    }

    #[test]
    fn list_voices_asks_for_five_per_page() {
        use crate::testserver::{Reply, serve};
        use std::sync::{Arc, Mutex};
        let seen = Arc::new(Mutex::new(String::new()));
        let seen2 = seen.clone();
        let base = serve(Arc::new(move |_, path, _, _| {
            *seen2.lock().unwrap() = path.to_string();
            Reply::new(
                200,
                r#"{"has_more":true,"items":[{"_id":"a","title":"Rina"}]}"#,
            )
        }));
        let page = list_voices_from(&format!("{base}/model"), "", "id", 2).unwrap();
        assert!(page.has_more);
        let path = seen.lock().unwrap().clone();
        assert!(path.contains("page_size=5"), "{path}");
        assert!(path.contains("page_number=2"), "{path}");
    }

    #[test]
    fn rejects_an_answer_without_items() {
        assert!(parse_voices(&json!({"detail": "x"})).is_err());
    }

    /// Hits the real public library. Run: cargo test live_voice -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_voice_list() {
        let page = list_voices("", "id", 1).unwrap();
        assert!(!page.voices.is_empty());
        assert!(page.voices.iter().any(|v| v.sample_url.is_some()));
        println!(
            "{:?}",
            page.voices.iter().map(|v| &v.title).collect::<Vec<_>>()
        );
    }

    #[test]
    fn body_omits_blank_voice() {
        let body = request_body("Halo \"dunia\"\nbaris dua", "   ");
        assert_eq!(body["text"], "Halo \"dunia\"\nbaris dua");
        assert_eq!(body["format"], "mp3");
        assert!(body.get("reference_id").is_none());

        let body = request_body("x", " abc123 ");
        assert_eq!(body["reference_id"], "abc123");
    }

    #[test]
    fn status_messages_are_actionable() {
        assert!(explain_status(401).contains("API key"));
        assert!(explain_status(402).contains("saldo"));
        assert!(explain_status(403).contains("ditolak"));
        assert!(explain_status(429).contains("Terlalu banyak"));
        assert!(explain_status(503).contains("sibuk"));
        assert!(explain_status(418).contains("418"));
    }

    #[test]
    fn only_overload_and_rate_limit_are_retried() {
        assert!(should_retry(503));
        assert!(should_retry(429));
        assert!(!should_retry(401));
        assert!(!should_retry(402));
        assert!(!should_retry(200));
    }
}
