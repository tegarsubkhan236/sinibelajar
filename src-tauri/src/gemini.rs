//! Google's image model through the Gemini API:
//! `POST https://generativelanguage.googleapis.com/v1beta/models/<model>:generateContent`.
//! The key goes only in the `x-goog-api-key` header and is never put in an error message.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::time::Duration;

pub const BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
/// Nano Banana 2.1, Google's recommended image model for new work (December 2026).
pub const DEFAULT_MODEL: &str = "gemini-nano-banana-2.1";
const ATTEMPTS: u64 = 3;
/// Ends every message about a picture Gemini would not make for this actor's looks.
pub const REFUSED_HINT: &str = "Ubah penampilan aktor lalu coba lagi.";

/// True when Gemini refused this one picture (its content), so other actors may still work;
/// false for a key, quota, model or connection problem, which stops every picture.
pub fn is_refusal(error: &str) -> bool {
    error.ends_with(REFUSED_HINT)
}

/// A picture sent along with the prompt (a character sheet, a pose to edit).
pub struct Reference {
    pub mime: String,
    pub bytes: Vec<u8>,
}

impl Reference {
    pub fn png(bytes: Vec<u8>) -> Reference {
        Reference {
            mime: "image/png".to_string(),
            bytes,
        }
    }
}

/// JSON body: the prompt, then the reference pictures, asking for one image back.
pub fn request_body(prompt: &str, refs: &[Reference], aspect: &str) -> Value {
    let mut parts = vec![json!({ "text": prompt })];
    for r in refs {
        parts.push(json!({
            "inline_data": { "mime_type": r.mime, "data": STANDARD.encode(&r.bytes) }
        }));
    }
    json!({
        "contents": [{ "role": "user", "parts": parts }],
        "generationConfig": {
            "responseModalities": ["IMAGE"],
            "imageConfig": { "aspectRatio": aspect }
        }
    })
}

/// The first picture of the answer, decoded. The API writes `inlineData` (camelCase) but
/// `inline_data` is read too. A refused prompt explains itself.
pub fn parse_image(reply: &Value) -> Result<Vec<u8>, String> {
    if let Some(reason) = reply["promptFeedback"]["blockReason"].as_str() {
        return Err(format!(
            "Gemini menolak permintaan gambar ({reason}). {REFUSED_HINT}"
        ));
    }
    let candidates = reply["candidates"].as_array().cloned().unwrap_or_default();
    for c in &candidates {
        for part in c["content"]["parts"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            let inline = if part["inlineData"].is_object() {
                &part["inlineData"]
            } else {
                &part["inline_data"]
            };
            if let Some(data) = inline["data"].as_str() {
                return STANDARD
                    .decode(data)
                    .map_err(|_| "Gambar dari Gemini tidak terbaca".to_string());
            }
        }
    }
    match candidates.first().and_then(|c| c["finishReason"].as_str()) {
        Some(reason) if reason != "STOP" => Err(format!(
            "Gemini tidak membuat gambar ({reason}). {REFUSED_HINT}"
        )),
        _ => Err("Gemini tidak mengirim gambar".to_string()),
    }
}

pub fn explain_status(status: u16, reply: &Value) -> String {
    let detail = reply["error"]["message"]
        .as_str()
        .map(|m| format!(" ({})", m.chars().take(300).collect::<String>()))
        .unwrap_or_default();
    match status {
        400 => {
            format!("Gemini menolak permintaan{detail}. Periksa nama model gambar di Pengaturan.")
        }
        401 | 403 => {
            format!(
                "API key Gemini salah atau tidak boleh memakai model ini{detail}. Periksa di Pengaturan."
            )
        }
        404 => format!(
            "Model gambar Gemini tidak ditemukan{detail}. Periksa nama model di Pengaturan."
        ),
        429 => format!("Kuota atau batas Gemini habis{detail}. Coba lagi sebentar lagi."),
        500 | 503 => "Gemini sedang sibuk. Coba lagi sebentar lagi.".to_string(),
        other => format!("Gemini mengembalikan kode {other}{detail}."),
    }
}

/// Rate limits and overload are worth another try; everything else is not.
pub fn should_retry(status: u16) -> bool {
    matches!(status, 429 | 500 | 503)
}

/// One picture for `prompt` (with `refs`), as image bytes (usually PNG).
pub fn generate(
    key: &str,
    model: &str,
    prompt: &str,
    refs: &[Reference],
    aspect: &str,
) -> Result<Vec<u8>, String> {
    generate_at(
        BASE_URL,
        key,
        model,
        prompt,
        refs,
        aspect,
        Duration::from_secs(2),
    )
}

fn generate_at(
    base: &str,
    key: &str,
    model: &str,
    prompt: &str,
    refs: &[Reference],
    aspect: &str,
    pause: Duration,
) -> Result<Vec<u8>, String> {
    let model = model.trim();
    if model.is_empty()
        || !model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
    {
        return Err(format!("Nama model gambar Gemini tidak valid: {model:?}"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let url = format!("{base}/models/{model}:generateContent");
    let body = request_body(prompt, refs, aspect);
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        match agent
            .post(&url)
            .header("x-goog-api-key", key)
            .send_json(&body)
        {
            Ok(mut response) => {
                let status = response.status().as_u16();
                let reply: Value = response
                    .body_mut()
                    .with_config()
                    .limit(64 * 1024 * 1024)
                    .read_json()
                    .unwrap_or(Value::Null);
                if status == 200 {
                    return parse_image(&reply);
                }
                last = explain_status(status, &reply);
                if !should_retry(status) {
                    return Err(last);
                }
            }
            Err(e) => last = format!("Tidak bisa terhubung ke Gemini: {e}"),
        }
        if attempt < ATTEMPTS {
            std::thread::sleep(pause * attempt as u32);
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{self, Reply};
    use std::sync::{Arc, Mutex};

    #[test]
    fn the_body_has_the_prompt_the_pictures_and_asks_for_an_image() {
        let body = request_body("gambar Raka", &[Reference::png(vec![1, 2, 3])], "3:4");
        let parts = &body["contents"][0]["parts"];
        assert_eq!(parts[0]["text"], "gambar Raka");
        assert_eq!(parts[1]["inline_data"]["mime_type"], "image/png");
        assert_eq!(parts[1]["inline_data"]["data"], "AQID");
        assert_eq!(body["generationConfig"]["responseModalities"][0], "IMAGE");
        assert_eq!(
            body["generationConfig"]["imageConfig"]["aspectRatio"],
            "3:4"
        );
    }

    #[test]
    fn the_first_picture_is_read_in_either_spelling() {
        let camel = json!({"candidates": [{"content": {"parts": [
            {"text": "ini dia"}, {"inlineData": {"mimeType": "image/png", "data": "AQID"}}
        ]}}]});
        assert_eq!(parse_image(&camel).unwrap(), vec![1, 2, 3]);
        let snake =
            json!({"candidates": [{"content": {"parts": [{"inline_data": {"data": "BAU="}}]}}]});
        assert_eq!(parse_image(&snake).unwrap(), vec![4, 5]);
    }

    #[test]
    fn a_refusal_or_an_empty_answer_says_why() {
        let blocked = json!({"promptFeedback": {"blockReason": "SAFETY"}});
        assert!(parse_image(&blocked).unwrap_err().contains("SAFETY"));
        let stopped =
            json!({"candidates": [{"finishReason": "IMAGE_SAFETY", "content": {"parts": []}}]});
        assert!(parse_image(&stopped).unwrap_err().contains("IMAGE_SAFETY"));
        assert!(parse_image(&json!({})).is_err());
        assert!(is_refusal(&parse_image(&blocked).unwrap_err()));
        assert!(is_refusal(&parse_image(&stopped).unwrap_err()));
        assert!(!is_refusal(&explain_status(429, &Value::Null)));
        assert!(!is_refusal(&explain_status(403, &Value::Null)));
    }

    #[test]
    fn errors_never_hold_the_key_and_explain_the_status() {
        let reply = json!({"error": {"message": "API key not valid"}});
        let text = explain_status(400, &reply);
        assert!(text.contains("API key not valid"));
        assert!(explain_status(403, &Value::Null).contains("Pengaturan"));
        assert!(should_retry(429) && should_retry(503) && !should_retry(400));
    }

    #[test]
    fn generate_sends_the_key_in_a_header_and_retries_when_busy() {
        let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let log = seen.clone();
        let base = testserver::serve(Arc::new(move |method, path, head, _body| {
            let mut log = log.lock().unwrap();
            log.push((format!("{method} {path}"), head.to_lowercase()));
            if log.len() == 1 {
                Reply::new(503, "{}")
            } else {
                Reply::new(
                    200,
                    r#"{"candidates":[{"content":{"parts":[{"inlineData":{"data":"AQID"}}]}}]}"#,
                )
                .header("content-type", "application/json")
            }
        }));
        let bytes = generate_at(
            &base,
            "rahasia",
            "gemini-x",
            "p",
            &[],
            "1:1",
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(bytes, vec![1, 2, 3]);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].0, "POST /models/gemini-x:generateContent");
        assert!(seen[1].1.contains("x-goog-api-key: rahasia"));
    }

    #[test]
    fn a_wrong_key_stops_at_once_without_naming_the_key() {
        let base = testserver::serve(Arc::new(|_, _, _, _| {
            Reply::new(403, r#"{"error":{"message":"denied"}}"#)
        }));
        let err = generate_at(
            &base,
            "rahasia",
            "gemini-x",
            "p",
            &[],
            "1:1",
            Duration::ZERO,
        )
        .unwrap_err();
        assert!(err.contains("API key Gemini"));
        assert!(!err.contains("rahasia"));
        assert!(generate_at(&base, "k", "../x", "p", &[], "1:1", Duration::ZERO).is_err());
    }
}
