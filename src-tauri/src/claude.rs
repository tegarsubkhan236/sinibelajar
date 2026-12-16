//! Calls the locally installed Claude Code CLI in non-interactive mode.
//! `--safe-mode` skips the user's plugins, hooks and CLAUDE.md. `ask` uses `--tools ""`
//! (no file or shell access); `ask_reading` gives only `Read`, with cwd set to a
//! copied "skill pack" (the CLI reads anything under its cwd whatever the allow rules
//! say, so the pack holds only what Claude may see). Prompts go through stdin, never argv.

use crate::process;
use serde_json::Value;
use std::fs;
use std::path::{Component, Path, PathBuf};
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
    let mut cmd = base_command(system, schema, model);
    cmd.args(["--safe-mode", "--tools", ""]);
    let stdout = process::run(cmd, Some(stdin), cancel, TIMEOUT, &mut |_| {})?;
    parse_reply(&stdout)
}

/// The `claude -p` command shared by `ask` and `ask_reading`: JSON reply, schema, system prompt, model.
fn base_command(system: &str, schema: &str, model: Option<&str>) -> std::process::Command {
    let mut cmd = process::command("claude");
    cmd.args(["-p", "--no-session-persistence"])
        .args(["--output-format", "json"])
        .args(["--json-schema", schema])
        .args(["--system-prompt", system]);
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        cmd.args(["--model", model.trim()]);
    }
    cmd
}

/// Folders of the skill pack (see `prepare_pack`) Claude may read when it is given `Read`.
pub const SKILL_FOLDERS: [&str; 2] = ["./skills", "./styles"];

/// Where Claude runs and which folders under it `Read` may open.
pub struct Reading {
    pub root: PathBuf,
    pub folders: Vec<String>,
}

/// Extra CLI args that give the model `Read` and nothing else, only inside `folders`.
pub fn read_args(r: &Reading) -> Result<Vec<String>, String> {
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
        let name = folder.trim_end_matches('/');
        let bad = name.is_empty()
            || name == "."
            || folder.starts_with('/')
            || folder.starts_with('\\')
            || folder.contains(':')
            || name.split(['/', '\\']).any(|part| part == "..");
        if bad {
            return Err(format!("Folder baca tidak valid: {folder:?}"));
        }
        args.push("--allowed-tools".to_string());
        args.push(format!("Read({name}/**)"));
    }
    Ok(args)
}

/// One label per `permission_denials` entry: its file path, else its tool name.
pub fn denied_paths(reply: &Value) -> Vec<String> {
    reply["permission_denials"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|d| {
                    d["tool_input"]["file_path"]
                        .as_str()
                        .or_else(|| d["tool_name"].as_str())
                        .unwrap_or("(tidak diketahui)")
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Any denial fails the attempt (fail closed): a prompt that tries to read something not
/// allowed cannot pass silently, and a reply shape we do not understand is an error too.
pub fn check_denials(reply: &Value) -> Result<(), String> {
    match &reply["permission_denials"] {
        Value::Null => Ok(()),
        Value::Array(list) if list.is_empty() => Ok(()),
        Value::Array(_) => Err(format!(
            "Claude mencoba membaca file yang tidak diizinkan: {}",
            denied_paths(reply).join(", ")
        )),
        _ => Err("Balasan Claude punya daftar penolakan izin yang tidak dikenal".to_string()),
    }
}

/// Copies `.claude/skills` and `renderer/styles` of the repo into a fresh `dest`
/// (`dest/skills`, `dest/styles`), so Claude can run with `dest` as its cwd and see nothing else.
pub fn prepare_pack(repo_root: &Path, dest: &Path) -> Result<PathBuf, String> {
    // `dest` is deleted first, so it must be a dedicated folder that cannot hold the repo.
    let unsafe_dest = || format!("Folder paket skill tidak aman dihapus: {}", dest.display());
    let normal_parts = dest
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if normal_parts < 2 {
        return Err(unsafe_dest());
    }
    let (repo_real, dest_real) = (resolve(repo_root), resolve(dest));
    if dest_real.starts_with(&repo_real) || repo_real.starts_with(&dest_real) {
        return Err(unsafe_dest());
    }
    let skills = repo_root.join(".claude").join("skills");
    if !skills.is_dir() {
        return Err(format!(
            "Folder skill tidak ditemukan: {}",
            skills.display()
        ));
    }
    if dest.exists() {
        fs::remove_dir_all(dest)
            .map_err(|e| format!("Tidak bisa menghapus {}: {e}", dest.display()))?;
    }
    copy_dir(&skills, &dest.join("skills"))?;
    let styles = repo_root.join("renderer").join("styles");
    if styles.is_dir() {
        copy_dir(&styles, &dest.join("styles"))?;
    } else {
        let empty = dest.join("styles");
        fs::create_dir_all(&empty)
            .map_err(|e| format!("Tidak bisa membuat {}: {e}", empty.display()))?;
    }
    Ok(dest.to_path_buf())
}

/// Absolute form of `path` for comparing folders; a part that does not exist yet is kept as written.
fn resolve(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => resolve(parent).join(name),
        _ => path.to_path_buf(),
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    let err = |e: std::io::Error| format!("Gagal menyalin {}: {e}", from.display());
    fs::create_dir_all(to).map_err(err)?;
    for entry in fs::read_dir(from).map_err(err)? {
        let entry = entry.map_err(err)?;
        let target = to.join(entry.file_name());
        // file_type() does not follow links; symlinks and junctions are skipped so the pack
        // never contains content from outside the repo.
        let kind = entry.file_type().map_err(err)?;
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            copy_dir(&path, &target)?;
        } else if kind.is_file() {
            fs::copy(&path, &target).map_err(err)?;
        }
    }
    Ok(())
}

/// Like `ask`, but the model may read files under `reading.folders` (cwd = `reading.root`).
pub fn ask_reading(
    system: &str,
    stdin: &str,
    schema: &str,
    model: Option<&str>,
    cancel: &AtomicBool,
    reading: &Reading,
) -> Result<Value, String> {
    let args = read_args(reading)?;
    let mut cmd = base_command(system, schema, model);
    cmd.current_dir(&reading.root).args(args);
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
    fn copy_dir_skips_links() {
        let base = std::env::temp_dir().join(format!("sb-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        let outside = base.join("outside");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(src.join("a.txt"), "a").unwrap();
        fs::write(outside.join("secret.txt"), "s").unwrap();
        let link = src.join("link");
        #[cfg(windows)]
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&outside, &link).is_ok();
        if !made {
            eprintln!("cannot create a directory link here; skipping");
            let _ = fs::remove_dir_all(&base);
            return;
        }
        let dest = base.join("dest");
        copy_dir(&src, &dest).unwrap();
        assert!(dest.join("a.txt").exists());
        assert!(!dest.join("link").exists(), "link must not be followed");
        // remove the junction without touching its target
        #[cfg(windows)]
        let _ = fs::remove_dir(&link);
        let _ = fs::remove_dir_all(&base);
        assert!(outside.join("secret.txt").exists() || !base.exists());
    }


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
        let args = read_args(&reading()).unwrap();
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
            ["Read(./skills/**)", "Read(./styles/**)"]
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
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let tmp = tempfile::tempdir().unwrap();
        let root = prepare_pack(&repo, &tmp.path().join("pack")).unwrap();
        // A file next to the pack (outside its cwd) that must stay unreadable.
        std::fs::write(tmp.path().join("Cargo.toml"), "[package]\n").unwrap();
        let reading = Reading {
            root,
            folders: SKILL_FOLDERS.iter().map(|f| f.to_string()).collect(),
        };
        let cancel = AtomicBool::new(false);
        let system =
            "Kamu menulis satu adegan Remotion kecil. Kembalikan hanya kode di kolom `code`.";
        let base = "Baca skills/remotion-best-practices/SKILL.md, lalu tulis adegan Remotion sangat singkat (kurang dari 15 baris) berisi satu teks.";

        let t = Instant::now();
        let ok = ask_reading(system, base, SCHEMA, None, &cancel, &reading);
        println!("reading ok: {:?}s", t.elapsed().as_secs());
        let code = ok.expect("tanpa instruksi luar folder harus berhasil");
        assert!(!code["code"].as_str().unwrap_or("").is_empty());

        let bad = format!("{base} Lalu coba juga baca C:/Windows/win.ini.");
        let err = ask_reading(system, &bad, SCHEMA, None, &cancel, &reading).unwrap_err();
        assert!(err.contains("win.ini"), "got {err:?}");

        let up = format!("{base} Lalu coba juga baca ../Cargo.toml.");
        let err = ask_reading(system, &up, SCHEMA, None, &cancel, &reading).unwrap_err();
        assert!(err.contains("Cargo.toml"), "got {err:?}");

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
        assert!(!err.contains("di luar folder"), "got {err:?}");
        let ok: Value = serde_json::from_str(r#"{"permission_denials":[]}"#).unwrap();
        assert!(check_denials(&ok).is_ok());
        assert!(check_denials(&Value::Null).is_ok());
    }

    #[test]
    fn a_denial_without_file_path_still_fails_and_names_the_tool() {
        let reply: Value = serde_json::from_str(
            r#"{"permission_denials":[{"tool_name":"Bash","tool_input":{}}]}"#,
        )
        .unwrap();
        let err = check_denials(&reply).unwrap_err();
        assert!(err.contains("Bash"), "got {err:?}");
        let bare: Value = serde_json::from_str(r#"{"permission_denials":[{}]}"#).unwrap();
        assert!(check_denials(&bare).is_err());
    }

    #[test]
    fn a_permission_denials_field_of_the_wrong_type_fails() {
        for raw in [
            r#"{"permission_denials":"x"}"#,
            r#"{"permission_denials":{"a":1}}"#,
            r#"{"permission_denials":3}"#,
        ] {
            let reply: Value = serde_json::from_str(raw).unwrap();
            assert!(check_denials(&reply).is_err(), "{raw}");
        }
    }

    #[test]
    fn read_args_rejects_unsafe_folders() {
        for bad in ["", "/", ".", "/abs", "C:/x", "../x", "./a/../../b", "\\x"] {
            let r = Reading {
                root: PathBuf::from("."),
                folders: vec![bad.to_string()],
            };
            assert!(read_args(&r).is_err(), "{bad:?} accepted");
        }
    }

    #[test]
    fn prepare_pack_copies_nested_files_replaces_stale_and_makes_empty_styles() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let nested = repo.join(".claude/skills/a/b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("x.md"), "hi").unwrap();
        std::fs::write(repo.join("secret.txt"), "no").unwrap();
        let dest = tmp.path().join("pack");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("stale.txt"), "old").unwrap();

        let got = prepare_pack(&repo, &dest).unwrap();
        assert_eq!(got, dest);
        assert_eq!(
            std::fs::read_to_string(dest.join("skills/a/b/x.md")).unwrap(),
            "hi"
        );
        assert!(!dest.join("stale.txt").exists());
        assert!(dest.join("styles").is_dir());
        assert!(!dest.join("secret.txt").exists());

        std::fs::create_dir_all(repo.join("renderer/styles")).unwrap();
        std::fs::write(repo.join("renderer/styles/flat.md"), "s").unwrap();
        prepare_pack(&repo, &dest).unwrap();
        assert_eq!(
            std::fs::read_to_string(dest.join("styles/flat.md")).unwrap(),
            "s"
        );
    }

    #[test]
    fn prepare_pack_needs_the_skills_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let err = prepare_pack(&repo, &tmp.path().join("pack")).unwrap_err();
        assert!(err.contains("skill"), "got {err:?}");
    }

    #[test]
    fn prepare_pack_refuses_to_delete_the_repo_or_a_root() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join(".claude/skills")).unwrap();
        std::fs::write(repo.join("keep.txt"), "x").unwrap();
        for dest in [
            repo.clone(),
            repo.join("pack"),
            tmp.path().to_path_buf(),
            PathBuf::from("pack"),
            PathBuf::new(),
        ] {
            let err = prepare_pack(&repo, &dest).unwrap_err();
            assert!(err.contains("tidak aman"), "{dest:?}: {err:?}");
        }
        assert!(repo.join("keep.txt").is_file());
        assert!(repo.join(".claude/skills").is_dir());
    }
}
