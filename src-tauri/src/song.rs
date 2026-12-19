//! Kids songs (a project with "Untuk anak" on). There is no narration and no Fish Audio voice:
//!
//! 1. The narration step asks Claude for a new, original Indonesian children's song: a title,
//!    a short English style prompt and the lyrics in parts (verse, chorus, bridge, outro), each
//!    with a visual for its scene. `narration.json` gets one scene per part (`sung`, its lines
//!    spoken by [`NARRATOR`]) and the song in `song`.
//! 2. The app shows the lyrics and the style with copy buttons. The user makes the song on
//!    AI Song Maker (aisongmaker.io, which has no API) and uploads the file (`lagu/`, `lagu.json`).
//!    The app guesses when each part starts; the user can correct the seconds.
//! 3. The audio step cuts the upload into one WAV per part at frame boundaries, so the video,
//!    the captions (one per lyric line, timing estimated within a part) and combine work as for
//!    a narration, and the joined parts play without gaps.

use crate::jobs::JobCtx;
use crate::kids;
use crate::model::{AudioTrack, Line, LineTiming, NARRATOR, Scene, Step, Workspace};
use crate::narration::{self, NarrationFile};
use crate::store::Store;
use crate::{pipeline, styles, tts};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;

/// The uploaded song and the seconds at which its parts start.
pub const FILE: &str = "lagu.json";
/// Holds the uploaded file (`lagu.<ext>`).
pub const DIR: &str = "lagu";
/// Songs are a few MB; a WAV of 10 minutes is about 100 MB, so this asks for a compressed file.
pub const MAX_BYTES: usize = 60 * 1024 * 1024;
/// AI Song Maker takes up to 5000 characters of lyrics; a children's song stays well below.
pub const MAX_LYRICS_CHARS: usize = 3000;
pub const MAX_STYLE_CHARS: usize = 200;
pub const MIN_PARTS: usize = 2;
pub const MAX_PARTS: usize = 10;
const MIN_SECS: f64 = 15.0;
const MAX_SECS: f64 = 600.0;
const FPS: f64 = 30.0;
/// Where AI Song Maker's lyrics-to-song tool is, for the app's instructions.
pub const SITE: &str = "https://www.aisongmaker.io/id/tools/lyrics-to-song";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Verse,
    Chorus,
    Bridge,
    Outro,
}

/// The song itself, stored in `narration.json` next to its parts (the scenes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongInfo {
    pub title: String,
    /// English music style for AI Song Maker (instruments, mood, tempo, singer).
    pub style: String,
    /// The kind of each part, in scene order.
    pub parts: Vec<Part>,
}

/// The uploaded song (`lagu.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongFile {
    /// File name inside [`DIR`].
    pub file: String,
    pub duration_secs: f64,
    /// Hash of the lyrics the song was uploaded for: new lyrics need a new song.
    pub lyrics: String,
    /// When each part starts being sung, in seconds from the start of the song.
    pub starts: Vec<f64>,
    /// When the singing ends (the rest is the outro of the music).
    pub end_secs: f64,
    /// The seconds are the app's guess, not the user's.
    pub estimated: bool,
}

const SYSTEM: &str = "Kamu pencipta lagu anak-anak berbahasa Indonesia. Tulis lagu BARU yang \
orisinal: lirik, judul, dan arahan gayanya kamu buat sendiri. Jangan memakai, menyalin, atau \
memelesetkan lirik lagu yang sudah ada (termasuk lagu anak terkenal dan lagu daerah), dan jangan \
menyebut nama penyanyi, band, atau judul lagu lain. Balas hanya dengan data sesuai skema.";

const SCHEMA: &str = r#"{"type":"object","properties":{"title":{"type":"string"},"style":{"type":"string"},"parts":{"type":"array","minItems":2,"items":{"type":"object","properties":{"part":{"type":"string","enum":["verse","chorus","bridge","outro"]},"lines":{"type":"array","minItems":1,"items":{"type":"string"}},"visual":{"type":"string"}},"required":["part","lines","visual"]}}},"required":["title","style","parts"]}"#;

/// The text sent to Claude. User text is copied verbatim.
pub fn build_input(w: &Workspace, prompt: &str) -> String {
    format!(
        "Bahasa lirik: {lang}\n\nTEMA LAGU (permintaan pengguna):\n{prompt}\n\n\
         BENTUK LAGU:\n\
         - Lagu anak yang ceria, mudah dihafal dan dinyanyikan: kalimat pendek (sekitar 4 sampai 9 kata \
           per baris), banyak pengulangan, rima sederhana.\n\
         - Bagian berurutan di kolom \"parts\": \"verse\" (bait), \"chorus\" (reff, isinya sama setiap kali \
           muncul), \"bridge\", \"outro\". Contoh susunan: verse, chorus, verse, chorus. Paling banyak \
           {MAX_PARTS} bagian, 2 sampai 6 baris per bagian; panjang lagu sekitar 1 sampai 3 menit.\n\
         - Tiap baris lirik hanya berisi kata yang dinyanyikan: tanpa nama bagian, tanda kurung, atau \
           akor.\n\
         - Kolom \"style\": arahan gaya musik dalam bahasa Inggris, paling banyak {MAX_STYLE_CHARS} \
           karakter, untuk situs pembuat lagu AI. Sebut bahwa lagu dinyanyikan dalam bahasa Indonesia, \
           jenis suara penyanyi, alat musik, suasana, dan tempo. Tanpa nama penyanyi, band, atau judul \
           lagu.\n\
         - Kolom \"visual\" tiap bagian: gambaran adegan 3D yang menemani bagian itu. Jangan menulis \
           lirik di layar; aplikasi sudah menampilkannya.\n\n\
         ATURAN VISUAL (untuk kolom \"visual\"):\n{visual}\nGaya animasi: {name} - {summary}{rules}",
        lang = w.language,
        visual = w.visual_rules,
        name = styles::NAME,
        summary = styles::SUMMARY,
        rules = kids::SONG,
    )
}

/// The label the app shows for a part ("Bait 1", "Reff"...).
pub fn label(parts: &[Part], i: usize) -> String {
    match parts[i] {
        Part::Verse => format!(
            "Bait {}",
            parts[..=i].iter().filter(|p| **p == Part::Verse).count()
        ),
        Part::Chorus => "Reff".to_string(),
        Part::Bridge => "Jembatan".to_string(),
        Part::Outro => "Penutup".to_string(),
    }
}

/// The section tag AI Song Maker understands ("[Verse 1]", "[Chorus]"...).
fn tag(parts: &[Part], i: usize) -> String {
    match parts[i] {
        Part::Verse => format!(
            "[Verse {}]",
            parts[..=i].iter().filter(|p| **p == Part::Verse).count()
        ),
        Part::Chorus => "[Chorus]".to_string(),
        Part::Bridge => "[Bridge]".to_string(),
        Part::Outro => "[Outro]".to_string(),
    }
}

/// The lyrics to paste into AI Song Maker, with a tag before each part.
pub fn lyrics_text(song: &SongInfo, scenes: &[Scene]) -> String {
    scenes
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let tag = if i < song.parts.len() {
                tag(&song.parts, i)
            } else {
                format!("[{}]", s.title)
            };
            let lines: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
            format!("{tag}\n{}", lines.join("\n"))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// 16 hex digits naming the lyrics, so a song uploaded for other lyrics is noticed.
pub fn lyrics_hash(song: &SongInfo, scenes: &[Scene]) -> String {
    let digest =
        Sha256::digest(format!("{}\0{}", song.title, lyrics_text(song, scenes)).as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Validates Claude's answer and turns it into the song and its scenes.
pub fn parse(v: &Value) -> Result<(SongInfo, Vec<Scene>), String> {
    let text = |key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let title = text("title");
    if title.is_empty() {
        return Err("AI tidak memberi judul lagu".to_string());
    }
    let style = text("style").replace('\n', " ");
    if style.is_empty() {
        return Err("AI tidak menulis gaya musik".to_string());
    }
    if style.chars().count() > MAX_STYLE_CHARS {
        return Err(format!("Gaya musik lebih dari {MAX_STYLE_CHARS} karakter"));
    }
    let list = v
        .get("parts")
        .and_then(Value::as_array)
        .ok_or("Balasan AI tidak berisi bagian lagu")?;
    if list.len() < MIN_PARTS || list.len() > MAX_PARTS {
        return Err(format!(
            "Lagu harus punya {MIN_PARTS} sampai {MAX_PARTS} bagian, AI menulis {}",
            list.len()
        ));
    }
    let mut parts = Vec::new();
    let mut raw = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let part: Part = serde_json::from_value(item.get("part").cloned().unwrap_or(Value::Null))
            .map_err(|_| format!("Jenis bagian {} tidak dikenal", i + 1))?;
        let lines: Vec<String> = item
            .get("lines")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(clean_line)
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if lines.is_empty() {
            return Err(format!("Bagian {} tidak berisi lirik", i + 1));
        }
        let visual = item
            .get("visual")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        parts.push(part);
        raw.push((lines, visual));
    }
    let scenes: Vec<Scene> = raw
        .into_iter()
        .enumerate()
        .map(|(i, (lines, visual))| Scene {
            title: label(&parts, i),
            narration: lines.join("\n"),
            visual,
            lines: lines
                .into_iter()
                .map(|text| Line {
                    speaker: NARRATOR.to_string(),
                    text,
                })
                .collect(),
            sung: true,
        })
        .collect();
    let song = SongInfo {
        title,
        style,
        parts,
    };
    let all = format!(
        "{}\n{}\n{}",
        song.title,
        song.style,
        lyrics_text(&song, &scenes)
    );
    if let Some(link) = kids::find_link(&all) {
        return Err(format!(
            "Lagu memuat tautan \"{link}\". Lagu anak tidak boleh berisi tautan."
        ));
    }
    let chars = lyrics_text(&song, &scenes).chars().count();
    if chars > MAX_LYRICS_CHARS {
        return Err(format!(
            "Lirik terlalu panjang ({chars} karakter, paling banyak {MAX_LYRICS_CHARS})"
        ));
    }
    Ok((song, scenes))
}

/// A lyric line without a section name, brackets or chords in front.
fn clean_line(line: &str) -> String {
    let mut s = line.trim();
    if s.starts_with('[')
        && let Some((_, rest)) = s.split_once(']')
    {
        s = rest.trim();
    }
    s.to_string()
}

/// The narration step of a kids project: writes the song into `narration.json`.
/// `ask` gets the input and returns Claude's answer.
pub fn write_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    ask: impl Fn(&str, Option<&str>) -> Result<Value, String>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let project = store.load_project(ws, id)?;
    if project.prompt.trim().is_empty() {
        return Err("Prompt masih kosong".to_string());
    }
    (ctx.progress)(0.05, "Meminta lirik lagu dari Claude…");
    let input = build_input(&workspace, &project.prompt);
    let mut error: Option<String> = None;
    for attempt in 0..3 {
        if ctx.cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        if attempt > 0 {
            (ctx.progress)(0.05 + 0.3 * attempt as f32, "Memperbaiki lirik lagu…");
        }
        let reply = ask(&input, error.as_deref())?;
        match parse(&reply) {
            Ok((song, scenes)) => {
                (ctx.progress)(0.95, "Menyimpan lirik lagu");
                let path = store.project_dir(ws, id)?.join(narration::FILE);
                Store::write_json(
                    &path,
                    &NarrationFile {
                        scenes,
                        song: Some(song),
                    },
                )?;
                (ctx.progress)(1.0, "Lirik lagu selesai");
                return Ok(());
            }
            Err(e) => error = Some(e),
        }
    }
    Err(error.unwrap_or_else(|| "AI tidak menulis lagu".to_string()))
}

pub fn write(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    claude_model: Option<&str>,
    learned: &str,
) -> Result<(), String> {
    write_with(store, ws, id, ctx, |input, previous| {
        let mut full = format!("{input}{learned}");
        if let Some(err) = previous {
            full.push_str(&format!(
                "\n\nPERCOBAAN SEBELUMNYA DITOLAK. Perbaiki masalah ini dan tulis ulang lagu lengkap:\n{err}"
            ));
        }
        crate::claude::ask(SYSTEM, &full, SCHEMA, claude_model, &ctx.cancel)
    })
}

/// The song of the project's narration, with its scenes; `None` for a plain narration.
pub fn current(dir: &Path) -> Option<(SongInfo, Vec<Scene>)> {
    let file = Store::read_json::<NarrationFile>(&dir.join(narration::FILE)).ok()?;
    Some((file.song?, file.scenes))
}

pub fn load(dir: &Path) -> Option<SongFile> {
    Store::read_json(&dir.join(FILE)).ok()
}

/// The audio format of an upload, from its first bytes.
pub fn sniff(raw: &[u8]) -> Option<&'static str> {
    if raw.starts_with(b"ID3") || (raw.len() > 1 && raw[0] == 0xFF && raw[1] & 0xE0 == 0xE0) {
        Some("mp3")
    } else if raw.starts_with(b"RIFF") && raw.get(8..12) == Some(b"WAVE") {
        Some("wav")
    } else if raw.get(4..8) == Some(b"ftyp") {
        Some("m4a")
    } else if raw.starts_with(b"OggS") {
        Some("ogg")
    } else if raw.starts_with(b"fLaC") {
        Some("flac")
    } else {
        None
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// The app's guess of when each part starts: the music first plays a short intro and ends with
/// an outro, and the parts in between take time in proportion to their words.
pub fn estimate(scenes: &[Scene], duration: f64) -> (Vec<f64>, f64) {
    let intro = (duration * 0.08).min(8.0);
    let end = duration - (duration * 0.05).min(6.0);
    let weights: Vec<f64> = scenes
        .iter()
        .map(|s| s.narration.split_whitespace().count().max(1) as f64)
        .collect();
    let total: f64 = weights.iter().sum();
    let mut at = intro;
    let mut starts = Vec::with_capacity(scenes.len());
    for w in &weights {
        starts.push(round1(at));
        at += (end - intro) * w / total;
    }
    (starts, round1(end))
}

/// The later steps have to use the new song or the new seconds.
fn song_changed(store: &Store, ws: &str, id: &str) -> Result<(), String> {
    let mut project = store.load_project(ws, id)?;
    pipeline::make_stale(&mut project.steps, Step::Audio);
    project.steps.audio.error = None;
    store.save_project(ws, &project)
}

/// Saves the song the user made from the lyrics. `probe` reads its length.
pub fn save_upload_with(
    store: &Store,
    ws: &str,
    id: &str,
    raw: &[u8],
    probe: impl Fn(&Path) -> Result<f64, String>,
) -> Result<SongFile, String> {
    let dir = store.project_dir(ws, id)?;
    let (song, scenes) =
        current(&dir).ok_or("Buat lirik lagu dulu, lalu buat lagunya dari lirik itu.")?;
    if raw.len() > MAX_BYTES {
        return Err("File lagu terlalu besar (lebih dari 60 MB). Unggah versi MP3.".to_string());
    }
    let ext = sniff(raw)
        .ok_or("File ini bukan lagu yang dikenal. Unggah file MP3, WAV, M4A, OGG, atau FLAC.")?;
    let folder = dir.join(DIR);
    fs::create_dir_all(&folder).map_err(|e| format!("Gagal membuat folder lagu: {e}"))?;
    let name = format!("lagu.{ext}");
    let tmp = folder.join(format!("baru.{ext}"));
    fs::write(&tmp, raw).map_err(|e| format!("Gagal menyimpan lagu: {e}"))?;
    let duration = match probe(&tmp) {
        Ok(d) => d,
        Err(_) => {
            let _ = fs::remove_file(&tmp);
            return Err("Lagu tidak bisa dibaca. Coba unduh ulang dari AI Song Maker.".to_string());
        }
    };
    if !(MIN_SECS..=MAX_SECS).contains(&duration) {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Panjang lagu {duration:.0} detik. Lagu harus antara {MIN_SECS:.0} detik dan {:.0} menit.",
            MAX_SECS / 60.0
        ));
    }
    // The previous song (any format) goes; the new one takes its place.
    if let Ok(entries) = fs::read_dir(&folder) {
        for entry in entries.flatten() {
            if entry.path() != tmp {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    fs::rename(&tmp, folder.join(&name)).map_err(|e| format!("Gagal menyimpan lagu: {e}"))?;
    let (starts, end_secs) = estimate(&scenes, duration);
    let file = SongFile {
        file: name,
        duration_secs: duration,
        lyrics: lyrics_hash(&song, &scenes),
        starts,
        end_secs,
        estimated: true,
    };
    Store::write_json(&dir.join(FILE), &file)?;
    song_changed(store, ws, id)?;
    Ok(file)
}

/// The user's own seconds for the parts, rounded to tenths.
pub fn save_timing(
    store: &Store,
    ws: &str,
    id: &str,
    starts: &[f64],
    end_secs: f64,
) -> Result<SongFile, String> {
    let dir = store.project_dir(ws, id)?;
    let mut file = load(&dir).ok_or("Unggah lagunya dulu.")?;
    check_timing(starts, end_secs, file.starts.len(), file.duration_secs)?;
    file.starts = starts.iter().map(|s| round1(*s)).collect();
    file.end_secs = round1(end_secs);
    file.estimated = false;
    Store::write_json(&dir.join(FILE), &file)?;
    song_changed(store, ws, id)?;
    Ok(file)
}

fn check_timing(starts: &[f64], end: f64, parts: usize, duration: f64) -> Result<(), String> {
    if starts.len() != parts {
        return Err(format!("Isi waktu mulai untuk {parts} bagian lagu"));
    }
    if starts
        .iter()
        .chain([&end])
        .any(|s| !s.is_finite() || *s < 0.0)
    {
        return Err("Waktu harus berupa detik, 0 atau lebih".to_string());
    }
    for (i, pair) in starts.windows(2).enumerate() {
        if pair[1] < pair[0] + 1.0 {
            return Err(format!(
                "Bagian {} harus mulai paling cepat 1 detik setelah bagian {}",
                i + 2,
                i + 1
            ));
        }
    }
    if end < starts[parts - 1] + 1.0 {
        return Err(
            "Lirik selesai harus paling cepat 1 detik setelah bagian terakhir mulai".to_string(),
        );
    }
    if end > duration + 0.05 {
        return Err(format!(
            "Lirik selesai melewati panjang lagu ({duration:.1} detik)"
        ));
    }
    Ok(())
}

/// When each lyric line of one part is sung, from the start of its piece: the part's singing
/// time (`from`..`to`) shared out by the length of each line.
pub fn line_timings(scene: &Scene, from: f64, to: f64) -> Vec<LineTiming> {
    let weights: Vec<f64> = scene
        .lines
        .iter()
        .map(|l| l.text.chars().count().max(4) as f64)
        .collect();
    let total: f64 = weights.iter().sum();
    let span = (to - from).max(0.5);
    let mut at = from;
    weights
        .iter()
        .zip(&scene.lines)
        .map(|(w, line)| {
            let secs = span * w / total;
            let timing = LineTiming {
                speaker: line.speaker.clone(),
                start_secs: at,
                end_secs: at + secs,
            };
            at += secs;
            timing
        })
        .collect()
}

/// The audio step of a kids project. `probe` reads a length; `cut` writes the piece of `song`
/// from `from` seconds, `secs` long (to the end when `None`), as WAV to `out`.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    probe: impl Fn(&Path) -> Result<f64, String>,
    cut: impl Fn(&Path, f64, Option<f64>, &Path) -> Result<(), String>,
) -> Result<(), String> {
    let dir = store.project_dir(ws, id)?;
    let (song, scenes) = current(&dir).ok_or(
        "Narasi ini bukan lirik lagu. Buat lirik lagu dulu di langkah pertama.".to_string(),
    )?;
    let upload = load(&dir).ok_or(
        "Lagu belum diunggah. Buat lagunya di AI Song Maker dari lirik dan gaya musik di langkah ini, lalu unggah filenya.",
    )?;
    if upload.lyrics != lyrics_hash(&song, &scenes) || upload.starts.len() != scenes.len() {
        return Err(
            "Liriknya berubah setelah lagu diunggah. Buat lagu baru dari lirik ini, lalu unggah lagi.".to_string(),
        );
    }
    let source = dir.join(DIR).join(&upload.file);
    if !source.is_file() {
        return Err("File lagu hilang. Unggah lagunya lagi.".to_string());
    }
    check_timing(
        &upload.starts,
        upload.end_secs,
        scenes.len(),
        upload.duration_secs,
    )?;

    // Pieces start on frame boundaries so each one is exactly as long as its scene.
    let frame = |secs: f64| (secs * FPS).round() / FPS;
    let mut bounds: Vec<f64> = vec![0.0];
    bounds.extend(upload.starts.iter().skip(1).map(|s| frame(*s)));
    let source_key = {
        let meta = fs::metadata(&source).map_err(|e| format!("Gagal membaca lagu: {e}"))?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        format!(
            "{}\0{}\0{:?}\0{}",
            upload.file,
            meta.len(),
            modified,
            upload.lyrics
        )
    };
    let audio_dir = dir.join(tts::AUDIO_DIR);
    fs::create_dir_all(&audio_dir).map_err(|e| format!("Gagal membuat folder audio: {e}"))?;
    let total = scenes.len();
    let mut tracks = Vec::with_capacity(total);
    for (i, scene) in scenes.iter().enumerate() {
        if ctx.cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        let from = bounds[i];
        let length = bounds.get(i + 1).map(|next| next - from);
        let digest = Sha256::digest(format!("{source_key}\0{from:.4}\0{length:?}").as_bytes());
        let hash: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
        let name = format!("lagu-{:02}-{hash}.wav", i + 1);
        let path = audio_dir.join(&name);
        if !path.is_file() {
            (ctx.progress)(
                i as f32 / total as f32,
                &format!("Memotong {} ({} dari {total})", scene.title, i + 1),
            );
            let tmp = audio_dir.join(format!("{name}.part.wav"));
            if let Err(e) = cut(&source, from, length, &tmp) {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
            fs::rename(&tmp, &path).map_err(|e| format!("Gagal menyimpan potongan lagu: {e}"))?;
        }
        let duration = match length {
            Some(secs) => secs,
            None => probe(&path)?,
        };
        // The first part's singing starts after the intro; the last one ends before the outro.
        let sing_from = if i == 0 { upload.starts[0] } else { 0.0 };
        let sing_to = if i + 1 == total {
            upload.end_secs - from
        } else {
            duration
        };
        tracks.push(AudioTrack {
            file: name,
            duration_secs: duration,
            lines: line_timings(scene, sing_from.min(duration), sing_to.min(duration)),
        });
    }
    Store::write_json(&dir.join(tts::AUDIO_FILE), &tracks)?;

    let keep: HashSet<&str> = tracks.iter().map(|t| t.file.as_str()).collect();
    if let Ok(entries) = fs::read_dir(&audio_dir) {
        for entry in entries.flatten() {
            if !keep.contains(entry.file_name().to_string_lossy().as_ref()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    (ctx.progress)(1.0, "Lagu siap");
    Ok(())
}

pub fn run(store: &Store, ws: &str, id: &str, ctx: &JobCtx) -> Result<(), String> {
    run_with(
        store,
        ws,
        id,
        ctx,
        crate::combine::probe_duration,
        |song, from, secs, out| cut_piece(song, from, secs, out, &ctx.cancel),
    )
}

/// ffmpeg arguments that write `secs` of `song` from `from` as 44.1 kHz stereo WAV.
pub fn cut_args(song: &Path, from: f64, secs: Option<f64>, out: &Path) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-loglevel".into(), "error".into(), "-i".into()];
    args.push(song.to_string_lossy().to_string());
    // Sample-exact cut after decoding (an -ss before -i would jump to an mp3 frame).
    let mut filter = format!("atrim=start={from:.4}");
    if let Some(secs) = secs {
        filter.push_str(&format!(":duration={secs:.4}"));
    }
    filter.push_str(",asetpts=PTS-STARTPTS,aresample=44100,aformat=channel_layouts=stereo");
    args.extend(["-af".into(), filter, "-c:a".into(), "pcm_s16le".into()]);
    args.push(out.to_string_lossy().to_string());
    args
}

fn cut_piece(
    song: &Path,
    from: f64,
    secs: Option<f64>,
    out: &Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(), String> {
    let mut cmd = crate::process::command("ffmpeg");
    cmd.args(cut_args(song, from, secs, out));
    crate::process::run(
        cmd,
        None,
        cancel,
        std::time::Duration::from_secs(300),
        &mut |_| {},
    )
    .map(|_| ())
    .map_err(|e| format!("Gagal memotong lagu: {e}"))
}

/// What the project page shows about the song.
#[derive(Debug, Serialize)]
pub struct SongView {
    pub title: String,
    pub style: String,
    /// Lyrics with section tags, to paste into AI Song Maker.
    pub lyrics: String,
    pub site: &'static str,
    pub upload: Option<SongFile>,
    /// The uploaded song was made for other lyrics.
    pub outdated: bool,
}

pub fn view(dir: &Path) -> Option<SongView> {
    let (song, scenes) = current(dir)?;
    let upload = load(dir);
    let hash = lyrics_hash(&song, &scenes);
    Some(SongView {
        lyrics: lyrics_text(&song, &scenes),
        outdated: upload.as_ref().is_some_and(|u| u.lyrics != hash),
        title: song.title,
        style: song.style,
        site: SITE,
        upload,
    })
}

pub fn is_sung(scenes: &[Scene]) -> bool {
    !scenes.is_empty() && scenes.iter().all(|s| s.sung)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, StepStatus};
    use serde_json::json;
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn ctx() -> JobCtx {
        JobCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        }
    }

    fn workspace() -> Workspace {
        Workspace {
            id: String::new(),
            name: "Anak".to_string(),
            narration_rules: String::new(),
            visual_rules: "warna cerah".to_string(),
            caption_rules: String::new(),
            language: "Indonesia".to_string(),
            aspect: Aspect::Landscape,
            voice_id: String::new(),
            dialogue: false,
        }
    }

    fn setup() -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store.save_workspace(workspace()).unwrap();
        let mut p = store.create_project(&ws.id, "Berhitung").unwrap();
        p.prompt = "Lagu tentang berhitung satu sampai sepuluh".to_string();
        p.for_kids = true;
        store.save_project(&ws.id, &p).unwrap();
        (dir, store, ws.id, p.id)
    }

    fn answer() -> Value {
        json!({
            "title": "Ayo Berhitung",
            "style": "Cheerful Indonesian children's song, bright female singer, ukulele, 112 BPM",
            "parts": [
                {"part": "verse", "lines": ["Satu, dua, tiga, jari kecil bangun", "  ", "Empat, lima, enam, ayo kita hitung"], "visual": "jari"},
                {"part": "chorus", "lines": ["[Chorus] Ayo berhitung, ayo berhitung"], "visual": "angka"},
                {"part": "verse", "lines": ["Satu bola merah, dua burung biru"], "visual": "bola"},
                {"part": "chorus", "lines": ["Ayo berhitung, ayo berhitung"], "visual": "angka"}
            ]
        })
    }

    fn written(store: &Store, ws: &str, id: &str) {
        write_with(store, ws, id, &ctx(), |_, _| Ok(answer())).unwrap();
    }

    #[test]
    fn a_song_becomes_one_sung_scene_per_part_with_labels_and_tags() {
        let (song, scenes) = parse(&answer()).unwrap();
        assert_eq!(
            song.parts,
            vec![Part::Verse, Part::Chorus, Part::Verse, Part::Chorus]
        );
        let titles: Vec<&str> = scenes.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Bait 1", "Reff", "Bait 2", "Reff"]);
        assert!(
            scenes
                .iter()
                .all(|s| s.sung && s.lines.iter().all(|l| l.is_narrator()))
        );
        assert_eq!(scenes[0].lines.len(), 2, "blank lines are dropped");
        assert_eq!(
            scenes[1].lines[0].text, "Ayo berhitung, ayo berhitung",
            "a tag in front is cut"
        );
        let text = lyrics_text(&song, &scenes);
        assert!(text.starts_with("[Verse 1]\nSatu, dua, tiga"), "{text}");
        assert!(
            text.contains("\n\n[Chorus]\nAyo berhitung") && text.contains("[Verse 2]\nSatu bola")
        );
        assert!(is_sung(&scenes));
    }

    #[test]
    fn a_song_with_problems_is_refused() {
        let mut one = answer();
        one["parts"] = json!([{"part": "verse", "lines": ["a"], "visual": "v"}]);
        assert!(parse(&one).unwrap_err().contains("bagian"));
        let mut linked = answer();
        linked["parts"][0]["lines"][0] = json!("buka www.contoh.com ya");
        assert!(parse(&linked).unwrap_err().contains("tautan"));
        let mut long_style = answer();
        long_style["style"] = json!("x".repeat(MAX_STYLE_CHARS + 1));
        assert!(parse(&long_style).unwrap_err().contains("Gaya"));
        let mut empty = answer();
        empty["parts"][1]["lines"] = json!(["   "]);
        assert!(parse(&empty).unwrap_err().contains("Bagian 2"));
        let mut odd = answer();
        odd["parts"][0]["part"] = json!("rap");
        assert!(parse(&odd).unwrap_err().contains("tidak dikenal"));
    }

    #[test]
    fn writing_retries_with_the_reason_and_keeps_the_old_file_on_failure() {
        let (_d, store, ws, id) = setup();
        let seen = RefCell::new(Vec::new());
        let mut bad = answer();
        bad["title"] = json!("");
        write_with(&store, &ws, &id, &ctx(), |input, previous| {
            seen.borrow_mut()
                .push((input.to_string(), previous.map(String::from)));
            Ok(if seen.borrow().len() == 1 {
                bad.clone()
            } else {
                answer()
            })
        })
        .unwrap();
        let calls = seen.borrow();
        assert_eq!(calls.len(), 2);
        assert!(
            calls[0].0.contains("berhitung satu sampai sepuluh") && calls[0].0.contains(kids::SONG)
        );
        assert!(calls[1].1.as_deref().unwrap().contains("judul"));
        let dir = store.project_dir(&ws, &id).unwrap();
        let (song, scenes) = current(&dir).unwrap();
        assert_eq!(song.title, "Ayo Berhitung");
        assert_eq!(scenes.len(), 4);
        let err = write_with(&store, &ws, &id, &ctx(), |_, _| Ok(bad.clone())).unwrap_err();
        assert!(err.contains("judul"), "{err}");
        assert_eq!(
            current(&dir).unwrap().0.title,
            "Ayo Berhitung",
            "the old song stays"
        );
    }

    #[test]
    fn uploads_are_checked_saved_and_given_estimated_seconds() {
        let (_d, store, ws, id) = setup();
        let probe = |_: &Path| Ok(100.0);
        let err = save_upload_with(&store, &ws, &id, b"ID3....", probe).unwrap_err();
        assert!(err.contains("lirik"), "no lyrics yet: {err}");
        written(&store, &ws, &id);
        assert!(
            save_upload_with(&store, &ws, &id, b"hello", probe)
                .unwrap_err()
                .contains("MP3")
        );
        assert!(
            save_upload_with(&store, &ws, &id, b"ID3....", |_| Ok(5.0))
                .unwrap_err()
                .contains("detik")
        );
        let saved = save_upload_with(&store, &ws, &id, b"ID3 a song", probe).unwrap();
        assert_eq!(saved.file, "lagu.mp3");
        assert!(saved.estimated);
        assert_eq!(saved.starts.len(), 4);
        assert_eq!(saved.starts[0], 8.0, "a short intro is guessed");
        assert!(saved.starts.windows(2).all(|p| p[1] > p[0]));
        assert_eq!(saved.end_secs, 95.0);
        let dir = store.project_dir(&ws, &id).unwrap();
        assert!(dir.join(DIR).join("lagu.mp3").is_file());
        // A new upload in another format replaces the old file.
        save_upload_with(&store, &ws, &id, b"RIFF\0\0\0\0WAVEfmt ", probe).unwrap();
        let names: Vec<String> = fs::read_dir(dir.join(DIR))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, ["lagu.wav"]);
        assert_eq!(sniff(b"OggS"), Some("ogg"));
        assert_eq!(sniff(b"fLaC"), Some("flac"));
        assert_eq!(sniff(b"\0\0\0\x20ftypM4A "), Some("m4a"));
    }

    #[test]
    fn a_new_song_or_new_seconds_make_the_audio_step_stale() {
        let (_d, store, ws, id) = setup();
        written(&store, &ws, &id);
        let mut p = store.load_project(&ws, &id).unwrap();
        for step in [Step::Narration, Step::Cast, Step::Audio, Step::Video] {
            p.steps.get_mut(step).status = StepStatus::Done;
        }
        store.save_project(&ws, &p).unwrap();
        save_upload_with(&store, &ws, &id, b"ID3 x", |_| Ok(60.0)).unwrap();
        let p = store.load_project(&ws, &id).unwrap();
        assert_eq!(p.steps.narration.status, StepStatus::Done);
        assert_eq!(p.steps.audio.status, StepStatus::Stale);
        assert_eq!(p.steps.video.status, StepStatus::Stale);

        let err = save_timing(&store, &ws, &id, &[0.0, 0.5, 20.0, 30.0], 50.0).unwrap_err();
        assert!(err.contains("Bagian 2"), "{err}");
        assert!(save_timing(&store, &ws, &id, &[1.0, 10.0, 20.0], 50.0).is_err());
        assert!(
            save_timing(&store, &ws, &id, &[1.0, 10.0, 20.0, 30.0], 61.0)
                .unwrap_err()
                .contains("panjang lagu")
        );
        let saved = save_timing(&store, &ws, &id, &[6.04, 15.0, 27.0, 40.0], 55.0).unwrap();
        assert_eq!(saved.starts[0], 6.0);
        assert!(!saved.estimated);
    }

    #[test]
    fn the_audio_step_cuts_one_exact_piece_per_part_and_times_the_lines() {
        let (_d, store, ws, id) = setup();
        let err = run_with(&store, &ws, &id, &ctx(), |_| Ok(1.0), |_, _, _, _| Ok(())).unwrap_err();
        assert!(err.contains("lirik lagu"), "{err}");
        written(&store, &ws, &id);
        let err = run_with(&store, &ws, &id, &ctx(), |_| Ok(1.0), |_, _, _, _| Ok(())).unwrap_err();
        assert!(err.contains("diunggah"), "{err}");
        save_upload_with(&store, &ws, &id, b"ID3 x", |_| Ok(60.0)).unwrap();
        save_timing(&store, &ws, &id, &[5.0, 20.01, 33.0, 45.0], 56.0).unwrap();
        let cuts = RefCell::new(Vec::new());
        let cut = |song: &Path, from: f64, secs: Option<f64>, out: &Path| {
            assert!(song.ends_with("lagu/lagu.mp3"));
            cuts.borrow_mut().push((from, secs));
            fs::write(out, b"wav").unwrap();
            Ok(())
        };
        run_with(&store, &ws, &id, &ctx(), |_| Ok(16.0), cut).unwrap();
        let cuts = cuts.into_inner();
        assert_eq!(cuts.len(), 4);
        assert_eq!(
            cuts[0],
            (0.0, Some(20.0)),
            "the first piece holds the intro; cuts land on frames"
        );
        assert!((cuts[1].0 - 20.0).abs() < 1e-9 && (cuts[1].1.unwrap() - 13.0).abs() < 1e-9);
        assert_eq!(cuts[3].1, None, "the last piece runs to the end");
        let dir = store.project_dir(&ws, &id).unwrap();
        let tracks: Vec<AudioTrack> = Store::read_json(&dir.join(tts::AUDIO_FILE)).unwrap();
        assert_eq!(tracks.len(), 4);
        assert!(
            tracks
                .iter()
                .all(|t| t.file.ends_with(".wav")
                    && dir.join(tts::AUDIO_DIR).join(&t.file).is_file())
        );
        assert_eq!(tracks[0].duration_secs, 20.0);
        assert_eq!(tracks[3].duration_secs, 16.0);
        // Bait 1 is sung from 5 s (after the intro) to the end of its piece, line after line.
        let first = &tracks[0].lines;
        assert_eq!(first.len(), 2);
        assert!((first[0].start_secs - 5.0).abs() < 1e-9);
        assert!((first[1].end_secs - 20.0).abs() < 1e-9);
        assert!(first[0].end_secs <= first[1].start_secs + 1e-9);
        // The last part stops at "lirik selesai" (56 s), 11 s into its piece.
        assert!((tracks[3].lines.last().unwrap().end_secs - 11.0).abs() < 1e-9);

        // A second run cuts nothing new.
        let again = RefCell::new(0);
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            |_| Ok(16.0),
            |_, _, _, out| {
                *again.borrow_mut() += 1;
                fs::write(out, b"wav").unwrap();
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(*again.borrow(), 0);
    }

    #[test]
    fn new_lyrics_need_a_new_song() {
        let (_d, store, ws, id) = setup();
        written(&store, &ws, &id);
        save_upload_with(&store, &ws, &id, b"ID3 x", |_| Ok(60.0)).unwrap();
        let mut other = answer();
        other["parts"][0]["lines"][0] = json!("Lirik yang lain sama sekali");
        write_with(&store, &ws, &id, &ctx(), |_, _| Ok(other.clone())).unwrap();
        let dir = store.project_dir(&ws, &id).unwrap();
        assert!(view(&dir).unwrap().outdated);
        let err = run_with(&store, &ws, &id, &ctx(), |_| Ok(1.0), |_, _, _, _| Ok(())).unwrap_err();
        assert!(err.contains("Liriknya berubah"), "{err}");
    }

    #[test]
    fn cut_args_trim_after_decoding_to_wav() {
        let args = cut_args(
            Path::new("lagu.mp3"),
            20.0,
            Some(13.0),
            Path::new("out.wav"),
        );
        let joined = args.join(" ");
        assert!(
            joined.contains("atrim=start=20.0000:duration=13.0000"),
            "{joined}"
        );
        assert!(joined.contains("pcm_s16le") && joined.ends_with("out.wav"));
        assert!(!args.iter().any(|a| a == "-ss"));
        let last = cut_args(Path::new("lagu.mp3"), 40.0, None, Path::new("o.wav")).join(" ");
        assert!(!last.contains("duration="));
    }

    /// Cuts a real file with ffmpeg and checks the pieces add up to the song, sample for sample.
    #[test]
    #[ignore = "butuh ffmpeg"]
    fn live_cut_pieces_add_up() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("lagu.mp3");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=20",
            ])
            .arg(&song)
            .status()
            .unwrap();
        assert!(status.success());
        let cancel = AtomicBool::new(false);
        let a = dir.path().join("a.wav");
        let b = dir.path().join("b.wav");
        cut_piece(&song, 0.0, Some(7.0), &a, &cancel).unwrap();
        cut_piece(&song, 7.0, None, &b, &cancel).unwrap();
        let da = crate::combine::probe_duration(&a).unwrap();
        let db = crate::combine::probe_duration(&b).unwrap();
        assert!((da - 7.0).abs() < 0.001, "{da}");
        assert!((da + db - crate::combine::probe_duration(&song).unwrap()).abs() < 0.06);
    }
}
