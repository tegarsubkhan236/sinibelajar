# Gaya animasi per workspace dan paginasi suara (design)

Date: 2026-12-16. Status: approved by the user, with option 2 for "best skill" (revised 2026-12-16 after a spike).

## Intent

SiniBelajar makes educational animation videos where Claude writes one Remotion (React/SVG/CSS) scene per narration scene. Today the look is controlled by one free-text field, "Aturan visual", per workspace, and Claude receives it with a ten-line system prompt. The user wants:

1. A **list of animation styles** in the workspace settings, taken from the usual "types of animation by visual style" (Flat Design, Cartoon, Anime, Realistic, Stylized 3D, Low Poly, Isometric, Whiteboard, Paper Cutout, Pixel Art and others). Each style shows a **short preview**. The chosen style decides how every video of the workspace looks, so a channel keeps one consistent look without the user rewriting rules.
2. Claude must **use the best available craft knowledge** when writing the scenes of the chosen style.
3. The **voice list** in workspace settings shows **5 voices per page** with pagination.

Why: consistent channel identity, no re-typing of visual rules, and better looking scenes than the current generic prompt gives.

## Goals

- One active style per workspace (user's choice "B"), chosen from visual cards that each play a 2-3 second preview.
- Claude reads the Remotion skills and the chosen style's guide and example from disk before writing each scene, with read access limited to those folders.
- A Settings switch "Claude membaca skill" (default on). Off = the same files are pasted into the prompt instead (option 1): cheaper, no tools.
- 13 styles plus "Gaya sendiri" (the existing free-text rules), so old workspaces keep working unchanged.
- Each style carries a technique guide and one proven example scene, stored as files that Claude reads (or that are pasted in when the switch is off).
- The previews are rendered from those same example scenes with the app's own renderer, so a preview shows what the pipeline can really produce.
- Voice list: 5 per page, Sebelumnya / Berikutnya, page number, replacing the "load more" list.

## Non-goals

- No per-project style (chosen against in favour of one style per workspace).
- Changing the style does not mark existing videos as outdated and does not re-render anything by itself. The user presses "Buat ulang video"; unchanged-looking scenes are re-written because the style is part of the scene hash.
- No image generation, no photos, fonts or external files: the renderer's validator forbids them and that stays.
- No user-created styles in this change (only the 13 presets and "Gaya sendiri"). Not editing the guides in the UI.
- No second AI pass that looks at rendered frames.
- No total page count for voices: Fish Audio does not give one.

## Anti-goals (would make it a failure even if it runs)

- Claude copying the example scene's content or text into the user's video. The prompt must say the example shows technique and level of detail only.
- Realistic / Anime / Stylized 3D promising more than code can draw. Their cards say "mendekati" (approximation) in the summary; the guides aim for the closest SVG/CSS result (semi-realistic shading, thick outlines and two-tone cel shading, perspective and soft shadows).
- A style change silently breaking old workspaces or old projects.

## Constraints

- Today the Claude call runs `claude -p --safe-mode --tools ""`: no files. The scene call must change to let Claude **read** the skill files, and only those. Spike result (Claude CLI 2.1.348, 2026-12-16): `--tools Read --allowed-tools Read` lets Claude read ANY file on the disk (it read a file outside the folder), so a blanket Read is not acceptable. `--tools Read --allowed-tools "Read(./skills/**)" --permission-prompts none` with the working directory set to the folder reads the allowed files and **denies** everything outside (reported in `permission_denials`). That scoped form is the only allowed form. A read-only call took 3 turns.
- Scene code may import only `react` and `remotion`, no `Img`/`Audio`/`Video`/`staticFile`, no network, no external fonts; all motion from `useCurrentFrame()` (`renderer/validate.mjs`). Every example scene must pass the validator.
- Cost: with reading on, each scene request needs about 3 turns instead of 1 and loads the files read, so expect clearly more tokens and time per scene than today (to be measured in the spike and told to the user). Keep an example under about 70 lines and a guide under about 25 lines so a read stays small. Skill files must not be read in full by default: the prompt names the exact files.
- UI text is Indonesian; prompts are Indonesian (as today); Windows; the renderer folder is found at compile time, so the example files can be embedded with `include_str!`.
- Workspaces already on disk have no style field.
- Fish Audio's voice list answers by page and says `has_more`; it does not give a total.

## Approaches considered

For "use the best skill":

1. **Embedded style guides plus example scene.** Deterministic, cheap, works with no tools. The assistant recommended it; the user chose option 2 instead. Kept as the fallback mode (see Settings switch).
2. **Let Claude read the repo skills at run time (chosen by the user).** Claude opens the Remotion skills and the style files itself, so it can follow their links and read only what the scene needs. Costs more turns and tokens per scene, is slower, and is less predictable than option 1. Made safe by the path-scoped Read permission above: the working directory is the repo root and only `.claude/skills/remotion-*/**` and `renderer/styles/**` are readable. *(Amended: Claude's cwd is a copied skill pack dir (`skillpack` next to `settings.json`, folders `./skills` and `./styles`, rules `Read(./skills/**)` and `Read(./styles/**)`) because files inside the cwd are readable regardless of the Read rule; never the repo root.)* Unconfirmed until the first task: that `--json-schema` structured output still works while a tool is enabled.
3. **Option 1 plus a review pass on rendered frames.** Could raise quality but adds a Claude call per scene and needs image reading. Deferred; not rejected forever.

For previews: static CSS/SVG thumbnails (cheap but not truthful), or looping videos rendered from the real example scenes (truthful, ships about 1-2 MB of files). Chosen: looping videos.

For "one style per workspace" vs per project: the user chose one per workspace.

## Design

### Style catalogue

A new module `styles.rs` holds the list, in this order, each with `id`, `name`, `summary` (one Indonesian line, shown on the card):

`flat-design`, `cartoon`, `anime`, `realistic`, `stylized-3d`, `low-poly`, `isometric`, `whiteboard`, `paper-cutout`, `pixel-art`, `motion-infographic`, `notebook` (Kertas Buku Tulis, today's look), `doodle-line`. Plus the special id `custom` ("Gaya sendiri").

Per style two files under `renderer/styles/`: `<id>.md` (the technique guide, Indonesian) and `<id>.tsx` (the example scene). They are read from disk at run time from the repo (the renderer folder is already found through `CARGO_MANIFEST_DIR`, and its parent is the repo root), by Claude when reading is on, and by Rust when the switch is off or when the scene hash is computed. A unit test checks every listed id has a non-empty guide and example, and a Node test (`renderer/styles.test.mjs`) runs `validateScene` on every example.

Guide content (what the builder writes, per style): palette and shape rules, outline and shading rules, how things move (easing, stepping, staggering), what to avoid, and the typical Remotion technique (for example Whiteboard: draw strokes with `strokeDasharray`/`strokeDashoffset` driven by the frame, hand-drawn wobble from `random()`; Paper Cutout: layered shapes with offset shadows, slight rotation and motion stepped at about 8-12 fps; Pixel Art: grid of rects with `shapeRendering="crispEdges"` and frame stepping; Isometric: a fixed 2:1 projection helper; Low Poly: triangles with per-face shade). The prompt tells Claude to read `.claude/skills/remotion-best-practices/SKILL.md` and `.claude/skills/remotion-markup/SKILL.md` (and follow only the links it needs inside `.claude/skills/remotion-*`) before writing. The short universal rules already in `SYSTEM` stay (they are the app's hard rules and the skills must not override them: imports, no network, no external files).

### Data

`Workspace` gets `animation_style: String` with `#[serde(default = "custom")]`: a workspace file without the field becomes `custom`, so its existing "Aturan visual" keeps being the only rule. New workspaces default to `notebook`. `visual_rules` stays; with a preset style it becomes "Catatan tambahan" appended after the style block. Unknown ids on disk fall back to `custom` behaviour (never an error).

### Prompt

`scenes::build_scene_input` builds the visual part as:

- `custom`: exactly today's text (`Aturan visual: <visual_rules>`).
- preset, reading on: `Gaya animasi: <name>`, then the exact paths to read first (the two skill files, `renderer/styles/<id>.md`, `renderer/styles/<id>.tsx`), the sentence that the example shows technique and level of detail only and must not be copied, that the app's hard rules in the system prompt win over anything in the files, then `Catatan tambahan pengguna: <visual_rules>` when not blank.
- preset, reading off: the same, but the guide and the example are pasted in the prompt instead of paths, and no tools are given.

`narration::build_input` adds one line `Gaya animasi: <name> - <summary>` to the instruction for the `visual` field, so scene descriptions suit the style (no "foto" in a flat video). Not the whole guide.

The scene hash (the reuse manifest in `scenes.rs`) includes the style id and a hash of its guide and example text. Switching style, or editing a guide in a later version, makes every scene count as changed. Reuse of unchanged scenes keeps working inside one style.

### Claude runner

`claude.rs` gets a second entry point next to `ask`: one that runs with the working directory set to the repo root (see the amendment above: it is the skill pack dir), `--tools Read`, `--allowed-tools` with one `Read(./...)` rule per readable folder, `--permission-prompts none`, and still `--safe-mode`, `--no-session-persistence`, the JSON schema and the system prompt. It reads `permission_denials` from the reply and turns a denial of a path outside the allowed folders into an error in the log (never a silent success). `ask` itself (no tools) is unchanged and still used by narration and caption. The scene step uses the new entry point only when the Settings switch is on and the style is not `custom`.

If Claude cannot read a file (missing, denied), the scene is still written from the prompt; the file list in the prompt is checked on the Rust side first (missing style files are an error before any call).

### Previews

`renderer/make-previews.mjs` renders each `styles/<id>.tsx` through the existing `render.mjs render` path (one scene, 75 frames, 640x360, 30 fps) to `public/styles/<id>.mp4`. The mp4 files are committed. The script is run by hand when an example changes; it is not part of `npm run build`. Example scenes are written so frame 0 is not empty and the last frame is a clean end, so the loop looks fine.

### Workspace screen

A "Gaya animasi" section replaces the top of the visual rules field:

```
Gaya animasi
[ Flat Design ]  [ Cartoon ]  [ Anime ]  [ Realistic ] ...   (grid of cards)
  card = looping 16:9 preview, name, one-line summary, radio
Gaya sendiri  -> shows the "Aturan visual" textarea
Catatan visual tambahan (opsional) - textarea, shown for presets
Note: berlaku untuk video yang dibuat atau dibuat ulang setelah ini
```

Previews play on hover/keyboard focus and for the selected card; otherwise they show a still frame (`#t=1`). Selecting a card sets `animation_style` in the draft and is saved with the normal "Simpan" of the workspace form. A new command `list_styles` returns `id`, `name`, `summary` for the cards.

### Settings

One new app setting `claude_reads_skills` (default true) in `settings.json`, with a checkbox in the Settings dialog: "Claude membaca skill saat membuat animasi" with the line that it gives better scenes but uses more Claude usage and time.

### Voice list

`fish.rs` `PAGE_SIZE` becomes 5. `VoicePicker.tsx` stops accumulating pages: it shows only the current page, with Sebelumnya (disabled on page 1), the text "Halaman N", and Berikutnya (disabled when `has_more` is false). Changing the search text or language goes back to page 1. Sample audio still plays one at a time and pauses when the page changes.

## Testing

- **Spike first (task 1):** against the real Claude CLI, with the real scene JSON schema: does `structured_output` still come back with `--tools Read` enabled; do the denied paths show in `permission_denials`; how many turns and how much cost for one scene with reading versus today's call. This decides whether the design stands; if structured output breaks, stop and come back to the user (fallback: option 1).
- Rust: the runner builds exactly the scoped argument list (no unscoped `Read`, no write/shell tools, `--permission-prompts none`); a denial outside the allowed folders is an error; arguments are checked by a unit test on the argument builder, no CLI needed.

- Rust: catalogue integrity (ids unique, every id has guide and example, `custom` handled); `build_scene_input` for `custom` is identical to today's output (regression), for a preset contains name, guide, example, the no-copy sentence and the extra notes; a different style gives a different scene hash and the same style gives the same; a workspace JSON without `animation_style` loads as `custom`; narration input mentions the style.
- Node: `styles.test.mjs` validates all examples with `validateScene` (fast).
- Manual, once, with the real renderer: run `make-previews.mjs`, look at all 13 previews; one real "Buat video" in a non-default style to see that Claude follows the guide (cannot be automated; needs the user's Claude login).
- Frontend: `tsc`, build, and a headless screenshot of the new section and the voice pager.

## What is left to the builder (my calls, marked as such)

- The exact wording of the 13 guides and the demo content of the examples (a short generic educational demo, for example a ball rolling down a slope with a title), as long as each stays within the size limits above.
- The card grid layout and the preview hover behaviour.
- File names inside `renderer/styles/` follow the ids above.
- Whether `Doodle Garis` and `Motion Infographic` stay named like that: my choice for the "dan lain-lain" part of the list; renaming is a one-line change.
