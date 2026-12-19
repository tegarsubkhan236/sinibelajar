//! Tauri commands: thin wrappers over the store and the step runners.

use crate::caption::{self, CaptionFile};
use crate::jobs::{JobCtx, Jobs};
use crate::model::{Actor, AudioTrack, NarrationStyle, Project, Scene, Step, Workspace};
use crate::narration::{self, NarrationFile};
use crate::process::{self, ToolStatus};
use crate::settings::{self, Settings};
use crate::store::Store;
use crate::upload::{self, UploadOptions, Uploaded};
use crate::youtube::{self, Channel, Client, Endpoints};
use crate::{combine, fish, pipeline, scenes, secrets, tts};
use crate::{learn, stats};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

pub struct AppState {
    pub store: Store,
    pub jobs: Jobs,
    pub settings_path: PathBuf,
    pub renderer_dir: PathBuf,
}

#[derive(Debug, Serialize)]
pub struct ProjectView {
    pub project: Project,
    pub scenes: Vec<Scene>,
    pub audio: Vec<AudioTrack>,
    pub dir: String,
    /// Modified time of `video.mp4` in ms; changes whenever the video is replaced.
    pub video_version: Option<u64>,
    /// Same, for `final.mp4`.
    pub final_version: Option<u64>,
    pub thumbnail_version: Option<u64>,
    /// Uploading again would update the video on YouTube instead of adding a new one.
    pub upload_updates: bool,
    /// The scenes are so old that the next video step rewrites them all.
    pub scenes_rewrite_all: bool,
    pub caption: Option<CaptionFile>,
    /// The user's choices for the next upload (private unless they chose otherwise).
    pub upload_options: UploadOptions,
    /// The last video uploaded to YouTube, if any.
    pub youtube_video: Option<Uploaded>,
    /// Which actor plays each speaker of a conversation, and notes from the actor step.
    pub cast: crate::cast::CastFile,
    /// Where the thumbnail comes from and its text.
    pub thumbnail: ThumbnailView,
    /// The kids song (lyrics, style and the uploaded file); `None` for a narration.
    pub song: Option<crate::song::SongView>,
}

/// The thumbnail of a project, as the app shows it.
#[derive(Debug, Serialize)]
pub struct ThumbnailView {
    /// Where the current picture came from; `None` when there is none yet.
    pub sumber: Option<crate::thumbnail::Source>,
    /// The big text of the 3D thumbnail (empty before the first design).
    pub teks: String,
    pub sorot: Option<String>,
    /// The user wrote the text themselves.
    pub teks_pengguna: bool,
    /// Why the 3D thumbnail could not be made (the template is used meanwhile).
    pub catatan: Option<String>,
    /// There is a 3D scene for the thumbnail.
    pub ada_adegan: bool,
    /// The user's own picture is set.
    pub sendiri: bool,
    /// Size of the picture in pixels.
    pub lebar: u32,
    pub tinggi: u32,
}

fn thumbnail_view(dir: &std::path::Path, aspect: crate::model::Aspect) -> ThumbnailView {
    let design = crate::thumbnail::load_design(dir);
    let (lebar, tinggi) = crate::thumbnail::pixels(aspect);
    ThumbnailView {
        sumber: crate::thumbnail::source(dir),
        teks: design.teks,
        sorot: design.sorot,
        teks_pengguna: design.teks_pengguna,
        catatan: design.catatan,
        ada_adegan: dir.join(crate::thumbnail::SCENE_FILE).is_file(),
        sendiri: dir.join(crate::thumbnail::OWN_FILE).is_file(),
        lebar,
        tinggi,
    }
}

/// An actor with its illustration, as the app shows it.
#[derive(Debug, Serialize)]
pub struct ActorView {
    pub actor: Actor,
    /// The still of the illustration (absolute path), when there is one.
    pub still: Option<String>,
    /// Modified time of the still in ms, so the picture refreshes after a new drawing.
    pub still_version: Option<u64>,
    /// The pictures are the user's own uploads: the actor step does not draw over them.
    pub uploaded: bool,
    /// One slot per picture the user can make elsewhere and upload, with its prompt.
    pub pictures: Vec<PictureSlot>,
    /// What an image website should keep out of every picture.
    pub negative_prompt: String,
    /// What is still missing from the uploads, in the user's words.
    pub picture_notes: Vec<String>,
}

/// One picture of an actor: the prompt to make it elsewhere and the file once uploaded.
#[derive(Debug, Serialize)]
pub struct PictureSlot {
    /// `sheet`, an expression, or `<expression>-bicara` (`anime::slots`).
    pub slot: String,
    pub label: String,
    pub prompt: String,
    /// The video works without it.
    pub optional: bool,
    /// The uploaded picture (absolute path), when there is one.
    pub path: Option<String>,
    pub version: Option<u64>,
}

/// Uploaded pictures can be large phone photos; anything past this is not a picture.
const MAX_PICTURE_BYTES: usize = 20 * 1024 * 1024;

fn picture_label(slot: &str) -> String {
    let name = |e: &str| match e {
        "biasa" => "Biasa",
        "senang" => "Senang",
        "kaget" => "Kaget",
        "serius" => "Serius",
        "sedih" => "Sedih",
        _ => "",
    };
    match slot {
        "sheet" => "Lembar karakter (acuan)".to_string(),
        s => match s.strip_suffix("-bicara") {
            Some(e) => format!("{}, mulut terbuka", name(e)),
            None => format!("{}, mulut tertutup", name(s)),
        },
    }
}

fn picture_slots(actor: &Actor, images: &std::path::Path) -> Vec<PictureSlot> {
    crate::anime::slots()
        .into_iter()
        .map(|slot| {
            let file = crate::anime::slot_file(images, &slot);
            let version = file.as_deref().and_then(file_version);
            PictureSlot {
                label: picture_label(&slot),
                prompt: crate::anime::web_prompt(actor, &slot).unwrap_or_default(),
                optional: slot == "sheet" || slot.ends_with("-bicara"),
                path: file
                    .filter(|_| version.is_some())
                    .map(|f| f.to_string_lossy().to_string()),
                version,
                slot,
            }
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct SettingsView {
    pub tts_model: String,
    pub claude_model: String,
    pub learn_from_channel: bool,
    pub claude_reads_skills: bool,
    pub has_fish_key: bool,
}

#[derive(Clone, Serialize)]
struct Progress {
    workspace: String,
    project: String,
    step: Step,
    value: f32,
    message: String,
}

#[derive(Clone, Serialize)]
struct Finished {
    workspace: String,
    project: String,
    step: Step,
    error: Option<String>,
}

/// Modified time in milliseconds, or `None` when the file does not exist.
fn file_version(path: &std::path::Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(since.as_millis() as u64)
}

pub fn project_view(store: &Store, ws: &str, id: &str) -> Result<ProjectView, String> {
    let project = store.load_project(ws, id)?;
    let dir = store.project_dir(ws, id)?;
    let scenes = Store::read_json::<NarrationFile>(&dir.join(narration::FILE))
        .map(|n| n.scenes)
        .unwrap_or_default();
    let audio = Store::read_json::<Vec<AudioTrack>>(&dir.join(tts::AUDIO_FILE)).unwrap_or_default();
    Ok(ProjectView {
        project,
        scenes,
        audio,
        dir: dir.to_string_lossy().to_string(),
        video_version: file_version(&dir.join("video.mp4")),
        final_version: file_version(&dir.join(combine::FINAL_FILE)),
        thumbnail_version: file_version(&crate::thumbnail::path(&dir)),
        upload_updates: upload::update_target(&dir).is_some(),
        scenes_rewrite_all: scenes::rewrites_all_scenes(&dir),
        caption: Store::read_json::<CaptionFile>(&dir.join(caption::FILE)).ok(),
        upload_options: upload::load_options_or_default(&dir),
        youtube_video: upload::load_result(&dir),
        cast: crate::cast::load(&dir),
        thumbnail: thumbnail_view(
            &dir,
            store
                .load_workspace(ws)
                .map(|w| w.aspect)
                .unwrap_or(crate::model::Aspect::Landscape),
        ),
        song: crate::song::view(&dir),
    })
}

/// Checks the step may run and, for narration, saves the prompt the user typed.
pub fn begin_step(
    store: &Store,
    ws: &str,
    id: &str,
    step: Step,
    prompt: Option<String>,
) -> Result<(), String> {
    let mut project = store.load_project(ws, id)?;
    if !pipeline::can_run(&project.steps, step) {
        return Err("Selesaikan langkah sebelumnya dulu".to_string());
    }
    if let (Step::Narration, Some(text)) = (step, prompt) {
        project.prompt = text;
        store.save_project(ws, &project)?;
    }
    Ok(())
}

/// Records the outcome on a freshly loaded project, so edits made meanwhile are kept.
pub fn finish_step(
    store: &Store,
    ws: &str,
    id: &str,
    step: Step,
    result: Result<(), String>,
) -> Result<Project, String> {
    let mut project = store.load_project(ws, id)?;
    match result {
        Ok(()) => {
            pipeline::succeed(&mut project.steps, step);
            // The audience the text was written for (the switch is locked while a job runs).
            match step {
                Step::Narration => project.narration_for_kids = Some(project.for_kids),
                Step::Caption => project.caption_for_kids = Some(project.for_kids),
                _ => {}
            }
        }
        Err(message) => pipeline::fail(&mut project.steps, step, message),
    }
    store.save_project(ws, &project)?;
    Ok(project)
}

/// Steps wired to a runner so far; the others are added by later tasks.
fn is_implemented(step: Step) -> bool {
    matches!(
        step,
        Step::Narration
            | Step::Cast
            | Step::Audio
            | Step::Video
            | Step::Combine
            | Step::Caption
            | Step::Upload
    )
}

fn actor_views(store: &Store, ws: &str) -> Result<Vec<ActorView>, String> {
    crate::actors::load(store, ws)?
        .into_iter()
        .map(|actor| {
            let files = crate::actors::art_files(store, ws, &actor.id)?;
            let version = file_version(&files.still);
            let uploaded = crate::actors::is_uploaded(store, ws, &actor.id);
            Ok(ActorView {
                still: version.map(|_| files.still.to_string_lossy().to_string()),
                still_version: version,
                uploaded,
                pictures: picture_slots(&actor, &files.images),
                negative_prompt: crate::anime::WEB_NEGATIVE.to_string(),
                picture_notes: if uploaded {
                    crate::actors::upload_notes(store, ws, &actor)
                } else {
                    Vec::new()
                },
                actor,
            })
        })
        .collect()
}

/// The workspace's actors with their illustrations.
#[tauri::command]
pub fn list_actors(
    state: State<'_, AppState>,
    workspace: String,
) -> Result<Vec<ActorView>, String> {
    actor_views(&state.store, &workspace)
}

/// Adds (empty id) or updates an actor; returns the whole list. Saved from a project's actor
/// step, a changed voice or look makes that project's later steps need a new run.
#[tauri::command]
pub fn save_actor(
    state: State<'_, AppState>,
    workspace: String,
    actor: Actor,
    project: Option<String>,
) -> Result<Vec<ActorView>, String> {
    let before = crate::actors::load(&state.store, &workspace)?
        .into_iter()
        .find(|a| a.id == actor.id);
    let saved = crate::actors::upsert(&state.store, &workspace, actor)?;
    if let (Some(project), Some(before)) = (project, before)
        && (before.voice_id != saved.voice_id || before.appearance != saved.appearance)
    {
        crate::cast::actor_changed(&state.store, &workspace, &project, &saved.id)?;
    }
    actor_views(&state.store, &workspace)
}

#[tauri::command]
pub fn delete_actor(
    state: State<'_, AppState>,
    workspace: String,
    id: String,
) -> Result<Vec<ActorView>, String> {
    crate::actors::delete(&state.store, &workspace, &id)?;
    actor_views(&state.store, &workspace)
}

/// Throws the illustration away; the next actor step draws it again. From a project, its
/// actor step is marked to run again.
#[tauri::command]
pub fn redraw_actor(
    state: State<'_, AppState>,
    workspace: String,
    id: String,
    project: Option<String>,
) -> Result<Vec<ActorView>, String> {
    crate::actors::forget_art(&state.store, &workspace, &id)?;
    if let Some(project) = project {
        crate::cast::needs_drawing(&state.store, &workspace, &project)?;
    }
    actor_views(&state.store, &workspace)
}

/// Saves a picture the user made on another website into one slot of an actor. `data` is
/// the file as base64 (a `data:` URL works too). Projects that use the actor need their
/// later steps run again, so the video shows the new picture.
#[tauri::command]
pub fn upload_actor_picture(
    state: State<'_, AppState>,
    workspace: String,
    id: String,
    slot: String,
    data: String,
) -> Result<Vec<ActorView>, String> {
    use base64::Engine;
    let encoded = match data.split_once(',') {
        Some((head, rest)) if head.starts_with("data:") => rest,
        _ => data.as_str(),
    };
    let raw = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| "File gambar tidak terbaca".to_string())?;
    if raw.len() > MAX_PICTURE_BYTES {
        return Err(
            "Gambar terlalu besar (lebih dari 20 MB). Perkecil dulu lalu unggah lagi.".into(),
        );
    }
    crate::actors::save_upload_with(
        &state.store,
        &workspace,
        &id,
        &slot,
        &raw,
        &mut crate::anime::convert_picture,
    )?;
    for project in state.store.list_projects(&workspace)? {
        crate::cast::actor_changed(&state.store, &workspace, &project.id, &id)?;
    }
    actor_views(&state.store, &workspace)
}

/// The user picks which actor plays a speaker of this project.
#[tauri::command]
pub fn set_cast_role(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    speaker: String,
    actor: String,
) -> Result<ProjectView, String> {
    crate::cast::set_role(&state.store, &workspace, &project, &speaker, &actor)?;
    project_view(&state.store, &workspace, &project)
}

/// The user picks how the next narration of this project is told. Nothing becomes stale:
/// the choice counts the next time the narration is written.
#[tauri::command]
pub fn set_narration_style(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    style: NarrationStyle,
) -> Result<ProjectView, String> {
    save_narration_style(&state.store, &workspace, &project, style)?;
    project_view(&state.store, &workspace, &project)
}

pub fn save_narration_style(
    store: &Store,
    ws: &str,
    id: &str,
    style: NarrationStyle,
) -> Result<(), String> {
    let mut project = store.load_project(ws, id)?;
    project.narration_style = style;
    store.save_project(ws, &project)
}

/// Voices from the public Fish Audio library, for the workspace voice picker.
#[tauri::command]
pub async fn list_voices(
    query: String,
    language: String,
    page: u32,
) -> Result<fish::VoicePage, String> {
    tauri::async_runtime::spawn_blocking(move || fish::list_voices(&query, &language, page))
        .await
        .map_err(|e| e.to_string())?
}

/// Marks the project as made for kids or not. Nothing is thrown away: the next narration,
/// caption and video use the new audience, and the upload declares it.
pub fn set_audience(store: &Store, ws: &str, id: &str, for_kids: bool) -> Result<Project, String> {
    let mut project = store.load_project(ws, id)?;
    project.for_kids = for_kids;
    // A kids project is a song and a regular one a narration: text written for the other
    // audience has to be written again before the voice or the song can be made.
    if project.narration_for_kids.is_some_and(|k| k != for_kids)
        || (project.narration_for_kids.is_none()
            && project.steps.narration.status == crate::model::StepStatus::Done
            && for_kids)
    {
        pipeline::make_stale(&mut project.steps, Step::Narration);
    }
    store.save_project(ws, &project)?;
    Ok(project)
}

/// "Untuk anak (YouTube Kids)" on the project page and in the Upload panel.
#[tauri::command]
pub fn set_project_audience(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    for_kids: bool,
) -> Result<ProjectView, String> {
    if state.jobs.busy() {
        return Err(
            "Tunggu proses yang berjalan selesai, lalu ubah pilihan untuk anak.".to_string(),
        );
    }
    set_audience(&state.store, &workspace, &project, for_kids)?;
    project_view(&state.store, &workspace, &project)
}

/// Saves the song the user made on AI Song Maker from the lyrics. `data` is the file as base64
/// (a `data:` URL works too).
#[tauri::command]
pub fn upload_song(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    data: String,
) -> Result<ProjectView, String> {
    use base64::Engine;
    if state.jobs.busy() {
        return Err("Tunggu proses yang berjalan selesai, lalu unggah lagunya.".to_string());
    }
    let encoded = match data.split_once(',') {
        Some((head, rest)) if head.starts_with("data:") => rest,
        _ => data.as_str(),
    };
    let raw = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| "File lagu tidak terbaca".to_string())?;
    crate::song::save_upload_with(
        &state.store,
        &workspace,
        &project,
        &raw,
        combine::probe_duration,
    )?;
    project_view(&state.store, &workspace, &project)
}

/// The seconds at which each part of the song starts, and when the singing ends.
#[tauri::command]
pub fn save_song_timing(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    starts: Vec<f64>,
    end: f64,
) -> Result<ProjectView, String> {
    if state.jobs.busy() {
        return Err("Tunggu proses yang berjalan selesai, lalu simpan waktunya.".to_string());
    }
    crate::song::save_timing(&state.store, &workspace, &project, &starts, end)?;
    project_view(&state.store, &workspace, &project)
}

/// Saves the choices for the next upload.
#[tauri::command]
pub fn save_upload_options(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    options: UploadOptions,
) -> Result<UploadOptions, String> {
    upload::save_options(&state.store, &workspace, &project, options)
}

/// Saves the user's edits to the caption options.
#[tauri::command]
pub fn save_caption(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    caption: CaptionFile,
) -> Result<CaptionFile, String> {
    caption::save(&state.store, &workspace, &project, caption)
}

#[tauri::command]
pub fn list_workspaces(state: State<'_, AppState>) -> Result<Vec<Workspace>, String> {
    state.store.list_workspaces()
}

#[tauri::command]
pub fn save_workspace(
    state: State<'_, AppState>,
    workspace: Workspace,
) -> Result<Workspace, String> {
    state.store.save_workspace(workspace)
}

#[tauri::command]
pub fn delete_workspace(state: State<'_, AppState>, id: String) -> Result<(), String> {
    while_idle(&state, || state.store.delete_workspace(&id))
}

/// Deletes only while no step runs, so a running step never writes into a folder that is
/// being removed. Holds the job slot meanwhile.
fn while_idle(state: &AppState, work: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    state
        .jobs
        .start()
        .map_err(|_| "Tunggu proses yang sedang berjalan selesai, lalu hapus lagi.".to_string())?;
    let result = work();
    state.jobs.finish();
    result
}

#[tauri::command]
pub fn list_projects(
    state: State<'_, AppState>,
    workspace: String,
) -> Result<Vec<Project>, String> {
    state.store.list_projects(&workspace)
}

#[tauri::command]
pub fn create_project(
    state: State<'_, AppState>,
    workspace: String,
    name: String,
) -> Result<Project, String> {
    state.store.create_project(&workspace, &name)
}

#[tauri::command]
pub fn delete_project(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
) -> Result<(), String> {
    while_idle(&state, || state.store.delete_project(&workspace, &project))
}

/// Title written on the thumbnail: the chosen caption title, else the project name.
fn thumbnail_title(store: &Store, ws: &str, id: &str) -> String {
    let from_caption = store
        .project_dir(ws, id)
        .ok()
        .and_then(|d| Store::read_json::<CaptionFile>(&d.join(caption::FILE)).ok())
        .and_then(|c| c.options.get(c.chosen).map(|o| o.title.clone()))
        .filter(|t| !t.trim().is_empty());
    from_caption
        .or_else(|| store.load_project(ws, id).ok().map(|p| p.name))
        .unwrap_or_default()
}

fn aspect_of(store: &Store, ws: &str) -> crate::model::Aspect {
    store
        .load_workspace(ws)
        .map(|w| w.aspect)
        .unwrap_or(crate::model::Aspect::Landscape)
}

/// Best effort: redraws the thumbnail when what it is drawn from changed.
fn refresh_thumbnail(state: &AppState, ws: &str, id: &str) -> Result<bool, String> {
    let dir = state.store.project_dir(ws, id)?;
    let title = thumbnail_title(&state.store, ws, id);
    crate::thumbnail::ensure(
        &dir,
        &title,
        aspect_of(&state.store, ws),
        &state.renderer_dir,
    )
}

/// Asks Claude for the 3D thumbnail scene and its text (see `thumbnail.rs`). Without `force`
/// nothing is asked when the design is still for this narration. A failure is kept as the
/// design's note; the caller only reports it.
fn design_thumbnail(
    state: &AppState,
    ws: &str,
    id: &str,
    model: Option<&str>,
    cancel: &std::sync::atomic::AtomicBool,
    force: bool,
) -> Result<bool, String> {
    let dir = state.store.project_dir(ws, id)?;
    let workspace = state.store.load_workspace(ws)?;
    let project = state.store.load_project(ws, id)?;
    let file: NarrationFile = Store::read_json(&dir.join(narration::FILE))
        .map_err(|_| "Narasi belum dibuat. Buat narasi dulu.".to_string())?;
    let title = thumbnail_title(&state.store, ws, id);
    let root = crate::styles::repo_root(&state.renderer_dir);
    // One short call: the guide and the example are pasted, Claude gets no tools.
    let mut style = scenes::style_block(&workspace, scenes::StyleMode::Paste, &root)?;
    if project.for_kids {
        style.push_str(crate::kids::VISUAL);
        style.push_str(crate::kids::THUMBNAIL_TEXT);
    }
    let style_key = format!(
        "{}{}",
        scenes::style_key(&root),
        crate::kids::key(project.for_kids)
    );
    let facts = crate::thumbnail::Facts {
        name: &project.name,
        title: &title,
        scenes: &file.scenes,
        aspect: workspace.aspect,
        style: &style,
        style_key: &style_key,
    };
    let renderer_dir = state.renderer_dir.clone();
    let result = crate::thumbnail::design_with(
        &dir,
        &facts,
        force,
        &mut |input| {
            crate::claude::ask(
                crate::thumbnail::SYSTEM,
                input,
                crate::thumbnail::SCHEMA,
                model,
                cancel,
            )
        },
        &mut |scene, teks, sorot, out| {
            let job = crate::thumbnail::scene_job(scene, teks, sorot, workspace.aspect, out);
            crate::thumbnail::draw_job(&dir, &renderer_dir, &job, cancel)
        },
    );
    if let Err(e) = &result
        && crate::thumbnail::load_design(&dir).catatan.as_deref() != Some(e.as_str())
    {
        let _ = crate::thumbnail::note_failure(&dir, e);
    }
    result
}

/// Runs `work` on a worker thread while holding the single job slot (so no step writes the
/// same files meanwhile), then returns the project as the app shows it.
async fn with_job_slot(
    app: AppHandle,
    workspace: String,
    project: String,
    work: impl FnOnce(&AppState, &std::sync::atomic::AtomicBool) -> Result<(), String> + Send + 'static,
) -> Result<ProjectView, String> {
    let cancel = app.state::<AppState>().jobs.start()?;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let outcome = work(&state, &cancel);
        state.jobs.finish();
        outcome?;
        project_view(&state.store, &workspace, &project)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r)
}

/// The user's own text (and yellow word) for the 3D thumbnail; redrawn at once, no Claude.
#[tauri::command]
pub async fn set_thumbnail_text(
    app: AppHandle,
    workspace: String,
    project: String,
    teks: String,
    sorot: Option<String>,
) -> Result<ProjectView, String> {
    let (ws, id) = (workspace.clone(), project.clone());
    with_job_slot(app, workspace, project, move |state, _| {
        let dir = state.store.project_dir(&ws, &id)?;
        crate::thumbnail::set_text(&dir, &teks, sorot.as_deref())?;
        refresh_thumbnail(state, &ws, &id).map(|_| ())
    })
    .await
}

/// Asks Claude for a new 3D thumbnail scene (and text, unless the user wrote their own).
#[tauri::command]
pub async fn redesign_thumbnail(
    app: AppHandle,
    workspace: String,
    project: String,
) -> Result<ProjectView, String> {
    let (ws, id) = (workspace.clone(), project.clone());
    with_job_slot(app, workspace, project, move |state, cancel| {
        let settings = settings::load(&state.settings_path);
        let model = Some(settings.claude_model.as_str()).filter(|m| !m.is_empty());
        design_thumbnail(state, &ws, &id, model, cancel, true)?;
        refresh_thumbnail(state, &ws, &id).map(|_| ())
    })
    .await
}

/// Sets the user's own picture as the thumbnail. `data` is the file as base64 (a `data:` URL
/// works too). It wins over the app's thumbnail until it is removed.
#[tauri::command]
pub async fn upload_thumbnail(
    app: AppHandle,
    workspace: String,
    project: String,
    data: String,
) -> Result<ProjectView, String> {
    use base64::Engine;
    let encoded = match data.split_once(',') {
        Some((head, rest)) if head.starts_with("data:") => rest,
        _ => data.as_str(),
    };
    let raw = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| "File gambar tidak terbaca".to_string())?;
    let (ws, id) = (workspace.clone(), project.clone());
    with_job_slot(app, workspace, project, move |state, _| {
        let dir = state.store.project_dir(&ws, &id)?;
        crate::thumbnail::save_own(&dir, &raw, aspect_of(&state.store, &ws))
    })
    .await
}

/// Removes the user's own picture and draws the app's thumbnail again.
#[tauri::command]
pub async fn remove_own_thumbnail(
    app: AppHandle,
    workspace: String,
    project: String,
) -> Result<ProjectView, String> {
    let (ws, id) = (workspace.clone(), project.clone());
    with_job_slot(app, workspace, project, move |state, _| {
        let dir = state.store.project_dir(&ws, &id)?;
        crate::thumbnail::remove_own(&dir)?;
        // Best effort, like after a step: the picture follows when it can be drawn.
        let _ = refresh_thumbnail(state, &ws, &id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn get_project(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
) -> Result<ProjectView, String> {
    // Videos made before thumbnails existed get theirs the first time they are opened.
    if let Ok(dir) = state.store.project_dir(&workspace, &project)
        && !crate::thumbnail::path(&dir).is_file()
    {
        let _ = crate::thumbnail::make(&dir);
    }
    project_view(&state.store, &workspace, &project)
}

/// Starts a step in the background. Progress and the outcome arrive as the
/// `job-progress` and `job-finished` events.
#[tauri::command]
pub fn run_step(
    app: AppHandle,
    state: State<'_, AppState>,
    workspace: String,
    project: String,
    step: Step,
    prompt: Option<String>,
) -> Result<(), String> {
    if !is_implemented(step) {
        return Err("Langkah ini belum tersedia di versi ini".to_string());
    }
    let cancel = state.jobs.start()?;
    if let Err(e) = begin_step(&state.store, &workspace, &project, step, prompt) {
        state.jobs.finish();
        return Err(e);
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        let progress_handle = handle.clone();
        let (ws, pr) = (workspace.clone(), project.clone());
        let ctx = JobCtx {
            cancel,
            progress: Box::new(move |value, message| {
                let _ = progress_handle.emit(
                    "job-progress",
                    Progress {
                        workspace: ws.clone(),
                        project: pr.clone(),
                        step,
                        value,
                        message: message.to_string(),
                    },
                );
            }),
        };

        let settings = settings::load(&state.settings_path);
        let model = Some(settings.claude_model.as_str()).filter(|m| !m.is_empty());
        if matches!(step, Step::Upload) {
            // The title may have been edited since the last draw.
            let _ = refresh_thumbnail(&state, &workspace, &project);
        }
        let for_kids = state
            .store
            .load_project(&workspace, &project)
            .is_ok_and(|p| p.for_kids);
        let result = match step {
            // A kids project is a song: Claude writes the lyrics, the user uploads the song.
            Step::Narration if for_kids => crate::song::write(
                &state.store,
                &workspace,
                &project,
                &ctx,
                model,
                &learned_section(&state, &settings, false, for_kids),
            ),
            Step::Narration => narration::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                model,
                &learned_section(&state, &settings, false, for_kids),
            ),
            Step::Audio if for_kids => crate::song::run(&state.store, &workspace, &project, &ctx),
            Step::Cast => crate::cast::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                &state.renderer_dir,
                model,
            ),
            Step::Audio => tts::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                &settings.tts_model,
            ),
            Step::Video => scenes::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                &state.renderer_dir,
                model,
                settings.claude_reads_skills,
                &state.settings_path.with_file_name("skillpack"),
            ),
            Step::Combine => combine::run(&state.store, &workspace, &project, &ctx),
            Step::Caption => caption::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                model,
                &learned_section(&state, &settings, true, for_kids),
            ),
            Step::Upload => upload::run(&state.store, &workspace, &project, &ctx),
        };

        // After the caption Claude designs the 3D thumbnail once per narration (one short call).
        if result.is_ok() && matches!(step, Step::Caption) {
            (ctx.progress)(0.98, "Merancang thumbnail 3D…");
            let _ = design_thumbnail(&state, &workspace, &project, model, &ctx.cancel, false);
        }
        // The picture follows the video and the title. Failing to draw it never fails a step.
        if result.is_ok() && matches!(step, Step::Video | Step::Combine | Step::Caption) {
            let _ = refresh_thumbnail(&state, &workspace, &project);
        }
        let outcome = finish_step(&state.store, &workspace, &project, step, result);
        state.jobs.finish();
        let error = match outcome {
            Ok(p) => p.steps.get(step).error.clone(),
            Err(e) => Some(e),
        };
        let _ = handle.emit(
            "job-finished",
            Finished {
                workspace,
                project,
                step,
                error,
            },
        );
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>) {
    state.jobs.cancel();
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    let s = settings::load(&state.settings_path);
    SettingsView {
        tts_model: s.tts_model,
        claude_model: s.claude_model,
        learn_from_channel: s.learn_from_channel,
        claude_reads_skills: s.claude_reads_skills,
        has_fish_key: secrets::get_fish_key()
            .map(|k| k.is_some())
            .unwrap_or(false),
    }
}

/// A blank or missing `fish_key` leaves the stored key unchanged.
#[allow(clippy::too_many_arguments)] // one named invoke argument per setting
#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    tts_model: String,
    claude_model: String,
    learn_from_channel: bool,
    claude_reads_skills: bool,
    fish_key: Option<String>,
) -> Result<(), String> {
    let new = Settings {
        tts_model,
        claude_model,
        learn_from_channel,
        claude_reads_skills,
    }
    .normalized();
    settings::save(&state.settings_path, &new)?;
    if let Some(key) = fish_key.filter(|k| !k.trim().is_empty()) {
        secrets::set_fish_key(&key)?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct YoutubeStatus {
    pub has_client: bool,
    /// The Client ID is not a secret; it is shown so the user can check it.
    pub client_id: String,
    pub connected: bool,
    pub channel: Option<Channel>,
}

fn youtube_channel_path(state: &AppState) -> PathBuf {
    state.settings_path.with_file_name("youtube.json")
}

fn youtube_status(path: &std::path::Path) -> Result<YoutubeStatus, String> {
    let client = secrets::get_youtube_client()?;
    let connected = secrets::get_youtube_refresh_token()?.is_some();
    Ok(YoutubeStatus {
        has_client: client.is_some(),
        client_id: client.map(|(id, _)| id).unwrap_or_default(),
        connected,
        channel: if connected {
            youtube::load_channel(path)
        } else {
            None
        },
    })
}

#[tauri::command]
pub fn get_youtube_status(state: State<'_, AppState>) -> Result<YoutubeStatus, String> {
    youtube_status(&youtube_channel_path(&state))
}

/// A blank `client_secret` keeps the stored one. A different Client ID drops the old login,
/// because a refresh token only works with the client that made it.
#[tauri::command]
pub fn save_youtube_client(
    state: State<'_, AppState>,
    client_id: String,
    client_secret: Option<String>,
) -> Result<YoutubeStatus, String> {
    let id = client_id.trim();
    if id.is_empty() {
        return Err("Client ID tidak boleh kosong".to_string());
    }
    let old = secrets::get_youtube_client()?;
    let secret = match client_secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(s) => s.to_string(),
        None => old
            .as_ref()
            .map(|(_, s)| s.clone())
            .ok_or("Isi Client secret juga")?,
    };
    if old.as_ref().is_some_and(|(old_id, _)| old_id != id) {
        secrets::clear_youtube_refresh_token()?;
        youtube::forget_channel(&youtube_channel_path(&state));
    }
    secrets::set_youtube_client(id, &secret)?;
    youtube_status(&youtube_channel_path(&state))
}

/// Opens the Google login in the browser and waits for it. Uses the single job slot, so the
/// Cancel button (`cancel_job`) stops the wait.
#[tauri::command]
pub async fn connect_youtube(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Channel, String> {
    let cancel = state.jobs.start()?;
    let path = youtube_channel_path(&state);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let (id, secret) = secrets::get_youtube_client()?
            .ok_or("Isi Client ID dan Client secret dulu".to_string())?;
        let linked = youtube::connect(
            &Endpoints::default(),
            &Client { id, secret },
            &cancel,
            youtube::LOGIN_TIMEOUT,
            |url| {
                app.opener()
                    .open_url(url, None::<&str>)
                    .map_err(|e| format!("Gagal membuka browser: {e}"))
            },
        )?;
        secrets::set_youtube_refresh_token(&linked.refresh_token)?;
        youtube::save_channel(&path, &linked.channel)?;
        Ok(linked.channel)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    state.jobs.finish();
    result
}

/// Forgets the login here and asks Google to revoke it (best effort).
#[tauri::command]
pub async fn disconnect_youtube(state: State<'_, AppState>) -> Result<YoutubeStatus, String> {
    let path = youtube_channel_path(&state);
    let token = secrets::get_youtube_refresh_token()?;
    secrets::clear_youtube_refresh_token()?;
    youtube::forget_channel(&path);
    if let Some(token) = token {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            youtube::revoke(&Endpoints::default(), &token)
        })
        .await;
    }
    youtube_status(&path)
}

#[tauri::command]
pub fn check_tools(state: State<'_, AppState>) -> Vec<ToolStatus> {
    process::check_tools(&state.renderer_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, StepStatus, Workspace};

    fn setup() -> (tempfile::TempDir, Store, String, String) {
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
                voice_id: String::new(),
                dialogue: false,
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        (dir, store, ws.id, p.id)
    }

    #[test]
    fn the_narration_style_is_saved_and_marks_nothing_stale() {
        let (_dir, store, ws, id) = setup();
        let before = store.load_project(&ws, &id).unwrap();
        save_narration_style(&store, &ws, &id, NarrationStyle::Cerita).unwrap();
        let after = store.load_project(&ws, &id).unwrap();
        assert_eq!(after.narration_style, NarrationStyle::Cerita);
        assert_eq!(after.steps, before.steps);
    }

    #[test]
    fn begin_rejects_locked_step() {
        let (_dir, store, ws, id) = setup();
        let err = begin_step(&store, &ws, &id, Step::Audio, None).unwrap_err();
        assert!(err.contains("langkah sebelumnya"), "got {err:?}");
    }

    #[test]
    fn begin_saves_prompt_only_for_narration() {
        let (_dir, store, ws, id) = setup();
        begin_step(
            &store,
            &ws,
            &id,
            Step::Narration,
            Some("Jelaskan sel".to_string()),
        )
        .unwrap();
        assert_eq!(store.load_project(&ws, &id).unwrap().prompt, "Jelaskan sel");

        let mut p = store.load_project(&ws, &id).unwrap();
        p.steps.narration.status = StepStatus::Done;
        p.steps.cast.status = StepStatus::Done;
        store.save_project(&ws, &p).unwrap();
        begin_step(&store, &ws, &id, Step::Audio, Some("diabaikan".to_string())).unwrap();
        assert_eq!(store.load_project(&ws, &id).unwrap().prompt, "Jelaskan sel");
    }

    #[test]
    fn finish_success_marks_done_and_later_steps_stale() {
        let (_dir, store, ws, id) = setup();
        let mut p = store.load_project(&ws, &id).unwrap();
        p.steps.audio.status = StepStatus::Done;
        store.save_project(&ws, &p).unwrap();

        let p = finish_step(&store, &ws, &id, Step::Narration, Ok(())).unwrap();
        assert_eq!(p.steps.narration.status, StepStatus::Done);
        assert_eq!(p.steps.audio.status, StepStatus::Stale);
        assert_eq!(store.load_project(&ws, &id).unwrap(), p);
    }

    #[test]
    fn the_audience_is_remembered_for_the_narration_and_caption_written_with_it() {
        let (_dir, store, ws, id) = setup();
        let p = store.load_project(&ws, &id).unwrap();
        assert!(!p.for_kids);
        assert_eq!(p.narration_for_kids, None);

        set_audience(&store, &ws, &id, true).unwrap();
        let p = finish_step(&store, &ws, &id, Step::Narration, Ok(())).unwrap();
        assert_eq!(p.narration_for_kids, Some(true));
        assert_eq!(p.caption_for_kids, None);

        let p = set_audience(&store, &ws, &id, false).unwrap();
        assert!(!p.for_kids);
        assert_eq!(
            p.narration_for_kids,
            Some(true),
            "switching keeps the narration"
        );
        assert_eq!(
            p.steps.narration.status,
            StepStatus::Stale,
            "a song is no narration: it has to be written again"
        );
        let p = finish_step(&store, &ws, &id, Step::Caption, Err("x".into())).unwrap();
        assert_eq!(p.caption_for_kids, None, "a failed caption records nothing");
    }

    #[test]
    fn switching_to_kids_makes_an_older_narration_stale_but_a_new_project_is_untouched() {
        let (_dir, store, ws, id) = setup();
        let p = set_audience(&store, &ws, &id, true).unwrap();
        assert_eq!(p.steps.narration.status, StepStatus::Empty);
        set_audience(&store, &ws, &id, false).unwrap();
        // A narration from before the audience was recorded is a regular one.
        finish_step(&store, &ws, &id, Step::Narration, Ok(())).unwrap();
        let mut p = store.load_project(&ws, &id).unwrap();
        p.narration_for_kids = None;
        store.save_project(&ws, &p).unwrap();
        let p = set_audience(&store, &ws, &id, true).unwrap();
        assert_eq!(p.steps.narration.status, StepStatus::Stale);
    }

    #[test]
    fn finish_failure_keeps_status_and_records_error() {
        let (_dir, store, ws, id) = setup();
        finish_step(&store, &ws, &id, Step::Narration, Ok(())).unwrap();
        let p = finish_step(&store, &ws, &id, Step::Narration, Err("gagal".to_string())).unwrap();
        assert_eq!(p.steps.narration.status, StepStatus::Done);
        assert_eq!(p.steps.narration.error.as_deref(), Some("gagal"));
        assert_eq!(
            store
                .load_project(&ws, &id)
                .unwrap()
                .steps
                .narration
                .error
                .as_deref(),
            Some("gagal")
        );
    }

    #[test]
    fn project_view_reads_narration_and_audio_when_present() {
        let (_dir, store, ws, id) = setup();
        let view = project_view(&store, &ws, &id).unwrap();
        assert!(view.scenes.is_empty() && view.audio.is_empty());

        let dir = store.project_dir(&ws, &id).unwrap();
        let scenes = serde_json::json!({"scenes": [{"title":"A","narration":"n","visual":"v"}]});
        std::fs::write(dir.join("narration.json"), scenes.to_string()).unwrap();
        let audio = serde_json::json!([{"file":"scene-01-ab.mp3","duration_secs":2.5}]);
        std::fs::write(dir.join("audio.json"), audio.to_string()).unwrap();

        let view = project_view(&store, &ws, &id).unwrap();
        assert_eq!(view.scenes.len(), 1);
        assert_eq!(view.audio[0].duration_secs, 2.5);
        assert!(view.dir.ends_with(&id));
        assert_eq!(view.video_version, None);

        std::fs::write(dir.join("video.mp4"), b"x").unwrap();
        let view = project_view(&store, &ws, &id).unwrap();
        assert!(view.video_version.is_some_and(|v| v > 0));
    }
}

fn stats_cache_path(state: &AppState) -> PathBuf {
    state.settings_path.with_file_name("youtube-stats.json")
}

/// Uploaded videos with the numbers from the last refresh. No network.
#[tauri::command]
pub fn list_channel_videos(state: State<'_, AppState>) -> Result<stats::Report, String> {
    let cache = stats::load_cache(&stats_cache_path(&state));
    stats::report(&state.store, &cache)
}

/// Asks YouTube for fresh numbers, keeps them for next time and returns the report.
#[tauri::command]
pub async fn refresh_channel_videos(app: AppHandle) -> Result<stats::Report, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        stats::refresh(&state.store, &stats_cache_path(&state))
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r)
}

/// Extra prompt lines built from the best videos of the channel, or "" when switched off or
/// when there is not enough data yet. Never fails a step: a problem here only means no examples.
fn learned_section(state: &AppState, settings: &Settings, caption: bool, for_kids: bool) -> String {
    if !settings.learn_from_channel {
        return String::new();
    }
    let cache = stats::load_cache(&stats_cache_path(state));
    match learn::top_examples(&state.store, &cache, for_kids) {
        Ok((_, examples)) if caption => learn::caption_section(&examples),
        Ok((_, examples)) => learn::narration_section(&examples),
        Err(_) => String::new(),
    }
}

/// What the channel has taught so far, for the Channel page.
#[tauri::command]
pub fn get_learning(state: State<'_, AppState>) -> Result<learn::Learning, String> {
    let enabled = settings::load(&state.settings_path).learn_from_channel;
    let cache = stats::load_cache(&stats_cache_path(&state));
    let (measured, examples) = learn::top_examples(&state.store, &cache, false)?;
    let (kids_measured, kids_examples) = learn::top_examples(&state.store, &cache, true)?;
    Ok(learn::Learning {
        enabled,
        measured,
        needed: learn::MIN_MEASURED,
        examples,
        kids_measured,
        kids_examples,
    })
}

/// Copies the final video and the chosen caption into the project's export folder and returns
/// the path of the video there.
#[tauri::command]
pub fn export_package(
    state: State<'_, AppState>,
    workspace: String,
    project: String,
) -> Result<String, String> {
    let _ = refresh_thumbnail(&state, &workspace, &project);
    crate::export::run(&state.store, &workspace, &project).map(|p| p.to_string_lossy().into_owned())
}
