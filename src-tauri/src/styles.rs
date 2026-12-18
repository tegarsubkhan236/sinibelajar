//! The one animation style, Dunia 3D: scenes are built in 3D (three.js through
//! `@remotion/three`) from the app's own kit `renderer/Dunia3D.tsx`. Claude reads the guide
//! (`renderer/styles/dunia-3d.md`) and the example scene (`renderer/styles/dunia-3d.tsx`)
//! before writing a scene. There is no style choice any more.

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub const ID: &str = "dunia-3d";
pub const NAME: &str = "Dunia 3D";
pub const SUMMARY: &str = "Dunia 3D realistis dari kode: gedung, tanah, air, potongan tanah, \
kamera yang bergerak, label penunjuk dan kartu angka.";

pub struct StyleFiles {
    pub guide: String,
    pub example: String,
}

/// The repository root: the parent of the renderer folder.
pub fn repo_root(renderer_dir: &Path) -> PathBuf {
    renderer_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| renderer_dir.to_path_buf())
}

fn style_path(root: &Path, ext: &str) -> PathBuf {
    root.join("renderer")
        .join("styles")
        .join(format!("{ID}.{ext}"))
}

/// Guide and example of the style.
pub fn load_files(root: &Path) -> Result<StyleFiles, String> {
    let read = |ext: &str| {
        let path = style_path(root, ext);
        fs::read_to_string(&path).map_err(|e| {
            format!(
                "Berkas gaya animasi tidak bisa dibaca ({}): {e}",
                path.display()
            )
        })
    };
    Ok(StyleFiles {
        guide: read("md")?,
        example: read("tsx")?,
    })
}

/// Hex SHA-256 of guide and example; empty when the files can't be read.
pub fn fingerprint(root: &Path) -> String {
    match load_files(root) {
        Ok(files) => {
            let mut hasher = Sha256::new();
            hasher.update(files.guide.as_bytes());
            hasher.update([0]);
            hasher.update(files.example.as_bytes());
            format!("{:x}", hasher.finalize())
        }
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real_root() -> PathBuf {
        repo_root(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../renderer"))
    }

    #[test]
    fn the_style_has_files_and_a_fingerprint() {
        let files = load_files(&real_root()).unwrap();
        assert!(files.guide.contains("Adegan3D"));
        assert!(files.example.contains("from \"./dunia3d\""));
        assert_eq!(fingerprint(&real_root()).len(), 64);
    }

    #[test]
    fn missing_files_are_a_clear_error_and_an_empty_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let err = load_files(dir.path()).err().unwrap();
        assert!(err.contains("tidak bisa dibaca"), "{err}");
        assert!(err.contains("dunia-3d.md"), "{err}");
        assert_eq!(fingerprint(dir.path()), "");
    }

    #[test]
    fn fingerprint_changes_when_a_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("renderer").join("styles")).unwrap();
        for ext in ["md", "tsx"] {
            fs::copy(style_path(&real_root(), ext), style_path(dir.path(), ext)).unwrap();
        }
        let before = fingerprint(dir.path());
        assert_eq!(before.len(), 64);
        assert_eq!(before, fingerprint(&real_root()));
        fs::write(style_path(dir.path(), "md"), "panduan baru").unwrap();
        assert_ne!(before, fingerprint(dir.path()));
    }
}
