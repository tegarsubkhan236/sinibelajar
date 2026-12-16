//! Lemo mode: the pinned Lemo-Opuscar library in the app's data folder, and whether this
//! computer can run it. The library is fetched on the user's action and never bundled
//! (its guides are CC BY-NC). Status checks have no side effects.

use crate::jobs::JobCtx;
use crate::process::{self, ToolStatus};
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
    pub name_zh: String,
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
                name_zh: json["cn"].as_str().unwrap_or_default().to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(styles[2].name_zh, "白板讲解");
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
}
