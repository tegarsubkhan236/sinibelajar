//! Step 2: one Fish Audio mp3 per scene, plus audio.json with each file's duration.
//! Files are named by a hash of (model, voice, text), so unchanged scenes are reused
//! and a failed run never damages the previous result.

use crate::combine;
use crate::fish;
use crate::jobs::JobCtx;
use crate::model::AudioTrack;
use crate::narration::{self, NarrationFile};
use crate::secrets;
use crate::store::Store;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;

pub const AUDIO_DIR: &str = "audio";
pub const AUDIO_FILE: &str = "audio.json";

/// `scene-01-1a2b3c4d.mp3`: scene number plus 8 hex digits of the content hash.
pub fn audio_name(index: usize, text: &str, voice_id: &str, model: &str) -> String {
    let digest = Sha256::digest(format!("{model}\0{voice_id}\0{text}").as_bytes());
    let hash: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("scene-{:02}-{hash}.mp3", index + 1)
}

/// Same as [`run`], with synthesis and duration probing injected so tests need
/// neither Fish Audio nor ffprobe.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    model: &str,
    synth: impl Fn(&str, &str) -> Result<Vec<u8>, String>,
    probe: impl Fn(&Path) -> Result<f64, String>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let dir = store.project_dir(ws, id)?;
    let scenes = Store::read_json::<NarrationFile>(&dir.join(narration::FILE))
        .map_err(|_| "Narasi belum dibuat. Buat narasi dulu.".to_string())?
        .scenes;
    let audio_dir = dir.join(AUDIO_DIR);
    fs::create_dir_all(&audio_dir).map_err(|e| format!("Gagal membuat folder audio: {e}"))?;

    let total = scenes.len();
    let mut tracks = Vec::with_capacity(total);
    for (i, scene) in scenes.iter().enumerate() {
        if ctx.cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        let name = audio_name(i, &scene.narration, &workspace.voice_id, model);
        let path = audio_dir.join(&name);
        if path.is_file() {
            (ctx.progress)(
                i as f32 / total as f32,
                &format!("Adegan {} sudah ada", i + 1),
            );
        } else {
            (ctx.progress)(
                i as f32 / total as f32,
                &format!("Membuat suara adegan {} dari {total}", i + 1),
            );
            let bytes = synth(&scene.narration, &workspace.voice_id)?;
            if bytes.is_empty() {
                return Err(format!(
                    "Fish Audio mengirim audio kosong untuk adegan {}",
                    i + 1
                ));
            }
            let tmp = path.with_extension("mp3.tmp");
            fs::write(&tmp, bytes).map_err(|e| format!("Gagal menyimpan audio: {e}"))?;
            fs::rename(&tmp, &path).map_err(|e| format!("Gagal menyimpan audio: {e}"))?;
        }
        tracks.push(AudioTrack {
            file: name,
            duration_secs: probe(&path)?,
        });
    }

    Store::write_json(&dir.join(AUDIO_FILE), &tracks)?;

    // Only now that the new manifest is in place, drop files nothing refers to.
    let keep: HashSet<&str> = tracks.iter().map(|t| t.file.as_str()).collect();
    if let Ok(entries) = fs::read_dir(&audio_dir) {
        for entry in entries.flatten() {
            if !keep.contains(entry.file_name().to_string_lossy().as_ref()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    (ctx.progress)(1.0, "Suara selesai");
    Ok(())
}

pub fn run(store: &Store, ws: &str, id: &str, ctx: &JobCtx, model: &str) -> Result<(), String> {
    let key = secrets::get_fish_key()?
        .ok_or("API key Fish Audio belum diisi. Isi di Pengaturan.".to_string())?;
    run_with(
        store,
        ws,
        id,
        ctx,
        model,
        |text, voice| fish::synthesize(&key, model, text, voice),
        combine::probe_duration,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, Scene, Workspace};
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn ctx_with(cancel: Arc<AtomicBool>) -> JobCtx {
        JobCtx {
            cancel,
            progress: Box::new(|_, _| {}),
        }
    }

    fn ctx() -> JobCtx {
        ctx_with(Arc::new(AtomicBool::new(false)))
    }

    fn scene(text: &str) -> Scene {
        Scene {
            title: "T".to_string(),
            narration: text.to_string(),
            visual: "v".to_string(),
        }
    }

    fn write_narration(store: &Store, ws: &str, id: &str, texts: &[&str]) {
        let file = NarrationFile {
            scenes: texts.iter().map(|t| scene(t)).collect(),
        };
        let path = store.project_dir(ws, id).unwrap().join(narration::FILE);
        Store::write_json(&path, &file).unwrap();
    }

    fn setup(texts: &[&str]) -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store
            .save_workspace(Workspace {
                id: String::new(),
                name: "W".to_string(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".to_string(),
                aspect: Aspect::Landscape,
                voice_id: "v1".to_string(),
                animation_style: "custom".to_string(),
                video_engine: "remotion".to_string(),
                lemo_style: String::new(),
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        write_narration(&store, &ws.id, &p.id, texts);
        (dir, store, ws.id, p.id)
    }

    fn ok_synth(_: &str, _: &str) -> Result<Vec<u8>, String> {
        Ok(b"mp3".to_vec())
    }

    fn probe(_: &std::path::Path) -> Result<f64, String> {
        Ok(1.5)
    }

    fn manifest(store: &Store, ws: &str, id: &str) -> Vec<AudioTrack> {
        Store::read_json(&store.project_dir(ws, id).unwrap().join(AUDIO_FILE)).unwrap()
    }

    fn audio_files(store: &Store, ws: &str, id: &str) -> Vec<String> {
        let dir = store.project_dir(ws, id).unwrap().join(AUDIO_DIR);
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn name_changes_with_text_voice_and_model() {
        let a = audio_name(0, "halo", "v1", "s3-pro");
        assert!(a.starts_with("scene-01-") && a.ends_with(".mp3"), "got {a}");
        assert_eq!(a, audio_name(0, "halo", "v1", "s3-pro"));
        assert_ne!(a, audio_name(0, "halo!", "v1", "s3-pro"));
        assert_ne!(a, audio_name(0, "halo", "v2", "s3-pro"));
        assert_ne!(a, audio_name(0, "halo", "v1", "s2.1-pro"));
        assert!(audio_name(11, "x", "", "m").starts_with("scene-12-"));
    }

    #[test]
    fn run_writes_audio_files_and_manifest() {
        let (_dir, store, ws, id) = setup(&["Satu.", "Dua."]);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe).unwrap();
        let tracks = manifest(&store, &ws, &id);
        assert_eq!(tracks.len(), 2);
        assert!(tracks[0].file.starts_with("scene-01-"));
        assert!(tracks[1].file.starts_with("scene-02-"));
        assert_eq!(tracks[0].duration_secs, 1.5);
        assert_eq!(audio_files(&store, &ws, &id).len(), 2);
    }

    #[test]
    fn run_sends_scene_text_and_workspace_voice() {
        let (_dir, store, ws, id) = setup(&["Satu.", "Dua."]);
        let calls = RefCell::new(Vec::new());
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "s3-pro",
            |t, v| {
                calls.borrow_mut().push((t.to_string(), v.to_string()));
                Ok(b"mp3".to_vec())
            },
            probe,
        )
        .unwrap();
        assert_eq!(
            *calls.borrow(),
            vec![
                ("Satu.".to_string(), "v1".to_string()),
                ("Dua.".to_string(), "v1".to_string())
            ]
        );
    }

    #[test]
    fn scenes_already_made_are_not_requested_again() {
        let (_dir, store, ws, id) = setup(&["Satu.", "Dua."]);
        let calls = Cell::new(0);
        let synth = |_: &str, _: &str| {
            calls.set(calls.get() + 1);
            Ok(b"mp3".to_vec())
        };
        run_with(&store, &ws, &id, &ctx(), "s3-pro", synth, probe).unwrap();
        assert_eq!(calls.get(), 2);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", synth, probe).unwrap();
        assert_eq!(calls.get(), 2, "second run must reuse both files");
    }

    #[test]
    fn failure_keeps_previous_manifest_and_finished_scenes() {
        let (_dir, store, ws, id) = setup(&["Satu.", "Dua."]);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe).unwrap();
        let before = manifest(&store, &ws, &id);

        write_narration(&store, &ws, &id, &["Satu.", "Dua diubah."]);
        let err = run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "s3-pro",
            |_, _| Err("Saldo habis".to_string()),
            probe,
        )
        .unwrap_err();
        assert_eq!(err, "Saldo habis");
        assert_eq!(manifest(&store, &ws, &id), before);
        for track in &before {
            assert!(audio_files(&store, &ws, &id).contains(&track.file));
        }
    }

    #[test]
    fn success_removes_files_no_longer_used() {
        let (_dir, store, ws, id) = setup(&["Satu.", "Dua."]);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe).unwrap();
        let old = manifest(&store, &ws, &id);

        write_narration(&store, &ws, &id, &["Satu.", "Dua diubah."]);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe).unwrap();
        let now = manifest(&store, &ws, &id);
        assert_eq!(now[0].file, old[0].file);
        assert_ne!(now[1].file, old[1].file);
        assert_eq!(audio_files(&store, &ws, &id).len(), 2);
        assert!(!audio_files(&store, &ws, &id).contains(&old[1].file));
    }

    #[test]
    fn requires_narration_first() {
        let (_dir, store, ws, id) = setup(&["x"]);
        let path = store.project_dir(&ws, &id).unwrap().join(narration::FILE);
        std::fs::remove_file(path).unwrap();
        let err = run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe).unwrap_err();
        assert!(err.contains("Narasi"), "got {err:?}");
    }

    #[test]
    fn cancelled_run_requests_nothing() {
        let (_dir, store, ws, id) = setup(&["Satu."]);
        let cancel = Arc::new(AtomicBool::new(false));
        cancel.store(true, Ordering::SeqCst);
        let calls = Cell::new(0);
        let err = run_with(
            &store,
            &ws,
            &id,
            &ctx_with(cancel),
            "s3-pro",
            |_, _| {
                calls.set(calls.get() + 1);
                Ok(b"mp3".to_vec())
            },
            probe,
        )
        .unwrap_err();
        assert_eq!(err, "Dibatalkan");
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn empty_audio_is_an_error() {
        let (_dir, store, ws, id) = setup(&["Satu."]);
        let err = run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "s3-pro",
            |_, _| Ok(Vec::new()),
            probe,
        )
        .unwrap_err();
        assert!(err.contains("kosong"), "got {err:?}");
    }
}
