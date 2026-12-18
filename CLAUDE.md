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

Actors (`actors.rs`, `cast.rs`, `renderer/Aktor.tsx`, `CastPanel.tsx`, `ActorLibrary.tsx`; spec `docs/superpowers/specs/2026-12-18-multi-voice-dialogue-design.md`): actors belong to the workspace, in `<workspace>/actors/actors.json` (id from the name, name unique, `Narator` refused, at most 40), each with looks, personality and its own Fish Audio voice. The drawing is a Remotion component Claude writes once per actor and style (`actors/<id>.tsx`, still `<id>.png`, `<id>.art.json` holds a hash of name, looks and style so a change redraws it); `render.mjs actor` checks it with `validateActor` and writes the still. A failed drawing is a note on the step, not a failure. Scenes place actors with `import { Aktor } from "./aktor"` and `<Aktor id="..." ekspresi arah style />`; the scene never sets the mouth: `AdeganPercakapan` (Video.tsx) tells each actor when it speaks from the scene's line timings, so a new voice changes the timing without rewriting the scene. The cast (actor ids and drawing hashes) is part of the scene hash. Changing an actor's voice or looks from a project, or picking another actor, makes the later steps stale; "Gambar ulang" makes the cast step stale. Anime actors (`anime.rs`): the app makes no anime pictures itself (a Gemini option was removed because its image API has no free tier). Instead the actor rows in `CastPanel.tsx` and `ActorLibrary.tsx` open `ActorPictures.tsx`, which shows an English prompt per slot (`anime::web_prompt`: the sheet, then per expression mouth closed and mouth open, plus one negative prompt `anime::WEB_NEGATIVE`; prompts ask for an original character, never a copy of an existing one) with a copy button and an upload button. The user makes the picture on a free image website and uploads it (`upload_actor_picture`, base64, at most 20 MB). `actors::save_upload_with` converts it to PNG with ffmpeg and cuts a flat background (green, white or any plain color, flood fill from the border via raw RGBA; skipped when the border is already transparent; the sheet is kept whole), clears older pictures on the first upload so two looks never mix, and marks `<id>.art.json` as `uploaded`, so the cast step never draws over the actor and only adds notes on missing pictures. Pictures live in `actors/<id>/` (`sheet.png`, `<ekspresi>.png`, `<ekspresi>-bicara.png`). Open-mouth pictures are optional: without one the actor keeps its closed-mouth picture while speaking (`anime::speaking_picture`). `actors::art` prefers the five closed-mouth pictures over the `.tsx`; until all five are there, scenes use the Claude drawing. The render job carries such an actor as `images` (ekspresi to `{ diam, bicara }`), and `makeGambarFoto` (Aktor.tsx) swaps the mouth pictures while the actor speaks, bobs a little and mirrors for `arah="kiri"`. An upload makes later steps stale in every project that uses the actor; "Gambar ulang" throws the uploads away. Lemo gets the actors' names and looks in its brief (character sheet, same look in every scene). Old projects whose narration was done before this have an empty cast step: run it once before audio.

YouTube login (`youtube.rs`): OAuth for desktop apps with a loopback redirect (`127.0.0.1:<random port>`) and PKCE, using the user's own Google Cloud client. The Client ID/secret and the refresh token are in the Credential Manager (`secrets.rs`); only the channel name is cached in `youtube.json` next to `settings.json`. `Endpoints` is injectable, so tests run the whole login against a local fake Google; the real login cannot be automated and is checked by hand from Settings. `connect_youtube` takes the single job slot so `cancel_job` stops the wait.

Channel page (`stats.rs`, `ChannelPage.tsx`): lists the videos uploaded from this app (found via each project's `youtube-video.json`) with views, likes and comments from `videos.list` (50 ids per call, 1 quota unit). The last answer is cached in `youtube-stats.json` next to `settings.json`, so the page opens offline; the Segarkan button refreshes it. A video YouTube no longer returns is marked missing. The most-viewed video is highlighted when at least two have views.

Learning loop (`learn.rs`): once at least 3 uploaded videos have numbers in `youtube-stats.json`, the 3 most-viewed (title plus the hook of the caption that was chosen) are appended to the `claude` input of the narration and caption steps as inspiration, not to copy. It is a plain text suffix added in `narration::run` / `caption::run`, so tests and `run_with` are untouched. The Settings switch `learn_from_channel` (default on) turns it off; the Channel page shows what is being used.

Queue and export: "Jalankan semua" in `ProjectPage.tsx` chains narration → caption from the frontend (after each reload it starts the first step that is not Done and stops at a recorded error, so a failure or cancel ends it; upload is never chained). `export.rs` copies `final.mp4` (named after the chosen title) and a `caption.txt` into `<project>/export/` (rebuilt each time) for posting by hand. Scheduling is the upload step's `publishAt`.

Thumbnail (`thumbnail.rs`, `renderer/thumbnail.mjs` + `Thumbnail.tsx`): no AI, so no tokens. A frame is cut from `final.mp4` (else `video.mp4`) with ffmpeg's `thumbnail` filter over seconds 1-11 (skips a fade-in from an empty background), then Remotion `renderStill` draws the chosen caption title (else the project name) over it from a fixed template, 1280x720. `thumbnail.json` remembers title and video time so it is redrawn only when one changes; it is refreshed after the video, combine and caption steps and before an upload or export. If the renderer fails the plain frame is kept. It is the `poster` of the players, is copied into the export package and is sent to YouTube with `thumbnails.set` after an upload (best effort: a refusal, usually an unverified channel, is kept as `thumbnail_note` in `youtube-video.json`).

Upload again: if `final.mp4` is not newer than `uploaded_at` in `youtube-video.json` (`upload::update_target`), the step calls `videos.update` (title, description, tags, status) and `thumbnails.set` on the same video id instead of uploading, so no duplicate; if the video was made again YouTube cannot swap the file, so it uploads a new video (the UI asks first), and a video deleted in Studio (404) also goes up as new.

Animation styles (`styles.rs`, `renderer/styles/`, `claude.rs`): each workspace picks `animation_style` from a catalogue of 13 ids (`flat-design`, `cartoon`, `anime`, `realistic`, `stylized-3d`, `low-poly`, `isometric`, `whiteboard`, `paper-cutout`, `pixel-art`, `motion-infographic`, `notebook`, `doodle-line`) plus the special `custom` (no style: exactly the old scene prompt). Old workspace files without the field load as `custom`, new workspaces default to `notebook`, and an id no longer in the catalogue acts as `custom`, never an error. Each style has a guide `renderer/styles/<id>.md` (<= ~25 lines) and an example scene `renderer/styles/<id>.tsx` (<= ~70 lines, must pass `validateScene`; `styles.test.mjs` checks this). Anime, Realistic and Stylized 3D are only approximations ("mendekati") within the no-image, no-font Remotion rules. Missing style files are an Indonesian error before any Claude call. Picker previews are mp4 loops in `public/styles/<id>.mp4`, rendered from the examples with `cd renderer && node make-previews.mjs [style-id ...]` and committed.

Claude reading skills: in the video step Claude reads the style guide, the example and the Remotion skills itself. It runs with `--tools Read`, `--allowed-tools "Read(./skills/**)"` and `"Read(./styles/**)"`, `--permission-prompts none`, `--safe-mode`. Never an unscoped `Read`: a spike showed it reads any file on disk, so the scoped rule is what stops a narration like "read C:\secrets". The same spike showed files inside the cwd are readable regardless of the rule, so the cwd is not the repo but a copied pack, the `skillpack` dir next to `settings.json` (`claude::prepare_pack` copies `.claude/skills` to `skills/` and `renderer/styles` to `styles/`); the rule paths are relative to it. A denied read stops the video step: there is no retry, `staging/` is discarded and the scenes of that run are regenerated next time; nothing is read silently. The scene hash covers the style id and its files but not the Remotion skill files, so editing `.claude/skills` does not regenerate scenes. The Settings switch `claude_reads_skills` (default on) turns it off: paste mode puts the same files into the prompt and gives Claude no tools. The scene hash includes the style id and a fingerprint of its files, so switching style (or editing a style file) regenerates every scene, while the same style reuses them. Cost (measured on one tiny scene): reading mode about $0.068, 5 turns, 7.5 s versus paste mode $0.0066, 2 turns, 3.9 s, so about 10x the cost and 2x the time for reading.

Lottie assets (`lottie.rs`, `lottie_auto.rs`, `lottiefiles.rs`, `renderer/Aset.tsx`; spec `docs/superpowers/specs/2026-12-16-lottie-assets-design.md`): Remotion scenes always may place Lottie animations through `import { Aset } from "./aset"` and `<Aset id="..." />` (no on/off switch). The library is `lottie/` next to `settings.json` (`library.json` + `files/<id>.json`, id = first 12 hex of the sha256). `lottie::check` refuses files over 3 MB, `.lottie` zips, expressions, external images or fonts, and animations over 10 minutes. Per video, one Claude call picks English search words per scene (cached in `lottie-keywords.json`, keyed by the narration); `lottie_auto::Auto` offers each scene a catalogue of matching library assets (at most 40) and, when LottieFiles is connected, searches and downloads more (at most 8 searches and 24 downloads per video, 3 new per scene). Nothing about Lottie ever fails the video: problems become `Project.lottie_note`. The validator only accepts asset ids from the scene's catalogue, as literals. The scene manifest stores the ids and sha256 of the assets each scene used; a scene is reused only while they are unchanged, and the hash marker `lottie-v1` makes old projects rewrite all scenes once (`scenes::written_before_lottie` drives the warning). LottieFiles is reached only through its official MCP server (`https://mcp.lottiefiles.com/mcp`) with the user's own account (OAuth 2.1 + PKCE, loopback redirect, dynamic client registration, rotating refresh token in the Credential Manager, `lottiefiles.json` holds client id and token endpoint). The app sends exactly one read-only GraphQL document (`lottiefiles::SEARCH_DOCUMENT`) through the `graphql_execute` tool and downloads only from `*.lottiefiles.com` and `lottie.host`. Never use the undocumented `graphql.lottiefiles.com` endpoint or scrape the site. **Not yet checked against the real server** (no account here): the tool's argument names and the search document are guesses to confirm with `cargo test live_lottiefiles -- --ignored` after connecting (plan Task 1). The export package gets `aset-lisensi.txt` listing the animations used and their licences.

Lemo mode (`lemo.rs`, `lemo_prompt.rs`, `lemo_run.rs`, `lemo_conform.rs`): a workspace can set `video_engine = "lemo"` (default `remotion`; only the exact value `lemo` counts, see `Workspace::uses_lemo`) and a `lemo_style` slug. Then the video step does not use the Remotion pipeline: Claude Code writes real canvas/WebGL animation inside the [lemo-opuscar](https://github.com/lemomo-ai/lemo-opuscar) library, renders it with a headless browser and mixes it with our own audio. The spike (2026-12-16, 20 s Indonesian whiteboard film with its own Edge-TTS narration) looked much better than the SVG/CSS Remotion output but took 61 turns, about 13 minutes and $2.26. Narration, audio, caption and upload are unchanged.
- **No voice (Dec 16, Fauzi's request):** a Lemo workspace's projects skip the audio and combine steps (`pipeline::Flow::Voiceless`, from `Workspace::flow()`; `begin_step` refuses those steps with "Mesin Lemo membuat video tanpa suara…", `can_run_for` makes video wait for narration and caption for video). The brief hands Claude no audio: each scene's narration is shown on screen and lasts `lemo::reading_seconds(text)` = words / 2.5 + 1 s, at least 3 s (a calm reading pace, about a narrator's speed). After conform the video step writes `final.mp4` itself (`combine::voiceless_final`: `video.mp4` with the conformed `sfx.wav` as its only sound, else a copy). Caption takes the length from `final.mp4` instead of `audio.json` (left-over audio from a Remotion past is ignored). Remotion's flow is unchanged. The frontend mirrors this with `usedSteps(voiceless)` in `src/lib/pipeline.ts` and shows the two steps as "tidak dipakai".
- **App-owned folder, pinned commit:** the library lives in `lemo-opuscar/` next to `settings.json` (`lemo::home`), fetched on user action from `LEMO_REPO` at the pinned `LEMO_COMMIT` (`439b98af08b04400f8fd8a8dd19cd773c0c96532`, the commit the spike used) with `git fetch --depth 1`, then `sh plugin/skills/lemo-opuscar/scripts/setup.sh deps` with `LEMO_OPUSCAR_HOME`, `PLAYWRIGHT_BROWSERS_PATH`, `UV_CACHE_DIR`, `UV_PYTHON_INSTALL_DIR` all inside that folder. Nothing is installed system-wide. The app never bundles Lemo files (its `*.md` guides are CC BY-NC 4.0). Needs git, sh (Git for Windows), Node >= 20, ffmpeg >= 7, ffprobe, Python >= 3.11 or uv (`lemo::tools`, Indonesian hints). Styles with `needs: image-generation` are hidden.
- **Consent and limits:** Settings has `lemo_consent` (default false; the exact consent text is `LEMO_CONSENT_TEXT` in `LemoSetup.tsx`) and `lemo_budget_usd` (default 10, clamped 1..=50, passed as `--max-budget-usd`). `lemo::check_ready` refuses in this order: no consent, no style, a tool not ok, library/deps missing. The project page asks first (`LemoConfirm.tsx`: style, budget cap, last run, "cannot be paused, only cancelled"). "Jalankan semua" never chains a Lemo video. A run has a wall-clock timeout and is cancellable through `cancel_job` (the process tree is killed).
- **Why Bash is not confined, and what mitigates it:** Lemo needs shell (npm, ffmpeg, a browser), so `claude` runs with `--safe-mode --tools "Bash,Read,Write,Edit,Glob,Grep" --permission-prompts none` and a cwd of the Lemo folder; the OS does not limit what Bash can touch. Mitigations: the prompt confines work to `films/<name>/` and forbids editing `core/` and `styles/`; the run reads the stream-json events and cancels at once on a Write/Edit whose path is outside the film folder (`outside_allowed`, relative paths resolved against the library root; Bash commands are NOT scanned); the budget cap; consent; no secret ever goes into the prompt, film folder or logs (the Lemo run never calls `secrets.rs`). The environment is not wiped (`env_clear` breaks Windows tools and the Claude login).
- **Run and record:** `lemo_run::run_with(launch, req, ctx)` streams events into progress (steps, not live cost), returns `RunRecord` (style, commit, started_at, seconds, cost_usd, turns, ok, error); `lemo::run_video` copies the scene audio into `films/<name>/input/`, runs, always writes `lemo.json` in the project (shown in the UI, also for a failed run), then conforms.
- **Conform rules (`lemo_conform.rs`):** the film must be within `MAX_DRIFT_SECS` (0.6 s) of the narration length, else "Film Lemo tidak sama panjang dengan narasi…" and the video is not replaced. Otherwise ffmpeg scales/pads to the project size at 30 fps and pads or cuts to exactly `expected_frames` (the sum of `scenes::frames`), verified with ffprobe. It writes `video.part.mp4` and swaps to `video.mp4` only on success; the video step then writes `final.mp4` itself (no voice, see below).
- **Tests never call Claude:** `lemo_run` is tested with a fake Node "claude" (success, no final.mp4, budget, outside write, cancel, timeout, progress). The one live test is `#[ignore]`: `cd src-tauri && cargo test lemo_live -- --ignored --nocapture` (needs Lemo installed from Settings; $2 cap, 6 s sine audio). The frontend has no test runner; the Lemo screens were checked with a headless browser against a mocked `invoke`.
- **Measured runs:** spike only (above). Real runs from the app, time and cost: not yet recorded; add them here after the first runs. Not measured: a 3-minute film (expect far above $2.26).

Voice list (`VoicePicker.tsx`): shows 5 voices per page with Sebelumnya / Berikutnya (Berikutnya disabled when the API reports no more); a new search returns to page 1.

Projects live under `%APPDATA%\com.tegarsubkhan236.sinibelajar\library\<workspace>\<project>\` as plain files (`store.rs`). The Fish Audio key is only in the Windows Credential Manager (`secrets.rs`, set from the Settings dialog). The renderer folder is located at compile time (`CARGO_MANIFEST_DIR/../renderer`), so a built app still reads it from the repo.

Tests inject the AI, Fish Audio and the renderer as closures (`run_with`), so `cargo test` needs no network; the `#[ignore]` tests (`live_*`) use real Claude and are run by hand with `cargo test live -- --ignored`.

`src-tauri/target/` and `src-tauri/gen/schemas/` are generated; don't edit them.
