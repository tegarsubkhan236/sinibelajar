# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

SiniBelajar is a Tauri 2 desktop app with a React 19 + TypeScript frontend built by Vite. All six pipeline steps (narration, audio, video, combine, caption, upload) are implemented; the UI text is Indonesian.

## Product

Implementation plan (done): `docs/superpowers/plans/2026-12-15-sinibelajar.md`.

Design doc: `docs/superpowers/specs/2026-12-15-sinibelajar-design.md`. Animation is generated as Remotion code and rendered locally. Output is 720p at 30 fps (16:9 = 1280x720, 9:16 = 720x1280, 1:1 = 720x720).

A desktop app that generates educational animation videos:

- A **workspace** holds AI prompt rules; each **project** in it uses those rules.
- A project holds the narration text, the text-to-speech audio, the generated video and the final video with audio.
- The user's only input per project is a prompt for the narration. After that they step through: generate TTS, generate video, combine video and audio.
- TTS uses [Fish Audio](https://fish.audio/). Its API key is a secret: never write it into source files, this file or git.

Skills: `superpowers` (brainstorming, then writing-plans, before building features), `frontend-design` for UI work, `claude-api` for any LLM integration, and the Remotion skills in `.claude/skills/` (start with `remotion-best-practices`) for animation and rendering work.

## Commands

Package manager is npm.

```sh
npm run tauri dev      # run the desktop app (starts Vite itself, then compiles Rust)
npm run tauri build    # production bundles/installers
npm run dev            # frontend only, in a browser; invoke() calls fail without the Tauri shell
npm run build          # type-check (tsc) + Vite build to dist/
npx tsc --noEmit       # type-check only
```

Rust, run from `src-tauri/`:

```sh
cargo check
cargo test <name>      # run a single test by name filter
cargo clippy
cargo fmt
```

The frontend has no test runner or linter; TypeScript checking is limited to `strict`, `noUnusedLocals` and `noUnusedParameters`.

The render engine in `renderer/` is a separate Node project (Remotion, scene validator):

```sh
cd renderer && npm install
node --test                                  # all; render.test.mjs really renders (first run downloads Chrome)
node --test validate.test.mjs                # fast, validator only
node render.mjs <check|render> <job.json>    # how the Rust side calls it; see the header of render.mjs
```

## Architecture

The app is two programs talking over Tauri IPC:

- **Frontend** (`src/`) runs in the system webview. It calls Rust with `invoke("command_name", { args })` from `@tauri-apps/api/core`.
- **Backend** (`src-tauri/`) holds commands and plugin setup in `src/lib.rs`. `src/main.rs` only calls `sinibelajar_lib::run()`, so that the same entry point also serves mobile builds; put logic in the library.

Changes that span both sides:

- **New command:** write a `#[tauri::command]` function and add it to the `generate_handler![...]` list in `lib.rs`. There is one `invoke_handler`; a second call replaces the first.
- **New plugin:** add the crate in `src-tauri/Cargo.toml`, the JS package in `package.json`, register it with `.plugin(...)` in `lib.rs`, and grant its permissions in `src-tauri/capabilities/default.json`. A missing permission only shows up at runtime, as a rejected `invoke`.
- **New window:** capabilities are scoped by window label and currently cover only `main`.

`src-tauri/tauri.conf.json` ties the two builds together: it runs `npm run dev` / `npm run build`, loads `http://localhost:1420` in development and bundles `../dist` for release. The port is also fixed in `vite.config.ts` with `strictPort`, so change both together. Vite is set to ignore `src-tauri/` when watching.

### Pipeline

Six steps per project, `narration → audio → video → combine → caption → upload` (`model.rs` `Step`, `pipeline.rs`). A step runs only when the previous one is `Done`; a success marks later `Done` steps `Stale`; a failure only records the error and keeps the earlier result. One job runs at a time (`jobs.rs`) and can be cancelled; `commands.rs` `run_step` runs it on a thread and emits `job-progress` / `job-finished`.

| Step | Module | What it does |
|---|---|---|
| narration | `narration.rs`, `claude.rs` | Calls the installed `claude` CLI (`-p`, JSON schema, prompt on stdin) and writes `narration.json` (scenes: title, narration, visual). |
| audio | `tts.rs`, `fish.rs`, `combine.rs` | One Fish Audio mp3 per scene (the workspace `voice_id` is picked in `VoicePicker.tsx`, which browses the public `GET /model` library without a key; an empty voice id makes Fish pick a random voice per scene) in `audio/` (named by content hash, so unchanged scenes are reused), durations from ffprobe into `audio.json`. |
| video | `scenes.rs`, `render.rs`, `renderer/` | Claude writes one Remotion TSX per scene, `renderer` validates and test-renders it (3 attempts, then a fallback template), then renders the silent `video.mp4`. Scene length = audio duration. Built in `staging/` and swapped in only on success. |
| combine | `combine.rs` | ffmpeg pads each audio track to its scene length, concatenates, copies the video stream and writes `final.mp4`. May run on an out-of-date video (new voice): then the video is re-encoded to the audio length. |
| caption | `caption.rs` | Claude writes 3 styles (title, hook, description, hashtags) from the narration and the workspace `caption_rules`; output is validated against YouTube limits (title 100, description 5000, 5 hashtags) with up to 3 attempts; the user edits it in `CaptionEditor.tsx`; stored in `caption.json`. |
| upload | `upload.rs`, `youtube.rs` | Uploads `final.mp4` with the chosen caption through the YouTube resumable upload API (8 MiB chunks, resumes after a failed chunk, cancellable). Options (private/unlisted/public or a scheduled `publishAt`, AI-content flag) are in `upload.json`; the result is in `youtube-video.json`. Category is Education, never made-for-kids. Tests run against a fake YouTube (`testserver.rs`); a real upload is checked by hand. Projects of unaudited API clients may be forced to Private by YouTube. |

YouTube login (`youtube.rs`): OAuth for desktop apps with a loopback redirect (`127.0.0.1:<random port>`) and PKCE, using the user's own Google Cloud client. The Client ID/secret and the refresh token are in the Credential Manager (`secrets.rs`); only the channel name is cached in `youtube.json` next to `settings.json`. `Endpoints` is injectable, so tests run the whole login against a local fake Google; the real login cannot be automated and is checked by hand from Settings. `connect_youtube` takes the single job slot so `cancel_job` stops the wait.

Channel page (`stats.rs`, `ChannelPage.tsx`): lists the videos uploaded from this app (found via each project's `youtube-video.json`) with views, likes and comments from `videos.list` (50 ids per call, 1 quota unit). The last answer is cached in `youtube-stats.json` next to `settings.json`, so the page opens offline; the Segarkan button refreshes it. A video YouTube no longer returns is marked missing. The most-viewed video is highlighted when at least two have views.

Learning loop (`learn.rs`): once at least 3 uploaded videos have numbers in `youtube-stats.json`, the 3 most-viewed (title plus the hook of the caption that was chosen) are appended to the `claude` input of the narration and caption steps as inspiration, not to copy. It is a plain text suffix added in `narration::run` / `caption::run`, so tests and `run_with` are untouched. The Settings switch `learn_from_channel` (default on) turns it off; the Channel page shows what is being used.

Queue and export: "Jalankan semua" in `ProjectPage.tsx` chains narration → caption from the frontend (after each reload it starts the first step that is not Done and stops at a recorded error, so a failure or cancel ends it; upload is never chained). `export.rs` copies `final.mp4` (named after the chosen title) and a `caption.txt` into `<project>/export/` (rebuilt each time) for posting by hand. Scheduling is the upload step's `publishAt`.

Thumbnail (`thumbnail.rs`, `renderer/thumbnail.mjs` + `Thumbnail.tsx`): no AI, so no tokens. A frame is cut from `final.mp4` (else `video.mp4`) with ffmpeg's `thumbnail` filter over seconds 1-11 (skips a fade-in from an empty background), then Remotion `renderStill` draws the chosen caption title (else the project name) over it from a fixed template, 1280x720. `thumbnail.json` remembers title and video time so it is redrawn only when one changes; it is refreshed after the video, combine and caption steps and before an upload or export. If the renderer fails the plain frame is kept. It is the `poster` of the players, is copied into the export package and is sent to YouTube with `thumbnails.set` after an upload (best effort: a refusal, usually an unverified channel, is kept as `thumbnail_note` in `youtube-video.json`).

Upload again: if `final.mp4` is not newer than `uploaded_at` in `youtube-video.json` (`upload::update_target`), the step calls `videos.update` (title, description, tags, status) and `thumbnails.set` on the same video id instead of uploading, so no duplicate; if the video was made again YouTube cannot swap the file, so it uploads a new video (the UI asks first), and a video deleted in Studio (404) also goes up as new.

Projects live under `%APPDATA%\com.tegarsubkhan236.sinibelajar\library\<workspace>\<project>\` as plain files (`store.rs`). The Fish Audio key is only in the Windows Credential Manager (`secrets.rs`, set from the Settings dialog). The renderer folder is located at compile time (`CARGO_MANIFEST_DIR/../renderer`), so a built app still reads it from the repo.

Tests inject the AI, Fish Audio and the renderer as closures (`run_with`), so `cargo test` needs no network; the `#[ignore]` tests (`live_*`) use real Claude and are run by hand with `cargo test live -- --ignored`.

`src-tauri/target/` and `src-tauri/gen/schemas/` are generated; don't edit them.
