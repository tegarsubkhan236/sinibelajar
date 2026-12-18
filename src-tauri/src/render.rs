//! Runs `renderer/render.mjs` (see the header of that file for the job format).

use crate::process;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct JobScene {
    /// Path of the scene's TSX file; `None` renders the built-in fallback.
    pub file: Option<String>,
    pub title: String,
    pub narration: String,
    #[serde(rename = "durationInFrames")]
    pub duration_in_frames: u32,
    /// Lottie assets this scene may place; the job carries them in its own `assets`.
    #[serde(skip)]
    pub assets: Vec<JobAsset>,
    /// When each actor speaks in this scene, so `<Aktor id="..."/>` moves its mouth by itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<JobLine>,
    /// Actors this scene may place; the job carries them in its own `actors`.
    #[serde(skip)]
    pub actors: Vec<JobActor>,
}

/// An actor speaking from frame `from` up to (not including) `to`, counted from the scene start.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobLine {
    pub actor: String,
    pub from: u32,
    pub to: u32,
}

/// An actor's illustration (a Remotion component or anime pictures) that scenes place with
/// `<Aktor id="..."/>`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobActor {
    pub id: String,
    /// A Remotion component Claude drew.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Anime pictures per expression, used instead of `file`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<BTreeMap<String, JobPose>>,
}

/// One expression of a picture actor: the mouth closed and the mouth open.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobPose {
    pub diam: String,
    pub bicara: String,
}

/// A Lottie file from the library that a render job carries.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobAsset {
    pub id: String,
    pub file: String,
    pub loops: bool,
    #[serde(skip)]
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub scenes: Vec<JobScene>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub output: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<JobAsset>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<JobActor>,
}

/// Writes `job` to `job_file` and runs `node render.mjs <mode> <job_file>`.
/// The renderer's own error message wins over a bare exit code.
pub fn run_node(
    renderer_dir: &Path,
    mode: &str,
    job: &Job,
    job_file: &Path,
    cancel: &AtomicBool,
    timeout: Duration,
    on_progress: &mut dyn FnMut(f32, &str),
) -> Result<(), String> {
    let text = serde_json::to_string(job).map_err(|e| e.to_string())?;
    std::fs::write(job_file, text).map_err(|e| format!("Gagal menulis pekerjaan render: {e}"))?;

    let mut cmd = process::command("node");
    cmd.current_dir(renderer_dir)
        .arg("render.mjs")
        .arg(mode)
        .arg(job_file);

    let mut reported: Option<String> = None;
    let result = process::run(cmd, None, cancel, timeout, &mut |line| {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        match v["type"].as_str() {
            Some("progress") => {
                let value = v["value"].as_f64().unwrap_or(0.0) as f32;
                on_progress(value, v["message"].as_str().unwrap_or(""));
            }
            Some("error") => {
                reported = Some(v["message"].as_str().unwrap_or("Render gagal").to_string());
            }
            _ => {}
        }
    });
    match (result, reported) {
        (_, Some(message)) => Err(message),
        (Err(e), None) => Err(e),
        (Ok(_), None) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    /// A renderer dir whose render.mjs just runs `script`.
    fn fake_renderer(script: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("render.mjs"), script).unwrap();
        dir
    }

    fn job() -> Job {
        Job {
            scenes: vec![JobScene {
                file: None,
                title: "T".to_string(),
                narration: "N".to_string(),
                duration_in_frames: 45,
                assets: Vec::new(),
                lines: Vec::new(),
                actors: Vec::new(),
            }],
            width: 1280,
            height: 720,
            fps: 30,
            output: "x.mp4".to_string(),
            assets: Vec::new(),
            actors: Vec::new(),
        }
    }

    #[test]
    fn job_json_uses_the_names_render_mjs_reads() {
        let v = serde_json::to_value(job()).unwrap();
        assert_eq!(v["scenes"][0]["durationInFrames"], 45);
        assert!(v["scenes"][0]["file"].is_null());
        assert_eq!(v["fps"], 30);
        assert_eq!(v["output"], "x.mp4");
        assert!(v.get("assets").is_none(), "no assets key without assets");
        assert!(v["scenes"][0].get("assets").is_none());
        let mut with = job();
        with.assets.push(JobAsset {
            id: "a1b2c3d4e5f6".into(),
            file: "f.json".into(),
            loops: false,
            sha256: "secret-not-sent".into(),
        });
        let v = serde_json::to_value(with).unwrap();
        assert_eq!(v["assets"], serde_json::json!([{"id": "a1b2c3d4e5f6", "file": "f.json", "loops": false}]));
    }

    #[test]
    fn forwards_progress_and_succeeds_on_done() {
        let renderer = fake_renderer(
            r#"console.log(JSON.stringify({type:"progress",value:0.5,message:"Merender"}));
               console.log(JSON.stringify({type:"done"}));"#,
        );
        let work = tempfile::tempdir().unwrap();
        let mut seen = Vec::new();
        run_node(
            renderer.path(),
            "render",
            &job(),
            &work.path().join("job.json"),
            &AtomicBool::new(false),
            Duration::from_secs(30),
            &mut |v, m| seen.push((v, m.to_string())),
        )
        .unwrap();
        assert_eq!(seen, vec![(0.5, "Merender".to_string())]);
        assert!(work.path().join("job.json").is_file());
    }

    #[test]
    fn surfaces_the_error_line_not_the_exit_code() {
        let renderer = fake_renderer(
            r#"console.log(JSON.stringify({type:"error",message:"Baris 3: fetch tidak boleh dipakai."}));
               process.exit(1);"#,
        );
        let work = tempfile::tempdir().unwrap();
        let err = run_node(
            renderer.path(),
            "check",
            &job(),
            &work.path().join("job.json"),
            &AtomicBool::new(false),
            Duration::from_secs(30),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err, "Baris 3: fetch tidak boleh dipakai.");
    }

    #[test]
    fn passes_mode_and_job_path_as_arguments() {
        let renderer = fake_renderer(
            r#"console.log(JSON.stringify({type:"progress",value:0.1,message:process.argv[2]}));
               const fs = require("node:fs");
               const job = JSON.parse(fs.readFileSync(process.argv[3], "utf8"));
               console.log(JSON.stringify({type:"progress",value:0.2,message:String(job.width)}));
               console.log(JSON.stringify({type:"done"}));"#
                .replace(
                    "require(\"node:fs\")",
                    "(await import(\"node:fs\")).default",
                )
                .as_str(),
        );
        let work = tempfile::tempdir().unwrap();
        let mut seen = Vec::new();
        run_node(
            renderer.path(),
            "check",
            &job(),
            &work.path().join("job.json"),
            &AtomicBool::new(false),
            Duration::from_secs(30),
            &mut |_, m| seen.push(m.to_string()),
        )
        .unwrap();
        assert_eq!(seen, vec!["check".to_string(), "1280".to_string()]);
    }
}
