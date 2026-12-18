//! Step 4: lays the scene audio under the silent video and writes final.mp4. A film without a
//! voice (Lemo) has no step 4; [`voiceless_final`] writes its final.mp4 from the video step.
//! Also holds the ffprobe helper the audio step uses.

use crate::jobs::JobCtx;
use crate::model::AudioTrack;
use crate::process;
use crate::scenes::frames;
use crate::store::Store;
use crate::tts;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const FINAL_FILE: &str = "final.mp4";
/// Sound effects of a Lemo film, kept apart from the voice and mixed in here.
pub const SFX_FILE: &str = "sfx.wav";
/// The effects arrive already at an even loudness (see `lemo_conform::conform_sfx`). While the
/// voice speaks they are pushed down by a sidechain compressor, so they never mask a word.
const SFX_DUCK: &str = "sidechaincompress=threshold=0.05:ratio=3:attack=15:release=300";
/// Keeps the final mix from clipping.
const MIX_LIMIT: &str = "alimiter=limit=0.95:level=disabled";
const FPS: f64 = 30.0;

/// ffmpeg arguments that mux `video` with `audio` (file, frames of its scene).
/// Each track is padded with silence to its scene length so later scenes never drift.
/// The video stream is copied, not re-encoded.
///
/// `video_secs` is the length of the video. Normally it equals the sum of the scene lengths and
/// the video is copied. When the audio was made again and is now longer or shorter, the video
/// is re-encoded to the audio length instead (last frame held, or cut).
///
/// An optional sound-effects track (`sfx`) is mixed under the voice. It is used only when the
/// video matches the voice in length: after a new voice the picture has been stretched or cut,
/// and the effects would land on the wrong frames.
pub fn ffmpeg_args_sfx(
    video: &Path,
    audio: &[(PathBuf, u32)],
    video_secs: f64,
    sfx: Option<&Path>,
    out: &Path,
) -> Vec<String> {
    let audio_secs = audio.iter().map(|(_, f)| *f as f64 / FPS).sum::<f64>();
    let matches = (video_secs - audio_secs).abs() < 0.1;
    let mut args: Vec<String> = ["-y", "-loglevel", "error", "-i"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.push(video.to_string_lossy().to_string());
    let mut graph = String::new();
    let mut labels = String::new();
    for (i, (file, scene_frames)) in audio.iter().enumerate() {
        args.push("-i".to_string());
        args.push(file.to_string_lossy().to_string());
        graph.push_str(&format!(
            "[{n}:a]apad=whole_dur={secs:.4}[a{i}];",
            n = i + 1,
            secs = *scene_frames as f64 / FPS
        ));
        labels.push_str(&format!("[a{i}]"));
    }
    graph.push_str(&format!("{labels}concat=n={}:v=0:a=1[aout]", audio.len()));
    let mut audio_map = "[aout]";
    if let (Some(sfx), true) = (sfx, matches) {
        args.push("-i".to_string());
        args.push(sfx.to_string_lossy().to_string());
        let n = audio.len() + 1;
        graph.push_str(&format!(
            ";[aout]asplit=2[vo][vsc];[{n}:a][vsc]{SFX_DUCK}[fx];[vo][fx]amix=inputs=2:duration=first:normalize=0,{MIX_LIMIT}[amixed]"
        ));
        audio_map = "[amixed]";
    }
    let video_map = if matches {
        "0:v".to_string()
    } else {
        // Hold the last frame if the audio is longer; the -t below cuts it if shorter.
        let extra = (audio_secs - video_secs).max(0.0);
        graph.push_str(&format!(
            ";[0:v]tpad=stop_mode=clone:stop_duration={extra:.3}[vout]"
        ));
        "[vout]".to_string()
    };
    for a in [
        "-filter_complex",
        &graph,
        "-map",
        &video_map,
        "-map",
        audio_map,
    ] {
        args.push(a.to_string());
    }
    if matches {
        for a in ["-c:v", "copy"] {
            args.push(a.to_string());
        }
    } else {
        for a in [
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
        ] {
            args.push(a.to_string());
        }
        args.push("-t".to_string());
        args.push(format!("{audio_secs:.3}"));
    }
    for a in ["-c:a", "aac", "-b:a", "192k"] {
        args.push(a.to_string());
    }
    args.push(out.to_string_lossy().to_string());
    args
}

pub fn run(store: &Store, ws: &str, id: &str, ctx: &JobCtx) -> Result<(), String> {
    let dir = store.project_dir(ws, id)?;
    let video = dir.join("video.mp4");
    if !video.is_file() {
        return Err("Video belum dibuat. Buat video dulu.".to_string());
    }
    let no_audio = || "Suara belum dibuat. Buat suara dulu.".to_string();
    let tracks: Vec<AudioTrack> =
        Store::read_json(&dir.join(tts::AUDIO_FILE)).map_err(|_| no_audio())?;
    if tracks.is_empty() {
        return Err(no_audio());
    }
    let audio: Vec<(PathBuf, u32)> = tracks
        .iter()
        .map(|t| {
            (
                dir.join(tts::AUDIO_DIR).join(&t.file),
                frames(t.duration_secs),
            )
        })
        .collect();
    if let Some((missing, _)) = audio.iter().find(|(f, _)| !f.is_file()) {
        return Err(format!(
            "File suara hilang: {}. Buat suara ulang.",
            missing.display()
        ));
    }

    (ctx.progress)(0.1, "Menggabungkan video dan suara…");
    let part = dir.join("final.part.mp4");
    let mut cmd = process::command("ffmpeg");
    let video_secs = probe_duration(&video)?;
    let sfx = dir.join(SFX_FILE);
    let sfx = sfx.is_file().then_some(sfx.as_path());
    cmd.args(ffmpeg_args_sfx(&video, &audio, video_secs, sfx, &part));
    let result = process::run(
        cmd,
        None,
        &ctx.cancel,
        Duration::from_secs(600),
        &mut |_| {},
    );
    if let Err(e) = result {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let out = dir.join(FINAL_FILE);
    let _ = fs::remove_file(&out);
    fs::rename(&part, &out).map_err(|e| format!("Gagal menyimpan video akhir: {e}"))?;
    (ctx.progress)(1.0, "Video akhir selesai");
    Ok(())
}

/// The final video of a film without a voice (a Lemo workspace): `video.mp4` with the film's
/// sound effects (`sfx.wav`) as its sound when there are any, else `video.mp4` as it is.
/// Replaces `final.mp4` only on success.
pub fn voiceless_final(dir: &Path, ctx: &JobCtx) -> Result<(), String> {
    let video = dir.join("video.mp4");
    let sfx = dir.join(SFX_FILE);
    let part = dir.join("final.part.mp4");
    let _ = fs::remove_file(&part);
    if sfx.is_file() {
        let mut cmd = process::command("ffmpeg");
        cmd.args(["-y", "-loglevel", "error", "-i"])
            .arg(&video)
            .arg("-i")
            .arg(&sfx)
            .args(["-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k"])
            .args(["-af", MIX_LIMIT, "-shortest", "-movflags", "+faststart"])
            .arg(&part);
        if let Err(e) = process::run(cmd, None, &ctx.cancel, Duration::from_secs(600), &mut |_| {}) {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
    } else {
        fs::copy(&video, &part).map_err(|e| format!("Gagal menyalin video: {e}"))?;
    }
    let out = dir.join(FINAL_FILE);
    let _ = fs::remove_file(&out);
    fs::rename(&part, &out).map_err(|e| format!("Gagal menyimpan video akhir: {e}"))
}

#[cfg(test)]
pub(crate) use tests::streams as stream_kinds;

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

    fn ffmpeg_args(
        video: &Path,
        audio: &[(PathBuf, u32)],
        video_secs: f64,
        out: &Path,
    ) -> Vec<String> {
        ffmpeg_args_sfx(video, audio, video_secs, None, out)
    }

    fn make_audio(path: &Path, secs: &str) {
        let ok = crate::process::command("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=mono",
                "-t",
                secs,
            ])
            .arg(path)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    fn make_video(path: &Path, secs: &str) {
        let ok = crate::process::command("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=white:s=320x180:r=30",
                "-t",
                secs,
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(path)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    pub(crate) fn streams(path: &Path) -> Vec<String> {
        let mut cmd = crate::process::command("ffprobe");
        cmd.args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
        ])
        .arg(path);
        let out = process::run(
            cmd,
            None,
            &AtomicBool::new(false),
            Duration::from_secs(30),
            &mut |_| {},
        )
        .unwrap();
        let mut found: Vec<String> = out
            .lines()
            .map(|l| l.trim().trim_end_matches(',').to_string())
            .filter(|l| !l.is_empty())
            .collect();
        found.sort();
        found
    }

    #[test]
    fn pads_each_track_to_scene_length() {
        let args = ffmpeg_args(
            Path::new("v.mp4"),
            &[(PathBuf::from("a.mp3"), 60), (PathBuf::from("b.mp3"), 45)],
            3.5,
            Path::new("out.mp4"),
        );
        let text = args.join(" ");
        assert!(text.contains("[1:a]apad=whole_dur=2.0000[a0]"), "{text}");
        assert!(text.contains("[2:a]apad=whole_dur=1.5000[a1]"), "{text}");
        assert!(text.contains("concat=n=2:v=0:a=1"), "{text}");
        assert!(text.contains("-c:v copy"), "{text}");
        assert_eq!(args.last().unwrap(), "out.mp4");
    }

    #[test]
    fn copies_the_video_when_lengths_match_and_reencodes_when_not() {
        let tracks = [(PathBuf::from("a.mp3"), 60)];
        let same = ffmpeg_args(Path::new("v.mp4"), &tracks, 2.0, Path::new("o.mp4")).join(" ");
        assert!(
            same.contains("-c:v copy") && !same.contains("tpad"),
            "{same}"
        );
        let longer = ffmpeg_args(Path::new("v.mp4"), &tracks, 1.0, Path::new("o.mp4")).join(" ");
        assert!(
            longer.contains("tpad=stop_mode=clone:stop_duration=1.000"),
            "{longer}"
        );
        assert!(
            longer.contains("libx264") && longer.contains("-t 2.000"),
            "{longer}"
        );
    }

    fn mux_with_video_of(video_secs: &str, scene_frames: u32, audio_secs: &str) -> f64 {
        let dir = tempfile::tempdir().unwrap();
        let v = dir.path().join("v.mp4");
        let a = dir.path().join("a.mp3");
        let out = dir.path().join("out.mp4");
        make_video(&v, video_secs);
        make_audio(&a, audio_secs);
        let mut cmd = process::command("ffmpeg");
        cmd.args(ffmpeg_args(
            &v,
            &[(a, scene_frames)],
            probe_duration(&v).unwrap(),
            &out,
        ));
        process::run(
            cmd,
            None,
            &AtomicBool::new(false),
            Duration::from_secs(60),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(streams(&out), vec!["audio", "video"]);
        probe_duration(&out).unwrap()
    }

    #[test]
    fn stale_video_is_stretched_or_cut_to_the_new_audio_length() {
        // Voice got longer: 2s video, 3s of audio -> 3s file.
        let longer = mux_with_video_of("2", 90, "2.9");
        assert!((longer - 3.0).abs() < 0.15, "got {longer}");
        // Voice got shorter: 3s video, 1s of audio -> 1s file.
        let shorter = mux_with_video_of("3", 30, "0.9");
        assert!((shorter - 1.0).abs() < 0.15, "got {shorter}");
    }

    #[test]
    fn muxed_file_has_both_streams() {
        let dir = tempfile::tempdir().unwrap();
        let v = dir.path().join("v.mp4");
        let a1 = dir.path().join("a1.mp3");
        let a2 = dir.path().join("a2.mp3");
        let out = dir.path().join("out.mp4");
        make_video(&v, "3");
        make_audio(&a1, "1");
        make_audio(&a2, "0.9");
        let mut cmd = process::command("ffmpeg");
        cmd.args(ffmpeg_args(&v, &[(a1, 60), (a2, 30)], 3.0, &out));
        process::run(
            cmd,
            None,
            &AtomicBool::new(false),
            Duration::from_secs(60),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(streams(&out), vec!["audio", "video"]);
        // Padded to 2s + 1s, not the raw 1s + 0.9s.
        let total = probe_duration(&out).unwrap();
        assert!((total - 3.0).abs() < 0.15, "got {total}");
    }

    #[test]
    fn run_writes_final_next_to_the_video() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::new(root.path().join("library"));
        let ws = store
            .save_workspace(crate::model::Workspace {
                id: String::new(),
                name: "W".to_string(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".to_string(),
                aspect: crate::model::Aspect::Landscape,
                voice_id: String::new(),
                animation_style: "custom".to_string(),
                video_engine: "remotion".to_string(),
                lemo_style: String::new(),
                dialogue: false,
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        let dir = store.project_dir(&ws.id, &p.id).unwrap();
        let ctx = JobCtx {
            cancel: std::sync::Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        };

        let err = run(&store, &ws.id, &p.id, &ctx).unwrap_err();
        assert!(err.contains("Video"), "{err}");

        make_video(&dir.join("video.mp4"), "2");
        fs::create_dir_all(dir.join("audio")).unwrap();
        make_audio(&dir.join("audio/s1.mp3"), "1");
        make_audio(&dir.join("audio/s2.mp3"), "1");
        let tracks = vec![
            AudioTrack {
                file: "s1.mp3".to_string(),
                duration_secs: 1.0,
                lines: Vec::new(),
            },
            AudioTrack {
                file: "s2.mp3".to_string(),
                duration_secs: 1.0,
                lines: Vec::new(),
            },
        ];
        Store::write_json(&dir.join(tts::AUDIO_FILE), &tracks).unwrap();
        run(&store, &ws.id, &p.id, &ctx).unwrap();
        assert_eq!(streams(&dir.join(FINAL_FILE)), vec!["audio", "video"]);
        assert!(!dir.join("final.part.mp4").exists());
    }

    #[test]
    fn sfx_is_mixed_under_the_voice_only_when_lengths_match() {
        let tracks = [(PathBuf::from("a.mp3"), 60)];
        let sfx = Path::new("sfx.wav");
        let with = ffmpeg_args_sfx(
            Path::new("v.mp4"),
            &tracks,
            2.0,
            Some(sfx),
            Path::new("o.mp4"),
        )
        .join(" ");
        assert!(with.contains("-i sfx.wav"), "{with}");
        assert!(with.contains("sidechaincompress"), "{with}");
        assert!(with.contains("alimiter"), "{with}");
        assert!(
            with.contains("amix=inputs=2:duration=first:normalize=0"),
            "{with}"
        );
        assert!(with.contains("-map [amixed]"), "{with}");
        // The video is out of step with the voice (a new voice was made): effects would land
        // on the wrong picture, so they are left out.
        let off = ffmpeg_args_sfx(
            Path::new("v.mp4"),
            &tracks,
            5.0,
            Some(sfx),
            Path::new("o.mp4"),
        )
        .join(" ");
        assert!(!off.contains("sfx.wav") && !off.contains("amix"), "{off}");
        let none =
            ffmpeg_args_sfx(Path::new("v.mp4"), &tracks, 2.0, None, Path::new("o.mp4")).join(" ");
        assert!(
            !none.contains("amix") && none.contains("-map [aout]"),
            "{none}"
        );
    }

    fn max_volume_db(file: &Path) -> f64 {
        let out = process::output_of_args(
            "ffmpeg",
            &[
                "-i",
                &file.to_string_lossy(),
                "-af",
                "volumedetect",
                "-vn",
                "-f",
                "null",
                "-",
            ],
        )
        .unwrap();
        let line = out.lines().find(|l| l.contains("max_volume:")).unwrap();
        line.split("max_volume:")
            .nth(1)
            .unwrap()
            .trim()
            .trim_end_matches(" dB")
            .parse()
            .unwrap()
    }

    #[test]
    fn run_mixes_sfx_wav_into_the_final_audio() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::new(root.path().join("library"));
        let ws = store
            .save_workspace(crate::model::Workspace {
                id: String::new(),
                name: "W".to_string(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".to_string(),
                aspect: crate::model::Aspect::Landscape,
                voice_id: String::new(),
                animation_style: "custom".to_string(),
                video_engine: "lemo".to_string(),
                lemo_style: String::new(),
                dialogue: false,
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        let dir = store.project_dir(&ws.id, &p.id).unwrap();
        let ctx = JobCtx {
            cancel: std::sync::Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        };
        make_video(&dir.join("video.mp4"), "2");
        fs::create_dir_all(dir.join("audio")).unwrap();
        make_audio(&dir.join("audio/s1.mp3"), "2");
        Store::write_json(
            &dir.join(tts::AUDIO_FILE),
            &vec![AudioTrack {
                file: "s1.mp3".to_string(),
                duration_secs: 2.0,
                lines: Vec::new(),
            }],
        )
        .unwrap();

        // The narration here is silence, so any sound in the result comes from the effects.
        run(&store, &ws.id, &p.id, &ctx).unwrap();
        assert!(max_volume_db(&dir.join(FINAL_FILE)) < -80.0);

        let ok = crate::process::command("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=f=440:d=2",
            ])
            .arg(dir.join(SFX_FILE))
            .status()
            .unwrap()
            .success();
        assert!(ok);
        run(&store, &ws.id, &p.id, &ctx).unwrap();
        let peak = max_volume_db(&dir.join(FINAL_FILE));
        assert!(peak > -30.0, "peak {peak}");
        assert!(peak <= -0.3, "the mix must not clip: {peak}");
        assert_eq!(streams(&dir.join(FINAL_FILE)), vec!["audio", "video"]);
    }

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
