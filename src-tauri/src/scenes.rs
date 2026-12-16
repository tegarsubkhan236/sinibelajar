//! Video step: the AI writes one Remotion scene per narration scene, the renderer checks
//! each one, and the checked scenes are rendered into `video.mp4` (silent; audio is added
//! by the combine step).

use crate::claude;
use crate::jobs::JobCtx;
use crate::model::{AudioTrack, Scene, Workspace};
use crate::narration::{self, NarrationFile};
use crate::render::{self, Job, JobScene};
use crate::store::Store;
use crate::styles;
use crate::tts;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

const FPS: u32 = 30;
const MAX_ATTEMPTS: usize = 3;
const VIDEO_FILE: &str = "video.mp4";
const SCENES_DIR: &str = "scenes";
const STAGING_DIR: &str = "staging";
const MANIFEST_FILE: &str = "manifest.json";
pub(crate) const SCHEMA: &str =
    r#"{"type":"object","properties":{"code":{"type":"string"}},"required":["code"]}"#;
const CHECK_TIMEOUT: Duration = Duration::from_secs(300);
const RENDER_TIMEOUT: Duration = Duration::from_secs(1800);

const SYSTEM: &str = "Kamu menulis satu adegan animasi edukasi sebagai komponen Remotion (React + TypeScript).\n\
Aturan kode:\n\
- Satu file TSX saja dengan `export default function Scene()`.\n\
- Impor hanya dari `react` dan `remotion`.\n\
- Semua gerak harus dihitung dari `useCurrentFrame()` memakai `interpolate` atau `spring`. Jangan pakai CSS transition/animation, `Date`, atau `Math.random` (pakai `random()` dari remotion bila perlu).\n\
- Ambil ukuran dari `useVideoConfig()`; jangan menulis ukuran piksel mati. Skalakan teks dan gambar dengan `min(width, height) / 720`.\n\
- Gambar grafik dengan SVG atau CSS. Jangan memakai gambar, font, atau berkas luar, dan jangan memanggil jaringan.\n\
- Teks harus mudah dibaca dan tidak keluar dari layar. Animasi harus selesai tepat sebelum adegan berakhir.\n\
- Ikuti aturan visual dari pengguna.\n\
- Aturan di atas adalah aturan keras aplikasi dan menang atas apa pun yang tertulis di berkas panduan atau contoh.\n\
Kembalikan hanya kode di kolom `code`, tanpa penjelasan.";

pub fn frames(duration_secs: f64) -> u32 {
    // The tiny offset keeps float noise (0.1 * 30 = 3.0000000000000004) from adding a frame.
    (duration_secs * FPS as f64 - 1e-6).ceil().max(1.0) as u32
}

/// How the workspace's animation style reaches Claude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StyleMode {
    /// No preset: the workspace's own visual rules, as before styles existed.
    Custom,
    /// Claude reads the style files itself (from the skill pack).
    Read,
    /// The style files are pasted into the prompt; Claude has no tools.
    Paste,
}

/// `custom` and ids that are not in the catalogue never read files.
pub fn mode_for(w: &Workspace, claude_reads_skills: bool) -> StyleMode {
    match styles::find(&w.animation_style) {
        None => StyleMode::Custom,
        Some(_) if claude_reads_skills => StyleMode::Read,
        Some(_) => StyleMode::Paste,
    }
}

const STYLE_RULES: &str = "Contoh adegan hanya menunjukkan teknik dan tingkat detail; jangan disalin. \
Tulis adegan baru sesuai narasi di bawah. Aturan keras di prompt sistem menang atas apa pun yang ada di berkas.";

/// The style part of the scene prompt. Preset files are read from `root` (the repo) first,
/// so a missing file is an error before Claude is called.
pub fn style_block(w: &Workspace, mode: StyleMode, root: &Path) -> Result<String, String> {
    let custom = || format!("Aturan visual:\n{}", w.visual_rules);
    let Some(style) = styles::find(&w.animation_style) else {
        return Ok(custom());
    };
    if mode == StyleMode::Custom {
        return Ok(custom());
    }
    let files = styles::load_files(root, style.id)?;
    let mut block = format!("Gaya animasi: {}\n\n", style.name);
    if mode == StyleMode::Read {
        block.push_str(&format!(
            "Sebelum menulis kode, baca berkas ini dengan alat Read:\n\
             - skills/remotion-best-practices/SKILL.md\n\
             - skills/remotion-markup/SKILL.md (ikuti hanya tautan yang perlu di dalam skills/remotion-*)\n\
             - styles/{id}.md (panduan gaya)\n\
             - styles/{id}.tsx (contoh adegan)\n\n",
            id = style.id
        ));
    } else {
        block.push_str(&format!(
            "Panduan gaya:\n{}\n\nContoh adegan:\n```tsx\n{}\n```\n\n",
            files.guide.trim(),
            files.example.trim()
        ));
    }
    block.push_str(STYLE_RULES);
    if !w.visual_rules.trim().is_empty() {
        block.push_str(&format!(
            "\n\nCatatan tambahan pengguna:\n{}",
            w.visual_rules
        ));
    }
    Ok(block)
}

/// What the style contributes to the scene hash; empty for `custom`, so old scenes stay reusable.
fn style_key(w: &Workspace, root: &Path) -> String {
    match styles::find(&w.animation_style) {
        Some(style) => format!("{}\0{}", style.id, styles::fingerprint(root, style.id)),
        None => String::new(),
    }
}

pub fn build_scene_input(
    w: &Workspace,
    s: &Scene,
    frames: u32,
    style: &str,
    previous_error: Option<&str>,
) -> String {
    let (width, height) = w.aspect.size();
    let mut input = format!(
        "{style}\n\nJudul adegan: {title}\nNarasi: {narration}\nGambaran visual: {visual}\n\n\
         Durasi: {frames} frame pada {FPS} fps ({secs:.1} detik). Ukuran video: {width}x{height}.",
        title = s.title,
        narration = s.narration,
        visual = s.visual,
        secs = frames as f64 / FPS as f64,
    );
    if let Some(err) = previous_error {
        input.push_str(&format!(
            "\n\nPERCOBAAN SEBELUMNYA GAGAL. Perbaiki masalah berikut dan tulis ulang kode lengkap:\n{err}"
        ));
    }
    input
}

/// Pulls the code out of the reply, tolerating a markdown fence around it.
pub fn extract_code(reply: &Value) -> String {
    let code = reply["code"].as_str().unwrap_or("").trim();
    let code = code.strip_prefix("```").map_or(code, |rest| {
        rest.split_once('\n').map_or("", |(_, body)| body)
    });
    code.trim().trim_end_matches("```").trim().to_string()
}

/// Asks for code until `check` accepts it, at most [`MAX_ATTEMPTS`] times.
/// `Ok(None)` means every attempt was rejected (use the fallback); an error from `generate`
/// (the AI itself is unavailable) is returned at once, since a fallback would hide it.
pub fn generate_with_retry(
    mut generate: impl FnMut(Option<&str>) -> Result<String, String>,
    mut check: impl FnMut(&str) -> Result<(), String>,
) -> Result<Option<String>, String> {
    let mut previous: Option<String> = None;
    for _ in 0..MAX_ATTEMPTS {
        let code = generate(previous.as_deref())?;
        match check(&code) {
            Ok(()) => return Ok(Some(code)),
            Err(e) => previous = Some(e),
        }
    }
    Ok(None)
}

/// Identifies what a scene's animation was written for. The length is left out on purpose:
/// a new voice changes it, and the animation can be rendered again at the new length.
fn scene_hash(s: &Scene, style_key: &str) -> String {
    let mut text = format!("{}\0{}\0{}", s.title, s.narration, s.visual);
    if !style_key.is_empty() {
        text.push_str(&format!("\0{style_key}"));
    }
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Code of scenes from the last successful run whose text has not changed since.
fn reusable_code(dir: &Path, scenes: &[Scene], style_key: &str) -> Vec<Option<String>> {
    let old: Vec<Option<String>> =
        Store::read_json(&dir.join(SCENES_DIR).join(MANIFEST_FILE)).unwrap_or_default();
    scenes
        .iter()
        .enumerate()
        .map(|(i, scene)| {
            let same = old.get(i).and_then(|h| h.as_deref())
                == Some(scene_hash(scene, style_key).as_str());
            if !same {
                return None;
            }
            fs::read_to_string(dir.join(SCENES_DIR).join(scene_file(i)))
                .ok()
                .filter(|code| !code.trim().is_empty())
        })
        .collect()
}

fn scene_file(index: usize) -> String {
    format!("scene-{:02}.tsx", index + 1)
}

fn check_cancelled(ctx: &JobCtx) -> Result<(), String> {
    if ctx.cancel.load(Ordering::SeqCst) {
        Err("Dibatalkan".to_string())
    } else {
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
/// Everything up to and including the render, inside `stage`. Returns the fallback indexes.
fn build_in_stage(
    stage: &Path,
    workspace: &Workspace,
    scenes: &[Scene],
    tracks: &[AudioTrack],
    ctx: &JobCtx,
    reusable: &[Option<String>],
    style: &str,
    ask_code: &mut impl FnMut(&str) -> Result<String, String>,
    check_scene: &mut impl FnMut(&JobScene) -> Result<(), String>,
    render_video: impl FnOnce(&Job) -> Result<(), String>,
) -> Result<Vec<usize>, String> {
    let (width, height) = workspace.aspect.size();
    let mut job_scenes = Vec::new();
    let mut fallbacks = Vec::new();

    for (i, (scene, track)) in scenes.iter().zip(tracks).enumerate() {
        check_cancelled(ctx)?;
        let verb = if matches!(reusable.get(i), Some(Some(_))) {
            "Memakai ulang animasi"
        } else {
            "Menulis animasi"
        };
        (ctx.progress)(
            0.05 + 0.75 * i as f32 / scenes.len() as f32,
            &format!("{verb} adegan {} dari {}…", i + 1, scenes.len()),
        );
        let n_frames = frames(track.duration_secs);
        let path = stage.join(scene_file(i));
        let path_text = path.to_string_lossy().to_string();
        let candidate = |file: Option<String>| JobScene {
            file,
            title: scene.title.clone(),
            narration: scene.narration.clone(),
            duration_in_frames: n_frames,
        };

        if let Some(Some(code)) = reusable.get(i) {
            fs::write(&path, code).map_err(|e| format!("Gagal menulis adegan: {e}"))?;
            job_scenes.push(candidate(Some(path_text)));
            continue;
        }

        let code = generate_with_retry(
            |prev| ask_code(&build_scene_input(workspace, scene, n_frames, style, prev)),
            |code| {
                fs::write(&path, code).map_err(|e| format!("Gagal menulis adegan: {e}"))?;
                check_scene(&candidate(Some(path_text.clone())))
                    .map_err(|e| format!("{e}\n\nKode sebelumnya:\n{code}"))
            },
        )?;
        if code.is_some() {
            job_scenes.push(candidate(Some(path_text)));
        } else {
            let _ = fs::remove_file(&path);
            fallbacks.push(i);
            job_scenes.push(candidate(None));
        }
    }

    check_cancelled(ctx)?;
    (ctx.progress)(0.8, "Merender video…");
    let job = Job {
        scenes: job_scenes,
        width,
        height,
        fps: FPS,
        output: stage.join(VIDEO_FILE).to_string_lossy().to_string(),
    };
    render_video(&job)?;
    Ok(fallbacks)
}

/// Moves the staged result into the project, replacing the previous video and scenes.
fn publish(
    stage: &Path,
    dir: &Path,
    scene_count: usize,
    fallbacks: &[usize],
    hashes: &[String],
) -> Result<(), String> {
    let io = |what: &str, e: std::io::Error| format!("{what}: {e}");
    let scenes_dir = dir.join(SCENES_DIR);
    if scenes_dir.exists() {
        fs::remove_dir_all(&scenes_dir).map_err(|e| io("Gagal menghapus adegan lama", e))?;
    }
    fs::create_dir_all(&scenes_dir).map_err(|e| io("Gagal membuat folder adegan", e))?;
    for i in (0..scene_count).filter(|i| !fallbacks.contains(i)) {
        let name = scene_file(i);
        fs::rename(stage.join(&name), scenes_dir.join(&name))
            .map_err(|e| io("Gagal memindahkan adegan", e))?;
    }
    // Scenes that fell back have no code, so they get no hash and are tried again next time.
    let manifest: Vec<Option<&String>> = hashes
        .iter()
        .enumerate()
        .map(|(i, h)| (!fallbacks.contains(&i)).then_some(h))
        .collect();
    Store::write_json(&scenes_dir.join(MANIFEST_FILE), &manifest)?;
    let video = dir.join(VIDEO_FILE);
    let _ = fs::remove_file(&video);
    // A new silent video: the effects of an earlier Lemo film no longer belong to it.
    let _ = fs::remove_file(dir.join(crate::combine::SFX_FILE));
    fs::rename(stage.join(VIDEO_FILE), &video).map_err(|e| io("Gagal memindahkan video", e))
}

#[allow(clippy::too_many_arguments)]
/// Same as [`run`], with the AI, the scene check and the render injected for tests.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    root: &Path,
    mode: StyleMode,
    mut ask_code: impl FnMut(&str) -> Result<String, String>,
    mut check_scene: impl FnMut(&JobScene) -> Result<(), String>,
    render_video: impl FnOnce(&Job) -> Result<(), String>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let dir = store.project_dir(ws, id)?;
    let file: NarrationFile = Store::read_json(&dir.join(narration::FILE))?;
    let tracks: Vec<AudioTrack> = Store::read_json(&dir.join(tts::AUDIO_FILE))
        .map_err(|_| "Suara belum dibuat. Buat suara dulu.".to_string())?;
    if tracks.len() != file.scenes.len() {
        return Err("Suara tidak cocok dengan narasi. Buat suara ulang.".to_string());
    }
    // Missing style files stop the job here, before any Claude call.
    let style = style_block(&workspace, mode, root)?;
    let key = style_key(&workspace, root);
    check_cancelled(ctx)?;

    let staging = dir.join(STAGING_DIR);
    let stage = staging.join("video");
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("Gagal membuat folder kerja: {e}"))?;

    let reusable = reusable_code(&dir, &file.scenes, &key);
    let hashes: Vec<String> = file.scenes.iter().map(|s| scene_hash(s, &key)).collect();
    let result = build_in_stage(
        &stage,
        &workspace,
        &file.scenes,
        &tracks,
        ctx,
        &reusable,
        &style,
        &mut ask_code,
        &mut check_scene,
        render_video,
    )
    .and_then(|fallbacks| {
        publish(&stage, &dir, file.scenes.len(), &fallbacks, &hashes)?;
        let mut project = store.load_project(ws, id)?;
        project.fallback_scenes = fallbacks;
        store.save_project(ws, &project)
    });

    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir(&staging); // only succeeds when nothing else is staged
    if result.is_ok() {
        (ctx.progress)(1.0, "Video selesai");
    }
    result
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    renderer_dir: &Path,
    claude_model: Option<&str>,
    claude_reads_skills: bool,
    pack_dir: &Path,
) -> Result<(), String> {
    let dir: PathBuf = store.project_dir(ws, id)?.join(STAGING_DIR).join("video");
    let check_job = dir.join("check-job.json");
    let render_job = dir.join("job.json");
    let workspace = store.load_workspace(ws)?;
    let size = workspace.aspect.size();
    let mode = mode_for(&workspace, claude_reads_skills);
    let root = styles::repo_root(renderer_dir);
    let cancel = &*ctx.cancel;
    let progress = &ctx.progress;
    // The skill pack is copied once per job, when the first scene needs Claude.
    let mut pack: Option<claude::Reading> = None;

    run_with(
        store,
        ws,
        id,
        ctx,
        &root,
        mode,
        |input| {
            if mode == StyleMode::Read && pack.is_none() {
                pack = Some(claude::Reading {
                    root: claude::prepare_pack(&root, pack_dir)?,
                    folders: claude::SKILL_FOLDERS
                        .iter()
                        .map(|f| f.to_string())
                        .collect(),
                });
            }
            let reply = match &pack {
                Some(reading) => {
                    claude::ask_reading(SYSTEM, input, SCHEMA, claude_model, cancel, reading)
                }
                None => claude::ask(SYSTEM, input, SCHEMA, claude_model, cancel),
            }?;
            Ok(extract_code(&reply))
        },
        |scene| {
            let job = Job {
                scenes: vec![scene.clone()],
                width: size.0,
                height: size.1,
                fps: FPS,
                output: String::new(),
            };
            render::run_node(
                renderer_dir,
                "check",
                &job,
                &check_job,
                cancel,
                CHECK_TIMEOUT,
                &mut |_, _| {},
            )
        },
        |job| {
            render::run_node(
                renderer_dir,
                "render",
                job,
                &render_job,
                cancel,
                RENDER_TIMEOUT,
                &mut |v, m| progress(0.8 + 0.2 * v, m),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, AudioTrack, Scene, Workspace};
    use crate::narration::NarrationFile;
    use crate::tts;
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn workspace() -> Workspace {
        Workspace {
            id: String::new(),
            name: "W".to_string(),
            narration_rules: String::new(),
            visual_rules: "latar putih, warna solid".to_string(),
            caption_rules: String::new(),
            language: "Indonesia".to_string(),
            aspect: Aspect::Landscape,
            voice_id: String::new(),
            animation_style: "custom".to_string(),
            video_engine: "remotion".to_string(),
            lemo_style: String::new(),
        }
    }

    fn scene(title: &str) -> Scene {
        Scene {
            title: title.to_string(),
            narration: format!("Narasi {title}."),
            visual: format!("Visual {title}"),
        }
    }

    // ---- pure helpers ----

    #[test]
    fn frames_rounds_up() {
        assert_eq!(frames(2.01), 61);
        assert_eq!(frames(2.0), 60);
        assert_eq!(frames(0.1), 3, "float noise must not add a frame");
        assert_eq!(frames(0.0), 1);
    }

    #[test]
    fn input_describes_the_scene_and_the_video() {
        let input = build_scene_input(
            &workspace(),
            &scene("Daun"),
            90,
            "Aturan visual:\nlatar putih, warna solid",
            None,
        );
        for needle in [
            "latar putih, warna solid",
            "Daun",
            "Narasi Daun.",
            "Visual Daun",
            "90",
            "3.0",
            "1280x720",
        ] {
            assert!(input.contains(needle), "missing {needle:?} in:\n{input}");
        }
        assert!(!input.contains("GAGAL"));
    }

    #[test]
    fn input_includes_previous_error_verbatim() {
        let err = "Baris 4: \"fetch\" tidak boleh dipakai.\n`kode`";
        let input = build_scene_input(
            &workspace(),
            &scene("A"),
            30,
            "Aturan visual:\nx",
            Some(err),
        );
        assert!(input.contains("GAGAL"));
        assert!(input.contains(err));
    }

    #[test]
    fn extract_code_strips_markdown_fences() {
        let v = serde_json::json!({"code": "```tsx\nexport default 1;\n```"});
        assert_eq!(extract_code(&v), "export default 1;");
        let v = serde_json::json!({"code": "  export default 2;  "});
        assert_eq!(extract_code(&v), "export default 2;");
        assert_eq!(extract_code(&serde_json::json!({})), "");
    }

    // ---- animation style ----

    fn real_root() -> PathBuf {
        styles::repo_root(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../renderer"))
    }

    fn notebook() -> Workspace {
        Workspace {
            animation_style: "notebook".to_string(),
            video_engine: "remotion".to_string(),
            lemo_style: String::new(),
            ..workspace()
        }
    }

    #[test]
    fn custom_style_gives_exactly_todays_scene_input() {
        let w = workspace();
        let style = style_block(&w, StyleMode::Custom, Path::new(".")).unwrap();
        let input = build_scene_input(&w, &scene("Daun"), 90, &style, None);
        let today = "Aturan visual:\nlatar putih, warna solid\n\nJudul adegan: Daun\nNarasi: Narasi Daun.\nGambaran visual: Visual Daun\n\nDurasi: 90 frame pada 30 fps (3.0 detik). Ukuran video: 1280x720.";
        assert_eq!(input, today);
        let retry = build_scene_input(&w, &scene("Daun"), 90, &style, Some("rusak"));
        assert_eq!(
            retry,
            format!(
                "{today}\n\nPERCOBAAN SEBELUMNYA GAGAL. Perbaiki masalah berikut dan tulis ulang kode lengkap:\nrusak"
            )
        );
    }

    #[test]
    fn read_mode_names_the_pack_files_and_the_no_copy_rule() {
        let style = style_block(&notebook(), StyleMode::Read, &real_root()).unwrap();
        for needle in [
            "skills/remotion-best-practices/SKILL.md",
            "skills/remotion-markup/SKILL.md",
            "styles/notebook.md",
            "styles/notebook.tsx",
            "jangan disalin",
            "Aturan keras di prompt sistem menang",
            "Catatan tambahan pengguna:\nlatar putih, warna solid",
        ] {
            assert!(style.contains(needle), "missing {needle:?} in:\n{style}");
        }
        for repo_path in [".claude/", "renderer/styles"] {
            assert!(!style.contains(repo_path), "{repo_path} leaked:\n{style}");
        }
        let mut blank = notebook();
        blank.visual_rules = "  \n".to_string();
        let style = style_block(&blank, StyleMode::Read, &real_root()).unwrap();
        assert!(!style.contains("Catatan tambahan"));
    }

    #[test]
    fn paste_mode_contains_guide_and_example_text_and_no_paths_to_read() {
        let files = styles::load_files(&real_root(), "notebook").unwrap();
        let style = style_block(&notebook(), StyleMode::Paste, &real_root()).unwrap();
        assert!(style.contains(files.guide.trim()));
        assert!(style.contains(files.example.trim()));
        assert!(style.contains("jangan disalin"));
        assert!(style.contains("Aturan keras di prompt sistem menang"));
        assert!(style.contains("Catatan tambahan pengguna:\nlatar putih, warna solid"));
        for path in ["styles/notebook.md", "SKILL.md", "skills/"] {
            assert!(!style.contains(path), "{path} in paste mode");
        }
    }

    #[test]
    fn unknown_style_acts_as_custom() {
        let mut w = workspace();
        w.animation_style = "hilang".to_string();
        assert_eq!(mode_for(&w, true), StyleMode::Custom);
        let custom = style_block(&workspace(), StyleMode::Custom, Path::new(".")).unwrap();
        for mode in [StyleMode::Read, StyleMode::Paste, StyleMode::Custom] {
            assert_eq!(style_block(&w, mode, Path::new(".")).unwrap(), custom);
        }
        assert_eq!(mode_for(&workspace(), true), StyleMode::Custom);
        assert_eq!(mode_for(&notebook(), true), StyleMode::Read);
        assert_eq!(mode_for(&notebook(), false), StyleMode::Paste);
    }

    #[test]
    fn missing_style_files_are_an_error_before_any_call() {
        let empty = tempfile::tempdir().unwrap();
        for mode in [StyleMode::Read, StyleMode::Paste] {
            let err = style_block(&notebook(), mode, empty.path()).unwrap_err();
            assert!(err.contains("notebook.md"), "got {err:?}");
            assert!(err.contains("tidak bisa dibaca"), "got {err:?}");
        }
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
        let mut w = store.load_workspace(&ws).unwrap();
        w.animation_style = "notebook".to_string();
        store.save_workspace(w).unwrap();
        let mut asked = false;
        let err = run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            empty.path(),
            StyleMode::Read,
            |_| {
                asked = true;
                Ok("GOOD".to_string())
            },
            fake_check,
            fake_render,
        )
        .unwrap_err();
        assert!(err.contains("notebook.md"), "got {err:?}");
        assert!(!asked);
    }

    #[test]
    fn style_change_changes_the_scene_hash_and_same_style_keeps_it() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 2.0]);
        let root = real_root();
        let count = std::cell::Cell::new(0);
        let go = |mode: StyleMode| {
            run_with(
                &store,
                &ws,
                &id,
                &ok_ctx(),
                &root,
                mode,
                |_| {
                    count.set(count.get() + 1);
                    Ok("GOOD".to_string())
                },
                fake_check,
                fake_render,
            )
            .unwrap();
        };
        go(StyleMode::Custom);
        assert_eq!(count.replace(0), 2);
        go(StyleMode::Custom);
        assert_eq!(count.replace(0), 0, "same style reuses scenes");

        let mut w = store.load_workspace(&ws).unwrap();
        w.animation_style = "notebook".to_string();
        store.save_workspace(w).unwrap();
        go(StyleMode::Paste);
        assert_eq!(count.replace(0), 2, "a new style rewrites every scene");
        go(StyleMode::Paste);
        assert_eq!(count.replace(0), 0);
        go(StyleMode::Read);
        assert_eq!(count.replace(0), 0, "read and paste share one style");
    }

    #[test]
    fn fingerprint_of_a_changed_guide_changes_the_scene_hash() {
        let s = scene("Satu");
        assert_ne!(
            scene_hash(&s, "notebook\0aaa"),
            scene_hash(&s, "notebook\0bbb")
        );
        assert_ne!(scene_hash(&s, ""), scene_hash(&s, "notebook\0aaa"));
    }

    // ---- retry ----

    #[test]
    fn retry_sends_previous_error() {
        let seen = RefCell::new(Vec::new());
        let mut n = 0;
        let result = generate_with_retry(
            |prev| {
                seen.borrow_mut().push(prev.map(str::to_string));
                n += 1;
                Ok(format!("kode-{n}"))
            },
            |code| {
                if code == "kode-1" {
                    Err("boom".to_string())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap();
        assert_eq!(result.as_deref(), Some("kode-2"));
        assert_eq!(*seen.borrow(), vec![None, Some("boom".to_string())]);
    }

    #[test]
    fn falls_back_after_three_failures() {
        let mut calls = 0;
        let result = generate_with_retry(
            |_| {
                calls += 1;
                Ok("x".to_string())
            },
            |_| Err("selalu gagal".to_string()),
        )
        .unwrap();
        assert_eq!(result, None);
        assert_eq!(calls, 3);
    }

    #[test]
    fn ai_outage_is_an_error_not_a_fallback() {
        let mut checked = false;
        let err = generate_with_retry(
            |_| Err("Claude gagal: Not logged in".to_string()),
            |_| {
                checked = true;
                Ok(())
            },
        )
        .unwrap_err();
        assert!(err.contains("Not logged in"));
        assert!(!checked);
    }

    // ---- the whole step with fakes ----

    fn setup(titles: &[&str], seconds: &[f64]) -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store.save_workspace(workspace()).unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        let pdir = store.project_dir(&ws.id, &p.id).unwrap();
        let file = NarrationFile {
            scenes: titles.iter().map(|t| scene(t)).collect(),
        };
        Store::write_json(&pdir.join(narration::FILE), &file).unwrap();
        let tracks: Vec<AudioTrack> = seconds
            .iter()
            .enumerate()
            .map(|(i, s)| AudioTrack {
                file: format!("scene-{i}.mp3"),
                duration_secs: *s,
            })
            .collect();
        Store::write_json(&pdir.join(tts::AUDIO_FILE), &tracks).unwrap();
        (dir, store, ws.id, p.id)
    }

    fn ctx(cancel: Arc<AtomicBool>) -> JobCtx {
        JobCtx {
            cancel,
            progress: Box::new(|_, _| {}),
        }
    }

    fn ok_ctx() -> JobCtx {
        ctx(Arc::new(AtomicBool::new(false)))
    }

    /// AI that answers "BAD" for a scene titled Gagal and "GOOD" otherwise.
    fn fake_ai(input: &str) -> Result<String, String> {
        Ok(if input.contains("Gagal") {
            "BAD"
        } else {
            "GOOD"
        }
        .to_string())
    }

    fn fake_check(scene: &JobScene) -> Result<(), String> {
        let code = std::fs::read_to_string(scene.file.as_ref().unwrap()).unwrap();
        if code == "BAD" {
            Err("kode rusak".to_string())
        } else {
            Ok(())
        }
    }

    fn fake_render(job: &Job) -> Result<(), String> {
        std::fs::write(&job.output, b"video").map_err(|e| e.to_string())
    }

    #[test]
    fn run_writes_scenes_video_and_marks_fallbacks() {
        let (_dir, store, ws, id) = setup(&["Satu", "Gagal", "Tiga"], &[1.0, 2.0, 0.5]);
        let jobs = RefCell::new(Vec::new());
        let old_sfx = store.project_dir(&ws, &id).unwrap().join("sfx.wav");
        std::fs::write(&old_sfx, b"effects of an earlier film").unwrap();
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            |job| {
                jobs.borrow_mut().push(serde_json::to_value(job).unwrap());
                fake_render(job)
            },
        )
        .unwrap();

        let pdir = store.project_dir(&ws, &id).unwrap();
        assert_eq!(std::fs::read(pdir.join("video.mp4")).unwrap(), b"video");
        assert!(
            !old_sfx.exists(),
            "a new Remotion video drops old film effects"
        );
        assert!(pdir.join("scenes/scene-01.tsx").is_file());
        assert!(
            !pdir.join("scenes/scene-02.tsx").exists(),
            "fallback scenes have no file"
        );
        assert!(pdir.join("scenes/scene-03.tsx").is_file());
        assert!(!pdir.join("staging").exists(), "staging must be cleaned up");
        assert_eq!(
            store.load_project(&ws, &id).unwrap().fallback_scenes,
            vec![1]
        );

        let job = &jobs.borrow()[0];
        let frames: Vec<u64> = job["scenes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["durationInFrames"].as_u64().unwrap())
            .collect();
        assert_eq!(frames, vec![30, 60, 15]);
        assert!(job["scenes"][1]["file"].is_null());
        assert_eq!(job["width"], 1280);
        assert_eq!(job["height"], 720);
    }

    #[test]
    fn rerun_reuses_unchanged_scenes_without_asking_the_ai() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 2.0]);
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            fake_render,
        )
        .unwrap();

        // New voice: same text, different lengths.
        let pdir = store.project_dir(&ws, &id).unwrap();
        let tracks = vec![
            AudioTrack {
                file: "a.mp3".to_string(),
                duration_secs: 3.0,
            },
            AudioTrack {
                file: "b.mp3".to_string(),
                duration_secs: 0.5,
            },
        ];
        Store::write_json(&pdir.join(tts::AUDIO_FILE), &tracks).unwrap();

        let jobs = RefCell::new(Vec::new());
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            |_| Err("AI tidak boleh dipanggil".to_string()),
            |_| Err("check tidak boleh dipanggil".to_string()),
            |job| {
                jobs.borrow_mut().push(serde_json::to_value(job).unwrap());
                fake_render(job)
            },
        )
        .unwrap();
        let job = &jobs.borrow()[0];
        let frames: Vec<u64> = job["scenes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["durationInFrames"].as_u64().unwrap())
            .collect();
        assert_eq!(frames, vec![90, 15]);
        assert!(
            job["scenes"][0]["file"].is_string(),
            "reused scene keeps its code"
        );
        assert!(pdir.join("scenes/scene-01.tsx").is_file());
        assert!(pdir.join("scenes/scene-02.tsx").is_file());
    }

    #[test]
    fn rerun_rewrites_only_scenes_whose_text_changed() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 2.0]);
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            fake_render,
        )
        .unwrap();

        let pdir = store.project_dir(&ws, &id).unwrap();
        let mut file: NarrationFile = Store::read_json(&pdir.join(narration::FILE)).unwrap();
        file.scenes[1].narration = "Narasi baru.".to_string();
        Store::write_json(&pdir.join(narration::FILE), &file).unwrap();

        let asked = RefCell::new(Vec::new());
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            |input| {
                asked.borrow_mut().push(input.to_string());
                Ok("GOOD".to_string())
            },
            fake_check,
            fake_render,
        )
        .unwrap();
        let asked = asked.borrow();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].contains("Narasi baru."));
    }

    #[test]
    fn fallback_scenes_are_retried_on_rerun() {
        let (_dir, store, ws, id) = setup(&["Gagal"], &[1.0]);
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            fake_render,
        )
        .unwrap();
        assert_eq!(
            store.load_project(&ws, &id).unwrap().fallback_scenes,
            vec![0]
        );

        let mut asked = 0;
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            |_| {
                asked += 1;
                Ok("GOOD".to_string())
            },
            fake_check,
            fake_render,
        )
        .unwrap();
        assert!(asked >= 1);
        assert!(
            store
                .load_project(&ws, &id)
                .unwrap()
                .fallback_scenes
                .is_empty()
        );
    }

    #[test]
    fn failed_render_keeps_the_previous_video() {
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            fake_render,
        )
        .unwrap();

        let err = run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            |_| Err("Chrome mati".to_string()),
        )
        .unwrap_err();
        assert_eq!(err, "Chrome mati");
        let pdir = store.project_dir(&ws, &id).unwrap();
        assert_eq!(std::fs::read(pdir.join("video.mp4")).unwrap(), b"video");
        assert!(pdir.join("scenes/scene-01.tsx").is_file());
        assert!(!pdir.join("staging").exists());
    }

    #[test]
    fn requires_audio_first() {
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
        let pdir = store.project_dir(&ws, &id).unwrap();
        std::fs::remove_file(pdir.join(tts::AUDIO_FILE)).unwrap();
        let err = run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            fake_render,
        )
        .unwrap_err();
        assert!(err.contains("Suara"), "got {err:?}");
    }

    #[test]
    fn audio_must_match_the_scenes() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0]);
        let err = run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            fake_ai,
            fake_check,
            fake_render,
        )
        .unwrap_err();
        assert!(err.contains("Suara"), "got {err:?}");
    }

    #[test]
    fn cancelled_run_asks_the_ai_for_nothing() {
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
        let cancel = Arc::new(AtomicBool::new(true));
        let mut asked = false;
        let err = run_with(
            &store,
            &ws,
            &id,
            &ctx(cancel),
            Path::new("."),
            StyleMode::Custom,
            |_| {
                asked = true;
                Ok("GOOD".to_string())
            },
            fake_check,
            fake_render,
        )
        .unwrap_err();
        assert_eq!(err, "Dibatalkan");
        assert!(!asked);
        let _ = Ordering::SeqCst;
    }

    /// Real Claude + real renderer. Run: cargo test live_video -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_video_roundtrip() {
        let (_dir, store, ws, id) =
            setup(&["Daun menangkap cahaya", "Akar menyerap air"], &[3.0, 2.5]);
        let renderer = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../renderer");
        run(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            &renderer,
            None,
            true,
            &_dir.path().join("pack"),
        )
        .unwrap();
        let pdir = store.project_dir(&ws, &id).unwrap();
        println!("VIDEO_DIR={}", pdir.display());
        std::mem::forget(_dir);
        assert!(pdir.join("video.mp4").is_file());
        println!(
            "fallback={:?}",
            store.load_project(&ws, &id).unwrap().fallback_scenes
        );
    }
}
