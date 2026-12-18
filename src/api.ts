import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Aspect = "16:9" | "9:16" | "1:1";
export type Step = "narration" | "cast" | "audio" | "video" | "combine" | "caption" | "upload";
export type StepStatus = "empty" | "done" | "stale";

export interface Workspace {
  id: string;
  name: string;
  narration_rules: string;
  visual_rules: string;
  caption_rules: string;
  language: string;
  aspect: Aspect;
  voice_id: string;
  animation_style: string;
  /** `remotion` (default) or `lemo`. */
  video_engine: "remotion" | "lemo";
  /** Lemo style slug, used when `video_engine` is `lemo`. */
  lemo_style: string;
  /** The narration is a conversation between actors instead of one narrator. */
  dialogue: boolean;
}

/** The speaker name of narrator lines in a conversation; it speaks with the workspace voice. */
export const NARRATOR = "Narator";

/** A character of the workspace: looks, voice and (after the actor step) a drawing. */
export interface Actor {
  id: string;
  name: string;
  appearance: string;
  personality: string;
  voice_id: string;
  voice_title: string;
}

export interface ActorView {
  actor: Actor;
  /** Absolute path of the drawing's still, when there is one. */
  still: string | null;
  still_version: number | null;
  /** The pictures are the user's own uploads: the actor step does not draw over them. */
  uploaded: boolean;
  /** One slot per picture the user makes elsewhere and uploads, with its prompt. */
  pictures: PictureSlot[];
  /** What an image website should keep out of every picture. */
  negative_prompt: string;
  /** What is still missing from the uploads. */
  picture_notes: string[];
}

export interface PictureSlot {
  /** `sheet`, an expression, or `<expression>-bicara`. */
  slot: string;
  label: string;
  /** English prompt to paste into an image website. */
  prompt: string;
  /** The video works without it. */
  optional: boolean;
  /** The uploaded picture (absolute path), when there is one. */
  path: string | null;
  version: number | null;
}

export interface Line {
  speaker: string;
  text: string;
}

export interface LineTiming {
  speaker: string;
  start_secs: number;
  end_secs: number;
}

/** Which actor plays each speaker of a project, plus notes from the last actor step. */
export interface CastFile {
  roles: { speaker: string; actor_id: string }[];
  notes: string[];
}

export type LibraryState = "missing" | "ready" | "outdated";

export interface LemoStatus {
  tools: ToolStatus[];
  library: LibraryState;
  deps: boolean;
  ready: boolean;
  home: string;
}

export interface LemoRun {
  style: string;
  commit: string;
  started_at: number;
  seconds: number;
  cost_usd: number;
  turns: number;
  ok: boolean;
  error: string | null;
  /** False when the run was stopped before Claude reported a cost. */
  cost_known: boolean;
}

export interface LemoStyle {
  slug: string;
  name: string;
  category: string;
}

export interface StepState {
  status: StepStatus;
  error: string | null;
}

export interface Project {
  id: string;
  name: string;
  prompt: string;
  steps: Record<Step, StepState>;
  fallback_scenes: number[];
  /** Lottie asset ids each scene uses, by scene. */
  scene_assets?: string[][];
  /** Why the video has fewer Lottie animations than it could (not connected, offline...). */
  lottie_note?: string | null;
}

export interface Scene {
  title: string;
  narration: string;
  visual: string;
  /** The conversation of this scene, in speaking order; empty for a plain narration. */
  lines?: Line[];
}

export interface AudioTrack {
  file: string;
  duration_secs: number;
  /** When each speaker of a conversation scene talks. */
  lines?: LineTiming[];
}

export interface ProjectView {
  project: Project;
  scenes: Scene[];
  audio: AudioTrack[];
  dir: string;
  video_version: number | null;
  final_version: number | null;
  thumbnail_version: number | null;
  /** Uploading again updates the video on YouTube instead of adding a new one. */
  upload_updates: boolean;
  /** The scenes were written before Lottie: the next video step rewrites them all. */
  scenes_before_lottie?: boolean;
  caption: CaptionFile | null;
  upload_options: UploadOptions;
  youtube_video: Uploaded | null;
  /** Which engine the video step uses for this workspace. */
  video_engine: "remotion" | "lemo";
  /** The last Lemo run of this project, also a failed one. */
  lemo_run: LemoRun | null;
  cast: CastFile;
}

export interface VideoStats {
  views: number;
  likes: number | null;
  comments: number | null;
  /** Real status on YouTube. */
  privacy: string;
}

export interface ChannelRow {
  workspace: string;
  workspace_name: string;
  project: string;
  project_name: string;
  video_id: string;
  url: string;
  title: string;
  /** Unix seconds. */
  uploaded_at: number;
  publish_at: string | null;
  stats: VideoStats | null;
  missing: boolean;
}

export interface LearningExample {
  title: string;
  hook: string;
  views: number;
  likes: number | null;
}

export interface Learning {
  enabled: boolean;
  measured: number;
  needed: number;
  examples: LearningExample[];
}

export interface ChannelReport {
  fetched_at: number | null;
  rows: ChannelRow[];
}

export type Privacy = "private" | "unlisted" | "public";

export interface UploadOptions {
  privacy: Privacy;
  /** UTC time like 2026-12-20T10:00:00Z; the video stays private until then. */
  publish_at: string | null;
  synthetic: boolean;
}

export interface Uploaded {
  video_id: string;
  url: string;
  title: string;
  privacy: Privacy;
  publish_at: string | null;
  uploaded_at: string;
  /** Why YouTube has no custom thumbnail for it, if it could not be set. */
  thumbnail_note: string | null;
}

export interface StyleInfo {
  id: string;
  name: string;
  summary: string;
}

export interface Settings {
  tts_model: string;
  claude_model: string;
  learn_from_channel: boolean;
  claude_reads_skills: boolean;
  lemo_budget_usd: number;
  lemo_consent: boolean;
  has_fish_key: boolean;
  /** Gemini image model for anime actors. */
  gemini_image_model: string;
  /** A Gemini key is saved: actors become anime pictures instead of Claude drawings. */
  has_gemini_key: boolean;
}

export interface ToolStatus {
  name: string;
  ok: boolean;
  hint: string;
}

export interface JobProgress {
  workspace: string;
  project: string;
  step: Step;
  value: number;
  message: string;
}

export interface JobFinished {
  workspace: string;
  project: string;
  step: Step;
  error: string | null;
}

export interface YoutubeChannel {
  id: string;
  title: string;
}

export interface YoutubeStatus {
  has_client: boolean;
  client_id: string;
  connected: boolean;
  channel: YoutubeChannel | null;
}

export interface CaptionOption {
  style: string;
  title: string;
  hook: string;
  description: string;
  hashtags: string[];
}

export interface CaptionFile {
  options: CaptionOption[];
  chosen: number;
}

/** YouTube's limits (characters) and the number of hashtags worth using. */
export const CAPTION_LIMITS = { title: 100, description: 5000, hashtags: 5 };

export interface Voice {
  id: string;
  title: string;
  description: string;
  tags: string[];
  sample_url: string | null;
  likes: number;
}

export interface VoicePage {
  voices: Voice[];
  has_more: boolean;
}

export type LottieLicence = "lottie-simple" | "cc0" | "cc-by" | "own" | "purchased" | "other";

export const LICENCE_LABELS: Record<LottieLicence, string> = {
  "lottie-simple": "Lottie Simple License (LottieFiles)",
  cc0: "CC0",
  "cc-by": "CC BY",
  own: "Buatan sendiri",
  purchased: "Dibeli",
  other: "Lainnya",
};

export interface LottieAsset {
  id: string;
  title: string;
  description: string;
  tags: string[];
  width: number;
  height: number;
  fps: number;
  frames: number;
  loops: boolean;
  has_background: boolean;
  source: "lottiefiles" | "file";
  source_id: string | null;
  source_url: string;
  author: string;
  licence: LottieLicence;
  licence_note: string;
  imported_at: string;
  bytes: number;
}

export interface LottieHit {
  source_id: string;
  name: string;
  json_url: string;
  page_url: string;
  author: string;
  /** The library id when this animation is already kept. */
  in_library: string | null;
}

export interface NewLottieAsset {
  title: string;
  description: string;
  tags: string[];
  loops: boolean;
  licence: LottieLicence;
  licence_note: string;
  author: string;
  source_url: string;
}

export interface LottieAssetEdit {
  title: string;
  description: string;
  tags: string[];
  loops: boolean;
  licence: LottieLicence;
  licence_note: string;
}

export const STEPS: Step[] = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

/** Steps that the backend can run so far. Grows as each step is built. */
export const IMPLEMENTED: Step[] = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

export const api = {
  getYoutubeStatus: () => invoke<YoutubeStatus>("get_youtube_status"),
  saveYoutubeClient: (clientId: string, clientSecret: string | null) =>
    invoke<YoutubeStatus>("save_youtube_client", { clientId, clientSecret }),
  connectYoutube: () => invoke<YoutubeChannel>("connect_youtube"),
  disconnectYoutube: () => invoke<YoutubeStatus>("disconnect_youtube"),
  lottiefilesStatus: () => invoke<{ connected: boolean }>("lottiefiles_status"),
  connectLottiefiles: () => invoke<{ connected: boolean }>("connect_lottiefiles"),
  disconnectLottiefiles: () => invoke<{ connected: boolean }>("disconnect_lottiefiles"),
  searchLottie: (query: string) => invoke<LottieHit[]>("search_lottie", { query }),
  addLottieFromSearch: (hit: LottieHit) =>
    invoke<LottieAsset>("add_lottie_from_search", {
      hit: {
        source_id: hit.source_id,
        name: hit.name,
        json_url: hit.json_url,
        page_url: hit.page_url,
        author: hit.author,
      },
    }),
  listLottieAssets: () => invoke<LottieAsset[]>("list_lottie_assets"),
  importLottieAsset: (text: string, meta: NewLottieAsset) =>
    invoke<LottieAsset>("import_lottie_asset", { text, meta: { ...meta, source: "file" } }),
  updateLottieAsset: (id: string, edit: LottieAssetEdit) =>
    invoke<LottieAsset>("update_lottie_asset", { id, edit }),
  removeLottieAsset: (id: string) => invoke<void>("remove_lottie_asset", { id }),
  previewLottieAsset: (id: string) => invoke<string>("preview_lottie_asset", { id }),
  exportPackage: (workspace: string, project: string) =>
    invoke<string>("export_package", { workspace, project }),
  getLearning: () => invoke<Learning>("get_learning"),
  listChannelVideos: () => invoke<ChannelReport>("list_channel_videos"),
  refreshChannelVideos: () => invoke<ChannelReport>("refresh_channel_videos"),
  saveUploadOptions: (workspace: string, project: string, options: UploadOptions) =>
    invoke<UploadOptions>("save_upload_options", { workspace, project, options }),
  saveCaption: (workspace: string, project: string, caption: CaptionFile) =>
    invoke<CaptionFile>("save_caption", { workspace, project, caption }),
  listVoices: (query: string, language: string, page: number) =>
    invoke<VoicePage>("list_voices", { query, language, page }),
  listActors: (workspace: string) => invoke<ActorView[]>("list_actors", { workspace }),
  /** `project` set: a changed voice or look marks that project's later steps for a new run. */
  saveActor: (workspace: string, actor: Actor, project: string | null = null) =>
    invoke<ActorView[]>("save_actor", { workspace, actor, project }),
  deleteActor: (workspace: string, id: string) => invoke<ActorView[]>("delete_actor", { workspace, id }),
  redrawActor: (workspace: string, id: string, project: string | null = null) =>
    invoke<ActorView[]>("redraw_actor", { workspace, id, project }),
  /** `data` is the picture file as a data URL; poses get their plain background cut. */
  uploadActorPicture: (workspace: string, id: string, slot: string, data: string) =>
    invoke<ActorView[]>("upload_actor_picture", { workspace, id, slot, data }),
  setCastRole: (workspace: string, project: string, speaker: string, actor: string) =>
    invoke<ProjectView>("set_cast_role", { workspace, project, speaker, actor }),
  listWorkspaces: () => invoke<Workspace[]>("list_workspaces"),
  saveWorkspace: (workspace: Workspace) =>
    invoke<Workspace>("save_workspace", { workspace }),
  deleteWorkspace: (id: string) => invoke<void>("delete_workspace", { id }),
  listProjects: (workspace: string) =>
    invoke<Project[]>("list_projects", { workspace }),
  createProject: (workspace: string, name: string) =>
    invoke<Project>("create_project", { workspace, name }),
  deleteProject: (workspace: string, project: string) =>
    invoke<void>("delete_project", { workspace, project }),
  getProject: (workspace: string, project: string) =>
    invoke<ProjectView>("get_project", { workspace, project }),
  runStep: (
    workspace: string,
    project: string,
    step: Step,
    prompt: string | null,
  ) => invoke<void>("run_step", { workspace, project, step, prompt }),
  cancelJob: () => invoke<void>("cancel_job"),
  listStyles: () => invoke<StyleInfo[]>("list_styles"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (
    tts_model: string,
    claude_model: string,
    learn_from_channel: boolean,
    claude_reads_skills: boolean,
    lemo_budget_usd: number,
    lemo_consent: boolean,
    fish_key: string | null,
    gemini_image_model: string,
    gemini_key: string | null,
    forget_gemini_key: boolean,
  ) =>
    invoke<void>("save_settings", {
      ttsModel: tts_model,
      claudeModel: claude_model,
      learnFromChannel: learn_from_channel,
      claudeReadsSkills: claude_reads_skills,
      lemoBudgetUsd: lemo_budget_usd,
      lemoConsent: lemo_consent,
      fishKey: fish_key,
      geminiImageModel: gemini_image_model,
      geminiKey: gemini_key,
      forgetGeminiKey: forget_gemini_key,
    }),
  checkTools: () => invoke<ToolStatus[]>("check_tools"),
  getLemoStatus: () => invoke<LemoStatus>("get_lemo_status"),
  listLemoStyles: () => invoke<LemoStyle[]>("list_lemo_styles"),
  installLemo: () => invoke<void>("install_lemo"),
};

export function onJobProgress(cb: (e: JobProgress) => void): Promise<UnlistenFn> {
  return listen<JobProgress>("job-progress", (e) => cb(e.payload));
}

export function onJobFinished(cb: (e: JobFinished) => void): Promise<UnlistenFn> {
  return listen<JobFinished>("job-finished", (e) => cb(e.payload));
}

export interface LemoInstallProgress {
  value: number;
  message: string;
}

export function onLemoInstallProgress(cb: (e: LemoInstallProgress) => void): Promise<UnlistenFn> {
  return listen<LemoInstallProgress>("lemo-install-progress", (e) => cb(e.payload));
}

export function onLemoInstallFinished(cb: (error: string | null) => void): Promise<UnlistenFn> {
  return listen<{ error: string | null }>("lemo-install-finished", (e) => cb(e.payload.error));
}

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}
