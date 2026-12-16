//! Thumbnail of a project, a 1280x720 JPEG. It is the poster of the players in the app, goes
//! into the export package and is sent to YouTube after an upload.
//!
//! Two stages, neither of which calls an AI (so no tokens): ffmpeg's `thumbnail` filter picks
//! the most typical frame of the first seconds (animations often start from an empty
//! background), then `renderer/thumbnail.mjs` draws the chosen title over it from a fixed
//! template. If the renderer fails, the plain frame is kept as the thumbnail.

use crate::process;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const FILE: &str = "thumbnail.jpg";
/// What the current thumbnail was drawn from, so it is only redrawn when that changes.
const META_FILE: &str = "thumbnail.json";
const FRAME_FILE: &str = "thumbnail-frame.jpg";
const COMPOSE_TIMEOUT: Duration = Duration::from_secs(240);
/// YouTube accepts at most 2 MB.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Skip the first second (fade-ins) and look at the next ones.
const START_SECS: &str = "1";
const SPAN_SECS: &str = "10";

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

fn source_video(dir: &Path) -> Option<PathBuf> {
    ["final.mp4", "video.mp4"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// Writes `<dir>/thumbnail.jpg` as a plain frame from `final.mp4`, or from `video.mp4` when
/// there is no final yet. Returns false when there is no video to take it from.
pub fn make(dir: &Path) -> Result<bool, String> {
    make_frame(dir, &path(dir))
}

fn make_frame(dir: &Path, out: &Path) -> Result<bool, String> {
    let Some(source) = source_video(dir) else {
        return Ok(false);
    };
    let tmp = dir.join("thumbnail.tmp.jpg");
    // Videos shorter than the start offset have nothing to skip to.
    let short = crate::combine::probe_duration(&source).is_ok_and(|s| s < 3.0);
    let mut cmd = process::command("ffmpeg");
    cmd.args(["-y", "-loglevel", "error"]);
    if !short {
        cmd.args(["-ss", START_SECS, "-t", SPAN_SECS]);
    }
    cmd.arg("-i")
        .arg(&source)
        .args([
            "-vf",
            "thumbnail=120,scale='min(1280,iw)':-2",
            "-frames:v",
            "1",
            "-q:v",
            "3",
        ])
        .arg(&tmp);
    process::run(
        cmd,
        None,
        &AtomicBool::new(false),
        Duration::from_secs(60),
        &mut |_| {},
    )?;
    if !tmp.is_file() {
        return Err("ffmpeg tidak menghasilkan gambar".to_string());
    }
    std::fs::rename(&tmp, out).map_err(|e| format!("Gagal menyimpan thumbnail: {e}"))?;
    Ok(true)
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Meta {
    title: String,
    /// Modified time of the video it was cut from, in seconds.
    source_secs: u64,
}

fn meta_for(dir: &Path, title: &str) -> Option<Meta> {
    let modified = std::fs::metadata(source_video(dir)?)
        .ok()?
        .modified()
        .ok()?;
    Some(Meta {
        title: title.trim().to_string(),
        source_secs: modified
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    })
}

/// Draws the thumbnail with `title` over a frame of the video, unless the one on disk was
/// already drawn from this video with this title. Without a working renderer the plain frame
/// is kept and the error is returned. Returns false when there is no video yet.
pub fn ensure(dir: &Path, title: &str, renderer_dir: &Path) -> Result<bool, String> {
    let Some(meta) = meta_for(dir, title) else {
        return Ok(false);
    };
    let meta_path = dir.join(META_FILE);
    let current: Option<Meta> = crate::store::Store::read_json(&meta_path).ok();
    if current.as_ref() == Some(&meta) && path(dir).is_file() {
        return Ok(true);
    }
    if meta.title.is_empty() {
        return make(dir);
    }
    let _ = std::fs::remove_file(&meta_path);
    let frame = dir.join(FRAME_FILE);
    make_frame(dir, &frame)?;
    let result = compose(dir, &frame, &meta.title, renderer_dir);
    let _ = std::fs::remove_file(dir.join("thumbnail.job.json"));
    match result {
        Ok(()) => {
            let _ = std::fs::remove_file(&frame);
            crate::store::Store::write_json(&meta_path, &meta)?;
            Ok(true)
        }
        Err(e) => {
            std::fs::rename(&frame, path(dir))
                .map_err(|e2| format!("{e}; thumbnail polos juga gagal: {e2}"))?;
            Err(e)
        }
    }
}

fn compose(dir: &Path, frame: &Path, title: &str, renderer_dir: &Path) -> Result<(), String> {
    let job_file = dir.join("thumbnail.job.json");
    let job = serde_json::json!({
        "title": title,
        "background": frame.to_string_lossy(),
        "width": 1280,
        "height": 720,
        "output": dir.join("thumbnail.drawn.jpg").to_string_lossy(),
    });
    std::fs::write(&job_file, job.to_string())
        .map_err(|e| format!("Gagal menulis pekerjaan thumbnail: {e}"))?;
    let mut cmd = process::command("node");
    cmd.current_dir(renderer_dir)
        .arg("thumbnail.mjs")
        .arg(&job_file);
    let mut reported: Option<String> = None;
    let result = process::run(
        cmd,
        None,
        &AtomicBool::new(false),
        COMPOSE_TIMEOUT,
        &mut |line| {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line)
                && v["type"] == "error"
            {
                reported = Some(v["message"].as_str().unwrap_or("Render gagal").to_string());
            }
        },
    );
    if let Some(message) = reported {
        return Err(message);
    }
    result?;
    let drawn = dir.join("thumbnail.drawn.jpg");
    std::fs::rename(&drawn, path(dir)).map_err(|e| format!("Gagal menyimpan thumbnail: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_video(path: &Path, secs: &str) {
        let ok = process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc=duration={secs}:size=1920x1080:rate=10"))
            .args(["-pix_fmt", "yuv420p"])
            .arg(path)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    fn is_jpeg(file: &Path) -> bool {
        std::fs::read(file).is_ok_and(|b| b.starts_with(&[0xFF, 0xD8]))
    }

    #[test]
    fn picks_a_jpeg_no_wider_than_1280_from_a_long_video() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("video.mp4"), "6");
        assert!(make(dir.path()).unwrap());
        let thumb = path(dir.path());
        assert!(is_jpeg(&thumb));
        assert!(std::fs::metadata(&thumb).unwrap().len() < MAX_BYTES);
        assert!(!dir.path().join("thumbnail.tmp.jpg").exists());
        let mut cmd = process::command("ffprobe");
        cmd.args([
            "-v",
            "error",
            "-show_entries",
            "stream=width",
            "-of",
            "csv=p=0",
        ])
        .arg(&thumb);
        let width = process::run(
            cmd,
            None,
            &AtomicBool::new(false),
            Duration::from_secs(30),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(width.trim(), "1280");
    }

    #[test]
    fn works_for_a_video_shorter_than_the_skipped_start() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "1.5");
        assert!(make(dir.path()).unwrap());
        assert!(is_jpeg(&path(dir.path())));
    }

    #[test]
    fn without_a_renderer_the_plain_frame_stays_and_it_is_tried_again_later() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        let nowhere = dir.path().join("tidak-ada");
        let err = ensure(dir.path(), "Judul", &nowhere).unwrap_err();
        assert!(!err.is_empty());
        assert!(is_jpeg(&path(dir.path())), "plain frame is kept");
        assert!(
            !dir.path().join(META_FILE).exists(),
            "so the next call tries again"
        );
        assert!(!dir.path().join(FRAME_FILE).exists());
    }

    #[test]
    fn a_blank_title_gives_the_plain_frame() {
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        assert!(ensure(dir.path(), "  ", &dir.path().join("x")).unwrap());
        assert!(is_jpeg(&path(dir.path())));
    }

    #[test]
    fn no_video_means_no_ensure_either() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!ensure(dir.path(), "Judul", dir.path()).unwrap());
    }

    #[test]
    fn no_video_means_no_thumbnail_and_no_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!make(dir.path()).unwrap());
        assert!(!path(dir.path()).exists());
    }

    #[test]
    fn a_broken_video_is_an_error_and_leaves_the_old_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("final.mp4"), b"bukan video").unwrap();
        std::fs::write(path(dir.path()), b"lama").unwrap();
        assert!(make(dir.path()).is_err());
        assert_eq!(std::fs::read(path(dir.path())).unwrap(), b"lama");
    }

    /// Needs Node and Chrome (the renderer downloads it once); run by hand with --ignored.
    #[test]
    #[ignore]
    fn live_draws_the_title_and_skips_redrawing_until_something_changes() {
        let renderer = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("renderer");
        let dir = tempfile::tempdir().unwrap();
        make_video(&dir.path().join("final.mp4"), "4");
        assert!(ensure(dir.path(), "Kenapa langit biru?", &renderer).unwrap());
        let first = std::fs::read(path(dir.path())).unwrap();
        assert!(first.starts_with(&[0xFF, 0xD8]));
        assert!(dir.path().join(META_FILE).is_file());
        assert!(!dir.path().join(FRAME_FILE).exists());
        assert!(!dir.path().join("thumbnail.job.json").exists());

        // Same title and video: nothing is drawn again.
        assert!(ensure(dir.path(), "Kenapa langit biru?", &Path::new("tidak-ada")).unwrap());
        assert_eq!(std::fs::read(path(dir.path())).unwrap(), first);

        // A new title is drawn again.
        assert!(ensure(dir.path(), "Judul lain", &renderer).unwrap());
        assert_ne!(std::fs::read(path(dir.path())).unwrap(), first);
    }
}
