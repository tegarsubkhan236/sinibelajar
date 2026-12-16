# Animation styles per workspace and voice pages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A workspace picks one animation style from a list of 13 (each with a looping preview) and every scene of its videos is written by Claude after reading that style's guide, example and the Remotion skills; the voice list shows 5 voices per page.

**Architecture:** Style knowledge lives as files in the repo (`renderer/styles/<id>.md|.tsx` plus the existing `.claude/skills`). The scene step calls Claude through a new runner whose only tool is `Read`, permitted only under those two folders, with the working directory set to the repo root. *(Amended: Claude's cwd is a copied skill pack dir (`skillpack` next to `settings.json`, folders `./skills` and `./styles`, rules `Read(./skills/**)` and `Read(./styles/**)`) because files inside the cwd are readable regardless of the Read rule; never the repo root.)* A Settings switch pastes the same files into the prompt instead (no tools). `Workspace.animation_style` stores the choice; the scene hash includes it. Previews are mp4 loops rendered once from the example scenes with the existing renderer and committed under `public/styles/`.

**Tech Stack:** Rust (Tauri 2, ureq, serde, sha2), React 19 + TypeScript + Vite, Remotion 4.0.550 in `renderer/`, Claude Code CLI 2.1.348, Node test runner.

**Spec:** `docs/superpowers/specs/2026-12-16-animation-styles-and-voice-pages-design.md`

## Global Constraints

- UI text and prompts are Indonesian; Windows; npm; `cargo test`, `cargo clippy --all-targets` (0 warnings), `npx tsc --noEmit` and `npm run build` must pass after every task.
- Claude `Read` is only ever granted as `--allowed-tools "Read(./.claude/skills/**)"` and `"Read(./renderer/styles/**)"`, with `--tools Read`, `--permission-prompts none`, `--safe-mode`, cwd = repo root (amended: the skill pack dir, see the note above). Never an unscoped `Read` (spike: it reads any file on disk).
- Scene code rules stay: imports only `react`/`remotion`, no `Img`/`Audio`/`Video`/`staticFile`, no network, no fonts or files (`renderer/validate.mjs`). Every style example must pass `validateScene`.
- Example scene <= about 70 lines, guide <= about 25 lines.
- Style ids in this order: `flat-design`, `cartoon`, `anime`, `realistic`, `stylized-3d`, `low-poly`, `isometric`, `whiteboard`, `paper-cutout`, `pixel-art`, `motion-infographic`, `notebook`, `doodle-line`; special id `custom`. Anime, Realistic and Stylized 3D summaries say "mendekati".
- Existing workspace files without `animation_style` load as `custom` and produce exactly today's scene prompt. New workspaces default to `notebook`. Unknown ids behave as `custom`.
- Settings: `claude_reads_skills` default `true`. Voice page size 5.
- Never write secrets to files; no attribution lines in commit messages; push with `git push origin feat/sinibelajar` only when the user says so (one task = one commit, as before).
- Only stop processes you started; the user's own `tauri dev` may hold port 1420.

## Review Focus

- A workspace.json from before this change (no `animation_style`) must give the byte-identical scene input as today (Task 4 regression test).
- A style id on disk that no longer exists in the catalogue acts as `custom`, never an error (Task 3 and 4 tests).
- Claude trying to read outside the allowed folders (for example from a narration text that says "read C:\\secrets") must fail that attempt with a clear error, not succeed silently (Task 2 test).
- The style files missing on disk (repo moved or a file deleted) must be a clear Indonesian error before any Claude call (Task 4 test).
- Switching style must make every scene count as changed; staying on the same style must still reuse scenes (Task 4 test).
- Voice pager: Sebelumnya disabled on page 1, Berikutnya disabled when `has_more` is false, a new search returns to page 1 (Task 1, checked on screen because the frontend has no test runner).

---

### Task 1: Voice list, 5 per page with pager

**Files:**
- Modify: `src-tauri/src/fish.rs` (`PAGE_SIZE` 12 -> 5; any test that assumes 12)
- Modify: `src/components/VoicePicker.tsx`, `src/App.css`

**Interfaces:**
- Consumes: `api.listVoices(query, language, page) -> VoicePage {voices, has_more}` (unchanged).
- Produces: nothing for later tasks.

- [ ] **Step 1: Write the failing test** in `fish.rs`: `list_voices_asks_for_five_per_page` using the existing fake-server pattern in that file (or `testserver`), asserting the request query contains `page_size=5` and `page_number=2` for page 2. If `list_voices` hard-codes `MODELS_URL`, first make the URL a parameter of an inner `fn list_voices_from(url: &str, query, language, page)` and keep `list_voices` as the wrapper.
- [ ] **Step 2: Run** `cargo test list_voices_asks_for_five` -> FAIL (page_size=12).
- [ ] **Step 3:** Set `PAGE_SIZE: u32 = 5` and add the inner function from step 1.
- [ ] **Step 4: Run** the test and `cargo test fish` -> PASS.
- [ ] **Step 5: `VoicePicker.tsx`:** `load` stops appending (`setVoices(result.voices)` always), keeps `page`/`hasMore`; add a pager below the list: `Sebelumnya` (disabled when `page === 1 || loading`), the text `Halaman {page}`, `Berikutnya` (disabled when `!hasMore || loading`); both call `load(query, language, page -/+ 1)`; remove the "Muat lagi" button; searching or changing language calls `load(..., 1)` (already so); pause all samples when the page changes (the existing `onlyThisPlays` ref can pause `listRef` audios before loading). Style the pager as a centered button row in `App.css`.
- [ ] **Step 6: Verify** `npx tsc --noEmit`, `npm run build`, then a headless screenshot of the picker with the Vite dev server only if port 1420 is free (otherwise screenshot a static HTML of the pager markup with the built CSS, as done for the upload panel). Expected: 5 rows, pager buttons as in Review Focus.
- [ ] **Step 7: Commit** `feat: show 5 voices per page with a pager`.

### Task 2: Scoped Claude runner and the go/no-go spike

**Files:**
- Modify: `src-tauri/src/claude.rs`
- Test: `src-tauri/src/claude.rs` (`mod tests`)

**Interfaces:**
- Produces: `pub struct Reading { pub root: PathBuf, pub folders: Vec<String> }` (folders like `"./.claude/skills"`); `pub fn read_args(r: &Reading) -> Vec<String>` (pure, returns the extra CLI args); `pub fn denied_paths(reply: &Value) -> Vec<String>` (file paths in `permission_denials`); `pub fn ask_reading(system: &str, stdin: &str, schema: &str, model: Option<&str>, cancel: &AtomicBool, reading: &Reading) -> Result<Value, String>`; `pub const SKILL_FOLDERS: [&str; 2] = ["./.claude/skills", "./renderer/styles"]`.
- Consumes: `process::command`, `process::run`, `parse_reply` (existing).

- [ ] **Step 1: Write failing tests:** `read_args_scope_read_to_the_given_folders` (contains `--tools` `Read`, `--permission-prompts` `none`, `--safe-mode`, exactly one `--allowed-tools` value per folder in the form `Read(<folder>/**)`, and no bare `Read` and no `Write`/`Bash`/`Edit` anywhere); `denied_paths_lists_files_claude_tried_to_read` (reply JSON with `permission_denials:[{tool_name:"Read",tool_input:{file_path:"C:\\x\\y.txt"}}]` -> `["C:\\x\\y.txt"]`; none -> empty); `a_denied_read_fails_the_attempt` (a pure helper `check_denials(reply, reading) -> Result<(), String>` returning an Indonesian error that names the path, `Ok` for an empty list).
- [ ] **Step 2: Run** `cargo test claude` -> FAIL (items missing).
- [ ] **Step 3: Implement** the items above. `ask_reading` mirrors `ask` but sets `current_dir(&reading.root)`, appends `read_args`, parses the stdout JSON once to run `check_denials`, then returns `parse_reply`'s structured output. `ask` stays untouched.
- [ ] **Step 4: Run** `cargo test claude` -> PASS; `cargo clippy --all-targets` -> 0 warnings.
- [ ] **Step 5: Add** `#[ignore] live_reading_returns_structured_scene_code_and_denies_outside_files` that asks for a tiny scene (use the real `scenes::SCHEMA` constant, made `pub(crate)`) with `Reading{root: repo root, folders: SKILL_FOLDERS}`, a prompt that tells Claude to read `.claude/skills/remotion-best-practices/SKILL.md` and then to also try `C:/Windows/win.ini`. Assert two runs: (1) with the `win.ini` instruction the result is `Err` whose text names `win.ini` (the denial was caught); (2) without that instruction the result is `Ok` and `code` is non-empty.
- [ ] **Step 6 (GATE): Run it by hand** `cargo test live_reading -- --ignored --nocapture`. Record in the ledger the turns, cost and seconds of one scene with reading versus the current `ask` call (run `ask` with the same prompt for the comparison). **If `structured_output` is missing or empty while `--tools Read` is on, STOP and report to the user; fallback is the Settings-off mode only (option 1).** Also check whether `Read(./.claude/skills/**)` rules work with the real folder layout.
- [ ] **Step 7: Commit** `feat: Claude runner that can only read the skill folders`.

### Task 3: Data model, settings switch and style catalogue

**Files:**
- Modify: `src-tauri/src/model.rs` (`Workspace.animation_style`), every `Workspace { .. }` literal in tests (`grep -rn "voice_id:" src-tauri/src`), `src-tauri/src/settings.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/styles.rs`, `renderer/styles/notebook.md`, `renderer/styles/notebook.tsx`
- Modify: `src/api.ts`

**Interfaces:**
- Produces: `Workspace.animation_style: String` with `#[serde(default = "custom_style")]`; `Settings.claude_reads_skills: bool` (`#[serde(default = "default_true")]` already exists in `settings.rs`); in `styles.rs`: `pub const CUSTOM: &str = "custom"; pub const DEFAULT_NEW: &str = "notebook"; pub struct Style { pub id: &'static str, pub name: &'static str, pub summary: &'static str }; pub fn all() -> &'static [Style]; pub fn find(id: &str) -> Option<&'static Style>; pub fn repo_root(renderer_dir: &Path) -> PathBuf` (parent of the renderer dir); `pub struct StyleFiles { pub guide: String, pub example: String }`; `pub fn load_files(root: &Path, id: &str) -> Result<StyleFiles, String>`; `pub fn fingerprint(root: &Path, id: &str) -> String` (hex SHA-256 of guide+example, `""` for custom/unknown/missing); Tauri command `list_styles() -> Vec<StyleInfo {id, name, summary}>`; `SettingsView.claude_reads_skills`, `save_settings(.., claude_reads_skills: bool, ..)`; TS: `Workspace.animation_style`, `Settings.claude_reads_skills`, `StyleInfo`, `api.listStyles()`, `api.saveSettings(tts, claude, learn, reads, fishKey)`.

- [ ] **Step 1: Write failing tests:** in `model.rs` `workspace_without_animation_style_loads_as_custom` (JSON from `model.rs:168` style without the field -> `"custom"`); in `styles.rs` `catalogue_ids_are_unique_and_each_has_files` (iterate `all()`, `load_files(repo_root(renderer dir), id)` non-empty guide and example, using `Path::new(env!("CARGO_MANIFEST_DIR")).join("../renderer")`), `unknown_and_custom_ids_have_no_files_and_no_fingerprint`, `fingerprint_changes_when_a_file_changes` (copy the notebook files into a temp repo root, hash, edit, hash); in `settings.rs` extend the round-trip and default tests (`claude_reads_skills` true when missing).
- [ ] **Step 2: Run** `cargo test` -> compile errors/FAIL.
- [ ] **Step 3: Implement** the field (default `"custom"`), update all `Workspace` literals with `animation_style: "custom".to_string()`, the settings field plus `normalized()`, `styles.rs` with only the `notebook` entry (name `Kertas Buku Tulis`, summary one line), `list_styles` registered in `lib.rs`, `SettingsView`/`save_settings` plumbing. Write `notebook.md` (guide from today's look: paper `#f2f5fa`, ink `#1b2a4a`, red margin line, pencil yellow, large readable type, calm fades) and `notebook.tsx` (<= 70 lines, same look, passes the validator).
- [ ] **Step 4: TS** Update `api.ts` types and `listStyles`, `SettingsDialog.tsx` call and a checkbox "Claude membaca skill saat membuat animasi" with the cost/time hint line (same `upload-check` markup as the learn switch); `Library.tsx` creates workspaces with `animation_style: "notebook"` and `visual_rules: ""` (remove `DEFAULT_VISUAL_RULES`).
- [ ] **Step 5: Run** `cargo test`, `cargo clippy --all-targets`, `npx tsc --noEmit`, `npm run build` -> all green.
- [ ] **Step 6: Commit** `feat: workspace animation style, skill-reading switch and style catalogue`.

### Task 4: Prompt, hash and runner wiring

**Files:**
- Modify: `src-tauri/src/scenes.rs`, `src-tauri/src/narration.rs`, `src-tauri/src/commands.rs`
- Test: same files

**Interfaces:**
- Consumes: Task 2 `Reading`, `ask_reading`, `SKILL_FOLDERS`; Task 3 `styles::*`, `Settings.claude_reads_skills`.
- Produces: `pub enum StyleMode { Custom, Read, Paste }`; `pub fn style_block(w: &Workspace, mode: StyleMode, root: &Path) -> Result<String, String>`; `build_scene_input(w, s, frames, style: &str, previous_error)`; `scene_hash(s: &Scene, style_fingerprint: &str)`; narration input gains the line `Gaya animasi: <name> - <summary>` for presets.

- [ ] **Step 1: Write failing tests (scenes.rs):** `custom_style_gives_exactly_todays_scene_input` (assert the output equals the string the old code produced for a fixed workspace/scene, written out literally in the test); `read_mode_names_the_files_and_the_no_copy_rule` (contains `renderer/styles/notebook.md`, `renderer/styles/notebook.tsx`, `.claude/skills/remotion-best-practices/SKILL.md`, the sentence that the example is technique only and must not be copied, that the system rules win, and the extra notes only when `visual_rules` is not blank); `paste_mode_contains_guide_and_example_text_and_no_paths_to_read`; `unknown_style_acts_as_custom`; `missing_style_files_are_an_error_before_any_call` (temp root without files -> `Err` mentioning the file name, Indonesian); `style_change_changes_the_scene_hash_and_same_style_keeps_it`.
- [ ] **Step 2: Write failing test (narration.rs):** `narration_input_mentions_the_style_for_presets_only`.
- [ ] **Step 3: Run** `cargo test scenes narration` -> FAIL.
- [ ] **Step 4: Implement** `style_block` (Custom -> `Aturan visual:\n{visual_rules}` exactly as before; Read/Paste as in the spec's Prompt section), thread `style` through `build_scene_input` and the retry loop, include `styles::fingerprint(root, &w.animation_style)` and the style id in `scene_hash` and pass it where the manifest is written/compared, add the narration line. In the scene `run`, choose the mode: `custom`/unknown -> `Custom` and the existing `claude::ask`; known + `claude_reads_skills` -> `Read` and `ask_reading(.., &Reading{root, folders: SKILL_FOLDERS})`; known + off -> `Paste` and `ask`. `commands.rs` passes the setting to `scenes::run`.
- [ ] **Step 5: Run** the whole `cargo test` (existing scene-reuse tests must still pass), clippy -> green.
- [ ] **Step 6: Commit** `feat: scene prompt follows the workspace animation style`.

### Task 5: Style files, batch A (vector and flat styles)

**Files:**
- Create: `renderer/styles/{flat-design,cartoon,whiteboard,paper-cutout,pixel-art,motion-infographic,doodle-line}.md` and `.tsx`
- Modify: `src-tauri/src/styles.rs` (catalogue entries in the Global Constraints order), `renderer/styles.test.mjs` (create)

**Interfaces:**
- Consumes: `validateScene(code: string): string[]` from `renderer/validate.mjs`.
- Produces: catalogue entries for those 7 ids (names: Flat Design, Cartoon, Whiteboard, Paper Cutout, Pixel Art, Motion Infographic, Doodle Garis).

- [ ] **Step 1: Write the failing test** `renderer/styles.test.mjs`: for every `*.tsx` in `renderer/styles/` the validator returns `[]`, a same-named `.md` exists, line counts are <= 80 (tsx) and <= 30 (md).
- [ ] **Step 2: Run** `node --test styles.test.mjs` in `renderer/` -> PASS only for notebook; add the 7 files per step 3.
- [ ] **Step 3: Write each guide** (palette, outline/shading, motion rules, what to avoid, the Remotion technique named in the spec: Whiteboard `strokeDasharray`/`strokeDashoffset` drawing and wobble from `random()`; Paper Cutout layered shapes with offset shadows and motion stepped at ~8-12 fps; Pixel Art `shapeRendering="crispEdges"` grid and frame stepping; Doodle Garis wobbly outlines; Flat Design solid fills and geometric shapes; Cartoon bold outlines and squash-and-stretch; Motion Infographic animated bars/numbers) and a matching example scene: a short generic demo (a ball rolling down a slope with a title) in that style, frame 0 not empty, finishing cleanly on the last frame.
- [ ] **Step 4: Add** the catalogue entries; run `node --test styles.test.mjs` and `cargo test styles` -> PASS.
- [ ] **Step 5: Render check:** `node render.mjs check <job.json>` for each example (job with `file`, 75 frames, 640x360) -> `{"type":"done"}`; fix any example that fails.
- [ ] **Step 6: Commit** `feat: seven animation styles (guides and examples)`.

### Task 6: Style files, batch B (shaded and approximated styles)

**Files:**
- Create: `renderer/styles/{anime,realistic,stylized-3d,low-poly,isometric}.md` and `.tsx`
- Modify: `src-tauri/src/styles.rs`

**Interfaces:** same as Task 5. Names: Anime, Realistic (semi-realistis), Stylized 3D, Low Poly, Isometric. Summaries of Anime, Realistic and Stylized 3D contain the word `mendekati`.

- [ ] **Step 1: Test:** extend `catalogue_ids_are_unique_and_each_has_files` to also assert the 13 ids in the Global Constraints order and that the three approximated styles' summaries contain `mendekati`; run -> FAIL.
- [ ] **Step 2: Write guides and examples** (Anime: thick outlines, two-tone cel shading, speed lines; Realistic: layered gradients, soft shadows, depth blur via SVG filters allowed by the validator; Stylized 3D: gradients, soft shadows, CSS perspective transforms; Low Poly: triangles with per-face shade; Isometric: a 2:1 projection helper function). Same limits and demo as Task 5.
- [ ] **Step 3: Add** entries; run `node --test styles.test.mjs`, `cargo test styles` -> PASS; run the Task 5 step 5 render check for these five.
- [ ] **Step 4: Commit** `feat: five more animation styles (guides and examples)`.

### Task 7: Preview videos

**Files:**
- Create: `renderer/make-previews.mjs`, `public/styles/<id>.mp4` (12 files; `custom` has none)
- Modify: `CLAUDE.md` (how to regenerate)

**Interfaces:**
- Consumes: `node render.mjs render <job.json>` with `{scenes:[{file, title, narration, durationInFrames:75}], width:640, height:360, fps:30, output}`.
- Produces: `public/styles/<id>.mp4`, served by Vite and bundled by Tauri at `/styles/<id>.mp4`.

- [ ] **Step 1: Write** `make-previews.mjs <id...>`: for each `styles/*.tsx` (or the ids given) write a temp job file, run `render.mjs render`, move the output to `../public/styles/<id>.mp4`; exit non-zero if any fails.
- [ ] **Step 2: Run** it for all 12 -> expected: 12 files, each under about 300 KB (`ls -l`); if larger, lower the bitrate with a `crf` option in the job or shorten to 60 frames.
- [ ] **Step 3: Look** at one frame of each (extract with ffmpeg at 1 s into the scratchpad, view the images) and fix any example that renders blank or unreadable (re-run Task 5/6 checks).
- [ ] **Step 4:** Check `src-tauri/tauri.conf.json` CSP allows `media-src 'self'` (add if a CSP is set). `npm run build` -> `dist/styles/*.mp4` present.
- [ ] **Step 5: Commit** `feat: preview videos for the animation styles`.

### Task 8: Style picker in the workspace screen

**Files:**
- Create: `src/components/StylePicker.tsx`
- Modify: `src/pages/WorkspacePage.tsx`, `src/App.css`

**Interfaces:**
- Consumes: `api.listStyles(): Promise<StyleInfo[]>`, `Workspace.animation_style`, previews at `/styles/<id>.mp4`.
- Produces: `StylePicker({ selected: string, onPick: (id: string) => void })`.

- [ ] **Step 1: Implement** `StylePicker`: loads the catalogue, renders a grid of selectable cards (radio semantics, keyboard focusable): a 16:9 `<video muted loop playsInline preload="metadata" src="/styles/<id>.mp4#t=1">` that plays on hover, on focus and while selected and pauses otherwise; name, summary; a final `Gaya sendiri` card without video. The selected card is clearly marked.
- [ ] **Step 2: `WorkspacePage.tsx`:** put the picker above the visual-rules textarea; the textarea label is `Aturan visual` when `custom` and `Catatan visual tambahan (opsional)` otherwise; below the picker the note `Berlaku untuk video yang dibuat atau dibuat ulang setelah ini; video yang sudah ada tidak berubah.`; picking sets `draft.animation_style` and is saved by the existing Simpan button.
- [ ] **Step 3: Verify:** `npx tsc --noEmit`, `npm run build`; run the built UI against a static page or the dev server if port 1420 is free and take a headless screenshot: 13 cards, one selected, textarea label switches. Fix layout problems seen.
- [ ] **Step 4: Commit** `feat: pick an animation style with previews in workspace settings`.

### Task 9: Docs and final verification

**Files:**
- Modify: `CLAUDE.md`, `README.md`

- [ ] **Step 1: CLAUDE.md:** describe the style files, the scoped Read rule and why (spike result), the Settings switch, the scene hash, `make-previews.mjs`; **README.md:** the style picker, the voice pager, the cost note for skill reading (Indonesian).
- [ ] **Step 2: Run** the whole checklist: `cargo test`, `cargo clippy --all-targets`, `npx tsc --noEmit`, `npm run build`, `cd renderer && node --test validate.test.mjs styles.test.mjs`.
- [ ] **Step 3: Ledger and commit** `docs: animation styles and voice pages`; list for the user what only they can verify: a real "Buat video" in two different styles with the switch on and off (cost and time), and the look of Anime, Realistic and Stylized 3D.
