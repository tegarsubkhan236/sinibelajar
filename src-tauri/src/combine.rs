use crate::process;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Length of an audio file in seconds, read with ffprobe.
pub fn probe_duration(file: &Path) -> Result<f64, String> {
    let mut cmd = process::command("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "csv=p=0",
    ])
    .arg(file);
    let out = process::run(
        cmd,
        None,
        &AtomicBool::new(false),
        Duration::from_secs(30),
        &mut |_| {},
    )?;
    match out.trim().parse::<f64>() {
        Ok(secs) if secs.is_finite() && secs > 0.0 => Ok(secs),
        _ => Err(format!("Durasi audio tidak terbaca: {}", file.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_reads_duration() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hening.mp3");
        let status = crate::process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("anullsrc=r=44100:cl=mono")
            .args(["-t", "2"])
            .arg(&file)
            .status()
            .unwrap();
        assert!(status.success());
        let secs = probe_duration(&file).unwrap();
        assert!((secs - 2.0).abs() < 0.1, "got {secs}");
    }

    #[test]
    fn probe_reports_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("rusak.mp3");
        std::fs::write(&file, b"bukan audio").unwrap();
        assert!(probe_duration(&file).is_err());
        assert!(probe_duration(&dir.path().join("tidak-ada.mp3")).is_err());
    }
}
