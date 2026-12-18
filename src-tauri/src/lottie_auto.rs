//! Picks Lottie assets for each scene while the video step runs: the library first, and
//! LottieFiles (through its official MCP server, see `lottiefiles.rs`) when the library has
//! too few that match. What is downloaded is checked and kept in the library, so the next
//! video finds it there. Nothing here ever stops the video: problems become a note.

use crate::lottie::{self, Library, Licence, NewAsset};
use crate::model::Scene;
use crate::render::JobAsset;
use crate::scenes::SceneAssets;
use serde_json::Value;

/// Searches one video may make at LottieFiles.
pub const MAX_SEARCHES_PER_VIDEO: u32 = 8;
/// Files one video may download from LottieFiles.
pub const MAX_DOWNLOADS_PER_VIDEO: u32 = 24;
/// New animations taken per scene, and how many matching ones make a search unnecessary.
pub const NEW_PER_SCENE: usize = 3;
pub const HITS_PER_SEARCH: u32 = 8;
/// Search words used per scene, at most.
const KEYWORDS_PER_SCENE: usize = 2;

pub const NOT_CONNECTED: &str = "LottieFiles belum terhubung";
pub const UNREACHABLE: &str = "Tidak bisa menghubungi LottieFiles";

/// One search result from LottieFiles.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Hit {
    pub source_id: String,
    pub name: String,
    pub json_url: String,
    pub page_url: String,
    pub author: String,
}

/// Where new animations come from; the real one is `lottiefiles::Session`.
pub trait Source {
    fn search(&mut self, query: &str, first: u32) -> Result<Vec<Hit>, String>;
    fn download(&mut self, hit: &Hit) -> Result<Vec<u8>, String>;
}

pub struct Auto<'a> {
    library: &'a Library,
    style_id: String,
    /// Search words per scene (English, for LottieFiles), by scene index.
    keywords: Vec<Vec<String>>,
    /// `Err` holds why LottieFiles is not used (not connected, or it stopped answering).
    online: Result<Box<dyn Source + 'a>, String>,
    searches: u32,
    downloads: u32,
    added: usize,
    progress: &'a dyn Fn(usize),
}

impl<'a> Auto<'a> {
    pub fn new(
        library: &'a Library,
        style_id: &str,
        keywords: Vec<Vec<String>>,
        online: Result<Box<dyn Source + 'a>, String>,
        progress: &'a dyn Fn(usize),
    ) -> Auto<'a> {
        Auto {
            library,
            style_id: style_id.to_string(),
            keywords,
            online,
            searches: 0,
            downloads: 0,
            added: 0,
            progress,
        }
    }

    /// How many animations this video added to the library from LottieFiles.
    #[cfg(test)]
    pub fn added(&self) -> usize {
        self.added
    }

    fn scene_words(&self, index: usize, scene: &Scene) -> Vec<String> {
        let mut out = lottie::words(&format!("{} {}", scene.title, scene.visual));
        for k in self.keywords.get(index).into_iter().flatten() {
            for w in lottie::words(k) {
                if !out.contains(&w) {
                    out.push(w);
                }
            }
        }
        out
    }

    fn matching(&self, words: &[String]) -> usize {
        let assets = self.library.list().unwrap_or_default();
        lottie::catalogue(&assets, &self.style_id, words, lottie::CATALOGUE_LIMIT)
            .iter()
            .filter(|a| {
                let tags: Vec<String> = a.tags.iter().flat_map(|t| lottie::words(t)).collect();
                words.iter().any(|w| tags.contains(w))
            })
            .count()
    }

    /// Searches LottieFiles for this scene and keeps up to [`NEW_PER_SCENE`] new animations.
    fn fetch(&mut self, index: usize) -> Option<String> {
        let keywords: Vec<String> = self
            .keywords
            .get(index)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|k| !k.trim().is_empty())
            .take(KEYWORDS_PER_SCENE)
            .collect();
        if keywords.is_empty() {
            return None;
        }
        let source = match self.online.as_mut() {
            Ok(source) => source,
            Err(_) => return None,
        };
        (self.progress)(index);
        let mut new_here = 0;
        for keyword in &keywords {
            if new_here >= NEW_PER_SCENE || self.searches >= MAX_SEARCHES_PER_VIDEO {
                break;
            }
            self.searches += 1;
            let hits = match source.search(keyword, HITS_PER_SEARCH) {
                Ok(hits) => hits,
                Err(e) => {
                    self.online = Err(e.clone());
                    return Some(e);
                }
            };
            for hit in hits {
                if new_here >= NEW_PER_SCENE || self.downloads >= MAX_DOWNLOADS_PER_VIDEO {
                    break;
                }
                if let Some(existing) = self.library.find_by_source_id(&hit.source_id) {
                    // Found again for another word: remember that word too.
                    let _ = self.library.add_tags(&existing.id, std::slice::from_ref(keyword));
                    continue;
                }
                self.downloads += 1;
                let bytes = match source.download(&hit) {
                    Ok(bytes) => bytes,
                    Err(e) if e.starts_with(NOT_CONNECTED) || e.starts_with(UNREACHABLE) => {
                        self.online = Err(e.clone());
                        return Some(e);
                    }
                    Err(_) => continue, // this file only: try the next hit
                };
                let meta = meta_for_hit(&hit, vec![keyword.clone()]);
                // A file that fails the checks (expressions, a .lottie zip...) is skipped.
                if let Ok((_, true)) = self.library.add(&bytes, meta) {
                    new_here += 1;
                    self.added += 1;
                }
            }
        }
        None
    }

    /// The assets offered for one scene that is written anew.
    pub fn for_scene(&mut self, index: usize, scene: &Scene) -> SceneAssets {
        let words = self.scene_words(index, scene);
        let mut note = None;
        if self.matching(&words) < NEW_PER_SCENE {
            note = self.fetch(index);
        }
        if note.is_none()
            && let Err(why) = &self.online
        {
            note = Some(why.clone());
        }
        let assets = self.library.list().unwrap_or_default();
        let offered_assets = lottie::catalogue(&assets, &self.style_id, &words, lottie::CATALOGUE_LIMIT);
        let offered = offered_assets.iter().map(|a| job_asset(self.library, a)).collect();
        SceneAssets {
            catalogue: lottie::catalogue_block(&offered_assets),
            offered,
            note: note.map(|n| explain(&n, assets.is_empty())),
        }
    }
}

/// A short line for the step card, from a LottieFiles problem.
fn explain(problem: &str, library_empty: bool) -> String {
    let base = if problem.starts_with(NOT_CONNECTED) {
        NOT_CONNECTED.to_string()
    } else if problem.starts_with(UNREACHABLE) {
        UNREACHABLE.to_string()
    } else {
        format!("LottieFiles tidak menjawab: {problem}")
    };
    if library_empty {
        format!("{base}, dan pustaka aset masih kosong, jadi adegan digambar dengan kode saja.")
    } else {
        format!("{base}, jadi hanya aset yang sudah ada di pustaka yang dipakai.")
    }
}

/// How a LottieFiles result is kept in the library: its free animations come under the
/// Lottie Simple License.
pub fn meta_for_hit(hit: &Hit, tags: Vec<String>) -> NewAsset {
    NewAsset {
        title: hit.name.clone(),
        description: String::new(),
        tags,
        loops: true,
        source: "lottiefiles".to_string(),
        source_id: Some(hit.source_id.clone()),
        source_url: hit.page_url.clone(),
        author: hit.author.clone(),
        licence: Some(Licence::LottieSimple),
        licence_note: String::new(),
    }
}

pub fn job_asset(library: &Library, a: &lottie::Asset) -> JobAsset {
    JobAsset {
        id: a.id.clone(),
        file: library.file(&a.id).to_string_lossy().to_string(),
        loops: a.loops,
        sha256: a.sha256.clone(),
    }
}

/// The library's current copy of an asset, for scenes that are reused.
pub fn lookup(library: &Library, id: &str) -> Option<JobAsset> {
    let asset = library.get(id)?;
    library.file(id).is_file().then(|| job_asset(library, &asset))
}

// ---- search words ----

pub const KEYWORDS_SYSTEM: &str = "Kamu memilih kata pencarian animasi Lottie untuk adegan video edukasi.\n\
Untuk setiap adegan, beri 1 sampai 3 kata atau frasa pendek dalam bahasa Inggris tentang tokoh, hewan, \
benda, atau efek yang bisa tampil sebagai animasi kartun (misalnya \"plant growing\", \"sun\", \"water drop\"). \
Jangan pakai kata abstrak. Urutan dan jumlah daftar harus sama dengan adegan.";

pub const KEYWORDS_SCHEMA: &str = r#"{"type":"object","properties":{"scenes":{"type":"array","items":{"type":"array","items":{"type":"string"},"minItems":1,"maxItems":3}}},"required":["scenes"]}"#;

pub fn keywords_input(scenes: &[Scene]) -> String {
    let mut text = String::from("Adegan:\n");
    for (i, s) in scenes.iter().enumerate() {
        text.push_str(&format!("{}. {} | Visual: {}\n", i + 1, s.title, s.visual));
    }
    text
}

/// Reads Claude's answer; at most three short words per scene.
pub fn parse_keywords(v: &Value, count: usize) -> Result<Vec<Vec<String>>, String> {
    let list = v["scenes"]
        .as_array()
        .ok_or("Kata pencarian aset tidak terbaca.".to_string())?;
    if list.len() != count {
        return Err("Jumlah kata pencarian aset tidak sama dengan adegan.".to_string());
    }
    Ok(list
        .iter()
        .map(|words| {
            words
                .as_array()
                .map(|w| {
                    w.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_lowercase())
                        .filter(|s| !s.is_empty() && s.chars().count() <= 40)
                        .take(3)
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    fn lottie_bytes(seed: u32) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "v": "5.7.4", "fr": 30, "ip": 0, "op": 60 + seed, "w": 100, "h": 100,
            "layers": [{"ty": 4, "shapes": []}]
        }))
        .unwrap()
    }

    fn hit(n: u32) -> Hit {
        Hit {
            source_id: format!("lf-{n}"),
            name: format!("Anim {n}"),
            json_url: format!("https://assets.example/{n}.json"),
            page_url: format!("https://lottiefiles.com/free-animation/anim-{n}"),
            author: "pembuat".into(),
        }
    }

    #[derive(Default)]
    struct Log {
        searches: Vec<String>,
        downloads: Vec<String>,
    }

    /// Returns hits `base..base+count` for every query; `bad` hits return a .lottie zip.
    struct Fake<'l> {
        log: &'l RefCell<Log>,
        count: u32,
        bad: Vec<String>,
        fail_search: Option<String>,
    }

    impl Source for Fake<'_> {
        fn search(&mut self, q: &str, first: u32) -> Result<Vec<Hit>, String> {
            assert_eq!(first, HITS_PER_SEARCH);
            self.log.borrow_mut().searches.push(q.to_string());
            if let Some(e) = &self.fail_search {
                return Err(e.clone());
            }
            Ok((0..self.count).map(hit).collect())
        }
        fn download(&mut self, h: &Hit) -> Result<Vec<u8>, String> {
            self.log.borrow_mut().downloads.push(h.source_id.clone());
            if self.bad.contains(&h.source_id) {
                return Ok(b"PK\x03\x04zip".to_vec());
            }
            let n: u32 = h.source_id.trim_start_matches("lf-").parse().unwrap();
            Ok(lottie_bytes(n))
        }
    }

    fn scene(title: &str) -> Scene {
        Scene { title: title.into(), narration: "N".into(), visual: "V".into(), lines: Vec::new() }
    }

    fn quiet(_: usize) {}

    fn fake(log: &RefCell<Log>, count: u32) -> Box<dyn Source + '_> {
        Box::new(Fake { log, count, bad: Vec::new(), fail_search: None })
    }

    #[test]
    fn downloads_at_most_three_new_per_scene_with_licence_and_tags() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let mut auto = Auto::new(&lib, "cartoon", vec![vec!["cat".into()]], Ok(fake(&log, 8)), &quiet);
        let offer = auto.for_scene(0, &scene("Kucing"));
        assert_eq!(log.borrow().searches, vec!["cat".to_string()]);
        assert_eq!(log.borrow().downloads.len(), 3);
        let assets = lib.list().unwrap();
        assert_eq!(assets.len(), 3);
        assert!(assets.iter().all(|a| a.licence == Licence::LottieSimple
            && a.source == "lottiefiles"
            && a.author == "pembuat"
            && a.source_url.starts_with("https://lottiefiles.com/")
            && a.tags == vec!["cat".to_string()]));
        assert_eq!(offer.offered.len(), 3);
        assert!(offer.catalogue.contains("Anim 0"));
        assert!(offer.note.is_none());
        assert_eq!(auto.added(), 3);
    }

    #[test]
    fn enough_matches_in_the_library_skip_the_search() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let mut auto = Auto::new(&lib, "cartoon", vec![vec!["cat".into()], vec!["cat".into()]], Ok(fake(&log, 8)), &quiet);
        auto.for_scene(0, &scene("Satu"));
        auto.for_scene(1, &scene("Dua"));
        assert_eq!(log.borrow().searches.len(), 1, "the second scene finds three cats in the library");
    }

    #[test]
    fn the_same_hit_for_two_words_downloads_once() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let mut auto = Auto::new(&lib, "cartoon", vec![vec!["cat".into()], vec!["kitten".into()]], Ok(fake(&log, 3)), &quiet);
        auto.for_scene(0, &scene("Satu"));
        auto.for_scene(1, &scene("Dua"));
        assert_eq!(log.borrow().downloads.len(), 3);
        let a = lib.find_by_source_id("lf-0").unwrap();
        assert_eq!(a.tags, vec!["cat".to_string(), "kitten".to_string()]);
    }

    #[test]
    fn a_refused_file_is_skipped_and_the_next_hit_used() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let source = Box::new(Fake { log: &log, count: 8, bad: vec!["lf-1".into()], fail_search: None });
        let mut auto = Auto::new(&lib, "cartoon", vec![vec!["cat".into()]], Ok(source), &quiet);
        auto.for_scene(0, &scene("Satu"));
        assert_eq!(log.borrow().downloads, vec!["lf-0", "lf-1", "lf-2", "lf-3"]);
        assert!(lib.find_by_source_id("lf-1").is_none());
        assert_eq!(lib.list().unwrap().len(), 3);
    }

    #[test]
    fn budget_caps_searches_and_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let keywords: Vec<Vec<String>> = (0..20).map(|i| vec![format!("thing{i}"), format!("other{i}")]).collect();
        // Every hit is refused, so every scene keeps searching and downloading.
        let source = Box::new(Fake { log: &log, count: 8, bad: (0..8).map(|n| format!("lf-{n}")).collect(), fail_search: None });
        let mut auto = Auto::new(&lib, "cartoon", keywords, Ok(source), &quiet);
        for i in 0..20 {
            auto.for_scene(i, &scene(&format!("S{i}")));
        }
        assert_eq!(log.borrow().searches.len() as u32, MAX_SEARCHES_PER_VIDEO);
        assert_eq!(log.borrow().downloads.len() as u32, MAX_DOWNLOADS_PER_VIDEO);
    }

    #[test]
    fn not_connected_uses_the_library_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let mut auto = Auto::new(&lib, "cartoon", vec![vec!["cat".into()]], Err(NOT_CONNECTED.into()), &quiet);
        let offer = auto.for_scene(0, &scene("Satu"));
        assert!(offer.offered.is_empty());
        assert!(offer.catalogue.is_empty());
        let note = offer.note.unwrap();
        assert!(note.starts_with(NOT_CONNECTED) && note.contains("kosong"), "{note}");
    }

    #[test]
    fn losing_the_connection_mid_video_switches_to_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let source = Box::new(Fake { log: &log, count: 8, bad: vec![], fail_search: Some(format!("{UNREACHABLE}: timeout")) });
        let mut auto = Auto::new(&lib, "cartoon", vec![vec!["a".into()], vec!["b".into()]], Ok(source), &quiet);
        let first = auto.for_scene(0, &scene("Satu"));
        assert!(first.note.unwrap().starts_with(UNREACHABLE));
        let second = auto.for_scene(1, &scene("Dua"));
        assert_eq!(log.borrow().searches.len(), 1, "no second try after it stopped answering");
        assert!(second.note.unwrap().starts_with(UNREACHABLE));
    }

    #[test]
    fn empty_keywords_mean_no_search() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let mut auto = Auto::new(&lib, "cartoon", vec![vec![]], Ok(fake(&log, 8)), &quiet);
        let offer = auto.for_scene(0, &scene("Satu"));
        assert!(log.borrow().searches.is_empty());
        assert!(offer.note.is_none());
    }

    #[test]
    fn progress_names_the_scene_being_searched() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let log = RefCell::new(Log::default());
        let seen = RefCell::new(Vec::new());
        let progress = |i: usize| seen.borrow_mut().push(i);
        let mut auto = Auto::new(&lib, "cartoon", vec![vec![], vec!["cat".into()]], Ok(fake(&log, 8)), &progress);
        auto.for_scene(0, &scene("Satu"));
        auto.for_scene(1, &scene("Dua"));
        assert_eq!(*seen.borrow(), vec![1]);
    }

    #[test]
    fn local_library_matches_scene_words_without_lottiefiles() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path());
        let (plant, _) = lib
            .add(
                &lottie_bytes(1),
                NewAsset {
                    title: "Tanaman tumbuh".into(),
                    tags: vec!["plant".into(), "tanaman".into()],
                    source: "file".into(),
                    licence: Some(Licence::Own),
                    loops: true,
                    ..NewAsset::default()
                },
            )
            .unwrap();
        let mut auto = Auto::new(&lib, "cartoon", vec![vec!["plant".into()]], Err(NOT_CONNECTED.into()), &quiet);
        let offer = auto.for_scene(0, &scene("Tanaman"));
        assert_eq!(offer.offered[0].id, plant.id);
        assert!(offer.note.unwrap().contains("pustaka"));
        assert_eq!(lookup(&lib, &plant.id).unwrap().sha256, plant.sha256);
        assert!(lookup(&lib, "ffffffffffff").is_none());
    }

    #[test]
    fn keywords_are_parsed_and_counted() {
        let v = json!({"scenes": [["Plant Growing", " sun "], []]});
        assert_eq!(
            parse_keywords(&v, 2).unwrap(),
            vec![vec!["plant growing".to_string(), "sun".to_string()], vec![]]
        );
        assert!(parse_keywords(&v, 3).is_err());
        assert!(parse_keywords(&json!({}), 1).is_err());
        let input = keywords_input(&[scene("Daun")]);
        assert!(input.contains("1. Daun | Visual: V"));
        assert!(KEYWORDS_SYSTEM.contains("bahasa Inggris"));
    }
}
