//! Fish Audio text-to-speech: `POST https://api.fish.audio/v1/tts`.
//! The key goes only in the Authorization header and is never put in an error message.

use serde_json::{Value, json};
use std::time::Duration;

const URL: &str = "https://api.fish.audio/v1/tts";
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

#[cfg(test)]
mod tests {
    use super::*;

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
