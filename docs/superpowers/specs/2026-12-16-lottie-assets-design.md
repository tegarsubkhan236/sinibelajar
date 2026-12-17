# Aset animasi Lottie untuk adegan Remotion (design)

Date: 2026-12-16. Status: draft. The user decided (2026-12-16): assets are searched and downloaded inside the app; Lottie is part of the Remotion engine, with no on/off switch. The user then chose LottieFiles as the only source and wants it used automatically while a video is made (2026-12-16). This uses LottieFiles' official MCP server; one fact about it is still unverified and is checked by the first task of the plan (see Risks). Nothing is implemented.

## Intent

The user finds the Remotion videos stiff: they look like "SVG shapes being moved", not like smooth cartoon animation. The cause is structural. Every scene is drawn from scratch by Claude with SVG/CSS, and the validator (`renderer/validate.mjs`) forbids images, video, `staticFile` and any module other than `react` and `remotion`, so a character can only be a handful of shapes that are translated, rotated and scaled.

Lottie files are vector animations made by animators (After Effects, LottieFiles, Rive exports and similar). They carry real character animation: blinks, walk cycles, squash and stretch, overlapping motion. A throwaway demo rendered on 2026-12-16 with `@remotion/lottie` 4.0.550 (a monster and a starfish from the lottie-web test files, title, slow zoom, a slide transition) showed the look the user wants.

Why: cartoon-like motion at the same low cost per video as today, without giving up the Remotion pipeline (fast, cheap, deterministic, testable).

## Goals

- **Automatic LottieFiles use during the video step:** for each scene the app searches LottieFiles' free public library with keywords for that scene, downloads the best few results, checks them, keeps them in a local cache (the **asset library**) with their licence recorded, and offers them to Claude for that scene. No manual step per video.
- The user signs in to LottieFiles once in Settings (OAuth in the browser, like the YouTube connection).
- Manual search in the app and importing a local `.json` file stay possible for extra or own files.
- Claude can place library assets in a scene through one app-owned component, next to its own SVG/CSS drawing, text and charts.
- Claude chooses assets from a short catalogue (id, title, tags, description, size, length, loops or not); it never sees or edits the JSON.
- Assets are checked on import, so a scene can only use files that are known, local and safe to render.
- Works with all 13 styles and with "Gaya sendiri"; does not change Lemo.
- Lottie is always part of the Remotion engine: no switch. A finished video is never changed by itself; the next run of the video step rewrites its scenes with assets available (see Existing workspaces and scenes).
- An export package lists the assets used and their licences, so attribution is easy when a licence asks for it.

## Non-goals

- Claude never talks to LottieFiles and gets no LottieFiles tool: the app (Rust) searches and downloads with a fixed read-only query, and Claude only chooses from what the app offers.
- No premium LottieFiles animations, no LottieFiles uploads, no changes to the user's LottieFiles workspace.
- No unofficial LottieFiles endpoints and no scraping of lottiefiles.com pages.
- No Lottie editing in the app (colours, layers, text). A later change may add colour swaps.
- No AI-generated images or video, no photos.
- No new rule that every scene must contain an asset; Claude may still draw a scene purely in code.
- No character "casting" per project (pinning one character for a whole video). Noted as a likely follow-up.

## Anti-goals

- An asset with an unknown or missing licence reaching a published video.
- A Lottie file running code: Lottie "expressions" are JavaScript evaluated by lottie-web, so a file with expressions is rejected at import, never rendered.
- A scene reaching files outside the library (other disk files, network) through the asset path.
- Breaking an existing workspace, a finished video or the Lemo engine.

## Constraints

- Remotion and `@remotion/lottie` stay pinned at 4.0.550 (same as `renderer/package.json`), plus `lottie-web` as its peer.
- `@remotion/lottie` renders frame-accurately from `useCurrentFrame()`, so renders stay deterministic.
- The validator's rules stay in force: no `staticFile`, no `fetch`, no `Img`. Assets reach the scene as imported JSON modules, not as fetched URLs.
- The renderer folder is read from the repo at compile time; the library lives next to `settings.json` (`%APPDATA%\com.tegarsubkhan236.sinibelajar\`), like `skillpack/` and `lemo-opuscar/`.
- Claude's scene call keeps its scoped tools (`Read(./skills/**)`, `Read(./styles/**)` in read mode, no tools in paste mode).
- UI text and prompts in Indonesian; Windows.

## Approaches considered

1. **Lottie as an add-on to the Remotion engine (recommended).** One more component Claude may use inside the existing scene code. Everything else (scene hash, check render, fallback, combine, thumbnails) is reused. Smallest change, keeps cost per video near today's, and lets text, diagrams and charts stay code-drawn next to an animated character.
2. **A third video engine "Lottie".** A separate pipeline where scenes are assembled from assets by a fixed template (no free code). More predictable, but loses everything code scenes do well (diagrams, charts, highlighted text), duplicates the engine switch and the pipeline, and needs its own tests.
3. **Asset sprites without Lottie** (PNG sequences or sprite sheets). Needs image loading in the validator, much larger files, no vector sharpness. Rejected.

**Decided by the user:** add-on (1), with no switch: every Remotion workspace gets the asset catalogue.

Asset source. Research on 2026-12-16:

1. **LottieFiles through its official MCP server (chosen by the user).** `https://mcp.lottiefiles.com/mcp`, Streamable HTTP, OAuth 2.1 with PKCE and the user's own LottieFiles account (free account; no paid plan named in the docs; no API key). One scope, `mcp:full` (same access as the user). Access tokens last 10 minutes and rotate through refresh tokens; idle sessions end after 30 minutes. Limits: 60 requests per second (HTTP 429 with `Retry-After` above that); `graphql_execute` documents are capped at depth 10, responses at 1 MB, upstream calls at 30 s; no subscriptions. Tools: `operations_list`, `schema_search`, `schema_details`, `graphql_execute` ("executes a complete GraphQL document against the LottieFiles API with your account's permissions"). LottieFiles' docs say not to scrape or enumerate the animation library and to use the MCP server or the website instead, and the Fair Usage Policy allows automated search and download only "through our official plugins, integrations and APIs within their limits"; the MCP server is such an official channel. Free public animations are under the Lottie Simple License: commercial use, modification and publishing allowed, attribution optional; not allowed: collecting or compiling Files from LottieFiles to build a competing service. A per-user cache of the animations used in that user's own videos is not a competing service.
2. **IconScout Lottie API** (official REST, free key, about 50 downloads a month free). Not chosen; it can be added later behind the same source interface.
3. **The undocumented anonymous GraphQL endpoint.** Rejected: not an official API under the Fair Usage Policy.

**Unverified (checked first, see Risks):** the docs do not list the GraphQL operations. A third-party check (Oct 2026) saw an operation `searchPublicAnimations(query, first)` with fields `id`, `name`, `jsonUrl`, `lottieUrl`, `url`, `createdBy { username }` on the GraphQL API that the MCP server exposes. Whether the MCP's `graphql_execute` allows that public-library search for a signed-in user, and whether `jsonUrl` downloads the Lottie JSON, must be confirmed with a real account before any other work.

## Design

### Library on disk

```
<app data>/lottie/
  library.json          # catalogue, written only by the app
  files/<id>.json       # the Lottie file, as imported (id = first 12 hex of its sha256)
```

`library.json`, one entry per asset:

| field | meaning |
|---|---|
| `id` | content hash prefix; also the file name |
| `title` | short Indonesian name, e.g. "Monster ungu berkedip" |
| `description` | one line Claude reads: what is shown and what it does |
| `tags` | free words: `karakter`, `hewan`, `latar`, `ikon`, `sains`, plus optional style ids (`cartoon`, `flat-design`, …) |
| `width`, `height`, `fps`, `frames` | from the file (`w`, `h`, `fr`, `op - ip`) |
| `loops` | the user's answer at import: does the end flow back into the start |
| `has_background` | the user's answer: does the animation paint a full background |
| `source_url`, `author` | as the user typed them (may be empty for own work) |
| `source` | `lottiefiles` or `file` (imported by hand) |
| `licence` | one of `lottie-simple`, `cc0`, `cc-by`, `own`, `purchased`, `other`; filled from the source, required for files |
| `licence_note` | free text, required for `other`, `cc-by` (the attribution line) and `purchased` |
| `imported_at`, `sha256`, `bytes` | bookkeeping |

The user can edit title, description, tags, loops, background and licence fields later. Editing metadata does not change the id; replacing the file does.

### LottieFiles connection (Rust, `lottiefiles.rs`)

- **Sign-in:** an MCP client over Streamable HTTP, written in Rust with `ureq` (no new runtime). OAuth 2.1 with PKCE and a loopback redirect (`127.0.0.1:<random port>`), discovered from the server's OAuth metadata (standard MCP authorization), client registered dynamically or by client metadata document as the server supports. Reuse the loopback, PKCE and fake-server pieces of `youtube.rs`. Refresh token in the Credential Manager (`secrets.rs`); only the LottieFiles username is cached in `lottiefiles.json` next to `settings.json`. Settings shows **Hubungkan LottieFiles** / **Putuskan**. `Endpoints` injectable, so tests run against a local fake MCP server (`testserver.rs`).
- **Fixed queries only:** the app sends exactly two GraphQL documents through `graphql_execute`, written as constants in the code: the public search (query text, page size) and, if needed, an animation-by-id lookup. No mutations ever: the client refuses any document that is not one of these constants, because `mcp:full` would also allow changes to the user's LottieFiles workspace. Claude never sees the token or the MCP server.
- **Download:** a plain HTTPS GET of the `jsonUrl` (or the URL the lookup returns) for one chosen hit; the host must be a LottieFiles host (allow-list in code); size cap as in the import checks; then the import checks below.
- **Limits:** at most one request in flight, a small spacing between calls, `Retry-After` honoured on 429, and a per-video cap (default 8 searches and 24 downloads, builder may tune) so a long video cannot hammer the service. Session expiry and 401 trigger one token refresh, then an Indonesian error asking to reconnect.

### Automatic assets per scene (video step)

1. **Keywords:** the narration step's JSON schema gains `lottie_keywords` per scene: 1 to 3 short English search terms for things that can be shown as an animation (LottieFiles is tagged in English). Old `narration.json` files without the field: the video step asks Claude once for the keywords of all scenes (one small call, no tools) and stores them next to the scenes.
2. **Search and cache:** for each scene whose scene code cannot be reused, the app first looks in the cache for assets already tagged with those keywords; if fewer than 3 match, it searches LottieFiles for each keyword (first page, 8 hits), skips premium or non-free hits, downloads up to 3 new ones per scene, runs the import checks, and stores passing files in the library with `source = lottiefiles`, `licence = lottie-simple`, title, author, page URL and the keywords as tags.
3. **Offer:** the catalogue block for that scene lists the scene's matching assets first (from search and cache), then style-tagged library assets, up to the catalogue limit. Claude may use them or none.
4. **Failures never stop the video:** not connected, offline, quota, a refused file or a timeout only mean fewer assets; the scene is written with whatever is in the cache, else code-only. The video step's result line says how many assets came from LottieFiles and, when it could not search, why ("LottieFiles belum terhubung", "Tidak bisa menghubungi LottieFiles").
5. **Progress:** the video step reports "Mencari aset LottieFiles untuk adegan N" before each scene's Claude call.

### Manual search and import

The **Pustaka aset** page keeps a **Cari** tab that runs the same fixed search for the user, with **Tambah** per result, and **Impor file Lottie** for own or purchased files (licence required). These add to the same library.

### Import checks (Rust, `lottie.rs`)

A file is refused, with an Indonesian reason, when any of these is true:

- not valid JSON, or missing `v`, `w`, `h`, `fr`, `ip`, `op`, `layers`;
- larger than 3 MB (builder may tune);
- contains an expression: any object with a string-valued `x` key inside layers or assets;
- has an image asset whose `p` is not a `data:image/png|jpeg|webp;base64,` URI, or whose `u` is non-empty (external file or URL);
- has a `fonts.list` entry with an `fPath` (external font), or text layers whose font is not a system font name (builder may simplify to "text layers with fonts are refused");
- frames or size are zero or absurd (more than 10 minutes, larger than 8000 px).

Duplicates (same sha256) are reported as "sudah ada" and keep the existing entry.

### What Claude sees

When the library is not empty, the scene prompt (`scenes::build_scene_input`) gains an **Aset Lottie** block:

```
Aset Lottie yang boleh dipakai (pakai <Aset id="..."/> dari "./aset"):
- a1b2c3d4e5f6 | Monster ungu berkedip | karakter, cartoon | 1280x1024, 9,7 dtk, berulang, ada latar
  Monster berkubah ungu berkedip dan meneteskan lendir.
...
```

Catalogue filter, in order: assets tagged with the workspace's style id, then assets with no style tag; at most 40 entries (builder may tune) ranked by how many tag/description words match the scene's title, narration and visual text. In paste mode the block is pasted; in read mode it is pasted as well (it is short, and it avoids a new readable folder).

System prompt additions (Indonesian, short): use an asset when the narration calls for a character, animal, object or effect it shows; do not stretch it out of its aspect ratio; keep it inside the frame; combine it with code-drawn text and diagrams; one or two assets per scene is plenty; never invent ids.

### The scene-side component

Scenes import one app-owned module: `import { Aset } from "./aset";`

```tsx
<Aset
  id="a1b2c3d4e5f6"        // string literal from the catalogue
  style={{...}}             // position and size, as any element
  loop                      // optional; default from library `loops`
  playbackRate={1}          // optional, 0.25..4
  startFrom={0}             // optional, frame offset inside the animation
/>
```

`Aset` wraps `@remotion/lottie`'s `<Lottie>`; it keeps the asset's aspect ratio (`preserveAspectRatio` meet) unless the scene sets both width and height explicitly.

### Renderer changes (`renderer/`)

- `package.json`: add `@remotion/lottie@4.0.550` and `lottie-web`.
- `validate.mjs`: `validateScene(source, { assetIds })`.
  - Allowed modules become `react`, `remotion` and the relative module `./aset` (exactly that string). `@remotion/lottie` and `lottie-web` stay forbidden in scene code, so all Lottie use goes through `Aset`.
  - Every `<Aset>` must have an `id` attribute that is a string literal in `assetIds`; a spread (`{...props}`) on `Aset` or an id from an expression is an error ("id aset harus ditulis langsung"). Unknown id: "Aset ... tidak ada di pustaka".
  - With an empty `assetIds` (empty library) `./aset` is not allowed.
- `render.mjs`: the job gains `assets: [{ id, file, loops }]` (only the assets the job's scenes use, resolved by Rust). `writeProject` copies each file into `jobDir/assets/<id>.json` and writes `jobDir/aset.tsx`: static `import` of each copied JSON and a map from id to data. Scenes in `jobDir` then import `./aset`. No fetch, no `staticFile`, no `delayRender`.
- `Fallback.tsx` unchanged.

### Rust changes

- `lottie.rs` (new): library path, `import(path, meta)`, `update_meta`, `remove`, `list`, checks above, `catalogue_for(workspace, scene)`, `fingerprint(ids)`.
- `scenes.rs`: add the catalogue block and the system rules; pass `assetIds` to the check job; after a scene is accepted, collect the ids it uses (same AST walk as the validator, exposed by `render.mjs check` in its `done` message, or a regex over `<Aset id="...">` as the builder prefers) and store them in the scene manifest.
- Scene hash: add a fixed marker `lottie-v1`, and store in the scene manifest the ids and sha256 of the assets each scene used. The catalogue itself is not in the hash, so adding an asset to the library does not rewrite every scene. A scene is reused only while its assets still exist with the same sha256.
- Render job: resolve the used ids to library files; a missing file (asset deleted after the scene was written) fails the render with "Aset ... sudah dihapus dari pustaka. Buat ulang video." and marks that scene for regeneration.
- `export.rs`: write `aset-lisensi.txt` into the export folder when any asset was used: title, author, source, licence, attribution note.
- Commands: `connect_lottiefiles`, `disconnect_lottiefiles`, `lottiefiles_status`, `search_lottie`, `add_lottie_from_search`, `list_lottie_assets`, `import_lottie_asset`, `update_lottie_asset`, `remove_lottie_asset`, `preview_lottie_asset` (returns the JSON for the UI player). Add to `generate_handler!`.

### UI changes (Indonesian)

- New page **Pustaka aset** (sidebar entry next to Channel) with two tabs. **Cari**: a search box, 12 results per page with Sebelumnya / Berikutnya, each result shows its preview, title, author and licence, and a **Tambah** button. **Pustaka**: grid of library cards, each playing the asset with `lottie-web` in the webview (the app's own window, fine because the file passed the import checks), title, tags and a licence pill, with edit and delete (asks first, says which projects use it). **Impor file Lottie** (file picker, `.json` only) stays for own or purchased files.
- Add/import dialog: preview, title, description, tags, "berulang?", "ada latar?". For a search result the licence fields are filled and read-only; for a file the licence is a required select and "Simpan" is disabled until it is chosen.
- Settings: **Hubungkan LottieFiles** with the signed-in username, and **Putuskan**. `connect_lottiefiles` takes the single job slot, like `connect_youtube`, so `cancel_job` stops the wait.
- Workspace settings: a line under the style picker saying how many library assets match the chosen style, with a link to **Pustaka aset**. Nothing to switch.
- Project page, video step: the scene list shows which assets each scene used.

### Fit with styles and engines

- Styles: the catalogue prefers assets tagged with the workspace's style id; each style guide gets one optional line on how assets should sit in that style (e.g. Whiteboard: place assets on white without a card; Pixel Art: use assets sparingly, they will not be pixelated). Example scenes stay code-only so the previews do not depend on the user's library.
- `custom`: assets with no style tag plus all tagged ones.
- Lemo: unchanged; Lemo films never use the library.

### Existing workspaces and scenes

- No workspace field is added, so old workspace files load unchanged.
- Finished videos and their files stay as they are; nothing re-renders by itself.
- Because the scene hash gains the `lottie-v1` marker, the next run of the video step in an existing project rewrites all its scenes (one Claude call per scene, as after a style change), so old projects get assets too. The video step card says so before the user runs it ("Semua adegan akan ditulis ulang agar bisa memakai aset Lottie").
- With an empty library, scenes are code-only exactly as today; the video step shows a hint linking to **Pustaka aset**.

## Testing

- `renderer/validate.test.mjs`: allowed id passes; unknown id fails; id from an expression fails; spread on `Aset` fails; importing `@remotion/lottie` or `lottie-web` directly fails; `./aset` without `assetIds` fails; old fixtures still pass unchanged.
- `renderer/render.test.mjs`: one real render of a fixture scene using a small, original Lottie fixture written for the tests (`renderer/fixtures/lottie-dot.json`, a bouncing dot, licence `own`), checks the mp4 exists with the expected frame count, and a `check` run that renders three stills.
- `src-tauri` `lottie.rs` unit tests: valid file imports with the right metadata; refused for expressions, external image, external font, too large, bad JSON, missing licence; duplicate keeps the first; metadata edit keeps the id.
- `scenes.rs`: catalogue block appears only when the library is non-empty; style filter and ranking; the `lottie-v1` marker changes old hashes once; adding a library asset reuses existing scenes; a scene whose asset file changed or was removed is regenerated; a render with a deleted asset fails with the Indonesian message.
- `lottiefiles.rs`, against a fake MCP + OAuth server: login with PKCE and loopback; token refresh on 401; only the fixed documents are ever sent (a test asserts every request body); free-only filter; download host allow-list; 429 with `Retry-After`; per-video caps; tokens never appear in errors or logs.
- Video step with a fake LottieFiles: assets found and offered per scene; cache hit skips the search; not connected and offline both still produce a video with a result note.
- Narration: `lottie_keywords` parsed; old files without it trigger the one keyword call.
- Live (`#[ignore]`, by hand): `cargo test live_lottiefiles -- --ignored` signs in with a real account, searches "cat", downloads one hit and passes the import checks.
- `export.rs`: `aset-lisensi.txt` written only when assets were used, with the attribution note.
- Live (`#[ignore]`, by hand): one real scene with two library assets through real Claude, `cargo test live_lottie -- --ignored`.
- UI: checked in a headless browser against `src/dev/mockTauri.ts` with mocked assets (as for Lemo); the frontend has no test runner.

## Risks

- **Unverified operation (gate):** if the MCP's `graphql_execute` cannot search the public library or return a downloadable JSON URL for a signed-in user, the automatic flow cannot be built officially. Task 1 of the plan checks this with a real account (Fauzi's), by hand, before anything else, and records the exact operation and fields here. If it fails, work stops and the options go back to the user: ask LottieFiles for API access, or IconScout.
- **Undocumented schema:** the GraphQL reference is "coming soon", so fields may change. The two fixed documents live in one file and the live test catches a change.
- **Broad scope:** `mcp:full` gives the app the user's full LottieFiles access; mitigated by the fixed-document rule and by saying so on the connect button's hint.
- **Token handling:** like YouTube, the refresh token is a secret in the Credential Manager only.

## Left to the builder

- Exact size, catalogue and ranking limits; whether text layers with system fonts are allowed.
- How the used ids are collected (renderer report or Rust regex).
- Card layout of the library page, following the dashboard redesign.
- Whether `lottie-web` in the webview uses the SVG or canvas renderer for previews.

## Open follow-ups (not in this change)

- Pin one character per project for visual continuity across scenes.
- Colour swaps per style palette.
- IconScout as a second source behind the same interface.

## Changes made while building (Dec 16)

These replace the parts above that say otherwise.

- **Keywords:** the narration schema is unchanged. The video step asks Claude once per video for 1 to 3 English search words per scene (`lottie_auto::KEYWORDS_SYSTEM`, no tools) and caches them in `lottie-keywords.json`, keyed by the scenes' text, so new and old narrations work the same way and a narration edit refreshes them. If that call fails the video goes on with words taken from the scene text.
- **A missing or changed asset** no longer stops the video: the scene whose asset is gone or whose sha256 changed is simply written again.
- **Where the catalogue goes:** the catalogue and the Aset rules are part of each scene's input, not of the system prompt, so a scene without assets gets exactly the old input.
- **Project file:** `Project.scene_assets` (asset ids by scene) and `Project.lottie_note` (why fewer assets were used, e.g. not connected) are saved after each video step, and shown on the video step.
- **Free-only filter:** the search document asks only for the free public library (`searchPublicAnimations`), so there is no premium flag to filter in the app.
- **Not checked against the real server yet:** the MCP tool's argument names (`query`, `variables`) and the GraphQL document are guesses until Task 1 runs with a real account.
