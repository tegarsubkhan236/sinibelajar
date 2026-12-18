# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

SiniBelajar is a Tauri 2 desktop app with a React 19 + TypeScript frontend built by Vite. All seven pipeline steps (narration, cast, audio, video, combine, caption, upload) are implemented; the UI text is Indonesian.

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
node make-previews.mjs [style-id ...]        # re-render public/styles/<id>.mp4 (style picker previews) after editing a style example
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

Seven steps per project, `narration → cast → audio → video → combine → caption → upload` (`model.rs` `Step`, `pipeline.rs`). A step runs only when the previous one is `Done`; a success marks later `Done` steps `Stale`; a failure only records the error and keeps the earlier result. One job runs at a time (`jobs.rs`) and can be cancelled; `commands.rs` `run_step` runs it on a thread and emits `job-progress` / `job-finished`.

| Step | Module | What it does |
|---|---|---|
| narration | `narration.rs`, `claude.rs` | Calls the installed `claude` CLI (`-p`, JSON schema, prompt on stdin) and writes `narration.json` (scenes: title, narration, visual). A workspace with `dialogue` on gets a conversation instead: each scene also has `lines` (speaker, text), at most 6 speakers, narrator lines use the speaker `Narator`; `narration` is then the lines as "Name: text". |
| cast | `cast.rs`, `actors.rs` | Links each speaker to a workspace actor (same name reused, the user's earlier pick kept, the rest profiled by Claude) and draws every actor whose drawing is missing or out of date. Writes `cast.json`. A plain narration has no speakers, so the step is done at once. |
| audio | `tts.rs`, `fish.rs`, `combine.rs` | Conversation scenes: one Fish Audio mp3 per line with that actor's voice (narrator: workspace voice; an actor without a voice stops the step), joined by ffmpeg with 0.35 s gaps; the line timings go into `audio.json`. Otherwise one Fish Audio mp3 per scene (the workspace `voice_id` is picked in `VoicePicker.tsx`, which browses the public `GET /model` library without a key; an empty voice id makes Fish pick a random voice per scene) in `audio/` (named by content hash, so unchanged scenes are reused), durations from ffprobe into `audio.json`. |
| video | `scenes.rs`, `render.rs`, `renderer/` | Claude writes one Remotion TSX per scene, `renderer` validates and test-renders it (3 attempts, then a fallback template), then renders the silent `video.mp4`. Scene length = audio duration. Built in `staging/` and swapped in only on success. |
| combine | `combine.rs` | ffmpeg pads each audio track to its scene length, concatenates, copies the video stream and writes `final.mp4`. May run on an out-of-date video (new voice): then the video is re-encoded to the audio length. |
| caption | `caption.rs` | Claude writes 3 styles (title, hook, description, hashtags) from the narration and the workspace `caption_rules`; output is validated against YouTube limits (title 100, description 5000, 5 hashtags) with up to 3 attempts; the user edits it in `CaptionEditor.tsx`; stored in `caption.json`. |
| upload | `upload.rs`, `youtube.rs` | Uploads `final.mp4` with the chosen caption through the YouTube resumable upload API (8 MiB chunks, resumes after a failed chunk, cancellable). Options (private/unlisted/public or a scheduled `publishAt`, AI-content flag) are in `upload.json`; the result is in `youtube-video.json`. Category is Education, never made-for-kids. Tests run against a fake YouTube (`testserver.rs`); a real upload is checked by hand. Projects of unaudited API clients may be forced to Private by YouTube. |

Actors (`actors.rs`, `cast.rs`, `renderer/Aktor.tsx`, `CastPanel.tsx`, `ActorLibrary.tsx`; spec `docs/superpowers/specs/2026-12-18-multi-voice-dialogue-design.md`): actors belong to the workspace, in `<workspace>/actors/actors.json` (id from the name, name unique, `Narator` refused, at most 40), each with looks, personality and its own Fish Audio voice. The drawing is a Remotion component Claude writes once per actor and style (`actors/<id>.tsx`, still `<id>.png`, `<id>.art.json` holds a hash of name, looks and style so a change redraws it); `render.mjs actor` checks it with `validateActor` and writes the still. A failed drawing is a note on the step, not a failure. Scenes place actors with `import { Aktor } from "./aktor"` and `<Aktor id="..." ekspresi arah style />`; the scene never sets the mouth: `AdeganPercakapan` (Video.tsx) tells each actor when it speaks from the scene's line timings, so a new voice changes the timing without rewriting the scene. The cast (actor ids and drawing hashes) is part of the scene hash. Changing an actor's voice or looks from a project, or picking another actor, makes the later steps stale; "Gambar ulang" makes the cast step stale. Anime actors (`gemini.rs`, `anime.rs`): when the user has saved a Gemini API key in Settings (Windows Credential Manager, like the Fish key; model in `settings.gemini_image_model`, default `gemini-nano-banana-2.1`), the cast step makes each actor as Gemini pictures instead of Claude code, through the generateContent REST call (`x-goog-api-key` header): `actors/<id>/sheet.png` (character sheet, 16:9), then per expression a waist-up picture on #00FF00 made from the sheet, facing the viewer's right, and an edit of it with the mouth open (`<ekspresi>.png`, `<ekspresi>-bicara.png`), 11 pictures per actor. The green is cut in Rust (flood fill from the border, via ffmpeg raw RGBA). Prompts ask for an original character, never a copy of an existing one. `actors::art` prefers complete pictures over the `.tsx`; the art hash includes `gemini:<model>`, so adding or removing the key redraws. The render job carries such an actor as `images` (ekspresi to `{ diam, bicara }`), and `makeGambarFoto` (Aktor.tsx) swaps the mouth pictures while the actor speaks, bobs a little and mirrors for `arah="kiri"`. No key means Claude drawings as before. When the pictures fail (quota, key, model, connection, or Gemini refusing one actor's looks), `cast::draw_one` falls back to the Claude drawing for that actor and adds a note; a key, quota, model or connection error makes the other actors of that run skip Gemini (`gemini::is_refusal` tells a per-actor refusal apart). The fallback is recorded under the style key without `gemini:<model>`, so the next run tries the pictures again and keeps that Claude drawing (no new Claude call) if they fail again. Not yet run against the live API. Own pictures (no paid image API needed): the actor rows in `CastPanel.tsx` and `ActorLibrary.tsx` open `ActorPictures.tsx`, which shows an English prompt per slot (`anime::web_prompt`: the sheet, then per expression mouth closed and mouth open, plus one negative prompt `anime::WEB_NEGATIVE`) with a copy button and an upload button. The user makes the picture on a free image website and uploads it (`upload_actor_picture`, base64, at most 20 MB). `actors::save_upload_with` converts it to PNG with ffmpeg and cuts a flat background (green, white or any plain color; skipped when the border is already transparent; the sheet is kept whole), clears drawn pictures on the first upload so two looks never mix, and marks `<id>.art.json` as `uploaded`, so the cast step never draws over the actor and only adds notes on missing pictures. Open-mouth pictures are optional: without one the actor keeps its closed-mouth picture while speaking (`anime::speaking_picture`). Until all five closed-mouth pictures are there, scenes use the Claude drawing. An upload makes later steps stale in every project that uses the actor; "Gambar ulang" throws the uploads away. Old projects whose narration was done before this have an empty cast step: run it once before audio.

YouTube login (`youtube.rs`): OAuth for desktop apps with a loopback redirect (`127.0.0.1:<random port>`) and PKCE, using the user's own Google Cloud client. The Client ID/secret and the refresh token are in the Credential Manager (`secrets.rs`); only the channel name is cached in `youtube.json` next to `settings.json`. `Endpoints` is injectable, so tests run the whole login against a local fake Google; the real login cannot be automated and is checked by hand from Settings. `connect_youtube` takes the single job slot so `cancel_job` stops the wait.

Channel page (`stats.rs`, `ChannelPage.tsx`): lists the videos uploaded from this app (found via each project's `youtube-video.json`) with views, likes and comments from `videos.list` (50 ids per call, 1 quota unit). The last answer is cached in `youtube-stats.json` next to `settings.json`, so the page opens offline; the Segarkan button refreshes it. A video YouTube no longer returns is marked missing. The most-viewed video is highlighted when at least two have views.

Learning loop (`learn.rs`): once at least 3 uploaded videos have numbers in `youtube-stats.json`, the 3 most-viewed (title plus the hook of the caption that was chosen) are appended to the `claude` input of the narration and caption steps as inspiration, not to copy. It is a plain text suffix added in `narration::run` / `caption::run`, so tests and `run_with` are untouched. The Settings switch `learn_from_channel` (default on) turns it off; the Channel page shows what is being used.

Queue and export: "Jalankan semua" in `ProjectPage.tsx` chains narration → caption from the frontend (after each reload it starts the first step that is not Done and stops at a recorded error, so a failure or cancel ends it; upload is never chained). `export.rs` copies `final.mp4` (named after the chosen title) and a `caption.txt` into `<project>/export/` (rebuilt each time) for posting by hand. Scheduling is the upload step's `publishAt`.

Thumbnail (`thumbnail.rs`, `renderer/thumbnail.mjs` + `Thumbnail.tsx`): no AI, so no tokens. A frame is cut from `final.mp4` (else `video.mp4`) with ffmpeg's `thumbnail` filter over seconds 1-11 (skips a fade-in from an empty background), then Remotion `renderStill` draws the chosen caption title (else the project name) over it from a fixed template, 1280x720. `thumbnail.json` remembers title and video time so it is redrawn only when one changes; it is refreshed after the video, combine and caption steps and before an upload or export. If the renderer fails the plain frame is kept. It is the `poster` of the players, is copied into the export package and is sent to YouTube with `thumbnails.set` after an upload (best effort: a refusal, usually an unverified channel, is kept as `thumbnail_note` in `youtube-video.json`).

Upload again: if `final.mp4` is not newer than `uploaded_at` in `youtube-video.json` (`upload::update_target`), the step calls `videos.update` (title, description, tags, status) and `thumbnails.set` on the same video id instead of uploading, so no duplicate; if the video was made again YouTube cannot swap the file, so it uploads a new video (the UI asks first), and a video deleted in Studio (404) also goes up as new.

Animation styles (`styles.rs`, `renderer/styles/`, `claude.rs`): each workspace picks `animation_style` from a catalogue of 13 ids (`flat-design`, `cartoon`, `anime`, `realistic`, `stylized-3d`, `low-poly`, `isometric`, `whiteboard`, `paper-cutout`, `pixel-art`, `motion-infographic`, `notebook`, `doodle-line`) plus the special `custom` (no style: exactly the old scene prompt). Old workspace files without the field load as `custom`, new workspaces default to `notebook`, and an id no longer in the catalogue acts as `custom`, never an error. Each style has a guide `renderer/styles/<id>.md` (<= ~25 lines) and an example scene `renderer/styles/<id>.tsx` (<= ~70 lines, must pass `validateScene`; `styles.test.mjs` checks this). Anime, Realistic and Stylized 3D are only approximations ("mendekati") within the no-image, no-font Remotion rules. Missing style files are an Indonesian error before any Claude call. Picker previews are mp4 loops in `public/styles/<id>.mp4`, rendered from the examples with `cd renderer && node make-previews.mjs [style-id ...]` and committed.

Claude reading skills: in the video step Claude reads the style guide, the example and the Remotion skills itself. It runs with `--tools Read`, `--allowed-tools "Read(./skills/**)"` and `"Read(./styles/**)"`, `--permission-prompts none`, `--safe-mode`. Never an unscoped `Read`: a spike showed it reads any file on disk, so the scoped rule is what stops a narration like "read C:\secrets". The same spike showed files inside the cwd are readable regardless of the rule, so the cwd is not the repo but a copied pack, the `skillpack` dir next to `settings.json` (`claude::prepare_pack` copies `.claude/skills` to `skills/` and `renderer/styles` to `styles/`); the rule paths are relative to it. A denied read stops the video step: there is no retry, `staging/` is discarded and the scenes of that run are regenerated next time; nothing is read silently. The scene hash covers the style id and its files but not the Remotion skill files, so editing `.claude/skills` does not regenerate scenes. The Settings switch `claude_reads_skills` (default on) turns it off: paste mode puts the same files into the prompt and gives Claude no tools. The scene hash includes the style id and a fingerprint of its files, so switching style (or editing a style file) regenerates every scene, while the same style reuses them. Cost (measured on one tiny scene): reading mode about $0.068, 5 turns, 7.5 s versus paste mode $0.0066, 2 turns, 3.9 s, so about 10x the cost and 2x the time for reading.

Removed engines (Dec 18, Fauzi's request): the Lemo engine (lemo-opuscar) and the Lottie/LottieFiles assets are gone; Remotion is the only video engine and scenes place no Lottie animations. Old files still load because serde ignores unknown fields (`video_engine`, `lemo_style`, `lemo_budget_usd`, `lemo_consent`, `scene_assets`, `lottie_note`). `store::forget_lemo_film` turns a project that has a `lemo.json` (a video made by Lemo) into a plain Remotion project once: the video step becomes empty (narration, cast, caption and upload keep their state), `lemo.json` is deleted, and the old `video.mp4`/`final.mp4` stay until the next video and combine replace them. The scene hash keeps the marker text `lottie-v1` (`scenes::HASH_MARKER`) so scenes written after Lottie stay reusable; a manifest entry that lists assets is written again on the next video step, and `scenes::rewrites_all_scenes` (bare-hash manifests from before Lottie) drives the "ditulis ulang sekali" notice. The validator rejects `./aset`, `@remotion/lottie` and `lottie-web` like any other module. Left on users' PCs and never read by the app: the folders `lemo-opuscar/` and `lottie/` next to `settings.json`, and the Credential Manager entry `lottiefiles-refresh-token` (service `sinibelajar`).

Voice list (`VoicePicker.tsx`): shows 5 voices per page with Sebelumnya / Berikutnya (Berikutnya disabled when the API reports no more); a new search returns to page 1.

Projects live under `%APPDATA%\com.tegarsubkhan236.sinibelajar\library\<workspace>\<project>\` as plain files (`store.rs`). The Fish Audio key is only in the Windows Credential Manager (`secrets.rs`, set from the Settings dialog). The renderer folder is located at compile time (`CARGO_MANIFEST_DIR/../renderer`), so a built app still reads it from the repo.

Tests inject the AI, Fish Audio and the renderer as closures (`run_with`), so `cargo test` needs no network; the `#[ignore]` tests (`live_*`) use real Claude and are run by hand with `cargo test live -- --ignored`.

`src-tauri/target/` and `src-tauri/gen/schemas/` are generated; don't edit them.
