//! A workspace's actors: the recurring characters of its videos, each with a look, a voice
//! and an illustration. Kept in `<workspace>/actors/` next to `workspace.json`:
//! `actors.json` (the list), `<id>.tsx` (the illustration as a Remotion component),
//! `<id>.png` (a still of it for the app) and `<id>.art.json` (what the drawing was made from).
//! With a Gemini key, or pictures the user uploaded, the illustration is a set of anime
//! pictures in `<id>/` instead of the component (see `anime`). Uploaded pictures are marked
//! in `<id>.art.json` and the actor step never draws over them.

use crate::model::Actor;
use crate::store::{self, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

pub const DIR: &str = "actors";
const FILE: &str = "actors.json";
/// At most this many actors per workspace, so the lists Claude reads stay short.
pub const MAX_ACTORS: usize = 40;

pub fn dir(store: &Store, ws: &str) -> Result<PathBuf, String> {
    Ok(store.workspace_dir(ws)?.join(DIR))
}

/// The workspace's actors; none when the file does not exist yet.
pub fn load(store: &Store, ws: &str) -> Result<Vec<Actor>, String> {
    let path = dir(store, ws)?.join(FILE);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    Store::read_json(&path)
}

fn save_all(store: &Store, ws: &str, actors: &[Actor]) -> Result<(), String> {
    Store::write_json(&dir(store, ws)?.join(FILE), &actors)
}

/// Ids are `[a-z0-9-]` (they name files and appear in scene code), unique in the workspace.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A new id from the name, with a number added when it is taken.
pub fn new_id(existing: &[Actor], name: &str) -> String {
    let base = store::slug(name);
    let mut id = base.clone();
    let mut n = 2;
    while existing.iter().any(|a| a.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// The actor called `name` (same letters, any case, spaces trimmed).
pub fn find_by_name<'a>(actors: &'a [Actor], name: &str) -> Option<&'a Actor> {
    let wanted = name.trim().to_lowercase();
    actors
        .iter()
        .find(|a| a.name.trim().to_lowercase() == wanted)
}

fn clean(mut a: Actor) -> Result<Actor, String> {
    a.name = a.name.trim().to_string();
    a.appearance = a.appearance.trim().to_string();
    a.personality = a.personality.trim().to_string();
    a.voice_id = a.voice_id.trim().to_string();
    a.voice_title = a.voice_title.trim().to_string();
    if a.name.is_empty() {
        return Err("Nama aktor masih kosong".to_string());
    }
    if crate::model::is_narrator(&a.name) {
        return Err(format!(
            "\"{}\" dipakai untuk narator, pilih nama lain",
            a.name
        ));
    }
    Ok(a)
}

/// Adds an actor (empty id) or updates the one with the same id. Names are unique too,
/// because the narration refers to actors by name.
pub fn upsert(store: &Store, ws: &str, actor: Actor) -> Result<Actor, String> {
    let mut actor = clean(actor)?;
    let mut all = load(store, ws)?;
    if all
        .iter()
        .any(|a| a.id != actor.id && a.name.to_lowercase() == actor.name.to_lowercase())
    {
        return Err(format!("Sudah ada aktor bernama {}", actor.name));
    }
    if actor.id.is_empty() {
        if all.len() >= MAX_ACTORS {
            return Err(format!("Paling banyak {MAX_ACTORS} aktor per workspace"));
        }
        actor.id = new_id(&all, &actor.name);
        all.push(actor.clone());
    } else {
        if !valid_id(&actor.id) {
            return Err(format!("ID aktor tidak valid: {:?}", actor.id));
        }
        let slot = all
            .iter_mut()
            .find(|a| a.id == actor.id)
            .ok_or("Aktor tidak ditemukan")?;
        *slot = actor.clone();
    }
    save_all(store, ws, &all)?;
    Ok(actor)
}

/// Removes the actor and its drawing. Projects that used it pick another one in their
/// actor step.
pub fn delete(store: &Store, ws: &str, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err(format!("ID aktor tidak valid: {id:?}"));
    }
    let mut all = load(store, ws)?;
    all.retain(|a| a.id != id);
    save_all(store, ws, &all)?;
    forget_art(store, ws, id)
}

/// The illustration's files.
pub struct ArtFiles {
    pub code: PathBuf,
    pub still: PathBuf,
    /// The anime pictures' folder (`anime::pose_files`).
    pub images: PathBuf,
    meta: PathBuf,
}

/// What an actor's illustration is made of, if it has one.
#[derive(Debug, Clone, PartialEq)]
pub enum Art {
    /// A Remotion component Claude drew.
    Code(PathBuf),
    /// Anime pictures from Gemini, one closed and one open mouth per expression.
    Images(PathBuf),
    None,
}

/// The illustration the renderer should use: the pictures when they are all there,
/// else the component.
pub fn art(files: &ArtFiles) -> Art {
    if crate::anime::complete(&files.images) {
        Art::Images(files.images.clone())
    } else if files.code.is_file() {
        Art::Code(files.code.clone())
    } else {
        Art::None
    }
}

pub fn art_files(store: &Store, ws: &str, id: &str) -> Result<ArtFiles, String> {
    if !valid_id(id) {
        return Err(format!("ID aktor tidak valid: {id:?}"));
    }
    let d = dir(store, ws)?;
    Ok(ArtFiles {
        code: d.join(format!("{id}.tsx")),
        still: d.join(format!("{id}.png")),
        images: d.join(id),
        meta: d.join(format!("{id}.art.json")),
    })
}

#[derive(Serialize, Deserialize)]
struct ArtMeta {
    hash: String,
    /// The user uploaded the pictures: the actor step never draws over them.
    #[serde(default)]
    uploaded: bool,
}

/// True when the actor's pictures are the user's own uploads.
pub fn is_uploaded(store: &Store, ws: &str, id: &str) -> bool {
    art_files(store, ws, id)
        .ok()
        .and_then(|f| Store::read_json::<ArtMeta>(&f.meta).ok())
        .map(|m| m.uploaded)
        .unwrap_or(false)
}

/// Turns raw picture bytes into a PNG at a path: `(raw, out, cut the background)`.
pub type Convert<'a> = dyn FnMut(&[u8], &std::path::Path, bool) -> Result<(), String> + 'a;

/// Saves a picture the user made elsewhere into one slot of the actor (`anime::slots`).
/// Poses get their plain background cut (unless it is already transparent); the sheet is
/// kept whole. The closed-mouth "biasa" picture also becomes the actor's still. From then on
/// the actor's pictures are the user's: the actor step does not draw over them.
pub fn save_upload_with(
    store: &Store,
    ws: &str,
    id: &str,
    slot: &str,
    raw: &[u8],
    convert: &mut Convert,
) -> Result<(), String> {
    if !load(store, ws)?.iter().any(|a| a.id == id) {
        return Err(format!("Aktor tidak ditemukan: {id}"));
    }
    let files = art_files(store, ws, id)?;
    let out = crate::anime::slot_file(&files.images, slot)
        .ok_or_else(|| format!("Tempat gambar tidak dikenal: {slot:?}"))?;
    if raw.is_empty() {
        return Err("File gambar kosong".to_string());
    }
    fs::create_dir_all(&files.images).map_err(|e| format!("Gagal membuat folder gambar: {e}"))?;
    // Convert next to the target, then swap, so a failed upload keeps the old picture.
    let part = out.with_extension("part.png");
    convert(raw, &part, slot != "sheet").inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })?;
    let first = !is_uploaded(store, ws, id);
    if first {
        // Drawn pictures from before would mix two looks in one actor: the user's set
        // starts empty.
        for entry in fs::read_dir(&files.images).into_iter().flatten().flatten() {
            if entry.path() != part {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    fs::rename(&part, &out).map_err(|e| format!("Gagal menyimpan gambar: {e}"))?;
    if slot == "biasa" {
        fs::copy(&out, &files.still).map_err(|e| format!("Gagal menyimpan gambar: {e}"))?;
    }
    if first {
        Store::write_json(
            &files.meta,
            &ArtMeta {
                hash: "unggahan".to_string(),
                uploaded: true,
            },
        )?;
    }
    Ok(())
}

/// What the user should know about an actor's uploaded pictures: expressions still missing,
/// and expressions whose mouth will not move (no open-mouth picture).
pub fn upload_notes(store: &Store, ws: &str, actor: &Actor) -> Vec<String> {
    let Ok(files) = art_files(store, ws, &actor.id) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    let missing = crate::anime::missing_poses(&files.images);
    if !missing.is_empty() {
        notes.push(format!(
            "Gambar unggahan {} belum lengkap (belum ada: {}). Sampai lengkap, adegan menggambar {} dari deskripsinya.",
            actor.name,
            missing.join(", "),
            actor.name
        ));
    } else {
        let quiet = crate::anime::missing_mouths(&files.images);
        if !quiet.is_empty() {
            notes.push(format!(
                "{} belum punya gambar mulut terbuka untuk: {}. Di ekspresi itu mulutnya tidak bergerak saat bicara.",
                actor.name,
                quiet.join(", ")
            ));
        }
    }
    notes
}

/// What a drawing depends on: the actor's name and looks, and the workspace's style (and,
/// for anime pictures, the image model: the caller puts it in `style_key`).
pub fn art_hash(actor: &Actor, style_key: &str) -> String {
    let digest = Sha256::digest(format!("{}\0{}\0{style_key}", actor.name, actor.appearance));
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// True when the actor has a drawing made from its current looks and style.
pub fn art_is_current(store: &Store, ws: &str, actor: &Actor, style_key: &str) -> bool {
    let Ok(files) = art_files(store, ws, &actor.id) else {
        return false;
    };
    if is_uploaded(store, ws, &actor.id) {
        return true;
    }
    art(&files) != Art::None
        && Store::read_json::<ArtMeta>(&files.meta)
            .map(|m| m.hash == art_hash(actor, style_key))
            .unwrap_or(false)
}

/// Records that the drawing in `art_files(..)` was made for `hash`.
pub fn mark_art(store: &Store, ws: &str, id: &str, hash: &str) -> Result<(), String> {
    let files = art_files(store, ws, id)?;
    Store::write_json(
        &files.meta,
        &ArtMeta {
            hash: hash.to_string(),
            uploaded: false,
        },
    )
}

/// Deletes the drawing, so the next actor step draws it again.
pub fn forget_art(store: &Store, ws: &str, id: &str) -> Result<(), String> {
    let files = art_files(store, ws, id)?;
    for path in [files.code, files.still, files.meta] {
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("Gagal menghapus ilustrasi: {e}"))?;
        }
    }
    if files.images.is_dir() {
        fs::remove_dir_all(&files.images).map_err(|e| format!("Gagal menghapus ilustrasi: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, Workspace};

    pub(crate) fn actor(name: &str) -> Actor {
        Actor {
            id: String::new(),
            name: name.to_string(),
            appearance: "rambut hitam".to_string(),
            personality: String::new(),
            voice_id: String::new(),
            voice_title: String::new(),
        }
    }

    fn setup() -> (tempfile::TempDir, Store, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store
            .save_workspace(Workspace {
                id: String::new(),
                name: "W".to_string(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".to_string(),
                aspect: Aspect::Landscape,
                voice_id: String::new(),
                animation_style: "custom".to_string(),
                video_engine: "remotion".to_string(),
                lemo_style: String::new(),
                dialogue: true,
            })
            .unwrap();
        (dir, store, ws.id)
    }

    fn copy_convert() -> impl FnMut(&[u8], &std::path::Path, bool) -> Result<(), String> {
        |raw: &[u8], out: &std::path::Path, cut: bool| {
            let mut bytes = raw.to_vec();
            bytes.push(cut as u8);
            fs::write(out, bytes).map_err(|e| e.to_string())
        }
    }

    #[test]
    fn uploads_fill_slots_and_the_actor_step_leaves_them_alone() {
        let (_d, store, ws) = setup();
        let raka = upsert(&store, &ws, actor("Raka")).unwrap();
        let files = art_files(&store, &ws, &raka.id).unwrap();
        assert!(!art_is_current(&store, &ws, &raka, "gaya"));
        let mut convert = copy_convert();
        save_upload_with(&store, &ws, &raka.id, "sheet", b"s", &mut convert).unwrap();
        assert_eq!(
            fs::read(files.images.join("sheet.png")).unwrap(),
            b"s\0",
            "the sheet is not cut"
        );
        assert!(is_uploaded(&store, &ws, &raka.id));
        assert!(
            art_is_current(&store, &ws, &raka, "gaya"),
            "never drawn over"
        );
        assert!(art_is_current(&store, &ws, &raka, "gaya\0gemini:m"));
        let notes = upload_notes(&store, &ws, &raka);
        assert!(
            notes[0].contains("belum lengkap") && notes[0].contains("biasa"),
            "{notes:?}"
        );

        for e in crate::anime::EXPRESSIONS {
            save_upload_with(&store, &ws, &raka.id, e, b"p", &mut convert).unwrap();
        }
        assert_eq!(
            fs::read(files.images.join("kaget.png")).unwrap(),
            b"p\x01",
            "poses are cut"
        );
        assert_eq!(
            fs::read(&files.still).unwrap(),
            b"p\x01",
            "biasa is the still"
        );
        assert!(matches!(art(&files), Art::Images(_)));
        let notes = upload_notes(&store, &ws, &raka);
        assert!(
            notes[0].contains("mulut terbuka") && notes[0].contains("sedih"),
            "{notes:?}"
        );

        for e in crate::anime::EXPRESSIONS {
            save_upload_with(
                &store,
                &ws,
                &raka.id,
                &format!("{e}-bicara"),
                b"o",
                &mut convert,
            )
            .unwrap();
        }
        assert!(upload_notes(&store, &ws, &raka).is_empty());

        forget_art(&store, &ws, &raka.id).unwrap();
        assert!(!is_uploaded(&store, &ws, &raka.id));
        assert!(!files.images.exists());
    }

    #[test]
    fn the_first_upload_clears_drawn_pictures_so_looks_do_not_mix() {
        let (_d, store, ws) = setup();
        let raka = upsert(&store, &ws, actor("Raka")).unwrap();
        let files = art_files(&store, &ws, &raka.id).unwrap();
        fs::create_dir_all(&files.images).unwrap();
        fs::write(files.images.join("senang.png"), b"gemini").unwrap();
        let mut convert = copy_convert();
        save_upload_with(&store, &ws, &raka.id, "biasa", b"a", &mut convert).unwrap();
        assert!(!files.images.join("senang.png").exists());
        save_upload_with(&store, &ws, &raka.id, "senang", b"b", &mut convert).unwrap();
        assert!(
            files.images.join("biasa.png").exists(),
            "later uploads keep earlier ones"
        );
    }

    #[test]
    fn a_bad_upload_changes_nothing() {
        let (_d, store, ws) = setup();
        let raka = upsert(&store, &ws, actor("Raka")).unwrap();
        let mut convert = copy_convert();
        assert!(save_upload_with(&store, &ws, &raka.id, "../x", b"p", &mut convert).is_err());
        assert!(save_upload_with(&store, &ws, "tidak-ada", "biasa", b"p", &mut convert).is_err());
        assert!(save_upload_with(&store, &ws, &raka.id, "biasa", b"", &mut convert).is_err());
        save_upload_with(&store, &ws, &raka.id, "biasa", b"lama", &mut convert).unwrap();
        let mut broken = |_: &[u8], _: &std::path::Path, _: bool| Err("rusak".to_string());
        assert_eq!(
            save_upload_with(&store, &ws, &raka.id, "biasa", b"baru", &mut broken).unwrap_err(),
            "rusak"
        );
        let files = art_files(&store, &ws, &raka.id).unwrap();
        assert_eq!(
            fs::read(files.images.join("biasa.png")).unwrap(),
            b"lama\x01"
        );
        assert!(!files.images.join("biasa.part.png").exists());
    }

    #[test]
    fn no_file_means_no_actors() {
        let (_d, store, ws) = setup();
        assert!(load(&store, &ws).unwrap().is_empty());
    }

    #[test]
    fn upsert_adds_with_an_id_from_the_name_and_updates_by_id() {
        let (_d, store, ws) = setup();
        let a = upsert(&store, &ws, actor("  Raka Pratama ")).unwrap();
        assert_eq!(a.id, "raka-pratama");
        assert_eq!(a.name, "Raka Pratama");
        let mut changed = a.clone();
        changed.voice_id = "v9".to_string();
        upsert(&store, &ws, changed).unwrap();
        let all = load(&store, &ws).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].voice_id, "v9");
    }

    #[test]
    fn names_are_unique_and_never_the_narrator() {
        let (_d, store, ws) = setup();
        upsert(&store, &ws, actor("Ilsa")).unwrap();
        assert!(
            upsert(&store, &ws, actor("ilsa"))
                .unwrap_err()
                .contains("Sudah ada")
        );
        assert!(upsert(&store, &ws, actor("Narator")).is_err());
        assert!(upsert(&store, &ws, actor("  ")).is_err());
    }

    #[test]
    fn ids_get_a_number_when_taken_and_bad_ids_are_refused() {
        let existing = vec![Actor {
            id: "raka".into(),
            ..actor("Raka")
        }];
        assert_eq!(new_id(&existing, "Raka!"), "raka-2");
        let (_d, store, ws) = setup();
        let bad = Actor {
            id: "../x".into(),
            ..actor("X")
        };
        assert!(upsert(&store, &ws, bad).is_err());
        assert!(art_files(&store, &ws, "../x").is_err());
    }

    #[test]
    fn complete_anime_pictures_win_over_code_and_are_thrown_away_with_the_actor() {
        let (_d, store, ws) = setup();
        let a = upsert(&store, &ws, actor("Raka")).unwrap();
        let files = art_files(&store, &ws, &a.id).unwrap();
        assert_eq!(art(&files), Art::None);
        fs::write(&files.code, "export default function A() { return null; }").unwrap();
        assert_eq!(art(&files), Art::Code(files.code.clone()));
        fs::create_dir_all(&files.images).unwrap();
        for e in crate::anime::EXPRESSIONS {
            let (closed, open) = crate::anime::pose_files(&files.images, e);
            fs::write(open, b"png").unwrap();
            if e != "sedih" {
                fs::write(closed, b"png").unwrap();
            }
        }
        assert_eq!(
            art(&files),
            Art::Code(files.code.clone()),
            "half a set is not used"
        );
        fs::write(crate::anime::pose_files(&files.images, "sedih").0, b"png").unwrap();
        assert_eq!(art(&files), Art::Images(files.images.clone()));
        // Open mouths are optional: without one the closed picture is used while speaking.
        fs::remove_file(crate::anime::pose_files(&files.images, "sedih").1).unwrap();
        assert_eq!(art(&files), Art::Images(files.images.clone()));
        forget_art(&store, &ws, &a.id).unwrap();
        assert!(!files.images.exists() && !files.code.exists());
    }

    #[test]
    fn find_by_name_ignores_case_and_spaces() {
        let list = vec![Actor {
            id: "raka".into(),
            ..actor("Raka")
        }];
        assert_eq!(find_by_name(&list, " raka ").unwrap().id, "raka");
        assert!(find_by_name(&list, "Rak").is_none());
    }

    #[test]
    fn art_is_current_only_for_the_same_looks_and_style() {
        let (_d, store, ws) = setup();
        let a = upsert(&store, &ws, actor("Raka")).unwrap();
        assert!(!art_is_current(&store, &ws, &a, "anime"));
        let files = art_files(&store, &ws, &a.id).unwrap();
        fs::write(&files.code, "export default function A() { return null; }").unwrap();
        mark_art(&store, &ws, &a.id, &art_hash(&a, "anime")).unwrap();
        assert!(art_is_current(&store, &ws, &a, "anime"));
        assert!(!art_is_current(&store, &ws, &a, "cartoon"));
        let mut b = a.clone();
        b.appearance = "rambut merah".into();
        assert!(!art_is_current(&store, &ws, &b, "anime"));
        assert!(art_files(&store, &ws, &a.id).unwrap().code.is_file());
        delete(&store, &ws, &a.id).unwrap();
        assert!(!art_files(&store, &ws, &a.id).unwrap().code.is_file());
        assert!(load(&store, &ws).unwrap().is_empty());
    }
}
