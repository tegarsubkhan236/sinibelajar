use serde::Serialize;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Every child process goes through here so no console window flashes on Windows.
pub fn command<S: AsRef<OsStr>>(program: S) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

/// Kills our own child and everything it started (headless Chrome, ffmpeg, ...).
fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let _ = command("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs `cmd`, feeding `stdin` (if any) from a separate thread, and calls `on_line`
/// for each stdout line as it arrives. `Ok` holds the whole stdout.
/// Cancelling or exceeding `timeout` kills the whole process tree.
pub fn run(
    mut cmd: Command,
    stdin: Option<&str>,
    cancel: &AtomicBool,
    timeout: Duration,
    on_line: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let program = cmd.get_program().to_string_lossy().to_string();
    cmd.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Tidak bisa menjalankan {program}: {e}"))?;

    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let data = text.as_bytes().to_vec();
        thread::spawn(move || {
            let _ = pipe.write_all(&data);
        });
    }

    let mut err_pipe = child.stderr.take().expect("stderr is piped");
    let err_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = err_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).to_string()
    });

    let out_pipe = child.stdout.take().expect("stdout is piped");
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let mut reader = BufReader::new(out_pipe);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf)
                        .trim_end_matches(['\r', '\n'])
                        .to_string();
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let started = Instant::now();
    let stop_reason = |child: &mut Child| -> Option<String> {
        if cancel.load(Ordering::SeqCst) {
            kill_tree(child);
            return Some("Dibatalkan".to_string());
        }
        if started.elapsed() > timeout {
            kill_tree(child);
            let secs = (timeout.as_secs_f32().round() as u64).max(1);
            return Some(format!("Waktu habis setelah {secs} detik"));
        }
        None
    };

    let mut lines: Vec<String> = Vec::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                on_line(&line);
                lines.push(line);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Some(reason) = stop_reason(&mut child) {
            return Err(reason);
        }
    }

    // stdout is closed; wait for the exit while still honouring cancel and timeout.
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if let Some(reason) = stop_reason(&mut child) {
                    return Err(reason);
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("Gagal menunggu {program}: {e}")),
        }
    };

    if status.success() {
        return Ok(lines.join("\n"));
    }
    let stderr = err_thread.join().unwrap_or_default();
    let stderr = stderr.trim();
    if stderr.is_empty() {
        let code = status.code().map_or("?".to_string(), |c| c.to_string());
        Err(format!("{program} gagal (kode {code})"))
    } else {
        Err(stderr.chars().take(2000).collect())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolStatus {
    pub name: String,
    pub ok: bool,
    /// What to do when the tool is missing; empty when `ok`.
    pub hint: String,
}

/// stdout and stderr (trimmed) of `program arg`, or `None` when it cannot be started.
/// The exit code does not matter: some tools print their version and exit non-zero.
pub fn output_of(program: &str, arg: &str) -> Option<String> {
    output_of_args(program, &[arg])
}

pub fn output_of_args(program: &str, args: &[&str]) -> Option<String> {
    let out = command(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Some(text.trim().to_string())
}

fn responds(program: &str, arg: &str) -> bool {
    command(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Checks everything the pipeline shells out to.
pub fn check_tools(renderer_dir: &Path) -> Vec<ToolStatus> {
    let status = |name: &str, ok: bool, hint: &str| ToolStatus {
        name: name.to_string(),
        ok,
        hint: if ok { String::new() } else { hint.to_string() },
    };
    vec![
        status(
            "claude",
            responds("claude", "--version"),
            "Pasang Claude Code dan login (jalankan `claude` sekali di terminal).",
        ),
        status(
            "node",
            responds("node", "--version"),
            "Pasang Node.js dari nodejs.org.",
        ),
        status(
            "ffmpeg",
            responds("ffmpeg", "-version"),
            "Pasang FFmpeg dan pastikan ada di PATH (winget install Gyan.FFmpeg).",
        ),
        status(
            "ffprobe",
            responds("ffprobe", "-version"),
            "ffprobe ikut terpasang bersama FFmpeg; pastikan ada di PATH.",
        ),
        status(
            "renderer",
            renderer_dir.join("node_modules").is_dir(),
            "Jalankan `npm install` di folder renderer.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    fn node(script: &str) -> Command {
        let mut cmd = command("node");
        cmd.arg("-e").arg(script);
        cmd
    }

    #[test]
    fn run_passes_large_stdin() {
        let input = "abc\n".repeat(50_000); // 200 KB
        let cancel = AtomicBool::new(false);
        let out = run(
            node("process.stdin.pipe(process.stdout)"),
            Some(&input),
            &cancel,
            Duration::from_secs(30),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(out.trim_end(), input.trim_end());
    }

    #[test]
    fn run_reports_each_line() {
        let cancel = AtomicBool::new(false);
        let mut lines = Vec::new();
        run(
            node("console.log('satu');console.log('dua')"),
            None,
            &cancel,
            Duration::from_secs(30),
            &mut |l| lines.push(l.to_string()),
        )
        .unwrap();
        assert_eq!(lines, vec!["satu", "dua"]);
    }

    #[test]
    fn run_stops_on_cancel() {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let err = run(
            node("setTimeout(()=>{},60000)"),
            None,
            &cancel,
            Duration::from_secs(120),
            &mut |_| {},
        )
        .unwrap_err();
        assert_eq!(err, "Dibatalkan");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn run_times_out() {
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let err = run(
            node("setTimeout(()=>{},60000)"),
            None,
            &cancel,
            Duration::from_millis(500),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(err.contains("Waktu habis"), "got {err:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn run_reports_stderr_on_failure() {
        let cancel = AtomicBool::new(false);
        let err = run(
            node("console.error('boom');process.exit(3)"),
            None,
            &cancel,
            Duration::from_secs(30),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(err.contains("boom"), "got {err:?}");
    }

    #[test]
    fn run_reports_missing_program() {
        let cancel = AtomicBool::new(false);
        let err = run(
            command("program-yang-tidak-ada-xyz"),
            None,
            &cancel,
            Duration::from_secs(5),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(err.contains("program-yang-tidak-ada-xyz"), "got {err:?}");
    }

    #[test]
    fn check_tools_lists_every_tool_with_hint() {
        let dir = tempfile::tempdir().unwrap();
        let tools = check_tools(dir.path());
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["claude", "node", "ffmpeg", "ffprobe", "renderer"]
        );
        let node = tools.iter().find(|t| t.name == "node").unwrap();
        assert!(node.ok);
        // renderer/node_modules does not exist in the empty temp dir
        let renderer = tools.iter().find(|t| t.name == "renderer").unwrap();
        assert!(!renderer.ok);
        assert!(renderer.hint.contains("npm install"));
    }
}
