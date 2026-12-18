//! Step 2, actors: links every speaker of a conversation to one of the workspace's actors.
//! Speakers whose name matches an actor get that actor; the rest are made up by Claude from
//! the script (looks and personality) and added to the workspace, so the next episode can
//! use them again. Every actor then gets an illustration, which scenes place with
//! `<Aktor id="..."/>`: anime pictures from Google's image model when the user saved a
//! Gemini key (`anime`), else a Remotion component Claude draws once (`actors::art_files`).
//! The user can pick another actor for a speaker afterwards ([`set_role`]); the voice is
//! chosen per actor. A plain narration (no conversation) has no actors, so the step is done
//! at once.

use crate::actors;
use crate::anime;
use crate::claude;
use crate::gemini;
use crate::jobs::JobCtx;
use crate::model::{Actor, Scene, Step, StepStatus, Workspace};
use crate::narration::{self, NarrationFile};
use crate::render::{self, Job, JobScene};
use crate::scenes;
use crate::store::Store;
use crate::styles;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

pub const FILE: &str = "cast.json";

/// Which actor speaks the lines of one speaker name of the narration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Role {
    pub speaker: String,
    pub actor_id: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CastFile {
    pub roles: Vec<Role>,
    /// What the user should know, such as an illustration that failed or a missing voice.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// A speaker with the actor that plays them.
#[derive(Debug, Clone, PartialEq)]
pub struct Casting {
    pub speaker: String,
    pub actor: Actor,
}

pub const PROFILE_SYSTEM: &str = "Kamu sutradara pemeran untuk video animasi edukasi. Dari naskah \
percakapan, buat profil untuk tiap tokoh yang diminta: penampilan yang mudah digambar dan mudah dikenali \
(umur kira-kira, bentuk tubuh, rambut, pakaian dengan warna yang jelas, satu ciri khas), dan kepribadian \
singkat yang cocok dengan cara bicaranya di naskah. Tiap tokoh harus terlihat berbeda satu sama lain. \
Jangan meniru tokoh dari film, anime, kartun atau game yang sudah ada. Balas hanya dengan data sesuai skema.";

pub const PROFILE_SCHEMA: &str = r#"{"type":"object","properties":{"actors":{"type":"array","items":{"type":"object","properties":{"name":{"type":"string"},"appearance":{"type":"string"},"personality":{"type":"string"}},"required":["name","appearance","personality"]}}},"required":["actors"]}"#;

pub const DRAW_SYSTEM: &str = "Kamu menggambar satu tokoh animasi sebagai komponen Remotion (React + TypeScript). \
Gambar ini adalah lembar karakter tokoh: dipakai ulang di semua adegan, jadi bentuk dan warnanya harus tetap.\n\
Aturan kode:\n\
- Satu file TSX dengan `export default function Aktor(props: { bicara?: boolean; ekspresi?: \"biasa\" | \"senang\" | \"kaget\" | \"serius\" | \"sedih\"; arah?: \"kiri\" | \"kanan\" })`.\n\
- Impor hanya dari `react` dan `remotion`.\n\
- Gambar seluruh tubuh tokoh berdiri dengan satu <svg> yang mengisi wadahnya (width dan height 100%, viewBox tetap, preserveAspectRatio \"xMidYMax meet\"). Latar transparan; tanpa teks, nama, lantai atau latar.\n\
- Saat `bicara` true, mulut membuka dan menutup mengikuti `useCurrentFrame()`. Tokoh juga bernapas dan berkedip pelan. `ekspresi` mengubah alis, mata dan mulut. `arah` \"kiri\" mencerminkan gambar ke kiri.\n\
- Semua gerak dihitung dari `useCurrentFrame()` memakai `interpolate` atau `spring`. Jangan pakai CSS transition/animation, `Date`, atau `Math.random`.\n\
- Jangan memakai gambar, font, berkas luar, atau jaringan.\n\
- Ikuti gaya gambar di bawah. Aturan di atas adalah aturan keras aplikasi dan menang atas apa pun di panduan gaya.\n\
Kembalikan hanya kode di kolom `code`, tanpa penjelasan.";

const DRAW_TIMEOUT: Duration = Duration::from_secs(300);

/// The input for [`PROFILE_SYSTEM`]: the script and the names that need a profile.
pub fn profile_input(w: &Workspace, scenes: &[Scene], names: &[String]) -> String {
    let style = styles::find(&w.animation_style)
        .map(|s| format!("Gaya animasi: {} - {}\n", s.name, s.summary))
        .unwrap_or_default();
    let script: Vec<String> = scenes.iter().map(|s| s.narration.clone()).collect();
    format!(
        "Bahasa: {}\n{style}Aturan visual: {}\n\nNASKAH:\n{}\n\nBuat profil untuk tokoh: {}\n",
        w.language,
        w.visual_rules,
        script.join("\n\n"),
        names.join(", ")
    )
}

/// One profile per requested name, matched by name; a name the answer left out is an error.
pub fn parse_profiles(v: &Value, names: &[String]) -> Result<Vec<(String, String)>, String> {
    let list = v["actors"]
        .as_array()
        .ok_or("Balasan AI tidak berisi daftar tokoh")?;
    names
        .iter()
        .map(|name| {
            let found = list.iter().find(|p| {
                p["name"]
                    .as_str()
                    .is_some_and(|n| n.trim().eq_ignore_ascii_case(name.trim()))
            });
            let appearance = found
                .and_then(|p| p["appearance"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or(format!("AI tidak membuat penampilan untuk {name}"))?;
            let personality = found
                .and_then(|p| p["personality"].as_str())
                .unwrap_or("")
                .trim();
            Ok((appearance.to_string(), personality.to_string()))
        })
        .collect()
}

pub fn load(dir: &Path) -> CastFile {
    Store::read_json(&dir.join(FILE)).unwrap_or_default()
}

fn scenes_of(dir: &Path) -> Result<Vec<Scene>, String> {
    Ok(
        Store::read_json::<NarrationFile>(&dir.join(narration::FILE))
            .map_err(|_| "Narasi belum dibuat. Buat narasi dulu.".to_string())?
            .scenes,
    )
}

/// What became of one drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawn {
    /// The style key the drawing was really made for, when it is not the run's: a Claude
    /// drawing made because the anime pictures failed is recorded under the key without
    /// pictures, so the next run tries the pictures again.
    pub style_key: Option<String>,
    /// What the user should know about this drawing (added to the step's notes).
    pub note: Option<String>,
}

/// Draws one actor's illustration files, reporting `(fraction, message)` along the way.
pub type Draw<'a> = dyn FnMut(&Actor, &mut dyn FnMut(f32, &str)) -> Result<Drawn, String> + 'a;

/// Same as [`run`], with Claude's profiles and the drawing injected for tests.
/// `draw` writes the actor's illustration files; `style_key` says which style it is for.
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    style_key: &str,
    ask_profiles: impl FnOnce(&str) -> Result<Value, String>,
    draw: &mut Draw,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let dir = store.project_dir(ws, id)?;
    let scenes = scenes_of(&dir)?;
    let speakers = narration::speakers(&scenes);
    let previous = load(&dir);
    let mut all = actors::load(store, ws)?;

    // Keep the user's own picks, then match by name, then make the rest.
    let mut roles: Vec<Role> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for speaker in &speakers {
        let kept = previous
            .roles
            .iter()
            .find(|r| r.speaker.eq_ignore_ascii_case(speaker))
            .filter(|r| all.iter().any(|a| a.id == r.actor_id));
        let actor_id = match kept {
            Some(r) => Some(r.actor_id.clone()),
            None => actors::find_by_name(&all, speaker).map(|a| a.id.clone()),
        };
        match actor_id {
            Some(actor_id) => roles.push(Role {
                speaker: speaker.clone(),
                actor_id,
            }),
            None => missing.push(speaker.clone()),
        }
    }

    if !missing.is_empty() {
        if ctx.cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        (ctx.progress)(0.05, &format!("Membuat aktor baru: {}", missing.join(", ")));
        let reply = ask_profiles(&profile_input(&workspace, &scenes, &missing))?;
        let profiles = parse_profiles(&reply, &missing)?;
        for (name, (appearance, personality)) in missing.iter().zip(profiles) {
            let actor = actors::upsert(
                store,
                ws,
                Actor {
                    id: String::new(),
                    name: name.clone(),
                    appearance,
                    personality,
                    voice_id: String::new(),
                    voice_title: String::new(),
                },
            )?;
            roles.push(Role {
                speaker: name.clone(),
                actor_id: actor.id.clone(),
            });
            all.push(actor);
        }
        // Keep the order of the script.
        roles.sort_by_key(|r| {
            speakers
                .iter()
                .position(|s| s.eq_ignore_ascii_case(&r.speaker))
        });
    }

    let mut notes = Vec::new();
    let count = roles.len().max(1);
    for (i, role) in roles.iter().enumerate() {
        if ctx.cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        let actor = all
            .iter()
            .find(|a| a.id == role.actor_id)
            .expect("role actor exists");
        // Pictures the user uploaded are theirs: never drawn over, only reported on.
        if actors::is_uploaded(store, ws, &actor.id) {
            notes.extend(actors::upload_notes(store, ws, actor));
            continue;
        }
        if actors::art_is_current(store, ws, actor, style_key) {
            continue;
        }
        let base = 0.15 + 0.8 * i as f32 / count as f32;
        (ctx.progress)(base, &format!("Menggambar {}…", actor.name));
        let mut sub = |part: f32, message: &str| {
            (ctx.progress)(base + 0.8 / count as f32 * part.clamp(0.0, 1.0), message)
        };
        match draw(actor, &mut sub) {
            Ok(drawn) => {
                let key = drawn.style_key.as_deref().unwrap_or(style_key);
                actors::mark_art(store, ws, &actor.id, &actors::art_hash(actor, key))?;
                notes.extend(drawn.note);
            }
            // An illustration that failed is not worth losing the cast over: scenes draw the
            // actor from its description instead, and the next run tries again.
            Err(e) if e == "Dibatalkan" => return Err(e),
            Err(e) => notes.push(format!("Ilustrasi {} gagal dibuat: {e}", actor.name)),
        }
    }
    if !workspace.uses_lemo() {
        let voiceless: Vec<&str> = roles
            .iter()
            .filter_map(|r| all.iter().find(|a| a.id == r.actor_id))
            .filter(|a| a.voice_id.is_empty())
            .map(|a| a.name.as_str())
            .collect();
        if !voiceless.is_empty() {
            notes.push(format!("Pilih suara untuk: {}.", voiceless.join(", ")));
        }
    }

    Store::write_json(&dir.join(FILE), &CastFile { roles, notes })?;
    (ctx.progress)(1.0, "Aktor siap");
    Ok(())
}

/// Every speaker of the narration with its actor, in the order they first speak.
/// An error when a speaker has no actor (the actor step was not run since the narration
/// changed, or the actor was deleted).
pub fn castings(store: &Store, ws: &str, id: &str) -> Result<Vec<Casting>, String> {
    let dir = store.project_dir(ws, id)?;
    let speakers = narration::speakers(&scenes_of(&dir)?);
    let roles = load(&dir).roles;
    let all = actors::load(store, ws)?;
    speakers
        .iter()
        .map(|speaker| {
            roles
                .iter()
                .find(|r| r.speaker.eq_ignore_ascii_case(speaker))
                .and_then(|r| all.iter().find(|a| a.id == r.actor_id))
                .map(|actor| Casting {
                    speaker: speaker.clone(),
                    actor: actor.clone(),
                })
                .ok_or(format!(
                    "Aktor untuk {speaker} belum dipilih. Jalankan langkah Aktor lagi."
                ))
        })
        .collect()
}

/// The actor that plays `speaker`.
pub fn actor_for<'a>(castings: &'a [Casting], speaker: &str) -> Option<&'a Actor> {
    castings
        .iter()
        .find(|c| c.speaker.eq_ignore_ascii_case(speaker))
        .map(|c| &c.actor)
}

/// The user picks another actor for a speaker. When the actor step was done, the steps
/// after it are out of date now (another voice, another look).
pub fn set_role(
    store: &Store,
    ws: &str,
    id: &str,
    speaker: &str,
    actor_id: &str,
) -> Result<CastFile, String> {
    let dir = store.project_dir(ws, id)?;
    if !actors::load(store, ws)?.iter().any(|a| a.id == actor_id) {
        return Err("Aktor tidak ditemukan".to_string());
    }
    let speakers = narration::speakers(&scenes_of(&dir)?);
    let speaker = speakers
        .iter()
        .find(|s| s.eq_ignore_ascii_case(speaker))
        .ok_or(format!("{speaker} tidak berbicara di narasi ini"))?;
    let mut cast = load(&dir);
    match cast
        .roles
        .iter_mut()
        .find(|r| r.speaker.eq_ignore_ascii_case(speaker))
    {
        Some(role) => role.actor_id = actor_id.to_string(),
        None => cast.roles.push(Role {
            speaker: speaker.clone(),
            actor_id: actor_id.to_string(),
        }),
    }
    Store::write_json(&dir.join(FILE), &cast)?;
    let mut project = store.load_project(ws, id)?;
    if project.steps.cast.status == StepStatus::Done {
        crate::pipeline::succeed(&mut project.steps, Step::Cast);
        store.save_project(ws, &project)?;
    }
    Ok(cast)
}

/// An actor of this project got another voice or look: when it plays a speaker here and the
/// step is done, the later steps need a new run (new voice, new drawing in the scenes).
pub fn actor_changed(store: &Store, ws: &str, id: &str, actor_id: &str) -> Result<(), String> {
    let dir = store.project_dir(ws, id)?;
    if !load(&dir).roles.iter().any(|r| r.actor_id == actor_id) {
        return Ok(());
    }
    let mut project = store.load_project(ws, id)?;
    if project.steps.cast.status == StepStatus::Done {
        crate::pipeline::succeed(&mut project.steps, Step::Cast);
        store.save_project(ws, &project)?;
    }
    Ok(())
}

/// A drawing was thrown away: the actor step has to run again to draw it.
pub fn needs_drawing(store: &Store, ws: &str, id: &str) -> Result<(), String> {
    let mut project = store.load_project(ws, id)?;
    if project.steps.cast.status == StepStatus::Done {
        project.steps.cast.status = StepStatus::Stale;
        store.save_project(ws, &project)?;
    }
    Ok(())
}

/// The text Claude gets to draw one actor.
pub fn draw_input(style: &str, actor: &Actor, previous_error: Option<&str>) -> String {
    let mut input = format!(
        "{style}\n\nTokoh: {}\nPenampilan: {}\nKepribadian: {}",
        actor.name, actor.appearance, actor.personality
    );
    if let Some(err) = previous_error {
        input.push_str(&format!(
            "\n\nPERCOBAAN SEBELUMNYA GAGAL. Perbaiki masalah berikut dan tulis ulang kode lengkap:\n{err}"
        ));
    }
    input
}

/// Moves a finished set of anime pictures into the actor's folder and makes its still.
/// The Claude drawing, if any, goes: the pictures replace it.
fn keep_pictures(files: &actors::ArtFiles, made: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Gagal menyimpan gambar aktor: {e}");
    if files.images.exists() {
        std::fs::remove_dir_all(&files.images).map_err(fail)?;
    }
    if std::fs::rename(made, &files.images).is_err() {
        // Another drive: copy instead.
        std::fs::create_dir_all(&files.images).map_err(fail)?;
        for entry in std::fs::read_dir(made).map_err(fail)? {
            let entry = entry.map_err(fail)?;
            std::fs::copy(entry.path(), files.images.join(entry.file_name())).map_err(fail)?;
        }
    }
    std::fs::copy(anime::pose_files(&files.images, "biasa").0, &files.still).map_err(fail)?;
    if files.code.exists() {
        std::fs::remove_file(&files.code).map_err(fail)?;
    }
    Ok(())
}

/// Makes one actor's drawing files, reporting `(fraction, message)` along the way.
pub type MakeArt<'a> = dyn FnMut(&Actor, &mut dyn FnMut(f32, &str)) -> Result<(), String> + 'a;

/// Anime pictures as the first choice of a drawing, with what falling back to Claude needs.
pub struct Pictures<'a> {
    /// Makes every picture of the actor (Gemini).
    pub draw: Box<MakeArt<'a>>,
    /// The run's style key without pictures: a Claude drawing made instead is recorded
    /// under it, so the next run tries the pictures again.
    pub plain_key: String,
    /// Why the pictures stopped working in this run (key, quota, model or connection), so
    /// the other actors go straight to Claude instead of waiting on the same error.
    pub down: Option<String>,
}

/// Draws one actor: the anime pictures when there are any, else, or when they fail, the
/// Claude drawing (`claude`). A failure of the pictures is a note, never the end of the
/// step; `claude_current` says a Claude drawing from an earlier fallback is still good.
pub fn draw_one(
    actor: &Actor,
    progress: &mut dyn FnMut(f32, &str),
    pictures: Option<&mut Pictures>,
    claude_current: bool,
    claude: &mut MakeArt,
) -> Result<Drawn, String> {
    let Some(pics) = pictures else {
        claude(actor, progress)?;
        return Ok(Drawn::default());
    };
    let note = match &pics.down {
        Some(_) => format!(
            "Gambar anime {} tidak dicoba karena layanan gambar gagal di aktor sebelumnya, jadi dipakai gambar Claude.",
            actor.name
        ),
        None => match (pics.draw)(actor, progress) {
            Ok(()) => return Ok(Drawn::default()),
            Err(e) if e == "Dibatalkan" => return Err(e),
            Err(e) => {
                if !gemini::is_refusal(&e) {
                    pics.down = Some(e.clone());
                }
                format!(
                    "Gambar anime {} gagal dibuat ({e}), jadi dipakai gambar Claude. Langkah Aktor berikutnya mencoba gambar anime lagi.",
                    actor.name
                )
            }
        },
    };
    if !claude_current {
        progress(0.0, &format!("Menggambar {} dengan Claude…", actor.name));
        claude(actor, progress).map_err(|e| format!("{e} ({note})"))?;
    }
    Ok(Drawn {
        style_key: Some(pics.plain_key.clone()),
        note: Some(note),
    })
}

/// Runs the step for real: Claude for the profiles; Gemini (with `gemini` = key and model)
/// or Claude and the renderer for the drawings.
pub fn run(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    renderer_dir: &Path,
    claude_model: Option<&str>,
    gemini: Option<(&str, &str)>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let root = styles::repo_root(renderer_dir);
    // The style files are pasted (no tools): a drawing is one small file.
    let mode = match scenes::mode_for(&workspace, false) {
        scenes::StyleMode::Custom => scenes::StyleMode::Custom,
        _ => scenes::StyleMode::Paste,
    };
    let style = scenes::style_block(&workspace, mode, &root)?;
    let plain_key = scenes::style_key(&workspace, &root);
    // Pictures from another source or model are made again.
    let key = match gemini {
        Some((_, model)) => format!("{plain_key}\0gemini:{model}"),
        None => plain_key.clone(),
    };
    let cancel = &*ctx.cancel;
    let work = store.project_dir(ws, id)?.join("staging").join("actors");
    std::fs::create_dir_all(&work).map_err(|e| format!("Gagal membuat folder kerja: {e}"))?;

    let mut pictures = gemini.map(|(api_key, model)| Pictures {
        plain_key: plain_key.clone(),
        down: None,
        draw: Box::new({
            let work = work.clone();
            move |actor: &Actor, progress: &mut dyn FnMut(f32, &str)| {
                let files = actors::art_files(store, ws, &actor.id)?;
                let made = work.join(&actor.id);
                let _ = std::fs::remove_dir_all(&made);
                anime::draw(api_key, model, actor, &made, cancel, &mut |done, total| {
                    progress(
                        done as f32 / total as f32,
                        &format!("Menggambar {} dengan Gemini ({done}/{total})…", actor.name),
                    )
                })?;
                keep_pictures(&files, &made)
            }
        }),
    });
    let mut claude_draw = |actor: &Actor, _: &mut dyn FnMut(f32, &str)| -> Result<(), String> {
        let files = actors::art_files(store, ws, &actor.id)?;
        let draft = work.join(format!("{}.tsx", actor.id));
        let still = work.join(format!("{}.png", actor.id));
        let code = scenes::generate_with_retry(
            |prev| {
                let reply = claude::ask(
                    DRAW_SYSTEM,
                    &draw_input(&style, actor, prev),
                    scenes::SCHEMA,
                    claude_model,
                    cancel,
                )?;
                Ok(scenes::extract_code(&reply))
            },
            |code| {
                std::fs::write(&draft, code).map_err(|e| format!("Gagal menulis gambar: {e}"))?;
                let job = Job {
                    scenes: vec![JobScene {
                        file: Some(draft.to_string_lossy().to_string()),
                        title: actor.name.clone(),
                        narration: String::new(),
                        duration_in_frames: 30,
                        assets: Vec::new(),
                        lines: Vec::new(),
                        actors: Vec::new(),
                    }],
                    width: 720,
                    height: 720,
                    fps: 30,
                    output: still.to_string_lossy().to_string(),
                    assets: Vec::new(),
                    actors: Vec::new(),
                };
                render::run_node(
                    renderer_dir,
                    "actor",
                    &job,
                    &work.join("actor-job.json"),
                    cancel,
                    DRAW_TIMEOUT,
                    &mut |_, _| {},
                )
                .map_err(|e| format!("{e}\n\nKode sebelumnya:\n{code}"))
            },
        )?
        .ok_or("tiga kali percobaan ditolak pemeriksa gambar".to_string())?;
        std::fs::write(&files.code, code).map_err(|e| format!("Gagal menyimpan gambar: {e}"))?;
        std::fs::copy(&still, &files.still).map_err(|e| format!("Gagal menyimpan gambar: {e}"))?;
        // A Claude drawing replaces older anime pictures (the key was removed).
        if files.images.exists() {
            std::fs::remove_dir_all(&files.images)
                .map_err(|e| format!("Gagal menghapus gambar lama: {e}"))?;
        }
        Ok(())
    };

    let result = run_with(
        store,
        ws,
        id,
        ctx,
        &key,
        |input| claude::ask(PROFILE_SYSTEM, input, PROFILE_SCHEMA, claude_model, cancel),
        &mut |actor, progress| {
            // A Claude drawing kept from an earlier fallback is not made again.
            let claude_current = pictures.is_some()
                && actors::art_is_current(store, ws, actor, &plain_key)
                && actors::art_files(store, ws, &actor.id)
                    .map(|f| f.code.is_file())
                    .unwrap_or(false);
            draw_one(
                actor,
                progress,
                pictures.as_mut(),
                claude_current,
                &mut claude_draw,
            )
        },
    );
    let _ = std::fs::remove_dir_all(&work);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, Line};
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

    fn line(speaker: &str, text: &str) -> Line {
        Line {
            speaker: speaker.into(),
            text: text.into(),
        }
    }

    fn setup(engine: &str) -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store
            .save_workspace(Workspace {
                id: String::new(),
                name: "W".into(),
                narration_rules: String::new(),
                visual_rules: "warna cerah".into(),
                caption_rules: String::new(),
                language: "Indonesia".into(),
                aspect: Aspect::Landscape,
                voice_id: "narator-voice".into(),
                animation_style: "custom".into(),
                video_engine: engine.into(),
                lemo_style: String::new(),
                dialogue: true,
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        let lines = vec![
            line("Narator", "Di kelas."),
            line("Raka", "Halo."),
            line("Ilsa", "Siapa?"),
        ];
        let scenes = vec![Scene {
            title: "A".into(),
            narration: narration::lines_as_text(&lines),
            visual: "v".into(),
            lines,
        }];
        let path = store
            .project_dir(&ws.id, &p.id)
            .unwrap()
            .join(narration::FILE);
        Store::write_json(&path, &NarrationFile { scenes }).unwrap();
        (dir, store, ws.id, p.id)
    }

    fn existing(store: &Store, ws: &str, name: &str, voice: &str) -> Actor {
        actors::upsert(
            store,
            ws,
            Actor {
                id: String::new(),
                name: name.into(),
                appearance: "rambut hitam".into(),
                personality: String::new(),
                voice_id: voice.into(),
                voice_title: String::new(),
            },
        )
        .unwrap()
    }

    fn profiles(names: &[&str]) -> Value {
        json!({"actors": names.iter().map(|n| json!({"name": n, "appearance": format!("tampilan {n}"), "personality": "ramah"})).collect::<Vec<_>>()})
    }

    fn drawing_ok(
        store: &Store,
        ws: &str,
    ) -> impl FnMut(&Actor, &mut dyn FnMut(f32, &str)) -> Result<Drawn, String> {
        let (store_root, ws) = (store.workspace_dir(ws).unwrap(), ws.to_string());
        move |a: &Actor, _: &mut dyn FnMut(f32, &str)| {
            let _ = &ws;
            let d = store_root.join(actors::DIR);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(format!("{}.tsx", a.id)), "kode").unwrap();
            Ok(Drawn::default())
        }
    }

    #[test]
    fn known_names_are_picked_and_new_ones_are_made_with_claude() {
        let (_d, store, ws, id) = setup("remotion");
        let raka = existing(&store, &ws, "Raka", "v-raka");
        let asked = RefCell::new(String::new());
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "gaya",
            |input| {
                *asked.borrow_mut() = input.to_string();
                Ok(profiles(&["Ilsa"]))
            },
            &mut drawing_ok(&store, &ws),
        )
        .unwrap();
        assert!(asked.borrow().contains("Buat profil untuk tokoh: Ilsa"));
        assert!(
            asked.borrow().contains("Raka: Halo."),
            "the script is given"
        );
        let cast = load(&store.project_dir(&ws, &id).unwrap());
        assert_eq!(cast.roles.len(), 2);
        assert_eq!(
            cast.roles[0],
            Role {
                speaker: "Raka".into(),
                actor_id: raka.id.clone()
            }
        );
        assert_eq!(cast.roles[1].speaker, "Ilsa");
        let all = actors::load(&store, &ws).unwrap();
        let ilsa = all.iter().find(|a| a.name == "Ilsa").unwrap();
        assert_eq!(ilsa.appearance, "tampilan Ilsa");
        assert_eq!(cast.notes, vec!["Pilih suara untuk: Ilsa.".to_string()]);
        let c = castings(&store, &ws, &id).unwrap();
        assert_eq!(actor_for(&c, "raka").unwrap().voice_id, "v-raka");
    }

    #[test]
    fn nothing_is_asked_or_drawn_again_when_all_is_current() {
        let (_d, store, ws, id) = setup("remotion");
        existing(&store, &ws, "Raka", "v1");
        existing(&store, &ws, "Ilsa", "v2");
        let draws = RefCell::new(0);
        let mut draw = drawing_ok(&store, &ws);
        let mut counting = |a: &Actor, p: &mut dyn FnMut(f32, &str)| {
            *draws.borrow_mut() += 1;
            draw(a, p)
        };
        let never = |_: &str| -> Result<Value, String> { panic!("no new actors") };
        run_with(&store, &ws, &id, &ctx(), "gaya", never, &mut counting).unwrap();
        assert_eq!(*draws.borrow(), 2);
        run_with(&store, &ws, &id, &ctx(), "gaya", never, &mut counting).unwrap();
        assert_eq!(*draws.borrow(), 2, "current drawings are kept");
        run_with(&store, &ws, &id, &ctx(), "gaya-lain", never, &mut counting).unwrap();
        assert_eq!(*draws.borrow(), 4, "a new style draws again");
        assert!(load(&store.project_dir(&ws, &id).unwrap()).notes.is_empty());
    }

    #[test]
    fn uploaded_pictures_are_never_drawn_over_and_their_gaps_are_noted() {
        let (_d, store, ws, id) = setup("lemo");
        let raka = existing(&store, &ws, "Raka", "");
        existing(&store, &ws, "Ilsa", "");
        let mut copy = |raw: &[u8], out: &std::path::Path, _: bool| {
            std::fs::write(out, raw).map_err(|e| e.to_string())
        };
        actors::save_upload_with(&store, &ws, &raka.id, "biasa", b"p", &mut copy).unwrap();
        let drawn = RefCell::new(Vec::new());
        let mut draw = drawing_ok(&store, &ws);
        let mut tracking = |a: &Actor, p: &mut dyn FnMut(f32, &str)| {
            drawn.borrow_mut().push(a.name.clone());
            draw(a, p)
        };
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "g",
            |_| unreachable!(),
            &mut tracking,
        )
        .unwrap();
        assert_eq!(
            *drawn.borrow(),
            vec!["Ilsa".to_string()],
            "Raka is the user's"
        );
        let notes = load(&store.project_dir(&ws, &id).unwrap()).notes;
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].contains("Gambar unggahan Raka belum lengkap"),
            "{notes:?}"
        );
    }

    #[test]
    fn a_failed_drawing_is_a_note_not_a_failure() {
        let (_d, store, ws, id) = setup("lemo");
        existing(&store, &ws, "Raka", "");
        existing(&store, &ws, "Ilsa", "");
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "g",
            |_| unreachable!(),
            &mut |_, _| Err("rusak".into()),
        )
        .unwrap();
        let cast = load(&store.project_dir(&ws, &id).unwrap());
        assert_eq!(cast.notes.len(), 2);
        assert!(cast.notes[0].contains("Ilustrasi Raka gagal dibuat: rusak"));
        // A Lemo film has no voice, so no note asks for one.
        assert!(!cast.notes.iter().any(|n| n.contains("suara")));
    }

    fn pictures<'a>(
        calls: &'a RefCell<usize>,
        answer: &'a dyn Fn() -> Result<(), String>,
    ) -> Pictures<'a> {
        Pictures {
            plain_key: "gaya".into(),
            down: None,
            draw: Box::new(move |_: &Actor, _: &mut dyn FnMut(f32, &str)| {
                *calls.borrow_mut() += 1;
                answer()
            }),
        }
    }

    fn actor_named(name: &str) -> Actor {
        Actor {
            id: name.to_lowercase(),
            name: name.into(),
            appearance: "rambut hitam".into(),
            personality: String::new(),
            voice_id: String::new(),
            voice_title: String::new(),
        }
    }

    #[test]
    fn without_pictures_claude_draws_as_before() {
        let claude = RefCell::new(0);
        let drawn = draw_one(
            &actor_named("Raka"),
            &mut |_, _| {},
            None,
            false,
            &mut |_, _| {
                *claude.borrow_mut() += 1;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(drawn, Drawn::default());
        assert_eq!(*claude.borrow(), 1);
    }

    #[test]
    fn pictures_that_work_need_no_claude() {
        let calls = RefCell::new(0);
        let ok = || Ok(());
        let mut pics = pictures(&calls, &ok);
        let drawn = draw_one(
            &actor_named("Raka"),
            &mut |_, _| {},
            Some(&mut pics),
            false,
            &mut |_, _| panic!("no Claude drawing"),
        )
        .unwrap();
        assert_eq!(drawn, Drawn::default());
        assert_eq!(*calls.borrow(), 1);
    }

    #[test]
    fn a_quota_error_falls_back_to_claude_and_the_next_actor_skips_the_pictures() {
        let calls = RefCell::new(0);
        let quota = || {
            Err(
                "Kuota atau batas Gemini habis (quota exceeded). Coba lagi sebentar lagi."
                    .to_string(),
            )
        };
        let mut pics = pictures(&calls, &quota);
        let claude = RefCell::new(0);
        let mut claude_draw = |_: &Actor, _: &mut dyn FnMut(f32, &str)| {
            *claude.borrow_mut() += 1;
            Ok(())
        };
        let first = draw_one(
            &actor_named("Raka"),
            &mut |_, _| {},
            Some(&mut pics),
            false,
            &mut claude_draw,
        )
        .unwrap();
        assert_eq!(
            first.style_key.as_deref(),
            Some("gaya"),
            "recorded as a Claude drawing"
        );
        let note = first.note.unwrap();
        assert!(
            note.contains("Raka")
                && note.contains("quota exceeded")
                && note.contains("gambar Claude"),
            "{note}"
        );
        let second = draw_one(
            &actor_named("Ilsa"),
            &mut |_, _| {},
            Some(&mut pics),
            false,
            &mut claude_draw,
        )
        .unwrap();
        assert_eq!(
            *calls.borrow(),
            1,
            "the pictures are not tried again in this run"
        );
        assert_eq!(*claude.borrow(), 2);
        assert!(second.note.unwrap().contains("tidak dicoba"));
    }

    #[test]
    fn a_refused_picture_falls_back_for_that_actor_only() {
        let calls = RefCell::new(0);
        let refused = || {
            Err(format!(
                "Gemini menolak permintaan gambar (SAFETY). {}",
                gemini::REFUSED_HINT
            ))
        };
        let mut pics = pictures(&calls, &refused);
        for name in ["Raka", "Ilsa"] {
            let drawn = draw_one(
                &actor_named(name),
                &mut |_, _| {},
                Some(&mut pics),
                false,
                &mut |_, _| Ok(()),
            )
            .unwrap();
            assert!(drawn.note.unwrap().contains("SAFETY"));
        }
        assert_eq!(*calls.borrow(), 2, "every actor still tries its pictures");
        assert!(pics.down.is_none());
    }

    #[test]
    fn a_claude_drawing_from_an_earlier_fallback_is_kept() {
        let calls = RefCell::new(0);
        let quota = || Err("Kuota habis".to_string());
        let mut pics = pictures(&calls, &quota);
        let drawn = draw_one(
            &actor_named("Raka"),
            &mut |_, _| {},
            Some(&mut pics),
            true,
            &mut |_, _| panic!("the kept drawing is not made again"),
        )
        .unwrap();
        assert_eq!(drawn.style_key.as_deref(), Some("gaya"));
    }

    #[test]
    fn cancel_stops_and_a_failed_fallback_names_both_reasons() {
        let calls = RefCell::new(0);
        let cancelled = || Err("Dibatalkan".to_string());
        let mut pics = pictures(&calls, &cancelled);
        let err = draw_one(
            &actor_named("Raka"),
            &mut |_, _| {},
            Some(&mut pics),
            false,
            &mut |_, _| panic!("no Claude after a cancel"),
        )
        .unwrap_err();
        assert_eq!(err, "Dibatalkan");

        let quota = || Err("Kuota habis".to_string());
        let mut pics = pictures(&calls, &quota);
        let err = draw_one(
            &actor_named("Raka"),
            &mut |_, _| {},
            Some(&mut pics),
            false,
            &mut |_, _| Err("renderer rusak".into()),
        )
        .unwrap_err();
        assert!(
            err.contains("renderer rusak") && err.contains("Kuota habis"),
            "{err}"
        );
    }

    #[test]
    fn a_fallback_is_recorded_under_the_plain_key_so_the_next_run_tries_pictures_again() {
        let (_d, store, ws, id) = setup("remotion");
        let raka = existing(&store, &ws, "Raka", "v1");
        existing(&store, &ws, "Ilsa", "v2");
        let mut draw = drawing_ok(&store, &ws);
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "gaya\0gemini:m",
            |_| unreachable!(),
            &mut |a, p| {
                draw(a, p)?;
                Ok(Drawn {
                    style_key: Some("gaya".into()),
                    note: Some(format!("cadangan {}", a.name)),
                })
            },
        )
        .unwrap();
        assert!(actors::art_is_current(&store, &ws, &raka, "gaya"));
        assert!(!actors::art_is_current(
            &store,
            &ws,
            &raka,
            "gaya\0gemini:m"
        ));
        let cast = load(&store.project_dir(&ws, &id).unwrap());
        assert_eq!(
            cast.notes,
            vec!["cadangan Raka".to_string(), "cadangan Ilsa".to_string()]
        );
    }

    #[test]
    fn a_missing_profile_fails_the_step_and_saves_nothing() {
        let (_d, store, ws, id) = setup("remotion");
        let err = run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "g",
            |_| Ok(profiles(&["Raka"])),
            &mut |_, _| Ok(Drawn::default()),
        )
        .unwrap_err();
        assert!(err.contains("Ilsa"), "got {err}");
        assert!(!store.project_dir(&ws, &id).unwrap().join(FILE).exists());
    }

    #[test]
    fn the_users_pick_survives_another_run_and_makes_later_steps_stale() {
        let (_d, store, ws, id) = setup("remotion");
        existing(&store, &ws, "Raka", "v1");
        existing(&store, &ws, "Ilsa", "v2");
        let other = existing(&store, &ws, "Tetua Marwa", "v3");
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "g",
            |_| unreachable!(),
            &mut drawing_ok(&store, &ws),
        )
        .unwrap();
        let mut p = store.load_project(&ws, &id).unwrap();
        crate::pipeline::succeed(&mut p.steps, Step::Narration);
        crate::pipeline::succeed(&mut p.steps, Step::Cast);
        crate::pipeline::succeed(&mut p.steps, Step::Audio);
        store.save_project(&ws, &p).unwrap();

        set_role(&store, &ws, &id, "ilsa", &other.id).unwrap();
        let p = store.load_project(&ws, &id).unwrap();
        assert_eq!(p.steps.cast.status, StepStatus::Done);
        assert_eq!(p.steps.audio.status, StepStatus::Stale);

        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "g",
            |_| unreachable!(),
            &mut drawing_ok(&store, &ws),
        )
        .unwrap();
        let c = castings(&store, &ws, &id).unwrap();
        assert_eq!(actor_for(&c, "Ilsa").unwrap().name, "Tetua Marwa");
        assert!(set_role(&store, &ws, &id, "Budi", &other.id).is_err());
        assert!(set_role(&store, &ws, &id, "Ilsa", "tidak-ada").is_err());
    }

    #[test]
    fn a_new_voice_or_a_thrown_away_drawing_asks_for_new_runs() {
        let (_d, store, ws, id) = setup("remotion");
        let raka = existing(&store, &ws, "Raka", "v1");
        existing(&store, &ws, "Ilsa", "v2");
        let stranger = existing(&store, &ws, "Tetua Marwa", "v3");
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "g",
            |_| unreachable!(),
            &mut drawing_ok(&store, &ws),
        )
        .unwrap();
        let done = |store: &Store| {
            let mut p = store.load_project(&ws, &id).unwrap();
            for step in [Step::Narration, Step::Cast, Step::Audio] {
                crate::pipeline::succeed(&mut p.steps, step);
            }
            store.save_project(&ws, &p).unwrap();
        };
        done(&store);
        actor_changed(&store, &ws, &id, &stranger.id).unwrap();
        assert_eq!(
            store.load_project(&ws, &id).unwrap().steps.audio.status,
            StepStatus::Done
        );
        actor_changed(&store, &ws, &id, &raka.id).unwrap();
        assert_eq!(
            store.load_project(&ws, &id).unwrap().steps.audio.status,
            StepStatus::Stale
        );

        done(&store);
        needs_drawing(&store, &ws, &id).unwrap();
        let p = store.load_project(&ws, &id).unwrap();
        assert_eq!(p.steps.cast.status, StepStatus::Stale);
        assert!(!crate::pipeline::can_run(&p.steps, Step::Audio));
    }

    #[test]
    fn a_plain_narration_has_no_actors() {
        let (_d, store, ws, id) = setup("remotion");
        let path = store.project_dir(&ws, &id).unwrap().join(narration::FILE);
        let plain = Scene {
            title: "A".into(),
            narration: "Halo.".into(),
            visual: "v".into(),
            lines: Vec::new(),
        };
        Store::write_json(
            &path,
            &NarrationFile {
                scenes: vec![plain],
            },
        )
        .unwrap();
        run_with(
            &store,
            &ws,
            &id,
            &ctx(),
            "g",
            |_| unreachable!(),
            &mut |_, _| unreachable!(),
        )
        .unwrap();
        assert!(castings(&store, &ws, &id).unwrap().is_empty());
    }

    #[test]
    fn castings_fail_when_a_speaker_has_no_actor() {
        let (_d, store, ws, id) = setup("remotion");
        let err = castings(&store, &ws, &id).unwrap_err();
        assert!(err.contains("Raka"), "got {err}");
    }

    #[test]
    fn parse_profiles_matches_names_in_any_case() {
        let v = json!({"actors": [{"name": "ilsa ", "appearance": " jubah biru ", "personality": "tegas"}]});
        let p = parse_profiles(&v, &["Ilsa".to_string()]).unwrap();
        assert_eq!(p[0], ("jubah biru".to_string(), "tegas".to_string()));
        assert!(parse_profiles(&json!({}), &["Ilsa".to_string()]).is_err());
    }
}
