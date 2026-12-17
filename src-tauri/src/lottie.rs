//! The local library of Lottie animations that Remotion scenes may place with `<Aset id="..."/>`.
//!
//! Files live in `<app data>/lottie/files/<id>.json`, their details in
//! `<app data>/lottie/library.json`. Every file passes [`check`] before it is stored, so
//! the renderer never meets an animation that runs code or loads anything from outside.

use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub const DIR: &str = "lottie";
const LIBRARY_FILE: &str = "library.json";
const FILES_DIR: &str = "files";
pub const MAX_BYTES: usize = 3 * 1024 * 1024;
const MAX_SIDE: f64 = 8000.0;
const MAX_SECONDS: f64 = 600.0;
/// Most assets offered to Claude for one scene.
pub const CATALOGUE_LIMIT: usize = 40;

/// What the renderer needs to know about a checked file.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: u32,
    pub has_background: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Licence {
    /// LottieFiles' free animations: commercial use allowed, credit optional.
    LottieSimple,
    Cc0,
    CcBy,
    /// Made by the user.
    Own,
    Purchased,
    Other,
}

impl Licence {
    pub fn label(&self) -> &'static str {
        match self {
            Licence::LottieSimple => "Lottie Simple License (LottieFiles)",
            Licence::Cc0 => "CC0",
            Licence::CcBy => "CC BY",
            Licence::Own => "Buatan sendiri",
            Licence::Purchased => "Dibeli",
            Licence::Other => "Lainnya",
        }
    }

    /// CC BY needs the credit line, Other needs to say what the terms are.
    fn needs_note(&self) -> bool {
        matches!(self, Licence::CcBy | Licence::Other)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: u32,
    pub loops: bool,
    pub has_background: bool,
    /// `lottiefiles` or `file`.
    pub source: String,
    /// The animation's id at LottieFiles, to avoid downloading it twice.
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub author: String,
    pub licence: Licence,
    #[serde(default)]
    pub licence_note: String,
    pub imported_at: String,
    pub sha256: String,
    pub bytes: u64,
}

impl Asset {
    pub fn seconds(&self) -> f64 {
        if self.fps > 0.0 {
            self.frames as f64 / self.fps
        } else {
            0.0
        }
    }
}

/// Details given when a file is added.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewAsset {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "yes")]
    pub loops: bool,
    pub source: String,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub author: String,
    pub licence: Option<Licence>,
    #[serde(default)]
    pub licence_note: String,
}

fn yes() -> bool {
    true
}

/// Changes the user may make to a stored asset; the file itself never changes.
#[derive(Debug, Clone, Deserialize)]
pub struct AssetEdit {
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub loops: bool,
    pub licence: Licence,
    pub licence_note: String,
}

fn number(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

/// Any key `x` holding a string is an expression (JavaScript run by the player).
fn has_expression(v: &Value) -> bool {
    match v {
        Value::Object(map) => map
            .iter()
            .any(|(k, val)| (k == "x" && val.is_string()) || has_expression(val)),
        Value::Array(items) => items.iter().any(has_expression),
        _ => false,
    }
}

const IMAGE_PREFIXES: [&str; 3] = [
    "data:image/png;base64,",
    "data:image/jpeg;base64,",
    "data:image/webp;base64,",
];

/// Image assets must be embedded; anything with a folder (`u`) or a path loads a file.
fn external_image(asset: &Value) -> bool {
    let Some(p) = asset.get("p").and_then(Value::as_str) else {
        return false; // a precomposition, not an image
    };
    let folder = asset.get("u").and_then(Value::as_str).unwrap_or("");
    !folder.is_empty() || !IMAGE_PREFIXES.iter().any(|prefix| p.starts_with(prefix))
}

/// A solid layer, or a rectangle in a shape layer, as big as the whole animation.
fn covers(layer: &Value, w: f64, h: f64) -> bool {
    let big = |lw: f64, lh: f64| lw >= w * 0.98 && lh >= h * 0.98;
    match layer.get("ty").and_then(Value::as_i64) {
        Some(1) => big(number(layer, "sw").unwrap_or(0.0), number(layer, "sh").unwrap_or(0.0)),
        Some(4) => {
            fn rect_in(items: &Value, big: &dyn Fn(f64, f64) -> bool) -> bool {
                items.as_array().is_some_and(|list| {
                    list.iter().any(|item| match item.get("ty").and_then(Value::as_str) {
                        Some("rc") => item
                            .pointer("/s/k")
                            .and_then(Value::as_array)
                            .and_then(|k| Some((k.first()?.as_f64()?, k.get(1)?.as_f64()?)))
                            .is_some_and(|(rw, rh)| big(rw, rh)),
                        Some("gr") => item.get("it").is_some_and(|it| rect_in(it, big)),
                        _ => false,
                    })
                })
            }
            layer.get("shapes").is_some_and(|s| rect_in(s, &big))
        }
        _ => false,
    }
}

/// Checks a Lottie JSON file and reads what the renderer needs. Reasons are in Indonesian.
pub fn check(bytes: &[u8]) -> Result<Info, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!(
            "File terlalu besar ({:.1} MB). Batasnya 3 MB.",
            bytes.len() as f64 / 1_048_576.0
        ));
    }
    if bytes.starts_with(b"PK") {
        return Err("Ini file .lottie (zip). Pakai file Lottie JSON.".to_string());
    }
    let v: Value =
        serde_json::from_slice(bytes).map_err(|_| "Bukan file Lottie JSON yang valid.".to_string())?;
    let bad = || "Bukan file Lottie JSON yang valid.".to_string();
    if !v.is_object() || v.get("v").is_none() || !v.get("layers").is_some_and(Value::is_array) {
        return Err(bad());
    }
    let (w, h, fr) = (
        number(&v, "w").ok_or_else(bad)?,
        number(&v, "h").ok_or_else(bad)?,
        number(&v, "fr").ok_or_else(bad)?,
    );
    let (ip, op) = (number(&v, "ip").ok_or_else(bad)?, number(&v, "op").ok_or_else(bad)?);
    if w < 1.0 || h < 1.0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err("Ukuran animasi tidak wajar.".to_string());
    }
    if fr <= 0.0 || fr > 120.0 || op <= ip {
        return Err("Panjang animasi tidak wajar.".to_string());
    }
    if (op - ip) / fr > MAX_SECONDS {
        return Err("Animasi lebih dari 10 menit.".to_string());
    }
    if has_expression(&v) {
        return Err("Animasi memakai expression (kode JavaScript), jadi tidak boleh dipakai.".to_string());
    }
    if v
        .get("assets")
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(external_image))
    {
        return Err("Animasi memuat gambar dari file luar. Pakai file yang gambarnya tertanam.".to_string());
    }
    if v
        .pointer("/fonts/list")
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|f| f.get("fPath").and_then(Value::as_str).is_some_and(|p| !p.is_empty())))
    {
        return Err("Animasi memuat font dari luar.".to_string());
    }
    let has_background = v["layers"]
        .as_array()
        .is_some_and(|layers| layers.iter().any(|l| covers(l, w, h)));
    Ok(Info {
        width: w.round() as u32,
        height: h.round() as u32,
        fps: fr,
        frames: (op - ip).round() as u32,
        has_background,
    })
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Lower case, trimmed, no duplicates, no empty tags.
pub fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.trim().to_lowercase();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn now_text() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    secs.to_string()
}

pub struct Library {
    root: PathBuf,
}

impl Library {
    /// `app_dir` is the app's data folder; the library lives in its `lottie` folder.
    pub fn open(app_dir: &Path) -> Library {
        Library { root: app_dir.join(DIR) }
    }

    pub fn file(&self, id: &str) -> PathBuf {
        self.root.join(FILES_DIR).join(format!("{id}.json"))
    }

    pub fn list(&self) -> Result<Vec<Asset>, String> {
        let path = self.root.join(LIBRARY_FILE);
        if !path.is_file() {
            return Ok(Vec::new());
        }
        Store::read_json(&path)
    }

    fn save(&self, assets: &[Asset]) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(|e| format!("Gagal membuat folder aset: {e}"))?;
        Store::write_json(&self.root.join(LIBRARY_FILE), &assets)
    }

    pub fn get(&self, id: &str) -> Option<Asset> {
        self.list().ok()?.into_iter().find(|a| a.id == id)
    }

    pub fn find_by_source_id(&self, source_id: &str) -> Option<Asset> {
        self.list()
            .ok()?
            .into_iter()
            .find(|a| a.source_id.as_deref() == Some(source_id))
    }

    /// Checks and stores a file. The same file twice keeps the first entry (`false` = not new).
    pub fn add(&self, bytes: &[u8], meta: NewAsset) -> Result<(Asset, bool), String> {
        let info = check(bytes)?;
        let licence = meta
            .licence
            .ok_or("Pilih lisensi aset dulu.".to_string())?;
        if licence.needs_note() && meta.licence_note.trim().is_empty() {
            return Err("Tulis keterangan lisensinya (misalnya nama pembuat untuk CC BY).".to_string());
        }
        let sha = sha256_hex(bytes);
        let mut assets = self.list()?;
        if let Some(existing) = assets.iter().find(|a| a.sha256 == sha) {
            return Ok((existing.clone(), false));
        }
        let id: String = sha.chars().take(12).collect();
        let files = self.root.join(FILES_DIR);
        fs::create_dir_all(&files).map_err(|e| format!("Gagal membuat folder aset: {e}"))?;
        fs::write(self.file(&id), bytes).map_err(|e| format!("Gagal menyimpan aset: {e}"))?;
        let title = meta.title.trim();
        let asset = Asset {
            id,
            title: if title.is_empty() { "Tanpa judul".to_string() } else { title.to_string() },
            description: meta.description.trim().to_string(),
            tags: clean_tags(&meta.tags),
            width: info.width,
            height: info.height,
            fps: info.fps,
            frames: info.frames,
            loops: meta.loops,
            has_background: info.has_background,
            source: meta.source,
            source_id: meta.source_id,
            source_url: meta.source_url,
            author: meta.author.trim().to_string(),
            licence,
            licence_note: meta.licence_note.trim().to_string(),
            imported_at: now_text(),
            sha256: sha,
            bytes: bytes.len() as u64,
        };
        assets.push(asset.clone());
        self.save(&assets)?;
        Ok((asset, true))
    }

    pub fn update(&self, id: &str, edit: AssetEdit) -> Result<Asset, String> {
        if edit.licence.needs_note() && edit.licence_note.trim().is_empty() {
            return Err("Tulis keterangan lisensinya (misalnya nama pembuat untuk CC BY).".to_string());
        }
        let mut assets = self.list()?;
        let asset = assets
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("Aset tidak ditemukan.".to_string())?;
        asset.title = edit.title.trim().to_string();
        asset.description = edit.description.trim().to_string();
        asset.tags = clean_tags(&edit.tags);
        asset.loops = edit.loops;
        asset.licence = edit.licence;
        asset.licence_note = edit.licence_note.trim().to_string();
        let updated = asset.clone();
        self.save(&assets)?;
        Ok(updated)
    }

    /// Adds tags (the search words that found it) without touching the rest.
    pub fn add_tags(&self, id: &str, tags: &[String]) -> Result<(), String> {
        let mut assets = self.list()?;
        if let Some(asset) = assets.iter_mut().find(|a| a.id == id) {
            let mut all = asset.tags.clone();
            all.extend(tags.iter().cloned());
            asset.tags = clean_tags(&all);
            self.save(&assets)?;
        }
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        let mut assets = self.list()?;
        let before = assets.len();
        assets.retain(|a| a.id != id);
        if assets.len() == before {
            return Err("Aset tidak ditemukan.".to_string());
        }
        self.save(&assets)?;
        let _ = fs::remove_file(self.file(id));
        Ok(())
    }
}

/// Words of a text worth matching: lower case, letters and digits, three letters or more.
pub fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
    {
        if !out.iter().any(|o| o == w) {
            out.push(w.to_string());
        }
    }
    out
}

/// How well an asset matches the scene's words: tag hits count most, then title and description.
fn score(asset: &Asset, scene_words: &[String]) -> usize {
    let tag_words: Vec<String> = asset.tags.iter().flat_map(|t| words(t)).collect();
    let text_words = words(&format!("{} {}", asset.title, asset.description));
    scene_words
        .iter()
        .map(|w| {
            if tag_words.contains(w) {
                3
            } else if text_words.contains(w) {
                1
            } else {
                0
            }
        })
        .sum()
}

/// Whether an asset suits a style: tagged with it, or tagged with no style at all.
fn fits_style(asset: &Asset, style_id: &str, style_ids: &[&str]) -> bool {
    let styled: Vec<&String> = asset
        .tags
        .iter()
        .filter(|t| style_ids.contains(&t.as_str()))
        .collect();
    styled.is_empty() || styled.iter().any(|t| t.as_str() == style_id)
}

/// The assets offered to Claude for one scene: those matching the scene's words first,
/// then the rest that fit the style, at most `limit`.
pub fn catalogue(assets: &[Asset], style_id: &str, scene_words: &[String], limit: usize) -> Vec<Asset> {
    let style_ids: Vec<&str> = crate::styles::all().iter().map(|s| s.id).collect();
    let mut ranked: Vec<(usize, bool, &Asset)> = assets
        .iter()
        .filter(|a| fits_style(a, style_id, &style_ids))
        .map(|a| (score(a, scene_words), a.tags.iter().any(|t| t == style_id), a))
        .collect();
    // Best match first; at equal match, assets made for this style first; then the library order.
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    ranked.into_iter().take(limit).map(|(_, _, a)| a.clone()).collect()
}

/// The list of assets as Claude reads it in the scene prompt; empty when there are none.
pub fn catalogue_block(assets: &[Asset]) -> String {
    if assets.is_empty() {
        return String::new();
    }
    let mut block = String::from(
        "Aset Lottie yang tersedia (animasi kartun siap pakai). Pakai yang cocok dengan narasi:\n",
    );
    for a in assets {
        let mut line = format!(
            "- id \"{}\": {} | {}x{}, {:.1} detik, {}",
            a.id,
            a.title,
            a.width,
            a.height,
            a.seconds(),
            if a.loops { "berulang" } else { "sekali main" }
        );
        if a.has_background {
            line.push_str(", punya latar sendiri");
        }
        if !a.tags.is_empty() {
            line.push_str(&format!(" | tag: {}", a.tags.join(", ")));
        }
        if !a.description.is_empty() {
            line.push_str(&format!(" | {}", a.description));
        }
        block.push_str(&line);
        block.push('\n');
    }
    block.push_str(ASET_RULES);
    block
}

/// How a scene places an asset; part of the catalogue block, so scenes without assets are unchanged.
pub const ASET_RULES: &str = "Cara memakai aset:\n\
- Impor dengan `import { Aset } from \"./aset\";` lalu taruh `<Aset id=\"...\" />` di dalam elemen yang kamu beri ukuran dan posisi.\n\
- Tulis id persis seperti di daftar; jangan mengarang id dan jangan memakai id dari variabel.\n\
- Atribut yang boleh: id, style, loop, playbackRate (0.25 sampai 4), startFrom (frame).\n\
- Aset adalah tokoh dan benda utama; gerakkan wadahnya dengan spring atau interpolate supaya masuk, berpindah, dan keluar dengan halus sepanjang narasi.\n\
- Kalau tidak ada aset yang cocok, gambar dengan SVG seperti biasa.\n";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lottie(extra: Value) -> Vec<u8> {
        let mut v = json!({
            "v": "5.7.4", "fr": 30, "ip": 0, "op": 60, "w": 200, "h": 100,
            "layers": [{"ty": 4, "shapes": []}], "assets": []
        });
        if let (Some(map), Some(more)) = (v.as_object_mut(), extra.as_object()) {
            for (k, val) in more {
                map.insert(k.clone(), val.clone());
            }
        }
        serde_json::to_vec(&v).unwrap()
    }

    fn meta(title: &str) -> NewAsset {
        NewAsset {
            title: title.to_string(),
            source: "file".to_string(),
            licence: Some(Licence::Own),
            loops: true,
            ..NewAsset::default()
        }
    }

    #[test]
    fn valid_file_gives_info() {
        let info = check(&lottie(json!({}))).unwrap();
        assert_eq!(
            info,
            Info { width: 200, height: 100, fps: 30.0, frames: 60, has_background: false }
        );
    }

    #[test]
    fn the_renderer_fixture_passes() {
        let bytes = fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../renderer/fixtures/lottie-dot.json"),
        )
        .unwrap();
        assert_eq!(check(&bytes).unwrap().frames, 60);
    }

    #[test]
    fn refuses_expressions() {
        let bytes = lottie(json!({"layers": [{"ty": 4, "ks": {"p": {"a": 0, "k": [0, 0], "x": "var $bm_rt = time;"}}}]}));
        assert!(check(&bytes).unwrap_err().contains("expression"));
    }

    #[test]
    fn refuses_external_images_and_fonts() {
        let img = lottie(json!({"assets": [{"id": "i", "u": "images/", "p": "a.png"}]}));
        assert!(check(&img).unwrap_err().contains("gambar"));
        let url = lottie(json!({"assets": [{"id": "i", "u": "", "p": "https://x.test/a.png"}]}));
        assert!(check(&url).unwrap_err().contains("gambar"));
        let embedded = lottie(json!({"assets": [{"id": "i", "u": "", "p": "data:image/png;base64,AAAA"}, {"id": "pre", "layers": []}]}));
        assert!(check(&embedded).is_ok());
        let font = lottie(json!({"fonts": {"list": [{"fName": "F", "fPath": "https://x.test/f.ttf"}]}}));
        assert!(check(&font).unwrap_err().contains("font"));
    }

    #[test]
    fn refuses_bad_files() {
        assert!(check(b"not json").is_err());
        assert!(check(b"PK\x03\x04rest").unwrap_err().contains(".lottie"));
        assert!(check(&vec![b' '; MAX_BYTES + 1]).unwrap_err().contains("3 MB"));
        assert!(check(br#"{"v":"5","layers":[]}"#).is_err());
        assert!(check(&lottie(json!({"op": 30 * 601}))).unwrap_err().contains("10 menit"));
        assert!(check(&lottie(json!({"w": 0}))).is_err());
    }

    #[test]
    fn detects_full_size_background() {
        let solid = lottie(json!({"layers": [{"ty": 1, "sw": 200, "sh": 100}]}));
        assert!(check(&solid).unwrap().has_background);
        let rect = lottie(json!({"layers": [{"ty": 4, "shapes": [{"ty": "gr", "it": [{"ty": "rc", "s": {"a": 0, "k": [200, 100]}}]}]}]}));
        assert!(check(&rect).unwrap().has_background);
        let small = lottie(json!({"layers": [{"ty": 4, "shapes": [{"ty": "rc", "s": {"a": 0, "k": [20, 10]}}]}]}));
        assert!(!check(&small).unwrap().has_background);
    }

    #[test]
    fn add_twice_keeps_the_first_and_remove_deletes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let bytes = lottie(json!({}));
        let (first, new) = lib.add(&bytes, meta("Kucing")).unwrap();
        assert!(new);
        assert_eq!(first.id.len(), 12);
        assert!(lib.file(&first.id).is_file());
        let (again, new) = lib.add(&bytes, meta("Lagi")).unwrap();
        assert!(!new);
        assert_eq!(again.title, "Kucing");
        assert_eq!(lib.list().unwrap().len(), 1);
        lib.remove(&first.id).unwrap();
        assert!(lib.list().unwrap().is_empty());
        assert!(!lib.file(&first.id).exists());
    }

    #[test]
    fn licence_rules() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let mut m = meta("A");
        m.licence = None;
        assert!(lib.add(&lottie(json!({})), m).unwrap_err().contains("lisensi"));
        let mut m = meta("A");
        m.licence = Some(Licence::CcBy);
        assert!(lib.add(&lottie(json!({})), m).unwrap_err().contains("keterangan"));
    }

    #[test]
    fn edit_keeps_id_and_cleans_tags() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let (a, _) = lib.add(&lottie(json!({})), meta("A")).unwrap();
        let edited = lib
            .update(
                &a.id,
                AssetEdit {
                    title: " Kucing ".into(),
                    description: "lari".into(),
                    tags: vec!["Cat".into(), "cat ".into(), "".into()],
                    loops: false,
                    licence: Licence::Cc0,
                    licence_note: String::new(),
                },
            )
            .unwrap();
        assert_eq!(edited.id, a.id);
        assert_eq!(edited.title, "Kucing");
        assert_eq!(edited.tags, vec!["cat".to_string()]);
        lib.add_tags(&a.id, &["Run".into(), "cat".into()]).unwrap();
        assert_eq!(lib.get(&a.id).unwrap().tags, vec!["cat".to_string(), "run".to_string()]);
    }

    fn asset(id: &str, tags: &[&str]) -> Asset {
        Asset {
            id: id.to_string(),
            title: id.to_string(),
            description: String::new(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            width: 100,
            height: 100,
            fps: 30.0,
            frames: 60,
            loops: true,
            has_background: false,
            source: "file".into(),
            source_id: None,
            source_url: String::new(),
            author: String::new(),
            licence: Licence::Own,
            licence_note: String::new(),
            imported_at: "0".into(),
            sha256: String::new(),
            bytes: 1,
        }
    }

    #[test]
    fn catalogue_prefers_scene_words_then_style() {
        let assets = vec![
            asset("plain", &[]),
            asset("cartoon-only", &["cartoon"]),
            asset("cat-cartoon", &["cat", "cartoon"]),
            asset("whiteboard-only", &["whiteboard"]),
        ];
        let words = vec!["cat".to_string()];
        let ids: Vec<String> = catalogue(&assets, "cartoon", &words, 10).into_iter().map(|a| a.id).collect();
        assert_eq!(ids, vec!["cat-cartoon", "cartoon-only", "plain"]);
        let ids: Vec<String> = catalogue(&assets, "whiteboard", &words, 10).into_iter().map(|a| a.id).collect();
        assert_eq!(ids, vec!["whiteboard-only", "plain"]);
        assert_eq!(catalogue(&assets, "cartoon", &words, 1).len(), 1);
    }

    #[test]
    fn catalogue_block_lists_what_claude_needs() {
        assert_eq!(catalogue_block(&[]), "");
        let mut a = asset("a1b2c3d4e5f6", &["cat"]);
        a.title = "Kucing lari".into();
        let block = catalogue_block(&[a]);
        for needle in ["id \"a1b2c3d4e5f6\"", "Kucing lari", "100x100", "2.0 detik", "berulang", "tag: cat", "<Aset id="] {
            assert!(block.contains(needle), "missing {needle}: {block}");
        }
    }

    #[test]
    fn words_skips_short_and_repeated_words() {
        assert_eq!(words("Daun, daun! di pohon"), vec!["daun".to_string(), "pohon".to_string()]);
    }
}
