//! Thumbnail of a project (`thumbnail.jpg`). It is the poster of the players in the app, goes
//! into the export package and is sent to YouTube after an upload.
//!
//! Where the picture comes from, first match wins:
//! 1. **Own upload** (`thumbnail-sendiri.jpg`): the user's picture, never drawn over.
//! 2. **3D scene** (`thumbnail-adegan.tsx` + `thumbnail-rancangan.json`): after the caption step
//!    Claude writes one Dunia 3D scene made to be a still (one big subject, room for text) and a
//!    short text; the app draws the text over the last frame (`renderer/TeksThumbnail.tsx`).
//!    Claude is asked again only when the narration changes or the user asks.
//! 3. **Template**: a frame of the video with the title from a fixed template (no AI).
//! 4. **Plain frame**, when the renderer fails.
//!
//! Size: 1920x1080, or 1080x1920 for 9:16 (Shorts), under 2 MB. Spec:
//! `docs/superpowers/specs/2026-12-18-thumbnail-3d-design.md`.

use crate::model::Aspect;
use crate::process;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const FILE: &str = "thumbnail.jpg";
/// What the current thumbnail was drawn from, so it is only redrawn when that changes.
const META_FILE: &str = "thumbnail.json";
const FRAME_FILE: &str = "thumbnail-frame.jpg";
/// The user's own picture, already converted to the thumbnail size.
pub const OWN_FILE: &str = "thumbnail-sendiri.jpg";
/// The 3D scene Claude wrote for the thumbnail.
pub const SCENE_FILE: &str = "thumbnail-adegan.tsx";
/// Text, highlighted word and state of the 3D thumbnail.
pub const DESIGN_FILE: &str = "thumbnail-rancangan.json";
const COMPOSE_TIMEOUT: Duration = Duration::from_secs(240);
/// YouTube took at most 2 MB for years and still does for some videos, so the app stays under.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Pictures the user uploads may be bigger; they are converted down.
pub const MAX_UPLOAD_BYTES: usize = 20 * 1024 * 1024;
/// Skip the first second (fade-ins) and look at the next ones.
const START_SECS: &str = "1";
const SPAN_SECS: &str = "10";
/// The composition is drawn at the video size and scaled up by this much.
const SCALE: f64 = 1.5;
/// Longest thumbnail text the user may type (Claude is held to 32 characters).
pub const MAX_TEXT: usize = 40;
const MAX_WORDS: usize = 5;
const MAX_ATTEMPTS: usize = 3;
/// Part of the design hash: a new thumbnail prompt designs every thumbnail again once.
const DESIGN_MARKER: &str = "thumbnail-3d-v1";

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Composition size, before [`SCALE`]: a Short gets a vertical thumbnail, every other video
/// (also 1:1) the 16:9 one YouTube shows on the watch page and in search.
pub fn canvas(aspect: Aspect) -> (u32, u32) {
    match aspect {
        Aspect::Portrait => (720, 1280),
        Aspect::Landscape | Aspect::Square => (1280, 720),
    }
}

/// Size of the finished picture in pixels.
pub fn pixels(aspect: Aspect) -> (u32, u32) {
    let (w, h) = canvas(aspect);
    (
        (w as f64 * SCALE).round() as u32,
        (h as f64 * SCALE).round() as u32,
    )
}

fn source_video(dir: &Path) -> Option<PathBuf> {
    ["final.mp4", "video.mp4"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// Writes `<dir>/thumbnail.jpg` as a plain frame from `final.mp4`, or from `video.mp4` when
/// there is no final yet. Returns false when there is no video to take it from. An own upload
/// is used instead when there is one.
pub fn make(dir: &Path) -> Result<bool, String> {
    if dir.join(OWN_FILE).is_file() {
        return use_own(dir).map(|_| true);
    }
    make_frame(dir, &path(dir))
}

fn make_frame(dir: &Path, out: &Path) -> Result<bool, String> {
    let Some(source) = source_video(dir) else {
        return Ok(false);
    };
    let tmp = dir.join("thumbnail.tmp.jpg");
    // Videos shorter than the start offset have nothing to skip to.
    let short = crate::combine::probe_duration(&source).is_ok_and(|s| s < 3.0);
    let mut cmd = process::command("ffmpeg");
    cmd.args(["-y", "-loglevel", "error"]);
    if !short {
        cmd.args(["-ss", START_SECS, "-t", SPAN_SECS]);
    }
    cmd.arg("-i")
        .arg(&source)
        .args([
            "-vf",
            "thumbnail=120,scale='min(1280,iw)':-2",
            "-frames:v",
            "1",
            "-q:v",
            "3",
        ])
        .arg(&tmp);
    run_quiet(cmd, Duration::from_secs(60))?;
    if !tmp.is_file() {
        return Err("ffmpeg tidak menghasilkan gambar".to_string());
    }
    std::fs::rename(&tmp, out).map_err(|e| format!("Gagal menyimpan thumbnail: {e}"))?;
    Ok(true)
}

fn run_quiet(cmd: std::process::Command, timeout: Duration) -> Result<String, String> {
    process::run(cmd, None, &AtomicBool::new(false), timeout, &mut |_| {})
}

fn short_hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn modified_secs(file: &Path) -> u64 {
    std::fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---- where the current picture came from ----

/// Where the thumbnail on disk came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The user's own upload.
    Sendiri,
    /// The 3D scene with its text.
    Adegan,
    /// A frame of the video with the title from the fixed template.
    Templat,
    /// A plain frame of the video.
    Bingkai,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Meta {
    sumber: Source,
    /// Everything the picture was drawn from; a change redraws it.
    kunci: String,
}

fn read_meta(dir: &Path) -> Option<Meta> {
    crate::store::Store::read_json(&dir.join(META_FILE)).ok()
}

fn write_meta(dir: &Path, sumber: Source, kunci: String) -> Result<(), String> {
    crate::store::Store::write_json(&dir.join(META_FILE), &Meta { sumber, kunci })
}

/// Where the current thumbnail came from, when there is one.
pub fn source(dir: &Path) -> Option<Source> {
    if !path(dir).is_file() {
        return None;
    }
    Some(read_meta(dir).map_or(Source::Bingkai, |m| m.sumber))
}

// ---- the 3D design ----

/// The 3D thumbnail of a project: the scene is in [`SCENE_FILE`], this is the rest.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Design {
    /// What the scene was written for; the same narration asks Claude nothing.
    #[serde(default)]
    pub hash: String,
    /// The big text on the thumbnail.
    #[serde(default)]
    pub teks: String,
    /// One word of `teks` drawn in yellow.
    #[serde(default)]
    pub sorot: Option<String>,
    /// The user wrote `teks` themselves: a new scene keeps it.
    #[serde(default)]
    pub teks_pengguna: bool,
    /// Why the last design failed (the template is used meanwhile).
    #[serde(default)]
    pub catatan: Option<String>,
}

pub fn load_design(dir: &Path) -> Design {
    crate::store::Store::read_json(&dir.join(DESIGN_FILE)).unwrap_or_default()
}

fn save_design(dir: &Path, design: &Design) -> Result<(), String> {
    crate::store::Store::write_json(&dir.join(DESIGN_FILE), design)
}

/// Keeps Claude's thumbnail text short: whole words, at most [`MAX_WORDS`] and 32 characters.
pub fn tidy_text(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace().take(MAX_WORDS) {
        let next = if out.is_empty() {
            word.to_string()
        } else {
            format!("{out} {word}")
        };
        if next.chars().count() > 32 && !out.is_empty() {
            break;
        }
        out = next;
    }
    out.chars().take(MAX_TEXT).collect()
}

fn letters(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The highlighted word, only when it is one of the words of `teks`.
pub fn tidy_highlight(teks: &str, sorot: Option<&str>) -> Option<String> {
    let wanted = letters(sorot?.trim());
    if wanted.is_empty() {
        return None;
    }
    teks.split_whitespace()
        .find(|w| letters(w) == wanted)
        .map(str::to_string)
}

/// What the scene is written from: the project, its title and the scenes of the narration.
pub struct Facts<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub scenes: &'a [crate::model::Scene],
    pub aspect: Aspect,
    /// The style guide and example, pasted.
    pub style: &'a str,
    /// Changes with the style files.
    pub style_key: &'a str,
}

impl Facts<'_> {
    /// The title is left out on purpose: editing it should not cost a new Claude call.
    fn hash(&self) -> String {
        let mut text = format!(
            "{DESIGN_MARKER}\0{:?}\0{}",
            canvas(self.aspect),
            self.style_key
        );
        for s in self.scenes {
            text.push_str(&format!("\0{}\0{}\0{}", s.title, s.narration, s.visual));
        }
        short_hash(&text)
    }
}

pub const SCHEMA: &str = r#"{"type":"object","properties":{"code":{"type":"string"},"teks":{"type":"string"},"sorot":{"type":"string"}},"required":["code","teks","sorot"]}"#;

pub const SYSTEM: &str = "Kamu merancang thumbnail YouTube untuk video edukasi: satu gambar diam yang \
membuat orang ingin menonton. Gambarnya adalah satu adegan 3D yang ditulis sebagai komponen Remotion \
(React + TypeScript), dan teksnya kamu tulis terpisah di kolom `teks`.\n\
Aturan kode:\n\
- Satu file TSX saja dengan `export default function Scene()`.\n\
- Impor hanya dari `react`, `remotion`, `\"./dunia3d\"` (perangkat 3D aplikasi), dan impor bernama dari `three` bila perlu. Jangan impor `@remotion/three` atau `@react-three/fiber` langsung.\n\
- Bangun adegan di dalam `<Adegan3D>` dari `\"./dunia3d\"`. Kamera diam: beri `kamera` satu kunci saja di frame 0.\n\
- Yang dipakai sebagai thumbnail adalah frame terakhir dari 30 frame. Semua benda harus sudah tampil penuh: jangan pakai `Muncul`, `interpolate`, atau `spring` untuk memunculkan benda.\n\
- Jangan pakai `useFrame`, CSS animation, `Date`, atau `Math.random`.\n\
- Ambil ukuran dari `useVideoConfig()`; jangan menulis ukuran piksel mati.\n\
- Jangan memakai gambar, model, font, atau berkas luar, dan jangan memanggil jaringan.\n\
- JANGAN tulis teks apa pun di adegan: tanpa `judul`, `label`, `angka`, atau elemen HTML berisi tulisan. Aplikasi menulis teks thumbnail sendiri.\n\
Aturan gambar thumbnail:\n\
- Satu benda utama yang paling menggambarkan topik, dari dekat dan besar (mengisi kira-kira setengah gambar), jelas bentuknya walau gambar diperkecil.\n\
- Gambar 16:9: benda utama di bagian kanan, bagian kiri (45%) dibiarkan tenang karena di situ ada teks besar. Gambar tegak 9:16: benda utama di bagian bawah, sepertiga atas dibiarkan tenang untuk teks.\n\
- Warna kuat dan kontras: benda utama berwarna cerah dan jenuh di depan latar yang lebih gelap atau polos; cahaya terang dari samping. Pakai `langit` dan `kabut` untuk latar yang sederhana. Hindari banyak benda kecil.\n\
- Aturan di atas adalah aturan keras aplikasi dan menang atas apa pun yang tertulis di panduan atau contoh.\n\
Aturan teks (kolom `teks`):\n\
- 2 sampai 5 kata, paling banyak 32 huruf, dalam bahasa video. Bukan judul lengkap: kalimat pendek yang memancing rasa ingin tahu atau menyebut hal paling mengejutkan, misalnya \"KENAPA LANGIT BIRU?\" atau \"DAUN BISA MASAK?\".\n\
- `sorot` adalah satu kata dari `teks` yang paling penting; aplikasi mewarnainya kuning.\n\
Kembalikan kode di kolom `code`, tanpa penjelasan.";

/// The prompt for one design attempt.
pub fn build_input(f: &Facts, previous_error: Option<&str>) -> String {
    let (w, h) = canvas(f.aspect);
    let bentuk = if h > w { "tegak 9:16 (Shorts)" } else { "16:9" };
    let mut adegan = String::new();
    for (n, s) in f.scenes.iter().enumerate() {
        let visual: String = s.visual.chars().take(220).collect();
        adegan.push_str(&format!("{}. {} — {}\n", n + 1, s.title, visual));
    }
    let title = if f.title.trim().is_empty() {
        f.name
    } else {
        f.title
    };
    let mut input = format!(
        "{style}\n\nVideo: {name}\nJudul video: {title}\nAdegan di dalam video:\n{adegan}\n\
         Gambar thumbnail: {bentuk}, komposisi {w}x{h}.",
        style = f.style,
        name = f.name,
    );
    if let Some(err) = previous_error {
        input.push_str(&format!(
            "\n\nPERCOBAAN SEBELUMNYA GAGAL. Perbaiki masalah berikut dan tulis ulang kode lengkap:\n{err}"
        ));
    }
    input
}

/// How a design attempt is checked: draw `scene` with `teks` and `sorot` into `out`.
pub type Check<'a> = dyn FnMut(&Path, &str, Option<&str>, &Path) -> Result<(), String> + 'a;

/// Asks Claude for the scene and text. Returns false, asking nothing, when the design on disk
/// is already for this narration and `force` is off. `check` draws the scene with its text; a
/// scene it rejects is asked for again with the error, at most [`MAX_ATTEMPTS`] times. The
/// drawing of the accepted scene becomes the thumbnail (unless the user's own picture is set).
/// After three rejections the design keeps the hash (so the next caption run asks nothing),
/// the scene is removed and the reason is the note. An error of `ask` itself (Claude
/// unavailable) is returned at once and changes nothing.
pub fn design_with(
    dir: &Path,
    facts: &Facts,
    force: bool,
    ask: &mut dyn FnMut(&str) -> Result<Value, String>,
    check: &mut Check,
) -> Result<bool, String> {
    let hash = facts.hash();
    let old = load_design(dir);
    let scene = dir.join(SCENE_FILE);
    if !force && old.hash == hash && (scene.is_file() || old.catatan.is_some()) {
        return Ok(false);
    }
    let part = dir.join("thumbnail-adegan.part.tsx");
    let drawn = dir.join("thumbnail-cek.jpg");
    let keep_text = old.teks_pengguna && !old.teks.trim().is_empty();
    let mut previous: Option<String> = None;
    let mut last = (old.teks.clone(), old.sorot.clone());
    for _ in 0..MAX_ATTEMPTS {
        let reply = ask(&build_input(facts, previous.as_deref()))?;
        let code = crate::scenes::extract_code(&reply);
        let (teks, sorot) = if keep_text {
            (
                old.teks.clone(),
                tidy_highlight(&old.teks, old.sorot.as_deref()),
            )
        } else {
            let mut teks = tidy_text(reply["teks"].as_str().unwrap_or(""));
            if teks.is_empty() {
                teks = tidy_text(if facts.title.trim().is_empty() {
                    facts.name
                } else {
                    facts.title
                });
            }
            let sorot = tidy_highlight(&teks, reply["sorot"].as_str());
            (teks, sorot)
        };
        last = (teks.clone(), sorot.clone());
        std::fs::write(&part, &code).map_err(|e| format!("Gagal menulis adegan thumbnail: {e}"))?;
        match check(&part, &teks, sorot.as_deref(), &drawn) {
            Ok(()) => {
                std::fs::rename(&part, &scene)
                    .map_err(|e| format!("Gagal menyimpan adegan thumbnail: {e}"))?;
                let design = Design {
                    hash,
                    teks,
                    sorot,
                    teks_pengguna: old.teks_pengguna,
                    catatan: None,
                };
                save_design(dir, &design)?;
                // The check already drew the picture: use it unless the user's own wins.
                if drawn.is_file() && !dir.join(OWN_FILE).is_file() {
                    std::fs::rename(&drawn, path(dir))
                        .map_err(|e| format!("Gagal menyimpan thumbnail: {e}"))?;
                    let (w, h) = canvas(facts.aspect);
                    write_meta(dir, Source::Adegan, scene_key(dir, &design, (w, h)))?;
                }
                let _ = std::fs::remove_file(&drawn);
                return Ok(true);
            }
            Err(e) => previous = Some(e),
        }
    }
    let _ = std::fs::remove_file(&part);
    let _ = std::fs::remove_file(&drawn);
    let _ = std::fs::remove_file(&scene);
    let reason = format!(
        "Gambar 3D thumbnail gagal dibuat {MAX_ATTEMPTS} kali, jadi dipakai templat. Terakhir: {}",
        previous.unwrap_or_default()
    );
    save_design(
        dir,
        &Design {
            hash,
            teks: last.0,
            sorot: last.1,
            teks_pengguna: old.teks_pengguna,
            catatan: Some(reason.clone()),
        },
    )?;
    Err(reason)
}

/// Records why a design could not be made at all (Claude unavailable). The hash is cleared,
/// so the next caption run tries again.
pub fn note_failure(dir: &Path, reason: &str) -> Result<(), String> {
    let mut design = load_design(dir);
    design.hash = String::new();
    design.catatan = Some(reason.to_string());
    save_design(dir, &design)
}

/// The user's own text for the 3D thumbnail, kept when the scene is written again.
/// Drawn on the next [`ensure`].
pub fn set_text(dir: &Path, teks: &str, sorot: Option<&str>) -> Result<Design, String> {
    let teks = teks.split_whitespace().collect::<Vec<_>>().join(" ");
    if teks.is_empty() {
        return Err("Teks thumbnail tidak boleh kosong.".to_string());
    }
    if teks.chars().count() > MAX_TEXT {
        return Err(format!(
            "Teks thumbnail paling banyak {MAX_TEXT} huruf, supaya tetap besar dan terbaca."
        ));
    }
    let mut design = load_design(dir);
    design.sorot = tidy_highlight(&teks, sorot);
    design.teks = teks;
    design.teks_pengguna = true;
    save_design(dir, &design)?;
    Ok(design)
}

fn scene_key(dir: &Path, design: &Design, (w, h): (u32, u32)) -> String {
    let code = std::fs::read_to_string(dir.join(SCENE_FILE)).unwrap_or_default();
    short_hash(&format!(
        "{code}\0{}\0{:?}\0{w}x{h}",
        design.teks,
        design.sorot.as_deref()
    ))
}

// ---- the user's own picture ----

/// Converts `raw` (any picture ffmpeg reads) to a JPEG of the thumbnail size, cropped to fill
/// it, under [`MAX_BYTES`], and makes it the thumbnail. Nothing draws over it until it is removed.
pub fn save_own(dir: &Path, raw: &[u8], aspect: Aspect) -> Result<(), String> {
    if raw.is_empty() {
        return Err("File gambar kosong.".to_string());
    }
    if raw.len() > MAX_UPLOAD_BYTES {
        return Err(
            "Gambar terlalu besar (lebih dari 20 MB). Perkecil dulu lalu unggah lagi.".into(),
        );
    }
    let input = dir.join("thumbnail-sendiri.masuk");
    let part = dir.join("thumbnail-sendiri.part.jpg");
    std::fs::write(&input, raw).map_err(|e| format!("Gagal menyimpan gambar: {e}"))?;
    let (w, h) = pixels(aspect);
    let filter =
        format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},format=yuvj420p");
    let result = (|| {
        for quality in ["2", "4", "7", "10"] {
            let mut cmd = process::command("ffmpeg");
            cmd.args(["-y", "-loglevel", "error", "-i"])
                .arg(&input)
                .args(["-vf", &filter, "-frames:v", "1", "-q:v", quality])
                .arg(&part);
            run_quiet(cmd, Duration::from_secs(60))
                .map_err(|_| "Gambar tidak terbaca. Pakai file JPG atau PNG.".to_string())?;
            let size = std::fs::metadata(&part)
                .map(|m| m.len())
                .unwrap_or(u64::MAX);
            if size <= MAX_BYTES {
                return Ok(());
            }
        }
        Err("Gambar tetap lebih dari 2 MB setelah diperkecil.".to_string())
    })();
    let _ = std::fs::remove_file(&input);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, dir.join(OWN_FILE))
        .map_err(|e| format!("Gagal menyimpan gambar: {e}"))?;
    let _ = std::fs::remove_file(dir.join(META_FILE));
    use_own(dir)
}

fn use_own(dir: &Path) -> Result<(), String> {
    let own = dir.join(OWN_FILE);
    let key = format!(
        "{}\0{}",
        modified_secs(&own),
        std::fs::metadata(&own).map(|m| m.len()).unwrap_or(0)
    );
    let current = Meta {
        sumber: Source::Sendiri,
        kunci: key,
    };
    if read_meta(dir).as_ref() == Some(&current) && path(dir).is_file() {
        return Ok(());
    }
    std::fs::copy(&own, path(dir)).map_err(|e| format!("Gagal memasang thumbnail: {e}"))?;
    write_meta(dir, current.sumber, current.kunci)
}

/// Removes the user's own picture; the next [`ensure`] draws the app's thumbnail again.
pub fn remove_own(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(dir.join(OWN_FILE)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Gagal menghapus gambar: {e}")),
    }
    let _ = std::fs::remove_file(dir.join(META_FILE));
    Ok(())
}

// ---- drawing ----

/// Draws one thumbnail job (see `renderer/thumbnail-job.mjs`) into `job["output"]`.
pub type Draw<'a> = dyn FnMut(&Value) -> Result<(), String> + 'a;

/// The job that draws `scene` with its text.
pub fn scene_job(
    scene: &Path,
    teks: &str,
    sorot: Option<&str>,
    aspect: Aspect,
    out: &Path,
) -> Value {
    let (width, height) = canvas(aspect);
    json!({
        "scene": scene.to_string_lossy(),
        "teks": teks,
        "sorot": sorot,
        "width": width,
        "height": height,
        "scale": SCALE,
        "output": out.to_string_lossy(),
    })
}

/// Makes the thumbnail current: the user's own picture, else the 3D scene with its text, else
/// `title` over a frame of the video. Nothing is drawn when the picture on disk was already
/// made from the same things. A failed 3D drawing falls back to the template and is returned
/// as the error (the template is on disk then). Returns false when there is nothing to make it
/// from yet.
pub fn ensure_with(
    dir: &Path,
    title: &str,
    aspect: Aspect,
    draw: &mut Draw,
) -> Result<bool, String> {
    if dir.join(OWN_FILE).is_file() {
        use_own(dir)?;
        return Ok(true);
    }
    let size = canvas(aspect);
    let design = load_design(dir);
    let scene = dir.join(SCENE_FILE);
    let mut problem: Option<String> = None;
    if scene.is_file() && !design.teks.trim().is_empty() {
        let key = scene_key(dir, &design, size);
        if read_meta(dir).is_some_and(|m| m.sumber == Source::Adegan && m.kunci == key)
            && path(dir).is_file()
        {
            return Ok(true);
        }
        let drawn = dir.join("thumbnail.drawn.jpg");
        let job = scene_job(
            &scene,
            &design.teks,
            design.sorot.as_deref(),
            aspect,
            &drawn,
        );
        let result = draw(&job).and_then(|()| {
            std::fs::rename(&drawn, path(dir))
                .map_err(|e| format!("Gagal menyimpan thumbnail: {e}"))
        });
        match result {
            Ok(()) => {
                write_meta(dir, Source::Adegan, key)?;
                return Ok(true);
            }
            Err(e) => problem = Some(format!("Thumbnail 3D gagal digambar, dipakai templat: {e}")),
        }
    }
    let made = ensure_template(dir, title, size, draw);
    match (made, problem) {
        (Ok(_), Some(p)) => Err(p),
        (made, _) => made,
    }
}

fn ensure_template(
    dir: &Path,
    title: &str,
    (width, height): (u32, u32),
    draw: &mut Draw,
) -> Result<bool, String> {
    let Some(video) = source_video(dir) else {
        return Ok(false);
    };
    let title = title.trim();
    let key = short_hash(&format!(
        "{title}\0{}\0{width}x{height}",
        modified_secs(&video)
    ));
    if read_meta(dir)
        .is_some_and(|m| m.kunci == key && matches!(m.sumber, Source::Templat | Source::Bingkai))
        && path(dir).is_file()
    {
        return Ok(true);
    }
    let _ = std::fs::remove_file(dir.join(META_FILE));
    if title.is_empty() {
        let made = make_frame(dir, &path(dir))?;
        write_meta(dir, Source::Bingkai, key)?;
        return Ok(made);
    }
    let frame = dir.join(FRAME_FILE);
    make_frame(dir, &frame)?;
    let drawn = dir.join("thumbnail.drawn.jpg");
    let job = json!({
        "title": title,
        "background": frame.to_string_lossy(),
        "width": width,
        "height": height,
        "scale": SCALE,
        "output": drawn.to_string_lossy(),
    });
    let result = draw(&job).and_then(|()| {
        std::fs::rename(&drawn, path(dir)).map_err(|e| format!("Gagal menyimpan thumbnail: {e}"))
    });
    match result {
        Ok(()) => {
            let _ = std::fs::remove_file(&frame);
            write_meta(dir, Source::Templat, key)?;
            Ok(true)
        }
        Err(e) => {
            // No meta: the next call tries to draw it again.
            std::fs::rename(&frame, path(dir))
                .map_err(|e2| format!("{e}; thumbnail polos juga gagal: {e2}"))?;
            Err(e)
        }
    }
}

/// [`ensure_with`] drawing with `renderer/thumbnail.mjs`.
pub fn ensure(
    dir: &Path,
    title: &str,
    aspect: Aspect,
    renderer_dir: &Path,
) -> Result<bool, String> {
    ensure_with(dir, title, aspect, &mut |job| {
        draw_job(dir, renderer_dir, job, &AtomicBool::new(false))
    })
}

/// Runs `node thumbnail.mjs` for one job; the renderer's own error message wins.
pub fn draw_job(
    dir: &Path,
    renderer_dir: &Path,
    job: &Value,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let job_file = dir.join("thumbnail.job.json");
    std::fs::write(&job_file, job.to_string())
        .map_err(|e| format!("Gagal menulis pekerjaan thumbnail: {e}"))?;
    let mut cmd = process::command("node");
    cmd.current_dir(renderer_dir)
        .arg("thumbnail.mjs")
        .arg(&job_file);
    let mut reported: Option<String> = None;
    let result = process::run(cmd, None, cancel, COMPOSE_TIMEOUT, &mut |line| {
        if let Ok(v) = serde_json::from_str::<Value>(line)
            && v["type"] == "error"
        {
            reported = Some(v["message"].as_str().unwrap_or("Render gagal").to_string());
        }
    });
    let _ = std::fs::remove_file(&job_file);
    if let Some(message) = reported {
        return Err(message);
    }
    result.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Scene;

    fn make_video(path: &Path, secs: &str) {
        let ok = process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc=duration={secs}:size=1920x1080:rate=10"))
            .args(["-pix_fmt", "yuv420p"])
            .arg(path)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    fn is_jpeg(file: &Path) -> bool {
        std::fs::read(file).is_ok_and(|b| b.starts_with(&[0xFF, 0xD8]))
    }

    fn width_of(file: &Path) -> String {
        let mut cmd = process::command("ffprobe");
        cmd.args([
            "-v",
            "error",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
        ])
        .arg(file);
        run_quiet(cmd, Duration::from_secs(30))
            .unwrap()
            .trim()
            .to_string()
    }

    /// A drawer that records the jobs and writes a tiny JPEG with a marker byte.
    fn fake_draw(
        jobs: &mut Vec<Value>,
        marker: u8,
    ) -> impl FnMut(&Value) -> Result<(), String> + '_ {
        move |job| {
            jobs.push(job.clone());
            std::fs::write(job["output"].as_str().unwrap(), [0xFF, 0xD8, marker]).unwrap();
            Ok(())
        }
    }

    fn scenes() -> Vec<Scene> {
        vec![Scene {
            title: "Daun memasak".to_string(),
            narration: "Daun membuat gula dari cahaya.".to_string(),
            visual: "Daun besar dengan sinar matahari".to_string(),
            lines: Vec::new(),
            sung: false,
        }]
    }

    fn facts<'a>(scenes: &'a [Scene], aspect: Aspect) -> Facts<'a> {
        Facts {
            name: "Fotosintesis",
            title: "Kenapa daun hijau? Rahasia fotosintesis",
            scenes,
            aspect,
            style: "PANDUAN",
            style_key: "k1",
        }
    }

    fn reply(teks: &str, sorot: &str) -> Value {
        json!({"code": "```tsx\nexport default function Scene() { return null; }\n```", "teks": teks, "sorot": sorot})
    }

    #[test]
    fn picks_a_jpeg_no_wider_than_1280_from_a_long_video() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("video.mp4"), "6");
        assert!(make(dir.path()).unwrap());
        let thumb = path(dir.path());
        assert!(is_jpeg(&thumb));
        assert!(std::fs::metadata(&thumb).unwrap().len() < MAX_BYTES);
        assert!(!dir.path().join("thumbnail.tmp.jpg").exists());
        assert_eq!(width_of(&thumb), "1280x720");
    }

    #[test]
    fn works_for_a_video_shorter_than_the_skipped_start() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "1.5");
        assert!(make(dir.path()).unwrap());
        assert!(is_jpeg(&path(dir.path())));
    }

    #[test]
    fn sizes_are_full_hd_and_vertical_for_shorts() {
        assert_eq!(pixels(Aspect::Landscape), (1920, 1080));
        assert_eq!(pixels(Aspect::Square), (1920, 1080));
        assert_eq!(pixels(Aspect::Portrait), (1080, 1920));
    }

    #[test]
    fn without_a_renderer_the_plain_frame_stays_and_it_is_tried_again_later() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        let nowhere = dir.path().join("tidak-ada");
        let err = ensure(dir.path(), "Judul", Aspect::Landscape, &nowhere).unwrap_err();
        assert!(!err.is_empty());
        assert!(is_jpeg(&path(dir.path())), "plain frame is kept");
        assert!(
            !dir.path().join(META_FILE).exists(),
            "so the next call tries again"
        );
        assert!(!dir.path().join(FRAME_FILE).exists());
    }

    #[test]
    fn a_blank_title_gives_the_plain_frame() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        let mut jobs = Vec::new();
        assert!(
            ensure_with(
                dir.path(),
                "  ",
                Aspect::Landscape,
                &mut fake_draw(&mut jobs, 1)
            )
            .unwrap()
        );
        assert!(is_jpeg(&path(dir.path())));
        assert!(jobs.is_empty());
        assert_eq!(source(dir.path()), Some(Source::Bingkai));
    }

    #[test]
    fn no_video_and_no_scene_means_nothing_to_make() {
        let dir = tempfile::tempdir().unwrap();
        let mut jobs = Vec::new();
        assert!(
            !ensure_with(
                dir.path(),
                "Judul",
                Aspect::Landscape,
                &mut fake_draw(&mut jobs, 1)
            )
            .unwrap()
        );
        assert!(!make(dir.path()).unwrap());
        assert!(!path(dir.path()).exists());
    }

    #[test]
    fn a_broken_video_is_an_error_and_leaves_the_old_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("final.mp4"), b"bukan video").unwrap();
        std::fs::write(path(dir.path()), b"lama").unwrap();
        assert!(make(dir.path()).is_err());
        assert_eq!(std::fs::read(path(dir.path())).unwrap(), b"lama");
    }

    #[test]
    fn the_template_is_drawn_once_per_title_and_at_the_shorts_size() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        let mut jobs = Vec::new();
        let mut draw = fake_draw(&mut jobs, 1);
        assert!(ensure_with(dir.path(), "Judul", Aspect::Portrait, &mut draw).unwrap());
        assert!(ensure_with(dir.path(), "Judul", Aspect::Portrait, &mut draw).unwrap());
        assert!(ensure_with(dir.path(), "Judul lain", Aspect::Portrait, &mut draw).unwrap());
        drop(draw);
        assert_eq!(jobs.len(), 2, "same title and video: nothing drawn again");
        assert_eq!(jobs[0]["title"], "Judul");
        assert_eq!(
            (jobs[0]["width"].as_u64(), jobs[0]["height"].as_u64()),
            (Some(720), Some(1280))
        );
        assert_eq!(jobs[0]["scale"], 1.5);
        assert_eq!(source(dir.path()), Some(Source::Templat));
        assert!(!dir.path().join(FRAME_FILE).exists());
    }

    #[test]
    fn a_design_writes_the_scene_and_its_drawing_becomes_the_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let scenes = scenes();
        let f = facts(&scenes, Aspect::Landscape);
        let mut inputs = Vec::new();
        let mut checks = Vec::new();
        let made = design_with(
            dir.path(),
            &f,
            false,
            &mut |input| {
                inputs.push(input.to_string());
                Ok(reply("Daun bisa memasak gula sendiri loh", "MASAK"))
            },
            &mut |scene, teks, sorot, out| {
                checks.push((
                    std::fs::read_to_string(scene).unwrap(),
                    teks.to_string(),
                    sorot.map(str::to_string),
                ));
                std::fs::write(out, [0xFF, 0xD8, 7]).unwrap();
                Ok(())
            },
        )
        .unwrap();
        assert!(made);
        assert_eq!(inputs.len(), 1);
        assert!(inputs[0].starts_with("PANDUAN"));
        assert!(inputs[0].contains("Daun memasak — Daun besar"));
        assert!(inputs[0].contains("16:9, komposisi 1280x720"));
        let design = load_design(dir.path());
        assert_eq!(
            design.teks, "Daun bisa memasak gula sendiri",
            "five words at most"
        );
        assert_eq!(design.sorot, None, "MASAK is not a word of the text");
        assert!(checks[0].0.starts_with("export default"), "fence removed");
        assert_eq!(std::fs::read(path(dir.path())).unwrap(), [0xFF, 0xD8, 7]);
        assert_eq!(source(dir.path()), Some(Source::Adegan));

        // The same narration asks nothing, and the drawn picture is not drawn again.
        let mut asked = false;
        assert!(
            !design_with(
                dir.path(),
                &f,
                false,
                &mut |_| {
                    asked = true;
                    Ok(Value::Null)
                },
                &mut |_, _, _, _| Ok(())
            )
            .unwrap()
        );
        assert!(!asked);
        let mut jobs = Vec::new();
        assert!(
            ensure_with(
                dir.path(),
                "Judul",
                Aspect::Landscape,
                &mut fake_draw(&mut jobs, 9)
            )
            .unwrap()
        );
        assert!(jobs.is_empty());
    }

    #[test]
    fn a_rejected_scene_is_asked_again_with_the_error_and_falls_back_after_three() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        let scenes = scenes();
        let f = facts(&scenes, Aspect::Landscape);
        let mut inputs = Vec::new();
        let err = design_with(
            dir.path(),
            &f,
            false,
            &mut |input| {
                inputs.push(input.to_string());
                Ok(reply("DAUN BISA MASAK?", "masak"))
            },
            &mut |_, _, _, _| Err("Adegan harus memakai <Adegan3D>".to_string()),
        )
        .unwrap_err();
        assert_eq!(inputs.len(), 3);
        assert!(!inputs[0].contains("PERCOBAAN SEBELUMNYA"));
        assert!(inputs[1].contains("Adegan harus memakai <Adegan3D>"));
        assert!(err.contains("dipakai templat"));
        assert!(!dir.path().join(SCENE_FILE).exists());
        let design = load_design(dir.path());
        assert_eq!(design.sorot.as_deref(), Some("MASAK?"));
        assert!(design.catatan.is_some());

        // The caption step runs again with the same narration: no new Claude calls.
        let mut asked = false;
        assert!(
            !design_with(
                dir.path(),
                &f,
                false,
                &mut |_| {
                    asked = true;
                    Ok(Value::Null)
                },
                &mut |_, _, _, _| Ok(())
            )
            .unwrap()
        );
        assert!(!asked);
        // The thumbnail is the template meanwhile.
        let mut jobs = Vec::new();
        assert!(
            ensure_with(
                dir.path(),
                "Judul",
                Aspect::Landscape,
                &mut fake_draw(&mut jobs, 1)
            )
            .unwrap()
        );
        assert_eq!(jobs[0]["title"], "Judul");
    }

    #[test]
    fn claude_being_down_changes_nothing_and_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let scenes = scenes();
        let f = facts(&scenes, Aspect::Landscape);
        let err = design_with(
            dir.path(),
            &f,
            false,
            &mut |_| Err("Claude gagal".to_string()),
            &mut |_, _, _, _| Ok(()),
        )
        .unwrap_err();
        assert_eq!(err, "Claude gagal");
        note_failure(dir.path(), &err).unwrap();
        let mut asked = 0;
        let _ = design_with(
            dir.path(),
            &f,
            false,
            &mut |_| {
                asked += 1;
                Err("lagi".to_string())
            },
            &mut |_, _, _, _| Ok(()),
        );
        assert_eq!(asked, 1, "a failure to ask is retried next time");
    }

    #[test]
    fn the_users_text_is_kept_when_the_scene_is_written_again_and_redraws() {
        let dir = tempfile::tempdir().unwrap();
        let scenes = scenes();
        let f = facts(&scenes, Aspect::Portrait);
        let ok = |_: &Path, _: &str, _: Option<&str>, out: &Path| {
            std::fs::write(out, [0xFF, 0xD8]).map_err(|e| e.to_string())
        };
        design_with(
            dir.path(),
            &f,
            false,
            &mut |_| Ok(reply("A B", "A")),
            &mut ok.clone(),
        )
        .unwrap();
        let design = set_text(dir.path(), "  Rahasia   daun  ", Some("daun")).unwrap();
        assert_eq!(design.teks, "Rahasia daun");
        assert_eq!(design.sorot.as_deref(), Some("daun"));
        let mut jobs = Vec::new();
        assert!(
            ensure_with(
                dir.path(),
                "Judul",
                Aspect::Portrait,
                &mut fake_draw(&mut jobs, 3)
            )
            .unwrap()
        );
        assert_eq!(jobs.len(), 1, "new text: drawn again");
        assert_eq!(jobs[0]["teks"], "Rahasia daun");
        assert_eq!(
            (jobs[0]["width"].as_u64(), jobs[0]["height"].as_u64()),
            (Some(720), Some(1280))
        );
        assert!(jobs[0]["scene"].as_str().unwrap().ends_with(SCENE_FILE));

        let mut seen = Vec::new();
        design_with(
            dir.path(),
            &f,
            true,
            &mut |_| Ok(reply("LAIN", "LAIN")),
            &mut |_, teks, _, out| {
                seen.push(teks.to_string());
                std::fs::write(out, [0xFF, 0xD8]).map_err(|e| e.to_string())
            },
        )
        .unwrap();
        assert_eq!(seen, ["Rahasia daun"]);
        assert!(load_design(dir.path()).teks_pengguna);
        assert!(set_text(dir.path(), " ", None).is_err());
        assert!(set_text(dir.path(), &"x".repeat(41), None).is_err());
    }

    #[test]
    fn a_failed_3d_drawing_falls_back_to_the_template_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        std::fs::write(dir.path().join(SCENE_FILE), "kode").unwrap();
        set_text(dir.path(), "DAUN", None).unwrap();
        let mut jobs = Vec::new();
        let err = ensure_with(dir.path(), "Judul", Aspect::Landscape, &mut |job| {
            jobs.push(job.clone());
            if job.get("scene").is_some() {
                return Err("WebGL mati".to_string());
            }
            std::fs::write(job["output"].as_str().unwrap(), [0xFF, 0xD8]).unwrap();
            Ok(())
        })
        .unwrap_err();
        assert!(err.contains("WebGL mati"));
        assert_eq!(jobs.len(), 2);
        assert_eq!(source(dir.path()), Some(Source::Templat));
    }

    #[test]
    fn an_own_picture_wins_is_never_drawn_over_and_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        let png = dir.path().join("punyaku.png");
        let ok = process::command("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=800x800",
                "-frames:v",
                "1",
            ])
            .arg(&png)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        save_own(dir.path(), &std::fs::read(&png).unwrap(), Aspect::Landscape).unwrap();
        assert_eq!(width_of(&path(dir.path())), "1920x1080", "cropped to fill");
        assert_eq!(source(dir.path()), Some(Source::Sendiri));
        assert!(!dir.path().join("thumbnail-sendiri.masuk").exists());

        let own = std::fs::read(path(dir.path())).unwrap();
        std::fs::write(dir.path().join(SCENE_FILE), "kode").unwrap();
        set_text(dir.path(), "DAUN", None).unwrap();
        let mut jobs = Vec::new();
        assert!(
            ensure_with(
                dir.path(),
                "Judul",
                Aspect::Landscape,
                &mut fake_draw(&mut jobs, 1)
            )
            .unwrap()
        );
        assert!(make(dir.path()).unwrap());
        assert!(jobs.is_empty());
        assert_eq!(std::fs::read(path(dir.path())).unwrap(), own);

        // A new design does not replace it either.
        let scenes = scenes();
        design_with(
            dir.path(),
            &facts(&scenes, Aspect::Landscape),
            true,
            &mut |_| Ok(reply("A", "A")),
            &mut |_, _, _, out| std::fs::write(out, [0xFF, 0xD8, 5]).map_err(|e| e.to_string()),
        )
        .unwrap();
        assert_eq!(std::fs::read(path(dir.path())).unwrap(), own);

        remove_own(dir.path()).unwrap();
        assert!(
            ensure_with(
                dir.path(),
                "Judul",
                Aspect::Landscape,
                &mut fake_draw(&mut jobs, 1)
            )
            .unwrap()
        );
        assert_eq!(jobs.len(), 1);
        assert_eq!(source(dir.path()), Some(Source::Adegan));
    }

    #[test]
    fn a_vertical_own_picture_is_1080_by_1920_and_garbage_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("p.png");
        assert!(
            process::command("ffmpeg")
                .args([
                    "-y",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=1280x720",
                    "-frames:v",
                    "1"
                ])
                .arg(&png)
                .status()
                .unwrap()
                .success()
        );
        save_own(dir.path(), &std::fs::read(&png).unwrap(), Aspect::Portrait).unwrap();
        assert_eq!(width_of(&path(dir.path())), "1080x1920");
        let other = tempfile::tempdir().unwrap();
        assert!(save_own(other.path(), b"bukan gambar", Aspect::Landscape).is_err());
        assert!(save_own(other.path(), b"", Aspect::Landscape).is_err());
        assert!(!other.path().join(OWN_FILE).exists());
        assert!(!path(other.path()).exists());
    }

    #[test]
    fn text_and_highlight_are_tidied() {
        assert_eq!(
            tidy_text("  kenapa   langit  biru? "),
            "kenapa langit biru?"
        );
        assert_eq!(
            tidy_text("satu dua tiga empat lima enam"),
            "satu dua tiga empat lima"
        );
        assert_eq!(tidy_text(&"a".repeat(50)).chars().count(), MAX_TEXT);
        assert_eq!(
            tidy_highlight("KENAPA LANGIT BIRU?", Some("biru")).as_deref(),
            Some("BIRU?")
        );
        assert_eq!(tidy_highlight("KENAPA LANGIT", Some("laut")), None);
        assert_eq!(tidy_highlight("KENAPA", Some(" ")), None);
    }

    #[test]
    fn the_prompt_forbids_text_in_the_scene_and_keeps_the_text_short() {
        assert!(SYSTEM.contains("JANGAN tulis teks apa pun di adegan"));
        assert!(SYSTEM.contains("frame terakhir dari 30 frame"));
        assert!(SYSTEM.contains("paling banyak 32 huruf"));
        let scenes = scenes();
        let input = build_input(&facts(&scenes, Aspect::Portrait), Some("galat"));
        assert!(input.contains("tegak 9:16 (Shorts), komposisi 720x1280"));
        assert!(input.ends_with("galat"));
    }

    /// Needs Node and Chrome (the renderer downloads it once); run by hand with --ignored.
    #[test]
    #[ignore]
    fn live_draws_the_template_and_skips_redrawing_until_something_changes() {
        let renderer = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("renderer");
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        assert!(
            ensure(
                dir.path(),
                "Kenapa langit biru?",
                Aspect::Landscape,
                &renderer
            )
            .unwrap()
        );
        let first = std::fs::read(path(dir.path())).unwrap();
        assert!(first.starts_with(&[0xFF, 0xD8]));
        assert_eq!(width_of(&path(dir.path())), "1920x1080");
        assert!(
            ensure(
                dir.path(),
                "Kenapa langit biru?",
                Aspect::Landscape,
                Path::new("tidak-ada")
            )
            .unwrap()
        );
        assert_eq!(std::fs::read(path(dir.path())).unwrap(), first);
    }
}
