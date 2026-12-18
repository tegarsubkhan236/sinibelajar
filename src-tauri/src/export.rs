//! Step 16: a ready-to-post package in `<project>/export/`: the final video named after the
//! chosen title, and `caption.txt` with title, description and hashtags. For posting by hand
//! or to other apps (Shorts, Reels, TikTok) without going through the YouTube login.

use crate::caption::{self, CaptionFile, CaptionOption};
use crate::combine;
use crate::store::Store;
use std::fs;
use std::path::PathBuf;

pub const DIR: &str = "export";
pub const CAPTION_FILE: &str = "caption.txt";
/// Who made each Lottie animation in the video and under which licence.
pub const ASSET_LICENCE_FILE: &str = "aset-lisensi.txt";
const MAX_NAME: usize = 80;

/// A title as a Windows file name: no reserved characters, no trailing dots or spaces.
pub fn file_stem(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let squeezed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = squeezed.chars().take(MAX_NAME).collect();
    let stem = cut.trim_end_matches(['.', ' ']).to_string();
    let reserved = ["CON", "PRN", "AUX", "NUL"];
    let is_device = reserved.contains(&stem.to_uppercase().as_str())
        || (stem.len() == 4
            && (stem.to_uppercase().starts_with("COM") || stem.to_uppercase().starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if stem.is_empty() || is_device {
        "video".to_string()
    } else {
        stem
    }
}

/// The text to paste: title, description, hashtags.
pub fn caption_text(o: &CaptionOption) -> String {
    let mut out = format!("{}\n\n{}", o.title.trim(), o.description.trim());
    if !o.hashtags.is_empty() {
        let tags: Vec<String> = o
            .hashtags
            .iter()
            .map(|t| format!("#{}", t.trim().trim_start_matches('#')))
            .collect();
        out.push_str("\n\n");
        out.push_str(&tags.join(" "));
    }
    out.push('\n');
    out
}

/// The licence list for the animations a video uses, or `None` when it uses none.
pub fn asset_licence_text(assets: &[crate::lottie::Asset]) -> Option<String> {
    if assets.is_empty() {
        return None;
    }
    let mut out = String::from("Aset animasi Lottie di video ini\n\n");
    for a in assets {
        out.push_str(&format!("- {} ({})\n", a.title, a.licence.label()));
        if !a.author.is_empty() {
            out.push_str(&format!("  Pembuat: {}\n", a.author));
        }
        if !a.source_url.is_empty() {
            out.push_str(&format!("  Sumber: {}\n", a.source_url));
        }
        if !a.licence_note.is_empty() {
            out.push_str(&format!("  Keterangan: {}\n", a.licence_note));
        }
    }
    Some(out)
}

/// The library entries of the animations the project's scenes use, each once, in order.
fn used_assets(store: &Store, ws: &str, id: &str, library: &crate::lottie::Library) -> Vec<crate::lottie::Asset> {
    let Ok(project) = store.load_project(ws, id) else { return Vec::new() };
    let mut seen = std::collections::HashSet::new();
    project
        .scene_assets
        .iter()
        .flatten()
        .filter(|aid| seen.insert(aid.to_string()))
        .filter_map(|aid| library.get(aid))
        .collect()
}

/// Rebuilds the export folder and returns the video path inside it.
pub fn run(store: &Store, ws: &str, id: &str, library: &crate::lottie::Library) -> Result<PathBuf, String> {
    let dir = store.project_dir(ws, id)?;
    let video = dir.join(combine::FINAL_FILE);
    if !video.is_file() {
        return Err("Video akhir belum dibuat. Gabungkan dulu.".to_string());
    }
    let captions: CaptionFile = Store::read_json(&dir.join(caption::FILE))
        .map_err(|_| "Caption belum dibuat. Buat caption dulu.".to_string())?;
    let option = captions
        .options
        .get(captions.chosen)
        .ok_or("Caption yang dipilih tidak ditemukan.")?;

    let out = dir.join(DIR);
    // Only this app writes here, so a fresh folder keeps old titles from piling up.
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| format!("Gagal mengosongkan folder ekspor: {e}"))?;
    }
    fs::create_dir_all(&out).map_err(|e| format!("Gagal membuat folder ekspor: {e}"))?;
    let target = out.join(format!("{}.mp4", file_stem(&option.title)));
    fs::copy(&video, &target).map_err(|e| format!("Gagal menyalin video: {e}"))?;
    // Same name as the video, so the pair is easy to spot. Optional: it may not exist yet.
    let _ = fs::copy(
        crate::thumbnail::path(&dir),
        out.join(format!("{}.jpg", file_stem(&option.title))),
    );
    fs::write(out.join(CAPTION_FILE), caption_text(option))
        .map_err(|e| format!("Gagal menulis caption: {e}"))?;
    if let Some(text) = asset_licence_text(&used_assets(store, ws, id, library)) {
        fs::write(out.join(ASSET_LICENCE_FILE), text)
            .map_err(|e| format!("Gagal menulis daftar lisensi aset: {e}"))?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, Workspace};

    fn no_assets() -> crate::lottie::Library {
        crate::lottie::Library::open(std::path::Path::new("/nonexistent-sinibelajar"))
    }

    #[test]
    fn the_licence_list_names_each_used_animation_once() {
        let (t, store, ws, id) = project(Some("Daun"), true);
        let lib = crate::lottie::Library::open(t.path());
        let bytes = br#"{"v":"5.7","fr":30,"ip":0,"op":30,"w":100,"h":100,"layers":[]}"#;
        let (a, _) = lib
            .add(
                bytes,
                crate::lottie::NewAsset {
                    title: "Daun bergoyang".into(),
                    source: "lottiefiles".into(),
                    source_url: "https://lottiefiles.com/free-animation/daun".into(),
                    author: "ani".into(),
                    licence: Some(crate::lottie::Licence::LottieSimple),
                    ..Default::default()
                },
            )
            .unwrap();
        let mut p = store.load_project(&ws, &id).unwrap();
        p.scene_assets = vec![vec![a.id.clone()], vec![a.id.clone(), "hilang000000".into()]];
        store.save_project(&ws, &p).unwrap();
        let video = run(&store, &ws, &id, &lib).unwrap();
        let text = fs::read_to_string(video.with_file_name(ASSET_LICENCE_FILE)).unwrap();
        assert_eq!(text.matches("Daun bergoyang").count(), 1);
        assert!(text.contains("Lottie Simple License"));
        assert!(text.contains("Pembuat: ani"));
        // Without assets there is no file.
        let video = run(&store, &ws, &id, &no_assets()).unwrap();
        assert!(!video.with_file_name(ASSET_LICENCE_FILE).exists());
    }

    fn option(title: &str) -> CaptionOption {
        CaptionOption {
            style: "s".into(),
            title: title.into(),
            hook: "h".into(),
            description: "Baris satu.\nBaris dua.".into(),
            hashtags: vec!["#IPA".into(), "belajar".into()],
        }
    }

    fn project(
        title: Option<&str>,
        with_video: bool,
    ) -> (tempfile::TempDir, Store, String, String) {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("library"));
        let ws = store
            .save_workspace(Workspace {
                id: String::new(),
                name: "W".into(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".into(),
                aspect: Aspect::Landscape,
                voice_id: String::new(),
                animation_style: "custom".to_string(),
                video_engine: "remotion".to_string(),
                lemo_style: String::new(),
                dialogue: false,
            })
            .unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        let dir = store.project_dir(&ws.id, &p.id).unwrap();
        if with_video {
            fs::write(dir.join(combine::FINAL_FILE), b"video-bytes").unwrap();
        }
        if let Some(t) = title {
            Store::write_json(
                &dir.join(caption::FILE),
                &CaptionFile {
                    options: vec![option("lain"), option(t)],
                    chosen: 1,
                },
            )
            .unwrap();
        }
        (tmp, store, ws.id, p.id)
    }

    #[test]
    fn titles_become_safe_file_names() {
        assert_eq!(file_stem("Kenapa langit biru?"), "Kenapa langit biru");
        assert_eq!(file_stem("A/B: \"C\"  <D>"), "A B C D");
        assert_eq!(file_stem("???"), "video");
        assert_eq!(file_stem("con"), "video");
        assert_eq!(file_stem("COM1"), "video");
        assert_eq!(file_stem("Akhir titik..."), "Akhir titik");
        assert_eq!(file_stem(&"x".repeat(200)).len(), 80);
    }

    #[test]
    fn caption_text_has_title_description_and_hashtags_with_one_hash_each() {
        assert_eq!(
            caption_text(&option(" Judul ")),
            "Judul\n\nBaris satu.\nBaris dua.\n\n#IPA #belajar\n"
        );
    }

    #[test]
    fn exports_the_chosen_caption_next_to_a_copy_of_the_video() {
        let (_t, store, ws, id) = project(Some("Kenapa langit biru?"), true);
        let video = run(&store, &ws, &id, &no_assets()).unwrap();
        assert_eq!(video.file_name().unwrap(), "Kenapa langit biru.mp4");
        assert_eq!(fs::read(&video).unwrap(), b"video-bytes");
        let text = fs::read_to_string(video.with_file_name(CAPTION_FILE)).unwrap();
        assert!(text.starts_with("Kenapa langit biru?\n"));
        // The original stays where it was.
        let dir = store.project_dir(&ws, &id).unwrap();
        assert!(dir.join(combine::FINAL_FILE).is_file());
    }

    #[test]
    fn exporting_again_replaces_the_old_package() {
        let (_t, store, ws, id) = project(Some("Satu"), true);
        let first = run(&store, &ws, &id, &no_assets()).unwrap();
        let dir = store.project_dir(&ws, &id).unwrap();
        let mut file: CaptionFile = Store::read_json(&dir.join(caption::FILE)).unwrap();
        file.options[1].title = "Dua".into();
        Store::write_json(&dir.join(caption::FILE), &file).unwrap();
        let second = run(&store, &ws, &id, &no_assets()).unwrap();
        assert!(!first.exists());
        assert!(second.is_file());
    }

    #[test]
    fn needs_the_video_and_the_caption() {
        let (_t, store, ws, id) = project(Some("T"), false);
        assert!(run(&store, &ws, &id, &no_assets()).unwrap_err().contains("Gabungkan"));
        let (_t2, store2, ws2, id2) = project(None, true);
        assert!(run(&store2, &ws2, &id2, &no_assets()).unwrap_err().contains("caption"));
    }
}
