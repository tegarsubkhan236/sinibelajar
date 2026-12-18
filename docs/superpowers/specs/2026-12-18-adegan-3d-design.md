# Adegan 3D sebagai satu-satunya gaya Remotion

Date: 2026-12-18. Asked by Fauzi with a reference Short (a 3D explainer about a famous
building: golden-hour city, cut-aways to the foundations, pointer labels, number cards, small
title block top left, big yellow word-by-word captions). "Tambahkan dan jadikan default
remotion, hapus pilihan gaya remotion."

## Goal

Every Remotion video looks like that kind of Short: a 3D world explained with a moving camera.
The 13-style picker goes away.

## Decisions (defaults picked without asking)

- **The 3D kit belongs to the app**, not to Claude: `renderer/Dunia3D.tsx`, imported by scenes as
  `"./dunia3d"`. Claude composes scenes from it (camera keys, buildings, ground, soil layers,
  piles, lines, labels). This keeps lighting, shadows, sky, overlays and WebGL details right in
  every scene and keeps the scene code short.
- **Everything procedural.** No glTF/OBJ models, HDRIs, textures or fonts are downloaded, so there
  are no licences to track and nothing from the reference is copied. Facade windows, grass and
  water are drawn into `DataTexture`s from numbers.
- **Captions are drawn by the app**, not by Claude: `teks-kata.mjs` cuts the spoken text into 1-2
  word pieces and `TeksKata.tsx` draws them yellow with a black outline at about 70% height.
  Fish Audio returns no word timings, so a piece's time is estimated from its length inside the
  span where it is spoken (a whole scene for a narrator, each line for a conversation).
- **"Sumber" only when the narration names one.** The kit shows it; the guide tells Claude not
  to invent sources.
- **Aspect:** 9:16 (720x1280) already existed per workspace; it is now labeled for Shorts. 16:9
  stays the default for new workspaces, because older channels are landscape.
- **Old data:** `animation_style` in workspace files is ignored (serde) and not written again.
  The old default visual rules ("Gaya datar dan bersih, ...") load as empty. The scene hash
  marker changes to `dunia-3d-v1`, so every flat scene is rewritten once; the manifest stores
  `gaya` so the project page warns before that.
- **Actors stay 2D** (SVG drawings or uploaded pictures) and are placed over the 3D scene through
  `lapisan`. Claude-drawn actors get one fixed 2D style and are redrawn once; uploads are kept.
- **WebGL in headless Chrome:** `chromiumOptions: { gl: "angle" }` for check, actor and render.

## Safety

The validator allows `"./dunia3d"` and named imports from `three`, but no loaders, renderers,
render targets or cache (no file or network access through three), and no namespace or default
imports. Scenes must contain `<Adegan3D>`. Actor drawings cannot import the kit.

## Not done / open

- Real renders were not run in the cloud (Chrome download is blocked there). The 3D kit was
  type-checked and bundled with webpack, and the validator and caption code are tested, but how
  it looks and how fast it renders must be checked on Windows.
- Word timing is estimated, not measured. A later step could use Fish Audio's or another
  aligner's word timestamps if one becomes available.
