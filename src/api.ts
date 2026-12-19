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

export interface StepState {
  status: StepStatus;
  error: string | null;
}

/** How a one-narrator narration is told: the workspace rules alone, or storytelling like 3D Shorts. */
export type NarrationStyle = "biasa" | "cerita";

export interface Project {
  id: string;
  name: string;
  prompt: string;
  narration_style: NarrationStyle;
  steps: Record<Step, StepState>;
  fallback_scenes: number[];
  /** Made for kids (YouTube Kids): kids rules for narration, scenes and caption; uploaded as made for kids. */
  for_kids: boolean;
  /** The audience the current narration was written for; null before the first one. */
  narration_for_kids: boolean | null;
  /** The audience the current caption was written for; null before the first one. */
  caption_for_kids: boolean | null;
}

export interface Scene {
  title: string;
  narration: string;
  visual: string;
  /** The conversation of this scene, in speaking order; empty for a plain narration. In a kids song: its lyric lines. */
  lines?: Line[];
  /** A part of a kids song (verse, chorus...), sung by the uploaded song. */
  sung?: boolean;
}

/** The song the user uploaded for a kids project (`lagu.json`). */
export interface SongFile {
  file: string;
  duration_secs: number;
  /** Which lyrics the song was made for. */
  lyrics: string;
  /** Second at which each part starts being sung. */
  starts: number[];
  /** Second at which the singing ends. */
  end_secs: number;
  /** The seconds are the app's guess. */
  estimated: boolean;
}

/** A kids project is a song: lyrics and style to paste into AI Song Maker, and the uploaded song. */
export interface SongView {
  title: string;
  style: string;
  /** Lyrics with [Verse 1] / [Chorus] tags. */
  lyrics: string;
  site: string;
  upload: SongFile | null;
  /** The uploaded song was made for other lyrics. */
  outdated: boolean;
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
  /** The scenes were written by an old version of the app: the next video step rewrites them all. */
  scenes_rewrite_all?: boolean;
  caption: CaptionFile | null;
  upload_options: UploadOptions;
  youtube_video: Uploaded | null;
  cast: CastFile;
  thumbnail: ThumbnailView;
  /** The kids song; null for a narration. */
  song: SongView | null;
}

/** Where the thumbnail came from: the user's own picture, the 3D scene, the title template or a plain video frame. */
export type ThumbnailSource = "sendiri" | "adegan" | "templat" | "bingkai";

export interface ThumbnailView {
  sumber: ThumbnailSource | null;
  /** The big text on the 3D thumbnail. */
  teks: string;
  /** The word shown in yellow. */
  sorot: string | null;
  /** The text was written by the user, so a new design keeps it. */
  teks_pengguna: boolean;
  /** Why the 3D thumbnail could not be made. */
  catatan: string | null;
  ada_adegan: boolean;
  sendiri: boolean;
  lebar: number;
  tinggi: number;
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
  /** Uploaded as made for kids. */
  made_for_kids: boolean;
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
  /** The same for kids videos, which learn only from each other. */
  kids_measured: number;
  kids_examples: LearningExample[];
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
  /** Uploaded as made for kids. */
  made_for_kids: boolean;
}

export interface Settings {
  tts_model: string;
  claude_model: string;
  learn_from_channel: boolean;
  claude_reads_skills: boolean;
  has_fish_key: boolean;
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

export const STEPS: Step[] = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

/** Steps that the backend can run so far. Grows as each step is built. */
export const IMPLEMENTED: Step[] = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

export const api = {
  getYoutubeStatus: () => invoke<YoutubeStatus>("get_youtube_status"),
  saveYoutubeClient: (clientId: string, clientSecret: string | null) =>
    invoke<YoutubeStatus>("save_youtube_client", { clientId, clientSecret }),
  connectYoutube: () => invoke<YoutubeChannel>("connect_youtube"),
  disconnectYoutube: () => invoke<YoutubeStatus>("disconnect_youtube"),
  exportPackage: (workspace: string, project: string) =>
    invoke<string>("export_package", { workspace, project }),
  getLearning: () => invoke<Learning>("get_learning"),
  listChannelVideos: () => invoke<ChannelReport>("list_channel_videos"),
  refreshChannelVideos: () => invoke<ChannelReport>("refresh_channel_videos"),
  setProjectAudience: (workspace: string, project: string, forKids: boolean) =>
    invoke<ProjectView>("set_project_audience", { workspace, project, forKids }),
  /** `data` is the song file as a data URL. */
  uploadSong: (workspace: string, project: string, data: string) =>
    invoke<ProjectView>("upload_song", { workspace, project, data }),
  saveSongTiming: (workspace: string, project: string, starts: number[], end: number) =>
    invoke<ProjectView>("save_song_timing", { workspace, project, starts, end }),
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
  setNarrationStyle: (workspace: string, project: string, style: NarrationStyle) =>
    invoke<ProjectView>("set_narration_style", { workspace, project, style }),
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
  /** The user's own text for the 3D thumbnail; redrawn at once without asking Claude. */
  setThumbnailText: (workspace: string, project: string, teks: string, sorot: string | null) =>
    invoke<ProjectView>("set_thumbnail_text", { workspace, project, teks, sorot }),
  /** Asks Claude for a new 3D thumbnail scene (one short call). */
  redesignThumbnail: (workspace: string, project: string) =>
    invoke<ProjectView>("redesign_thumbnail", { workspace, project }),
  /** `data` is the picture file as a data URL. It wins over the app's thumbnail. */
  uploadThumbnail: (workspace: string, project: string, data: string) =>
    invoke<ProjectView>("upload_thumbnail", { workspace, project, data }),
  removeOwnThumbnail: (workspace: string, project: string) =>
    invoke<ProjectView>("remove_own_thumbnail", { workspace, project }),
  runStep: (
    workspace: string,
    project: string,
    step: Step,
    prompt: string | null,
  ) => invoke<void>("run_step", { workspace, project, step, prompt }),
  cancelJob: () => invoke<void>("cancel_job"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (
    tts_model: string,
    claude_model: string,
    learn_from_channel: boolean,
    claude_reads_skills: boolean,
    fish_key: string | null,
  ) =>
    invoke<void>("save_settings", {
      ttsModel: tts_model,
      claudeModel: claude_model,
      learnFromChannel: learn_from_channel,
      claudeReadsSkills: claude_reads_skills,
      fishKey: fish_key,
    }),
  checkTools: () => invoke<ToolStatus[]>("check_tools"),
};

export function onJobProgress(cb: (e: JobProgress) => void): Promise<UnlistenFn> {
  return listen<JobProgress>("job-progress", (e) => cb(e.payload));
}

export function onJobFinished(cb: (e: JobFinished) => void): Promise<UnlistenFn> {
  return listen<JobFinished>("job-finished", (e) => cb(e.payload));
}

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}
