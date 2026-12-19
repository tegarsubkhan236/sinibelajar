//! Step 6: uploads final.mp4 to the connected YouTube channel with the chosen caption.
//! Uses YouTube's resumable upload: a session is opened with the metadata, then the file is
//! sent in chunks so progress is real and a dropped connection resumes where it stopped.

use crate::caption::{self, CaptionFile, CaptionOption, MAX_DESCRIPTION, MAX_TITLE};
use crate::jobs::JobCtx;
use crate::store::Store;
use crate::youtube::{self, Client, Endpoints};
use crate::{combine, playlists, secrets, thumbnail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The user's choices for the next upload.
pub const OPTIONS_FILE: &str = "upload.json";
/// What YouTube answered for the last upload.
pub const RESULT_FILE: &str = "youtube-video.json";

/// Must be a multiple of 256 KiB, as YouTube requires for every chunk but the last.
const CHUNK: u64 = 8 * 1024 * 1024;
const MAX_TRIES: u32 = 3;
/// YouTube's "Education" category.
const CATEGORY_EDUCATION: &str = "27";
/// Tags may total 500 characters; stay under it.
const MAX_TAG_CHARS: usize = 450;
/// Scheduled time must be clearly in the future.
const MIN_LEAD_SECS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Privacy {
    Private,
    Unlisted,
    Public,
}

impl Privacy {
    fn api_name(self) -> &'static str {
        match self {
            Privacy::Private => "private",
            Privacy::Unlisted => "unlisted",
            Privacy::Public => "public",
        }
    }
}

fn yes() -> bool {
    true
}

/// The time zones the schedule picker offers, with their UTC offset in hours. Indonesia has
/// no daylight saving time, so a fixed offset is exact.
pub const TIME_ZONES: &[(&str, i64)] = &[
    ("Asia/Jakarta", 7),
    ("Asia/Makassar", 8),
    ("Asia/Jayapura", 9),
];

fn default_time_zone() -> String {
    TIME_ZONES[0].0.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UploadOptions {
    pub privacy: Privacy,
    /// UTC time like `2026-12-20T11:00:00Z`. Only a private video can be scheduled.
    #[serde(default)]
    pub publish_at: Option<String>,
    /// The video uses an AI voice and generated animation; YouTube asks creators to say so.
    #[serde(default = "yes")]
    pub synthetic: bool,
    /// The zone the schedule time was picked in (only for showing it again; `publish_at` is
    /// always UTC). Files from before this have none and get Jakarta (WIB).
    #[serde(default = "default_time_zone")]
    pub time_zone: String,
    /// Ids of the channel's playlists the video goes into after the upload.
    #[serde(default)]
    pub playlists: Vec<String>,
}

impl Default for UploadOptions {
    fn default() -> Self {
        UploadOptions {
            privacy: Privacy::Private,
            publish_at: None,
            synthetic: true,
            time_zone: default_time_zone(),
            playlists: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Uploaded {
    pub video_id: String,
    pub url: String,
    pub title: String,
    pub privacy: Privacy,
    pub publish_at: Option<String>,
    /// Unix seconds.
    pub uploaded_at: u64,
    /// Why the video has no custom thumbnail on YouTube, when it could not be set.
    #[serde(default)]
    pub thumbnail_note: Option<String>,
    /// Uploaded as made for kids. Records from before this are regular videos.
    #[serde(default)]
    pub made_for_kids: bool,
    /// Why the video is not in every playlist that was ticked, when some failed.
    #[serde(default)]
    pub playlist_note: Option<String>,
}

// ---- times ----

/// `2026-12-20T11:00:00Z` or with fractional seconds, UTC only. Returns Unix seconds.
pub fn parse_utc(text: &str) -> Option<u64> {
    let t = text.trim().strip_suffix('Z')?;
    let (date, time) = t.split_once('T')?;
    let mut d = date.split('-');
    let (y, m, day): (i64, i64, i64) = (
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
    );
    let time = time.split('.').next()?;
    let mut hms = time.split(':');
    let (h, mi, s): (i64, i64, i64) = (
        hms.next()?.parse().ok()?,
        hms.next()?.parse().ok()?,
        hms.next()?.parse().ok()?,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    // Days since 1970-01-01 (Howard Hinnant's civil-from-days, inverted).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    u64::try_from(days * 86400 + h * 3600 + mi * 60 + s).ok()
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn validate_options(opts: &UploadOptions, now: u64) -> Result<(), String> {
    if let Some(at) = &opts.publish_at {
        let when =
            parse_utc(at).ok_or("Waktu tayang tidak terbaca. Pilih tanggal dan jam lagi.")?;
        if when < now + MIN_LEAD_SECS {
            return Err(
                "Waktu tayang harus di masa depan. Pilih waktu yang lebih lambat.".to_string(),
            );
        }
    }
    Ok(())
}

// ---- what is sent ----

/// The `snippet` and `status` parts. A scheduled video must be private until it goes live.
/// `for_kids` is YouTube's "made for kids" (`selfDeclaredMadeForKids`); YouTube then turns
/// off comments, notifications, cards and end screens itself.
pub fn build_metadata(option: &CaptionOption, opts: &UploadOptions, for_kids: bool) -> Value {
    let description = if option.hashtags.is_empty() {
        option.description.clone()
    } else {
        format!("{}\n\n{}", option.description, option.hashtags.join(" "))
    };
    let mut tags: Vec<String> = Vec::new();
    let mut used = 0;
    for tag in option.hashtags.iter().map(|t| t.trim_start_matches('#')) {
        let cost = tag.chars().count() + 1;
        if tag.is_empty() || used + cost > MAX_TAG_CHARS {
            continue;
        }
        used += cost;
        tags.push(tag.to_string());
    }
    let privacy = if opts.publish_at.is_some() {
        Privacy::Private
    } else {
        opts.privacy
    };
    let mut status = json!({
        "privacyStatus": privacy.api_name(),
        "selfDeclaredMadeForKids": for_kids,
        "containsSyntheticMedia": opts.synthetic,
    });
    if let Some(at) = &opts.publish_at {
        status["publishAt"] = json!(at);
    }
    json!({
        "snippet": {
            "title": option.title,
            "description": description,
            "tags": tags,
            "categoryId": CATEGORY_EDUCATION,
        },
        "status": status,
    })
}

fn check_text(option: &CaptionOption) -> Result<(), String> {
    let title = option.title.trim().chars().count();
    if title == 0 {
        return Err("Judul caption kosong. Isi di langkah Caption.".to_string());
    }
    if title > MAX_TITLE {
        return Err(format!(
            "Judul {title} karakter, maksimal {MAX_TITLE}. Persingkat di langkah Caption."
        ));
    }
    let desc = option.description.chars().count();
    if desc > MAX_DESCRIPTION {
        return Err(format!(
            "Deskripsi {desc} karakter, maksimal {MAX_DESCRIPTION}. Persingkat di langkah Caption."
        ));
    }
    Ok(())
}

// ---- talking to YouTube ----

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        // 308 means "send more" here, not a redirect.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into()
}

pub fn explain_api(status: u16, body: &Value) -> String {
    let reason = body["error"]["errors"][0]["reason"].as_str().unwrap_or("");
    match (status, reason) {
        (_, "quotaExceeded" | "dailyLimitExceeded") => {
            "Kuota harian YouTube API habis. Coba lagi besok.".to_string()
        }
        (_, "uploadLimitExceeded") => {
            "Batas unggah channel tercapai. Coba lagi nanti.".to_string()
        }
        (_, "youtubeSignupRequired") => {
            "Akun Google ini belum punya channel YouTube.".to_string()
        }
        (401, _) | (_, "authError" | "invalidCredentials") => {
            "Login YouTube kedaluwarsa. Hubungkan channel lagi di Pengaturan.".to_string()
        }
        (403, "forbidden" | "insufficientPermissions") => {
            "Izin unggah belum diberikan. Putuskan lalu hubungkan channel lagi dan setujui semua izin."
                .to_string()
        }
        _ => match body["error"]["message"].as_str() {
            Some(message) => format!("YouTube menolak ({status}): {message}"),
            None => format!("YouTube mengembalikan kode {status}."),
        },
    }
}

/// Opens an upload session and returns the URL to send the file to.
pub fn start_session(
    ep: &Endpoints,
    token: &str,
    metadata: &Value,
    size: u64,
) -> Result<String, String> {
    let mut response = agent()
        .post(&ep.upload)
        .query("uploadType", "resumable")
        .query("part", "snippet,status")
        .header("Authorization", format!("Bearer {token}"))
        .header("X-Upload-Content-Length", size.to_string())
        .header("X-Upload-Content-Type", "video/mp4")
        .send_json(metadata)
        .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
    let status = response.status().as_u16();
    if status != 200 {
        let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
        return Err(explain_api(status, &body));
    }
    response
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .ok_or_else(|| "YouTube tidak memberi alamat unggahan.".to_string())
}

enum Sent {
    /// The whole file arrived; YouTube answered with the video.
    Done(Value),
    /// Everything before this offset has arrived.
    Next(u64),
}

/// `Range: bytes=0-8388607` means the first 8 MiB arrived, so continue at 8388608.
fn next_offset(range: Option<&str>) -> u64 {
    range
        .and_then(|r| r.rsplit('-').next())
        .and_then(|last| last.trim().parse::<u64>().ok())
        .map_or(0, |last| last + 1)
}

fn read_answer(mut response: ureq::http::Response<ureq::Body>, size: u64) -> Result<Sent, String> {
    let status = response.status().as_u16();
    match status {
        200 | 201 => {
            let body: Value = response
                .body_mut()
                .read_json()
                .map_err(|e| format!("Balasan YouTube tidak terbaca: {e}"))?;
            Ok(Sent::Done(body))
        }
        308 => {
            let range = response
                .headers()
                .get("range")
                .and_then(|v| v.to_str().ok());
            Ok(Sent::Next(next_offset(range).min(size)))
        }
        _ => {
            let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
            Err(format!("{status}\u{0}{}", explain_api(status, &body)))
        }
    }
}

/// Failures worth retrying: the connection dropped, or YouTube had a hiccup.
fn is_transient(error: &str) -> bool {
    match error.split_once('\u{0}') {
        Some((status, _)) => status
            .parse::<u16>()
            .is_ok_and(|s| s >= 500 || s == 408 || s == 429),
        None => true,
    }
}

fn clean_error(error: String) -> String {
    match error.split_once('\u{0}') {
        Some((_, message)) => message.to_string(),
        None => error,
    }
}

/// Asks where an interrupted upload stands.
fn ask_progress(session: &str, size: u64) -> Result<Sent, String> {
    let response = agent()
        .put(session)
        .header("Content-Range", format!("bytes */{size}"))
        .send_empty()
        .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
    read_answer(response, size)
}

/// Sends the file in chunks of `chunk` bytes. `on_progress` gets the fraction sent.
pub fn upload_file(
    session: &str,
    path: &Path,
    chunk: u64,
    cancel: &AtomicBool,
    retry_pause: Duration,
    on_progress: &mut dyn FnMut(f32),
) -> Result<Value, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("Gagal membaca video akhir: {e}"))?
        .len();
    if size == 0 {
        return Err("File video akhir kosong. Gabungkan ulang.".to_string());
    }
    let mut file = File::open(path).map_err(|e| format!("Gagal membuka video akhir: {e}"))?;
    let mut offset = 0u64;
    let mut failures = 0u32;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        let len = chunk.min(size - offset);
        let mut buf = vec![0u8; len as usize];
        file.seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(&mut buf))
            .map_err(|e| format!("Gagal membaca video akhir: {e}"))?;
        let sent = agent()
            .put(session)
            .header(
                "Content-Range",
                format!("bytes {offset}-{}/{size}", offset + len - 1),
            )
            .send(&buf[..])
            .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))
            .and_then(|r| read_answer(r, size));
        match sent {
            Ok(Sent::Done(video)) => {
                on_progress(1.0);
                return Ok(video);
            }
            Ok(Sent::Next(next)) => {
                failures = 0;
                offset = next;
                on_progress(offset as f32 / size as f32);
            }
            Err(e) if is_transient(&e) && failures + 1 < MAX_TRIES => {
                failures += 1;
                std::thread::sleep(retry_pause * failures);
                // Find out how much arrived before the failure and carry on from there.
                match ask_progress(session, size) {
                    Ok(Sent::Done(video)) => {
                        on_progress(1.0);
                        return Ok(video);
                    }
                    Ok(Sent::Next(next)) => offset = next,
                    Err(_) => {}
                }
            }
            Err(e) => return Err(clean_error(e)),
        }
    }
}

// ---- updating a video that is already online ----

/// The earlier upload of this project, when its video file is still the one YouTube has.
/// YouTube cannot swap the file of a video, only its text, so a video made again (final.mp4
/// newer than the upload) is not a target: it has to be uploaded as a new video.
pub fn update_target(dir: &Path) -> Option<Uploaded> {
    let previous = load_result(dir)?;
    let modified = std::fs::metadata(dir.join(combine::FINAL_FILE))
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    (modified <= previous.uploaded_at).then_some(previous)
}

/// `videos.update`: sends title, description, tags and settings again for `video_id`.
/// Ok(false) means the video is gone from YouTube (deleted in Studio).
pub fn update_video(
    ep: &Endpoints,
    token: &str,
    video_id: &str,
    metadata: &Value,
) -> Result<bool, String> {
    let mut body = metadata.clone();
    body["id"] = json!(video_id);
    let mut response = agent()
        .put(&ep.videos)
        .query("part", "snippet,status")
        .header("Authorization", format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
    let status = response.status().as_u16();
    if status == 200 {
        return Ok(true);
    }
    let answer: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status == 404 || answer["error"]["errors"][0]["reason"] == "videoNotFound" {
        return Ok(false);
    }
    Err(explain_api(status, &answer))
}

// ---- thumbnail ----

/// Gives the video its picture. Best effort: the video is already online, so a failure is
/// kept as a note on the result instead of failing the step.
pub fn set_thumbnail(
    ep: &Endpoints,
    token: &str,
    video_id: &str,
    jpeg: &[u8],
) -> Result<(), String> {
    let mut response = agent()
        .post(&ep.thumbnails)
        .query("videoId", video_id)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "image/jpeg")
        .send(jpeg)
        .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
    let status = response.status().as_u16();
    if status == 200 {
        return Ok(());
    }
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status == 403 {
        return Err(
            "YouTube menolak thumbnail kustom. Verifikasi channel (nomor telepon) di YouTube Studio, lalu pasang thumbnail dari folder ekspor."
                .to_string(),
        );
    }
    Err(explain_api(status, &body))
}

fn send_thumbnail(ep: &Endpoints, token: &str, dir: &Path, video_id: &str) -> Result<(), String> {
    // The job drew it just before this (title and video are current); a plain frame is only
    // the last resort for a project that never got one.
    let file = thumbnail::path(dir);
    let made = if file.is_file() {
        Ok(true)
    } else {
        thumbnail::make(dir)
    };
    if !file.is_file() {
        return Err(match made {
            Err(e) => format!("Thumbnail tidak dibuat: {e}"),
            Ok(_) => "Thumbnail tidak dibuat.".to_string(),
        });
    }
    let bytes = std::fs::read(&file).map_err(|e| format!("Thumbnail tidak terbaca: {e}"))?;
    if bytes.len() as u64 > thumbnail::MAX_BYTES {
        return Err("Thumbnail lebih dari 2 MB.".to_string());
    }
    set_thumbnail(ep, token, video_id, &bytes)
}

/// How often and how long to wait for YouTube to finish a new Short before its thumbnail is
/// sent (YouTube asks for that: thumbnails.set on a Short only after processing succeeded).
pub const PROCESSING_CHECKS: u32 = 20;

/// What YouTube says about a video's processing.
#[derive(Debug, PartialEq)]
enum Processing {
    Done,
    Busy,
    Failed(String),
    /// Could not ask, or the answer is unclear: send the thumbnail anyway.
    Unknown,
}

fn processing(ep: &Endpoints, token: &str, video_id: &str) -> Processing {
    let response = agent()
        .get(&ep.videos)
        .query("part", "processingDetails")
        .query("id", video_id)
        .header("Authorization", format!("Bearer {token}"))
        .call();
    let Ok(mut response) = response else {
        return Processing::Unknown;
    };
    if response.status().as_u16() != 200 {
        return Processing::Unknown;
    }
    let answer: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    match answer["items"][0]["processingDetails"]["processingStatus"].as_str() {
        Some("succeeded") => Processing::Done,
        Some("processing") => Processing::Busy,
        Some(other @ ("failed" | "terminated")) => Processing::Failed(other.to_string()),
        _ => Processing::Unknown,
    }
}

/// Waits until YouTube finished processing a new vertical video. Ok(false) when it is still
/// busy after every check (the thumbnail is then sent anyway); Err when processing failed.
fn wait_processed(
    ep: &Endpoints,
    token: &str,
    video_id: &str,
    pause: Duration,
    ctx: &JobCtx,
) -> Result<bool, String> {
    for check in 0..PROCESSING_CHECKS {
        match processing(ep, token, video_id) {
            Processing::Done | Processing::Unknown => return Ok(true),
            Processing::Failed(status) => {
                return Err(format!(
                    "YouTube gagal memproses video ({status}), jadi thumbnail tidak dipasang."
                ));
            }
            Processing::Busy => {}
        }
        if ctx.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(false);
        }
        (ctx.progress)(
            0.99,
            &format!(
                "Menunggu YouTube memproses Shorts… ({}/{PROCESSING_CHECKS})",
                check + 1
            ),
        );
        std::thread::sleep(pause);
    }
    Ok(false)
}

// ---- the step ----

/// Puts the video into the ticked playlists. Best effort, like the thumbnail.
fn fill_playlists(
    ep: &Endpoints,
    token: &str,
    video_id: &str,
    opts: &UploadOptions,
    ctx: &JobCtx,
) -> Option<String> {
    if opts.playlists.is_empty() {
        return None;
    }
    (ctx.progress)(0.995, "Memasukkan ke playlist…");
    playlists::add_video(ep, token, video_id, &opts.playlists)
}

fn load_options(dir: &Path) -> UploadOptions {
    Store::read_json(&dir.join(OPTIONS_FILE)).unwrap_or_default()
}

/// Same as [`run`], with the endpoints, token and clock given, so tests need no Google.
#[allow(clippy::too_many_arguments)]
pub fn run_with(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    ep: &Endpoints,
    token: &str,
    now: u64,
    chunk: u64,
    retry_pause: Duration,
) -> Result<(), String> {
    let dir = store.project_dir(ws, id)?;
    let video = dir.join(combine::FINAL_FILE);
    if !video.is_file() {
        return Err("Video akhir belum dibuat. Gabungkan dulu.".to_string());
    }
    let captions: CaptionFile = Store::read_json(&dir.join(caption::FILE))
        .map_err(|_| "Caption belum dibuat. Buat caption dulu.".to_string())?;
    let option = captions
        .options
        .get(captions.chosen)
        .ok_or("Caption yang dipilih tidak ditemukan.")?;
    check_text(option)?;
    let for_kids = store.load_project(ws, id)?.for_kids;
    let opts = load_options(&dir);
    validate_options(&opts, now)?;

    let privacy = if opts.publish_at.is_some() {
        Privacy::Private
    } else {
        opts.privacy
    };
    if let Some(previous) = update_target(&dir) {
        (ctx.progress)(0.1, "Memperbarui video di YouTube…");
        if update_video(
            ep,
            token,
            &previous.video_id,
            &build_metadata(option, &opts, for_kids),
        )? {
            (ctx.progress)(0.7, "Memasang thumbnail…");
            let thumbnail_note = send_thumbnail(ep, token, &dir, &previous.video_id).err();
            let playlist_note = fill_playlists(ep, token, &previous.video_id, &opts, ctx);
            Store::write_json(
                &dir.join(RESULT_FILE),
                &Uploaded {
                    title: option.title.trim().to_string(),
                    privacy,
                    publish_at: opts.publish_at.clone(),
                    thumbnail_note,
                    made_for_kids: for_kids,
                    playlist_note,
                    ..previous
                },
            )?;
            (ctx.progress)(1.0, "Video diperbarui");
            return Ok(());
        }
        // Deleted on YouTube: there is nothing to update, so it goes up as a new video.
    }

    let size = std::fs::metadata(&video)
        .map_err(|e| format!("Gagal membaca video akhir: {e}"))?
        .len();
    (ctx.progress)(0.02, "Menyiapkan unggahan…");
    let session = start_session(ep, token, &build_metadata(option, &opts, for_kids), size)?;

    let progress = &ctx.progress;
    let reply = upload_file(
        &session,
        &video,
        chunk,
        &ctx.cancel,
        retry_pause,
        &mut |fraction| {
            progress(
                0.05 + 0.93 * fraction,
                &format!("Mengunggah… {}%", (fraction * 100.0).round() as u32),
            )
        },
    )?;
    let video_id = reply["id"]
        .as_str()
        .ok_or("YouTube tidak mengembalikan ID video.")?
        .to_string();
    // A Short takes its thumbnail only once YouTube has processed it.
    let workspace = store.load_workspace(ws)?;
    let mut waited_note = None;
    let thumbnail_note = if workspace.aspect == crate::model::Aspect::Portrait {
        (ctx.progress)(0.99, "Menunggu YouTube memproses Shorts…");
        match wait_processed(ep, token, &video_id, retry_pause * 7, ctx) {
            Ok(done) => {
                if !done {
                    waited_note = Some(
                        "YouTube belum selesai memproses Shorts ini. Kalau thumbnail belum muncul, pasang dari YouTube Studio."
                            .to_string(),
                    );
                }
                send_thumbnail(ep, token, &dir, &video_id).err()
            }
            Err(e) => Some(e),
        }
    } else {
        send_thumbnail(ep, token, &dir, &video_id).err()
    };
    let thumbnail_note = thumbnail_note.or(waited_note);
    let playlist_note = fill_playlists(ep, token, &video_id, &opts, ctx);
    let uploaded = Uploaded {
        thumbnail_note,
        url: format!("https://www.youtube.com/watch?v={video_id}"),
        video_id,
        title: option.title.trim().to_string(),
        privacy,
        publish_at: opts.publish_at.clone(),
        uploaded_at: now,
        made_for_kids: for_kids,
        playlist_note,
    };
    Store::write_json(&dir.join(RESULT_FILE), &uploaded)?;
    (ctx.progress)(1.0, "Video terunggah");
    Ok(())
}

pub fn run(store: &Store, ws: &str, id: &str, ctx: &JobCtx) -> Result<(), String> {
    let (client_id, secret) = secrets::get_youtube_client()?
        .ok_or("Channel YouTube belum terhubung. Hubungkan di Pengaturan.".to_string())?;
    let refresh = secrets::get_youtube_refresh_token()?
        .ok_or("Channel YouTube belum terhubung. Hubungkan di Pengaturan.".to_string())?;
    let ep = Endpoints::default();
    let token = youtube::access_token(
        &ep,
        &Client {
            id: client_id,
            secret,
        },
        &refresh,
    )?;
    run_with(
        store,
        ws,
        id,
        ctx,
        &ep,
        &token,
        now_secs(),
        CHUNK,
        Duration::from_secs(2),
    )
}

/// Saves the user's choices for the upload (privacy, schedule, AI disclosure).
pub fn save_options(
    store: &Store,
    ws: &str,
    id: &str,
    options: UploadOptions,
) -> Result<UploadOptions, String> {
    validate_shape(&options)?;
    let dir = store.project_dir(ws, id)?;
    Store::write_json(&dir.join(OPTIONS_FILE), &options)?;
    Ok(options)
}

/// Saving only checks that a given time is readable; being in the future is checked at upload.
fn validate_shape(opts: &UploadOptions) -> Result<(), String> {
    if !TIME_ZONES.iter().any(|(zone, _)| *zone == opts.time_zone) {
        return Err("Zona waktu tidak dikenal. Pilih WIB, WITA atau WIT.".to_string());
    }
    if opts.playlists.len() > playlists::MAX_PER_VIDEO {
        return Err(format!(
            "Pilih paling banyak {} playlist.",
            playlists::MAX_PER_VIDEO
        ));
    }
    if !opts.playlists.iter().all(|id| playlists::valid_id(id)) {
        return Err("Playlist tidak dikenal. Muat ulang daftar playlist.".to_string());
    }
    match &opts.publish_at {
        Some(at) if parse_utc(at).is_none() => {
            Err("Waktu tayang tidak terbaca. Pilih tanggal dan jam lagi.".to_string())
        }
        _ => Ok(()),
    }
}

pub fn load_result(dir: &Path) -> Option<Uploaded> {
    Store::read_json(&dir.join(RESULT_FILE)).ok()
}

pub fn load_options_or_default(dir: &Path) -> UploadOptions {
    load_options(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Aspect;
    use crate::testserver::{Reply, serve};
    use std::sync::{Arc, Mutex};

    const NOW: u64 = 1_800_000_000;

    fn option() -> CaptionOption {
        CaptionOption {
            style: "Penasaran".to_string(),
            title: "Kenapa daun hijau?".to_string(),
            hook: "Tahukah kamu?".to_string(),
            description: "Ringkasan video.".to_string(),
            hashtags: vec!["#IPA".to_string(), "#belajar".to_string()],
        }
    }

    // ---- pure helpers ----

    #[test]
    fn parses_utc_times() {
        assert_eq!(parse_utc("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(parse_utc("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert_eq!(parse_utc("2000-03-01T00:00:00.500Z"), Some(951_868_800));
        assert_eq!(parse_utc("2024-02-29T12:30:15Z"), Some(1_709_209_815));
        for bad in [
            "",
            "2026-12-20",
            "2026-12-20T11:00:00",
            "2026-13-20T11:00:00Z",
            "kemarin",
        ] {
            assert_eq!(parse_utc(bad), None, "{bad}");
        }
    }

    #[test]
    fn schedule_must_be_in_the_future() {
        let at = |secs: u64| UploadOptions {
            privacy: Privacy::Private,
            publish_at: Some(fmt_utc(secs)),
            ..UploadOptions::default()
        };
        assert!(validate_options(&at(NOW + 3600), NOW).is_ok());
        let err = validate_options(&at(NOW - 10), NOW).unwrap_err();
        assert!(err.contains("masa depan"), "{err}");
        assert!(validate_options(&UploadOptions::default(), NOW).is_ok());
        let bad = UploadOptions {
            publish_at: Some("besok".to_string()),
            ..UploadOptions::default()
        };
        assert!(
            validate_options(&bad, NOW)
                .unwrap_err()
                .contains("tidak terbaca")
        );
    }

    /// Test helper: Unix seconds to `YYYY-MM-DDTHH:MM:SSZ`.
    fn fmt_utc(secs: u64) -> String {
        let days = (secs / 86400) as i64;
        let rem = secs % 86400;
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!(
            "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
            rem / 3600,
            rem % 3600 / 60,
            rem % 60
        )
    }

    #[test]
    fn metadata_carries_caption_privacy_and_ai_disclosure() {
        let meta = build_metadata(
            &option(),
            &UploadOptions {
                privacy: Privacy::Unlisted,
                publish_at: None,
                ..UploadOptions::default()
            },
            false,
        );
        assert_eq!(meta["snippet"]["title"], "Kenapa daun hijau?");
        assert_eq!(
            meta["snippet"]["description"],
            "Ringkasan video.\n\n#IPA #belajar"
        );
        assert_eq!(meta["snippet"]["tags"], json!(["IPA", "belajar"]));
        assert_eq!(meta["snippet"]["categoryId"], "27");
        assert_eq!(meta["status"]["privacyStatus"], "unlisted");
        assert_eq!(meta["status"]["containsSyntheticMedia"], true);
        assert_eq!(meta["status"]["selfDeclaredMadeForKids"], false);
        assert!(meta["status"].get("publishAt").is_none());
    }

    #[test]
    fn a_scheduled_video_is_private_until_it_goes_live() {
        let opts = UploadOptions {
            privacy: Privacy::Public,
            publish_at: Some("2026-12-20T11:00:00Z".to_string()),
            synthetic: false,
            ..UploadOptions::default()
        };
        let meta = build_metadata(&option(), &opts, false);
        assert_eq!(meta["status"]["privacyStatus"], "private");
        assert_eq!(meta["status"]["publishAt"], "2026-12-20T11:00:00Z");
        assert_eq!(meta["status"]["containsSyntheticMedia"], false);
    }

    #[test]
    fn tags_stay_under_the_character_limit() {
        let mut o = option();
        o.hashtags = (0..5).map(|i| format!("#{}{i}", "a".repeat(120))).collect();
        let total: usize = build_metadata(&o, &UploadOptions::default(), false)["snippet"]["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().chars().count() + 1)
            .sum();
        assert!(total <= MAX_TAG_CHARS, "{total}");
    }

    #[test]
    fn text_limits_are_checked_before_uploading() {
        let mut o = option();
        o.title = "x".repeat(101);
        assert!(check_text(&o).unwrap_err().contains("101"));
        o.title = " ".to_string();
        assert!(check_text(&o).unwrap_err().contains("kosong"));
        o = option();
        o.description = "d".repeat(5001);
        assert!(check_text(&o).unwrap_err().contains("5001"));
        assert!(check_text(&option()).is_ok());
    }

    #[test]
    fn youtube_errors_are_explained() {
        let err = |status, reason: &str| {
            explain_api(
                status,
                &json!({"error": {"errors": [{"reason": reason}], "message": "m"}}),
            )
        };
        assert!(err(403, "quotaExceeded").contains("Kuota"));
        assert!(err(400, "uploadLimitExceeded").contains("Batas unggah"));
        assert!(err(401, "authError").contains("Hubungkan channel lagi"));
        assert!(err(403, "forbidden").contains("izin") || err(403, "forbidden").contains("Izin"));
        assert!(err(400, "weird").contains("m"));
        assert!(explain_api(500, &Value::Null).contains("500"));
    }

    #[test]
    fn next_offset_reads_the_range_header() {
        assert_eq!(next_offset(Some("bytes=0-524287")), 524_288);
        assert_eq!(next_offset(None), 0);
        assert_eq!(next_offset(Some("garbage")), 0);
    }

    // ---- against a pretend YouTube ----

    fn content_range(head: &str) -> (u64, u64, u64) {
        let line = head
            .lines()
            .find(|l| l.to_lowercase().starts_with("content-range:"))
            .expect("Content-Range header");
        let spec = line.split("bytes").nth(1).unwrap().trim();
        let (range, total) = spec.split_once('/').unwrap();
        let total: u64 = total.parse().unwrap();
        if range.trim() == "*" {
            return (u64::MAX, u64::MAX, total);
        }
        let (a, b) = range.split_once('-').unwrap();
        (a.trim().parse().unwrap(), b.trim().parse().unwrap(), total)
    }

    struct Upload {
        received: Mutex<Vec<u8>>,
        puts: Mutex<u32>,
        metadata: Mutex<Option<Value>>,
        fail_put: Mutex<Vec<u32>>,
        /// Playlists the video was put into.
        playlisted: Mutex<Vec<String>>,
    }

    fn pretend_youtube(state: Arc<Upload>) -> Endpoints {
        let base = serve(Arc::new(move |method, path, head, body| {
            if path.starts_with("/playlistItems") {
                if method == "GET" {
                    return Reply::new(200, json!({"items": []}).to_string());
                }
                let body: Value = serde_json::from_slice(body).unwrap();
                assert_eq!(body["snippet"]["resourceId"]["videoId"], "VID123");
                let playlist = body["snippet"]["playlistId"].as_str().unwrap().to_string();
                if playlist == "PLgone" {
                    return Reply::new(
                        404,
                        json!({"error": {"errors": [{"reason": "playlistNotFound"}]}}).to_string(),
                    );
                }
                state.playlisted.lock().unwrap().push(playlist);
                return Reply::new(200, "{}");
            }
            if method == "POST" && path.starts_with("/upload") {
                if !head.contains("Bearer TOKEN") {
                    return Reply::new(401, json!({"error": {"message": "x"}}).to_string());
                }
                *state.metadata.lock().unwrap() = serde_json::from_slice(body).ok();
                let host = head
                    .lines()
                    .find(|l| l.to_lowercase().starts_with("host:"))
                    .unwrap()
                    .split_once(':')
                    .unwrap()
                    .1
                    .trim()
                    .to_string();
                return Reply::new(200, "{}")
                    .header("Location", format!("http://{host}/session/abc"));
            }
            if method == "PUT" && path == "/session/abc" {
                let n = {
                    let mut puts = state.puts.lock().unwrap();
                    *puts += 1;
                    *puts
                };
                let (start, end, total) = content_range(head);
                if start == u64::MAX {
                    // "Where are we?"
                    let got = state.received.lock().unwrap().len() as u64;
                    return if got == 0 {
                        Reply::new(308, "")
                    } else {
                        Reply::new(308, "").header("Range", format!("bytes=0-{}", got - 1))
                    };
                }
                if state.fail_put.lock().unwrap().contains(&n) {
                    return Reply::new(503, "{}");
                }
                let mut received = state.received.lock().unwrap();
                assert_eq!(start, received.len() as u64, "chunks must arrive in order");
                received.extend_from_slice(body);
                return if end + 1 >= total {
                    Reply::new(200, json!({"id": "VID123"}).to_string())
                } else {
                    Reply::new(308, "").header("Range", format!("bytes=0-{end}"))
                };
            }
            Reply::new(404, "{}")
        }));
        Endpoints {
            auth: String::new(),
            token: String::new(),
            channels: String::new(),
            revoke: String::new(),
            upload: format!("{base}/upload"),
            thumbnails: format!("{base}/thumbnails"),
            videos: format!("{base}/videos"),
            playlists: format!("{base}/playlists"),
            playlist_items: format!("{base}/playlistItems"),
        }
    }

    fn state(fail_put: Vec<u32>) -> Arc<Upload> {
        Arc::new(Upload {
            received: Mutex::new(Vec::new()),
            puts: Mutex::new(0),
            metadata: Mutex::new(None),
            fail_put: Mutex::new(fail_put),
            playlisted: Mutex::new(Vec::new()),
        })
    }

    fn big_file(dir: &Path, bytes: usize) -> (std::path::PathBuf, Vec<u8>) {
        let data: Vec<u8> = (0..bytes).map(|i| (i * 31 % 251) as u8).collect();
        let path = dir.join("final.mp4");
        std::fs::write(&path, &data).unwrap();
        (path, data)
    }

    const CHUNK_TEST: u64 = 256 * 1024;
    const PAUSE: Duration = Duration::from_millis(5);

    fn upload(
        ep: &Endpoints,
        path: &Path,
        cancel: &AtomicBool,
        seen: &mut Vec<f32>,
    ) -> Result<Value, String> {
        let session = start_session(ep, "TOKEN", &json!({"snippet": {}}), 1)?;
        upload_file(&session, path, CHUNK_TEST, cancel, PAUSE, &mut |f| {
            seen.push(f)
        })
    }

    #[test]
    fn uploads_in_order_and_reports_progress() {
        let dir = tempfile::tempdir().unwrap();
        let (path, data) = big_file(dir.path(), 700_000); // 3 chunks of 256 KiB
        let st = state(vec![]);
        let ep = pretend_youtube(st.clone());
        let mut seen = Vec::new();
        let video = upload(&ep, &path, &AtomicBool::new(false), &mut seen).unwrap();
        assert_eq!(video["id"], "VID123");
        assert_eq!(*st.received.lock().unwrap(), data);
        assert_eq!(seen.len(), 3);
        assert!(
            seen.windows(2).all(|w| w[0] < w[1]) && *seen.last().unwrap() == 1.0,
            "{seen:?}"
        );
    }

    #[test]
    fn a_failed_chunk_resumes_from_what_arrived() {
        let dir = tempfile::tempdir().unwrap();
        let (path, data) = big_file(dir.path(), 700_000);
        let st = state(vec![2]); // the second PUT fails once
        let ep = pretend_youtube(st.clone());
        upload(&ep, &path, &AtomicBool::new(false), &mut Vec::new()).unwrap();
        assert_eq!(
            *st.received.lock().unwrap(),
            data,
            "no byte lost or repeated"
        );
    }

    #[test]
    fn gives_up_after_three_failures_in_a_row() {
        let dir = tempfile::tempdir().unwrap();
        let (path, _) = big_file(dir.path(), 700_000);
        let st = state((1..=50).collect());
        let ep = pretend_youtube(st);
        let err = upload(&ep, &path, &AtomicBool::new(false), &mut Vec::new()).unwrap_err();
        assert!(err.contains("503"), "{err}");
    }

    #[test]
    fn upload_can_be_cancelled_between_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let (path, _) = big_file(dir.path(), 700_000);
        let st = state(vec![]);
        let ep = pretend_youtube(st.clone());
        let cancel = AtomicBool::new(false);
        let session = start_session(&ep, "TOKEN", &json!({}), 1).unwrap();
        let err = upload_file(&session, &path, CHUNK_TEST, &cancel, PAUSE, &mut |_| {
            cancel.store(true, Ordering::SeqCst)
        })
        .unwrap_err();
        assert_eq!(err, "Dibatalkan");
        assert_eq!(st.received.lock().unwrap().len() as u64, CHUNK_TEST);
    }

    #[test]
    fn an_expired_token_is_explained_when_opening_the_session() {
        let ep = pretend_youtube(state(vec![]));
        let err = start_session(&ep, "BASI", &json!({}), 1).unwrap_err();
        assert!(err.contains("Hubungkan channel lagi"), "{err}");
    }

    // ---- the whole step ----

    fn project() -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store
            .save_workspace(crate::model::Workspace {
                id: String::new(),
                name: "W".to_string(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".to_string(),
                aspect: Aspect::Portrait,
                voice_id: String::new(),
                dialogue: false,
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        (dir, store, ws.id, p.id)
    }

    fn ctx() -> JobCtx {
        JobCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        }
    }

    fn go(store: &Store, ws: &str, id: &str, ep: &Endpoints) -> Result<(), String> {
        run_with(store, ws, id, &ctx(), ep, "TOKEN", NOW, CHUNK_TEST, PAUSE)
    }

    #[test]
    fn run_uploads_the_chosen_caption_and_records_the_video() {
        let (_dir, store, ws, id) = project();
        let pdir = store.project_dir(&ws, &id).unwrap();
        let (_, data) = big_file(&pdir, 300_000);
        let mut second = option();
        second.title = "Pilihan kedua".to_string();
        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![option(), second],
                chosen: 1,
            },
        )
        .unwrap();
        Store::write_json(
            &pdir.join(OPTIONS_FILE),
            &UploadOptions {
                privacy: Privacy::Public,
                publish_at: None,
                ..UploadOptions::default()
            },
        )
        .unwrap();

        let st = state(vec![]);
        let ep = pretend_youtube(st.clone());
        go(&store, &ws, &id, &ep).unwrap();

        assert_eq!(*st.received.lock().unwrap(), data);
        let meta = st.metadata.lock().unwrap().clone().unwrap();
        assert_eq!(meta["snippet"]["title"], "Pilihan kedua");
        assert_eq!(meta["status"]["privacyStatus"], "public");
        let done = load_result(&pdir).unwrap();
        assert_eq!(done.video_id, "VID123");
        assert_eq!(done.url, "https://www.youtube.com/watch?v=VID123");
        assert_eq!(done.title, "Pilihan kedua");
        assert_eq!(done.privacy, Privacy::Public);
    }

    #[test]
    fn a_new_video_goes_into_the_ticked_playlists_and_failures_are_a_note() {
        let (_dir, store, ws, id) = project();
        let pdir = store.project_dir(&ws, &id).unwrap();
        big_file(&pdir, 1000);
        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![option()],
                chosen: 0,
            },
        )
        .unwrap();
        Store::write_json(
            &pdir.join(OPTIONS_FILE),
            &UploadOptions {
                playlists: vec!["PLsains".to_string(), "PLgone".to_string()],
                ..UploadOptions::default()
            },
        )
        .unwrap();
        let st = state(vec![]);
        go(&store, &ws, &id, &pretend_youtube(st.clone())).unwrap();
        assert_eq!(*st.playlisted.lock().unwrap(), vec!["PLsains".to_string()]);
        let done = load_result(&pdir).unwrap();
        assert_eq!(
            done.video_id, "VID123",
            "the video is online even if a playlist failed"
        );
        let note = done.playlist_note.unwrap();
        assert!(note.contains("1 dari 2"), "{note}");
    }

    #[test]
    fn no_ticked_playlist_means_no_playlist_call() {
        let (_dir, store, ws, id) = project();
        let pdir = store.project_dir(&ws, &id).unwrap();
        big_file(&pdir, 1000);
        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![option()],
                chosen: 0,
            },
        )
        .unwrap();
        let st = state(vec![]);
        go(&store, &ws, &id, &pretend_youtube(st.clone())).unwrap();
        assert!(st.playlisted.lock().unwrap().is_empty());
        assert_eq!(load_result(&pdir).unwrap().playlist_note, None);
    }

    #[test]
    fn save_options_refuses_odd_playlist_ids_and_too_many() {
        let (_dir, store, ws, id) = project();
        let odd = UploadOptions {
            playlists: vec!["../x".to_string()],
            ..UploadOptions::default()
        };
        assert!(save_options(&store, &ws, &id, odd).is_err());
        let many = UploadOptions {
            playlists: (0..21).map(|n| format!("PL{n}")).collect(),
            ..UploadOptions::default()
        };
        assert!(
            save_options(&store, &ws, &id, many)
                .unwrap_err()
                .contains("paling banyak")
        );
    }

    #[test]
    fn run_defaults_to_a_private_upload() {
        let (_dir, store, ws, id) = project();
        let pdir = store.project_dir(&ws, &id).unwrap();
        big_file(&pdir, 1000);
        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![option()],
                chosen: 0,
            },
        )
        .unwrap();
        let st = state(vec![]);
        go(&store, &ws, &id, &pretend_youtube(st.clone())).unwrap();
        assert_eq!(
            st.metadata.lock().unwrap().clone().unwrap()["status"]["privacyStatus"],
            "private"
        );
    }

    fn make_for_kids(store: &Store, ws: &str, id: &str) {
        let mut p = store.load_project(ws, id).unwrap();
        p.for_kids = true;
        store.save_project(ws, &p).unwrap();
    }

    #[test]
    fn a_kids_project_goes_up_as_made_for_kids_and_is_recorded_so() {
        let (_dir, store, ws, id) = project();
        make_for_kids(&store, &ws, &id);
        let pdir = store.project_dir(&ws, &id).unwrap();
        big_file(&pdir, 1000);
        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![option()],
                chosen: 0,
            },
        )
        .unwrap();
        let st = state(vec![]);
        go(&store, &ws, &id, &pretend_youtube(st.clone())).unwrap();
        let meta = st.metadata.lock().unwrap().clone().unwrap();
        assert_eq!(meta["status"]["selfDeclaredMadeForKids"], true);
        assert!(load_result(&pdir).unwrap().made_for_kids);
    }

    #[test]
    fn updating_a_video_also_sends_its_kids_choice() {
        let (_dir, store, ws, id) = project();
        let pdir = already_online(&store, &ws, &id, u64::MAX / 2);
        make_for_kids(&store, &ws, &id);
        let seen: Seen = Arc::default();
        go(&store, &ws, &id, &pretend_update(seen.clone(), 200)).unwrap();
        let (_, updates) = seen.lock().unwrap().clone();
        assert_eq!(updates[0]["status"]["selfDeclaredMadeForKids"], true);
        assert!(load_result(&pdir).unwrap().made_for_kids);
    }

    #[test]
    fn run_explains_what_is_missing_and_sends_nothing() {
        let (_dir, store, ws, id) = project();
        let pdir = store.project_dir(&ws, &id).unwrap();
        let st = state(vec![]);
        let ep = pretend_youtube(st.clone());

        assert!(go(&store, &ws, &id, &ep).unwrap_err().contains("Gabungkan"));
        big_file(&pdir, 1000);
        assert!(go(&store, &ws, &id, &ep).unwrap_err().contains("caption"));

        let mut long = option();
        long.title = "x".repeat(150);
        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![long],
                chosen: 0,
            },
        )
        .unwrap();
        assert!(go(&store, &ws, &id, &ep).unwrap_err().contains("150"));

        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![option()],
                chosen: 0,
            },
        )
        .unwrap();
        let past = UploadOptions {
            privacy: Privacy::Private,
            publish_at: Some(fmt_utc(NOW - 100)),
            ..UploadOptions::default()
        };
        Store::write_json(&pdir.join(OPTIONS_FILE), &past).unwrap();
        assert!(
            go(&store, &ws, &id, &ep)
                .unwrap_err()
                .contains("masa depan")
        );

        assert_eq!(*st.puts.lock().unwrap(), 0, "nothing was uploaded");
        assert!(
            st.metadata.lock().unwrap().is_none(),
            "no session was opened"
        );
        assert!(load_result(&pdir).is_none());
    }

    #[test]
    fn save_options_rejects_unreadable_times_but_keeps_choices() {
        let (_dir, store, ws, id) = project();
        let bad = UploadOptions {
            publish_at: Some("besok".to_string()),
            ..UploadOptions::default()
        };
        assert!(save_options(&store, &ws, &id, bad).is_err());
        let ok = UploadOptions {
            privacy: Privacy::Unlisted,
            publish_at: None,
            synthetic: false,
            ..UploadOptions::default()
        };
        save_options(&store, &ws, &id, ok.clone()).unwrap();
        assert_eq!(
            load_options_or_default(&store.project_dir(&ws, &id).unwrap()),
            ok
        );
    }

    #[test]
    fn a_schedule_and_its_time_zone_are_kept_with_the_project() {
        let (_dir, store, ws, id) = project();
        let scheduled = UploadOptions {
            privacy: Privacy::Private,
            publish_at: Some("2026-12-20T09:00:00Z".to_string()),
            synthetic: true,
            time_zone: "Asia/Makassar".to_string(),
            playlists: vec!["PLsains".to_string()],
        };
        save_options(&store, &ws, &id, scheduled.clone()).unwrap();
        assert_eq!(
            load_options_or_default(&store.project_dir(&ws, &id).unwrap()),
            scheduled
        );
    }

    #[test]
    fn save_options_rejects_an_unknown_time_zone() {
        let (_dir, store, ws, id) = project();
        let bad = UploadOptions {
            time_zone: "Europe/Paris".to_string(),
            ..UploadOptions::default()
        };
        let err = save_options(&store, &ws, &id, bad).unwrap_err();
        assert!(err.contains("Zona waktu"), "{err}");
    }

    #[test]
    fn old_option_files_without_a_time_zone_get_jakarta() {
        let old: UploadOptions =
            serde_json::from_str(r#"{"privacy":"private","publish_at":null,"synthetic":true}"#)
                .unwrap();
        assert_eq!(old.time_zone, "Asia/Jakarta");
    }

    /// A pretend YouTube that is busy processing for `busy` checks, then done, and records the
    /// order of what was asked.
    fn pretend_processing(busy: u32, seen: Arc<Mutex<Vec<String>>>) -> Endpoints {
        let base = serve(Arc::new(move |method, path, _head, _body| {
            if method == "GET" && path.starts_with("/videos") {
                let checks = {
                    let mut s = seen.lock().unwrap();
                    s.push("check".to_string());
                    s.iter().filter(|x| *x == "check").count() as u32
                };
                let status = if checks > busy {
                    "succeeded"
                } else {
                    "processing"
                };
                return Reply::new(
                    200,
                    json!({"items": [{"processingDetails": {"processingStatus": status}}]})
                        .to_string(),
                );
            }
            if method == "POST" && path.starts_with("/thumbnails") {
                seen.lock().unwrap().push("thumbnail".to_string());
                return Reply::new(200, "{}");
            }
            Reply::new(404, "{}")
        }));
        Endpoints {
            auth: String::new(),
            token: String::new(),
            channels: String::new(),
            revoke: String::new(),
            upload: format!("{base}/upload"),
            thumbnails: format!("{base}/thumbnails"),
            videos: format!("{base}/videos"),
            playlists: format!("{base}/playlists"),
            playlist_items: format!("{base}/playlistItems"),
        }
    }

    #[test]
    fn a_short_waits_for_processing_before_its_thumbnail() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let ep = pretend_processing(2, seen.clone());
        assert_eq!(wait_processed(&ep, "TOKEN", "VID", PAUSE, &ctx()), Ok(true));
        assert_eq!(*seen.lock().unwrap(), ["check", "check", "check"]);
    }

    #[test]
    fn a_short_still_busy_after_every_check_is_reported() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let ep = pretend_processing(u32::MAX, seen.clone());
        assert_eq!(
            wait_processed(&ep, "TOKEN", "VID", Duration::from_millis(1), &ctx()),
            Ok(false)
        );
        assert_eq!(seen.lock().unwrap().len(), PROCESSING_CHECKS as usize);
    }

    #[test]
    fn an_unreachable_processing_check_does_not_hold_the_thumbnail_back() {
        let st = state(vec![]);
        let ep = pretend_youtube(st);
        assert_eq!(wait_processed(&ep, "TOKEN", "VID", PAUSE, &ctx()), Ok(true));
    }

    #[test]
    fn thumbnail_is_sent_as_a_jpeg_for_the_video_with_the_token() {
        let seen: Arc<Mutex<Vec<(String, String, usize)>>> = Arc::default();
        let log = seen.clone();
        let base = serve(Arc::new(move |_m, path, head, body| {
            log.lock()
                .unwrap()
                .push((path.to_string(), head.to_string(), body.len()));
            Reply::new(200, "{}".to_string())
        }));
        let ep = Endpoints {
            thumbnails: format!("{base}/thumbnails"),
            ..Endpoints::default()
        };
        set_thumbnail(&ep, "TOK", "vid42", &[0xFF, 0xD8, 1, 2, 3]).unwrap();
        let got = seen.lock().unwrap().clone();
        assert_eq!(got.len(), 1);
        assert!(got[0].0.contains("videoId=vid42"), "{}", got[0].0);
        assert!(got[0].1.contains("Bearer TOK"));
        assert!(got[0].1.to_lowercase().contains("image/jpeg"));
        assert_eq!(got[0].2, 5);
    }

    #[test]
    fn a_refused_thumbnail_explains_channel_verification() {
        let base = serve(Arc::new(|_m, _p, _h, _b| {
            Reply::new(403, r#"{"error":{"message":"forbidden"}}"#.to_string())
        }));
        let ep = Endpoints {
            thumbnails: format!("{base}/thumbnails"),
            ..Endpoints::default()
        };
        let err = set_thumbnail(&ep, "T", "v", &[1]).unwrap_err();
        assert!(err.contains("Verifikasi channel"), "{err}");
    }

    // ---- uploading again ----

    fn already_online(store: &Store, ws: &str, id: &str, uploaded_at: u64) -> std::path::PathBuf {
        let pdir = store.project_dir(ws, id).unwrap();
        big_file(&pdir, 1000);
        let mut edited = option();
        edited.title = "Judul yang diperbaiki".to_string();
        Store::write_json(
            &pdir.join(caption::FILE),
            &CaptionFile {
                options: vec![edited],
                chosen: 0,
            },
        )
        .unwrap();
        Store::write_json(
            &pdir.join(RESULT_FILE),
            &Uploaded {
                video_id: "OLD1".to_string(),
                url: "https://www.youtube.com/watch?v=OLD1".to_string(),
                title: "Judul lama".to_string(),
                privacy: Privacy::Private,
                publish_at: None,
                uploaded_at,
                thumbnail_note: None,
                made_for_kids: false,
                playlist_note: None,
            },
        )
        .unwrap();
        pdir
    }

    /// Counts calls: (uploads started, updates received with their body).
    type Seen = Arc<Mutex<(u32, Vec<Value>)>>;

    fn pretend_update(seen: Seen, update_status: u16) -> Endpoints {
        let base = serve(Arc::new(move |method, path, head, body| {
            if method == "POST" && path.starts_with("/upload") {
                seen.lock().unwrap().0 += 1;
                return Reply::new(500, "{}");
            }
            if method == "PUT" && path.starts_with("/videos") {
                assert!(head.contains("Bearer TOKEN"));
                assert!(path.contains("part=snippet"), "{path}");
                seen.lock()
                    .unwrap()
                    .1
                    .push(serde_json::from_slice(body).unwrap());
                return Reply::new(update_status, "{}");
            }
            Reply::new(404, "{}")
        }));
        Endpoints {
            videos: format!("{base}/videos"),
            thumbnails: format!("{base}/thumbnails"),
            upload: format!("{base}/upload"),
            ..Endpoints::default()
        }
    }

    #[test]
    fn upload_again_with_the_same_video_updates_it_instead_of_adding_a_copy() {
        let (_dir, store, ws, id) = project();
        let pdir = already_online(&store, &ws, &id, u64::MAX / 2);
        assert!(update_target(&pdir).is_some());

        let seen: Seen = Arc::default();
        go(&store, &ws, &id, &pretend_update(seen.clone(), 200)).unwrap();

        let (uploads, updates) = seen.lock().unwrap().clone();
        assert_eq!(uploads, 0, "no second video");
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0]["id"], "OLD1");
        assert_eq!(updates[0]["snippet"]["title"], "Judul yang diperbaiki");
        let done = load_result(&pdir).unwrap();
        assert_eq!(done.video_id, "OLD1", "still the same video");
        assert_eq!(done.title, "Judul yang diperbaiki");
        assert_eq!(
            done.uploaded_at,
            u64::MAX / 2,
            "the file on YouTube is as old as before"
        );
    }

    #[test]
    fn a_video_made_again_since_the_upload_is_not_updatable() {
        let (_dir, store, ws, id) = project();
        // Uploaded long before final.mp4 was last written.
        let pdir = already_online(&store, &ws, &id, 1);
        assert!(update_target(&pdir).is_none());
    }

    #[test]
    fn a_video_deleted_on_youtube_goes_up_as_a_new_one() {
        let (_dir, store, ws, id) = project();
        let pdir = already_online(&store, &ws, &id, u64::MAX / 2);
        // pretend_youtube answers 404 to the update and accepts a fresh upload.
        let st = state(vec![]);
        go(&store, &ws, &id, &pretend_youtube(st.clone())).unwrap();
        assert_eq!(load_result(&pdir).unwrap().video_id, "VID123");
        assert!(!st.received.lock().unwrap().is_empty());
    }

    #[test]
    fn a_refused_update_is_an_error_and_keeps_the_old_record() {
        let (_dir, store, ws, id) = project();
        let pdir = already_online(&store, &ws, &id, u64::MAX / 2);
        let seen: Seen = Arc::default();
        let err = go(&store, &ws, &id, &pretend_update(seen.clone(), 400)).unwrap_err();
        assert!(err.contains("400"), "{err}");
        assert_eq!(
            seen.lock().unwrap().0,
            0,
            "a refusal must not start a new upload"
        );
        assert_eq!(load_result(&pdir).unwrap().title, "Judul lama");
    }
}
