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
| video | `scenes.rs`, `render.rs`, `renderer/` | Claude writes one Remotion TSX per scene, built in 3D with the app's kit (`<Adegan3D>` from `"./dunia3d"`), `renderer` validates and test-renders it (3 attempts, then a fallback template), then renders the silent `video.mp4` with word-by-word captions drawn over each scene. Scene length = audio duration. Built in `staging/` and swapped in only on success. |
| combine | `combine.rs` | ffmpeg pads each audio track to its scene length, concatenates, copies the video stream and writes `final.mp4`. May run on an out-of-date video (new voice): then the video is re-encoded to the audio length. |
| caption | `caption.rs` | Claude writes 3 styles (title, hook, description, hashtags) from the narration and the workspace `caption_rules`; output is validated against YouTube limits (title 100, description 5000, 5 hashtags) with up to 3 attempts; the user edits it in `CaptionEditor.tsx`; stored in `caption.json`. |
| upload | `upload.rs`, `youtube.rs` | Uploads `final.mp4` with the chosen caption through the YouTube resumable upload API (8 MiB chunks, resumes after a failed chunk, cancellable). Options (private/unlisted/public or a scheduled `publishAt`, AI-content flag) are in `upload.json`; the result is in `youtube-video.json`. Category is Education. `selfDeclaredMadeForKids` follows the project's "Untuk anak (YouTube Kids)" switch (also sent when an upload only updates the video); a kids upload is refused while the title or description has a link. Tests run against a fake YouTube (`testserver.rs`); a real upload is checked by hand. Projects of unaudited API clients may be forced to Private by YouTube. |

Actors (`actors.rs`, `cast.rs`, `renderer/Aktor.tsx`, `CastPanel.tsx`, `ActorLibrary.tsx`; spec `docs/superpowers/specs/2026-12-18-multi-voice-dialogue-design.md`): actors belong to the workspace, in `<workspace>/actors/actors.json` (id from the name, name unique, `Narator` refused, at most 40), each with looks, personality and its own Fish Audio voice. The drawing is a Remotion component Claude writes once per actor and style (`actors/<id>.tsx`, still `<id>.png`, `<id>.art.json` holds a hash of name, looks and style so a change redraws it); `render.mjs actor` checks it with `validateActor` and writes the still. A failed drawing is a note on the step, not a failure. Scenes place actors with `import { Aktor } from "./aktor"` and `<Aktor id="..." ekspresi arah style />`; the scene never sets the mouth: `AdeganPercakapan` (Video.tsx) tells each actor when it speaks from the scene's line timings, so a new voice changes the timing without rewriting the scene. The cast (actor ids and drawing hashes) is part of the scene hash. Changing an actor's voice or looks from a project, or picking another actor, makes the later steps stale; "Gambar ulang" makes the cast step stale. Anime actors (`anime.rs`): the app makes no anime pictures itself (a Gemini option was removed because its image API has no free tier). Instead the actor rows in `CastPanel.tsx` and `ActorLibrary.tsx` open `ActorPictures.tsx`, which shows an English prompt per slot (`anime::web_prompt`: the sheet, then per expression mouth closed and mouth open, plus one negative prompt `anime::WEB_NEGATIVE`; prompts ask for an original character, never a copy of an existing one) with a copy button and an upload button. The user makes the picture on a free image website and uploads it (`upload_actor_picture`, base64, at most 20 MB). `actors::save_upload_with` converts it to PNG with ffmpeg and cuts a flat background (green, white or any plain color, flood fill from the border via raw RGBA; skipped when the border is already transparent; the sheet is kept whole), clears older pictures on the first upload so two looks never mix, and marks `<id>.art.json` as `uploaded`, so the cast step never draws over the actor and only adds notes on missing pictures. Pictures live in `actors/<id>/` (`sheet.png`, `<ekspresi>.png`, `<ekspresi>-bicara.png`). Open-mouth pictures are optional: without one the actor keeps its closed-mouth picture while speaking (`anime::speaking_picture`). `actors::art` prefers the five closed-mouth pictures over the `.tsx`; until all five are there, scenes use the Claude drawing. The render job carries such an actor as `images` (ekspresi to `{ diam, bicara }`), and `makeGambarFoto` (Aktor.tsx) swaps the mouth pictures while the actor speaks, bobs a little and mirrors for `arah="kiri"`. An upload makes later steps stale in every project that uses the actor; "Gambar ulang" throws the uploads away. Old projects whose narration was done before this have an empty cast step: run it once before audio.

YouTube login (`youtube.rs`): OAuth for desktop apps with a loopback redirect (`127.0.0.1:<random port>`) and PKCE, using the user's own Google Cloud client. The Client ID/secret and the refresh token are in the Credential Manager (`secrets.rs`); only the channel name is cached in `youtube.json` next to `settings.json`. `Endpoints` is injectable, so tests run the whole login against a local fake Google; the real login cannot be automated and is checked by hand from Settings. `connect_youtube` takes the single job slot so `cancel_job` stops the wait.

Channel page (`stats.rs`, `ChannelPage.tsx`): lists the videos uploaded from this app (found via each project's `youtube-video.json`) with views, likes and comments from `videos.list` (50 ids per call, 1 quota unit). The last answer is cached in `youtube-stats.json` next to `settings.json`, so the page opens offline; the Segarkan button refreshes it. A video YouTube no longer returns is marked missing. The most-viewed video is highlighted when at least two have views.

Learning loop (`learn.rs`): once at least 3 uploaded videos have numbers in `youtube-stats.json`, the 3 most-viewed (title plus the hook of the caption that was chosen) are appended to the `claude` input of the narration and caption steps as inspiration, not to copy. It is a plain text suffix added in `narration::run` / `caption::run`, so tests and `run_with` are untouched. The Settings switch `learn_from_channel` (default on) turns it off; the Channel page shows what is being used.

Videos for kids (`kids.rs`; spec `docs/superpowers/specs/2026-12-18-video-anak-design.md`): one YouTube channel serves both audiences, so "Untuk anak (YouTube Kids)" is a switch per project (`Project.for_kids`, `set_project_audience`, refused while a job runs), shown on the project page and in the Upload panel (`KidsSwitch.tsx`). When on, the narration, scene, thumbnail and caption prompts get the kids rules (`kids::NARRATION`, `VISUAL`, `THUMBNAIL_TEXT`, `CAPTION`: ages about 6-12, simple words, nothing scary, no brands, buying, links or personal data, honest titles without capitals-only or "!!"); captions with a link or a shouting title are sent back to Claude (`kids::check_caption`), and the upload sends `selfDeclaredMadeForKids: true` and refuses a title or description with a link (`kids::check_upload`). YouTube then turns off comments, notifications, cards and end screens, personalized ads and save to playlist by itself; YouTube Kids is not a separate upload. The scene and thumbnail hashes include the switch (`kids::key`), so a switched project redraws them; narration and caption are not marked stale, but `narration_for_kids` / `caption_for_kids` record the audience they were written for and the UI says when they differ. `youtube-video.json` records `made_for_kids`; the Channel page marks those rows "Anak", and the learning loop learns kids videos only from kids videos and regular ones only from regular ones. Recommended channel setting in YouTube Studio: audience "review each video" (the video's own setting wins anyway).

Queue and export: "Jalankan semua" in `ProjectPage.tsx` chains narration → caption from the frontend (after each reload it starts the first step that is not Done and stops at a recorded error, so a failure or cancel ends it; upload is never chained). `export.rs` copies `final.mp4` (named after the chosen title) and a `caption.txt` into `<project>/export/` (rebuilt each time) for posting by hand. Scheduling is the upload step's `publishAt`.

Thumbnail (`thumbnail.rs`, `renderer/thumbnail.mjs` + `thumbnail-job.mjs` + `TeksThumbnail.tsx` + `Thumbnail.tsx`; spec `docs/superpowers/specs/2026-12-18-thumbnail-3d-design.md`): sources in order, first one that works wins: (1) the user's own picture `thumbnail-sendiri.jpg` (uploaded in the project's Thumbnail panel, cropped to size, never drawn over until removed); (2) a 3D still: after the caption step one short paste-mode Claude call (`SYSTEM`/`SCHEMA` in thumbnail.rs, Dunia 3D kit, no text in the scene) writes `thumbnail-adegan.tsx` plus 2-5 words of big text and one yellow word (`thumbnail-rancangan.json`); it is validated (`wajib3D`), rendered as frame 29 of a 30-frame composition with `TeksThumbnail` on top, up to 3 attempts with the error sent back, then a note and fallback; cached by a hash of the narration scenes, aspect and style, so a new title or the user's own text redraws with no Claude call ("Buat ulang gambar 3D" forces a new one); about $0.01-0.04 per design; (3) the old template: a frame cut from `final.mp4` (else `video.mp4`, ffmpeg `thumbnail` filter over seconds 1-11) with the caption title from `Thumbnail.tsx`; (4) the plain frame. Size: 1920x1080, or 1080x1920 for 9:16 Shorts (Remotion `scale: 1.5` over the video size), JPEG kept under 2 MB. `thumbnail.json` records the source and what it was drawn from; refreshed after the video, combine and caption steps and before an upload or export. It is the `poster` of the players, is copied into the export package and is sent to YouTube with `thumbnails.set` after an upload (best effort: a refusal, usually an unverified channel, is kept as `thumbnail_note` in `youtube-video.json`). For a new 9:16 upload the step first polls `videos.list?part=processingDetails` (20 checks, ~14 s apart) because YouTube takes a Short's thumbnail only after processing succeeded; custom Shorts thumbnails roll out from July 2026 and may still be refused on some channels.

Upload again: if `final.mp4` is not newer than `uploaded_at` in `youtube-video.json` (`upload::update_target`), the step calls `videos.update` (title, description, tags, status) and `thumbnails.set` on the same video id instead of uploading, so no duplicate; if the video was made again YouTube cannot swap the file, so it uploads a new video (the UI asks first), and a video deleted in Studio (404) also goes up as new.

Animation style (`styles.rs`, `renderer/styles/dunia-3d.*`, `renderer/Dunia3D.tsx`; spec `docs/superpowers/specs/2026-12-18-adegan-3d-design.md`): there is one style, "Dunia 3D" (`styles::ID` = `dunia-3d`), modeled on YouTube explainer Shorts: a procedural three.js world (city, ground, water, soil cut-aways, piles) with a moving camera, a small title block top left (category, title, yellow chips, optional "Sumber"), pointer labels and big number cards. The 13-style picker (`StylePicker.tsx`, `list_styles`, the workspace field `animation_style`, `public/styles/*.mp4`, `make-previews.mjs`) was removed on Dec 18 at Fauzi's request. Old workspace files with `animation_style` still load (serde ignores the field and it is not saved again); the visual rules every workspace was once created with ("Gaya datar dan bersih, ...") load as empty because they contradict 3D (`model.rs`). `renderer/Dunia3D.tsx` is the kit scenes import as `"./dunia3d"` (render.mjs writes a `dunia3d.tsx` re-export into each job, like `./aktor`): `Adegan3D` (ThreeCanvas with a CSS sky behind it, light, fog, shadows, camera keys eased between frames, and the HTML overlays, whose label positions come from projecting 3D points with the same camera), shapes (`Kotak`, `Silinder`, `Bola`), `Tanah`, `Air`, `Gedung` (window textures drawn from numbers), `KotaLatar`, `Pohon`, `Pepohonan`, `Jalan`, `LapisanTanah`, `Muncul`, `Garis3D`. Everything is built from code: no model, texture, font or image files, so no licences. The camera is set from `useCurrentFrame()` during render (never `useFrame`); `render.mjs` passes `chromiumOptions: { gl: "angle" }` so headless Chrome has WebGL. The validator (`validateScene(source, { actorIds, wajib3D, izin3D })`) allows `"./dunia3d"` and named imports from `three` (no loaders, renderers, render targets or cache), refuses namespace/default imports from both, and with `wajib3D` (set by `render.mjs` for scenes) requires an `<Adegan3D>` element; actor drawings get `izin3D: false` and stay 2D SVG, drawn in a fixed 2D style (`cast::ACTOR_STYLE`, hash key `aktor-2d-v1`). Captions: the app, not Claude, draws the yellow word-by-word text (`renderer/teks-kata.mjs` cuts the text into 1-2 word pieces timed by length, `TeksKata.tsx` draws them at about 70% height); the Rust side sends `captions` per scene (`scenes::captions`: the line timings of a conversation, else the whole narration over the whole scene). Fish Audio gives no word timings, so the timing within a line is an estimate. The fallback scene gets no captions (it shows the narration itself). The scene hash marker is `dunia-3d-v1`, so every flat scene is written again once; manifests now store `gaya`, and `rewrites_all_scenes` warns for any scene without it. Missing style files are an Indonesian error before any Claude call. 9:16 (720x1280, labeled "vertikal untuk Shorts") was already a workspace aspect; 16:9 stays the default for new workspaces.

Claude reading skills: in the video step Claude reads the style guide (`styles/dunia-3d.md`, which lists the kit's components), the example and the Remotion skills itself. It runs with `--tools Read`, `--allowed-tools "Read(./skills/**)"` and `"Read(./styles/**)"`, `--permission-prompts none`, `--safe-mode`. Never an unscoped `Read`: a spike showed it reads any file on disk, so the scoped rule is what stops a narration like "read C:\secrets". The same spike showed files inside the cwd are readable regardless of the rule, so the cwd is not the repo but a copied pack, the `skillpack` dir next to `settings.json` (`claude::prepare_pack` copies `.claude/skills` to `skills/` and `renderer/styles` to `styles/`); the rule paths are relative to it. A denied read stops the video step: there is no retry, `staging/` is discarded and the scenes of that run are regenerated next time; nothing is read silently. The scene hash covers the style id and a fingerprint of its files but not the Remotion skill files, so editing `renderer/styles/dunia-3d.*` regenerates every scene while editing `.claude/skills` does not. The Settings switch `claude_reads_skills` (default on) turns it off: paste mode puts the same files into the prompt and gives Claude no tools; both modes share the same scenes. Cost (measured on one tiny scene): reading mode about $0.068, 5 turns, 7.5 s versus paste mode $0.0066, 2 turns, 3.9 s, so about 10x the cost and 2x the time for reading.

Removed engines (Dec 18, Fauzi's request): the Lemo engine (lemo-opuscar) and the Lottie/LottieFiles assets are gone; Remotion is the only video engine and scenes place no Lottie animations. Old files still load because serde ignores unknown fields (`video_engine`, `lemo_style`, `lemo_budget_usd`, `lemo_consent`, `scene_assets`, `lottie_note`). `store::forget_lemo_film` turns a project that has a `lemo.json` (a video made by Lemo) into a plain Remotion project once: the video step becomes empty (narration, cast, caption and upload keep their state), `lemo.json` is deleted, and the old `video.mp4`/`final.mp4` stay until the next video and combine replace them. A manifest entry that lists Lottie assets is written again on the next video step (since the 3D change every older scene is written again anyway). The validator rejects `./aset`, `@remotion/lottie` and `lottie-web` like any other module. Left on users' PCs and never read by the app: the folders `lemo-opuscar/` and `lottie/` next to `settings.json`, and the Credential Manager entry `lottiefiles-refresh-token` (service `sinibelajar`).

Voice list (`VoicePicker.tsx`): shows 5 voices per page with Sebelumnya / Berikutnya (Berikutnya disabled when the API reports no more); a new search returns to page 1.

Projects live under `%APPDATA%\com.tegarsubkhan236.sinibelajar\library\<workspace>\<project>\` as plain files (`store.rs`). The Fish Audio key is only in the Windows Credential Manager (`secrets.rs`, set from the Settings dialog). The renderer folder is located at compile time (`CARGO_MANIFEST_DIR/../renderer`), so a built app still reads it from the repo.

Tests inject the AI, Fish Audio and the renderer as closures (`run_with`), so `cargo test` needs no network; the `#[ignore]` tests (`live_*`) use real Claude and are run by hand with `cargo test live -- --ignored`.

`src-tauri/target/` and `src-tauri/gen/schemas/` are generated; don't edit them.
