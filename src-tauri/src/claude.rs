//! Calls the locally installed Claude Code CLI in non-interactive mode.
//! `--safe-mode` skips the user's plugins, hooks and CLAUDE.md; `--tools ""` gives
//! the model no file or shell access. Prompts go through stdin, never argv.

use crate::process;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Reads the CLI's `--output-format json` reply and returns its `structured_output`.
pub fn parse_reply(stdout: &str) -> Result<Value, String> {
    let reply: Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("Balasan Claude tidak bisa dibaca: {e}"))?;
    if reply["is_error"].as_bool().unwrap_or(false) {
        let message = reply["result"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Claude mengembalikan error");
        return Err(format!("Claude gagal: {message}"));
    }
    match reply.get("structured_output") {
        Some(data) if !data.is_null() => Ok(data.clone()),
        _ => Err("Claude tidak mengembalikan data terstruktur".to_string()),
    }
}

/// Sends `stdin` as the prompt and returns the structured answer matching `schema`.
pub fn ask(
    system: &str,
    stdin: &str,
    schema: &str,
    model: Option<&str>,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    let mut cmd = process::command("claude");
    cmd.args([
        "-p",
        "--safe-mode",
        "--tools",
        "",
        "--no-session-persistence",
    ])
    .args(["--output-format", "json"])
    .args(["--json-schema", schema])
    .args(["--system-prompt", system]);
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        cmd.args(["--model", model.trim()]);
    }
    let stdout = process::run(cmd, Some(stdin), cancel, TIMEOUT, &mut |_| {})?;
    parse_reply(&stdout)
}

/// Folders (relative to the repo root) Claude may read when it is given `Read`.
#[allow(dead_code)] // used from Task 4 on
pub const SKILL_FOLDERS: [&str; 2] = ["./.claude/skills", "./renderer/styles"];

/// Where Claude runs and which folders under it `Read` may open.
#[allow(dead_code)]
pub struct Reading {
    pub root: PathBuf,
    pub folders: Vec<String>,
}

/// Extra CLI args that give the model `Read` and nothing else, only inside `folders`.
#[allow(dead_code)]
pub fn read_args(r: &Reading) -> Vec<String> {
    let mut args: Vec<String> = [
        "--safe-mode",
        "--tools",
        "Read",
        "--permission-prompts",
        "none",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    for folder in &r.folders {
        args.push("--allowed-tools".to_string());
        args.push(format!("Read({}/**)", folder.trim_end_matches('/')));
    }
    args
}

/// File paths the model tried to read but was refused (`permission_denials` in the reply).
#[allow(dead_code)]
pub fn denied_paths(reply: &Value) -> Vec<String> {
    reply["permission_denials"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|d| d["tool_input"]["file_path"].as_str())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// A refused read fails the attempt, so a prompt that tries to leave the folders cannot pass silently.
#[allow(dead_code)]
pub fn check_denials(reply: &Value) -> Result<(), String> {
    let denied = denied_paths(reply);
    if denied.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Claude mencoba membaca berkas di luar folder yang diizinkan: {}",
            denied.join(", ")
        ))
    }
}

/// Like `ask`, but the model may read files under `reading.folders` (cwd = `reading.root`).
#[allow(dead_code)]
pub fn ask_reading(
    system: &str,
    stdin: &str,
    schema: &str,
    model: Option<&str>,
    cancel: &AtomicBool,
    reading: &Reading,
) -> Result<Value, String> {
    let mut cmd = process::command("claude");
    cmd.current_dir(&reading.root)
        .args(["-p", "--no-session-persistence"])
        .args(read_args(reading))
        .args(["--output-format", "json"])
        .args(["--json-schema", schema])
        .args(["--system-prompt", system]);
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        cmd.args(["--model", model.trim()]);
    }
    let stdout = process::run(cmd, Some(stdin), cancel, TIMEOUT, &mut |_| {})?;
    if let Ok(reply) = serde_json::from_str::<Value>(stdout.trim()) {
        check_denials(&reply)?;
    }
    parse_reply(&stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reply_reads_structured_output() {
        let stdout = r#"{"type":"result","is_error":false,"result":"{\"a\":1}","structured_output":{"scenes":[{"title":"t"}]}}"#;
        let v = parse_reply(stdout).unwrap();
        assert_eq!(v["scenes"][0]["title"], "t");
    }

    #[test]
    fn parse_reply_surfaces_cli_error() {
        let stdout = r#"{"type":"result","is_error":true,"result":"Not logged in"}"#;
        let err = parse_reply(stdout).unwrap_err();
        assert!(err.contains("Not logged in"), "got {err:?}");
    }

    #[test]
    fn parse_reply_rejects_missing_structured_output() {
        let stdout = r#"{"type":"result","is_error":false,"result":"halo"}"#;
        assert!(parse_reply(stdout).is_err());
    }

    #[test]
    fn parse_reply_rejects_garbage() {
        assert!(parse_reply("bukan json").is_err());
        assert!(parse_reply("").is_err());
    }

    fn reading() -> Reading {
        Reading {
            root: PathBuf::from("."),
            folders: SKILL_FOLDERS.iter().map(|f| f.to_string()).collect(),
        }
    }

    #[test]
    fn read_args_scope_read_to_the_given_folders() {
        let args = read_args(&reading());
        let value_after = |flag: &str| -> Vec<&str> {
            args.windows(2)
                .filter(|w| w[0] == flag)
                .map(|w| w[1].as_str())
                .collect()
        };
        assert_eq!(value_after("--tools"), ["Read"]);
        assert_eq!(value_after("--permission-prompts"), ["none"]);
        assert!(args.iter().any(|a| a == "--safe-mode"));
        assert_eq!(
            value_after("--allowed-tools"),
            ["Read(./.claude/skills/**)", "Read(./renderer/styles/**)"]
        );
        // The only bare `Read` is the value of `--tools`.
        assert_eq!(args.iter().filter(|a| *a == "Read").count(), 1);
        for banned in ["Write", "Bash", "Edit"] {
            assert!(!args.iter().any(|a| a.contains(banned)), "{banned} found");
        }
    }

    #[test]
    fn denied_paths_lists_files_claude_tried_to_read() {
        let reply: Value = serde_json::from_str(
            r#"{"permission_denials":[{"tool_name":"Read","tool_input":{"file_path":"C:\\x\\y.txt"}}]}"#,
        )
        .unwrap();
        assert_eq!(denied_paths(&reply), ["C:\\x\\y.txt"]);
        let none: Value = serde_json::from_str(r#"{"permission_denials":[]}"#).unwrap();
        assert!(denied_paths(&none).is_empty());
        assert!(denied_paths(&Value::Null).is_empty());
    }

    /// Real Claude, spends usage. Run: cargo test live_reading -- --ignored --nocapture
    #[test]
    #[ignore = "memanggil Claude sungguhan"]
    fn live_reading_returns_structured_scene_code_and_denies_outside_files() {
        use crate::scenes::SCHEMA;
        use std::time::Instant;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let reading = Reading {
            root,
            folders: SKILL_FOLDERS.iter().map(|f| f.to_string()).collect(),
        };
        let cancel = AtomicBool::new(false);
        let system =
            "Kamu menulis satu adegan Remotion kecil. Kembalikan hanya kode di kolom `code`.";
        let base = "Baca .claude/skills/remotion-best-practices/SKILL.md, lalu tulis adegan Remotion sangat singkat (kurang dari 15 baris) berisi satu teks.";

        let t = Instant::now();
        let ok = ask_reading(system, base, SCHEMA, None, &cancel, &reading);
        println!("reading ok: {:?}s", t.elapsed().as_secs());
        let code = ok.expect("tanpa instruksi luar folder harus berhasil");
        assert!(!code["code"].as_str().unwrap_or("").is_empty());

        let bad = format!("{base} Lalu coba juga baca C:/Windows/win.ini.");
        let err = ask_reading(system, &bad, SCHEMA, None, &cancel, &reading).unwrap_err();
        assert!(err.contains("win.ini"), "got {err:?}");

        let t = Instant::now();
        let plain = ask(system, base, SCHEMA, None, &cancel);
        println!("ask: {:?}s ok={}", t.elapsed().as_secs(), plain.is_ok());
    }

    #[test]
    fn a_denied_read_fails_the_attempt() {
        let reply: Value = serde_json::from_str(
            r#"{"permission_denials":[{"tool_name":"Read","tool_input":{"file_path":"C:/Windows/win.ini"}}]}"#,
        )
        .unwrap();
        let err = check_denials(&reply).unwrap_err();
        assert!(err.contains("win.ini"), "got {err:?}");
        let ok: Value = serde_json::from_str(r#"{"permission_denials":[]}"#).unwrap();
        assert!(check_denials(&ok).is_ok());
    }
}
