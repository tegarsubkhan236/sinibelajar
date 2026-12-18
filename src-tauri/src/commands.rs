//! Tauri commands: thin wrappers over the store and the step runners.

use crate::caption::{self, CaptionFile};
use crate::jobs::{JobCtx, Jobs};
use crate::model::{Actor, AudioTrack, Project, Scene, Step, Workspace};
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
    /// The scenes were written before Lottie, so the next video step rewrites them all.
    pub scenes_before_lottie: bool,
    pub caption: Option<CaptionFile>,
    /// The user's choices for the next upload (private unless they chose otherwise).
    pub upload_options: UploadOptions,
    /// The last video uploaded to YouTube, if any.
    pub youtube_video: Option<Uploaded>,
    /// `remotion` or `lemo`: which engine the video step uses for this workspace.
    pub video_engine: String,
    /// The last Lemo run of this project (also a failed one), if any.
    pub lemo_run: Option<crate::lemo_run::RunRecord>,
    /// Which actor plays each speaker of a conversation, and notes from the actor step.
    pub cast: crate::cast::CastFile,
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
    pub lemo_budget_usd: f64,
    pub lemo_consent: bool,
    pub has_fish_key: bool,
    pub gemini_image_model: String,
    /// A Gemini key is saved: actors become anime pictures instead of Claude drawings.
    pub has_gemini_key: bool,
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
        scenes_before_lottie: scenes::written_before_lottie(&dir),
        caption: Store::read_json::<CaptionFile>(&dir.join(caption::FILE)).ok(),
        upload_options: upload::load_options_or_default(&dir),
        youtube_video: upload::load_result(&dir),
        video_engine: store.load_workspace(ws)?.video_engine,
        lemo_run: crate::lemo_run::read_record(&dir),
        cast: crate::cast::load(&dir),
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
    let flow = store.load_workspace(ws)?.flow();
    if !flow.uses(step) {
        return Err("Mesin Lemo membuat video tanpa suara, jadi langkah ini tidak dipakai.".to_string());
    }
    if !pipeline::can_run_for(&project.steps, step, flow) {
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
        Ok(()) => pipeline::succeed(&mut project.steps, step),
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
pub fn list_actors(state: State<'_, AppState>, workspace: String) -> Result<Vec<ActorView>, String> {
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
    state.store.delete_workspace(&id)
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
    state.store.delete_project(&workspace, &project)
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

/// Best effort: redraws the thumbnail when the video or the title changed.
fn refresh_thumbnail(state: &AppState, ws: &str, id: &str) {
    if let Ok(dir) = state.store.project_dir(ws, id) {
        let title = thumbnail_title(&state.store, ws, id);
        let _ = crate::thumbnail::ensure(&dir, &title, &state.renderer_dir);
    }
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

/// The app's data folder (where `settings.json` and the Lottie library live).
fn app_dir(state: &AppState) -> PathBuf {
    state
        .settings_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// The video step: the Lemo engine for Lemo workspaces, the Remotion scenes for the rest.
fn run_video_step(
    state: &AppState,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    model: Option<&str>,
    settings: &Settings,
) -> Result<(), String> {
    let workspace = state.store.load_workspace(ws)?;
    if !workspace.uses_lemo() {
        return scenes::run(
            &state.store,
            ws,
            id,
            ctx,
            &state.renderer_dir,
            model,
            settings.claude_reads_skills,
            &state.settings_path.with_file_name("skillpack"),
            &app_dir(state),
            crate::lottiefiles::open_session(&app_dir(state)),
        );
    }
    let home = crate::lemo::home(&state.settings_path);
    crate::lemo::check_ready(settings, &workspace, &crate::lemo::status(&home))?;
    crate::lemo::run_video(
        &state.store,
        ws,
        id,
        ctx,
        settings,
        model,
        &home,
        crate::lemo_run::run,
    )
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
            refresh_thumbnail(&state, &workspace, &project);
        }
        let result = match step {
            Step::Narration => narration::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                model,
                &learned_section(&state, &settings, false),
            ),
            Step::Cast => {
                let gemini_key = secrets::get_gemini_key().ok().flatten();
                crate::cast::run(
                    &state.store,
                    &workspace,
                    &project,
                    &ctx,
                    &state.renderer_dir,
                    model,
                    gemini_key
                        .as_deref()
                        .map(|k| (k, settings.gemini_image_model.as_str())),
                )
            }
            Step::Audio => tts::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                &settings.tts_model,
            ),
            Step::Video => run_video_step(&state, &workspace, &project, &ctx, model, &settings),
            Step::Combine => combine::run(&state.store, &workspace, &project, &ctx),
            Step::Caption => caption::run(
                &state.store,
                &workspace,
                &project,
                &ctx,
                model,
                &learned_section(&state, &settings, true),
            ),
            Step::Upload => upload::run(&state.store, &workspace, &project, &ctx),
        };

        // The picture follows the video and the title. Failing to draw it never fails a step.
        if result.is_ok() && matches!(step, Step::Video | Step::Combine | Step::Caption) {
            refresh_thumbnail(&state, &workspace, &project);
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
        lemo_budget_usd: s.lemo_budget_usd,
        lemo_consent: s.lemo_consent,
        has_fish_key: secrets::get_fish_key()
            .map(|k| k.is_some())
            .unwrap_or(false),
        gemini_image_model: s.gemini_image_model,
        has_gemini_key: secrets::get_gemini_key()
            .map(|k| k.is_some())
            .unwrap_or(false),
    }
}

/// A blank or missing `fish_key` or `gemini_key` leaves that stored key unchanged;
/// `forget_gemini_key` removes the Gemini key.
#[allow(clippy::too_many_arguments)] // one named invoke argument per setting
#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    tts_model: String,
    claude_model: String,
    learn_from_channel: bool,
    claude_reads_skills: bool,
    lemo_budget_usd: f64,
    lemo_consent: bool,
    fish_key: Option<String>,
    gemini_image_model: Option<String>,
    gemini_key: Option<String>,
    forget_gemini_key: Option<bool>,
) -> Result<(), String> {
    let old = settings::load(&state.settings_path);
    let new = Settings {
        tts_model,
        claude_model,
        learn_from_channel,
        claude_reads_skills,
        lemo_budget_usd,
        lemo_consent,
        gemini_image_model: gemini_image_model.unwrap_or(old.gemini_image_model),
    }
    .normalized();
    settings::save(&state.settings_path, &new)?;
    if let Some(key) = fish_key.filter(|k| !k.trim().is_empty()) {
        secrets::set_fish_key(&key)?;
    }
    if forget_gemini_key == Some(true) {
        secrets::clear_gemini_key()?;
    } else if let Some(key) = gemini_key.filter(|k| !k.trim().is_empty()) {
        secrets::set_gemini_key(&key)?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct StyleInfo {
    pub id: String,
    pub name: String,
    pub summary: String,
}

/// Can this computer run Lemo mode? Runs several short probes, so it stays off the main thread.
#[tauri::command(async)]
pub fn get_lemo_status(state: State<'_, AppState>) -> crate::lemo::LemoStatus {
    crate::lemo::status(&crate::lemo::home(&state.settings_path))
}

#[tauri::command(async)]
pub fn list_lemo_styles(state: State<'_, AppState>) -> Result<Vec<crate::lemo::LemoStyle>, String> {
    crate::lemo::list_styles(&crate::lemo::home(&state.settings_path))
}

#[derive(Clone, Serialize)]
struct LemoInstallProgress {
    value: f32,
    message: String,
}

#[derive(Clone, Serialize)]
struct LemoInstallFinished {
    error: Option<String>,
}

/// Downloads and sets up the pinned Lemo library. Takes the single job slot, so Cancel stops
/// it; progress arrives as `lemo-install-progress` and the end as `lemo-install-finished`.
#[tauri::command]
pub fn install_lemo(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let cancel = state.jobs.start()?;
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        let progress_handle = handle.clone();
        let ctx = JobCtx {
            cancel,
            progress: Box::new(move |value, message| {
                let _ = progress_handle.emit(
                    "lemo-install-progress",
                    LemoInstallProgress {
                        value,
                        message: message.to_string(),
                    },
                );
            }),
        };
        let result = crate::lemo::install(&crate::lemo::home(&state.settings_path), &ctx);
        state.jobs.finish();
        let _ = handle.emit(
            "lemo-install-finished",
            LemoInstallFinished {
                error: result.err(),
            },
        );
    });
    Ok(())
}

#[tauri::command]
pub fn list_styles() -> Vec<StyleInfo> {
    crate::styles::all()
        .iter()
        .map(|s| StyleInfo {
            id: s.id.to_string(),
            name: s.name.to_string(),
            summary: s.summary.to_string(),
        })
        .collect()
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

// ---- Lottie assets ----

#[derive(Debug, Serialize)]
pub struct LottiefilesStatus {
    pub connected: bool,
}

/// Opens the LottieFiles login in the browser and waits for it, like the YouTube login.
#[tauri::command]
pub async fn connect_lottiefiles(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LottiefilesStatus, String> {
    let cancel = state.jobs.start()?;
    let dir = app_dir(&state);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let linked = crate::lottiefiles::connect(
            &crate::lottiefiles::Endpoints::default(),
            &cancel,
            crate::lottiefiles::LOGIN_TIMEOUT,
            |url| {
                app.opener()
                    .open_url(url, None::<&str>)
                    .map_err(|e| format!("Gagal membuka browser: {e}"))
            },
        )?;
        secrets::set_lottiefiles_refresh_token(&linked.refresh_token)?;
        crate::lottiefiles::save_state(&dir, &linked.state)?;
        Ok(LottiefilesStatus { connected: true })
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    state.jobs.finish();
    result
}

/// Forgets the LottieFiles login here. Assets already in the library stay.
#[tauri::command]
pub fn disconnect_lottiefiles(state: State<'_, AppState>) -> Result<LottiefilesStatus, String> {
    secrets::clear_lottiefiles_refresh_token()?;
    crate::lottiefiles::forget_state(&app_dir(&state));
    Ok(LottiefilesStatus { connected: false })
}

#[tauri::command]
pub fn lottiefiles_status(state: State<'_, AppState>) -> LottiefilesStatus {
    LottiefilesStatus { connected: crate::lottiefiles::is_connected(&app_dir(&state)) }
}

/// Searches LottieFiles' free animations. Results already in the library are marked.
#[derive(Debug, Serialize)]
pub struct LottieHit {
    #[serde(flatten)]
    pub hit: crate::lottie_auto::Hit,
    pub in_library: Option<String>,
}

#[tauri::command]
pub async fn search_lottie(state: State<'_, AppState>, query: String) -> Result<Vec<LottieHit>, String> {
    let dir = app_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let query = query.trim().to_string();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let mut source = crate::lottiefiles::open_session(&dir)?;
        let library = crate::lottie::Library::open(&dir);
        Ok(source
            .search(&query, 24)?
            .into_iter()
            .map(|hit| LottieHit {
                in_library: library.find_by_source_id(&hit.source_id).map(|a| a.id),
                hit,
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn add_lottie_from_search(
    state: State<'_, AppState>,
    hit: crate::lottie_auto::Hit,
) -> Result<crate::lottie::Asset, String> {
    let dir = app_dir(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let library = crate::lottie::Library::open(&dir);
        if let Some(a) = library.find_by_source_id(&hit.source_id) {
            return Ok(a);
        }
        let bytes = crate::lottiefiles::download(&crate::lottiefiles::Endpoints::default(), &hit)?;
        library
            .add(&bytes, crate::lottie_auto::meta_for_hit(&hit, Vec::new()))
            .map(|(a, _)| a)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn list_lottie_assets(state: State<'_, AppState>) -> Result<Vec<crate::lottie::Asset>, String> {
    crate::lottie::Library::open(&app_dir(&state)).list()
}

/// Adds a Lottie JSON file the user picked; `text` is its contents.
#[tauri::command]
pub fn import_lottie_asset(
    state: State<'_, AppState>,
    text: String,
    meta: crate::lottie::NewAsset,
) -> Result<crate::lottie::Asset, String> {
    let meta = crate::lottie::NewAsset { source: "file".to_string(), source_id: None, ..meta };
    crate::lottie::Library::open(&app_dir(&state))
        .add(text.as_bytes(), meta)
        .map(|(a, _)| a)
}

#[tauri::command]
pub fn update_lottie_asset(
    state: State<'_, AppState>,
    id: String,
    edit: crate::lottie::AssetEdit,
) -> Result<crate::lottie::Asset, String> {
    crate::lottie::Library::open(&app_dir(&state)).update(&id, edit)
}

/// Removes an asset. A video that used it rewrites those scenes next time.
#[tauri::command]
pub fn remove_lottie_asset(state: State<'_, AppState>, id: String) -> Result<(), String> {
    crate::lottie::Library::open(&app_dir(&state)).remove(&id)
}

/// The asset's Lottie JSON, for the preview player.
#[tauri::command]
pub fn preview_lottie_asset(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let library = crate::lottie::Library::open(&app_dir(&state));
    library.get(&id).ok_or("Aset tidak ditemukan.".to_string())?;
    std::fs::read_to_string(library.file(&id)).map_err(|e| format!("Gagal membaca aset: {e}"))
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
                animation_style: "custom".to_string(),
                video_engine: "remotion".to_string(),
                lemo_style: String::new(),
                dialogue: false,
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        (dir, store, ws.id, p.id)
    }

    #[test]
    fn begin_rejects_locked_step() {
        let (_dir, store, ws, id) = setup();
        let err = begin_step(&store, &ws, &id, Step::Audio, None).unwrap_err();
        assert!(err.contains("langkah sebelumnya"), "got {err:?}");
    }

    #[test]
    fn a_lemo_project_skips_audio_and_combine() {
        let (_dir, store, ws, id) = setup();
        let mut w = store.load_workspace(&ws).unwrap();
        w.video_engine = "lemo".to_string();
        store.save_workspace(w).unwrap();
        let mut p = store.load_project(&ws, &id).unwrap();
        p.steps.narration.status = StepStatus::Done;
        p.steps.cast.status = StepStatus::Done;
        store.save_project(&ws, &p).unwrap();
        let err = begin_step(&store, &ws, &id, Step::Audio, None).unwrap_err();
        assert!(err.contains("tanpa suara"), "got {err:?}");
        begin_step(&store, &ws, &id, Step::Video, None).unwrap();
        let p = finish_step(&store, &ws, &id, Step::Video, Ok(())).unwrap();
        assert!(begin_step(&store, &ws, &id, Step::Combine, None).unwrap_err().contains("tanpa suara"));
        begin_step(&store, &ws, &id, Step::Caption, None).unwrap();
        assert_eq!(p.steps.audio.status, StepStatus::Empty);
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

    #[test]
    fn project_view_carries_engine_and_last_lemo_run() {
        let (_d, store, ws, id) = setup();
        let view = project_view(&store, &ws, &id).unwrap();
        assert_eq!(view.video_engine, "remotion");
        assert!(view.lemo_run.is_none());

        let mut w = store.load_workspace(&ws).unwrap();
        w.video_engine = "lemo".to_string();
        store.save_workspace(w).unwrap();
        let dir = store.project_dir(&ws, &id).unwrap();
        let record = crate::lemo_run::RunRecord {
            style: "whiteboard".to_string(),
            commit: "abc".to_string(),
            started_at: 1,
            seconds: 790,
            cost_usd: 2.26,
            turns: 61,
            ok: true,
            error: None,
            cost_known: true,
        };
        crate::lemo_run::write_record(&dir, &record).unwrap();
        let view = project_view(&store, &ws, &id).unwrap();
        assert_eq!(view.video_engine, "lemo");
        assert_eq!(view.lemo_run, Some(record));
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
fn learned_section(state: &AppState, settings: &Settings, caption: bool) -> String {
    if !settings.learn_from_channel {
        return String::new();
    }
    let cache = stats::load_cache(&stats_cache_path(state));
    match learn::top_examples(&state.store, &cache) {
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
    let (measured, examples) = learn::top_examples(&state.store, &cache)?;
    Ok(learn::Learning {
        enabled,
        measured,
        needed: learn::MIN_MEASURED,
        examples,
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
    refresh_thumbnail(&state, &workspace, &project);
    crate::export::run(&state.store, &workspace, &project, &crate::lottie::Library::open(&app_dir(&state))).map(|p| p.to_string_lossy().into_owned())
}
