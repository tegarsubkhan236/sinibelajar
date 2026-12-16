//! Makes a film built by Lemo fit the pipeline: the exact frame count of the narration,
//! the workspace size, 30 fps, no audio (combine adds the voice). A film whose length is
//! off by more than a fraction of a second is rejected rather than patched, because
//! stretching it would put the voice and the picture out of step.

use crate::combine::probe_duration;
use crate::jobs::JobCtx;
use crate::process;
use std::path::Path;
use std::time::Duration;

pub const FPS: u32 = 30;
/// How far the film may differ from the narration before it is rejected.
pub const MAX_DRIFT_SECS: f64 = 0.6;

/// Frames the finished video must have: the scene lengths combine will pad to.
pub fn expected_frames(durations: &[f64]) -> u32 {
    durations.iter().map(|d| crate::scenes::frames(*d)).sum()
}

pub fn check_length(actual_secs: f64, expected_frames: u32) -> Result<(), String> {
    let expected = expected_frames as f64 / FPS as f64;
    if !actual_secs.is_finite()
        || actual_secs <= 0.0
        || (actual_secs - expected).abs() > MAX_DRIFT_SECS
    {
        return Err(format!(
            "Film Lemo tidak sama panjang dengan narasi ({actual_secs:.1} detik dari {expected:.1} detik). Buat ulang videonya."
        ));
    }
    Ok(())
}

pub fn conform_args(input: &Path, output: &Path, size: (u32, u32), frames: u32) -> Vec<String> {
    let (w, h) = size;
    let filter = format!(
        "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,fps={FPS},tpad=stop_mode=clone:stop_duration=2"
    );
    [
        "-y",
        "-loglevel",
        "error",
        "-i",
        &input.to_string_lossy(),
        "-an",
        "-vf",
        &filter,
        "-frames:v",
        &frames.to_string(),
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-r",
        &FPS.to_string(),
        &output.to_string_lossy(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Loudness the effects are brought to before they are mixed under the voice.
const SFX_TARGET_LUFS: f64 = -24.0;
/// Largest correction applied, either way.
const SFX_MAX_GAIN_DB: f64 = 24.0;
/// Below this the track is taken to be silence (ebur128's own gate).
const SILENCE_LUFS: f64 = -69.0;

/// Reads the integrated loudness from the "Summary" block ffmpeg's ebur128 filter prints.
pub fn parse_integrated_lufs(text: &str) -> Option<f64> {
    let summary = text.split("Summary:").nth(1)?;
    let line = summary
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("I:"))?;
    let value: f64 = line
        .trim_start_matches("I:")
        .trim()
        .trim_end_matches("LUFS")
        .trim()
        .parse()
        .ok()?;
    (value.is_finite() && value > SILENCE_LUFS).then_some(value)
}

/// Integrated loudness of the file's audio, or None when it is silent or unreadable.
pub fn measure_lufs(file: &Path) -> Option<f64> {
    let text = process::output_of_args(
        "ffmpeg",
        &[
            "-nostats",
            "-i",
            &file.to_string_lossy(),
            "-vn",
            "-af",
            "ebur128=peak=none",
            "-f",
            "null",
            "-",
        ],
    )?;
    parse_integrated_lufs(&text)
}

/// Gain in dB that brings a measured track to the target loudness; 0 when nothing was measured.
pub fn sfx_gain_db(measured: Option<f64>) -> f64 {
    match measured {
        Some(l) if l.is_finite() => (SFX_TARGET_LUFS - l).clamp(-SFX_MAX_GAIN_DB, SFX_MAX_GAIN_DB),
        _ => 0.0,
    }
}

/// ffmpeg arguments that turn the film's own sound-effects track into a 44.1 kHz stereo wav of
/// exactly `secs`: padded with silence when short, cut when long, brought by `gain_db` to an
/// even level and kept from clipping by a limiter.
pub fn sfx_args(input: &Path, output: &Path, secs: f64, gain_db: f64) -> Vec<String> {
    [
        "-y",
        "-loglevel",
        "error",
        "-i",
        &input.to_string_lossy(),
        "-vn",
        "-af",
        &format!(
            "volume={gain_db:.2}dB,alimiter=limit=0.7:level=disabled,apad=whole_dur={secs:.4}"
        ),
        "-t",
        &format!("{secs:.3}"),
        "-ar",
        "44100",
        "-ac",
        "2",
        "-c:a",
        "pcm_s16le",
        &output.to_string_lossy(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Writes `output` (the effects track fitted to `frames`). A bad or unreadable track is an
/// error here; the caller decides that it is not worth failing the video.
///
/// Two passes: the first only fits the track (stereo, exact length) so the loudness is measured
/// on what will really be mixed (a mono track reads 3 dB lower than its stereo copy); the second
/// applies the gain that brings it to the target.
pub fn conform_sfx(input: &Path, output: &Path, frames: u32, ctx: &JobCtx) -> Result<(), String> {
    let secs = frames as f64 / FPS as f64;
    let fitted = output.with_extension("fit.wav");
    let result = fit_sfx(input, &fitted, secs, 0.0, ctx).and_then(|_| {
        fit_sfx(
            &fitted,
            output,
            secs,
            sfx_gain_db(measure_lufs(&fitted)),
            ctx,
        )
    });
    let _ = std::fs::remove_file(&fitted);
    if result.is_err() {
        let _ = std::fs::remove_file(output);
    }
    result
}

fn fit_sfx(
    input: &Path,
    output: &Path,
    secs: f64,
    gain_db: f64,
    ctx: &JobCtx,
) -> Result<(), String> {
    let mut cmd = process::command("ffmpeg");
    cmd.args(sfx_args(input, output, secs, gain_db));
    process::run(
        cmd,
        None,
        &ctx.cancel,
        Duration::from_secs(300),
        &mut |_| {},
    )
    .map(|_| ())
}

fn frame_count(file: &Path) -> Option<u32> {
    process::output_of_args(
        "ffprobe",
        &[
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=nb_read_frames",
            "-of",
            "csv=p=0",
            &file.to_string_lossy(),
        ],
    )?
    .trim()
    .parse()
    .ok()
}

/// Writes `output` with exactly `frames` frames at `size`. Nothing is written when the film
/// is the wrong length, and a half-written output is removed.
pub fn conform(
    input: &Path,
    output: &Path,
    size: (u32, u32),
    frames: u32,
    ctx: &JobCtx,
) -> Result<(), String> {
    check_length(probe_duration(input)?, frames)?;
    (ctx.progress)(0.9, "Menyesuaikan film dengan suara…");
    let mut cmd = process::command("ffmpeg");
    cmd.args(conform_args(input, output, size, frames));
    if let Err(e) = process::run(
        cmd,
        None,
        &ctx.cancel,
        Duration::from_secs(600),
        &mut |_| {},
    ) {
        let _ = std::fs::remove_file(output);
        return Err(e);
    }
    match frame_count(output) {
        Some(n) if n == frames => Ok(()),
        other => {
            let _ = std::fs::remove_file(output);
            Err(format!(
                "Film hasil penyesuaian punya {} frame, seharusnya {frames}.",
                other.map_or("?".to_string(), |n| n.to_string())
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfx_args_drop_video_and_pad_and_cap_to_the_film_length() {
        let args = sfx_args(Path::new("in.mp4"), Path::new("out.wav"), 2.0, 0.0);
        let line = args.join(" ");
        assert!(line.contains("-vn"), "{line}");
        assert!(line.contains("apad=whole_dur=2.0000"), "{line}");
        assert!(line.contains("-t 2.000"), "{line}");
        assert!(
            line.contains("-ar 44100") && line.contains("-ac 2"),
            "{line}"
        );
        assert_eq!(args.last().unwrap(), "out.wav");
    }
    #[test]
    fn sfx_args_apply_the_gain_and_a_limiter() {
        let line = sfx_args(Path::new("in.mp4"), Path::new("out.wav"), 2.0, 6.5).join(" ");
        assert!(line.contains("volume=6.50dB"), "{line}");
        assert!(line.contains("alimiter=limit=0.7:level=disabled"), "{line}");
    }

    #[test]
    fn sfx_gain_moves_the_track_to_the_target_loudness() {
        assert!((sfx_gain_db(Some(-34.0)) - 10.0).abs() < 1e-9);
        assert!((sfx_gain_db(Some(-20.0)) + 4.0).abs() < 1e-9);
    }

    #[test]
    fn sfx_gain_is_clamped_and_zero_when_unmeasurable() {
        assert_eq!(sfx_gain_db(Some(-68.0)), 24.0);
        assert_eq!(sfx_gain_db(Some(0.0)), -24.0);
        assert_eq!(sfx_gain_db(None), 0.0);
        assert_eq!(sfx_gain_db(Some(f64::NAN)), 0.0);
        assert_eq!(sfx_gain_db(Some(f64::NEG_INFINITY)), 0.0);
    }

    #[test]
    fn parse_integrated_lufs_reads_the_summary_line() {
        let text = "[Parsed_ebur128_0 @ 0x1] t: 1 I: -50.0 LUFS\n  Summary:\n\n  Integrated loudness:\n    I:         -23.4 LUFS\n    Threshold: -33.4 LUFS\n";
        assert_eq!(parse_integrated_lufs(text), Some(-23.4));
        assert_eq!(parse_integrated_lufs("nothing here"), None);
        assert_eq!(
            parse_integrated_lufs("  Summary:\n    I:   -inf LUFS\n"),
            None
        );
    }

    fn tone(file: &Path, volume_db: i32) {
        let ok = process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("sine=f=880:d=3,volume={volume_db}dB"))
            .arg(file)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    #[test]
    fn conform_sfx_evens_out_quiet_and_loud_tracks() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx();
        for (name, db) in [("quiet", -12), ("loud", 6)] {
            let input = dir.path().join(format!("{name}.wav"));
            let output = dir.path().join(format!("{name}-out.wav"));
            tone(&input, db);
            conform_sfx(&input, &output, 90, &c).unwrap();
            let lufs = measure_lufs(&output).unwrap();
            assert!((lufs - SFX_TARGET_LUFS).abs() < 2.0, "{name}: {lufs} LUFS");
        }
    }

    #[test]
    fn a_silent_track_is_left_silent() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("none.wav");
        let ok = process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("anullsrc=r=44100:cl=mono")
            .args(["-t", "2"])
            .arg(&input)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        assert_eq!(measure_lufs(&input), None);
    }

    use crate::jobs::JobCtx;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn ctx() -> JobCtx {
        JobCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        }
    }

    #[test]
    fn check_length_accepts_small_drift_only() {
        // 70 frames at 30 fps = 2.3333 s
        assert!(check_length(2.3333, 70).is_ok());
        assert!(check_length(2.3333 + 0.5, 70).is_ok());
        assert!(check_length(2.3333 - 0.5, 70).is_ok());
        assert!(check_length(2.3333 + 0.7, 70).is_err());
        assert!(check_length(2.3333 - 0.7, 70).is_err());
        assert!(check_length(0.0, 70).is_err());
        assert!(check_length(f64::NAN, 70).is_err());
    }

    #[test]
    fn check_length_message_names_both_lengths() {
        let msg = check_length(25.0, 600).unwrap_err();
        assert!(msg.contains("25.0 detik"), "{msg}");
        assert!(msg.contains("20.0 detik"), "{msg}");
        assert!(msg.contains("Buat ulang"), "{msg}");
    }

    #[test]
    fn expected_frames_sums_per_scene_rounding() {
        let durations = [5.208, 7.656, 7.416];
        let sum: u32 = durations.iter().map(|d| crate::scenes::frames(*d)).sum();
        assert_eq!(expected_frames(&durations), sum);
        assert_eq!(expected_frames(&[]), 0);
    }

    #[test]
    fn conform_args_caps_frames_and_drops_audio() {
        let args = conform_args(Path::new("in.mp4"), Path::new("out.mp4"), (1280, 720), 609);
        let line = args.join(" ");
        assert!(args.contains(&"-an".to_string()), "{line}");
        let pos = args
            .iter()
            .position(|a| a == "-frames:v")
            .expect("-frames:v");
        assert_eq!(args[pos + 1], "609");
        assert!(line.contains("libx264"), "{line}");
        assert!(line.contains("yuv420p"), "{line}");
        assert!(line.contains("scale=1280:720"), "{line}");
        assert!(line.contains("fps=30"), "{line}");
        assert_eq!(args.last().unwrap(), "out.mp4");
    }

    #[test]
    fn conform_makes_exact_frames() {
        let ffmpeg_ok = crate::process::output_of("ffmpeg", "-version").is_some();
        if !ffmpeg_ok {
            eprintln!("ffmpeg not available; skipping");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("film.mp4");
        let made = crate::process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=640x360:rate=24:duration=2")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&input)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(made, "could not make the test film");
        let output = dir.path().join("video.mp4");
        // 2.0 s source, 62 frames = 2.07 s expected: within the drift, so it conforms.
        conform(&input, &output, (1280, 720), 62, &ctx()).unwrap();
        let count = crate::process::output_of_args(
            "ffprobe",
            &[
                "-v",
                "error",
                "-count_frames",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=nb_read_frames,width,height",
                "-of",
                "csv=p=0",
                &output.to_string_lossy(),
            ],
        )
        .unwrap();
        assert_eq!(count.trim(), "1280,720,62", "{count}");
    }

    #[test]
    fn conform_rejects_a_film_of_the_wrong_length() {
        if crate::process::output_of("ffmpeg", "-version").is_none() {
            eprintln!("ffmpeg not available; skipping");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("film.mp4");
        let made = crate::process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=320x180:rate=30:duration=2")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&input)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(made);
        let output = dir.path().join("video.mp4");
        let err = conform(&input, &output, (1280, 720), 300, &ctx()).unwrap_err();
        assert!(err.contains("tidak sama panjang"), "{err}");
        assert!(!output.exists(), "nothing is written for a rejected film");
    }
}
