//! Thumbnail of a project: one JPEG picked from the video. It is the poster of the players in
//! the app, goes into the export package and is sent to YouTube after an upload.
//! Animations often start from an empty background, so the frame is not simply the first one:
//! ffmpeg's `thumbnail` filter picks the most typical frame of the first seconds.

use crate::process;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const FILE: &str = "thumbnail.jpg";
/// YouTube accepts at most 2 MB.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Skip the first second (fade-ins) and look at the next ones.
const START_SECS: &str = "1";
const SPAN_SECS: &str = "10";

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Writes `<dir>/thumbnail.jpg` from `final.mp4`, or from `video.mp4` when there is no final
/// yet. Returns false when there is no video to take it from.
pub fn make(dir: &Path) -> Result<bool, String> {
    let source = ["final.mp4", "video.mp4"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file());
    let Some(source) = source else {
        return Ok(false);
    };
    let out = path(dir);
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
    std::fs::rename(&tmp, &out).map_err(|e| format!("Gagal menyimpan thumbnail: {e}"))?;
    Ok(true)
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
}
