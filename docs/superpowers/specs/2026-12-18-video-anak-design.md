# Video untuk anak (YouTube Kids) per project

Date: 2026-12-18. Asked by Fauzi: "Saya mempunyai 2 channel youtube, 1 biasa, 1 lagi untuk youtube kid. Sesuaikan repo ini agar bisa memenuhi kebutuhan saya." Then, in the same conversation: "Pastikan saat unggah ada pilihan untuk youtube kid", "Pilihan untuk anak bukan di workspace, tapi di tiap project", and "Tidak perlu multi channel, karena 1 channel bisa upload untuk yutub kid dan yutub biasa".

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

### Content for kids

- Narration (`kids::NARRATION`): ages about 6 to 12, plain words, short sentences, friendly, nothing frightening or violent, dangerous experiments only with an adult, no brands, buying, links or personal data, no asking to comment or ring the bell.
- Scenes and the 3D thumbnail (`kids::VISUAL`): bright, rounded, safe; no weapons, blood, accidents, big fires or scary creatures.
- Caption (`kids::CAPTION`): honest title, no clickbait, capitals-only, "!!" or piles of emoji, no links, no "comment / ring the bell / buy". The caption check rejects links, a capitals-only title and "!!"/"??" in the title and sends the error back to Claude (3 attempts as before).
- Thumbnail text (`kids::THUMBNAIL_TEXT`): an honest question or fact, no shock words.
- Learning loop: a kids project learns only from the channel's kids videos, a regular project only from its regular videos (`made_for_kids` in `youtube-video.json`; older records count as regular).

### Upload

- `selfDeclaredMadeForKids` = the project's `for_kids` (also on "upload again", which updates the video's status).
- A kids upload refuses a title or description with a link, since the user may have edited the caption.
- `youtube-video.json` records `made_for_kids`. The Channel page shows a "Anak" mark on those videos.

## Not done

- Several channels (Fauzi: one channel is enough).
- The channel's own audience setting is only in Studio; the app does not read or change it.
- Real uploads are checked by hand on Windows; tests use the fake YouTube.
