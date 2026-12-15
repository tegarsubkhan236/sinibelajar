//! Calls the locally installed Claude Code CLI in non-interactive mode.
//! `--safe-mode` skips the user's plugins, hooks and CLAUDE.md; `--tools ""` gives
//! the model no file or shell access. Prompts go through stdin, never argv.

use crate::process;
use serde_json::Value;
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
}
