//! Step 14: the numbers (views, likes, comments) of the videos this app uploaded.
//! Only videos uploaded from here are listed: they are found through each project's
//! `youtube-video.json`. The last answer from YouTube is cached, so the page opens at once
//! and works offline; "Segarkan" asks YouTube again (one `videos.list` call per 50 videos).

use crate::secrets;
use crate::store::Store;
use crate::upload::{self, explain_api, now_secs};
use crate::youtube::{self, Client, Endpoints};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

const BATCH: usize = 50;

/// What YouTube said about one video the last time we asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub views: u64,
    /// `None` when the owner hides likes or comments are off.
    pub likes: Option<u64>,
    pub comments: Option<u64>,
    /// Real status on YouTube (may differ from what was asked for).
    pub privacy: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Cache {
    /// Unix seconds of the last successful refresh.
    pub fetched_at: Option<u64>,
    pub videos: HashMap<String, Stats>,
}

/// One row of the channel page.
#[derive(Debug, Serialize, PartialEq)]
pub struct Row {
    pub workspace: String,
    pub workspace_name: String,
    pub project: String,
    pub project_name: String,
    pub video_id: String,
    pub url: String,
    pub title: String,
    pub uploaded_at: u64,
    pub publish_at: Option<String>,
    pub stats: Option<Stats>,
    /// The last refresh did not find it: deleted on YouTube, or not visible to this login.
    pub missing: bool,
    /// Uploaded as made for kids (YouTube Kids).
    pub made_for_kids: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub fetched_at: Option<u64>,
    pub rows: Vec<Row>,
}

fn number(v: &Value) -> Option<u64> {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .or_else(|| v.as_u64())
}

/// Reads the `items` of a `videos.list` answer.
pub fn parse_stats(body: &Value) -> HashMap<String, Stats> {
    let mut out = HashMap::new();
    for item in body["items"].as_array().into_iter().flatten() {
        let Some(id) = item["id"].as_str() else {
            continue;
        };
        let s = &item["statistics"];
        out.insert(
            id.to_string(),
            Stats {
                views: number(&s["viewCount"]).unwrap_or(0),
                likes: number(&s["likeCount"]),
                comments: number(&s["commentCount"]),
                privacy: item["status"]["privacyStatus"]
                    .as_str()
                    .unwrap_or("private")
                    .to_string(),
            },
        );
    }
    out
}

/// Asks YouTube for the numbers of `ids`; ids it does not return are simply absent.
pub fn fetch_stats(
    ep: &Endpoints,
    token: &str,
    ids: &[String],
) -> Result<HashMap<String, Stats>, String> {
    let mut all = HashMap::new();
    for chunk in ids.chunks(BATCH) {
        let mut response = youtube::agent()
            .get(&ep.videos)
            .query("part", "statistics,status")
            .query("id", chunk.join(","))
            .query("maxResults", "50")
            .header("Authorization", format!("Bearer {token}"))
            .call()
            .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
        let status = response.status().as_u16();
        let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
        if status != 200 {
            return Err(explain_api(status, &body));
        }
        all.extend(parse_stats(&body));
    }
    Ok(all)
}

pub fn load_cache(path: &Path) -> Cache {
    Store::read_json(path).unwrap_or_default()
}

/// Every uploaded video in the library, newest upload first, joined with the cache.
pub fn report(store: &Store, cache: &Cache) -> Result<Report, String> {
    let mut rows = Vec::new();
    for ws in store.list_workspaces()? {
        for project in store.list_projects(&ws.id)? {
            let Ok(dir) = store.project_dir(&ws.id, &project.id) else {
                continue;
            };
            let Some(up) = upload::load_result(&dir) else {
                continue;
            };
            let stats = cache.videos.get(&up.video_id).cloned();
            rows.push(Row {
                workspace: ws.id.clone(),
                workspace_name: ws.name.clone(),
                project: project.id.clone(),
                project_name: project.name.clone(),
                missing: cache.fetched_at.is_some() && stats.is_none(),
                stats,
                video_id: up.video_id,
                url: up.url,
                title: up.title,
                uploaded_at: up.uploaded_at,
                publish_at: up.publish_at,
                made_for_kids: up.made_for_kids,
            });
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.uploaded_at));
    Ok(Report {
        fetched_at: cache.fetched_at,
        rows,
    })
}

/// Asks YouTube, saves the answer in the cache and returns the new report.
pub fn refresh_with(
    store: &Store,
    cache_path: &Path,
    ep: &Endpoints,
    token: &str,
    now: u64,
) -> Result<Report, String> {
    let ids: Vec<String> = report(store, &Cache::default())?
        .rows
        .into_iter()
        .map(|r| r.video_id)
        .collect();
    let mut cache = load_cache(cache_path);
    cache.videos = if ids.is_empty() {
        HashMap::new()
    } else {
        fetch_stats(ep, token, &ids)?
    };
    cache.fetched_at = Some(now);
    Store::write_json(cache_path, &cache)?;
    report(store, &cache)
}

pub fn refresh(store: &Store, cache_path: &Path) -> Result<Report, String> {
    let (id, secret) = secrets::get_youtube_client()?
        .ok_or("Hubungkan channel YouTube di Pengaturan dulu.".to_string())?;
    let refresh_token = secrets::get_youtube_refresh_token()?
        .ok_or("Hubungkan channel YouTube di Pengaturan dulu.".to_string())?;
    let ep = Endpoints::default();
    let token = youtube::access_token(&ep, &Client { id, secret }, &refresh_token)?;
    refresh_with(store, cache_path, &ep, &token, now_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, Workspace};
    use crate::testserver::{Reply, serve};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sb-stats-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn library(dir: &Path, uploads: &[(&str, &str, u64)]) -> Store {
        let store = Store::new(dir.join("library"));
        let ws = store
            .save_workspace(Workspace {
                id: String::new(),
                name: "Kimia".to_string(),
                narration_rules: String::new(),
                visual_rules: String::new(),
                caption_rules: String::new(),
                language: "Indonesia".to_string(),
                aspect: Aspect::Landscape,
                voice_id: String::new(),
                dialogue: false,
            })
            .unwrap();
        for (name, video_id, uploaded_at) in uploads {
            let p = store.create_project(&ws.id, name).unwrap();
            let pdir = store.project_dir(&ws.id, &p.id).unwrap();
            if !video_id.is_empty() {
                Store::write_json(
                    &pdir.join(upload::RESULT_FILE),
                    &upload::Uploaded {
                        video_id: video_id.to_string(),
                        url: format!("https://youtu.be/{video_id}"),
                        title: format!("Judul {name}"),
                        privacy: upload::Privacy::Private,
                        publish_at: None,
                        uploaded_at: *uploaded_at,
                        thumbnail_note: None,
                        made_for_kids: false,
                        playlist_note: None,
                    },
                )
                .unwrap();
            }
        }
        store
    }

    #[test]
    fn parses_counts_given_as_strings_and_hidden_ones() {
        let body = json!({"items": [
            {"id": "a", "statistics": {"viewCount": "1200", "likeCount": "40", "commentCount": "3"},
             "status": {"privacyStatus": "public"}},
            {"id": "b", "statistics": {"viewCount": "5"}, "status": {"privacyStatus": "private"}},
            {"statistics": {"viewCount": "9"}}
        ]});
        let got = parse_stats(&body);
        assert_eq!(got.len(), 2);
        assert_eq!(
            got["a"],
            Stats {
                views: 1200,
                likes: Some(40),
                comments: Some(3),
                privacy: "public".into()
            }
        );
        assert_eq!(got["b"].likes, None);
        assert_eq!(got["b"].comments, None);
    }

    #[test]
    fn report_lists_only_uploaded_projects_newest_first() {
        let dir = tmp("report");
        let store = library(
            &dir,
            &[("Lama", "v1", 1000), ("Belum", "", 0), ("Baru", "v2", 3000)],
        );
        let r = report(&store, &Cache::default()).unwrap();
        let names: Vec<_> = r.rows.iter().map(|x| x.project_name.as_str()).collect();
        assert_eq!(names, ["Baru", "Lama"]);
        assert!(r.rows.iter().all(|x| x.stats.is_none() && !x.missing));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn refresh_asks_youtube_caches_and_marks_vanished_videos() {
        let dir = tmp("refresh");
        let store = library(&dir, &[("Satu", "v1", 1000), ("Dua", "v2", 2000)]);
        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = seen.clone();
        let base = serve(Arc::new(move |_m, path, head, _b| {
            log.lock().unwrap().push(path.to_string());
            if !head.contains("Bearer TOK") {
                return Reply::new(401, json!({"error": {"message": "no"}}).to_string());
            }
            // v2 was deleted on YouTube: not in the answer.
            Reply::new(
                200,
                json!({"items": [{"id": "v1",
                    "statistics": {"viewCount": "77", "likeCount": "7", "commentCount": "1"},
                    "status": {"privacyStatus": "unlisted"}}]})
                .to_string(),
            )
        }));
        let ep = Endpoints {
            videos: format!("{base}/videos"),
            ..Endpoints::default()
        };
        let cache_path = dir.join("youtube-stats.json");
        let r = refresh_with(&store, &cache_path, &ep, "TOK", 1000).unwrap();

        assert_eq!(r.fetched_at, Some(1000));
        let one = r.rows.iter().find(|x| x.video_id == "v1").unwrap();
        assert_eq!(one.stats.as_ref().unwrap().views, 77);
        assert_eq!(one.stats.as_ref().unwrap().privacy, "unlisted");
        assert!(!one.missing);
        assert!(r.rows.iter().find(|x| x.video_id == "v2").unwrap().missing);
        let paths = seen.lock().unwrap().clone();
        assert_eq!(paths.len(), 1, "one call for both videos");
        assert!(paths[0].contains("part=statistics"), "{}", paths[0]);
        assert!(
            paths[0].contains("v1") && paths[0].contains("v2"),
            "{}",
            paths[0]
        );

        // The cache alone now rebuilds the same report, with no network.
        let again = report(&store, &load_cache(&cache_path)).unwrap();
        assert_eq!(again.rows, r.rows);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_rejected_login_is_explained_and_keeps_the_old_cache() {
        let dir = tmp("denied");
        let store = library(&dir, &[("Satu", "v1", 1000)]);
        let cache_path = dir.join("youtube-stats.json");
        let old = Cache {
            fetched_at: Some(5),
            ..Cache::default()
        };
        Store::write_json(&cache_path, &old).unwrap();
        let base = serve(Arc::new(|_m, _p, _h, _b| {
            Reply::new(401, json!({"error": {"message": "x"}}).to_string())
        }));
        let ep = Endpoints {
            videos: format!("{base}/videos"),
            ..Endpoints::default()
        };
        let err = refresh_with(&store, &cache_path, &ep, "BAD", 9)
            .err()
            .unwrap();
        assert!(err.contains("Hubungkan channel"), "{err}");
        assert_eq!(load_cache(&cache_path).fetched_at, Some(5));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn nothing_uploaded_means_no_call_to_youtube() {
        let dir = tmp("none");
        let store = library(&dir, &[("Belum", "", 0)]);
        let ep = Endpoints {
            videos: "http://127.0.0.1:1/videos".to_string(),
            ..Endpoints::default()
        };
        let r = refresh_with(&store, &dir.join("c.json"), &ep, "T", 3).unwrap();
        assert!(r.rows.is_empty());
        assert_eq!(r.fetched_at, Some(3));
        let _ = std::fs::remove_dir_all(dir);
    }
}
