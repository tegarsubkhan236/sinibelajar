//! Lemo mode: the pinned Lemo-Opuscar library in the app's data folder, and whether this
//! computer can run it. The library is fetched on the user's action and never bundled
//! (its guides are CC BY-NC). Status checks have no side effects.

use crate::jobs::JobCtx;
use crate::lemo_conform;
use crate::lemo_prompt::{self, PromptInput};
use crate::lemo_run::{self, Request, RunRecord};
use crate::model::Workspace;
use crate::narration::{self, NarrationFile};
use crate::process::{self, ToolStatus};
use crate::settings::Settings;
use crate::store::Store;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const LEMO_REPO: &str = "https://github.com/lemomo-ai/lemo-opuscar.git";
/// The commit this app was tested with; the library is never updated on its own.
pub const LEMO_COMMIT: &str = "439b98af08b04400f8fd8a8dd19cd773c0c96532";

/// Where the library lives: next to `settings.json`.
pub fn home(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("lemo-opuscar")
}

/// `v26.7.0` gives 26.
pub fn node_major(version_output: &str) -> Option<u32> {
    version_output
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// `ffmpeg version 9.0.2-full_build...` and `ffmpeg version n7.1` give 9 and 7;
/// development builds (`N-12345-g...`) give `None`.
pub fn ffmpeg_major(output: &str) -> Option<u32> {
    let line = output.lines().next()?;
    let rest = line.split("version ").nth(1)?;
    let rest = rest.trim_start_matches(['n', 'N']);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// `Python 3.12.4` is true, `Python 3.10.1` and anything else is false.
pub fn python_at_least_311(output: &str) -> bool {
    let Some(version) = output.trim().strip_prefix("Python ") else {
        return false;
    };
    let mut parts = version.split('.').map(|p| p.trim().parse::<u32>());
    match (parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => major > 3 || (major == 3 && minor >= 11),
        _ => false,
    }
}

/// A POSIX `sh` (Lemo's scripts are shell scripts): on PATH, else Git for Windows' own.
pub fn find_sh() -> Option<PathBuf> {
    if process::output_of("sh", "--version").is_some() {
        return Some(PathBuf::from("sh"));
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(found) = process::output_of("where", "git") {
        for line in found.lines() {
            // ...\Git\cmd\git.exe or ...\Git\bin\git.exe: the root is two levels up.
            if let Some(root) = Path::new(line.trim()).parent().and_then(Path::parent) {
                roots.push(root.to_path_buf());
            }
        }
    }
    roots.push(PathBuf::from(r"C:\Program Files\Git"));
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Git"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        roots.push(Path::new(&local).join("Programs").join("Git"));
    }
    roots.iter().find_map(|root| {
        ["usr/bin/sh.exe", "bin/sh.exe"]
            .iter()
            .map(|rel| root.join(rel))
            .find(|p| p.is_file())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryState {
    Missing,
    Ready,
    Outdated,
}

#[derive(Debug, Clone, Serialize)]
pub struct LemoStatus {
    pub tools: Vec<ToolStatus>,
    pub library: LibraryState,
    /// Node packages, the headless browser and the Python venv are installed.
    pub deps: bool,
    pub ready: bool,
    pub home: String,
}

fn git_head(home: &Path) -> Option<String> {
    let out =
        process::output_of_args("git", &["-C", &home.to_string_lossy(), "rev-parse", "HEAD"])?;
    let head = out.trim();
    (head.len() == 40 && head.chars().all(|c| c.is_ascii_hexdigit())).then(|| head.to_string())
}

/// Is `home` a Lemo checkout at `expected`?
pub fn library_state_with(home: &Path, expected: &str) -> LibraryState {
    let is_library = home.join("AGENTS.md").is_file() && home.join("core").join("render").is_dir();
    if !is_library {
        return LibraryState::Missing;
    }
    match git_head(home) {
        Some(head) if head == expected => LibraryState::Ready,
        _ => LibraryState::Outdated,
    }
}

/// Markers written by Lemo's own `setup.sh deps`.
pub fn deps_installed(home: &Path) -> bool {
    home.join("node_modules").join(".lemo-ok").is_file()
        && home.join(".venv").join(".lemo-core").is_file()
}

#[cfg(windows)]
const UV_EXE: &str = "uv.exe";
#[cfg(not(windows))]
const UV_EXE: &str = "uv";

/// Where uv usually lands after an install. A program started before the install (an IDE, a
/// terminal) keeps the old PATH, so the app looks in these places itself.
fn uv_search_dirs(local_appdata: Option<&Path>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(local) = local_appdata {
        let packages = local.join("Microsoft").join("WinGet").join("Packages");
        if let Ok(entries) = std::fs::read_dir(&packages) {
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_lowercase().starts_with("astral-sh.uv"))
                })
                .collect();
            found.sort();
            dirs.extend(found);
        }
    }
    if let Some(home) = home {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".cargo").join("bin"));
    }
    dirs
}

/// The first of `dirs` that holds the uv executable.
pub fn find_uv_dir_in(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().find(|d| d.join(UV_EXE).is_file()).cloned()
}

/// `Some(dir)` only when `uv` does not answer on this process's PATH but a working copy sits
/// in a known place. Child processes that need uv get `dir` through [`path_with`].
pub fn uv_fallback_dir() -> Option<PathBuf> {
    if process::output_of("uv", "--version").is_some() {
        return None;
    }
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let dir = find_uv_dir_in(&uv_search_dirs(local.as_deref(), home.as_deref()))?;
    process::output_of(&dir.join(UV_EXE).to_string_lossy(), "--version").map(|_| dir)
}

/// `path` (a PATH value) with `dir` in front.
pub fn path_with(dir: &Path, path: Option<std::ffi::OsString>) -> std::ffi::OsString {
    let existing = path.unwrap_or_default();
    let mut parts = vec![dir.to_path_buf()];
    if !existing.is_empty() {
        parts.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(parts).unwrap_or(existing)
}

fn tool(name: &str, ok: bool, hint: &str) -> ToolStatus {
    ToolStatus {
        name: name.to_string(),
        ok,
        hint: if ok { String::new() } else { hint.to_string() },
    }
}

fn tools() -> Vec<ToolStatus> {
    let has = |program: &str, arg: &str| process::output_of(program, arg).is_some();
    let node_ok = process::output_of("node", "--version")
        .and_then(|o| node_major(&o))
        .is_some_and(|v| v >= 20);
    let ffmpeg_ok = process::output_of("ffmpeg", "-version")
        .and_then(|o| ffmpeg_major(&o))
        .is_some_and(|v| v >= 7);
    let python_ok = has("uv", "--version")
        || uv_fallback_dir().is_some()
        || ["python", "python3"]
            .iter()
            .any(|p| process::output_of(p, "--version").is_some_and(|o| python_at_least_311(&o)));
    vec![
        tool(
            "claude",
            has("claude", "--version"),
            "Pasang Claude Code dan login (jalankan `claude` sekali di terminal).",
        ),
        tool(
            "node",
            node_ok,
            "Lemo butuh Node.js 20 atau lebih baru (nodejs.org).",
        ),
        tool(
            "ffmpeg",
            ffmpeg_ok,
            "Lemo butuh FFmpeg 7 atau lebih baru (winget install Gyan.FFmpeg).",
        ),
        tool(
            "ffprobe",
            has("ffprobe", "-version"),
            "ffprobe ikut terpasang bersama FFmpeg; pastikan ada di PATH.",
        ),
        tool(
            "git",
            has("git", "--version"),
            "Pasang Git for Windows (git-scm.com).",
        ),
        tool(
            "sh",
            find_sh().is_some(),
            "Skrip Lemo butuh `sh`; pasang Git for Windows (git-scm.com), sh ikut terpasang.",
        ),
        tool(
            "python",
            python_ok,
            "Pasang Python 3.11 atau lebih baru, atau uv (winget install astral-sh.uv).",
        ),
    ]
}

pub fn status(home: &Path) -> LemoStatus {
    let tools = tools();
    let library = library_state_with(home, LEMO_COMMIT);
    let deps = deps_installed(home);
    let ready = tools.iter().all(|t| t.ok) && library == LibraryState::Ready && deps;
    LemoStatus {
        tools,
        library,
        deps,
        ready,
        home: home.to_string_lossy().to_string(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LemoStyle {
    pub slug: String,
    pub name: String,
    pub category: String,
}

/// The styles of the installed library, minus those that need an image generator
/// (Lemo marks them with `"needs": ["image-generation"]`). Sorted by category, then name.
pub fn list_styles(home: &Path) -> Result<Vec<LemoStyle>, String> {
    let entries = std::fs::read_dir(home.join("styles"))
        .map_err(|_| "Lemo belum terpasang. Pasang dulu di Pengaturan.".to_string())?;
    let mut styles: Vec<LemoStyle> = entries
        .filter_map(|entry| {
            let dir = entry.ok()?.path();
            let json: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(dir.join("style.json")).ok()?)
                    .ok()?;
            let needs_images = json["needs"]
                .as_array()
                .is_some_and(|n| n.iter().any(|v| v == "image-generation"));
            if needs_images {
                return None;
            }
            let folder = dir.file_name()?.to_string_lossy().to_string();
            Some(LemoStyle {
                slug: json["slug"].as_str().unwrap_or(&folder).to_string(),
                name: json["en"].as_str()?.to_string(),
                category: json["category_en"].as_str().unwrap_or_default().to_string(),
            })
        })
        .collect();
    styles.sort_by(|a, b| (&a.category, &a.name).cmp(&(&b.category, &b.name)));
    Ok(styles)
}

/// The install writes into `home`, so `home` must be new, empty, or already our checkout.
pub fn check_install_home(home: &Path) -> Result<(), String> {
    let parts = home
        .components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count();
    if parts < 2 {
        return Err(format!("Folder Lemo tidak valid: {}", home.display()));
    }
    if !home.exists() {
        return Ok(());
    }
    let empty = std::fs::read_dir(home)
        .map(|mut d| d.next().is_none())
        .unwrap_or(false);
    let ours = home.join(".git").exists()
        && process::output_of_args(
            "git",
            &["-C", &home.to_string_lossy(), "remote", "get-url", "origin"],
        )
        .is_some_and(|url| url.trim() == LEMO_REPO);
    if empty || ours {
        Ok(())
    } else {
        Err(format!(
            "Folder {} sudah berisi file lain dan bukan folder Lemo. Pindahkan atau hapus dulu.",
            home.display()
        ))
    }
}

/// `git fetch` of exactly the pinned commit, no history.
pub fn fetch_args(commit: &str) -> Vec<String> {
    ["fetch", "--depth", "1", "origin", commit]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Downloads the pinned library into `home` and runs Lemo's own dependency setup there.
/// Everything stays inside `home` (browser, Python and its cache included).
pub fn install(home: &Path, ctx: &JobCtx) -> Result<(), String> {
    check_install_home(home)?;
    let sh = find_sh().ok_or_else(|| {
        "`sh` tidak ditemukan. Pasang Git for Windows (git-scm.com) lalu coba lagi.".to_string()
    })?;
    std::fs::create_dir_all(home).map_err(|e| format!("Gagal membuat folder Lemo: {e}"))?;
    let timeout = Duration::from_secs(30 * 60);

    let git = |args: &[String], value: f32, what: &str| -> Result<(), String> {
        (ctx.progress)(value, what);
        let mut cmd = process::command("git");
        cmd.arg("-C").arg(home).args(args);
        process::run(cmd, None, &ctx.cancel, timeout, &mut |_| {})
            .map(|_| ())
            .map_err(|e| format!("{what} gagal: {e}"))
    };
    let strings = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    if !home.join(".git").exists() {
        git(&strings(&["init", "-q"]), 0.05, "Menyiapkan folder Lemo")?;
    }
    let has_origin = process::output_of_args(
        "git",
        &["-C", &home.to_string_lossy(), "remote", "get-url", "origin"],
    )
    .is_some_and(|url| !url.is_empty() && !url.contains("fatal") && !url.contains("error"));
    git(
        &strings(&[
            "remote",
            if has_origin { "set-url" } else { "add" },
            "origin",
            LEMO_REPO,
        ]),
        0.08,
        "Menyiapkan folder Lemo",
    )?;
    git(&fetch_args(LEMO_COMMIT), 0.1, "Mengunduh Lemo")?;
    git(
        &strings(&["checkout", "--force", "FETCH_HEAD"]),
        0.2,
        "Membuka Lemo",
    )?;

    let slash = |p: PathBuf| p.to_string_lossy().replace('\\', "/");
    let mut cmd = process::command(&sh);
    cmd.current_dir(home)
        .args(["plugin/skills/lemo-opuscar/scripts/setup.sh", "deps"])
        .env("LEMO_OPUSCAR_HOME", slash(home.to_path_buf()))
        .env("PLAYWRIGHT_BROWSERS_PATH", slash(home.join(".browsers")))
        .env("UV_CACHE_DIR", slash(home.join(".uvcache")))
        .env("UV_PYTHON_INSTALL_DIR", slash(home.join(".uvpython")));
    if let Some(dir) = uv_fallback_dir() {
        cmd.env("PATH", path_with(&dir, std::env::var_os("PATH")));
    }
    let mut lines = 0u32;
    process::run(cmd, None, &ctx.cancel, timeout, &mut |line| {
        lines += 1;
        let value = (0.3 + lines as f32 * 0.01).min(0.95);
        let text: String = line.trim().chars().take(160).collect();
        if !text.is_empty() {
            (ctx.progress)(value, &text);
        }
    })
    .map_err(|e| format!("Memasang paket Lemo gagal: {e}"))?;

    if library_state_with(home, LEMO_COMMIT) != LibraryState::Ready || !deps_installed(home) {
        return Err("Pemasangan selesai, tetapi Lemo belum siap dipakai.".to_string());
    }
    (ctx.progress)(1.0, "Lemo siap");
    Ok(())
}

/// Can a Lemo film be started for this workspace? Errors are Indonesian and are checked
/// before any Claude cost; the first problem wins.
pub fn check_ready(
    settings: &Settings,
    workspace: &Workspace,
    status: &LemoStatus,
) -> Result<(), String> {
    if !settings.lemo_consent {
        return Err("Setujui izin Lemo di Pengaturan dulu.".to_string());
    }
    if workspace.lemo_style.trim().is_empty() {
        return Err("Pilih gaya Lemo di pengaturan workspace.".to_string());
    }
    if let Some(t) = status.tools.iter().find(|t| !t.ok) {
        return Err(format!("{} belum siap: {}", t.name, t.hint));
    }
    if status.library != LibraryState::Ready || !status.deps {
        return Err("Lemo belum terpasang. Pasang dulu di Pengaturan.".to_string());
    }
    Ok(())
}

/// Folder name of a project's film under `films/`: the two ids, plain lowercase slugs only.
pub fn film_name(ws: &str, id: &str) -> Result<String, String> {
    let name = format!("{ws}-{id}");
    let plain = !ws.is_empty()
        && !id.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if plain {
        Ok(name)
    } else {
        Err(format!("Nama folder film tidak valid: {name}"))
    }
}

const RUN_TIMEOUT: Duration = Duration::from_secs(120 * 60);
const PART_FILE: &str = "video.part.mp4";

/// The video step for a Lemo workspace: hand the narration to Claude through `run` (no voice:
/// the text is shown on screen, each scene as long as [`reading_seconds`]), conform the film to
/// the exact frame count and swap it in as `video.mp4`, then write `final.mp4` (the film with
/// its effects; Lemo projects have no audio or combine step). Both change only when everything
/// succeeded; `lemo.json` records every run.
#[allow(clippy::too_many_arguments)]
pub fn run_video(
    store: &Store,
    ws: &str,
    id: &str,
    ctx: &JobCtx,
    settings: &Settings,
    model: Option<&str>,
    home: &Path,
    run: impl Fn(&Request, &JobCtx) -> Result<RunRecord, (String, RunRecord)>,
) -> Result<(), String> {
    let workspace = store.load_workspace(ws)?;
    let project = store.load_project(ws, id)?;
    let dir = store.project_dir(ws, id)?;
    let file: NarrationFile = Store::read_json(&dir.join(narration::FILE))?;
    if file.scenes.is_empty() {
        return Err("Narasi belum dibuat. Buat narasi dulu.".to_string());
    }
    let name = film_name(ws, id)?;
    let film_dir = home.join("films").join(&name);
    std::fs::create_dir_all(&film_dir).map_err(|e| format!("Gagal membuat folder film: {e}"))?;

    // No voice: each scene lasts as long as its text takes to read on screen.
    let shown: Vec<(f64, String)> = file
        .scenes
        .iter()
        .map(|s| (reading_seconds(&s.narration), s.narration.clone()))
        .collect();
    let size = workspace.aspect.size();
    let topic = if project.prompt.trim().is_empty() {
        project.name.as_str()
    } else {
        project.prompt.as_str()
    };
    let actors: Vec<(String, String)> = if file.scenes.iter().any(|s| !s.lines.is_empty()) {
        crate::cast::castings(store, ws, id)?
            .into_iter()
            .map(|c| (c.speaker, c.actor.appearance))
            .collect()
    } else {
        Vec::new()
    };
    let prompt = lemo_prompt::build(&PromptInput {
        style: &workspace.lemo_style,
        topic,
        language: &workspace.language,
        direction_notes: &workspace.visual_rules,
        scenes: &shown,
        size,
        film_name: &name,
        actors: &actors,
    });

    let request = Request {
        home,
        film_name: &name,
        prompt: &prompt,
        model,
        budget_usd: settings.lemo_budget_usd,
        timeout: RUN_TIMEOUT,
        style: &workspace.lemo_style,
    };
    // Effects of an earlier film must not pass for this run's.
    let _ = std::fs::remove_file(film_dir.join("sfx.wav"));
    let mut record = match run(&request, ctx) {
        Ok(record) => record,
        Err((message, record)) => {
            let _ = lemo_run::write_record(&dir, &record);
            return Err(message);
        }
    };

    let part = dir.join(PART_FILE);
    let durations: Vec<f64> = shown.iter().map(|(secs, _)| *secs).collect();
    let conformed = lemo_conform::conform(
        &film_dir.join("final.mp4"),
        &part,
        size,
        lemo_conform::expected_frames(&durations),
        ctx,
    );
    if let Err(message) = conformed {
        let _ = std::fs::remove_file(&part);
        record.ok = false;
        record.error = Some(message.clone());
        let _ = lemo_run::write_record(&dir, &record);
        return Err(message);
    }
    // The film's sound effects, kept apart from the voice (combine mixes them in). They are an
    // extra: when they cannot be used the video is still made, without them.
    let sfx_part = dir.join("sfx.part.wav");
    let film_sfx = film_dir.join("sfx.wav");
    let has_sfx = film_sfx.is_file()
        && lemo_conform::conform_sfx(
            &film_sfx,
            &sfx_part,
            lemo_conform::expected_frames(&durations),
            ctx,
        )
        .is_ok();
    lemo_run::write_record(&dir, &record)?;

    let video = dir.join("video.mp4");
    let _ = std::fs::remove_file(&video);
    std::fs::rename(&part, &video).map_err(|e| format!("Gagal memindahkan video: {e}"))?;
    let sfx = dir.join(crate::combine::SFX_FILE);
    let _ = std::fs::remove_file(&sfx);
    if has_sfx {
        let _ = std::fs::rename(&sfx_part, &sfx);
    }
    // There is no combine step: the film, with its effects if any, is the final video.
    crate::combine::voiceless_final(&dir, ctx)?;
    let mut project = store.load_project(ws, id)?;
    project.fallback_scenes.clear();
    project.scene_assets.clear();
    project.lottie_note = None;
    store.save_project(ws, &project)?;
    (ctx.progress)(1.0, "Video selesai");
    Ok(())
}

/// Words a viewer reads per second, and the pause added to each scene, for the length of a
/// voiceless scene. 2.5 words a second is a calm reading pace for Indonesian text on screen
/// (a narrator speaks about the same), and the pause lets the eye settle on the new scene.
pub const READING_WORDS_PER_SEC: f64 = 2.5;
pub const READING_PAUSE_SECS: f64 = 1.0;
pub const MIN_SCENE_SECS: f64 = 3.0;

/// How long a scene of a voiceless film lasts: its text read at a calm pace, at least 3 s.
pub fn reading_seconds(text: &str) -> f64 {
    let words = text.split_whitespace().count() as f64;
    (words / READING_WORDS_PER_SEC + READING_PAUSE_SECS).max(MIN_SCENE_SECS)
}

#[cfg(test)]
#[allow(clippy::result_large_err)] // fake runs return the same large error as the real one
mod tests {
    use super::*;

    #[test]
    fn uv_search_dirs_lists_winget_packages_and_user_bins() {
        let local = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let packages = local
            .path()
            .join("Microsoft")
            .join("WinGet")
            .join("Packages");
        let uv_pkg = packages.join("astral-sh.uv_Microsoft.Winget.Source_8wekyb3d8bbwe");
        std::fs::create_dir_all(&uv_pkg).unwrap();
        std::fs::create_dir_all(packages.join("Gyan.FFmpeg_x")).unwrap();
        let dirs = uv_search_dirs(Some(local.path()), Some(home.path()));
        assert!(dirs.contains(&uv_pkg));
        assert!(!dirs.iter().any(|d| d.ends_with("Gyan.FFmpeg_x")));
        assert!(dirs.contains(&home.path().join(".local").join("bin")));
        assert!(dirs.contains(&home.path().join(".cargo").join("bin")));
        assert!(uv_search_dirs(None, None).is_empty());
    }

    #[test]
    fn find_uv_dir_in_takes_the_first_dir_that_holds_uv() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let c = tempfile::tempdir().unwrap();
        std::fs::write(b.path().join(UV_EXE), "").unwrap();
        std::fs::write(c.path().join(UV_EXE), "").unwrap();
        let dirs = vec![
            a.path().to_path_buf(),
            b.path().to_path_buf(),
            c.path().to_path_buf(),
        ];
        assert_eq!(find_uv_dir_in(&dirs), Some(b.path().to_path_buf()));
        assert_eq!(find_uv_dir_in(&dirs[..1]), None);
        assert_eq!(find_uv_dir_in(&[]), None);
    }

    #[test]
    fn path_with_puts_the_dir_in_front_and_keeps_the_rest() {
        let dir = PathBuf::from("uvdir");
        let old = std::env::join_paths(["one", "two"]).unwrap();
        let joined = path_with(&dir, Some(old));
        let parts: Vec<PathBuf> = std::env::split_paths(&joined).collect();
        assert_eq!(
            parts,
            vec![
                PathBuf::from("uvdir"),
                PathBuf::from("one"),
                PathBuf::from("two")
            ]
        );
        let only = path_with(&dir, None);
        assert_eq!(
            std::env::split_paths(&only).collect::<Vec<_>>(),
            vec![PathBuf::from("uvdir")]
        );
    }

    #[test]
    fn node_major_reads_versions() {
        assert_eq!(node_major("v26.7.0\n"), Some(26));
        assert_eq!(node_major("v20.0.0"), Some(20));
        assert_eq!(node_major("18.1"), Some(18));
        assert_eq!(node_major("bukan versi"), None);
        assert_eq!(node_major(""), None);
    }

    #[test]
    fn ffmpeg_major_reads_versions() {
        assert_eq!(
            ffmpeg_major("ffmpeg version 9.0.2-full_build-www.gyan.dev Copyright"),
            Some(9)
        );
        assert_eq!(ffmpeg_major("ffmpeg version n7.1 Copyright"), Some(7));
        assert_eq!(ffmpeg_major("ffmpeg version 6.1.1-3ubuntu5"), Some(6));
        assert_eq!(
            ffmpeg_major("ffmpeg version N-12345-gabcdef Copyright"),
            None
        );
        assert_eq!(ffmpeg_major("tidak ada"), None);
        assert_eq!(ffmpeg_major(""), None);
    }

    #[test]
    fn python_at_least_311_reads_versions() {
        assert!(python_at_least_311("Python 3.12.4"));
        assert!(python_at_least_311("Python 3.11.0\n"));
        assert!(python_at_least_311("Python 4.0.1"));
        assert!(!python_at_least_311("Python 3.10.1"));
        assert!(!python_at_least_311("Python 2.7.18"));
        assert!(!python_at_least_311(
            "Python was not found; run without arguments to install from the Microsoft Store"
        ));
        assert!(!python_at_least_311(""));
    }

    #[test]
    fn home_sits_next_to_settings() {
        let settings = Path::new("data").join("settings.json");
        assert_eq!(home(&settings), Path::new("data").join("lemo-opuscar"));
    }

    #[test]
    fn status_reports_missing_library_for_empty_home() {
        let dir = tempfile::tempdir().unwrap();
        let status = status(&dir.path().join("lemo-opuscar"));
        assert_eq!(status.library, LibraryState::Missing);
        assert!(!status.deps);
        assert!(!status.ready);
        assert!(status.tools.iter().any(|t| t.name == "sh"));
        assert!(status.tools.iter().all(|t| t.ok || !t.hint.is_empty()));
    }

    #[test]
    fn deps_false_without_markers() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!deps_installed(dir.path()));
        std::fs::create_dir_all(dir.path().join("node_modules")).unwrap();
        std::fs::write(dir.path().join("node_modules").join(".lemo-ok"), "1").unwrap();
        assert!(!deps_installed(dir.path()), "the Python marker is missing");
        std::fs::create_dir_all(dir.path().join(".venv")).unwrap();
        std::fs::write(dir.path().join(".venv").join(".lemo-core"), "1").unwrap();
        assert!(deps_installed(dir.path()));
    }

    fn fake_library(dir: &Path) {
        std::fs::write(dir.join("AGENTS.md"), "x").unwrap();
        std::fs::create_dir_all(dir.join("core").join("render")).unwrap();
    }

    fn git(dir: &Path, args: &[&str]) -> bool {
        process::command("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.email=t@example.com", "-c", "user.name=t"])
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[test]
    fn library_state_needs_marker_files_and_the_pinned_commit() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            library_state_with(dir.path(), LEMO_COMMIT),
            LibraryState::Missing
        );

        fake_library(dir.path());
        if !git(dir.path(), &["init", "-q"])
            || !git(dir.path(), &["add", "-A"])
            || !git(dir.path(), &["commit", "-q", "-m", "x"])
        {
            eprintln!("git not usable here; skipping");
            return;
        }
        // A library at some other commit is outdated, not missing.
        assert_eq!(
            library_state_with(dir.path(), LEMO_COMMIT),
            LibraryState::Outdated
        );
        let head = git_head(dir.path()).expect("a commit exists");
        assert_eq!(library_state_with(dir.path(), &head), LibraryState::Ready);
    }

    fn write_style(root: &Path, slug: &str, json: &str) {
        let dir = root.join("styles").join(slug);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("style.json"), json).unwrap();
    }

    #[test]
    fn list_styles_filters_image_styles_and_sorts() {
        let dir = tempfile::tempdir().unwrap();
        write_style(
            dir.path(),
            "whiteboard",
            r#"{"slug":"whiteboard","en":"Whiteboard Explainer","cn":"白板讲解","category_en":"Sketch & Board"}"#,
        );
        write_style(
            dir.path(),
            "chalkboard",
            r#"{"slug":"chalkboard","en":"Chalkboard","cn":"黑板粉笔","category_en":"Sketch & Board"}"#,
        );
        write_style(
            dir.path(),
            "caption-news",
            r#"{"slug":"caption-news","en":"Caption News","cn":"字幕新闻","category_en":"Edit & Documentary"}"#,
        );
        write_style(
            dir.path(),
            "manga-panels",
            r#"{"slug":"manga-panels","en":"Manga Panels","cn":"漫画","category_en":"Cartoons","needs":["image-generation"]}"#,
        );
        write_style(dir.path(), "rusak", "{ bukan json");
        std::fs::create_dir_all(dir.path().join("styles").join("tanpa-json")).unwrap();

        let styles = list_styles(dir.path()).unwrap();
        let slugs: Vec<&str> = styles.iter().map(|s| s.slug.as_str()).collect();
        // Category first, then name; the image style and the broken ones are gone.
        assert_eq!(slugs, ["caption-news", "chalkboard", "whiteboard"]);
        assert_eq!(styles[0].category, "Edit & Documentary");
    }

    #[test]
    fn list_styles_errors_when_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let err = list_styles(dir.path()).unwrap_err();
        assert!(err.contains("Lemo belum terpasang"), "{err}");
    }

    #[test]
    fn install_refuses_unsafe_home() {
        assert!(check_install_home(Path::new("")).is_err());
        assert!(check_install_home(Path::new("lemo")).is_err());
        let dir = tempfile::tempdir().unwrap();
        // A folder that has other things in it and is not a Lemo checkout is not ours to fill.
        let busy = dir.path().join("lemo-opuscar");
        std::fs::create_dir_all(&busy).unwrap();
        std::fs::write(busy.join("dokumen-saya.txt"), "penting").unwrap();
        let err = check_install_home(&busy).unwrap_err();
        assert!(err.contains("bukan folder Lemo"), "{err}");
        // A missing folder and an empty one are fine.
        assert!(check_install_home(&dir.path().join("baru")).is_ok());
        let empty = dir.path().join("kosong");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(check_install_home(&empty).is_ok());
    }

    #[test]
    fn fetch_args_take_only_the_pinned_commit() {
        let args = fetch_args("abc123");
        assert_eq!(args, ["fetch", "--depth", "1", "origin", "abc123"]);
    }

    // ---- check_ready and run_video ----

    use crate::model::{Aspect, Scene};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn lemo_workspace() -> Workspace {
        Workspace {
            id: String::new(),
            name: "W".to_string(),
            narration_rules: "aturan narasi rahasia".to_string(),
            visual_rules: "warna hangat".to_string(),
            caption_rules: String::new(),
            language: "Indonesia".to_string(),
            aspect: Aspect::Landscape,
            voice_id: String::new(),
            animation_style: "custom".to_string(),
            video_engine: "lemo".to_string(),
            lemo_style: "whiteboard".to_string(),
            dialogue: false,
        }
    }

    fn ok_tool(name: &str) -> ToolStatus {
        tool(name, true, "")
    }

    fn status_with(tools: Vec<ToolStatus>, library: LibraryState, deps: bool) -> LemoStatus {
        let ready = tools.iter().all(|t| t.ok) && library == LibraryState::Ready && deps;
        LemoStatus {
            tools,
            library,
            deps,
            ready,
            home: "x".to_string(),
        }
    }

    #[test]
    fn check_ready_reports_first_problem_in_order() {
        let mut settings = Settings::default();
        let mut ws = lemo_workspace();
        let good = || status_with(vec![ok_tool("node")], LibraryState::Ready, true);

        let err = check_ready(&settings, &ws, &good()).unwrap_err();
        assert!(err.contains("Setujui izin Lemo"), "{err}");

        settings.lemo_consent = true;
        ws.lemo_style = String::new();
        let err = check_ready(&settings, &ws, &good()).unwrap_err();
        assert!(err.contains("Pilih gaya Lemo"), "{err}");

        ws.lemo_style = "whiteboard".to_string();
        let bad_tool = status_with(
            vec![
                ok_tool("node"),
                tool("sh", false, "Pasang Git for Windows."),
            ],
            LibraryState::Missing,
            false,
        );
        let err = check_ready(&settings, &ws, &bad_tool).unwrap_err();
        assert!(err.contains("sh belum siap"), "{err}");
        assert!(err.contains("Pasang Git for Windows."), "{err}");

        let no_library = status_with(vec![ok_tool("node")], LibraryState::Missing, false);
        let err = check_ready(&settings, &ws, &no_library).unwrap_err();
        assert!(err.contains("Lemo belum terpasang"), "{err}");

        let no_deps = status_with(vec![ok_tool("node")], LibraryState::Ready, false);
        assert!(check_ready(&settings, &ws, &no_deps).is_err());

        assert!(check_ready(&settings, &ws, &good()).is_ok());
    }

    #[test]
    fn film_names_are_plain_slugs() {
        assert_eq!(
            film_name("kimia-sma-1", "bola-2").unwrap(),
            "kimia-sma-1-bola-2"
        );
        assert!(film_name("a/b", "c").is_err());
        assert!(film_name("a", "..").is_err());
        assert!(film_name("A", "c").is_err());
        assert!(film_name("", "c").is_err());
    }

    fn record(ok: bool, cost: f64) -> RunRecord {
        RunRecord {
            style: "whiteboard".to_string(),
            commit: LEMO_COMMIT.to_string(),
            started_at: 1,
            seconds: 5,
            cost_usd: cost,
            turns: 3,
            ok,
            error: (!ok).then(|| "gagal".to_string()),
            cost_known: true,
        }
    }

    /// `scenes` scenes of three words each: 3 s on screen (the minimum) apiece.
    fn video_setup(scenes: usize) -> (tempfile::TempDir, Store, String, String, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store.save_workspace(lemo_workspace()).unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        let pdir = store.project_dir(&ws.id, &p.id).unwrap();
        let scenes: Vec<Scene> = (0..scenes)
            .map(|i| Scene {
                title: format!("T{i}"),
                narration: format!("Kalimat nomor {i}."),
                visual: String::new(),
                lines: Vec::new(),
            })
            .collect();
        Store::write_json(
            &pdir.join(crate::narration::FILE),
            &NarrationFile { scenes },
        )
        .unwrap();
        let home = dir.path().join("lemo-opuscar");
        std::fs::create_dir_all(&home).unwrap();
        (dir, store, ws.id, p.id, home)
    }

    fn ctx() -> JobCtx {
        JobCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        }
    }

    fn settings_ok() -> Settings {
        Settings {
            lemo_consent: true,
            ..Settings::default()
        }
    }

    fn make_film(path: &Path, secs: u32) -> bool {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc=size=640x360:rate=30:duration={secs}"))
            .args(["-pix_fmt", "yuv420p"])
            .arg(path)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn frames_of(file: &Path) -> String {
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
        )
        .unwrap_or_default()
        .trim()
        .to_string()
    }

    fn ffmpeg_ok() -> bool {
        process::output_of("ffmpeg", "-version").is_some()
    }

    #[test]
    fn run_video_publishes_only_after_conform() {
        if !ffmpeg_ok() {
            eprintln!("ffmpeg not available; skipping");
            return;
        }
        let (_d, store, ws, id, home) = video_setup(2);
        let pdir = store.project_dir(&ws, &id).unwrap();
        let mut project = store.load_project(&ws, &id).unwrap();
        project.fallback_scenes = vec![1];
        store.save_project(&ws, &project).unwrap();

        let seen_prompt = std::cell::RefCell::new(String::new());
        let film_name = film_name(&ws, &id).unwrap();
        run_video(
            &store,
            &ws,
            &id,
            &ctx(),
            &settings_ok(),
            None,
            &home,
            |req: &Request, _| {
                *seen_prompt.borrow_mut() = req.prompt.to_string();
                assert_eq!(req.budget_usd, 10.0);
                assert_eq!(req.style, "whiteboard");
                assert!(make_film(
                    &req.home.join("films").join(req.film_name).join("final.mp4"),
                    6
                ));
                Ok(record(true, 1.5))
            },
        )
        .unwrap();

        let prompt = seen_prompt.borrow();
        assert!(prompt.contains("Kalimat nomor 0."), "{prompt}");
        assert!(prompt.contains("warna hangat"), "direction notes: {prompt}");
        assert!(
            !prompt.contains("aturan narasi rahasia"),
            "narration rules stay out: {prompt}"
        );
        assert!(prompt.contains("(3.00 s)"), "{prompt}");
        assert_eq!(frames_of(&pdir.join("video.mp4")), "180");
        assert_eq!(frames_of(&pdir.join(crate::combine::FINAL_FILE)), "180");
        assert!(!pdir.join("video.part.mp4").exists());
        let rec = crate::lemo_run::read_record(&pdir).unwrap();
        assert!(rec.ok);
        assert!((rec.cost_usd - 1.5).abs() < 1e-9);
        assert!(
            store
                .load_project(&ws, &id)
                .unwrap()
                .fallback_scenes
                .is_empty()
        );
        assert!(
            !home.join("films").join(&film_name).join("input").exists(),
            "no audio is handed to the film"
        );
    }

    fn make_sfx(path: &Path, secs: u32) {
        let ok = process::command("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("sine=f=880:d={secs}"))
            .arg(path)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok);
    }

    #[test]
    fn run_video_keeps_the_films_sound_effects_as_their_own_track() {
        if !ffmpeg_ok() {
            eprintln!("ffmpeg not available; skipping");
            return;
        }
        let (_d, store, ws, id, home) = video_setup(2);
        let pdir = store.project_dir(&ws, &id).unwrap();
        // Effects of an earlier film must not be taken for this run's.
        let name = film_name(&ws, &id).unwrap();
        let film = home.join("films").join(&name);
        std::fs::create_dir_all(&film).unwrap();
        make_sfx(&film.join("sfx.wav"), 5);

        let with_sfx = std::cell::Cell::new(true);
        let go = |store: &Store| {
            run_video(
                store,
                &ws,
                &id,
                &ctx(),
                &settings_ok(),
                None,
                &home,
                |req: &Request, _| {
                    let dir = req.home.join("films").join(req.film_name);
                    assert!(
                        !dir.join("sfx.wav").exists(),
                        "stale effects must be cleared before the run"
                    );
                    assert!(make_film(&dir.join("final.mp4"), 6));
                    if with_sfx.get() {
                        // Longer than the film: it must be cut to the film's length.
                        make_sfx(&dir.join("sfx.wav"), 8);
                    }
                    Ok(record(true, 0.5))
                },
            )
        };
        go(&store).unwrap();
        let sfx = pdir.join("sfx.wav");
        assert!(sfx.is_file());
        let secs = crate::combine::probe_duration(&sfx).unwrap();
        assert!((secs - 6.0).abs() < 0.1, "sfx length {secs}");
        assert!(!pdir.join("sfx.part.wav").exists());
        let final_video = pdir.join(crate::combine::FINAL_FILE);
        assert_eq!(crate::combine::stream_kinds(&final_video), vec!["audio", "video"]);

        with_sfx.set(false);
        go(&store).unwrap();
        assert!(!sfx.exists(), "a film without effects leaves none behind");
        assert_eq!(crate::combine::stream_kinds(&final_video), vec!["video"]);
    }

    #[test]
    fn failed_run_keeps_previous_video_and_records_cost() {
        let (_d, store, ws, id, home) = video_setup(1);
        let pdir = store.project_dir(&ws, &id).unwrap();
        std::fs::write(pdir.join("video.mp4"), b"old").unwrap();
        let err = run_video(
            &store,
            &ws,
            &id,
            &ctx(),
            &settings_ok(),
            None,
            &home,
            |_, _| Err(("Batas biaya tercapai".to_string(), record(false, 3.0))),
        )
        .unwrap_err();
        assert_eq!(err, "Batas biaya tercapai");
        assert_eq!(std::fs::read(pdir.join("video.mp4")).unwrap(), b"old");
        let rec = crate::lemo_run::read_record(&pdir).unwrap();
        assert!(!rec.ok);
        assert!((rec.cost_usd - 3.0).abs() < 1e-9);
    }

    #[test]
    fn wrong_length_film_is_rejected_and_keeps_previous_video() {
        if !ffmpeg_ok() {
            return;
        }
        let (_d, store, ws, id, home) = video_setup(2);
        let pdir = store.project_dir(&ws, &id).unwrap();
        std::fs::write(pdir.join("video.mp4"), b"old").unwrap();
        let err = run_video(
            &store,
            &ws,
            &id,
            &ctx(),
            &settings_ok(),
            None,
            &home,
            |req, _| {
                assert!(make_film(
                    &req.home.join("films").join(req.film_name).join("final.mp4"),
                    10
                ));
                Ok(record(true, 1.0))
            },
        )
        .unwrap_err();
        assert!(err.contains("tidak sama panjang"), "{err}");
        assert_eq!(std::fs::read(pdir.join("video.mp4")).unwrap(), b"old");
        assert!(!pdir.join("video.part.mp4").exists());
        let rec = crate::lemo_run::read_record(&pdir).unwrap();
        assert!(!rec.ok, "a film that cannot be used is a failed run");
        assert!(rec.error.unwrap().contains("tidak sama panjang"));
        assert!(
            (rec.cost_usd - 1.0).abs() < 1e-9,
            "the money was spent anyway"
        );
    }

    #[test]
    fn scenes_last_as_long_as_their_text_takes_to_read() {
        assert_eq!(reading_seconds("Halo."), MIN_SCENE_SECS);
        let ten = "satu dua tiga empat lima enam tujuh delapan sembilan sepuluh";
        assert!((reading_seconds(ten) - 5.0).abs() < 1e-9);
        assert!((reading_seconds(&format!("{ten} {ten}")) - 9.0).abs() < 1e-9);
    }

    #[test]
    fn no_narration_stops_before_any_run() {
        let (_d, store, ws, id, home) = video_setup(0);
        let err = run_video(
            &store,
            &ws,
            &id,
            &ctx(),
            &settings_ok(),
            None,
            &home,
            |_, _| {
                panic!("Claude must not be started");
            },
        )
        .unwrap_err();
        assert!(err.contains("Narasi belum dibuat"), "{err}");
    }

    #[test]
    fn a_failed_run_keeps_the_previous_final_video() {
        let (_d, store, ws, id, home) = video_setup(1);
        let pdir = store.project_dir(&ws, &id).unwrap();
        std::fs::write(pdir.join(crate::combine::FINAL_FILE), b"old").unwrap();
        let _ = run_video(&store, &ws, &id, &ctx(), &settings_ok(), None, &home, |_, _| {
            Err(("gagal".to_string(), record(false, 1.0)))
        });
        assert_eq!(std::fs::read(pdir.join(crate::combine::FINAL_FILE)).unwrap(), b"old");
    }
}
