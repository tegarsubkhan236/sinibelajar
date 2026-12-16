//! Step 1: turn the project's prompt into a list of scenes (narration.json).

use crate::claude;
use crate::jobs::JobCtx;
use crate::model::{Scene, Workspace};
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

#[derive(Debug, Serialize, Deserialize)]
pub struct NarrationFile {
    pub scenes: Vec<Scene>,
}

/// The text sent to the AI. User text is copied verbatim.
pub fn build_input(w: &Workspace, prompt: &str) -> String {
    // Presets tell the writer which look the scene descriptions are for (no "foto" in a flat video).
    let style = styles::find(&w.animation_style)
        .map(|s| format!("\nGaya animasi: {} - {}", s.name, s.summary))
        .unwrap_or_default();
    format!(
        "Bahasa narasi: {}\n\nATURAN NARASI:\n{}\n\nATURAN VISUAL (untuk kolom \"visual\"):\n{}{style}\n\nPERMINTAAN:\n{}\n",
        w.language, w.narration_rules, w.visual_rules, prompt
    )
}

/// Validates the AI's answer: at least one scene, every narration non-blank.
pub fn parse_scenes(v: Value) -> Result<Vec<Scene>, String> {
    let list = v
        .get("scenes")
        .ok_or("Balasan AI tidak berisi daftar adegan")?;
    let mut scenes: Vec<Scene> = serde_json::from_value(list.clone())
        .map_err(|e| format!("Format adegan dari AI salah: {e}"))?;
    if scenes.is_empty() {
        return Err("AI tidak menghasilkan adegan".to_string());
    }
    for (i, scene) in scenes.iter_mut().enumerate() {
        scene.title = scene.title.trim().to_string();
        scene.narration = scene.narration.trim().to_string();
        scene.visual = scene.visual.trim().to_string();
        if scene.narration.is_empty() {
            return Err(format!("Narasi adegan {} kosong", i + 1));
        }
    }
    Ok(scenes)
}

/// Same as [`run`], with the AI call injected so tests never reach the real CLI.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    ask: impl FnOnce(&str) -> Result<Value, String>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let project = store.load_project(ws, id)?;
    if project.prompt.trim().is_empty() {
        return Err("Prompt masih kosong".to_string());
    }

    (ctx.progress)(0.05, "Meminta narasi dari Claude…");
    let reply = ask(&build_input(&workspace, &project.prompt))?;
    let scenes = parse_scenes(reply)?;

    (ctx.progress)(0.95, "Menyimpan narasi");
    let path = store.project_dir(ws, id)?.join(FILE);
    Store::write_json(&path, &NarrationFile { scenes })?;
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
            animation_style: "custom".to_string(),
            video_engine: "remotion".to_string(),
            lemo_style: String::new(),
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
        let input = build_input(&workspace(rules), "Jelaskan \"sel\"\ndan `atom`");
        assert!(input.contains(rules), "rules changed: {input}");
        assert!(input.contains("Jelaskan \"sel\"\ndan `atom`"));
        assert!(input.contains("Indonesia"));
        assert!(input.contains("gaya datar dan bersih"));
    }

    #[test]
    fn narration_input_mentions_the_style_for_presets_only() {
        let custom = build_input(&workspace("aturan"), "minta");
        assert!(!custom.contains("Gaya animasi"));
        let mut w = workspace("aturan");
        w.animation_style = "notebook".to_string();
        let input = build_input(&w, "minta");
        let style = crate::styles::find("notebook").unwrap();
        assert!(input.contains(&format!("Gaya animasi: {} - {}", style.name, style.summary)));
        assert!(input.contains("gaya datar dan bersih"));
        w.animation_style = "hilang".to_string();
        assert_eq!(build_input(&w, "minta"), custom);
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
        run_with(&store, &ws, &id, &ctx(), |input| {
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
        run_with(&store, &ws, &id, &ctx(), |_| Ok(two_scenes())).unwrap();

        let err = run_with(&store, &ws, &id, &ctx(), |_| Ok(json!({"scenes": []}))).unwrap_err();
        assert!(!err.is_empty());
        let path = store.project_dir(&ws, &id).unwrap().join(FILE);
        let saved: NarrationFile = Store::read_json(&path).unwrap();
        assert_eq!(saved.scenes.len(), 2, "old narration must survive");
    }

    #[test]
    fn run_does_not_call_ai_when_prompt_is_blank() {
        let (_dir, store, ws, id) = setup("   ");
        let called = Cell::new(false);
        let err = run_with(&store, &ws, &id, &ctx(), |_| {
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
        let err = run_with(&store, &ws, &id, &ctx(), |_| {
            Err("Not logged in".to_string())
        })
        .unwrap_err();
        assert_eq!(err, "Not logged in");
    }
}
