//! Step 3: one Fish Audio mp3 per scene, plus audio.json with each file's duration.
//! Files are named by a hash of (model, voice, text), so unchanged scenes are reused
//! and a failed run never damages the previous result.
//! A conversation scene is made line by line, each line in its speaker's voice (the narrator
//! uses the workspace voice), and the lines are joined into the scene's file with a short
//! pause between them; audio.json then also says when each line plays.

use crate::combine;
use crate::fish;
use crate::jobs::JobCtx;
use crate::cast;
use crate::model::{AudioTrack, LineTiming, Scene, Workspace};
use crate::narration::{self, NarrationFile};
use crate::secrets;
use crate::store::Store;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

pub const AUDIO_DIR: &str = "audio";
pub const AUDIO_FILE: &str = "audio.json";
/// Silence between two lines of a conversation.
pub const LINE_GAP_SECS: f64 = 0.35;

/// `scene-01-1a2b3c4d.mp3`: scene number plus 8 hex digits of the content hash.
pub fn audio_name(index: usize, text: &str, voice_id: &str, model: &str) -> String {
    let digest = Sha256::digest(format!("{model}\0{voice_id}\0{text}").as_bytes());
    let hash: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("scene-{:02}-{hash}.mp3", index + 1)
}

/// `scene-01-l02-1a2b3c4d.mp3`: one line of a conversation scene.
pub fn line_name(scene: usize, line: usize, text: &str, voice_id: &str, model: &str) -> String {
    let whole = audio_name(scene, text, voice_id, model);
    whole.replacen("scene-", "", 1).split_once('-').map_or(whole.clone(), |(n, hash)| {
        format!("scene-{n}-l{:02}-{hash}", line + 1)
    })
}

/// The voice for each line of a scene: the speaker's actor's voice, the workspace voice for
/// the narrator. An actor without a voice stops the step before anything is paid for.
fn line_voices(w: &Workspace, scene: &Scene, castings: &[cast::Casting]) -> Result<Vec<String>, String> {
    scene
        .lines
        .iter()
        .map(|line| {
            if line.is_narrator() {
                return Ok(w.voice_id.clone());
            }
            let actor = cast::actor_for(castings, &line.speaker).ok_or(format!(
                "Aktor untuk {} belum dipilih. Jalankan langkah Aktor lagi.",
                line.speaker
            ))?;
            if actor.voice_id.trim().is_empty() {
                return Err(format!(
                    "{} belum punya suara. Pilih suaranya di langkah Aktor.",
                    actor.name
                ));
            }
            Ok(actor.voice_id.clone())
        })
        .collect()
}

/// Writes `bytes` to `path` through a temporary file.
fn save_mp3(path: &Path, bytes: Vec<u8>, what: &str) -> Result<(), String> {
    if bytes.is_empty() {
        return Err(format!("Fish Audio mengirim audio kosong untuk {what}"));
    }
    let tmp = path.with_extension("mp3.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("Gagal menyimpan audio: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Gagal menyimpan audio: {e}"))
}

/// Same as [`run`], with synthesis, duration probing and joining injected so tests need
/// neither Fish Audio nor ffmpeg. `join` writes the parts, with [`LINE_GAP_SECS`] of
/// silence between them, into one mp3.
#[allow(clippy::too_many_arguments)]
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    model: &str,
    synth: impl Fn(&str, &str) -> Result<Vec<u8>, String>,
    probe: impl Fn(&Path) -> Result<f64, String>,
    join: impl Fn(&[PathBuf], &Path) -> Result<(), String>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let dir = store.project_dir(ws, id)?;
    let file = Store::read_json::<NarrationFile>(&dir.join(narration::FILE))
        .map_err(|_| "Narasi belum dibuat. Buat narasi dulu.".to_string())?;
    if file.song.is_some() || crate::song::is_sung(&file.scenes) {
        return Err(
            "Narasi ini lirik lagu anak, yang dinyanyikan dari lagu unggahan, bukan dibacakan. Nyalakan \"Untuk anak\" lagi, atau buat narasi baru."
                .to_string(),
        );
    }
    let scenes = file.scenes;
    let conversation = scenes.iter().any(|s| !s.lines.is_empty());
    let castings = if conversation { cast::castings(store, ws, id)? } else { Vec::new() };
    // Every voice is known before the first request.
    let voices: Vec<Vec<String>> = scenes
        .iter()
        .map(|s| line_voices(&workspace, s, &castings))
        .collect::<Result<_, _>>()?;
    let audio_dir = dir.join(AUDIO_DIR);
    fs::create_dir_all(&audio_dir).map_err(|e| format!("Gagal membuat folder audio: {e}"))?;

    let total = scenes.len();
    let mut tracks = Vec::with_capacity(total);
    let mut parts_kept: Vec<String> = Vec::new();
    for (i, scene) in scenes.iter().enumerate() {
        if ctx.cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        if scene.lines.is_empty() {
            let name = audio_name(i, &scene.narration, &workspace.voice_id, model);
            let path = audio_dir.join(&name);
            if path.is_file() {
                (ctx.progress)(i as f32 / total as f32, &format!("Adegan {} sudah ada", i + 1));
            } else {
                (ctx.progress)(
                    i as f32 / total as f32,
                    &format!("Membuat suara adegan {} dari {total}", i + 1),
                );
                let bytes = synth(&scene.narration, &workspace.voice_id)?;
                save_mp3(&path, bytes, &format!("adegan {}", i + 1))?;
            }
            tracks.push(AudioTrack {
                file: name,
                duration_secs: probe(&path)?,
                lines: Vec::new(),
            });
            continue;
        }

        // A conversation: one file per line, then the scene's file joined from them.
        let mut parts = Vec::new();
        let mut timings = Vec::new();
        let mut at = 0.0;
        for (j, (line, voice)) in scene.lines.iter().zip(&voices[i]).enumerate() {
            if ctx.cancel.load(Ordering::SeqCst) {
                return Err("Dibatalkan".to_string());
            }
            let name = line_name(i, j, &line.text, voice, model);
            let path = audio_dir.join(&name);
            if !path.is_file() {
                (ctx.progress)(
                    (i as f32 + j as f32 / scene.lines.len() as f32) / total as f32,
                    &format!("Membuat suara {} (adegan {} dari {total})", line.speaker, i + 1),
                );
                let bytes = synth(&line.text, voice)?;
                save_mp3(&path, bytes, &format!("{} di adegan {}", line.speaker, i + 1))?;
            }
            let secs = probe(&path)?;
            if j > 0 {
                at += LINE_GAP_SECS;
            }
            timings.push(LineTiming { speaker: line.speaker.clone(), start_secs: at, end_secs: at + secs });
            at += secs;
            parts_kept.push(name);
            parts.push(path);
        }
        let joined_key: String = parts_kept[parts_kept.len() - parts.len()..].join("\0");
        let name = audio_name(i, &joined_key, "percakapan", model);
        let path = audio_dir.join(&name);
        if !path.is_file() {
            let tmp = audio_dir.join(format!("{name}.part.mp3"));
            let joined = join(&parts, &tmp);
            if let Err(e) = joined {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
            fs::rename(&tmp, &path).map_err(|e| format!("Gagal menyimpan audio: {e}"))?;
        }
        tracks.push(AudioTrack {
            file: name,
            duration_secs: probe(&path)?.max(at),
            lines: timings,
        });
    }

    Store::write_json(&dir.join(AUDIO_FILE), &tracks)?;

    // Only now that the new manifest is in place, drop files nothing refers to.
    let mut keep: HashSet<&str> = tracks.iter().map(|t| t.file.as_str()).collect();
    keep.extend(parts_kept.iter().map(String::as_str));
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
        |parts, out| join_lines(parts, out, &ctx.cancel),
    )
}

/// ffmpeg arguments that join `parts` into one mp3 with [`LINE_GAP_SECS`] between them.
pub fn join_args(parts: &[PathBuf], out: &Path) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-loglevel".into(), "error".into()];
    for part in parts {
        args.push("-i".into());
        args.push(part.to_string_lossy().to_string());
    }
    let mut filter = String::new();
    for i in 0..parts.len() {
        // Every part but the last is followed by the pause; all share one sample format.
        let pad = if i + 1 < parts.len() { format!(",apad=pad_dur={LINE_GAP_SECS}") } else { String::new() };
        filter.push_str(&format!("[{i}:a]aresample=44100,aformat=channel_layouts=mono{pad}[a{i}];"));
    }
    for i in 0..parts.len() {
        filter.push_str(&format!("[a{i}]"));
    }
    filter.push_str(&format!("concat=n={}:v=0:a=1[out]", parts.len()));
    args.extend(["-filter_complex".into(), filter, "-map".into(), "[out]".into()]);
    args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), "192k".into()]);
    args.push(out.to_string_lossy().to_string());
    args
}

fn join_lines(parts: &[PathBuf], out: &Path, cancel: &std::sync::atomic::AtomicBool) -> Result<(), String> {
    let mut cmd = crate::process::command("ffmpeg");
    cmd.args(join_args(parts, out));
    crate::process::run(cmd, None, cancel, std::time::Duration::from_secs(300), &mut |_| {})
        .map(|_| ())
        .map_err(|e| format!("Gagal menggabungkan suara percakapan: {e}"))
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
            lines: Vec::new(),
            sung: false,
        }
    }

    fn write_narration(store: &Store, ws: &str, id: &str, texts: &[&str]) {
        let file = NarrationFile {
            scenes: texts.iter().map(|t| scene(t)).collect(),
            song: None,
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
                dialogue: false,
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

    /// Writes the part names into `out`, so tests can see what was joined.
    fn join(parts: &[PathBuf], out: &Path) -> Result<(), String> {
        let names: Vec<String> = parts
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        std::fs::write(out, names.join("\n")).map_err(|e| e.to_string())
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
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe, join).unwrap();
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
            join,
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
        run_with(&store, &ws, &id, &ctx(), "s3-pro", synth, probe, join).unwrap();
        assert_eq!(calls.get(), 2);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", synth, probe, join).unwrap();
        assert_eq!(calls.get(), 2, "second run must reuse both files");
    }

    #[test]
    fn failure_keeps_previous_manifest_and_finished_scenes() {
        let (_dir, store, ws, id) = setup(&["Satu.", "Dua."]);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe, join).unwrap();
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
            join,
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
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe, join).unwrap();
        let old = manifest(&store, &ws, &id);

        write_narration(&store, &ws, &id, &["Satu.", "Dua diubah."]);
        run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe, join).unwrap();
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
        let err = run_with(&store, &ws, &id, &ctx(), "s3-pro", ok_synth, probe, join).unwrap_err();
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
            join,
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
            join,
        )
        .unwrap_err();
        assert!(err.contains("kosong"), "got {err:?}");
    }

    fn conversation(store: &Store, ws: &str, id: &str, voice_ilsa: &str) {
        use crate::model::{Actor, Line};
        for (name, voice) in [("Raka", "v-raka"), ("Ilsa", voice_ilsa)] {
            let a = crate::actors::upsert(
                store,
                ws,
                Actor {
                    id: String::new(),
                    name: name.into(),
                    appearance: "x".into(),
                    personality: String::new(),
                    voice_id: voice.into(),
                    voice_title: String::new(),
                },
            )
            .unwrap();
            let dir = store.project_dir(ws, id).unwrap();
            let mut c = cast::load(&dir);
            c.roles.push(cast::Role { speaker: name.into(), actor_id: a.id });
            Store::write_json(&dir.join(cast::FILE), &c).unwrap();
        }
        let lines = vec![
            Line { speaker: "Narator".into(), text: "Di kelas.".into() },
            Line { speaker: "Raka".into(), text: "Halo.".into() },
            Line { speaker: "Ilsa".into(), text: "Siapa?".into() },
        ];
        let file = NarrationFile {
            scenes: vec![Scene {
                title: "T".into(),
                narration: narration::lines_as_text(&lines),
                visual: "v".into(),
                lines,
                sung: false,
            }],
            song: None,
        };
        Store::write_json(&store.project_dir(ws, id).unwrap().join(narration::FILE), &file).unwrap();
    }

    #[test]
    fn a_conversation_uses_each_speakers_voice_and_records_when_lines_play() {
        let (_dir, store, ws, id) = setup(&["x"]);
        conversation(&store, &ws, &id, "v-ilsa");
        let calls = RefCell::new(Vec::new());
        let synth = |t: &str, v: &str| {
            calls.borrow_mut().push((t.to_string(), v.to_string()));
            Ok(b"mp3".to_vec())
        };
        run_with(&store, &ws, &id, &ctx(), "s3-pro", synth, probe, join).unwrap();
        assert_eq!(
            *calls.borrow(),
            vec![
                ("Di kelas.".to_string(), "v1".to_string()),
                ("Halo.".to_string(), "v-raka".to_string()),
                ("Siapa?".to_string(), "v-ilsa".to_string()),
            ]
        );
        let tracks = manifest(&store, &ws, &id);
        assert_eq!(tracks.len(), 1);
        let t = &tracks[0];
        assert_eq!(t.lines.len(), 3);
        assert_eq!(t.lines[1].speaker, "Raka");
        assert!((t.lines[1].start_secs - (1.5 + LINE_GAP_SECS)).abs() < 1e-9);
        assert!((t.lines[2].end_secs - (4.5 + 2.0 * LINE_GAP_SECS)).abs() < 1e-9);
        assert!((t.duration_secs - (4.5 + 2.0 * LINE_GAP_SECS)).abs() < 1e-9);
        // Three line files and the joined scene file are kept.
        let files = audio_files(&store, &ws, &id);
        assert_eq!(files.len(), 4, "{files:?}");
        let joined = std::fs::read_to_string(
            store.project_dir(&ws, &id).unwrap().join(AUDIO_DIR).join(&t.file),
        )
        .unwrap();
        assert_eq!(joined.lines().count(), 3);
        assert!(joined.lines().next().unwrap().contains("-l01-"));

        // Nothing is asked again on a second run.
        calls.borrow_mut().clear();
        run_with(&store, &ws, &id, &ctx(), "s3-pro", synth, probe, join).unwrap();
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn an_actor_without_a_voice_stops_before_any_request() {
        let (_dir, store, ws, id) = setup(&["x"]);
        conversation(&store, &ws, &id, "");
        let calls = Cell::new(0);
        let err = run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "s3-pro",
            |_, _| {
                calls.set(calls.get() + 1);
                Ok(b"mp3".to_vec())
            },
            probe,
            join,
        )
        .unwrap_err();
        assert!(err.contains("Ilsa belum punya suara"), "got {err}");
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn join_args_pause_between_lines_only() {
        let parts = vec![PathBuf::from("a.mp3"), PathBuf::from("b.mp3")];
        let args = join_args(&parts, Path::new("out.mp3"));
        let filter = &args[args.iter().position(|a| a == "-filter_complex").unwrap() + 1];
        assert!(filter.contains("[0:a]aresample=44100,aformat=channel_layouts=mono,apad=pad_dur=0.35[a0]"));
        assert!(filter.contains("[1:a]aresample=44100,aformat=channel_layouts=mono[a1]"));
        assert!(filter.ends_with("[a0][a1]concat=n=2:v=0:a=1[out]"));
        assert_eq!(args.last().unwrap(), "out.mp3");
    }

    #[test]
    fn line_names_carry_scene_and_line_numbers() {
        let n = line_name(0, 1, "halo", "v", "m");
        assert!(n.starts_with("scene-01-l02-") && n.ends_with(".mp3"), "{n}");
        assert_ne!(n, line_name(0, 1, "halo", "v2", "m"));
    }
}
