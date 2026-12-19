//! Step 1: turn the project's prompt into a list of scenes (narration.json).

use crate::claude;
use crate::jobs::JobCtx;
use crate::model::{Actor, Aspect, Line, NARRATOR, NarrationStyle, Scene, Workspace};
use crate::store::Store;
use crate::styles;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FILE: &str = "narration.json";

const SYSTEM: &str = "Kamu penulis naskah video edukasi. Ikuti aturan dari pengguna dengan tepat. \
Pecah materi menjadi adegan berurutan; tiap adegan punya judul pendek, narasi yang dibacakan \
apa adanya, dan arahan visual singkat. Narasi hanya berisi kalimat yang diucapkan (tanpa tanda \
kurung, nomor adegan, atau catatan). Balas hanya dengan data sesuai skema.";

const SCHEMA: &str = r#"{"type":"object","properties":{"scenes":{"type":"array","minItems":1,"items":{"type":"object","properties":{"title":{"type":"string"},"narration":{"type":"string"},"visual":{"type":"string"}},"required":["title","narration","visual"]}}},"required":["scenes"]}"#;

/// The conversation form: every scene is a list of spoken lines, each with its speaker.
const DIALOGUE_SCHEMA: &str = r#"{"type":"object","properties":{"scenes":{"type":"array","minItems":1,"items":{"type":"object","properties":{"title":{"type":"string"},"lines":{"type":"array","minItems":1,"items":{"type":"object","properties":{"speaker":{"type":"string"},"text":{"type":"string"}},"required":["speaker","text"]}},"visual":{"type":"string"}},"required":["title","lines","visual"]}}},"required":["scenes"]}"#;

/// At most this many actors besides the narrator in one video, so each keeps a clear voice.
pub const MAX_SPEAKERS: usize = 6;

/// Asks for a conversation and lists the workspace's actors, so a series keeps its cast.
pub fn dialogue_block(actors: &[Actor]) -> String {
    let mut block = format!(
        "\n\nBENTUK NASKAH: PERCAKAPAN\n\
         Tulis tiap adegan sebagai percakapan antar tokoh di kolom \"lines\": tiap baris berisi nama \
         pembicara (\"speaker\") dan kalimat yang diucapkannya apa adanya (\"text\"). Tokoh saling \
         menjawab dengan wajar, dan materinya tetap tersampaikan lengkap lewat percakapan. Pakai \
         \"{NARRATOR}\" sebagai pembicara untuk kalimat yang dibacakan narator (pembuka, penghubung). \
         Tulis nama tiap tokoh persis sama di seluruh naskah, paling banyak {MAX_SPEAKERS} tokoh selain \
         {NARRATOR}. Kalimat hanya berisi yang diucapkan, tanpa nama di depannya dan tanpa arahan \
         panggung dalam kurung."
    );
    if !actors.is_empty() {
        block.push_str(
            "\n\nAktor yang sudah ada di workspace ini. Bila cocok dengan cerita, pakai mereka dengan \
             nama yang persis sama dan sesuai kepribadiannya; tokoh baru boleh ditambahkan:",
        );
        for a in actors {
            let about = if a.personality.is_empty() {
                &a.appearance
            } else {
                &a.personality
            };
            block.push_str(&format!("\n- {}: {}", a.name, about.replace('\n', " ")));
        }
    }
    block
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NarrationFile {
    pub scenes: Vec<Scene>,
    /// Set when the narration is a kids song (the scenes are its parts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub song: Option<crate::song::SongInfo>,
}

/// The "Cerita santai" narration style, picked per project: modeled on 3D explainer Shorts
/// such as "bikin kost 500 pintu": a hook, "kamu" doing the work, a chain of problem then fix,
/// very short spoken sentences for the word-by-word captions, and a big finish with one
/// question. The workspace's own narration rules come after it and win where they disagree.
pub const GAYA_CERITA: &str = "GAYA BERCERITA (dipilih untuk project ini; bila bertentangan, ATURAN \
NARASI di bawah yang dipakai):\n\
- Kalimat pertama adalah kail: tantangan atau angka besar yang bikin penasaran, langsung ke \
inti. Contoh: \"Bikin kost 500 kamar. Cara paling gampang?\" Tanpa salam, tanpa \"halo \
teman-teman\", tanpa \"di video ini kita akan\".\n\
- Penonton jadi pelakunya: sapa dengan \"kamu\" (\"Jadi kamu tanam tiang pancang.\"). Bila topiknya \
bukan membangun sesuatu, tetap ceritakan sebagai proses yang dijalani atau dibuat tahap demi tahap.\n\
- Alurnya rantai masalah lalu solusi: cara paling gampang dulu, lalu \"Tapi ...\" masalahnya \
(\"Kalau cuma ditanam, miring.\"), lalu \"Jadi ...\", \"Terus ...\", \"Baru ...\" solusinya. Tiap \
solusi memunculkan masalah berikutnya sampai hasilnya jadi.\n\
- Bahasa lisan santai sehari-hari, seperti ngobrol (boleh \"bikin\", \"ngelilingin\", \
\"disembunyiin\", \"nggak\"). Istilah teknis tetap disebut dengan benar dan langsung dijelaskan \
dalam beberapa kata.\n\
- Kalimat sangat pendek, kebanyakan 2 sampai 8 kata, satu gagasan per kalimat. Potongan kalimat \
boleh (\"Gerah.\" \"Ratusan ton.\"). Hindari kalimat panjang dan anak kalimat bertumpuk, karena \
teksnya muncul kata demi kata di layar. Pakai titik dan tanda tanya supaya jeda suaranya wajar.\n\
- Isi dengan detail konkret yang bisa digambar dan angka yang masuk akal (jumlah, ukuran, berat), \
bukan penjelasan umum.\n\
- Satu tahap per adegan, 1 sampai 5 kalimat, dan kolom \"visual\" menunjukkan tahap itu di dunia 3D.\n\
- Tutup dengan hasil akhir yang besar (\"Selamat. Kost 500 pintu. Paling mewah sekota!\") lalu \
satu pertanyaan pendek ke penonton (\"Apa lagi?\") supaya mereka berkomentar.";

/// Shorts are watched to the end only when they stay short.
pub const PANJANG_SHORTS: &str = "Video ini Shorts vertikal 9:16: total narasi paling lama 3 menit \
(paling banyak sekitar 400 kata), lebih pendek lebih baik.";

/// The text sent to the AI. User text is copied verbatim.
pub fn build_input(w: &Workspace, prompt: &str, gaya: NarrationStyle) -> String {
    // The writer learns which look the scene descriptions are for (no "foto" in a 3D video).
    let style = format!("\nGaya animasi: {} - {}", styles::NAME, styles::SUMMARY);
    // A conversation keeps its own form (dialogue_block); the storytelling style is for one narrator.
    let mut telling = String::new();
    if !w.dialogue && gaya == NarrationStyle::Cerita {
        telling.push_str(GAYA_CERITA);
        if w.aspect == Aspect::Portrait {
            telling.push('\n');
            telling.push_str(PANJANG_SHORTS);
        }
        telling.push_str("\n\n");
    }
    format!(
        "Bahasa narasi: {}\n\n{telling}ATURAN NARASI:\n{}\n\nATURAN VISUAL (untuk kolom \"visual\"):\n{}{style}\n\nPERMINTAAN:\n{}\n",
        w.language, w.narration_rules, w.visual_rules, prompt
    )
}

/// Cleans the lines of one scene: trimmed, the narrator always spelled [`NARRATOR`], no blank text.
fn clean_lines(lines: &mut Vec<Line>, scene: usize) -> Result<(), String> {
    for line in lines.iter_mut() {
        line.speaker = line.speaker.trim().trim_end_matches(':').trim().to_string();
        line.text = line.text.trim().to_string();
        if line.speaker.is_empty() || line.is_narrator() {
            line.speaker = NARRATOR.to_string();
        }
    }
    lines.retain(|l| !l.text.is_empty());
    if lines.is_empty() {
        return Err(format!("Percakapan adegan {scene} kosong"));
    }
    Ok(())
}

/// "Name: text" per line: what the steps that only read text see of a conversation.
pub fn lines_as_text(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|l| format!("{}: {}", l.speaker, l.text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The actors that speak, in order of their first line, each once (the narrator is not one).
pub fn speakers(scenes: &[Scene]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in scenes.iter().flat_map(|s| &s.lines) {
        if !line.is_narrator() && !names.iter().any(|n| n.eq_ignore_ascii_case(&line.speaker)) {
            names.push(line.speaker.clone());
        }
    }
    names
}

/// Validates the AI's answer: at least one scene, every narration non-blank. A scene with
/// `lines` (a conversation) gets its narration written from them.
pub fn parse_scenes(v: Value) -> Result<Vec<Scene>, String> {
    let list = v
        .get("scenes")
        .ok_or("Balasan AI tidak berisi daftar adegan")?;
    let mut scenes: Vec<Scene> = serde_json::from_value(with_blank_narration(list))
        .map_err(|e| format!("Format adegan dari AI salah: {e}"))?;
    if scenes.is_empty() {
        return Err("AI tidak menghasilkan adegan".to_string());
    }
    // The narration is optional in the conversation schema.
    for scene in list.as_array().into_iter().flatten() {
        if scene.get("narration").is_none() && scene.get("lines").is_none() {
            return Err("Adegan dari AI tidak berisi narasi".to_string());
        }
    }
    for (i, scene) in scenes.iter_mut().enumerate() {
        scene.title = scene.title.trim().to_string();
        if !scene.lines.is_empty() {
            clean_lines(&mut scene.lines, i + 1)?;
            scene.narration = lines_as_text(&scene.lines);
        }
        scene.narration = scene.narration.trim().to_string();
        scene.visual = scene.visual.trim().to_string();
        if scene.narration.is_empty() {
            return Err(format!("Narasi adegan {} kosong", i + 1));
        }
    }
    Ok(scenes)
}

/// The conversation schema has no `narration`; fill a blank one so the scenes deserialize.
fn with_blank_narration(list: &Value) -> Value {
    let mut list = list.clone();
    if let Some(items) = list.as_array_mut() {
        for item in items {
            if let Some(obj) = item.as_object_mut() {
                obj.entry("narration")
                    .or_insert(Value::String(String::new()));
            }
        }
    }
    list
}

/// Same as [`run`], with the AI call injected so tests never reach the real CLI.
/// `ask` gets the input and whether the conversation schema is wanted.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    ask: impl FnOnce(&str, bool) -> Result<Value, String>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let project = store.load_project(ws, id)?;
    if project.prompt.trim().is_empty() {
        return Err("Prompt masih kosong".to_string());
    }

    (ctx.progress)(0.05, "Meminta narasi dari Claude…");
    // A kids project writes a song (song.rs); the storytelling style is never for it.
    let gaya = if project.for_kids {
        NarrationStyle::Biasa
    } else {
        project.narration_style
    };
    let mut input = build_input(&workspace, &project.prompt, gaya);
    if workspace.dialogue {
        input.push_str(&dialogue_block(&crate::actors::load(store, ws)?));
    }
    let reply = ask(&input, workspace.dialogue)?;
    let scenes = parse_scenes(reply)?;
    if workspace.dialogue {
        if scenes.iter().any(|s| s.lines.is_empty()) {
            return Err("AI tidak menulis percakapan. Coba buat narasi lagi.".to_string());
        }
        let count = speakers(&scenes).len();
        if count > MAX_SPEAKERS {
            return Err(format!(
                "Naskah memakai {count} tokoh, paling banyak {MAX_SPEAKERS}. Coba buat narasi lagi."
            ));
        }
    }

    (ctx.progress)(0.95, "Menyimpan narasi");
    let path = store.project_dir(ws, id)?.join(FILE);
    Store::write_json(&path, &NarrationFile { scenes, song: None })?;
    (ctx.progress)(1.0, "Narasi selesai");
    Ok(())
}

pub fn run(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    claude_model: Option<&str>,
    learned: &str,
) -> Result<(), String> {
    run_with(store, ws, id, ctx, |input, dialogue| {
        claude::ask(
            SYSTEM,
            &format!("{input}{learned}"),
            if dialogue { DIALOGUE_SCHEMA } else { SCHEMA },
            claude_model,
            &ctx.cancel,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, StepStatus};
    use serde_json::json;
    use std::cell::Cell;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn workspace(rules: &str) -> Workspace {
        Workspace {
            id: String::new(),
            name: "IPA".to_string(),
            narration_rules: rules.to_string(),
            visual_rules: "gaya datar dan bersih".to_string(),
            caption_rules: String::new(),
            language: "Indonesia".to_string(),
            aspect: Aspect::Landscape,
            voice_id: String::new(),
            dialogue: false,
        }
    }

    fn ctx() -> JobCtx {
        JobCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        }
    }

    /// A store with one workspace and one project whose prompt is `prompt`.
    fn setup(prompt: &str) -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store
            .save_workspace(workspace("Gunakan bahasa santai"))
            .unwrap();
        let mut p = store.create_project(&ws.id, "Fotosintesis").unwrap();
        p.prompt = prompt.to_string();
        store.save_project(&ws.id, &p).unwrap();
        (dir, store, ws.id, p.id)
    }

    fn two_scenes() -> serde_json::Value {
        json!({"scenes": [
            {"title": "Pembuka", "narration": "Halo semua.", "visual": "judul besar"},
            {"title": "Isi", "narration": "Tumbuhan membuat makanan.", "visual": "diagram daun"}
        ]})
    }

    /// Calls the real Claude CLI once. Run by hand: `cargo test live_ -- --ignored`.
    #[test]
    #[ignore = "memanggil Claude sungguhan"]
    fn live_narration_roundtrip() {
        let (_dir, store, ws, id) = setup("Jelaskan apa itu fotosintesis dalam dua adegan pendek.");
        run(&store, &ws, &id, &ctx(), None, "").unwrap();
        let path = store.project_dir(&ws, &id).unwrap().join(FILE);
        let saved: NarrationFile = Store::read_json(&path).unwrap();
        println!("{} adegan: {:?}", saved.scenes.len(), saved.scenes);
        assert!(!saved.scenes.is_empty());
    }

    #[test]
    fn build_input_keeps_text_verbatim() {
        let rules = "Jangan pakai \"kutip\"\n`kode` %PATH% $(x) 'a' \\n";
        let input = build_input(
            &workspace(rules),
            "Jelaskan \"sel\"\ndan `atom`",
            NarrationStyle::Biasa,
        );
        assert!(input.contains(rules), "rules changed: {input}");
        assert!(input.contains("Jelaskan \"sel\"\ndan `atom`"));
        assert!(input.contains("Indonesia"));
        assert!(input.contains("gaya datar dan bersih"));
    }

    #[test]
    fn narration_input_mentions_the_3d_style() {
        let input = build_input(&workspace("aturan"), "minta", NarrationStyle::Biasa);
        assert!(input.contains(&format!(
            "Gaya animasi: {} - {}",
            crate::styles::NAME,
            crate::styles::SUMMARY
        )));
    }

    #[test]
    fn plain_narration_asks_for_the_storytelling_style_before_the_user_rules() {
        let input = build_input(
            &workspace("Penonton anak SMA"),
            "Bikin bendungan",
            NarrationStyle::Cerita,
        );
        let style = input.find(GAYA_CERITA).expect("style block missing");
        let rules = input.find("ATURAN NARASI:\nPenonton anak SMA").unwrap();
        assert!(
            style < rules,
            "user rules must come after the app's style: {input}"
        );
        assert!(input.contains("\"kamu\""));
        assert!(input.contains("kail"));
    }

    #[test]
    fn the_usual_style_keeps_the_input_as_before() {
        let mut w = workspace("aturan");
        w.aspect = Aspect::Portrait;
        let input = build_input(&w, "minta", NarrationStyle::Biasa);
        assert!(!input.contains("GAYA BERCERITA"));
        assert!(!input.contains(PANJANG_SHORTS));
        assert!(input.starts_with("Bahasa narasi: Indonesia\n\nATURAN NARASI:\naturan"));
    }

    #[test]
    fn run_uses_the_style_picked_for_the_project() {
        let (_dir, store, ws, id) = setup("Bikin bendungan");
        let mut p = store.load_project(&ws, &id).unwrap();
        assert_eq!(p.narration_style, NarrationStyle::Biasa);
        run_with(&store, &ws, &id, &ctx(), |input, _| {
            assert!(!input.contains("GAYA BERCERITA"));
            Ok(two_scenes())
        })
        .unwrap();
        p.narration_style = NarrationStyle::Cerita;
        store.save_project(&ws, &p).unwrap();
        run_with(&store, &ws, &id, &ctx(), |input, _| {
            assert!(input.contains(GAYA_CERITA));
            Ok(two_scenes())
        })
        .unwrap();
    }

    #[test]
    fn a_kids_project_never_gets_the_storytelling_style() {
        let (_dir, store, ws, id) = setup("Lagu berhitung");
        let mut p = store.load_project(&ws, &id).unwrap();
        p.narration_style = NarrationStyle::Cerita;
        p.for_kids = true;
        store.save_project(&ws, &p).unwrap();
        run_with(&store, &ws, &id, &ctx(), |input, _| {
            assert!(!input.contains("GAYA BERCERITA"));
            Ok(two_scenes())
        })
        .unwrap();
    }

    #[test]
    fn only_shorts_get_the_three_minute_limit() {
        let mut w = workspace("aturan");
        assert!(!build_input(&w, "minta", NarrationStyle::Cerita).contains(PANJANG_SHORTS));
        w.aspect = Aspect::Portrait;
        assert!(build_input(&w, "minta", NarrationStyle::Cerita).contains(PANJANG_SHORTS));
    }

    #[test]
    fn a_conversation_keeps_its_own_form_without_the_storytelling_style() {
        let mut w = workspace("aturan");
        w.dialogue = true;
        w.aspect = Aspect::Portrait;
        let input = build_input(&w, "minta", NarrationStyle::Cerita);
        assert!(!input.contains("GAYA BERCERITA"));
        assert!(!input.contains(PANJANG_SHORTS));
    }

    #[test]
    fn parse_scenes_reads_scenes() {
        let scenes = parse_scenes(two_scenes()).unwrap();
        assert_eq!(scenes.len(), 2);
        assert_eq!(scenes[1].title, "Isi");
        assert_eq!(scenes[1].visual, "diagram daun");
    }

    #[test]
    fn rejects_empty_scenes() {
        assert!(parse_scenes(json!({"scenes": []})).is_err());
        assert!(parse_scenes(json!({})).is_err());
        assert!(parse_scenes(json!({"scenes": "x"})).is_err());
    }

    #[test]
    fn rejects_blank_narration() {
        let v = json!({"scenes": [{"title": "A", "narration": "   \n", "visual": "v"}]});
        assert!(parse_scenes(v).is_err());
    }

    #[test]
    fn run_writes_narration_file() {
        let (_dir, store, ws, id) = setup("Jelaskan fotosintesis");
        run_with(&store, &ws, &id, &ctx(), |input, _| {
            assert!(input.contains("Jelaskan fotosintesis"));
            Ok(two_scenes())
        })
        .unwrap();
        let path = store.project_dir(&ws, &id).unwrap().join(FILE);
        let saved: NarrationFile = Store::read_json(&path).unwrap();
        assert_eq!(saved.scenes.len(), 2);
    }

    #[test]
    fn run_keeps_previous_result_when_ai_returns_no_scenes() {
        let (_dir, store, ws, id) = setup("Jelaskan fotosintesis");
        run_with(&store, &ws, &id, &ctx(), |_, _| Ok(two_scenes())).unwrap();

        let err = run_with(&store, &ws, &id, &ctx(), |_, _| Ok(json!({"scenes": []}))).unwrap_err();
        assert!(!err.is_empty());
        let path = store.project_dir(&ws, &id).unwrap().join(FILE);
        let saved: NarrationFile = Store::read_json(&path).unwrap();
        assert_eq!(saved.scenes.len(), 2, "old narration must survive");
    }

    #[test]
    fn run_does_not_call_ai_when_prompt_is_blank() {
        let (_dir, store, ws, id) = setup("   ");
        let called = Cell::new(false);
        let err = run_with(&store, &ws, &id, &ctx(), |_, _| {
            called.set(true);
            Ok(two_scenes())
        })
        .unwrap_err();
        assert!(err.contains("Prompt"), "got {err:?}");
        assert!(!called.get());
        assert_eq!(
            store.load_project(&ws, &id).unwrap().steps.narration.status,
            StepStatus::Empty
        );
    }

    #[test]
    fn run_passes_ai_failure_through() {
        let (_dir, store, ws, id) = setup("x");
        let err = run_with(&store, &ws, &id, &ctx(), |_, _| {
            Err("Not logged in".to_string())
        })
        .unwrap_err();
        assert_eq!(err, "Not logged in");
    }

    fn dialogue_reply() -> serde_json::Value {
        json!({"scenes": [
            {"title": "Pembuka", "visual": "kelas", "lines": [
                {"speaker": "narator", "text": "Di sebuah kelas."},
                {"speaker": "Raka:", "text": "Halo semua!"},
                {"speaker": "Ilsa", "text": "  Siapa kamu?  "},
                {"speaker": "Raka", "text": "   "}
            ]},
            {"title": "Isi", "visual": "api", "lines": [
                {"speaker": "Ilsa", "text": "Itu sihir?"},
                {"speaker": "Marwa", "text": "Bukan."}
            ]}
        ]})
    }

    #[test]
    fn a_conversation_gets_its_narration_from_the_lines() {
        let scenes = parse_scenes(dialogue_reply()).unwrap();
        assert_eq!(scenes[0].lines.len(), 3, "blank lines are dropped");
        assert_eq!(scenes[0].lines[0].speaker, NARRATOR);
        assert_eq!(scenes[0].lines[1].speaker, "Raka");
        assert_eq!(
            scenes[0].narration,
            "Narator: Di sebuah kelas.\nRaka: Halo semua!\nIlsa: Siapa kamu?"
        );
        assert_eq!(speakers(&scenes), vec!["Raka", "Ilsa", "Marwa"]);
    }

    #[test]
    fn a_scene_with_only_blank_lines_is_refused() {
        let v = json!({"scenes": [{"title": "A", "visual": "v", "lines": [{"speaker": "A", "text": " "}]}]});
        assert!(parse_scenes(v).unwrap_err().contains("kosong"));
    }

    #[test]
    fn dialogue_workspace_asks_for_a_conversation_and_names_its_actors() {
        let (_dir, store, ws, id) = setup("Jelaskan api");
        let mut w = store.load_workspace(&ws).unwrap();
        w.dialogue = true;
        store.save_workspace(w).unwrap();
        let raka = crate::model::Actor {
            id: String::new(),
            name: "Raka".into(),
            appearance: "guru muda".into(),
            personality: "sabar dan lucu".into(),
            voice_id: String::new(),
            voice_title: String::new(),
        };
        crate::actors::upsert(&store, &ws, raka).unwrap();
        run_with(&store, &ws, &id, &ctx(), |input, dialogue| {
            assert!(dialogue);
            assert!(input.contains("PERCAKAPAN"));
            assert!(input.contains("- Raka: sabar dan lucu"));
            Ok(dialogue_reply())
        })
        .unwrap();
        let saved: NarrationFile =
            Store::read_json(&store.project_dir(&ws, &id).unwrap().join(FILE)).unwrap();
        assert_eq!(saved.scenes[1].lines[1].speaker, "Marwa");
    }

    #[test]
    fn dialogue_workspace_refuses_a_plain_narration() {
        let (_dir, store, ws, id) = setup("Jelaskan api");
        let mut w = store.load_workspace(&ws).unwrap();
        w.dialogue = true;
        store.save_workspace(w).unwrap();
        let err = run_with(&store, &ws, &id, &ctx(), |_, _| Ok(two_scenes())).unwrap_err();
        assert!(err.contains("percakapan"), "got {err}");
    }

    #[test]
    fn plain_workspace_keeps_the_old_input_and_schema() {
        let (_dir, store, ws, id) = setup("Jelaskan api");
        run_with(&store, &ws, &id, &ctx(), |input, dialogue| {
            assert!(!dialogue);
            assert!(!input.contains("PERCAKAPAN"));
            Ok(two_scenes())
        })
        .unwrap();
    }
}
