//! Catalogue of animation styles. Each style has a guide (`renderer/styles/<id>.md`) and an
//! example scene (`renderer/styles/<id>.tsx`) that Claude reads before writing a scene.
//! `custom` is not in the catalogue: the workspace's own visual rules apply alone.

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub const CUSTOM: &str = "custom";
// Not used by the backend yet: the workspace screen picks the default for new workspaces.
#[allow(dead_code)]
pub const DEFAULT_NEW: &str = "notebook";

pub struct Style {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
}

pub struct StyleFiles {
    pub guide: String,
    pub example: String,
}

const STYLES: &[Style] = &[
    Style {
        id: "flat-design",
        name: "Flat Design",
        summary: "Bentuk geometris sederhana dengan warna solid, tanpa garis tepi dan bayangan.",
    },
    Style {
        id: "cartoon",
        name: "Cartoon",
        summary: "Kartun ceria dengan garis tepi tebal, warna cerah, dan gerak lentur.",
    },
    Style {
        id: "anime",
        name: "Anime",
        summary: "Garis tebal dan bayangan dua tingkat, mendekati gaya anime.",
    },
    Style {
        id: "realistic",
        name: "Realistic (semi-realistis)",
        summary: "Gradien berlapis dan bayangan lembut, mendekati tampilan realistis tanpa jadi foto.",
    },
    Style {
        id: "stylized-3d",
        name: "Stylized 3D",
        summary: "Gradien mengilap dan perspektif CSS, mendekati tampilan 3D bergaya.",
    },
    Style {
        id: "low-poly",
        name: "Low Poly",
        summary: "Dunia dari segitiga datar dengan warna berbeda di setiap sisi.",
    },
    Style {
        id: "isometric",
        name: "Isometric",
        summary: "Blok miniatur dari sudut tetap 2:1 dengan tiga nada per benda.",
    },
    Style {
        id: "whiteboard",
        name: "Whiteboard",
        summary: "Spidol yang menggambar garis demi garis di papan tulis putih.",
    },
    Style {
        id: "paper-cutout",
        name: "Paper Cutout",
        summary: "Potongan kertas berlapis dengan bayangan, bergerak patah-patah ala stop-motion.",
    },
    Style {
        id: "pixel-art",
        name: "Pixel Art",
        summary: "Gaya game retro dari kotak piksel besar dan palet warna kecil.",
    },
    Style {
        id: "motion-infographic",
        name: "Motion Infographic",
        summary: "Diagram bersih dengan batang, angka berhitung, dan label yang muncul bergantian.",
    },
    Style {
        id: "notebook",
        name: "Kertas Buku Tulis",
        summary: "Halaman buku tulis dengan garis margin merah, tinta biru tua, dan sorotan pensil kuning.",
    },
    Style {
        id: "doodle-line",
        name: "Doodle Garis",
        summary: "Coretan pulpen yang bergoyang dengan warna isi sedikit meleset dari garis.",
    },
];

pub fn all() -> &'static [Style] {
    STYLES
}

pub fn find(id: &str) -> Option<&'static Style> {
    STYLES.iter().find(|s| s.id == id)
}

/// The repository root: the parent of the renderer folder.
pub fn repo_root(renderer_dir: &Path) -> PathBuf {
    renderer_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| renderer_dir.to_path_buf())
}

fn style_path(root: &Path, id: &str, ext: &str) -> PathBuf {
    root.join("renderer")
        .join("styles")
        .join(format!("{id}.{ext}"))
}

/// Guide and example of a catalogue style. `custom` and unknown ids have no files.
pub fn load_files(root: &Path, id: &str) -> Result<StyleFiles, String> {
    if find(id).is_none() {
        return Err(format!("Gaya animasi \"{id}\" tidak ada di daftar."));
    }
    let read = |ext: &str| {
        let path = style_path(root, id, ext);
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

/// Hex SHA-256 of guide and example; empty when there are no files to read.
pub fn fingerprint(root: &Path, id: &str) -> String {
    match load_files(root, id) {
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

    fn renderer_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../renderer")
    }

    #[test]
    fn catalogue_ids_are_unique_and_each_has_files() {
        let root = repo_root(&renderer_dir());
        let mut seen = std::collections::HashSet::new();
        for style in all() {
            assert!(seen.insert(style.id), "duplicate id {}", style.id);
            assert_ne!(style.id, CUSTOM);
            assert!(find(style.id).is_some());
            let files = load_files(&root, style.id).unwrap();
            assert!(!files.guide.trim().is_empty(), "{} guide", style.id);
            assert!(!files.example.trim().is_empty(), "{} example", style.id);
            assert_eq!(fingerprint(&root, style.id).len(), 64);
        }
        assert!(find(DEFAULT_NEW).is_some());
        let ids: Vec<&str> = all().iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "flat-design",
                "cartoon",
                "anime",
                "realistic",
                "stylized-3d",
                "low-poly",
                "isometric",
                "whiteboard",
                "paper-cutout",
                "pixel-art",
                "motion-infographic",
                "notebook",
                "doodle-line"
            ]
        );
        for id in ["anime", "realistic", "stylized-3d"] {
            assert!(find(id).unwrap().summary.contains("mendekati"), "{id}");
        }
    }

    #[test]
    fn unknown_and_custom_ids_have_no_files_and_no_fingerprint() {
        let root = repo_root(&renderer_dir());
        for id in [CUSTOM, "tidak-ada", ""] {
            assert!(find(id).is_none());
            assert!(load_files(&root, id).is_err());
            assert_eq!(fingerprint(&root, id), "");
        }
    }

    #[test]
    fn missing_files_are_a_clear_error_and_an_empty_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let err = load_files(dir.path(), "notebook").err().unwrap();
        assert!(err.contains("tidak bisa dibaca"), "{err}");
        assert_eq!(fingerprint(dir.path(), "notebook"), "");
    }

    #[test]
    fn fingerprint_changes_when_a_file_changes() {
        let real = repo_root(&renderer_dir());
        let dir = tempfile::tempdir().unwrap();
        let styles = dir.path().join("renderer").join("styles");
        fs::create_dir_all(&styles).unwrap();
        for ext in ["md", "tsx"] {
            fs::copy(
                style_path(&real, "notebook", ext),
                style_path(dir.path(), "notebook", ext),
            )
            .unwrap();
        }
        let before = fingerprint(dir.path(), "notebook");
        assert_eq!(before.len(), 64);
        assert_eq!(before, fingerprint(dir.path(), "notebook"));
        fs::write(styles.join("notebook.md"), "panduan baru").unwrap();
        assert_ne!(before, fingerprint(dir.path(), "notebook"));
    }
}
