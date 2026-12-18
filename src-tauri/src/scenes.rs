//! Video step: the AI writes one Remotion scene per narration scene, the renderer checks
//! each one, and the checked scenes are rendered into `video.mp4` (silent; audio is added
//! by the combine step).

use crate::claude;
use crate::jobs::JobCtx;
use crate::model::{AudioTrack, Scene, Workspace};
use crate::narration::{self, NarrationFile};
use crate::render::{self, Job, JobActor, JobAsset, JobLine, JobScene};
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

/// Part of every scene hash: scenes written before Lottie assets existed are written again once.
const LOTTIE_MARKER: &str = "lottie-v1";

/// The Lottie assets offered for one scene.
#[derive(Debug, Clone, Default)]
pub struct SceneAssets {
    /// The list Claude reads (see `lottie::catalogue_block`); empty when nothing is offered.
    pub catalogue: String,
    pub offered: Vec<JobAsset>,
    /// Something the user should know, such as LottieFiles not being connected.
    pub note: Option<String>,
}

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

/// An asset a stored scene placed, and the file it was written for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsedAsset {
    pub id: String,
    pub sha256: String,
}

/// One scene in `scenes/manifest.json`. Old manifests hold only the hash.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum ManifestEntry {
    Hash(String),
    Full { hash: String, assets: Vec<UsedAsset> },
}

/// True when the project's scenes were written before Lottie: the next video step rewrites
/// them all (the scene hash gained the `lottie-v1` marker), so the app warns first.
pub fn written_before_lottie(dir: &Path) -> bool {
    let entries: Vec<Option<ManifestEntry>> =
        Store::read_json(&dir.join(SCENES_DIR).join(MANIFEST_FILE)).unwrap_or_default();
    entries.iter().flatten().any(|e| matches!(e, ManifestEntry::Hash(_)))
}

impl ManifestEntry {
    fn hash(&self) -> &str {
        match self {
            ManifestEntry::Hash(h) | ManifestEntry::Full { hash: h, .. } => h,
        }
    }
    fn assets(&self) -> &[UsedAsset] {
        match self {
            ManifestEntry::Hash(_) => &[],
            ManifestEntry::Full { assets, .. } => assets,
        }
    }
}

/// The offered assets whose id appears in the code. Ids are 12 random hex digits, and the
/// validator only lets a scene write them literally, so this finds exactly the placed ones.
pub fn used_assets(code: &str, offered: &[JobAsset]) -> Vec<JobAsset> {
    offered.iter().filter(|a| code.contains(&a.id)).cloned().collect()
}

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
pub(crate) fn style_key(w: &Workspace, root: &Path) -> String {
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
    let said = if s.lines.is_empty() {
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
    let mut text = format!("{}\0{}\0{}\0{LOTTIE_MARKER}", s.title, s.narration, s.visual);
    if !style_key.is_empty() {
        text.push_str(&format!("\0{style_key}"));
    }
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// A stored scene that can be rendered again as it is.
#[derive(Debug, Clone)]
struct Reusable {
    code: String,
    assets: Vec<JobAsset>,
}

/// Scenes from the last successful run whose text has not changed since and whose Lottie
/// assets are all still in the library, unchanged. `lookup` finds an asset by id.
fn reusable_code(
    dir: &Path,
    scenes: &[Scene],
    style_key: &str,
    lookup: &dyn Fn(&str) -> Option<JobAsset>,
) -> Vec<Option<Reusable>> {
    let old: Vec<Option<ManifestEntry>> =
        Store::read_json(&dir.join(SCENES_DIR).join(MANIFEST_FILE)).unwrap_or_default();
    scenes
        .iter()
        .enumerate()
        .map(|(i, scene)| {
            let entry = old.get(i).and_then(|e| e.as_ref())?;
            if entry.hash() != scene_hash(scene, style_key) {
                return None;
            }
            let mut assets = Vec::new();
            for used in entry.assets() {
                let found = lookup(&used.id).filter(|a| a.sha256 == used.sha256)?;
                assets.push(found);
            }
            let code = fs::read_to_string(dir.join(SCENES_DIR).join(scene_file(i)))
                .ok()
                .filter(|code| !code.trim().is_empty())?;
            Some(Reusable { code, assets })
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

/// What the staged run produced, besides the files.
struct Built {
    fallbacks: Vec<usize>,
    /// Per scene, the assets it placed.
    used: Vec<Vec<JobAsset>>,
    notes: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
/// Everything up to and including the render, inside `stage`.
fn build_in_stage(
    stage: &Path,
    workspace: &Workspace,
    scenes: &[Scene],
    tracks: &[AudioTrack],
    ctx: &JobCtx,
    reusable: &[Option<Reusable>],
    style: &str,
    ask_code: &mut impl FnMut(&str) -> Result<String, String>,
    check_scene: &mut impl FnMut(&JobScene) -> Result<(), String>,
    assets_for: &mut dyn FnMut(usize, &Scene) -> SceneAssets,
    cast: &CastInfo,
    render_video: impl FnOnce(&Job) -> Result<(), String>,
) -> Result<Built, String> {
    let (width, height) = workspace.aspect.size();
    let mut job_scenes = Vec::new();
    let mut fallbacks = Vec::new();
    let mut used: Vec<Vec<JobAsset>> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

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
        let candidate = |file: Option<String>, assets: Vec<JobAsset>| JobScene {
            file,
            title: scene.title.clone(),
            narration: scene.narration.clone(),
            duration_in_frames: n_frames,
            assets,
            lines: cast.lines(track),
            actors: cast.actors.clone(),
        };

        if let Some(Some(old)) = reusable.get(i) {
            fs::write(&path, &old.code).map_err(|e| format!("Gagal menulis adegan: {e}"))?;
            job_scenes.push(candidate(Some(path_text), old.assets.clone()));
            used.push(old.assets.clone());
            continue;
        }

        let offer = assets_for(i, scene);
        if let Some(note) = offer.note.filter(|n| !notes.contains(n)) {
            notes.push(note);
        }
        let scene_style = if offer.catalogue.is_empty() {
            style.to_string()
        } else {
            format!("{style}\n\n{}", offer.catalogue.trim_end())
        };
        let code = generate_with_retry(
            |prev| ask_code(&build_scene_input(workspace, scene, n_frames, &scene_style, prev)),
            |code| {
                fs::write(&path, code).map_err(|e| format!("Gagal menulis adegan: {e}"))?;
                check_scene(&candidate(Some(path_text.clone()), offer.offered.clone()))
                    .map_err(|e| format!("{e}\n\nKode sebelumnya:\n{code}"))
            },
        )?;
        if let Some(code) = code {
            let placed = used_assets(&code, &offer.offered);
            job_scenes.push(candidate(Some(path_text), placed.clone()));
            used.push(placed);
        } else {
            let _ = fs::remove_file(&path);
            fallbacks.push(i);
            job_scenes.push(candidate(None, Vec::new()));
            used.push(Vec::new());
        }
    }

    check_cancelled(ctx)?;
    (ctx.progress)(0.8, "Merender video…");
    let mut job_assets: Vec<JobAsset> = Vec::new();
    for asset in used.iter().flatten() {
        if !job_assets.iter().any(|a| a.id == asset.id) {
            job_assets.push(asset.clone());
        }
    }
    let job = Job {
        scenes: job_scenes,
        width,
        height,
        fps: FPS,
        output: stage.join(VIDEO_FILE).to_string_lossy().to_string(),
        assets: job_assets,
        actors: cast.actors.clone(),
    };
    render_video(&job)?;
    Ok(Built { fallbacks, used, notes })
}

/// Moves the staged result into the project, replacing the previous video and scenes.
fn publish(
    stage: &Path,
    dir: &Path,
    scene_count: usize,
    fallbacks: &[usize],
    hashes: &[String],
    used: &[Vec<JobAsset>],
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
                assets: used
                    .get(i)
                    .map(|list| {
                        list.iter()
                            .map(|a| UsedAsset { id: a.id.clone(), sha256: a.sha256.clone() })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect();
    Store::write_json(&scenes_dir.join(MANIFEST_FILE), &manifest)?;
    let video = dir.join(VIDEO_FILE);
    let _ = fs::remove_file(&video);
    // A new silent video: the effects of an earlier Lemo film no longer belong to it.
    let _ = fs::remove_file(dir.join(crate::combine::SFX_FILE));
    fs::rename(stage.join(VIDEO_FILE), &video).map_err(|e| io("Gagal memindahkan video", e))
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
/// Same as [`run`], with the AI, the scene check and the render injected for tests.
/// No Lottie assets are offered.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    root: &Path,
    mode: StyleMode,
    ask_code: impl FnMut(&str) -> Result<String, String>,
    check_scene: impl FnMut(&JobScene) -> Result<(), String>,
    render_video: impl FnOnce(&Job) -> Result<(), String>,
) -> Result<(), String> {
    run_with_assets(
        store,
        ws,
        id,
        ctx,
        root,
        mode,
        ask_code,
        check_scene,
        &mut |_, _| SceneAssets::default(),
        &|_| None,
        render_video,
    )
}

#[allow(clippy::too_many_arguments)]
/// [`run_with`] with Lottie assets: `assets_for` offers assets for a scene that is written
/// anew, `lookup` finds the library's current copy of an asset a stored scene placed.
pub fn run_with_assets(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    root: &Path,
    mode: StyleMode,
    mut ask_code: impl FnMut(&str) -> Result<String, String>,
    mut check_scene: impl FnMut(&JobScene) -> Result<(), String>,
    assets_for: &mut dyn FnMut(usize, &Scene) -> SceneAssets,
    lookup: &dyn Fn(&str) -> Option<JobAsset>,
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
    let cast = cast_info(store, ws, id, &file.scenes)?;
    let (style, key) = if cast.block.is_empty() {
        (style, style_key(&workspace, root))
    } else {
        (
            format!("{style}\n\n{}", cast.block),
            format!("{}\0{}", style_key(&workspace, root), cast.key),
        )
    };
    check_cancelled(ctx)?;

    let staging = dir.join(STAGING_DIR);
    let stage = staging.join("video");
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("Gagal membuat folder kerja: {e}"))?;

    let reusable = reusable_code(&dir, &file.scenes, &key, lookup);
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
        assets_for,
        &cast,
        render_video,
    )
    .and_then(|built| {
        publish(&stage, &dir, file.scenes.len(), &built.fallbacks, &hashes, &built.used)?;
        let mut project = store.load_project(ws, id)?;
        project.fallback_scenes = built.fallbacks;
        project.scene_assets = built
            .used
            .iter()
            .map(|list| list.iter().map(|a| a.id.clone()).collect())
            .collect();
        project.lottie_note = (!built.notes.is_empty()).then(|| built.notes.join(" "));
        store.save_project(ws, &project)
    });

    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir(&staging); // only succeeds when nothing else is staged
    if result.is_ok() {
        (ctx.progress)(1.0, "Video selesai");
    }
    result
}

/// Search words per scene for Lottie assets: one Claude call per video, kept in the project
/// folder until the scenes change. Without an answer the scene's own words are used.
fn lottie_keywords(dir: &Path, scenes: &[Scene], model: Option<&str>, cancel: &std::sync::atomic::AtomicBool) -> Vec<Vec<String>> {
    let input = crate::lottie_auto::keywords_input(scenes);
    let key: String = Sha256::digest(input.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let cache = dir.join(KEYWORDS_FILE);
    if let Ok((saved, words)) = Store::read_json::<(String, Vec<Vec<String>>)>(&cache)
        && saved == key
        && words.len() == scenes.len()
    {
        return words;
    }
    match claude::ask(
        crate::lottie_auto::KEYWORDS_SYSTEM,
        &input,
        crate::lottie_auto::KEYWORDS_SCHEMA,
        model,
        cancel,
    )
    .and_then(|v| crate::lottie_auto::parse_keywords(&v, scenes.len()))
    {
        Ok(words) => {
            let _ = Store::write_json(&cache, &(key, &words));
            words
        }
        Err(_) => vec![Vec::new(); scenes.len()],
    }
}

const KEYWORDS_FILE: &str = "lottie-keywords.json";

#[allow(clippy::too_many_arguments)]
/// `app_dir` holds the Lottie library; `online` is the LottieFiles connection, or why there is none.
pub fn run(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    renderer_dir: &Path,
    claude_model: Option<&str>,
    claude_reads_skills: bool,
    pack_dir: &Path,
    app_dir: &Path,
    online: Result<Box<dyn crate::lottie_auto::Source + '_>, String>,
) -> Result<(), String> {
    let project_dir = store.project_dir(ws, id)?;
    let dir: PathBuf = project_dir.join(STAGING_DIR).join("video");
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

    let library = crate::lottie::Library::open(app_dir);
    let narration_file: Option<NarrationFile> = Store::read_json(&project_dir.join(narration::FILE)).ok();
    let scene_list = narration_file.map(|n| n.scenes).unwrap_or_default();
    let has_library = library.list().map(|l| !l.is_empty()).unwrap_or(false);
    let keywords = if (has_library || online.is_ok()) && !scene_list.is_empty() {
        (ctx.progress)(0.02, "Memilih kata pencarian aset Lottie…");
        lottie_keywords(&project_dir, &scene_list, claude_model, cancel)
    } else {
        vec![Vec::new(); scene_list.len()]
    };
    let count = scene_list.len().max(1);
    let searching = |i: usize| {
        progress(
            0.05 + 0.75 * i as f32 / count as f32,
            &format!("Mencari aset LottieFiles untuk adegan {}", i + 1),
        )
    };
    let mut auto = crate::lottie_auto::Auto::new(&library, &workspace.animation_style, keywords, online, &searching);

    run_with_assets(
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
                assets: scene.assets.clone(),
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
        &mut |i, scene| auto.for_scene(i, scene),
        &|asset_id| crate::lottie_auto::lookup(&library, asset_id),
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
            animation_style: "custom".to_string(),
            video_engine: "remotion".to_string(),
            lemo_style: String::new(),
            dialogue: false,
        }
    }

    fn scene(title: &str) -> Scene {
        Scene {
            title: title.to_string(),
            narration: format!("Narasi {title}."),
            visual: format!("Visual {title}"),
            lines: Vec::new(),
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
            dialogue: false,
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

    // ---- Lottie assets ----

    fn asset(id: &str, sha: &str) -> JobAsset {
        JobAsset { id: id.to_string(), file: format!("/lib/{id}.json"), loops: true, sha256: sha.to_string() }
    }

    const CAT: &str = "aaaaaaaaaaaa";
    const DOG: &str = "bbbbbbbbbbbb";

    /// Offers CAT and DOG to every scene, with a catalogue line naming both.
    fn offer_both(_: usize, _: &Scene) -> SceneAssets {
        SceneAssets {
            catalogue: format!("Aset Lottie yang tersedia:\n- id \"{CAT}\"\n- id \"{DOG}\""),
            offered: vec![asset(CAT, "s1"), asset(DOG, "s2")],
            note: Some("LottieFiles belum terhubung, jadi hanya aset yang sudah ada di pustaka yang dipakai.".into()),
        }
    }

    #[test]
    fn scenes_see_the_catalogue_place_assets_and_the_job_carries_only_used_ones() {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 1.0]);
        let inputs = RefCell::new(Vec::new());
        let checked = RefCell::new(Vec::new());
        let jobs = RefCell::new(Vec::new());
        run_with_assets(
            &store,
            &ws,
            &id,
            &ok_ctx(),
            Path::new("."),
            StyleMode::Custom,
            |input| {
                inputs.borrow_mut().push(input.to_string());
                Ok(if input.contains("Satu") { format!("<Aset id=\"{CAT}\" />") } else { "GOOD".into() })
            },
            |scene| {
                checked.borrow_mut().push(scene.assets.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
                Ok(())
            },
            &mut offer_both,
            &|_| None,
            |job| {
                jobs.borrow_mut().push(serde_json::to_value(job).unwrap());
                fake_render(job)
            },
        )
        .unwrap();
        assert!(inputs.borrow()[0].contains(&format!("id \"{CAT}\"")));
        assert_eq!(checked.borrow()[0], vec![CAT.to_string(), DOG.to_string()], "the check knows every offered id");
        let job = &jobs.borrow()[0];
        assert_eq!(job["assets"], serde_json::json!([{"id": CAT, "file": format!("/lib/{CAT}.json"), "loops": true}]));
        let project = store.load_project(&ws, &id).unwrap();
        assert_eq!(project.scene_assets, vec![vec![CAT.to_string()], vec![]]);
        assert!(project.lottie_note.unwrap().contains("belum terhubung"));
        let manifest: serde_json::Value =
            Store::read_json(&store.project_dir(&ws, &id).unwrap().join("scenes/manifest.json")).unwrap();
        assert_eq!(manifest[0]["assets"], serde_json::json!([{"id": CAT, "sha256": "s1"}]));
    }

    #[test]
    fn a_scene_without_offers_gets_exactly_the_plain_input() {
        let (_dir, store, ws, id) = setup(&["Satu"], &[1.0]);
        let inputs = RefCell::new(Vec::new());
        run_with(&store, &ws, &id, &ok_ctx(), Path::new("."), StyleMode::Custom,
            |input| { inputs.borrow_mut().push(input.to_string()); Ok("GOOD".into()) },
            fake_check, fake_render).unwrap();
        let expected = build_scene_input(&workspace(), &scene("Satu"), 30, "Aturan visual:\nlatar putih, warna solid", None);
        assert_eq!(inputs.borrow()[0], expected);
        assert!(store.load_project(&ws, &id).unwrap().lottie_note.is_none());
    }

    /// Runs once with CAT placed in scene one, then again with `lookup`; returns how many scenes asked the AI.
    fn rerun_with_lookup(lookup: &dyn Fn(&str) -> Option<JobAsset>) -> (usize, serde_json::Value) {
        let (_dir, store, ws, id) = setup(&["Satu", "Dua"], &[1.0, 1.0]);
        let ai = |input: &str| -> Result<String, String> {
            Ok(if input.contains("Satu") { format!("<Aset id=\"{CAT}\" />") } else { "GOOD".into() })
        };
        run_with_assets(&store, &ws, &id, &ok_ctx(), Path::new("."), StyleMode::Custom, ai, |_| Ok(()),
            &mut offer_both, &|_| None, fake_render).unwrap();
        let asked = std::cell::Cell::new(0);
        let job = RefCell::new(serde_json::Value::Null);
        run_with_assets(&store, &ws, &id, &ok_ctx(), Path::new("."), StyleMode::Custom,
            |input| { asked.set(asked.get() + 1); ai(input) }, |_| Ok(()),
            &mut offer_both, lookup,
            |j| { *job.borrow_mut() = serde_json::to_value(j).unwrap(); fake_render(j) }).unwrap();
        (asked.get(), job.into_inner())
    }

    #[test]
    fn a_scene_whose_asset_is_unchanged_is_reused_with_its_asset() {
        let (asked, job) = rerun_with_lookup(&|id| (id == CAT).then(|| asset(CAT, "s1")));
        assert_eq!(asked, 0);
        assert_eq!(job["assets"][0]["id"], CAT);
    }

    #[test]
    fn a_changed_or_deleted_asset_rewrites_only_its_scene() {
        let (asked, _) = rerun_with_lookup(&|id| (id == CAT).then(|| asset(CAT, "changed")));
        assert_eq!(asked, 1);
        let (asked, _) = rerun_with_lookup(&|_| None);
        assert_eq!(asked, 1);
    }

    #[test]
    fn old_manifests_with_bare_hashes_still_load() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(!written_before_lottie(tmp.path()));
        std::fs::create_dir_all(tmp.path().join(SCENES_DIR)).unwrap();
        std::fs::write(tmp.path().join(SCENES_DIR).join(MANIFEST_FILE), r#"[{"hash": "def", "assets": []}, null]"#).unwrap();
        assert!(!written_before_lottie(tmp.path()));
        std::fs::write(tmp.path().join(SCENES_DIR).join(MANIFEST_FILE), r#"["abc", null]"#).unwrap();
        assert!(written_before_lottie(tmp.path()));
        let entries: Vec<Option<ManifestEntry>> = serde_json::from_str(r#"["abc", null, {"hash": "def", "assets": []}]"#).unwrap();
        assert_eq!(entries[0].as_ref().unwrap().hash(), "abc");
        assert!(entries[1].is_none());
        assert_eq!(entries[2].as_ref().unwrap().hash(), "def");
    }

    #[test]
    fn used_assets_finds_ids_written_in_the_code() {
        let offered = vec![asset(CAT, "1"), asset(DOG, "2")];
        let used = used_assets(&format!("<Aset id={{\"{DOG}\"}} />"), &offered);
        assert_eq!(used, vec![asset(DOG, "2")]);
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
            _dir.path(),
            Err(crate::lottie_auto::NOT_CONNECTED.to_string()),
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
