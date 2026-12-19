//! Video step: the AI writes one Remotion scene per narration scene, the renderer checks
//! each one, and the checked scenes are rendered into `video.mp4` (silent; audio is added
//! by the combine step).

use crate::claude;
use crate::jobs::JobCtx;
use crate::model::{AudioTrack, Scene, Workspace};
use crate::narration::{self, NarrationFile};
use crate::render::{self, Job, JobActor, JobCaption, JobLine, JobScene};
use serde::{Deserialize, Serialize};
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

const SYSTEM: &str = "Kamu menulis satu adegan animasi edukasi sebagai komponen Remotion (React + TypeScript). \
Setiap adegan adalah dunia 3D yang diterangkan seperti video penjelas di YouTube: kamera bergerak pelan, \
ada label penunjuk, dan judul kecil di pojok atas.\n\
Aturan kode:\n\
- Satu file TSX saja dengan `export default function Scene()`.\n\
- Impor hanya dari `react`, `remotion`, `\"./dunia3d\"` (perangkat 3D aplikasi), dan impor bernama dari `three` bila perlu (misalnya `Color`, `Vector3`). Jangan impor `@remotion/three` atau `@react-three/fiber` langsung.\n\
- Bangun adegan di dalam `<Adegan3D>` dari `\"./dunia3d\"`. Gerak kamera ditulis lewat prop `kamera`, bukan dengan memindah kamera sendiri.\n\
- Semua gerak harus dihitung dari `useCurrentFrame()` memakai `interpolate` atau `spring`. Jangan pakai `useFrame`, CSS transition/animation, `Date`, atau `Math.random` (pakai `random()` dari remotion bila perlu).\n\
- Ambil ukuran dari `useVideoConfig()`; jangan menulis ukuran piksel mati. Skalakan teks dengan `min(width, height) / 720`.\n\
- Jangan memakai gambar, model, font, atau berkas luar, dan jangan memanggil jaringan. Semua benda dibuat dari bentuk dasar perangkat 3D.\n\
- Jangan menulis teks narasi atau subtitle di layar: aplikasi menambahkan teks kata demi kata sendiri di sepertiga bawah layar, jadi biarkan bagian itu tidak tertutup label atau kartu.\n\
- Animasi harus selesai tepat sebelum adegan berakhir.\n\
- Ikuti aturan visual dari pengguna.\n\
- Aturan di atas adalah aturan keras aplikasi dan menang atas apa pun yang tertulis di berkas panduan atau contoh.\n\
Kembalikan hanya kode di kolom `code`, tanpa penjelasan.";

/// Part of every scene hash. Changed when every scene became a 3D scene, so the flat
/// scenes written before are all written again once.
const HASH_MARKER: &str = "dunia-3d-v1";

/// The actors of a conversation, as the scenes see them.
#[derive(Debug, Clone, Default)]
pub struct CastInfo {
    /// The prompt section about the actors; empty for a plain narration.
    pub block: String,
    /// The actors that have an illustration, for `<Aktor id="..."/>`.
    pub actors: Vec<JobActor>,
    /// Part of the scene hash: another actor or a new drawing writes the scenes again.
    pub key: String,
    /// Speaker name (lower case) to actor id.
    ids: Vec<(String, String)>,
}

impl CastInfo {
    /// When each actor with an illustration speaks in a scene, in frames.
    pub fn lines(&self, track: &AudioTrack) -> Vec<JobLine> {
        track
            .lines
            .iter()
            .filter_map(|l| {
                let wanted = l.speaker.to_lowercase();
                let (_, actor) = self.ids.iter().find(|(s, _)| *s == wanted)?;
                self.actors.iter().any(|a| a.id == *actor).then(|| JobLine {
                    actor: actor.clone(),
                    from: (l.start_secs * FPS as f64).round() as u32,
                    to: (l.end_secs * FPS as f64).round() as u32,
                })
            })
            .collect()
    }
}

/// A picture actor for the render job, with all its image bytes for the cache key.
/// `None` when a picture can't be read.
fn picture_actor(id: &str, dir: &std::path::Path) -> Option<(JobActor, Vec<u8>)> {
    let mut images = std::collections::BTreeMap::new();
    let mut bytes = Vec::new();
    for e in crate::anime::EXPRESSIONS {
        let closed = crate::anime::pose_files(dir, e).0;
        // Without an open-mouth picture the actor keeps its mouth closed while speaking.
        let open = crate::anime::speaking_picture(dir, e);
        bytes.extend(fs::read(&closed).ok()?);
        bytes.extend(fs::read(&open).ok()?);
        images.insert(
            e.to_string(),
            render::JobPose {
                diam: closed.to_string_lossy().to_string(),
                bicara: open.to_string_lossy().to_string(),
            },
        );
    }
    Some((JobActor { id: id.to_string(), file: None, images: Some(images) }, bytes))
}

/// Reads the project's actors. A plain narration gives an empty [`CastInfo`].
pub fn cast_info(store: &Store, ws: &str, id: &str, scenes: &[Scene]) -> Result<CastInfo, String> {
    if scenes.iter().all(|s| s.lines.is_empty()) {
        return Ok(CastInfo::default());
    }
    let castings = crate::cast::castings(store, ws, id)?;
    let mut info = CastInfo::default();
    let mut drawn = Vec::new();
    let mut undrawn = Vec::new();
    let mut key = Vec::new();
    for c in &castings {
        let files = crate::actors::art_files(store, ws, &c.actor.id)?;
        info.ids.push((c.speaker.to_lowercase(), c.actor.id.clone()));
        if info.actors.iter().any(|a| a.id == c.actor.id) {
            continue;
        }
        let drawing = match crate::actors::art(&files) {
            crate::actors::Art::Images(dir) => picture_actor(&c.actor.id, &dir),
            crate::actors::Art::Code(path) => fs::read(&path).ok().map(|code| {
                let file = path.to_string_lossy().to_string();
                (JobActor { id: c.actor.id.clone(), file: Some(file), images: None }, code)
            }),
            crate::actors::Art::None => None,
        };
        match drawing {
            Some((actor, bytes)) => {
                let digest: String = Sha256::digest(&bytes).iter().take(6).map(|b| format!("{b:02x}")).collect();
                key.push(format!("{}={}:{digest}", c.speaker, c.actor.id));
                info.actors.push(actor);
                drawn.push(format!("- id \"{}\": {} ({})", c.actor.id, c.speaker, c.actor.appearance.replace('\n', " ")));
            }
            None => {
                key.push(format!("{}={}:{}", c.speaker, c.actor.id, c.actor.appearance));
                undrawn.push(format!("- {}: {}", c.speaker, c.actor.appearance.replace('\n', " ")));
            }
        }
    }
    let mut block = String::from(
        "AKTOR\nAdegan ini bagian dari percakapan. Tampilkan tokoh yang sedang berbicara dengan jelas, \
         dan tokoh lain yang ikut di adegan boleh tetap terlihat.",
    );
    if !drawn.is_empty() {
        block.push_str(
            "\nTokoh berikut sudah punya gambar tetap (lembar karakter). Pakai gambar itu, jangan menggambar \
             ulang tokohnya sendiri: `import { Aktor } from \"./aktor\";` lalu misalnya \
             `<Aktor id=\"...\" style={{ position: \"absolute\", left: ..., bottom: ..., width: ..., height: ... }} />`. \
             Atribut lain yang boleh hanya `ekspresi` (\"biasa\" | \"senang\" | \"kaget\" | \"serius\" | \"sedih\") \
             dan `arah` (\"kiri\" | \"kanan\"), ditulis langsung sebagai teks. Mulut tokoh bergerak sendiri \
             tepat saat suaranya terdengar, jadi jangan mengatur waktu bicara. Tulis id persis seperti di daftar:\n",
        );
        block.push_str(&drawn.join("\n"));
    }
    if !undrawn.is_empty() {
        block.push_str(
            "\nTokoh berikut belum punya gambar. Gambar sendiri dengan SVG sesuai penampilannya, \
             dan buat sama persis di setiap adegan:\n",
        );
        block.push_str(&undrawn.join("\n"));
    }
    info.block = block;
    info.key = key.join("|");
    Ok(info)
}

/// One scene in `scenes/manifest.json`. The oldest manifests hold only the hash (their
/// hash has no [`HASH_MARKER`], so they never match). Manifests from when scenes could place
/// Lottie animations list them under `assets`; such a scene is written again, because the
/// animation player is gone.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum ManifestEntry {
    Hash(String),
    Full {
        hash: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        assets: Vec<Value>,
        /// The style the scene was written for; empty for scenes from before 3D.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        gaya: String,
    },
}

/// True when the project's scenes were written before every scene became 3D, so the next
/// video step rewrites them all and the app warns first.
pub fn rewrites_all_scenes(dir: &Path) -> bool {
    let entries: Vec<Option<ManifestEntry>> =
        Store::read_json(&dir.join(SCENES_DIR).join(MANIFEST_FILE)).unwrap_or_default();
    entries
        .iter()
        .flatten()
        .any(|e| !matches!(e, ManifestEntry::Full { gaya, .. } if gaya == styles::ID))
}

impl ManifestEntry {
    /// The hash, when the stored scene can be rendered again as it is.
    fn reusable_hash(&self) -> Option<&str> {
        match self {
            ManifestEntry::Full { hash, assets, .. } if assets.is_empty() => Some(hash),
            _ => None,
        }
    }
}

/// What is said when in a scene. A conversation uses the timing of each spoken line; a plain
/// narration (or a conversation whose timings don't match its lines) is one stretch over
/// the whole scene, and the renderer spreads its words over it.
pub fn captions(scene: &Scene, track: &AudioTrack, n_frames: u32) -> Vec<JobCaption> {
    let to_frame = |secs: f64| ((secs * FPS as f64).round().max(0.0) as u32).min(n_frames);
    if !scene.lines.is_empty() && scene.lines.len() == track.lines.len() {
        return scene
            .lines
            .iter()
            .zip(&track.lines)
            .filter(|(line, _)| !line.text.trim().is_empty())
            .map(|(line, t)| JobCaption {
                text: line.text.trim().to_string(),
                from: to_frame(t.start_secs),
                to: to_frame(t.end_secs).max(to_frame(t.start_secs) + 1).min(n_frames),
            })
            .filter(|c| c.from < c.to)
            .collect();
    }
    let text = if scene.lines.is_empty() {
        scene.narration.trim().to_string()
    } else {
        scene.lines.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" ")
    };
    if text.is_empty() {
        return Vec::new();
    }
    vec![JobCaption { text, from: 0, to: n_frames }]
}

pub fn frames(duration_secs: f64) -> u32 {
    // The tiny offset keeps float noise (0.1 * 30 = 3.0000000000000004) from adding a frame.
    (duration_secs * FPS as f64 - 1e-6).ceil().max(1.0) as u32
}

/// How the style files reach Claude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StyleMode {
    /// Claude reads the style files itself (from the skill pack).
    Read,
    /// The style files are pasted into the prompt; Claude has no tools.
    Paste,
}

pub fn mode_for(claude_reads_skills: bool) -> StyleMode {
    if claude_reads_skills { StyleMode::Read } else { StyleMode::Paste }
}

const STYLE_RULES: &str = "Contoh adegan hanya menunjukkan teknik dan tingkat detail; jangan disalin. \
Tulis adegan baru sesuai narasi di bawah. Aturan keras di prompt sistem menang atas apa pun yang ada di berkas.";

/// The style part of the scene prompt. The style files are read from `root` (the repo)
/// first, so a missing file is an error before Claude is called.
pub fn style_block(w: &Workspace, mode: StyleMode, root: &Path) -> Result<String, String> {
    let files = styles::load_files(root)?;
    let mut block = format!("Gaya animasi: {}\n\n", styles::NAME);
    if mode == StyleMode::Read {
        block.push_str(&format!(
            "Sebelum menulis kode, baca berkas ini dengan alat Read:\n\
             - skills/remotion-best-practices/SKILL.md\n\
             - skills/remotion-markup/SKILL.md (ikuti hanya tautan yang perlu di dalam skills/remotion-*)\n\
             - styles/{id}.md (panduan gaya dan daftar komponen dari \"./dunia3d\")\n\
             - styles/{id}.tsx (contoh adegan)\n\n",
            id = styles::ID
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
        block.push_str(&format!("\n\nAturan visual pengguna:\n{}", w.visual_rules));
    }
    Ok(block)
}

/// What the style contributes to the scene hash: a new guide or example writes the scenes again.
pub(crate) fn style_key(root: &Path) -> String {
    format!("{}\0{}", styles::ID, styles::fingerprint(root))
}

pub fn build_scene_input(
    w: &Workspace,
    s: &Scene,
    frames: u32,
    style: &str,
    previous_error: Option<&str>,
) -> String {
    let (width, height) = w.aspect.size();
    let said = if s.sung {
        format!(
            "Bagian lagu anak (dinyanyikan; aplikasi menampilkan liriknya di layar, jadi jangan menulis \
             lirik di adegan). Lirik bagian ini:\n{}",
            s.narration
        )
    } else if s.lines.is_empty() {
        format!("Narasi: {}", s.narration)
    } else {
        format!("Percakapan (urutan bicara):\n{}", s.narration)
    };
    let mut input = format!(
        "{style}\n\nJudul adegan: {title}\n{said}\nGambaran visual: {visual}\n\n\
         Durasi: {frames} frame pada {FPS} fps ({secs:.1} detik). Ukuran video: {width}x{height}.",
        title = s.title,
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
    let text = format!("{}\0{}\0{}\0{HASH_MARKER}\0{style_key}", s.title, s.narration, s.visual);
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The code of the scenes from the last successful run whose text has not changed since.
fn reusable_code(dir: &Path, scenes: &[Scene], style_key: &str) -> Vec<Option<String>> {
    let old: Vec<Option<ManifestEntry>> =
        Store::read_json(&dir.join(SCENES_DIR).join(MANIFEST_FILE)).unwrap_or_default();
    scenes
        .iter()
        .enumerate()
        .map(|(i, scene)| {
            let entry = old.get(i).and_then(|e| e.as_ref())?;
            if entry.reusable_hash()? != scene_hash(scene, style_key) {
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
/// Everything up to and including the render, inside `stage`. Returns the scenes that fell
/// back to the template.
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
    cast: &CastInfo,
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
            lines: cast.lines(track),
            captions: captions(scene, track, n_frames),
            actors: cast.actors.clone(),
        };

        if let Some(Some(old)) = reusable.get(i) {
            fs::write(&path, old).map_err(|e| format!("Gagal menulis adegan: {e}"))?;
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
        actors: cast.actors.clone(),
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
    let manifest: Vec<Option<ManifestEntry>> = hashes
        .iter()
        .enumerate()
        .map(|(i, h)| {
            (!fallbacks.contains(&i)).then(|| ManifestEntry::Full {
                hash: h.clone(),
                assets: Vec::new(),
                gaya: styles::ID.to_string(),
            })
        })
        .collect();
    Store::write_json(&scenes_dir.join(MANIFEST_FILE), &manifest)?;
    let video = dir.join(VIDEO_FILE);
    let _ = fs::remove_file(&video);
    // Sound effects left by the old Lemo engine never belong to a new video.
    let _ = fs::remove_file(dir.join("sfx.wav"));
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
    let for_kids = store.load_project(ws, id)?.for_kids;
    let style = format!(
        "{}{}",
        style_block(&workspace, mode, root)?,
        crate::kids::visual(for_kids)
    );
    let base_key = format!("{}{}", style_key(root), crate::kids::key(for_kids));
    let cast = cast_info(store, ws, id, &file.scenes)?;
    let (style, key) = if cast.block.is_empty() {
        (style, base_key)
    } else {
        (
            format!("{style}\n\n{}", cast.block),
            format!("{base_key}\0{}", cast.key),
        )
    };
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
        &cast,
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
    let project_dir = store.project_dir(ws, id)?;
    let dir: PathBuf = project_dir.join(STAGING_DIR).join("video");
    let check_job = dir.join("check-job.json");
    let render_job = dir.join("job.json");
    let workspace = store.load_workspace(ws)?;
    let size = workspace.aspect.size();
    let mode = mode_for(claude_reads_skills);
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
                actors: scene.actors.clone(),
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
    use crate::model::{Aspect, AudioTrack, Line, LineTiming, Scene, Workspace};
    use crate::narration::NarrationFile;
    use crate::tts;
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_picture_actor_carries_every_expression_and_changes_key_with_the_pictures() {
        let d = tempfile::tempdir().unwrap();
        assert!(picture_actor("raka", d.path()).is_none(), "no pictures, no actor");
        for e in crate::anime::EXPRESSIONS {
            let (closed, open) = crate::anime::pose_files(d.path(), e);
            fs::write(&closed, format!("{e}-tutup")).unwrap();
            fs::write(&open, format!("{e}-buka")).unwrap();
        }
        let (actor, bytes) = picture_actor("raka", d.path()).unwrap();
        assert_eq!(actor.file, None);
        let images = actor.images.unwrap();
        assert_eq!(images.len(), crate::anime::EXPRESSIONS.len());
        assert!(images["kaget"].bicara.ends_with("kaget-bicara.png"));
        let json = serde_json::to_value(JobActor { id: "x".into(), file: None, images: Some(images) }).unwrap();
        assert!(json.get("file").is_none(), "a picture actor sends no file");

        fs::write(crate::anime::pose_files(d.path(), "sedih").1, "baru").unwrap();
        let (_, changed) = picture_actor("raka", d.path()).unwrap();
        assert_ne!(bytes, changed, "a new picture changes the render key");
    }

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
            dialogue: false,
        }
    }

    fn scene(title: &str) -> Scene {
        Scene {
            title: title.to_string(),
            narration: format!("Narasi {title}."),
            visual: format!("Visual {title}"),
            lines: Vec::new(),
            sung: false,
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

    #[test]
    fn scene_input_puts_the_style_before_the_scene() {
        let w = workspace();
        let input = build_scene_input(&w, &scene("Daun"), 90, "GAYA", None);
        let today = "GAYA\n\nJudul adegan: Daun\nNarasi: Narasi Daun.\nGambaran visual: Visual Daun\n\nDurasi: 90 frame pada 30 fps (3.0 detik). Ukuran video: 1280x720.";
        assert_eq!(input, today);
        let retry = build_scene_input(&w, &scene("Daun"), 90, "GAYA", Some("rusak"));
        assert_eq!(
            retry,
            format!(
                "{today}\n\nPERCOBAAN SEBELUMNYA GAGAL. Perbaiki masalah berikut dan tulis ulang kode lengkap:\nrusak"
            )
        );
    }

    #[test]
    fn system_prompt_asks_for_3d_and_no_subtitles() {
        for needle in ["<Adegan3D>", "`\"./dunia3d\"`", "useFrame", "subtitle", "sepertiga bawah"] {
            assert!(SYSTEM.contains(needle), "missing {needle:?}");
        }
    }

    #[test]
    fn read_mode_names_the_pack_files_and_the_no_copy_rule() {
        let style = style_block(&workspace(), StyleMode::Read, &real_root()).unwrap();
        for needle in [
            "Gaya animasi: Dunia 3D",
            "skills/remotion-best-practices/SKILL.md",
            "skills/remotion-markup/SKILL.md",
            "styles/dunia-3d.md",
            "styles/dunia-3d.tsx",
            "jangan disalin",
            "Aturan keras di prompt sistem menang",
            "Aturan visual pengguna:\nlatar putih, warna solid",
        ] {
            assert!(style.contains(needle), "missing {needle:?} in:\n{style}");
        }
        for repo_path in [".claude/", "renderer/styles"] {
            assert!(!style.contains(repo_path), "{repo_path} leaked:\n{style}");
        }
        let mut blank = workspace();
        blank.visual_rules = "  \n".to_string();
        let style = style_block(&blank, StyleMode::Read, &real_root()).unwrap();
        assert!(!style.contains("Aturan visual pengguna"));
    }

    #[test]
    fn paste_mode_contains_guide_and_example_text_and_no_paths_to_read() {
        let files = styles::load_files(&real_root()).unwrap();
        let style = style_block(&workspace(), StyleMode::Paste, &real_root()).unwrap();
        assert!(style.contains(files.guide.trim()));
        assert!(style.contains(files.example.trim()));
        assert!(style.contains("jangan disalin"));
        assert!(style.contains("Aturan keras di prompt sistem menang"));
        assert!(style.contains("Aturan visual pengguna:\nlatar putih, warna solid"));
        for path in ["styles/dunia-3d.md", "SKILL.md", "skills/"] {
            assert!(!style.contains(path), "{path} in paste mode");
        }
    }

    #[test]
    fn the_setting_picks_read_or_paste() {
        assert_eq!(mode_for(true), StyleMode::Read);
        assert_eq!(mode_for(false), StyleMode::Paste);
    }

    #[test]
    fn missing_style_files_are_an_error_before_any_call() {
        let empty = tempfile::tempdir().unwrap();
        for mode in [StyleMode::Read, StyleMode::Paste] {
            let err = style_block(&workspace(), mode, empty.path()).unwrap_err();
            assert!(err.contains("dunia-3d.md"), "got {err:?}");
            assert!(err.contains("tidak bisa dibaca"), "got {err:?}");
        }
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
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
        assert!(err.contains("dunia-3d.md"), "got {err:?}");
        assert!(!asked);
    }

    #[test]
    fn scenes_are_reused_and_read_and_paste_share_them() {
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
        go(StyleMode::Paste);
        assert_eq!(count.replace(0), 2);
        go(StyleMode::Paste);
        assert_eq!(count.replace(0), 0, "same style reuses scenes");
        go(StyleMode::Read);
        assert_eq!(count.replace(0), 0, "read and paste share one style");
    }

    #[test]
    fn flat_scenes_from_before_3d_are_written_again() {
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
        let pdir = store.project_dir(&ws, &id).unwrap();
        // A scene written for the old "custom" style: its hash had no style part.
        let s = scene("Satu");
        let old = {
            let text = format!("{}\0{}\0{}\0lottie-v1", s.title, s.narration, s.visual);
            let d = Sha256::digest(text.as_bytes());
            d.iter().take(8).map(|b| format!("{b:02x}")).collect::<String>()
        };
        fs::create_dir_all(pdir.join(SCENES_DIR)).unwrap();
        fs::write(pdir.join(SCENES_DIR).join(scene_file(0)), "OLD").unwrap();
        let manifest = vec![Some(ManifestEntry::Full { hash: old, assets: Vec::new(), gaya: String::new() })];
        Store::write_json(&pdir.join(SCENES_DIR).join(MANIFEST_FILE), &manifest).unwrap();
        assert!(rewrites_all_scenes(&pdir), "the app warns before rewriting");
        let mut asked = 0;
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            &real_root(),
            StyleMode::Paste,
            |_| {
                asked += 1;
                Ok("GOOD".to_string())
            },
            fake_check,
            fake_render,
        )
        .unwrap();
        assert_eq!(asked, 1);
        assert!(!rewrites_all_scenes(&pdir), "3D scenes need no warning");
    }

    #[test]
    fn fingerprint_of_a_changed_guide_changes_the_scene_hash() {
        let s = scene("Satu");
        assert_ne!(
            scene_hash(&s, "dunia-3d\0aaa"),
            scene_hash(&s, "dunia-3d\0bbb")
        );
    }

    // ---- captions ----

    #[test]
    fn a_plain_scene_is_one_caption_over_the_whole_scene() {
        let track = AudioTrack { file: String::new(), duration_secs: 3.0, lines: Vec::new() };
        let c = captions(&scene("Daun"), &track, 90);
        assert_eq!(c, vec![JobCaption { text: "Narasi Daun.".into(), from: 0, to: 90 }]);
        let mut empty = scene("Daun");
        empty.narration = "  ".into();
        assert!(captions(&empty, &track, 90).is_empty());
    }

    #[test]
    fn a_conversation_captions_each_line_at_its_time() {
        let mut s = scene("Obrolan");
        s.lines = vec![
            Line { speaker: "Raka".into(), text: "Halo semua.".into() },
            Line { speaker: "Ilsa".into(), text: " Hai! ".into() },
        ];
        let timing = |speaker: &str, a: f64, b: f64| LineTiming {
            speaker: speaker.into(),
            start_secs: a,
            end_secs: b,
        };
        let track = AudioTrack {
            file: String::new(),
            duration_secs: 3.0,
            lines: vec![timing("Raka", 0.0, 1.2), timing("Ilsa", 1.5, 9.0)],
        };
        assert_eq!(
            captions(&s, &track, 90),
            vec![
                JobCaption { text: "Halo semua.".into(), from: 0, to: 36 },
                JobCaption { text: "Hai!".into(), from: 45, to: 90 },
            ]
        );
        // Timings that don't match the lines: the whole text over the whole scene.
        let short = AudioTrack { lines: vec![timing("Raka", 0.0, 1.0)], ..track };
        assert_eq!(
            captions(&s, &short, 90),
            vec![JobCaption { text: "Halo semua. Hai!".into(), from: 0, to: 90 }]
        );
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
            song: None,
        };
        Store::write_json(&pdir.join(narration::FILE), &file).unwrap();
        let tracks: Vec<AudioTrack> = seconds
            .iter()
            .enumerate()
            .map(|(i, s)| AudioTrack {
                file: format!("scene-{i}.mp3"),
                duration_secs: *s,
                lines: Vec::new(),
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
            &real_root(),
            StyleMode::Paste,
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
    fn switching_a_project_to_kids_writes_its_scenes_again_with_the_kids_rules() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 2.0]);
        let go = |asked: &RefCell<Vec<String>>| {
            run_with(
                &store,
                &ws,
                &id,
                &ok_ctx(),
                &real_root(),
                StyleMode::Paste,
                |input| {
                    asked.borrow_mut().push(input.to_string());
                    fake_ai(input)
                },
                fake_check,
                fake_render,
            )
            .unwrap();
        };
        let first = RefCell::new(Vec::new());
        go(&first);
        assert_eq!(first.borrow().len(), 2);
        assert!(
            first
                .borrow()
                .iter()
                .all(|i| !i.contains(crate::kids::VISUAL))
        );

        let mut p = store.load_project(&ws, &id).unwrap();
        p.for_kids = true;
        store.save_project(&ws, &p).unwrap();
        let second = RefCell::new(Vec::new());
        go(&second);
        assert_eq!(second.borrow().len(), 2, "both scenes are written again");
        assert!(
            second
                .borrow()
                .iter()
                .all(|i| i.contains(crate::kids::VISUAL))
        );
    }

    #[test]
    fn rerun_reuses_unchanged_scenes_without_asking_the_ai() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 2.0]);
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            &real_root(),
            StyleMode::Paste,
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
                lines: Vec::new(),
            },
            AudioTrack {
                file: "b.mp3".to_string(),
                duration_secs: 0.5,
                lines: Vec::new(),
            },
        ];
        Store::write_json(&pdir.join(tts::AUDIO_FILE), &tracks).unwrap();

        let jobs = RefCell::new(Vec::new());
        run_with(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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
            &real_root(),
            StyleMode::Paste,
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

    // ---- Scenes from when Lottie animations existed ----

    #[test]
    fn a_scene_gets_exactly_the_plain_input() {
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
        let inputs = RefCell::new(Vec::new());
        run_with(&store, &ws, &id, &ok_ctx(), &real_root(), StyleMode::Paste,
            |input| { inputs.borrow_mut().push(input.to_string()); Ok("GOOD".into()) },
            fake_check, fake_render).unwrap();
        let style = style_block(&workspace(), StyleMode::Paste, &real_root()).unwrap();
        let expected = build_scene_input(&workspace(), &scene("Satu"), 30, &style, None);
        assert_eq!(inputs.borrow()[0], expected);
        let manifest: serde_json::Value =
            Store::read_json(&store.project_dir(&ws, &id).unwrap().join("scenes/manifest.json")).unwrap();
        assert!(manifest[0].get("assets").is_none(), "new manifests list no assets: {manifest}");
    }

    #[test]
    fn a_stored_scene_that_placed_a_lottie_animation_is_written_again() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 1.0]);
        run_with(&store, &ws, &id, &ok_ctx(), &real_root(), StyleMode::Paste,
            |_| Ok("GOOD".into()), fake_check, fake_render).unwrap();
        // What a project made while Lottie existed looks like: scene one placed an animation.
        let path = store.project_dir(&ws, &id).unwrap().join(SCENES_DIR).join(MANIFEST_FILE);
        let mut manifest: serde_json::Value = Store::read_json(&path).unwrap();
        manifest[0]["assets"] = serde_json::json!([{"id": "aaaaaaaaaaaa", "sha256": "s1"}]);
        manifest[1]["assets"] = serde_json::json!([]);
        Store::write_json(&path, &manifest).unwrap();

        let asked = RefCell::new(Vec::new());
        run_with(&store, &ws, &id, &ok_ctx(), &real_root(), StyleMode::Paste,
            |input| { asked.borrow_mut().push(input.contains("Satu")); Ok("GOOD".into()) },
            fake_check, fake_render).unwrap();
        assert_eq!(*asked.borrow(), vec![true], "only the scene with the animation is written again");
        let manifest: serde_json::Value = Store::read_json(&path).unwrap();
        assert!(manifest[0].get("assets").is_none());
    }

    #[test]
    fn old_manifests_still_load() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!rewrites_all_scenes(tmp.path()));
        std::fs::create_dir_all(tmp.path().join(SCENES_DIR)).unwrap();
        std::fs::write(tmp.path().join(SCENES_DIR).join(MANIFEST_FILE), r#"[{"hash": "def", "gaya": "dunia-3d"}, null]"#).unwrap();
        assert!(!rewrites_all_scenes(tmp.path()));
        // Scenes from before 3D (no style) are written again once.
        std::fs::write(tmp.path().join(SCENES_DIR).join(MANIFEST_FILE), r#"[{"hash": "def", "assets": []}, {"hash": "ghi"}, null]"#).unwrap();
        assert!(rewrites_all_scenes(tmp.path()));
        std::fs::write(tmp.path().join(SCENES_DIR).join(MANIFEST_FILE), r#"["abc", null]"#).unwrap();
        assert!(rewrites_all_scenes(tmp.path()));
        let entries: Vec<Option<ManifestEntry>> = serde_json::from_str(
            r#"["abc", null, {"hash": "def", "assets": []}, {"hash": "ghi"}, {"hash": "jkl", "assets": [{"id": "x", "sha256": "y"}]}]"#,
        )
        .unwrap();
        assert_eq!(entries[0].as_ref().unwrap().reusable_hash(), None, "bare hashes are too old");
        assert!(entries[1].is_none());
        assert_eq!(entries[2].as_ref().unwrap().reusable_hash(), Some("def"));
        assert_eq!(entries[3].as_ref().unwrap().reusable_hash(), Some("ghi"));
        assert_eq!(entries[4].as_ref().unwrap().reusable_hash(), None, "it placed a Lottie animation");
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
