# Gaya animasi per workspace dan paginasi suara (design)

Date: 2026-12-16. Status: awaiting approval.

## Intent

SiniBelajar makes educational animation videos where Claude writes one Remotion (React/SVG/CSS) scene per narration scene. Today the look is controlled by one free-text field, "Aturan visual", per workspace, and Claude receives it with a ten-line system prompt. The user wants:

1. A **list of animation styles** in the workspace settings, taken from the usual "types of animation by visual style" (Flat Design, Cartoon, Anime, Realistic, Stylized 3D, Low Poly, Isometric, Whiteboard, Paper Cutout, Pixel Art and others). Each style shows a **short preview**. The chosen style decides how every video of the workspace looks, so a channel keeps one consistent look without the user rewriting rules.
2. Claude must **use the best available craft knowledge** when writing the scenes of the chosen style.
3. The **voice list** in workspace settings shows **5 voices per page** with pagination.

Why: consistent channel identity, no re-typing of visual rules, and better looking scenes than the current generic prompt gives.

## Goals

- One active style per workspace (user's choice "B"), chosen from visual cards that each play a 2-3 second preview.
- 13 styles plus "Gaya sendiri" (the existing free-text rules), so old workspaces keep working unchanged.
- Each style carries a technique guide and one proven example scene that are sent to Claude with every scene request.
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

- The Claude call in the app runs `claude -p --safe-mode --tools ""`: no skills, no files. Everything Claude should know has to be inside the prompt text. The repo skills under `.claude/skills` are for the developer only.
- Scene code may import only `react` and `remotion`, no `Img`/`Audio`/`Video`/`staticFile`, no network, no external fonts; all motion from `useCurrentFrame()` (`renderer/validate.mjs`). Every example scene must pass the validator.
- Token cost: the guide plus the example add roughly 1-2 thousand tokens to each scene request (and to each retry). Keep an example under about 70 lines and a guide under about 25 lines.
- UI text is Indonesian; prompts are Indonesian (as today); Windows; the renderer folder is found at compile time, so the example files can be embedded with `include_str!`.
- Workspaces already on disk have no style field.
- Fish Audio's voice list answers by page and says `has_more`; it does not give a total.

## Approaches considered

For "use the best skill":

1. **Embedded style guides plus example scene (chosen).** Deterministic, works in safe mode, same result every time, cheap enough. Costs the extra prompt tokens and is only as good as the guides written.
2. **Let Claude read the repo skills at run time.** Needs tools turned on and file access, slower and dearer, unpredictable, and gives the subprocess read access to the user's disk. Rejected.
3. **Option 1 plus a review pass on rendered frames.** Could raise quality but adds a Claude call per scene and needs image reading. Deferred; not rejected forever.

For previews: static CSS/SVG thumbnails (cheap but not truthful), or looping videos rendered from the real example scenes (truthful, ships about 1-2 MB of files). Chosen: looping videos.

For "one style per workspace" vs per project: the user chose one per workspace.

## Design

### Style catalogue

A new module `styles.rs` holds the list, in this order, each with `id`, `name`, `summary` (one Indonesian line, shown on the card):

`flat-design`, `cartoon`, `anime`, `realistic`, `stylized-3d`, `low-poly`, `isometric`, `whiteboard`, `paper-cutout`, `pixel-art`, `motion-infographic`, `notebook` (Kertas Buku Tulis, today's look), `doodle-line`. Plus the special id `custom` ("Gaya sendiri").

Per style two files under `renderer/styles/`: `<id>.md` (the technique guide, Indonesian) and `<id>.tsx` (the example scene). Both are embedded with `include_str!`, so the compiled app and the tests see exactly the files in the repo. A unit test checks every listed id has a non-empty guide and example, and a Node test (`renderer/styles.test.mjs`) runs `validateScene` on every example.

Guide content (what the builder writes, per style): palette and shape rules, outline and shading rules, how things move (easing, stepping, staggering), what to avoid, and the typical Remotion technique (for example Whiteboard: draw strokes with `strokeDasharray`/`strokeDashoffset` driven by the frame, hand-drawn wobble from `random()`; Paper Cutout: layered shapes with offset shadows, slight rotation and motion stepped at about 8-12 fps; Pixel Art: grid of rects with `shapeRendering="crispEdges"` and frame stepping; Isometric: a fixed 2:1 projection helper; Low Poly: triangles with per-face shade). One shared block of Remotion craft rules (timing with `spring`/`interpolate`, `Sequence`-style staggering by frame offsets, easing, safe margins, finishing before the last frame), distilled from the repo's `remotion-best-practices` and `remotion-markup` skills, goes into `SYSTEM` for every style.

### Data

`Workspace` gets `animation_style: String` with `#[serde(default = "custom")]`: a workspace file without the field becomes `custom`, so its existing "Aturan visual" keeps being the only rule. New workspaces default to `notebook`. `visual_rules` stays; with a preset style it becomes "Catatan tambahan" appended after the style block. Unknown ids on disk fall back to `custom` behaviour (never an error).

### Prompt

`scenes::build_scene_input` builds the visual part as:

- `custom`: exactly today's text (`Aturan visual: <visual_rules>`).
- preset: `Gaya animasi: <name>`, the guide, the sentence that the example shows technique and level of detail only and must not be copied, the example in a tsx block, then `Catatan tambahan pengguna: <visual_rules>` when it is not blank.

`narration::build_input` adds one line `Gaya animasi: <name> - <summary>` to the instruction for the `visual` field, so scene descriptions suit the style (no "foto" in a flat video). Not the whole guide.

The scene hash (the reuse manifest in `scenes.rs`) includes the style id and a hash of its guide and example text. Switching style, or editing a guide in a later version, makes every scene count as changed. Reuse of unchanged scenes keeps working inside one style.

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

### Voice list

`fish.rs` `PAGE_SIZE` becomes 5. `VoicePicker.tsx` stops accumulating pages: it shows only the current page, with Sebelumnya (disabled on page 1), the text "Halaman N", and Berikutnya (disabled when `has_more` is false). Changing the search text or language goes back to page 1. Sample audio still plays one at a time and pauses when the page changes.

## Testing

- Rust: catalogue integrity (ids unique, every id has guide and example, `custom` handled); `build_scene_input` for `custom` is identical to today's output (regression), for a preset contains name, guide, example, the no-copy sentence and the extra notes; a different style gives a different scene hash and the same style gives the same; a workspace JSON without `animation_style` loads as `custom`; narration input mentions the style.
- Node: `styles.test.mjs` validates all examples with `validateScene` (fast).
- Manual, once, with the real renderer: run `make-previews.mjs`, look at all 13 previews; one real "Buat video" in a non-default style to see that Claude follows the guide (cannot be automated; needs the user's Claude login).
- Frontend: `tsc`, build, and a headless screenshot of the new section and the voice pager.

## What is left to the builder (my calls, marked as such)

- The exact wording of the 13 guides and the demo content of the examples (a short generic educational demo, for example a ball rolling down a slope with a title), as long as each stays within the size limits above.
- The card grid layout and the preview hover behaviour.
- File names inside `renderer/styles/` follow the ids above.
- Whether `Doodle Garis` and `Motion Infographic` stay named like that: my choice for the "dan lain-lain" part of the list; renaming is a one-line change.
