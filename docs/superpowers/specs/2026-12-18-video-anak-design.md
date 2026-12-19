# Video untuk anak (YouTube Kids) per project

Date: 2026-12-18, song mode added 2026-12-19. Asked by Fauzi: "Saya mempunyai 2 channel youtube, 1 biasa, 1 lagi untuk youtube kid. Sesuaikan repo ini agar bisa memenuhi kebutuhan saya." Then, in the same conversation: "Pastikan saat unggah ada pilihan untuk youtube kid", "Pilihan untuk anak bukan di workspace, tapi di tiap project", and "Tidak perlu multi channel, karena 1 channel bisa upload untuk yutub kid dan yutub biasa". Later: "Pastikan suport untuk konten lagu anak", "Untuk konten anak, tidak ada narasi dan suara tidak dari fish audio", "Saya ingin konten anak bernyanyi, lengkap dengan musik dan penyanyi", and, after looking at the options, "Gunakan ini: https://www.aisongmaker.io/id/tools/lyrics-to-song" and "Pasang di PR #10".

## Goal

One connected channel, as today. Each project says whether its video is made for kids. A kids project is written, drawn, captioned and uploaded the way YouTube expects for children's content; a regular project is unchanged.

## What YouTube says (checked Dec 18, 2026)

- `status.selfDeclaredMadeForKids` is how an API client marks a video as made for kids in `videos.insert` / `videos.update`; `status.madeForKids` is output only. <https://developers.google.com/youtube/v3/docs/videos>
- Developer Policies III.J.2.2.b: a Made for Kids video uploaded through the Data API from a non-child-directed client must set that parameter to `true`. The app is the creator's tool, not a child-directed client. <https://developers.google.com/youtube/terms/developer-policies>
- A channel's audience setting in Studio covers all its videos and a video's own setting overrides it, so one channel can hold both kinds; "review each video" is the channel setting that fits. <https://support.google.com/youtube/answer/9527654>
- On made-for-kids videos YouTube turns off comments, the notification bell, cards and end screens, personalized ads, the miniplayer, save to playlist / Watch Later and more. Nothing to switch off through the API; the app only stops asking viewers to comment or ring the bell. <https://support.google.com/youtube/answer/9632097>
- YouTube Kids is a filtered version of YouTube with no separate upload: made-for-kids videos that follow its content policies can be picked by YouTube's systems and reviewers. The policies exclude misleading or sensational titles and thumbnails, keyword stuffing, branded content and urging viewers to buy. <https://support.google.com/youtube/answer/10938174>

## Design

### Project

`project.json` gets `for_kids` (off by default) and remembers which audience the narration and caption were written for (`narration_for_kids`, `caption_for_kids`, set when those steps succeed). The switch "Untuk anak (YouTube Kids)" is on the project page above the steps and again in the Upload panel; both call `set_project_audience`. Changing it throws no work away: the page says when the narration or caption were written for the other audience, and the next video step rewrites the scenes because the flag is part of the scene hash (and of the thumbnail key).

### A kids project is a song (`song.rs`)

Famous children's songs are still under copyright (UU 28/2014 art. 58: the author's life plus 70 years) and are claimed by Content ID, so the app never uses an existing song. Instead:

1. **Lirik lagu** (the narration step): Claude writes a new, original children's song from the user's theme: a title, an English style prompt of at most 200 characters (singer, instruments, mood, tempo, sung in Indonesian; no artist names) and 2 to 10 parts (`verse`, `chorus`, `bridge`, `outro`), each with its lines and a visual for its 3D scene. Kids rules in `kids::SONG` (ages about 3 to 10, nothing scary, nothing dangerous, no brands, buying, links or personal data). Rejected answers (no title, a link, too long, an empty part, an unknown part) go back to Claude, 3 attempts. `narration.json` gets one scene per part (`sung: true`, title "Bait 1"/"Reff"/"Jembatan"/"Penutup", each lyric line a `Narator` line) and `song` (title, style, part kinds). The Aktor step has no speakers and is done at once.
2. **Lagu** (the audio step): AI Song Maker has no API (none on its site or in a search, Dec 19), so the user makes the song there. The panel shows the title, the style and the lyrics with `[Verse 1]`/`[Chorus]` tags, each with a copy button, and a button that opens the site. The user uploads the file (MP3, WAV, M4A, OGG or FLAC, recognised by its first bytes, at most 60 MB, 15 s to 10 min) into `lagu/`; `lagu.json` keeps its length, a hash of the lyrics it was made for, the second each part starts and when the singing ends. The app guesses these (an intro of 8% up to 8 s, an outro of 5% up to 6 s, parts by word count); the user corrects them by ear. A new upload or new seconds make the audio step and the later ones stale. New lyrics after an upload stop the step: the song has to be made again.
3. Running the step cuts the song into one WAV per part with ffmpeg (`atrim` after decoding, 44.1 kHz stereo), every cut on a frame boundary, so each piece is exactly as long as its scene and combine joins them without gaps. The first piece holds the intro, the last runs to the end. Each lyric line gets a timing inside its part, shared out by its length, so the app's yellow captions show the lyrics line by line; the timing within a part is an estimate.
4. Video, combine, caption, thumbnail and upload work as for a narration. The scene prompt says the part is sung and that the app shows the lyrics (no lyrics in the scene).

AI Song Maker's terms, from its pricing page and FAQ (Dec 19): the free plan gives 20 credits a day (4 songs), for personal, non-commercial use, with AI Song Maker credited on YouTube; subscribers (Basic from $10.49 a month) get full commercial rights. The panel says this; the app pays for nothing. Whether its singers pronounce Indonesian well is not stated anywhere; Fauzi checks by ear.

Switching the audience now makes the narration (and everything after it) stale when it was written for the other audience, because a song and a narration are different things. A kids project with an old narration gets a note in the audio step; the Fish Audio step refuses song lyrics.

### Content for kids
- Scenes and the 3D thumbnail (`kids::VISUAL`): bright, rounded, safe; no weapons, blood, accidents, big fires or scary creatures.
- Caption (`kids::CAPTION`): honest title, no clickbait, capitals-only, "!!" or piles of emoji, no links, no "comment / ring the bell / buy". The caption check rejects links, a capitals-only title and "!!"/"??" in the title and sends the error back to Claude (3 attempts as before).
- Thumbnail text (`kids::THUMBNAIL_TEXT`): an honest question or fact, no shock words.
- Learning loop: a kids project learns only from the channel's kids videos, a regular project only from its regular videos (`made_for_kids` in `youtube-video.json`; older records count as regular).

### Upload

- `selfDeclaredMadeForKids` = the project's `for_kids` (also on "upload again", which updates the video's status).
- A kids upload refuses a title or description with a link, since the user may have edited the caption.
- `youtube-video.json` records `made_for_kids`. The Channel page shows a "Anak" mark on those videos.

## Not done

- No automatic lyric timing (no speech recognition): the seconds per part come from the user, the lines within a part are estimated.
- No other singer: Fish Audio, espeak-ng and ACE-Step were offered and declined; ElevenLabs Music was offered for a free trial on its site.
- Several channels (Fauzi: one channel is enough).
- The channel's own audience setting is only in Studio; the app does not read or change it.
- Real uploads are checked by hand on Windows; tests use the fake YouTube.
