//! Step 15: learn from what worked. The most-viewed videos of the channel (numbers from the
//! last refresh on the Channel page) are added to the narration and caption prompts as
//! examples of what this audience watches. Nothing is sent anywhere new: it is the same
//! `claude` call, with a few extra lines.

use crate::caption::CaptionFile;
use crate::stats::{self, Cache};
use crate::store::Store;
use serde::Serialize;

/// Fewer measured videos than this say nothing: one lucky video is not a pattern.
pub const MIN_MEASURED: usize = 3;
/// How many winners are shown to the AI.
pub const TOP: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Example {
    pub title: String,
    /// The opening line of the caption that was chosen for the video, if it is still there.
    pub hook: String,
    pub views: u64,
    pub likes: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Learning {
    pub enabled: bool,
    pub measured: usize,
    pub needed: usize,
    pub examples: Vec<Example>,
    /// The same for kids videos, which learn only from each other.
    pub kids_measured: usize,
    pub kids_examples: Vec<Example>,
}

/// The best videos by views, or none while there are fewer than [`MIN_MEASURED`] with numbers.
/// Videos YouTube did not return and videos nobody has watched are left out. Kids videos
/// learn only from kids videos and regular ones only from regular ones: the two audiences
/// watch for different reasons.
pub fn top_examples(
    store: &Store,
    cache: &Cache,
    for_kids: bool,
) -> Result<(usize, Vec<Example>), String> {
    let report = stats::report(store, cache)?;
    let mut measured: Vec<_> = report
        .rows
        .into_iter()
        .filter(|r| r.made_for_kids == for_kids && !r.missing && r.stats.is_some())
        .collect();
    let count = measured.len();
    if count < MIN_MEASURED {
        return Ok((count, Vec::new()));
    }
    measured.sort_by_key(|r| std::cmp::Reverse(r.stats.as_ref().map_or(0, |s| s.views)));
    let examples = measured
        .into_iter()
        .filter(|r| r.stats.as_ref().is_some_and(|s| s.views > 0))
        .take(TOP)
        .map(|r| {
            let hook = store
                .project_dir(&r.workspace, &r.project)
                .ok()
                .and_then(|dir| {
                    Store::read_json::<CaptionFile>(&dir.join(crate::caption::FILE)).ok()
                })
                .and_then(|c| c.options.get(c.chosen).map(|o| o.hook.clone()))
                .unwrap_or_default();
            let s = r.stats.unwrap();
            Example {
                title: r.title,
                hook,
                views: s.views,
                likes: s.likes,
            }
        })
        .collect();
    Ok((count, examples))
}

fn lines(examples: &[Example], with_hook: bool) -> String {
    examples
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut line = format!("{}. Judul: {} ({} tayangan)", i + 1, e.title, e.views);
            if with_hook && !e.hook.trim().is_empty() {
                line.push_str(&format!("\n   Hook: {}", e.hook.trim()));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extra lines for the caption prompt; empty when there is nothing to learn from.
pub fn caption_section(examples: &[Example]) -> String {
    if examples.is_empty() {
        return String::new();
    }
    format!(
        "\n\nVideo channel ini yang paling banyak ditonton (urut dari yang terbaik):\n{}\n\
         Pelajari pola judul dan hook-nya (panjang, cara membuka, jenis rasa penasaran) dan \
         terapkan polanya, tetapi jangan menyalin kalimatnya. Aturan pengguna dan isi naskah \
         tetap yang utama.",
        lines(examples, true)
    )
}

/// Extra lines for the narration prompt; empty when there is nothing to learn from.
pub fn narration_section(examples: &[Example]) -> String {
    if examples.is_empty() {
        return String::new();
    }
    format!(
        "\n\nVideo channel ini yang paling banyak ditonton (urut dari yang terbaik):\n{}\n\
         Jadikan ini petunjuk topik dan gaya pembuka yang disukai penonton, tanpa meniru isinya. \
         Aturan dan permintaan di atas tetap yang utama.",
        lines(examples, true)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caption::CaptionOption;
    use crate::model::{Aspect, Workspace};
    use crate::stats::Stats;
    use crate::upload::{self, Privacy, Uploaded};

    struct Lib {
        _dir: tempfile::TempDir,
        store: Store,
        cache: Cache,
    }

    /// One project per `(name, views)`; the cache gets the views, `None` means no numbers.
    /// A name that starts with "anak" was uploaded as made for kids.
    fn lib(videos: &[(&str, Option<u64>)]) -> Lib {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        let ws = store
            .save_workspace(Workspace {
                id: String::new(),
                name: "Kimia".into(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".into(),
                aspect: Aspect::Landscape,
                voice_id: String::new(),
                dialogue: false,
            })
            .unwrap();
        let mut cache = Cache {
            fetched_at: Some(1),
            ..Cache::default()
        };
        for (name, views) in videos {
            let p = store.create_project(&ws.id, name).unwrap();
            let pdir = store.project_dir(&ws.id, &p.id).unwrap();
            let id = format!("id-{name}");
            Store::write_json(
                &pdir.join(upload::RESULT_FILE),
                &Uploaded {
                    video_id: id.clone(),
                    url: String::new(),
                    title: format!("Judul {name}"),
                    privacy: Privacy::Public,
                    publish_at: None,
                    uploaded_at: 1,
                    thumbnail_note: None,
                    made_for_kids: name.starts_with("anak"),
                    playlist_note: None,
                },
            )
            .unwrap();
            Store::write_json(
                &pdir.join(crate::caption::FILE),
                &CaptionFile {
                    options: vec![CaptionOption {
                        style: "s".into(),
                        title: String::new(),
                        hook: format!("Hook {name}"),
                        description: String::new(),
                        hashtags: vec![],
                    }],
                    chosen: 0,
                },
            )
            .unwrap();
            if let Some(v) = views {
                cache.videos.insert(
                    id,
                    Stats {
                        views: *v,
                        likes: Some(v / 10),
                        comments: None,
                        privacy: "public".into(),
                    },
                );
            }
        }
        Lib {
            _dir: dir,
            store,
            cache,
        }
    }

    #[test]
    fn too_few_measured_videos_teach_nothing() {
        let l = lib(&[("a", Some(100)), ("b", Some(5)), ("c", None)]);
        let (n, ex) = top_examples(&l.store, &l.cache, false).unwrap();
        assert_eq!(n, 2);
        assert!(ex.is_empty());
        assert_eq!(caption_section(&ex), "");
        assert_eq!(narration_section(&ex), "");
    }

    #[test]
    fn the_best_three_come_first_with_their_hook() {
        let l = lib(&[
            ("a", Some(10)),
            ("b", Some(900)),
            ("c", Some(50)),
            ("d", Some(300)),
            ("e", Some(0)),
        ]);
        let (n, ex) = top_examples(&l.store, &l.cache, false).unwrap();
        assert_eq!(n, 5);
        let titles: Vec<_> = ex.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Judul b", "Judul d", "Judul c"]);
        assert_eq!(ex[0].hook, "Hook b");
        assert_eq!(ex[0].likes, Some(90));
    }

    #[test]
    fn sections_name_the_winners_and_keep_the_users_rules_first() {
        let l = lib(&[("a", Some(10)), ("b", Some(900)), ("c", Some(50))]);
        let (_, ex) = top_examples(&l.store, &l.cache, false).unwrap();
        let cap = caption_section(&ex);
        assert!(cap.contains("1. Judul: Judul b (900 tayangan)"));
        assert!(cap.contains("Hook: Hook b"));
        assert!(cap.contains("jangan menyalin"));
        let nar = narration_section(&ex);
        assert!(nar.contains("Judul b"));
        assert!(nar.contains("tetap yang utama"));
    }

    #[test]
    fn a_video_missing_on_youtube_is_not_counted() {
        let mut l = lib(&[("a", Some(10)), ("b", Some(900)), ("c", Some(50))]);
        l.cache.videos.remove("id-b");
        let (n, ex) = top_examples(&l.store, &l.cache, false).unwrap();
        assert_eq!(n, 2);
        assert!(ex.is_empty());
    }

    #[test]
    fn kids_videos_and_regular_videos_learn_only_from_their_own_kind() {
        let l = lib(&[
            ("a", Some(10)),
            ("b", Some(900)),
            ("c", Some(50)),
            ("anak1", Some(5000)),
            ("anak2", Some(70)),
        ]);
        let (n, ex) = top_examples(&l.store, &l.cache, false).unwrap();
        assert_eq!(n, 3);
        assert_eq!(ex[0].title, "Judul b");
        assert!(ex.iter().all(|e| !e.title.contains("anak")));
        let (n, ex) = top_examples(&l.store, &l.cache, true).unwrap();
        assert_eq!(n, 2, "two kids videos are too few");
        assert!(ex.is_empty());
    }
}
