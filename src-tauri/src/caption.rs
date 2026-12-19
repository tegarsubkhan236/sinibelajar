//! Step 5: judul, deskripsi, dan hashtag untuk memposting video. Claude menulis tiga gaya
//! dari narasi; hasilnya diperiksa (batas karakter YouTube, hashtag) sebelum disimpan di
//! caption.json, lalu bisa diedit pengguna.

use crate::claude;
use crate::jobs::JobCtx;
use crate::model::{Aspect, AudioTrack, Scene, Workspace};
use crate::narration::{self, NarrationFile};
use crate::store::Store;
use crate::tts;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::Ordering;

pub const FILE: &str = "caption.json";

/// YouTube limits: title 100 characters, description 5000.
pub const MAX_TITLE: usize = 100;
pub const MAX_DESCRIPTION: usize = 5000;
/// Hashtags beyond this add little, and YouTube ignores all of them above 15.
pub const MAX_HASHTAGS: usize = 5;
const ATTEMPTS: usize = 3;
/// Shorts may be up to 3 minutes.
const SHORTS_MAX_SECS: f64 = 180.0;

const SYSTEM: &str = "Kamu penulis caption video edukasi untuk YouTube. Tulis TIGA pilihan dengan gaya \
yang jelas berbeda: \"Penasaran\" (pertanyaan atau teka-teki yang dijawab video), \"Fakta cepat\" \
(satu fakta konkret yang mengejutkan), dan \"Cerita\" (mengajak penonton mengikuti alur). Aturan:\n\
- Judul: maksimal 100 karakter, kata kunci yang dicari penonton di depan, spesifik, dan JUJUR sesuai isi \
video. Jangan menyesatkan, jangan huruf kapital semua, jangan janji seperti \"pasti viral\".\n\
- Hook: satu kalimat pendek (maksimal 12 kata) untuk 3 detik pertama video atau teks pembuka.\n\
- Deskripsi: baris pertama menggugah dan memuat kata kunci utama, lalu ringkasan 2-3 kalimat tentang \
apa yang dipelajari, lalu ajakan menonton sampai habis. Kata kunci dipakai wajar, tidak ditumpuk. \
Jangan menaruh hashtag di deskripsi; hashtag ditulis terpisah.\n\
- Hashtag: 3 sampai 5, relevan dengan materi dan jenjang, tanpa spasi, tanpa tanda baca.\n\
- Pakai bahasa yang diminta pengguna dan ikuti aturan caption dari pengguna dengan tepat.\n\
Balas hanya dengan data sesuai skema.";

const SCHEMA: &str = r#"{"type":"object","properties":{"options":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"object","properties":{"style":{"type":"string"},"title":{"type":"string"},"hook":{"type":"string"},"description":{"type":"string"},"hashtags":{"type":"array","items":{"type":"string"}}},"required":["style","title","hook","description","hashtags"]}}},"required":["options"]}"#;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptionOption {
    pub style: String,
    pub title: String,
    pub hook: String,
    pub description: String,
    pub hashtags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptionFile {
    pub options: Vec<CaptionOption>,
    /// Index of the option the user is working on.
    #[serde(default)]
    pub chosen: usize,
}

/// `"#Belajar IPA"`, `"belajar"` -> `#BelajarIPA`, `#belajar`. Empty input gives `None`.
pub fn normalize_hashtag(raw: &str) -> Option<String> {
    let body: String = raw
        .trim()
        .trim_start_matches('#')
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!body.is_empty()).then(|| format!("#{body}"))
}

fn clean(mut o: CaptionOption) -> CaptionOption {
    o.style = o.style.trim().to_string();
    o.title = o.title.trim().to_string();
    o.hook = o.hook.trim().to_string();
    o.description = o.description.trim().to_string();
    let mut tags: Vec<String> = Vec::new();
    for tag in o.hashtags.iter().filter_map(|t| normalize_hashtag(t)) {
        if !tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase()) {
            tags.push(tag);
        }
    }
    tags.truncate(MAX_HASHTAGS);
    o.hashtags = tags;
    o
}

/// Cleans every option and rejects the ones YouTube would refuse or that are empty.
/// The message says what to fix, so it can be sent back to the AI.
#[cfg(test)]
pub fn validate(options: Vec<CaptionOption>) -> Result<Vec<CaptionOption>, String> {
    validate_for(options, false)
}

/// [`validate`], plus the rules for a video made for kids (no links, no shouting titles).
pub fn validate_for(
    options: Vec<CaptionOption>,
    for_kids: bool,
) -> Result<Vec<CaptionOption>, String> {
    if options.is_empty() {
        return Err("Tidak ada pilihan caption.".to_string());
    }
    let options: Vec<CaptionOption> = options.into_iter().map(clean).collect();
    for (i, o) in options.iter().enumerate() {
        let n = i + 1;
        let title_len = o.title.chars().count();
        if title_len == 0 {
            return Err(format!("Pilihan {n}: judul kosong."));
        }
        if title_len > MAX_TITLE {
            return Err(format!(
                "Pilihan {n}: judul {title_len} karakter, maksimal {MAX_TITLE}. Persingkat."
            ));
        }
        let desc_len = o.description.chars().count();
        if desc_len == 0 {
            return Err(format!("Pilihan {n}: deskripsi kosong."));
        }
        if desc_len > MAX_DESCRIPTION {
            return Err(format!(
                "Pilihan {n}: deskripsi {desc_len} karakter, maksimal {MAX_DESCRIPTION}. Persingkat."
            ));
        }
        if o.hashtags.is_empty() {
            return Err(format!("Pilihan {n}: tidak ada hashtag yang valid."));
        }
        if for_kids {
            crate::kids::check_caption(n, &o.title, &o.hook, &o.description)?;
        }
    }
    Ok(options)
}

pub fn parse_options(reply: &Value) -> Result<Vec<CaptionOption>, String> {
    serde_json::from_value(reply["options"].clone())
        .map_err(|e| format!("Balasan Claude bukan daftar caption yang benar: {e}"))
}

/// The text sent to the AI. User text is copied verbatim.
pub fn build_input(
    w: &Workspace,
    project_name: &str,
    scenes: &[Scene],
    total_secs: Option<f64>,
    previous_error: Option<&str>,
) -> String {
    let script = scenes
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {}: {}", i + 1, s.title, s.narration))
        .collect::<Vec<_>>()
        .join("\n");
    let mut input = format!(
        "Bahasa: {lang}\nNama project: {name}\n\nAturan caption dari pengguna:\n{rules}\n\n\
         Naskah video (urut per adegan):\n{script}",
        lang = w.language,
        name = project_name,
        rules = if w.caption_rules.trim().is_empty() {
            "(tidak ada)"
        } else {
            w.caption_rules.as_str()
        },
    );
    if let Some(secs) = total_secs {
        input.push_str(&format!("\n\nDurasi video: {secs:.0} detik."));
        if w.aspect == Aspect::Portrait && secs <= SHORTS_MAX_SECS {
            input.push_str(
                " Video vertikal dan pendek, jadi tayang sebagai YouTube Shorts: sertakan #Shorts \
                 sebagai salah satu hashtag.",
            );
        }
    }
    if let Some(err) = previous_error {
        input.push_str(&format!(
            "\n\nPERCOBAAN SEBELUMNYA DITOLAK. Perbaiki lalu tulis ulang ketiga pilihan:\n{err}"
        ));
    }
    input
}

/// Same as [`run`], with the AI call injected so tests never reach the real CLI.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    mut ask: impl FnMut(&str) -> Result<Value, String>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let project = store.load_project(ws, id)?;
    let dir = store.project_dir(ws, id)?;
    let narration: NarrationFile = Store::read_json(&dir.join(narration::FILE))
        .map_err(|_| "Narasi belum dibuat. Buat narasi dulu.".to_string())?;
    let total_secs = Store::read_json::<Vec<AudioTrack>>(&dir.join(tts::AUDIO_FILE))
        .ok()
        .map(|t| t.iter().map(|a| a.duration_secs).sum::<f64>())
        .filter(|s| *s > 0.0);

    let mut previous: Option<String> = None;
    let mut last_error = String::new();
    for attempt in 1..=ATTEMPTS {
        if ctx.cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        (ctx.progress)(
            0.1 + 0.8 * (attempt - 1) as f32 / ATTEMPTS as f32,
            if attempt == 1 {
                "Menulis caption…"
            } else {
                "Memperbaiki caption…"
            },
        );
        let mut input = build_input(
            &workspace,
            &project.name,
            &narration.scenes,
            total_secs,
            previous.as_deref(),
        );
        if project.for_kids {
            input.push_str(crate::kids::CAPTION);
        }
        let reply = ask(&input)?;
        match parse_options(&reply).and_then(|o| validate_for(o, project.for_kids)) {
            Ok(options) => {
                Store::write_json(&dir.join(FILE), &CaptionFile { options, chosen: 0 })?;
                (ctx.progress)(1.0, "Caption selesai");
                return Ok(());
            }
            Err(e) => {
                last_error = e.clone();
                previous = Some(e);
            }
        }
    }
    Err(format!(
        "Claude tiga kali menghasilkan caption yang tidak valid. Terakhir: {last_error}"
    ))
}

pub fn run(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    claude_model: Option<&str>,
    learned: &str,
) -> Result<(), String> {
    run_with(store, ws, id, ctx, |input| {
        claude::ask(
            SYSTEM,
            &format!("{input}{learned}"),
            SCHEMA,
            claude_model,
            &ctx.cancel,
        )
    })
}

/// Saves the user's edits. Text is kept as typed (the screen shows when a limit is passed);
/// only the selected index is kept in range.
pub fn save(
    store: &Store,
    ws: &str,
    id: &str,
    mut file: CaptionFile,
) -> Result<CaptionFile, String> {
    if file.options.is_empty() {
        return Err("Caption tidak boleh kosong".to_string());
    }
    file.chosen = file.chosen.min(file.options.len() - 1);
    let dir = store.project_dir(ws, id)?;
    Store::write_json(&dir.join(FILE), &file)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Workspace;
    use serde_json::json;
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn workspace(aspect: Aspect, rules: &str) -> Workspace {
        Workspace {
            id: String::new(),
            name: "W".to_string(),
            narration_rules: String::new(),
            visual_rules: String::new(),
            caption_rules: rules.to_string(),
            language: "Indonesia".to_string(),
            aspect,
            voice_id: String::new(),
            dialogue: false,
        }
    }

    fn scenes() -> Vec<Scene> {
        vec![
            Scene {
                title: "Bahan".to_string(),
                narration: "Tumbuhan butuh air.".to_string(),
                visual: "v".to_string(),
                lines: Vec::new(),
                sung: false,
            },
            Scene {
                title: "Hasil".to_string(),
                narration: "Lalu menjadi gula.".to_string(),
                visual: "v".to_string(),
                lines: Vec::new(),
                sung: false,
            },
        ]
    }

    fn option(title: &str) -> Value {
        json!({
            "style": "Penasaran", "title": title, "hook": "Tahukah kamu?",
            "description": "Ringkasan video.", "hashtags": ["#IPA", "belajar"]
        })
    }

    fn good_reply() -> Value {
        json!({"options": [option("Judul satu"), option("Judul dua"), option("Judul tiga")]})
    }

    // ---- pure helpers ----

    #[test]
    fn hashtags_are_normalized() {
        assert_eq!(
            normalize_hashtag("#Belajar IPA").as_deref(),
            Some("#BelajarIPA")
        );
        assert_eq!(normalize_hashtag("  fisika! ").as_deref(), Some("#fisika"));
        assert_eq!(normalize_hashtag("##a_b").as_deref(), Some("#a_b"));
        assert_eq!(normalize_hashtag("#"), None);
        assert_eq!(normalize_hashtag("   "), None);
    }

    #[test]
    fn validate_cleans_dedupes_and_limits_hashtags() {
        let mut o: CaptionOption = serde_json::from_value(option("  Judul  ")).unwrap();
        o.hashtags = ["#IPA", "ipa", "#a", "#b", "#c", "#d", "#e", "#f"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let out = validate(vec![o]).unwrap();
        assert_eq!(out[0].title, "Judul");
        assert_eq!(out[0].hashtags, vec!["#IPA", "#a", "#b", "#c", "#d"]);
    }

    #[test]
    fn validate_rejects_what_youtube_would_refuse() {
        let with = |f: &dyn Fn(&mut CaptionOption)| {
            let mut o: CaptionOption = serde_json::from_value(option("ok")).unwrap();
            f(&mut o);
            validate(vec![o]).unwrap_err()
        };
        assert!(with(&|o| o.title = "x".repeat(101)).contains("101"));
        assert!(with(&|o| o.title = "  ".to_string()).contains("judul kosong"));
        assert!(with(&|o| o.description = "d".repeat(5001)).contains("5001"));
        assert!(with(&|o| o.description.clear()).contains("deskripsi kosong"));
        assert!(with(&|o| o.hashtags = vec!["#".to_string()]).contains("hashtag"));
        assert!(validate(vec![]).is_err());
    }

    #[test]
    fn title_limit_counts_characters_not_bytes() {
        let mut o: CaptionOption = serde_json::from_value(option("ok")).unwrap();
        o.title = "é".repeat(100); // 200 bytes, 100 characters
        assert!(validate(vec![o]).is_ok());
    }

    #[test]
    fn input_carries_the_script_rules_and_language() {
        let w = workspace(Aspect::Landscape, "Pakai sapaan 'adik-adik'");
        let input = build_input(&w, "Fotosintesis", &scenes(), None, None);
        for needle in [
            "Indonesia",
            "Fotosintesis",
            "Pakai sapaan 'adik-adik'",
            "1. Bahan: Tumbuhan butuh air.",
            "2. Hasil: Lalu menjadi gula.",
        ] {
            assert!(input.contains(needle), "missing {needle:?}");
        }
        assert!(!input.contains("DITOLAK"));
        assert!(!input.contains("Shorts"));
    }

    #[test]
    fn short_vertical_video_asks_for_the_shorts_tag() {
        let w = workspace(Aspect::Portrait, "");
        assert!(build_input(&w, "P", &scenes(), Some(45.0), None).contains("#Shorts"));
        assert!(!build_input(&w, "P", &scenes(), Some(400.0), None).contains("#Shorts"));
        let wide = workspace(Aspect::Landscape, "");
        assert!(!build_input(&wide, "P", &scenes(), Some(45.0), None).contains("#Shorts"));
    }

    #[test]
    fn previous_error_is_sent_back_verbatim() {
        let w = workspace(Aspect::Landscape, "");
        let input = build_input(
            &w,
            "P",
            &scenes(),
            None,
            Some("Pilihan 2: judul 130 karakter"),
        );
        assert!(input.contains("DITOLAK"));
        assert!(input.contains("Pilihan 2: judul 130 karakter"));
    }

    // ---- the whole step with a fake AI ----

    fn setup(with_narration: bool) -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store
            .save_workspace(workspace(Aspect::Landscape, ""))
            .unwrap();
        let p = store.create_project(&ws.id, "Fotosintesis").unwrap();
        if with_narration {
            let pdir = store.project_dir(&ws.id, &p.id).unwrap();
            Store::write_json(
                &pdir.join(narration::FILE),
                &NarrationFile {
                    scenes: scenes(),
                    song: None,
                },
            )
            .unwrap();
        }
        (dir, store, ws.id, p.id)
    }

    fn ctx() -> JobCtx {
        JobCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        }
    }

    #[test]
    fn run_writes_three_cleaned_options() {
        let (_dir, store, ws, id) = setup(true);
        run_with(&store, &ws, &id, &ctx(), |_| Ok(good_reply())).unwrap();
        let file: CaptionFile =
            Store::read_json(&store.project_dir(&ws, &id).unwrap().join(FILE)).unwrap();
        assert_eq!(file.options.len(), 3);
        assert_eq!(file.chosen, 0);
        assert_eq!(file.options[0].hashtags, vec!["#IPA", "#belajar"]);
    }

    #[test]
    fn run_retries_with_the_error_then_succeeds() {
        let (_dir, store, ws, id) = setup(true);
        let inputs = RefCell::new(Vec::new());
        run_with(&store, &ws, &id, &ctx(), |input| {
            inputs.borrow_mut().push(input.to_string());
            Ok(if inputs.borrow().len() == 1 {
                json!({"options": [option(&"x".repeat(120))]})
            } else {
                good_reply()
            })
        })
        .unwrap();
        let inputs = inputs.borrow();
        assert_eq!(inputs.len(), 2);
        assert!(!inputs[0].contains("DITOLAK"));
        assert!(inputs[1].contains("120 karakter"), "{}", inputs[1]);
    }

    #[test]
    fn run_gives_up_after_three_invalid_answers_and_keeps_old_file() {
        let (_dir, store, ws, id) = setup(true);
        let pdir = store.project_dir(&ws, &id).unwrap();
        let old = CaptionFile {
            options: serde_json::from_value(json!([option("Lama")])).unwrap(),
            chosen: 0,
        };
        Store::write_json(&pdir.join(FILE), &old).unwrap();

        let mut calls = 0;
        let err = run_with(&store, &ws, &id, &ctx(), |_| {
            calls += 1;
            Ok(json!({"options": []}))
        })
        .unwrap_err();
        assert_eq!(calls, 3);
        assert!(err.contains("tiga kali"), "{err}");
        let kept: CaptionFile = Store::read_json(&pdir.join(FILE)).unwrap();
        assert_eq!(kept, old);
    }

    #[test]
    fn a_kids_project_gets_the_kids_rules_and_links_are_sent_back() {
        let (_dir, store, ws, id) = setup(true);
        let mut p = store.load_project(&ws, &id).unwrap();
        p.for_kids = true;
        store.save_project(&ws, &p).unwrap();
        let inputs = RefCell::new(Vec::new());
        run_with(&store, &ws, &id, &ctx(), |input| {
            inputs.borrow_mut().push(input.to_string());
            Ok(if inputs.borrow().len() == 1 {
                let mut bad = good_reply();
                bad["options"][1]["description"] = json!("Info lengkap di www.contoh.com");
                bad
            } else {
                good_reply()
            })
        })
        .unwrap();
        let inputs = inputs.borrow();
        assert!(inputs[0].contains(crate::kids::CAPTION));
        assert!(
            inputs[1].contains("Pilihan 2") && inputs[1].contains("tautan"),
            "{}",
            inputs[1]
        );

        // The same links are fine for a regular video.
        let ok = validate_for(
            serde_json::from_value(json!([{
                "style": "x", "title": "Judul", "hook": "h",
                "description": "lihat www.contoh.com", "hashtags": ["#a"]
            }]))
            .unwrap(),
            false,
        );
        assert!(ok.is_ok());
    }

    #[test]
    fn ai_outage_is_returned_at_once() {
        let (_dir, store, ws, id) = setup(true);
        let mut calls = 0;
        let err = run_with(&store, &ws, &id, &ctx(), |_| {
            calls += 1;
            Err("Claude gagal: Not logged in".to_string())
        })
        .unwrap_err();
        assert!(err.contains("Not logged in"));
        assert_eq!(calls, 1);
    }

    #[test]
    fn needs_narration_first() {
        let (_dir, store, ws, id) = setup(false);
        let err = run_with(&store, &ws, &id, &ctx(), |_| Ok(good_reply())).unwrap_err();
        assert!(err.contains("Narasi"), "{err}");
    }

    #[test]
    fn cancelled_run_asks_nothing() {
        let (_dir, store, ws, id) = setup(true);
        let ctx = JobCtx {
            cancel: Arc::new(AtomicBool::new(true)),
            progress: Box::new(|_, _| {}),
        };
        let mut asked = false;
        let err = run_with(&store, &ws, &id, &ctx, |_| {
            asked = true;
            Ok(good_reply())
        })
        .unwrap_err();
        assert_eq!(err, "Dibatalkan");
        assert!(!asked);
    }

    #[test]
    fn save_keeps_user_text_and_clamps_the_selection() {
        let (_dir, store, ws, id) = setup(true);
        let mut o: CaptionOption = serde_json::from_value(option("ok")).unwrap();
        o.title = "x".repeat(150); // over the limit: shown in red, not rejected
        let saved = save(
            &store,
            &ws,
            &id,
            CaptionFile {
                options: vec![o],
                chosen: 9,
            },
        )
        .unwrap();
        assert_eq!(saved.chosen, 0);
        assert_eq!(saved.options[0].title.chars().count(), 150);
        assert!(
            save(
                &store,
                &ws,
                &id,
                CaptionFile {
                    options: vec![],
                    chosen: 0
                }
            )
            .is_err()
        );
    }

    /// Real Claude. Run: cargo test live_caption -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_caption_roundtrip() {
        let (_dir, store, ws, id) = setup(true);
        run(&store, &ws, &id, &ctx(), None, "").unwrap();
        let file: CaptionFile =
            Store::read_json(&store.project_dir(&ws, &id).unwrap().join(FILE)).unwrap();
        for o in &file.options {
            println!(
                "[{}] {}\n  hook: {}\n  {}\n  {:?}\n",
                o.style, o.title, o.hook, o.description, o.hashtags
            );
        }
        assert_eq!(file.options.len(), 3);
    }
}
