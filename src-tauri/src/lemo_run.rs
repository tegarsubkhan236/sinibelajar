//! Runs Claude Code on a Lemo film. Claude gets Bash and file tools here, unlike every other
//! call in the app, so the run is bounded by a money cap, a time limit, cancel, and a guard
//! that stops it when it writes a file outside the film's own folder. (The guard sees the
//! `Write` and `Edit` tools only; Bash commands are not scanned. See the design doc.)

use crate::jobs::JobCtx;
use crate::lemo::LEMO_COMMIT;
use crate::process;
use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const RECORD_FILE: &str = "lemo.json";
const WRITE_TOOLS: [&str; 2] = ["Write", "Edit"];

/// The CLI arguments of a Lemo run. The prompt goes through stdin, never argv.
pub fn claude_args(budget_usd: f64, model: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--safe-mode",
        "--tools",
        "Bash,Read,Write,Edit,Glob,Grep",
        "--allowed-tools",
        "Bash",
        "Read",
        "Write",
        "Edit",
        "Glob",
        "Grep",
        "--permission-prompts",
        "none",
        "--no-session-persistence",
        "--effort",
        "high",
        "--max-budget-usd",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push(format!("{budget_usd:.2}"));
    args.extend(
        ["--output-format", "stream-json", "--verbose"]
            .iter()
            .map(|s| s.to_string()),
    );
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    args
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    ToolUse {
        name: String,
        file_path: Option<String>,
        summary: String,
    },
    Result {
        ok: bool,
        subtype: String,
        cost_usd: f64,
        turns: u64,
        text: String,
    },
}

/// What one line of the CLI's `stream-json` output means to us. Anything else is ignored.
pub fn parse_events(line: &str) -> Vec<Event> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    match v["type"].as_str() {
        Some("assistant") => v["message"]["content"]
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter(|b| b["type"] == "tool_use")
                    .map(|b| {
                        let file_path = b["input"]["file_path"].as_str().map(String::from);
                        let summary = file_path
                            .clone()
                            .or_else(|| b["input"]["command"].as_str().map(String::from))
                            .unwrap_or_default();
                        Event::ToolUse {
                            name: b["name"].as_str().unwrap_or_default().to_string(),
                            file_path,
                            summary: summary.chars().take(120).collect(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Some("result") => {
            let subtype = v["subtype"].as_str().unwrap_or_default().to_string();
            vec![Event::Result {
                ok: !v["is_error"].as_bool().unwrap_or(false) && subtype == "success",
                subtype,
                cost_usd: v["total_cost_usd"].as_f64().unwrap_or(0.0),
                turns: v["num_turns"].as_u64().unwrap_or(0),
                text: v["result"].as_str().unwrap_or_default().to_string(),
            }]
        }
        _ => Vec::new(),
    }
}

/// Lowercased components with `.` and `..` resolved, so two spellings of a path compare equal.
fn components_of(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut parts: Vec<String> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other.to_lowercase()),
        }
    }
    parts
}

fn is_absolute(text: &str) -> bool {
    let t = text.replace('\\', "/");
    t.starts_with('/') || t.chars().nth(1) == Some(':')
}

/// True when `file_path` (relative paths are taken from `base`, where Claude runs) is not
/// inside any of the `allowed` folders.
pub fn outside_allowed(file_path: &str, base: &Path, allowed: &[PathBuf]) -> bool {
    let full = if is_absolute(file_path) {
        PathBuf::from(file_path)
    } else {
        base.join(file_path)
    };
    let target = components_of(&full);
    !allowed.iter().any(|root| {
        let root = components_of(root);
        !root.is_empty() && target.starts_with(&root)
    })
}

fn any_file(dir: &Path, depth: u32, wanted: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        if path.is_dir() {
            depth > 0 && any_file(&path, depth - 1, wanted)
        } else {
            wanted(&path)
        }
    })
}

/// How far the film folder says the work has got: a fraction and an Indonesian label.
pub fn phase_of(film_dir: &Path) -> (f32, &'static str) {
    let ext = |p: &Path, e: &str| {
        p.extension()
            .is_some_and(|x| x.to_string_lossy().eq_ignore_ascii_case(e))
    };
    if film_dir.join("final.mp4").is_file() {
        return (0.95, "Menyelesaikan");
    }
    if any_file(film_dir, 3, &|p| ext(p, "mp4")) {
        return (0.85, "Merender");
    }
    let out = film_dir.join("out");
    if any_file(&out, 2, &|p| ext(p, "wav")) {
        return (0.70, "Membuat suara efek");
    }
    if any_file(&out.join("stills"), 1, &|_| true) {
        return (0.40, "Mencoba tampilan");
    }
    if film_dir.join("TREATMENT.md").is_file() {
        return (0.10, "Menulis konsep");
    }
    (0.05, "Claude membaca panduan")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub style: String,
    pub commit: String,
    pub started_at: u64,
    pub seconds: u64,
    pub cost_usd: f64,
    pub turns: u64,
    pub ok: bool,
    pub error: Option<String>,
    /// False when the run was stopped before Claude reported its cost (cancel, timeout,
    /// guard): `cost_usd` is then 0 but the real cost is not.
    #[serde(default = "cost_known_default")]
    pub cost_known: bool,
}

fn cost_known_default() -> bool {
    true
}

pub fn read_record(project_dir: &Path) -> Option<RunRecord> {
    Store::read_json(&project_dir.join(RECORD_FILE)).ok()
}

pub fn write_record(project_dir: &Path, record: &RunRecord) -> Result<(), String> {
    Store::write_json(&project_dir.join(RECORD_FILE), record)
}

/// What to start: the real `claude`, or a stand-in in tests.
pub struct Launch {
    pub program: OsString,
    pub pre_args: Vec<OsString>,
}

impl Launch {
    pub fn claude() -> Launch {
        Launch {
            program: "claude".into(),
            pre_args: Vec::new(),
        }
    }
}

pub struct Request<'a> {
    /// The Lemo library root; Claude runs here.
    pub home: &'a Path,
    pub film_name: &'a str,
    pub prompt: &'a str,
    pub model: Option<&'a str>,
    pub budget_usd: f64,
    pub timeout: Duration,
    pub style: &'a str,
}

type Failure = (String, RunRecord);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_stop(message: &str) -> bool {
    message.starts_with("Dibatalkan") || message.starts_with("Waktu habis")
}

fn fail(mut record: RunRecord, message: String, started: Instant) -> Failure {
    record.seconds = started.elapsed().as_secs();
    record.error = Some(message.clone());
    (message, record)
}

/// Same as [`run`], with the program injected. `Ok` means Claude reported success and
/// `films/<film_name>/final.mp4` exists; the caller writes `lemo.json` from either side.
#[allow(clippy::result_large_err)] // the error side is the rare path; it carries the whole record
pub fn run_with(launch: &Launch, req: &Request, ctx: &JobCtx) -> Result<RunRecord, Failure> {
    let started = Instant::now();
    let mut record = RunRecord {
        style: req.style.to_string(),
        commit: LEMO_COMMIT.to_string(),
        started_at: now_ms(),
        seconds: 0,
        cost_usd: 0.0,
        turns: 0,
        ok: false,
        error: None,
        cost_known: false,
    };

    let film_dir = req.home.join("films").join(req.film_name);
    if let Err(e) = std::fs::create_dir_all(&film_dir) {
        return Err(fail(
            record,
            format!("Gagal membuat folder film: {e}"),
            started,
        ));
    }

    // A film from an earlier run must not pass for this run's result (the video of that run
    // already lives, conformed, in the project as video.mp4).
    let _ = std::fs::remove_file(film_dir.join("final.mp4"));

    let mut cmd = process::command(&launch.program);
    cmd.args(&launch.pre_args)
        .args(claude_args(req.budget_usd, req.model))
        .current_dir(req.home);
    // Lemo's own scripts call uv; hand it over when this process's PATH predates its install.
    if let Some(dir) = crate::lemo::uv_fallback_dir() {
        cmd.env(
            "PATH",
            crate::lemo::path_with(&dir, std::env::var_os("PATH")),
        );
    }

    let allowed = [film_dir.clone()];
    let mut steps = 0u32;
    let mut best = 0.0f32;
    let mut violation: Option<String> = None;
    let mut reported: Option<Event> = None;

    let ran = process::run(
        cmd,
        Some(req.prompt),
        &ctx.cancel,
        req.timeout,
        &mut |line| {
            for event in parse_events(line) {
                match event {
                    Event::ToolUse {
                        name, file_path, ..
                    } => {
                        steps += 1;
                        let escaped = WRITE_TOOLS.contains(&name.as_str())
                            && file_path
                                .as_deref()
                                .is_some_and(|p| outside_allowed(p, req.home, &allowed));
                        if escaped && violation.is_none() {
                            violation = file_path.clone();
                            ctx.cancel.store(true, Ordering::SeqCst);
                        }
                        let (fraction, label) = phase_of(&film_dir);
                        best = best.max(fraction);
                        (ctx.progress)(best, &format!("{label} · {steps} langkah"));
                    }
                    result @ Event::Result { .. } => reported = Some(result),
                }
            }
        },
    );

    if let Some(Event::Result {
        cost_usd, turns, ..
    }) = &reported
    {
        record.cost_usd = *cost_usd;
        record.turns = *turns;
        record.cost_known = true;
    }
    if let Some(path) = violation {
        return Err(fail(
            record,
            format!("Claude mencoba menulis di luar folder film: {path}"),
            started,
        ));
    }
    if let Some(e) = ran.as_ref().err().filter(|e| is_stop(e)) {
        return Err(fail(record, e.clone(), started));
    }
    let Some(Event::Result {
        ok,
        subtype,
        cost_usd,
        text,
        ..
    }) = reported
    else {
        let message = match ran {
            Err(e) => e,
            Ok(_) => "Claude selesai tanpa melaporkan hasil.".to_string(),
        };
        return Err(fail(record, message, started));
    };
    if !ok {
        let message = if subtype.contains("budget") {
            format!(
                "Batas biaya ${:.2} tercapai (terpakai ${cost_usd:.2}); folder film disimpan untuk dilanjutkan.",
                req.budget_usd
            )
        } else {
            let detail: String = text.chars().take(300).collect();
            format!("Claude berhenti ({subtype}): {detail}")
        };
        return Err(fail(record, message, started));
    }
    if !film_dir.join("final.mp4").is_file() {
        return Err(fail(
            record,
            "Claude selesai, tetapi final.mp4 tidak dibuat.".to_string(),
            started,
        ));
    }
    record.ok = true;
    record.seconds = started.elapsed().as_secs();
    Ok(record)
}

#[allow(clippy::result_large_err)]
pub fn run(req: &Request, ctx: &JobCtx) -> Result<RunRecord, Failure> {
    run_with(&Launch::claude(), req, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::JobCtx;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    // ---- pure helpers -------------------------------------------------------------

    #[test]
    fn claude_args_are_safe_and_bounded() {
        let args = claude_args(10.0, None);
        assert!(args.contains(&"--safe-mode".to_string()));
        assert!(!args.iter().any(|a| a == "--dangerously-skip-permissions"));
        let i = args.iter().position(|a| a == "--max-budget-usd").unwrap();
        assert_eq!(args[i + 1], "10.00");
        let i = args.iter().position(|a| a == "--output-format").unwrap();
        assert_eq!(args[i + 1], "stream-json");
        assert!(args.contains(&"--verbose".to_string()));
        assert!(!args.contains(&"--model".to_string()));
        let with = claude_args(2.5, Some(" claude-sonnet-5-5 "));
        let i = with.iter().position(|a| a == "--model").unwrap();
        assert_eq!(with[i + 1], "claude-sonnet-5-5");
        let i = with.iter().position(|a| a == "--max-budget-usd").unwrap();
        assert_eq!(with[i + 1], "2.50");
    }

    #[test]
    fn parse_events_reads_tool_use_and_result() {
        // Shapes taken from a real run of the Claude CLI (stream-json, version 2.1.348).
        let write = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"ok"},{"type":"tool_use","name":"Write","input":{"file_path":"C:\\x\\repo\\films\\spike\\index.html"}}]}}"#;
        match parse_events(write).as_slice() {
            [
                Event::ToolUse {
                    name, file_path, ..
                },
            ] => {
                assert_eq!(name, "Write");
                assert_eq!(
                    file_path.as_deref(),
                    Some(r"C:\x\repo\films\spike\index.html")
                );
            }
            other => panic!("{other:?}"),
        }
        let bash = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"ls -la"}}]}}"#;
        match parse_events(bash).as_slice() {
            [
                Event::ToolUse {
                    name,
                    file_path,
                    summary,
                },
            ] => {
                assert_eq!(name, "Bash");
                assert!(file_path.is_none());
                assert_eq!(summary, "ls -la");
            }
            other => panic!("{other:?}"),
        }
        let result = r#"{"type":"result","subtype":"success","is_error":false,"total_cost_usd":2.2630667,"num_turns":61,"result":"The film is built"}"#;
        match parse_events(result).as_slice() {
            [
                Event::Result {
                    ok,
                    subtype,
                    cost_usd,
                    turns,
                    text,
                },
            ] => {
                assert!(ok);
                assert_eq!(subtype, "success");
                assert!((cost_usd - 2.2630667).abs() < 1e-9);
                assert_eq!(*turns, 61);
                assert_eq!(text, "The film is built");
            }
            other => panic!("{other:?}"),
        }
        let budget = r#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":10.2,"num_turns":90}"#;
        match parse_events(budget).as_slice() {
            [Event::Result { ok, subtype, .. }] => {
                assert!(!ok);
                assert_eq!(subtype, "error_max_budget_usd");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parse_events_sees_every_tool_use_in_one_message() {
        let line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Write","input":{"file_path":"a"}},{"type":"tool_use","name":"Edit","input":{"file_path":"b"}}]}}"#;
        assert_eq!(parse_events(line).len(), 2);
    }

    #[test]
    fn parse_events_ignores_garbage_and_other_types() {
        assert!(parse_events("").is_empty());
        assert!(parse_events("bukan json").is_empty());
        assert!(parse_events(r#"{"type":"system","subtype":"init"}"#).is_empty());
        assert!(parse_events(r#"{"type":"user","message":{"content":[]}}"#).is_empty());
    }

    #[test]
    fn outside_allowed_table() {
        let base = Path::new("C:/lemo");
        let film = vec![PathBuf::from("C:/lemo/films/film-1")];
        let outside = |p: &str| outside_allowed(p, base, &film);
        assert!(!outside("C:/lemo/films/film-1/index.html"));
        assert!(!outside(r"C:\lemo\films\film-1\out\a.png"));
        assert!(
            !outside("c:/LEMO/films/Film-1/x"),
            "Windows paths ignore case"
        );
        assert!(
            outside("C:/lemo/films/film-1/../film-2/x"),
            "dot-dot escape"
        );
        assert!(
            outside("C:/lemo/films/film-10/x"),
            "same prefix, other folder"
        );
        assert!(outside("C:/lemo/core/lib.js"));
        assert!(outside("C:/Users/tegar/evil.txt"));
        assert!(outside("/tmp/evil.txt"));
        // Relative paths are relative to where Claude runs (the library root).
        assert!(!outside("films/film-1/TREATMENT.md"));
        assert!(outside("core/lib.js"));
        assert!(outside("../outside.txt"));
        assert!(outside("films/film-1/../../core/lib.js"));
    }

    #[test]
    fn phase_of_moves_forward_with_files() {
        let dir = tempfile::tempdir().unwrap();
        let film = dir.path();
        let mut seen = vec![phase_of(film)];
        std::fs::write(film.join("TREATMENT.md"), "x").unwrap();
        seen.push(phase_of(film));
        std::fs::create_dir_all(film.join("out").join("stills")).unwrap();
        std::fs::write(film.join("out").join("stills").join("a.jpg"), "x").unwrap();
        seen.push(phase_of(film));
        std::fs::write(film.join("out").join("mix.wav"), "x").unwrap();
        seen.push(phase_of(film));
        std::fs::write(film.join("out").join("film.mp4"), "x").unwrap();
        seen.push(phase_of(film));
        std::fs::write(film.join("final.mp4"), "x").unwrap();
        seen.push(phase_of(film));
        let labels: Vec<&str> = seen.iter().map(|p| p.1).collect();
        assert_eq!(
            labels,
            [
                "Claude membaca panduan",
                "Menulis konsep",
                "Mencoba tampilan",
                "Membuat suara efek",
                "Merender",
                "Menyelesaikan"
            ]
        );
        assert!(seen.windows(2).all(|w| w[0].0 < w[1].0), "{seen:?}");
    }

    #[test]
    fn record_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_record(dir.path()).is_none());
        let rec = RunRecord {
            style: "whiteboard".to_string(),
            commit: "abc".to_string(),
            started_at: 5,
            seconds: 790,
            cost_usd: 2.26,
            turns: 61,
            ok: true,
            error: None,
            cost_known: true,
        };
        write_record(dir.path(), &rec).unwrap();
        assert_eq!(read_record(dir.path()), Some(rec));
    }

    // ---- the run, against a fake `claude` -------------------------------------------

    fn node_ok() -> bool {
        crate::process::output_of("node", "--version").is_some()
    }

    const FAKE: &str = r#"
const fs = require('fs');
const path = require('path');
const os = require('os');
const mode = process.argv[2];
const name = process.argv[3];
const film = path.join(process.cwd(), 'films', name);
const say = (o) => console.log(JSON.stringify(o));
const write = (p) => say({type:'assistant',message:{content:[{type:'tool_use',name:'Write',input:{file_path:p}}]}});
const result = (o) => say(Object.assign({type:'result',subtype:'success',is_error:false,total_cost_usd:1.5,num_turns:7,result:'klaar'}, o));
fs.mkdirSync(film, {recursive:true});
if (mode === 'success') {
  write(path.join(film, 'TREATMENT.md'));
  fs.writeFileSync(path.join(film, 'TREATMENT.md'), 'x');
  fs.writeFileSync(path.join(film, 'final.mp4'), 'x');
  write(path.join(film, 'final.mp4'));
  result({});
} else if (mode === 'nofinal') {
  result({});
} else if (mode === 'budget') {
  write(path.join(film, 'TREATMENT.md'));
  result({subtype:'error_max_budget_usd', is_error:true, total_cost_usd:10.2, num_turns:90});
  console.error('budget');
  process.exit(1);
} else if (mode === 'outside') {
  write(path.join(os.tmpdir(), 'lemo-evil.txt'));
  setTimeout(() => {}, 30000);
} else if (mode === 'hang') {
  write(path.join(film, 'TREATMENT.md'));
  setTimeout(() => {}, 30000);
}
"#;

    struct Harness {
        _dir: tempfile::TempDir,
        home: PathBuf,
        launch: Launch,
    }

    fn harness(mode: &str) -> Harness {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("lemo-opuscar");
        std::fs::create_dir_all(&home).unwrap();
        let script = dir.path().join("fake-claude.js");
        std::fs::write(&script, FAKE).unwrap();
        let launch = Launch {
            program: "node".into(),
            pre_args: vec![script.into_os_string(), mode.into(), "film-1".into()],
        };
        Harness {
            _dir: dir,
            home,
            launch,
        }
    }

    fn request<'a>(h: &'a Harness, timeout: Duration) -> Request<'a> {
        Request {
            home: &h.home,
            film_name: "film-1",
            prompt: "buat film",
            model: None,
            budget_usd: 10.0,
            timeout,
            style: "whiteboard",
        }
    }

    fn ctx_with(values: Arc<Mutex<Vec<f32>>>) -> JobCtx {
        JobCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(move |v, _| values.lock().unwrap().push(v)),
        }
    }

    fn quiet() -> JobCtx {
        ctx_with(Arc::new(Mutex::new(Vec::new())))
    }

    #[test]
    fn success_returns_record_and_requires_final_mp4() {
        if !node_ok() {
            eprintln!("node not available; skipping");
            return;
        }
        let h = harness("success");
        let rec = run_with(&h.launch, &request(&h, Duration::from_secs(30)), &quiet()).unwrap();
        assert!(rec.ok);
        assert_eq!(rec.turns, 7);
        assert!((rec.cost_usd - 1.5).abs() < 1e-9);
        assert_eq!(rec.style, "whiteboard");
        assert_eq!(rec.commit, crate::lemo::LEMO_COMMIT);
        assert!(
            h.home
                .join("films")
                .join("film-1")
                .join("final.mp4")
                .is_file()
        );
    }

    #[test]
    fn missing_final_mp4_is_an_error_with_the_cost() {
        if !node_ok() {
            return;
        }
        let h = harness("nofinal");
        let (msg, rec) =
            run_with(&h.launch, &request(&h, Duration::from_secs(30)), &quiet()).unwrap_err();
        assert!(msg.contains("final.mp4"), "{msg}");
        assert!(!rec.ok);
        assert!((rec.cost_usd - 1.5).abs() < 1e-9, "cost is kept: {rec:?}");
        assert_eq!(rec.error.as_deref(), Some(msg.as_str()));
    }

    #[test]
    fn over_budget_is_a_clear_error_and_keeps_the_folder() {
        if !node_ok() {
            return;
        }
        let h = harness("budget");
        let (msg, rec) =
            run_with(&h.launch, &request(&h, Duration::from_secs(30)), &quiet()).unwrap_err();
        assert!(msg.contains("$10.00"), "the cap: {msg}");
        assert!(msg.contains("$10.20"), "what was spent: {msg}");
        assert!(msg.contains("folder film disimpan"), "{msg}");
        assert!(!rec.ok);
        assert!((rec.cost_usd - 10.2).abs() < 1e-9);
        assert!(h.home.join("films").join("film-1").is_dir());
    }

    #[test]
    fn write_outside_the_film_folder_stops_the_run_quickly() {
        if !node_ok() {
            return;
        }
        let h = harness("outside");
        let started = std::time::Instant::now();
        let (msg, _) =
            run_with(&h.launch, &request(&h, Duration::from_secs(60)), &quiet()).unwrap_err();
        assert!(msg.contains("di luar folder film"), "{msg}");
        assert!(msg.contains("lemo-evil.txt"), "{msg}");
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "stopped by the guard, not by the timeout"
        );
    }

    #[test]
    fn a_final_mp4_left_by_an_earlier_run_is_not_accepted() {
        if !node_ok() {
            return;
        }
        let h = harness("nofinal");
        let film = h.home.join("films").join("film-1");
        std::fs::create_dir_all(&film).unwrap();
        std::fs::write(film.join("final.mp4"), "old film").unwrap();
        let (msg, rec) =
            run_with(&h.launch, &request(&h, Duration::from_secs(30)), &quiet()).unwrap_err();
        assert!(msg.contains("final.mp4"), "{msg}");
        assert!(!rec.ok);
    }

    #[test]
    fn a_stopped_run_says_its_cost_is_unknown() {
        if !node_ok() {
            return;
        }
        let h = harness("hang");
        let ctx = quiet();
        let cancel = ctx.cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            cancel.store(true, Ordering::SeqCst);
        });
        let (_, rec) =
            run_with(&h.launch, &request(&h, Duration::from_secs(60)), &ctx).unwrap_err();
        assert!(!rec.cost_known, "{rec:?}");
    }

    #[test]
    fn a_reported_run_knows_its_cost() {
        if !node_ok() {
            return;
        }
        let h = harness("nofinal");
        let (_, rec) =
            run_with(&h.launch, &request(&h, Duration::from_secs(30)), &quiet()).unwrap_err();
        assert!(rec.cost_known, "{rec:?}");
    }

    #[test]
    fn old_records_without_cost_known_load_as_known() {
        let json = r#"{"style":"s","commit":"c","started_at":1,"seconds":2,"cost_usd":0.5,"turns":3,"ok":true,"error":null}"#;
        let rec: RunRecord = serde_json::from_str(json).unwrap();
        assert!(rec.cost_known);
    }

    #[test]
    fn cancel_kills_the_run() {
        if !node_ok() {
            return;
        }
        let h = harness("hang");
        let ctx = quiet();
        let cancel = ctx.cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            cancel.store(true, Ordering::SeqCst);
        });
        let (msg, rec) =
            run_with(&h.launch, &request(&h, Duration::from_secs(60)), &ctx).unwrap_err();
        assert_eq!(msg, "Dibatalkan");
        assert!(!rec.ok);
    }

    #[test]
    fn timeout_is_reported() {
        if !node_ok() {
            return;
        }
        let h = harness("hang");
        let (msg, _) =
            run_with(&h.launch, &request(&h, Duration::from_secs(2)), &quiet()).unwrap_err();
        assert!(msg.contains("Waktu habis"), "{msg}");
    }

    #[test]
    fn progress_never_decreases() {
        if !node_ok() {
            return;
        }
        let h = harness("success");
        let values = Arc::new(Mutex::new(Vec::new()));
        run_with(
            &h.launch,
            &request(&h, Duration::from_secs(30)),
            &ctx_with(values.clone()),
        )
        .unwrap();
        let values = values.lock().unwrap();
        assert!(!values.is_empty());
        assert!(values.windows(2).all(|w| w[0] <= w[1]), "{values:?}");
        assert!(values.iter().all(|v| (0.0..=1.0).contains(v)), "{values:?}");
    }

    /// Real Claude and a real Lemo install: spends credit (capped at $2) and takes minutes.
    /// Needs Lemo installed from the app's Settings; skips with a message otherwise.
    /// Run: cargo test lemo_live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn lemo_live_makes_a_short_film() {
        let appdata = match std::env::var_os("APPDATA") {
            Some(a) => PathBuf::from(a),
            None => return eprintln!("skip: APPDATA is not set"),
        };
        let settings = appdata
            .join("com.tegarsubkhan236.sinibelajar")
            .join("settings.json");
        let home = crate::lemo::home(&settings);
        let status = crate::lemo::status(&home);
        if !status.ready {
            return eprintln!("skip: Lemo is not installed and ready (install it in Settings)");
        }

        let film = "live-test";
        let film_dir = home.join("films").join(film);
        let input = film_dir.join("input");
        std::fs::create_dir_all(&input).unwrap();
        let tone = input.join("scene-1.mp3");
        let made = process::command("ffmpeg")
            .args(["-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=6"])
            .arg(&tone)
            .output()
            .unwrap();
        assert!(made.status.success(), "ffmpeg could not make the tone");

        let scenes = [(
            "scene-1.mp3".to_string(),
            6.0,
            "Air menguap dari laut.".to_string(),
        )];
        let prompt = crate::lemo_prompt::build(&crate::lemo_prompt::PromptInput {
            style: "whiteboard",
            topic: "Siklus air",
            language: "Indonesia",
            direction_notes: "",
            scenes: &scenes,
            size: (1280, 720),
            film_name: film,
        });
        let req = Request {
            home: &home,
            film_name: film,
            prompt: &prompt,
            model: None,
            budget_usd: 2.0,
            timeout: Duration::from_secs(30 * 60),
            style: "whiteboard",
        };
        let result = run(&req, &quiet());
        let record = match result {
            Ok(r) => r,
            Err((e, r)) => panic!("Lemo run failed: {e} (cost ${:.2})", r.cost_usd),
        };
        eprintln!(
            "cost ${:.2}, {} s, {} turns",
            record.cost_usd, record.seconds, record.turns
        );

        let final_mp4 = film_dir.join("final.mp4");
        assert!(final_mp4.exists(), "final.mp4 was not written");
        let out = film_dir.join("conformed.mp4");
        let frames = crate::lemo_conform::expected_frames(&[6.0]);
        crate::lemo_conform::conform(&final_mp4, &out, (1280, 720), frames, &quiet()).unwrap();
        assert!(out.exists());
    }
}
