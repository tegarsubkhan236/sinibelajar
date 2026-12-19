# Several voices and conversations with actors (2026-12-18)

Fauzi's request: "Repo saat ini hanya bisa pilih 1 suara, buat agar repo bisa generate beberapa suara, dan narasi nya dibuat agar bisa membuat percakapan lengkap dengan aktor dan ilustrasi aktor", and "Pastikan ada step untuk generate atau pilih aktor setelah generate narasi".

No questions were asked back; these defaults were chosen and can be changed.

## Decisions

- **Opt-in per workspace.** `Workspace.dialogue` (default off). Off: everything works as before, one narrator voice. On: the narration step asks Claude for a conversation (`DIALOGUE_SCHEMA`): each scene has `lines` of `{speaker, text}`. Narrator lines use the speaker `Narator` and the workspace voice. At most 6 speakers per project.
- **New step "Aktor" (cast) right after narration.** Order: narration → cast → audio → video → combine → caption → upload. It links each speaker to an actor: the user's earlier pick is kept, a workspace actor with the same name is reused, the rest are created by one Claude call (looks and personality). Then each actor without a current drawing is drawn. The user can pick another actor per speaker, pick a voice per actor and ask for a new drawing on the step's panel. With a plain narration the step finishes at once.
- **Actors live in the workspace** (`<workspace>/actors/actors.json`, separate from `workspace.json` so saving rules never races with the step), so the same character keeps its look and voice across projects (useful for a series).
- **Illustration = a Remotion component**, drawn once by Claude per actor and style with a fixed contract (`export default function Aktor(props: { bicara, ekspresi, arah })`, full body, transparent background, mouth moves while `bicara`). The renderer's `actor` mode validates it and writes a still for the UI. Scenes place it with `<Aktor id=... />` from `./aktor`; only `ekspresi`, `arah` and `style` are allowed. Drawing failures are notes, not step failures (the scene then draws the character itself from the description).
- **Mouth follows the voice, not the scene code.** The audio step writes per-line timings; the render job carries them per scene (`lines: [{actor, from, to}]` in frames) and `AdeganPercakapan` sets `bicara`. So a new voice or a new actor drawing does not force Claude to rewrite scenes, except through the scene hash, which includes the cast (actor ids + drawing hashes).
- **Voices.** Each actor has its own Fish Audio voice (picked with the same `VoicePicker`). A conversation scene is synthesized per line (cached by content hash like before) and joined with ffmpeg (0.35 s pause between lines). An actor without a voice stops the audio step with a clear message, rather than letting Fish pick a random voice per line.

## Anime actors (changed 2026-12-18)

A Gemini image option was tried first and then removed (its image API has no free tier). Anime
actors are now pictures the user makes on a free image website from prompts the app shows, and
uploads per actor; see "Actors" in `CLAUDE.md`.

## Not done

- No per-line emotion or speed for TTS.
- No lip-sync from the audio waveform: the mouth moves for the whole line.
- Renderer integration tests (`render.test.mjs`) and the live Fish Audio and Claude runs were not run in the cloud sandbox where this was built (no Chrome download, no key, no Claude login there).
