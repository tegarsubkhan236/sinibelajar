# Video untuk anak (YouTube Kids) per project

Date: 2026-12-18, changed 2026-12-19. Asked by Fauzi: "Saya mempunyai 2 channel youtube, 1 biasa, 1 lagi untuk youtube kid. Sesuaikan repo ini agar bisa memenuhi kebutuhan saya." Then: "Pastikan saat unggah ada pilihan untuk youtube kid", "Pilihan untuk anak bukan di workspace, tapi di tiap project", and "Tidak perlu multi channel, karena 1 channel bisa upload untuk yutub kid dan yutub biasa".

On Dec 19, after trying it on main: "saya checklist lalu uncheklist lagi, kenapa jadi seperti ini? lalu untuk checklist "untuk anak" hanya menandai konten sebagai untuk anak", and, asked whether that meant a mark only, "Hanya penanda".

## Goal

One connected channel. Each project says whether its video is made for kids, and the upload declares it. That is all the switch does.

## What YouTube says (checked Dec 18, 2026)

- `status.selfDeclaredMadeForKids` is how an API client marks a video as made for kids in `videos.insert` / `videos.update`; `status.madeForKids` is output only. <https://developers.google.com/youtube/v3/docs/videos>
- Developer Policies III.J.2.2.b: a Made for Kids video uploaded through the Data API from a non-child-directed client must set that parameter to `true`. <https://developers.google.com/youtube/terms/developer-policies>
- A channel's audience setting in Studio covers all its videos and a video's own setting overrides it, so one channel can hold both kinds; "review each video" is the channel setting that fits. <https://support.google.com/youtube/answer/9527654>
- On made-for-kids videos YouTube turns off comments, the notification bell, cards and end screens, personalized ads, the miniplayer, save to playlist and more, by itself. <https://support.google.com/youtube/answer/9632097>
- YouTube Kids has no separate upload: made-for-kids videos that follow its content policies can be picked for it. <https://support.google.com/youtube/answer/10938174>

## Design

- `project.json` has `for_kids` (off by default). The switch "Untuk anak (YouTube Kids)" is on the project page above the steps and in the Upload panel; both call `set_project_audience` (refused while a job runs). It changes no step and no prompt.
- Upload: `selfDeclaredMadeForKids` = `for_kids`, also on "upload again", which updates the video's status. The Upload panel says when an update will change the audience of a video already on YouTube.
- `youtube-video.json` records `made_for_kids`. The Channel page marks those videos "Anak". The learning loop learns kids videos only from kids videos and regular videos only from regular ones (older records count as regular).

## History

- Dec 18-19 (PR #10): the switch also added kids writing rules to the narration, scene, thumbnail and caption prompts, checked captions and uploads for links, and turned a kids project into a song (Claude wrote lyrics, the user made the song on AI Song Maker and uploaded it). Ticking it on a finished project marked every step as needing a new run, and unticking did not undo that. All of this was removed at Fauzi's request ("Hanya penanda").
- Repair: nothing else ever marks the narration out of date, so `store::undo_audience_switch` (run when a project loads) treats a stale narration as that switch: the narration is done again, and so is each later step while its result file is newer than its inputs; the first that is not stays out of date with everything after it.

## Not done

- Several channels (Fauzi: one channel is enough).
- The channel's own audience setting is only in Studio; the app does not read or change it.
- Real uploads are checked by hand on Windows; tests use the fake YouTube.
