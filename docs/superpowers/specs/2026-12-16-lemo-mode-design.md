# Lemo mode: cinematic video engine (design)

Date: 2026-12-16. Status: draft for the user's approval (nothing built yet). Evidence: a spike run on 2026-12-16 (see "What the spike showed").

## Intent

SiniBelajar's video step has Claude write one Remotion scene per narration scene with only React, SVG and CSS. The user finds the result stiff and wants real animation, "like lemo-opuscar" (https://github.com/lemomo-ai/lemo-opuscar): a library of 99 film styles (a `STYLE.md` plus a demo film each) that a coding agent follows to build a whole film in code (canvas, WebGL, Three.js, procedural drawing), render frame by frame with a headless browser and mix with ffmpeg.

This change adds **Lemo mode**: a second video engine, chosen per workspace, that replaces only the **video step**. Narration, Fish Audio voice, combine, caption, thumbnail and upload stay as they are. The user keeps the voice they picked, the narration rules and the YouTube flow; only the pictures get cinematic.

## Goals

- A workspace can choose its video engine: "Cepat" (the current Remotion engine, unchanged default) or "Sinematik (Lemo)".
- In Lemo mode the video step hands Claude the narration text and the real audio files (with their durations) and asks it, following Lemo's guides and the chosen Lemo style, to build a silent film whose length equals the narration and whose visuals match each scene's sentence.
- The film is conformed (size, frame rate, exact frame count) so the existing combine step works unchanged.
- The user sees the real cost before starting (time and Claude usage), a hard budget cap, live phase progress, and can cancel.
- Everything Lemo installs lives in an app-owned folder; nothing is installed system-wide.

## Non-goals

- Lemo does not write the narration or the voice in this mode (Lemo's own narration and TTS are not used; Kokoro likely lacks Indonesian). Our narration and Fish voice stay.
- No Lemo music score in the first version (the spike skipped it). Foley sound effects are a later phase.
- No "Jalankan semua" for the Lemo video step: it costs real money and 10+ minutes, so it is always a deliberate click.
- No bundling of Lemo files in this repo (licence, see Constraints). No editing of Lemo's `core/` or `styles/`.
- No scene-by-scene reuse: Lemo builds one film, so any change to narration or audio means a new run (with a confirmation that shows the last run's cost).
- Styles that need an image generator (marked with ✦ in Lemo's list: Manga Panels, Text Flash Cuts, Comic History Cartoon) are hidden.
- No Mac/Linux work (the app is Windows only today).

## Anti-goals (this would be a failure even if it works)

- Claude running commands on the user's computer without the user having understood and accepted it.
- Secrets (Fish key, Google client and refresh token) reaching the Lemo run in any way (environment, prompt, files).
- A surprise bill: a run that exceeds the user's cap, or retries on its own.
- Breaking the Remotion path for existing workspaces and projects.

## Constraints

- **Licence** (read in the Lemo `LICENSE`): code is MIT. Every Markdown file (style guides, `AGENTS.md`, `DIRECTOR.md`, `TECHNIQUE.md`) is CC BY-NC 4.0. "Films you make with the library are yours, commercial films included, and need no credit." An additional permission lets the user and the people working with them read, follow, copy and adapt the docs to make their own films, commercial ones included, but not share or sell the docs or put them in a commercial product or service. Consequence: the app must not ship the Lemo files; it fetches them to the user's own machine from GitHub on the user's action. Anything beyond that needs Lemo's commercial licence (their email is in the LICENSE). This is a reading of the licence text, not legal advice; the user decides.
- **Runtime needs** (Lemo `setup.sh`): Node 20+, ffmpeg 7+, Python 3.11+ or `uv`, git, and a POSIX `sh` (Lemo's scripts are shell scripts; on Windows this is Git for Windows' `sh`). The app only checks and explains; it never installs system software. Node packages, the headless browser and the Python venv go inside the app-owned Lemo folder.
- Claude Code CLI as today. Lemo is built for Claude with high effort; other models are out of scope.
- Output contract with combine: `video.mp4` is silent, H.264, the workspace's size (`Aspect::size`), 30 fps, and exactly `sum(frames(audio_i))` frames (`combine::frames`), because `combine::run` pads each audio track to its scene length and copies the video stream.
- UI text is Indonesian; this document is English like the other specs.
- Never kill processes the app did not start; one job at a time (`jobs.rs`); the existing cancel flow must stop the whole process tree.

## What the spike showed (2026-12-16, Claude Code 2.1.348)

A 20 s Indonesian whiteboard film, own narration (Edge TTS clips: 5.2 s, 7.7 s, 7.4 s), 1280x720 at 30 fps, no music:

- It worked with `claude -p --safe-mode --tools "Bash,Read,Write,Edit,Glob,Grep" --permission-prompts none --effort high --max-budget-usd 10`, the working directory set to a clone of the Lemo repo, and a prompt that starts "Read AGENTS.md in this folder and follow it". The Lemo plugin itself was not needed, so `--safe-mode` stays on.
- Cost and time: 61 turns, $2.26, 13 minutes wall clock (about 1 min treatment, 3 min reading and setup, 7 min page code and still-frame review in three rounds, 25 s render of 608 frames, 7 s mux).
- Quality: hand-written marker strokes, shaded ball, whiteboard texture, camera moves between boards, side-by-side comparison with trails, an Indonesian subtitle, foley synced to the ball. Clearly beyond what the Remotion scenes produce.
- Deviations Claude reported: no speech-to-text check (word-level timing came from silence detection, up to about 0.2 s off); one compound shell command was denied and redone with the edit tool; a temporary patch script landed one folder above the library and Claude deleted it itself. The last one is why the run must be confined (see Security).
- Tested Lemo commit: `439b98af08b04400f8fd8a8dd19cd773c0c96532`.

Not measured: longer films (3 minutes), other styles, the voice tier (Whisper), the real app, a styled film with many characters. Cost and time do not scale linearly; expect a 3-minute film to cost several times the spike and take one to two hours. The first real run must be treated as a measurement (see Testing).

## Approaches considered

1. **Lemo styles only (option A).** Import `STYLE.md` guides into the existing Remotion style catalogue. Cheap, but the engine stays SVG/CSS, so quality barely moves, and the CC BY-NC docs would be pasted into prompts of an app we distribute. Rejected as the answer to "real animation"; may still be added later as extra styles.
2. **Lemo as the whole pipeline (its own narration and TTS, one prompt).** Fewest moving parts, but loses the Fish voice, the Indonesian voice quality, the narration rules, the channel learning loop and the per-scene narration editing, and Kokoro probably cannot speak Indonesian. Rejected.
3. **Lemo as the video engine only, fed with our narration and audio (chosen).** The spike proved Lemo accepts a recording and times its visuals to it. Keeps every other step. The cost is the integration work listed below and a long, expensive, opaque video step.

## Design

### Data model

- `Workspace.video_engine: String`, `"remotion"` (default, `#[serde(default)]` so old files load) or `"lemo"`.
- `Workspace.lemo_style: String`, the Lemo style slug (for example `whiteboard`, `watercolor`), empty when the engine is Remotion. `Workspace.animation_style` and `visual_rules` stay and are ignored by the Lemo engine, except that `visual_rules` is passed to Lemo as extra direction notes.
- `Settings` (in `settings.json`): `lemo_budget_usd: f64` (default 10, clamped 1 to 50) and `lemo_consent: bool` (the user accepted the explanation once). The Lemo library path is fixed by the app, not a setting: `<app data>/lemo-opuscar`.
- Per project, `lemo.json` next to `video.mp4`: `{ style, commit, started_at, finished_at, seconds, cost_usd, turns, status }`, written when a run ends, used for the cost shown before the next run and for the "last run" line in the UI.
- Constant `LEMO_COMMIT` (the tested hash above), `LEMO_REPO` (`https://github.com/lemomo-ai/lemo-opuscar.git`).

### Lemo library (new module `lemo.rs`)

- `lemo_status() -> LemoStatus { tools: Vec<ToolStatus>, library: Missing|Ready|Outdated, deps: bool, sh: Option<path> }`: checks node >= 20, ffmpeg >= 7, git, python >= 3.11 or uv, a POSIX `sh` (Git for Windows), the library folder, the pinned commit, and the `node_modules/.lemo-ok` and `.venv/.lemo-core` markers that Lemo's `setup.sh` writes. Messages are Indonesian and say what to install.
- `install_lemo()` job (uses the single job slot, cancellable): `git clone` of `LEMO_REPO` into the app-owned folder, `git checkout LEMO_COMMIT`, then Lemo's own `sh plugin/skills/lemo-opuscar/scripts/setup.sh deps` with `LEMO_OPUSCAR_HOME`, `PLAYWRIGHT_BROWSERS_PATH` (inside the folder) and, when a portable `uv` is present, `UV_CACHE_DIR` and `UV_PYTHON_INSTALL_DIR` inside the folder. Progress lines are relayed to the UI. About 1 to 3 minutes and several hundred MB.
- The library is pinned: no automatic update. A Settings button "Perbarui Lemo" is a deliberate action that checks out a newer reviewed `LEMO_COMMIT` shipped with an app release. This limits supply-chain exposure, because the files Claude reads are instructions that it executes.
- `list_lemo_styles() -> Vec<LemoStyle { slug, name, name_zh, category, needs_image }>` parsed from `styles/README.md` / each `style.json` (`needs: ["image-generation"]` marks the ✦ styles, which are filtered out).

### Prompt (new `lemo_prompt.rs`, a pure function, unit-tested)

`build_prompt(project, workspace, narration, audio, film_dir, style) -> String`, modelled on the spike prompt: read `AGENTS.md`; non-interactive, no questions; style slug; topic from the project prompt; language; own recording (list of per-scene files, durations and spoken text, back to back, total length); size and fps from `Aspect::size`; no music; foley optional; deliverable path; work only in the film folder; never edit `core/` or `styles/`; no global installs; print a short report with phase times. The workspace `narration_rules` and `visual_rules` appear only as "direction notes", never as instructions that override the guides. No project secret is ever interpolated.

### Run (new `lemo_run.rs`)

- Preconditions (Indonesian error before any spend): audio step Done; `lemo_status` ready; consent given; style chosen and in the catalogue; no other job.
- Folder: `<lemo home>/films/<workspace-id>-<project-id>/` (clone mode, as in the spike). Per-scene audio files are copied into `input/`; the prompt names them. Re-runs reuse the folder so Claude can continue from existing work (the prompt says what exists).
- Process: `claude -p --safe-mode --tools "Bash,Read,Write,Edit,Glob,Grep" --permission-prompts none --no-session-persistence --effort high --max-budget-usd <cap> --output-format stream-json --verbose`, the prompt on stdin, cwd = the Lemo library root, a time limit of 120 minutes. Environment: cleaned. Only PATH-like and Claude's own variables are passed; the app never puts secrets in the environment (Fish and Google secrets live in Credential Manager and are not read for this job).
- Progress: the stream-json lines are parsed (tool-call count, last tool, cost so far) and mapped to phases by files appearing in the film folder: `TREATMENT.md` ("Menulis konsep"), `out/stills/` ("Mencoba tampilan"), `out/mix.wav` or foley ("Membuat suara efek"), frames being rendered ("Merender"), `final.mp4` ("Menyelesaikan"). Fallback is "Claude bekerja (n langkah, $x)". The existing `job-progress` event carries the text and a fraction that only moves forward.
- Cancel: the existing cancel kills the process tree (`process.rs` flow); the film folder stays so the next run can continue.
- The run ends when the CLI exits with `result` success, the film file exists and `ffprobe` passes. Over budget (`subtype` not success), timeout or a missing file is an error with the real reason; the film folder stays; the earlier `video.mp4` stays untouched (same rule as the Remotion step: replace only on success).

### Conform (new `lemo_conform.rs`)

`conform(film, expected_frames, size, out)`: ffprobe the Lemo film; reject if the picture is nothing like the target (size ratio, no video stream, shorter than 50% of the narration); if the duration differs from `expected_frames / 30` by at most 0.6 s, trim or hold the last frame (`tpad`) so the frame count is exact; if more, fail with "Film Lemo tidak sama panjang dengan narasi (X s dari Y s)" and offer a new run. Scale to the workspace size if the page rendered at another size; drop the audio (`-an`); encode H.264, yuv420p, 30 fps. The result replaces `video.mp4` atomically (staging file, then rename, as `render.rs` does), then `pipeline::succeed(Video)`, which marks later steps Stale as usual. `fallback_scenes` is cleared.

### Combine

No change for the picture. A later phase optionally mixes `film/out/sfx_only.wav` (effects without voice, requested in the prompt) under our voice in `combine::ffmpeg_args`; the first version ships silent pictures plus our voice only.

### UI

- **Workspace page** (`WorkspacePage.tsx`): a "Mesin video" radio group above the style picker: "Cepat (Remotion)" and "Sinematik (Lemo)". Choosing Lemo hides the Remotion style picker and shows the Lemo style list (name, category, a "Lihat contoh" link to the Lemo gallery https://lemomo-ai.github.io/lemo-opuscar/) and a notice with the real numbers (about 10 to 60 minutes and several dollars of Claude usage per video, from the spike) and the setup status with an "Pasang Lemo" button. The visual-rules textarea becomes "Catatan arahan visual (opsional)".
- **Settings dialog**: a "Lemo" section: tool status table, Pasang/Perbarui, budget cap, and the consent explanation (see Security) with a checkbox; consent is also asked on the first run, whichever comes first.
- **Project page, video card**: shows the engine; before a Lemo run a confirmation dialog states the style, the cap, the last run's cost and time if any, and that a run cannot be paused, only cancelled; during the run the phase text, elapsed time, running cost and a "Batal" button; after the run, "Terakhir: 13 mnt, $2,26". "Jalankan semua" stops before the video step in Lemo mode and says why.

### Security

This is the sensitive part. In Lemo mode Claude gets an unscoped Bash and file tools. Path rules cannot confine Bash, so the confinement is by process and prompt, not by permission:

- The user must accept a plain explanation once: "Claude akan menjalankan perintah di komputer Anda untuk membuat video ini (memasang paket di folder Lemo, menjalankan browser, ffmpeg, Python). Ia diminta bekerja hanya di folder Lemo, tetapi izin ini tidak dibatasi oleh sistem." No consent, no run.
- Working directory is the Lemo folder; the prompt forbids edits outside the film folder; stdout is scanned for tool calls that name paths outside the app data folder and the project folder, and the run is stopped and flagged in the UI when one appears (best effort, not a guarantee; the limit is stated in the consent text).
- The Lemo files are pinned to a reviewed commit; no `git pull` at run time.
- A budget cap (`--max-budget-usd`) and a time limit bound a runaway; there is no automatic retry.
- Secrets are never in the prompt, the environment or the film folder. The Lemo run does not call the Fish, YouTube or Credential Manager code.
- Only Claude's own subprocess tree is stopped on cancel, by pid.
- Residual risk: a prompt-injected or mistaken command can still do what the user account can do. The consent text says so. If the user declines, Lemo mode stays off and Remotion works as before.

### Existing behaviour that must not change

- Remotion workspaces, projects and the 13 styles; the scoped `Read` runner; the style hash for scene reuse.
- `pipeline::can_run`, stale marking, queue "Jalankan semua" for Remotion workspaces.
- Existing `workspace.json` files without the new fields load as Remotion.

## Phases

1. **Foundation:** `Workspace.video_engine` / `lemo_style`, settings fields, `lemo_status`, `install_lemo`, `list_lemo_styles`, Settings section, pin and checks. No Claude call yet.
2. **Run:** prompt builder, runner with stream parsing, progress, cancel, budget and time limits, the output check; unit tests with a fake `claude` (a script that writes a small ffmpeg-made film and prints stream-json), one `#[ignore]` live test (8 to 10 s film).
3. **Conform and wiring:** `lemo_conform`, atomic `video.mp4` swap, `lemo.json`, pipeline hooks, `video` step branch on `workspace.video_engine`, "Jalankan semua" stop.
4. **UI:** workspace engine switch and Lemo style list, project video card (confirm dialog, phases, cost, cancel), consent flow.
5. **Sound effects (optional):** `sfx_only.wav` in the prompt and mixed in combine.
6. **Docs and measurements:** CLAUDE.md and README, a table of measured runs from real use, the cost note.

Each phase can be reviewed and shipped alone; phase 1 and 2 are testable without spending money except the one live test.

## Testing

- Pure functions: prompt contains the audio list, durations, size, no secrets (test with a sentinel secret in the environment and a workspace that mentions none); conform arithmetic (exact frames for a few durations, rejection thresholds); phase detection from a fake film folder; status parsing for missing tools; style list parsing and ✦ filtering; consent gate; budget clamping; path guards for the film folder name.
- Fake `claude`: a script that obeys the same arguments, writes `final.mp4` made by ffmpeg, prints stream-json, can fail, hang (timeout) or exceed budget; run through the real runner code including cancel and the tree kill.
- Old workspace JSON loads as Remotion; the Remotion video step is byte-for-byte unaffected (existing tests).
- Live, run by hand: `cargo test lemo_live -- --ignored` (8 to 10 s film, about $1) and one full 3-minute project, recorded in the docs with its real time and cost.
- Not testable here and checked by the user: how the film looks, Indonesian text quality, Windows security prompts, the real consent flow.

## Review focus (where this is most likely to hurt a real user)

1. A cancelled or failed run leaves a half-built film folder: the next run must continue or restart cleanly and never publish a partial film as `video.mp4`.
2. The film's length differs from the narration by seconds (word timing, a missing outro): conform must fail loudly rather than desync voice and picture.
3. The budget cap is hit mid-way: the user pays for a failed run; the UI must say so and keep the folder for a cheaper continue.
4. Missing `sh`, Python or ffmpeg 7: the message must name the tool and the fix, before any Claude cost.
5. The user changes narration after a run: the video becomes Stale and a re-run costs again; the confirmation must show the last cost.
6. Disk use of the Lemo folder, browser and per-project film folders (hundreds of MB to GB): shown in Settings with a "Hapus film lama" action (deferred).

## Open decisions (my calls, to be confirmed)

- Clone mode with films inside the Lemo folder (as spiked) rather than skill mode with the film in the project folder, because only clone mode was validated. Moving films into the project folder can come later.
- The cap defaults to $10 and the time limit to 120 minutes, from one 20 s measurement; the first real runs may justify other numbers.
- Whisper (the Lemo voice tier) is not installed by default (extra size). Without it word timing is approximate; it can be a Settings option later.
- Lemo's commercial licence: not needed for the user's own films under the "films you make" and "additional permission" clauses as read above, but the user should confirm that reading for monetised channels.

## Left to the builder

Exact Windows process-tree kill for a Bash-spawned render, stream-json event shapes of the installed CLI (verified in the spike, parse defensively), how to find Git for Windows' `sh` when the app starts from the desktop, the wording of the Indonesian messages, and the visual details of the confirmation dialog.

## Amended during implementation (2026-12-16)

- The environment of the `claude` child process is **not** wiped: `env_clear` breaks Windows tools (ffmpeg, git, sh, node) and the Claude login. Instead the app never places a secret in the environment, the prompt or the film folder, and the Lemo run never calls `secrets.rs`.
- The outside-path guard covers the paths of `Write` and `Edit` tool calls only. Paths inside Bash commands are not scanned, so the confinement of Bash rests on the prompt, the budget cap and the user's consent, not on the system.
- Relative `Write`/`Edit` paths are resolved against the library root before the check (stricter than the plan).
