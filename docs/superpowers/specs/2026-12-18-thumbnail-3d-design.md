# Thumbnail 3D design (Dec 18, 2026)

Fauzi: "Gambar thumbnail nya nggak bagus" — both the picture and the text. Today the thumbnail is a
frame cut from the first seconds of the video with the full caption title written over it from a
fixed template.

## Decisions

1. **A dedicated 3D thumbnail scene.** After the caption step, Claude writes one Remotion scene in
   the Dunia 3D style made to be a still picture: one main subject, close up, big and bright,
   on the side away from the text. In the same reply Claude gives a short thumbnail text
   (`teks`, at most 5 words / 32 characters, not the full title) and one word of it to highlight
   (`sorot`). The app, not Claude, draws the text (`renderer/TeksThumbnail.tsx`): heavy uppercase
   letters, white with a thick dark outline, the highlighted word in yellow, on a dark gradient.
   - Stored per project: `thumbnail-adegan.tsx` and `thumbnail-rancangan.json`
     (`hash`, `teks`, `sorot`, `teks_pengguna`, `catatan`).
   - The hash covers the narration scenes (title, visual), the orientation and the style files, so
     a caption rerun with the same narration asks Claude nothing.
   - The scene is checked by rendering it (validator with `wajib3D`, then `renderStill` of the last
     frame of a 30-frame composition). 3 attempts like a video scene, the previous error sent back.
   - Paste mode only (guide and example in the prompt, no tools), so it is one short call.
   - It never fails the caption step: a failure is a note (`catatan`) and the old template is used.
   - The text can be edited in the app (re-render only, no Claude). An edited text is kept when the
     scene is written again. "Buat ulang gambar" asks Claude again.
2. **Own upload wins.** "Unggah thumbnail sendiri" per project: converted with ffmpeg to a JPEG at
   the thumbnail size (cover crop), under 2 MB, saved as `thumbnail-sendiri.jpg`. While it exists
   it is the thumbnail and nothing redraws over it. "Hapus unggahan" goes back to the generated one.
3. **Sizes.** 16:9 and 1:1 projects: 1920x1080. 9:16 (Shorts): 1080x1920. Rendered at the video
   size with `scale: 1.5`. Kept under 2 MB (YouTube's limit was 2 MB until Oct 2025; it is now
   50 MB on desktop, 2 MiB for Movies) by lowering JPEG quality if needed.
4. **Shorts on YouTube.** `thumbnails.set` docs: for a Short, call it only after
   `processingDetails.processingStatus` is `succeeded`, or it might not apply. For a new 9:16
   upload the app polls `videos.list?part=processingDetails` (up to 20 times, 15 s apart) before
   setting the thumbnail; if processing is still running the thumbnail is sent anyway and a note
   says to check it in Studio.

Order of the thumbnail: own upload → 3D scene + text → frame + template (today's) → plain frame.

## Cost

One Claude call per narration, paste mode: about 3k input tokens and 1.5–2.5k output tokens,
roughly $0.01–0.04 with the default model, up to 3 attempts when the check fails.
Editing the text or the title costs nothing.
