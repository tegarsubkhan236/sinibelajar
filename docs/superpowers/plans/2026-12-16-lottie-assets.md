# Aset Lottie otomatis dari LottieFiles Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remotion scenes automatically use real cartoon animation from LottieFiles' free library: per scene the app searches LottieFiles through its official MCP server, caches and checks the files, and Claude places them with `<Aset id="..."/>`.

**Architecture:** Rust owns everything that touches LottieFiles (OAuth, a fixed read-only GraphQL search through MCP `graphql_execute`, download, checks, the local library). The renderer gets only the files a job uses, as imported JSON modules behind an app-owned `./aset` component; the validator allows only library ids. Claude sees a short catalogue per scene and never a token or a LottieFiles tool.

**Tech Stack:** Rust (Tauri 2, `ureq` 3, `keyring`, `sha2`), Node renderer (Remotion 4.0.550, `@remotion/lottie` 4.0.550, `lottie-web`), React 19 + TypeScript frontend.

**Spec:** `docs/superpowers/specs/2026-12-16-lottie-assets-design.md`

## Global Constraints

- Remotion packages stay at exactly 4.0.550; add `@remotion/lottie@4.0.550` and `lottie-web` to `renderer/package.json` only.
- Only official LottieFiles channels: MCP server `https://mcp.lottiefiles.com/mcp` with OAuth 2.1 + PKCE and the user's account. Never the anonymous `graphql.lottiefiles.com` endpoint, never scraping lottiefiles.com.
- The app sends only the GraphQL documents defined as constants in `lottiefiles_queries.rs`; no mutations. A test asserts every request body.
- MCP limits: at most one request in flight, honour `Retry-After` on 429; per video at most 8 searches and 24 downloads (constants `MAX_SEARCHES_PER_VIDEO`, `MAX_DOWNLOADS_PER_VIDEO`).
- Download hosts: allow-list constant `DOWNLOAD_HOSTS`, filled in Task 1 from the real `jsonUrl` values.
- Refresh token only in the Windows Credential Manager (`secrets.rs`); `lottiefiles.json` next to `settings.json` holds only the username.
- Import checks: max 3 MB; refuse expressions (any string-valued `x` key), image assets whose `p` is not `data:image/(png|jpeg|webp);base64,` or whose `u` is non-empty, any `fonts.list[].fPath`, zero or absurd size/length (more than 10 minutes, more than 8000 px), missing `v`/`w`/`h`/`fr`/`ip`/`op`/`layers`.
- Library at `<app data>/lottie/library.json` + `lottie/files/<id>.json`, `id` = first 12 hex of sha256.
- Scene hash gains the fixed marker `lottie-v1`; the catalogue is not hashed; the scene manifest stores the ids and sha256 of the assets each scene used.
- A LottieFiles failure (not connected, offline, 429, refused file, timeout) never fails the video step; it only means fewer assets plus a result note.
- UI text, prompts and errors in Indonesian. Exact strings: "LottieFiles belum terhubung", "Tidak bisa menghubungi LottieFiles", "Mencari aset LottieFiles untuk adegan {n}", "Aset {id} sudah dihapus dari pustaka. Buat ulang video.", "Semua adegan akan ditulis ulang agar bisa memakai aset Lottie".
- Lemo engine untouched.
- Installing dependencies (`npm install` in `renderer/` or the root, new crates) waits for Fauzi's yes at execution time; ask once before Task 3 and Task 9.

## Review Focus

- **Auto-downloaded assets have no user answers for `loops` / `has_background`:** expect `loops = true` and `has_background` detected from the file (a solid layer `ty = 1`, or a rect shape, covering the full `w` x `h` in the first frame). Test in Task 2.
- **A LottieFiles hit is a dotLottie (`.lottie` zip) or HTML, not JSON:** expect it skipped as refused, no crash, no library entry. Test in Task 2 (zip bytes) and Task 6 (wrong content type).
- **Token expires in the middle of a long video:** expect one refresh; if that fails, the remaining scenes use the cache only and the result note says "LottieFiles belum terhubung". Test in Task 7.
- **The same animation comes back for several scenes or several keywords:** expect one download and one library entry (dedupe by LottieFiles id, then by sha256). Test in Task 7.
- **Keywords empty or only stop-words (very short scene):** expect no search, no error, scene written with style-tagged library assets or code-only. Test in Task 7.

---

### Task 1: Gate — confirm the official MCP can search and download public animations (by hand)

> Still open: needs Fauzi's LottieFiles account. Run `live_lottiefiles_search_and_download` after connecting in the app.

**Files:**
- Modify: `docs/superpowers/specs/2026-12-16-lottie-assets-design.md` (Risks section: record findings)
- Create: `src-tauri/src/lottiefiles_queries.rs` (only the two constants and a comment with the verified fields)

**Interfaces:**
- Produces: `pub const SEARCH_DOCUMENT: &str`, `pub const SEARCH_TOOL_ARGUMENT: &str` (the argument name `graphql_execute` expects for the document, e.g. `query`), `pub const VARIABLES_ARGUMENT: Option<&str>`, `pub const DOWNLOAD_HOSTS: &[&str]`, and the JSON paths of `id`, `name`, `jsonUrl`, `url`, `createdBy.username`, free/premium flag in the result.

- [ ] **Step 1: Connect the LottieFiles MCP on Fauzi's computer.** In Claude Code: `claude mcp add --transport http lottiefiles https://mcp.lottiefiles.com/mcp`, then sign in with his LottieFiles account when the browser opens.
- [ ] **Step 2: Find the operation.** Ask Claude Code to call `schema_search` with `public animation` and `schema_details` on what it finds. Expected: an operation like `searchPublicAnimations(query, first)` whose type has `jsonUrl` (or another Lottie JSON URL) and a field that marks premium or free.
- [ ] **Step 3: Run it.** Call `graphql_execute` with a search for `cat`, first 8. Record the exact document, the tool's argument names, the raw response shape, and whether the response is JSON or text inside the MCP result.
- [ ] **Step 4: Download one.** `curl -sS -o cat.json "<jsonUrl>"` and check it is Lottie JSON (`v`, `w`, `h`, `layers` present). Record the host.
- [ ] **Step 5: Decide.** If Step 2 or 4 fails (no public search through MCP, or no downloadable JSON), STOP the plan and report to the user: the options are asking LottieFiles for API access or adding IconScout. Otherwise write the constants in `lottiefiles_queries.rs` and the findings in the spec's Risks section.
- [ ] **Step 6: Commit**

```bash
git add -- src-tauri/src/lottiefiles_queries.rs docs/superpowers/specs/2026-12-16-lottie-assets-design.md
git commit -m "lottie: record verified LottieFiles MCP search operation"
```

### Task 2: Library and import checks (`lottie.rs`)

**Files:**
- Create: `src-tauri/src/lottie.rs`
- Modify: `src-tauri/src/lib.rs` (add `mod lottie;`)
- Test: in `lottie.rs` (`#[cfg(test)]`), fixtures in `src-tauri/src/testdata/lottie/` (`dot.json` small valid, `expr.json`, `extimg.json`, `font.json`)

**Interfaces:**
- Produces:
  - `pub struct Info { pub width: u32, pub height: u32, pub fps: f64, pub frames: u32, pub has_background: bool }`
  - `pub fn check(bytes: &[u8]) -> Result<Info, String>` (all Global Constraints import rules, Indonesian reasons)
  - `pub enum Licence { LottieSimple, Cc0, CcBy, Own, Purchased, Other }` (serde `kebab-case`)
  - `pub struct Asset { id, title, description, tags: Vec<String>, width, height, fps, frames, loops: bool, has_background: bool, source: String /* "lottiefiles" | "file" */, source_id: Option<String>, source_url, author, licence: Licence, licence_note, imported_at, sha256, bytes: u64 }`
  - `pub struct Library { root: PathBuf }` with `open(app_dir: &Path) -> Library`, `list() -> Result<Vec<Asset>, String>`, `add(bytes: &[u8], meta: NewAsset) -> Result<(Asset, bool /*was new*/), String>`, `find_by_source_id(&str) -> Option<Asset>`, `update(id, AssetEdit) -> Result<Asset, String>`, `remove(id) -> Result<(), String>`, `file(id) -> PathBuf`
  - `pub fn catalogue(assets: &[Asset], style_id: &str, words: &[String], limit: usize) -> Vec<Asset>` (scene-matched first, then style-tagged, then untagged; ranked by tag/description word overlap)
  - `pub const CATALOGUE_LIMIT: usize = 40;`

- [x] **Step 1: Write failing tests:** `valid_file_gives_info` (dot.json → width/height/fps/frames as in the file); `refuses_expressions`, `refuses_external_image`, `refuses_external_font`, `refuses_too_large` (3 MB + 1), `refuses_bad_json`, `refuses_zip_bytes` (`PK\x03\x04…`), `refuses_ten_minute_animation`; `detects_full_size_solid_background`; `add_twice_keeps_first` (second `add` returns `was new = false`, list length 1); `edit_keeps_id`; `file_import_needs_licence_note_for_other_and_cc_by`; `catalogue_prefers_scene_words_then_style` (assets tagged `cat` + `cartoon` outrank `cartoon` only, which outrank untagged; style `whiteboard` excludes assets tagged only `cartoon`; limit respected).
- [x] **Step 2: Run** `cd src-tauri && cargo test lottie::` — Expected: FAIL (module missing).
- [x] **Step 3: Implement** `lottie.rs` with the interfaces above; `library.json` written via a temp file then rename; `has_background` per Review Focus.
- [x] **Step 4: Run** `cargo test lottie:: && cargo clippy` — Expected: PASS, no warnings.
- [x] **Step 5: Commit** `git add -- src-tauri/src/lottie.rs src-tauri/src/lib.rs src-tauri/src/testdata/lottie && git commit -m "lottie: local asset library with import checks"`

### Task 3: Renderer — `./aset` module and validator rules

**Files:**
- Modify: `renderer/package.json`, `renderer/package-lock.json` (`npm install @remotion/lottie@4.0.550 lottie-web`)
- Modify: `renderer/validate.mjs`, `renderer/render.mjs`
- Create: `renderer/Aset.tsx` (the component; copied into each job), `renderer/fixtures/lottie-dot.json` (original bouncing dot, licence own), `renderer/fixtures/with-asset.tsx`
- Test: `renderer/validate.test.mjs`, `renderer/render.test.mjs`

**Interfaces:**
- Consumes: nothing from Rust yet; job JSON gains `assets: [{ id: string, file: string, loops: boolean }]`.
- Produces: `validateScene(source, { assetIds = [] } = {})`; `render.mjs check` prints `{"type":"done","assets":[ids used]}`; scenes import `import { Aset } from "./aset";` with props `id` (string literal), `style?`, `loop?`, `playbackRate?` (0.25..4), `startFrom?`.

- [x] **Step 1: Write failing validator tests:** `aset with known id passes` (`assetIds: ["a1b2c3d4e5f6"]`); `unknown id fails` (message contains `tidak ada di pustaka`); `id from expression fails` (`id={x}` → `id aset harus ditulis langsung`); `spread on Aset fails`; `direct @remotion/lottie import fails`; `direct lottie-web import fails`; `./aset without assetIds fails`; existing fixtures `good.tsx`, `unsafe.tsx`, `throws.tsx` keep their current results.
- [x] **Step 2: Write failing render tests:** `check reports used assets` (with-asset.tsx + lottie-dot.json → done message `assets: ["a1b2c3d4e5f6"]`); `render with asset makes an mp4 with the expected frame count` (ffprobe `nb_frames` = scene `durationInFrames`).
- [x] **Step 3: Run** `cd renderer && node --test` — Expected: new tests FAIL.
- [x] **Step 4: Implement:** validator per spec (allowed module set gains exactly `./aset` only when `assetIds` is non-empty; JSX attribute checks on `Aset`); `writeProject` copies each job asset to `jobDir/assets/<id>.json`, copies `Aset.tsx`, writes `jobDir/aset.tsx` with static imports and an id → data map; `check` collects ids from the AST (export a helper `usedAssetIds(source)` from `validate.mjs`).
- [x] **Step 5: Run** `node --test` — Expected: PASS.
- [x] **Step 6: Commit** `git add -- renderer && git commit -m "renderer: Lottie assets through ./aset"` (exclude `renderer/node_modules`, already ignored)

### Task 4: Scenes use the library (`scenes.rs`)

**Files:**
- Modify: `src-tauri/src/scenes.rs`, `src-tauri/src/render.rs` (job gains `assets`)
- Test: in `scenes.rs`

**Interfaces:**
- Consumes: `lottie::{Library, Asset, catalogue, CATALOGUE_LIMIT}`; renderer job `assets`, check's `assets` in the done message.
- Produces:
  - `pub fn catalogue_block(assets: &[Asset]) -> String` (format exactly as the spec's example block; empty string for no assets)
  - `run_with` gains a parameter `mut assets_for_scene: impl FnMut(usize, &Scene) -> SceneAssets` where `pub struct SceneAssets { pub offered: Vec<Asset>, pub note: Option<String> }`
  - manifest entry per scene gains `assets: Vec<UsedAsset { id, sha256 }>`
  - `run` result string gains the asset note (count of LottieFiles assets, or the first failure note)

- [x] **Step 1: Write failing tests:** `catalogue_block_lists_id_title_tags_size_length` ; `input_has_no_block_when_no_assets`; `system_prompt_has_aset_rules` (contains `<Aset id=` and `jangan mengarang id`); `hash_marker_changes_old_hashes_once` (hash with `lottie-v1` ≠ hash of the same scene computed by the old formula; same input twice = same hash); `adding_a_library_asset_reuses_scenes` (second run with one more offered asset asks the AI 0 times); `changed_asset_file_regenerates_only_its_scene`; `deleted_asset_fails_render_with_message` (`Aset a1b2c3d4e5f6 sudah dihapus dari pustaka. Buat ulang video.`); `check_receives_offered_ids` (fake check sees `assetIds`).
- [x] **Step 2: Run** `cargo test scenes::` — Expected: new tests FAIL.
- [x] **Step 3: Implement** in `scenes.rs` and `render.rs`; reuse rule per Global Constraints; existing `run` passes a closure returning the library catalogue only (Task 7 replaces it with the automatic flow).
- [x] **Step 4: Run** `cargo test && cargo clippy` — Expected: PASS (all old scene tests still green after adding the parameter).
- [x] **Step 5: Commit** `git commit -am "scenes: offer Lottie library assets per scene"`

### Task 5: Narration keywords

> Built differently: one keyword call per video in the video step, cached in `lottie-keywords.json`; the narration schema is unchanged (see the spec, "Changes made while building").

**Files:**
- Modify: `src-tauri/src/narration.rs`, `src-tauri/src/model.rs` (`Scene` gains `#[serde(default)] pub lottie_keywords: Vec<String>`)
- Test: in `narration.rs`, `model.rs`

**Interfaces:**
- Produces: `Scene.lottie_keywords`; `pub fn keywords_input(scenes: &[Scene]) -> String` and `pub fn parse_keywords(v: Value, n: usize) -> Result<Vec<Vec<String>>, String>` with schema `KEYWORDS_SCHEMA` for the one fallback call in old projects.

- [x] **Step 1: Write failing tests:** `old_narration_file_loads_with_empty_keywords`; `schema_requires_lottie_keywords_array_of_1_to_3_strings`; `prompt_asks_for_english_keywords`; `parse_keywords_rejects_wrong_count`.
- [x] **Step 2: Run** `cargo test narration:: model::` — Expected: FAIL.
- [x] **Step 3: Implement**: add `lottie_keywords` (array, `minItems` 1, `maxItems` 3) to `SCHEMA` and one prompt line: English nouns or short phrases for things that can be shown as an animated character, animal, object or effect.
- [x] **Step 4: Run** `cargo test && cargo clippy` — Expected: PASS.
- [x] **Step 5: Commit** `git commit -am "narration: lottie_keywords per scene"`

### Task 6: LottieFiles MCP client and sign-in (`lottiefiles.rs`)

**Files:**
- Create: `src-tauri/src/lottiefiles.rs`
- Modify: `src-tauri/src/secrets.rs` (`set_/get_/clear_lottiefiles_refresh_token`), `src-tauri/src/testserver.rs` only if it needs SSE replies
- Test: in `lottiefiles.rs`

**Interfaces:**
- Consumes: `lottiefiles_queries::*` (Task 1); `youtube::{new_pkce, random_state, challenge_for}` and its loopback listener (move the loopback helper to a shared `oauth.rs` if it is private).
- Produces:
  - `pub struct Endpoints { pub mcp: String }` (`Default` = `https://mcp.lottiefiles.com/mcp`); OAuth endpoints discovered from `/.well-known/oauth-protected-resource` then the authorization server metadata.
  - `pub fn connect(ep: &Endpoints, cancel: &AtomicBool, open_browser: impl Fn(&str)) -> Result<Linked, String>` (dynamic client registration when `registration_endpoint` exists; PKCE; loopback; returns username + refresh token)
  - `pub struct Session` with `pub fn open(ep: &Endpoints, refresh_token: &str) -> Result<(Session, Option<String> /*rotated refresh token*/), String>` (token + MCP `initialize` + `notifications/initialized`, keeps `Mcp-Session-Id`)
  - `pub fn search(&mut self, query: &str, first: u32) -> Result<Vec<Hit>, String>` (only `SEARCH_DOCUMENT`; parses JSON or SSE `data:` frames; drops premium hits)
  - `pub fn download(hit: &Hit) -> Result<Vec<u8>, String>` (host in `DOWNLOAD_HOSTS`, 3 MB cap)
  - `pub struct Hit { pub source_id: String, pub name: String, pub json_url: String, pub page_url: String, pub author: String }`
  - errors mapped to the exact Indonesian strings in Global Constraints; 429 waits `Retry-After` once.

- [x] **Step 1: Write failing tests against a fake server (`testserver.rs`):** `login_registers_client_and_exchanges_code_with_pkce`; `session_refreshes_once_on_401`; `every_request_body_is_initialize_initialized_or_the_search_document` (fake records bodies; assert set); `search_parses_json_and_sse_results`; `premium_hits_are_dropped`; `download_refuses_other_hosts_and_large_files`; `download_refuses_html_content_type`; `retry_after_is_honoured_once`; `errors_never_contain_tokens` (format every error with a known token, assert absent).
- [x] **Step 2: Run** `cargo test lottiefiles::` — Expected: FAIL.
- [x] **Step 3: Implement** with `ureq` (one agent, `Accept: application/json, text/event-stream`, `Authorization: Bearer`).
- [x] **Step 4: Add an ignored live test** `live_lottiefiles_search_and_download` (reads the refresh token from the Credential Manager, searches `cat`, downloads one, `lottie::check` passes).
- [x] **Step 5: Run** `cargo test && cargo clippy` — Expected: PASS.
- [x] **Step 6: Commit** `git add -- src-tauri/src && git commit -m "lottiefiles: official MCP client with OAuth"`

### Task 7: Automatic assets per scene

**Files:**
- Create: `src-tauri/src/lottie_auto.rs`
- Modify: `src-tauri/src/scenes.rs` (`run` uses `lottie_auto`), `src-tauri/src/lib.rs`
- Test: in `lottie_auto.rs`

**Interfaces:**
- Consumes: `lottie::Library`, `lottiefiles::{Session, Hit, download}`, `scenes::SceneAssets`, `Scene.lottie_keywords`, `narration::{keywords_input, parse_keywords}`.
- Produces: `pub trait Source { fn search(&mut self, q: &str, first: u32) -> Result<Vec<Hit>, String>; fn download(&mut self, h: &Hit) -> Result<Vec<u8>, String>; }` (implemented for `Session`, and by a fake in tests); `pub struct Auto<S: Source> { … budget counters … }` with `pub fn for_scene(&mut self, n: usize, scene: &Scene, style_id: &str) -> SceneAssets`; `pub const MAX_SEARCHES_PER_VIDEO: u32 = 8; pub const MAX_DOWNLOADS_PER_VIDEO: u32 = 24; pub const NEW_PER_SCENE: usize = 3; pub const HITS_PER_SEARCH: u32 = 8;`

- [x] **Step 1: Write failing tests (fake `Source`):** `cache_hit_skips_search` (≥ 3 library assets tagged with the keywords → 0 searches); `downloads_at_most_three_new_per_scene_and_tags_them_with_keywords`; `same_hit_for_two_scenes_downloads_once`; `refused_file_is_skipped_and_next_hit_used`; `budget_caps_searches_and_downloads`; `not_connected_gives_note_and_cache_only` (`LottieFiles belum terhubung`); `offline_gives_note` (`Tidak bisa menghubungi LottieFiles`); `refresh_failure_mid_video_switches_to_cache_only`; `empty_keywords_means_no_search`; `stored_licence_is_lottie_simple_with_author_and_page_url`; in `scenes.rs`: `old_project_without_keywords_makes_one_keyword_call`, `progress_says_searching_for_scene_n`.
- [x] **Step 2: Run** `cargo test lottie_auto:: scenes::` — Expected: FAIL.
- [x] **Step 3: Implement**; `scenes::run` opens a `Session` from the stored refresh token (absent → not-connected mode), saves a rotated refresh token, and passes `|n, s| auto.for_scene(n, s, style)` to `run_with`.
- [x] **Step 4: Run** `cargo test && cargo clippy` — Expected: PASS.
- [x] **Step 5: Commit** `git commit -am "video: search LottieFiles automatically per scene"`

### Task 8: Commands and export

**Files:**
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (`generate_handler!`), `src-tauri/src/export.rs`
- Test: in `export.rs`, `commands.rs`

**Interfaces:**
- Produces commands: `connect_lottiefiles` (takes the job slot like `connect_youtube`), `disconnect_lottiefiles`, `lottiefiles_status -> Option<String /*username*/>`, `search_lottie(query, page) -> Vec<Hit>` (page size 12, uses the same session and budget-free but one-request-at-a-time), `add_lottie_from_search(hit) -> Asset`, `list_lottie_assets -> Vec<Asset>`, `import_lottie_asset(path, meta) -> Asset`, `update_lottie_asset(id, edit) -> Asset`, `remove_lottie_asset(id) -> Vec<String /*project names using it*/>` (two-phase: `dry_run: bool`), `preview_lottie_asset(id) -> String` (JSON text).
- Export: `pub const ASSET_LICENCE_FILE: &str = "aset-lisensi.txt";`

- [x] **Step 1: Write failing tests:** `export_writes_licence_file_only_when_assets_used` (title, author, source URL, licence, note per line block); `remove_dry_run_lists_projects_using_asset`.
- [x] **Step 2: Run** `cargo test export:: commands::` — Expected: FAIL.
- [x] **Step 3: Implement**; register all commands.
- [x] **Step 4: Run** `cargo test && cargo clippy` — Expected: PASS.
- [x] **Step 5: Commit** `git commit -am "lottie: commands and licence file in export"`

### Task 9: UI (Indonesian)

**Files:**
- Create: `src/pages/AssetLibraryPage.tsx`, `src/components/LottiePreview.tsx` (plays JSON with `lottie-web`, SVG renderer)
- Modify: `package.json` (`lottie-web`), `src/api.ts`, `src/components/Sidebar.tsx`, `src/App.tsx`, `src/components/SettingsDialog.tsx`, `src/pages/WorkspacePage.tsx`, `src/components/StepCard.tsx` (video step), `src/dev/mockTauri.ts`

**Interfaces:**
- Consumes: Task 8 commands, through typed wrappers in `src/api.ts`.

- [x] **Step 1: Implement** per the spec's UI section: Pustaka aset with tabs **Cari** (12 per page, Sebelumnya / Berikutnya, Tambah) and **Pustaka** (cards, edit, delete with the dry-run list), **Impor file Lottie**; Settings **Hubungkan LottieFiles** / **Putuskan** with username and the hint that the app only reads; workspace line "N aset cocok dengan gaya ini"; video step: per-scene used assets, the hint when the library is empty and not connected, and the line "Semua adegan akan ditulis ulang agar bisa memakai aset Lottie" when the project's scenes were made before `lottie-v1`.
- [x] **Step 2: Add mocks** in `mockTauri.ts` for every new command (two fake assets, one fake search page).
- [x] **Step 3: Verify** `npm run build` — Expected: no type errors. Then `npm run dev` and check each screen in a headless browser against the mocks (as done for Lemo).
- [x] **Step 4: Commit** `git add -- src package.json package-lock.json && git commit -m "ui: Pustaka aset and LottieFiles connection"`

### Task 10: Docs and live check

**Files:**
- Modify: `CLAUDE.md` (Pipeline table row for video, a "Lottie assets" paragraph like the Lemo one), `README.md` (Indonesian section "Aset Lottie"), spec status line.

- [x] **Step 1: Write the docs**: where the library lives, the official MCP and its limits, the fixed-document rule, licence handling, `aset-lisensi.txt`, live test command `cd src-tauri && cargo test live_lottiefiles -- --ignored --nocapture`.
- [ ] **Step 2: Run the live tests by hand** on Fauzi's computer: `live_lottiefiles_search_and_download`, then one real project (3 scenes) end to end; record time, Claude cost and number of LottieFiles requests in `CLAUDE.md`.
- [x] **Step 3: Run everything**: `cd src-tauri && cargo test && cargo clippy`, `cd renderer && node --test`, `npm run build` — Expected: all PASS.
- [x] **Step 4: Commit** `git add -- CLAUDE.md README.md docs && git commit -m "docs: Lottie assets"`
