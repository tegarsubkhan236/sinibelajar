//! YouTube playlists: listing the channel's own playlists for the Upload step, and putting an
//! uploaded video into the ones the user ticked. Adding is best effort, like the thumbnail: the
//! video is already online, so a failure becomes a note on the result instead of failing the step.

use crate::secrets;
use crate::upload::explain_api;
use crate::youtube::{self, Client, Endpoints, agent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A playlist may be ticked at most this many times per video; more is almost surely a mistake.
pub const MAX_PER_VIDEO: usize = 20;
/// 50 per page; 10 pages is 500 playlists, far more than a channel normally has.
const MAX_PAGES: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    /// "public", "unlisted" or "private".
    pub privacy: String,
    pub count: u64,
}

/// Playlist ids from YouTube are letters, digits, `-` and `_`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn explain(status: u16, body: &Value) -> String {
    let reason = body["error"]["errors"][0]["reason"].as_str().unwrap_or("");
    match (status, reason) {
        (403, "insufficientPermissions") | (403, "forbidden") | (401, "insufficientPermissions") => {
            "Izin playlist belum diberikan. Putuskan lalu hubungkan channel YouTube lagi di Pengaturan, dan setujui semua izin."
                .to_string()
        }
        (404, _) | (_, "playlistNotFound") => {
            "Playlist tidak ditemukan. Mungkin sudah dihapus di YouTube Studio.".to_string()
        }
        _ => explain_api(status, body),
    }
}

/// The channel's own playlists, newest first as YouTube gives them.
pub fn list_with(ep: &Endpoints, token: &str) -> Result<Vec<Playlist>, String> {
    let mut found = Vec::new();
    let mut page: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut request = agent()
            .get(&ep.playlists)
            .query("part", "snippet,status,contentDetails")
            .query("mine", "true")
            .query("maxResults", "50")
            .header("Authorization", format!("Bearer {token}"));
        if let Some(p) = &page {
            request = request.query("pageToken", p);
        }
        let mut response = request
            .call()
            .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
        let status = response.status().as_u16();
        let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
        if status != 200 {
            return Err(explain(status, &body));
        }
        for item in body["items"].as_array().into_iter().flatten() {
            let Some(id) = item["id"].as_str().filter(|id| valid_id(id)) else {
                continue;
            };
            found.push(Playlist {
                id: id.to_string(),
                title: item["snippet"]["title"]
                    .as_str()
                    .unwrap_or("Playlist tanpa nama")
                    .to_string(),
                privacy: item["status"]["privacyStatus"]
                    .as_str()
                    .unwrap_or("private")
                    .to_string(),
                count: item["contentDetails"]["itemCount"].as_u64().unwrap_or(0),
            });
        }
        match body["nextPageToken"].as_str() {
            Some(next) if !next.is_empty() => page = Some(next.to_string()),
            _ => break,
        }
    }
    Ok(found)
}

/// The playlists, and whether the stored grant may put videos into them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub playlists: Vec<Playlist>,
    /// False for a channel connected before playlists were added: listing works with the old
    /// read permission, adding needs the channel connected again.
    pub can_add: bool,
}

pub fn list() -> Result<Listing, String> {
    let (id, secret) = secrets::get_youtube_client()?
        .ok_or("Hubungkan channel YouTube di Pengaturan dulu.".to_string())?;
    let refresh = secrets::get_youtube_refresh_token()?
        .ok_or("Hubungkan channel YouTube di Pengaturan dulu.".to_string())?;
    let ep = Endpoints::default();
    let tokens = youtube::fresh_tokens(&ep, &Client { id, secret }, &refresh)?;
    Ok(Listing {
        playlists: list_with(&ep, &tokens.access_token)?,
        can_add: tokens.can_fill_playlists(),
    })
}

/// Whether the video is already in the playlist, so an update does not add it twice.
fn contains(ep: &Endpoints, token: &str, playlist: &str, video_id: &str) -> Result<bool, String> {
    let mut response = agent()
        .get(&ep.playlist_items)
        .query("part", "id")
        .query("playlistId", playlist)
        .query("videoId", video_id)
        .header("Authorization", format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status != 200 {
        return Err(explain(status, &body));
    }
    Ok(body["items"]
        .as_array()
        .is_some_and(|items| !items.is_empty()))
}

fn insert(ep: &Endpoints, token: &str, playlist: &str, video_id: &str) -> Result<(), String> {
    let mut response = agent()
        .post(&ep.playlist_items)
        .query("part", "snippet")
        .header("Authorization", format!("Bearer {token}"))
        .send_json(json!({
            "snippet": {
                "playlistId": playlist,
                "resourceId": { "kind": "youtube#video", "videoId": video_id }
            }
        }))
        .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
    let status = response.status().as_u16();
    if status == 200 {
        return Ok(());
    }
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    Err(explain(status, &body))
}

/// Puts the video into each playlist it is not in yet. Returns a note for the playlists that
/// failed (one line, the first reason), or None when all are fine.
pub fn add_video(
    ep: &Endpoints,
    token: &str,
    video_id: &str,
    playlists: &[String],
) -> Option<String> {
    let mut failed = 0;
    let mut first_reason = None;
    for playlist in playlists {
        let result = contains(ep, token, playlist, video_id).and_then(|already| {
            if already {
                Ok(())
            } else {
                insert(ep, token, playlist, video_id)
            }
        });
        if let Err(reason) = result {
            failed += 1;
            first_reason.get_or_insert(reason);
        }
    }
    first_reason.map(|reason| {
        format!(
            "{failed} dari {} playlist belum terisi: {reason}",
            playlists.len()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Reply, serve};
    use std::sync::{Arc, Mutex};

    fn endpoints(base: &str) -> Endpoints {
        Endpoints {
            playlists: format!("{base}/playlists"),
            playlist_items: format!("{base}/playlistItems"),
            ..Endpoints::default()
        }
    }

    #[test]
    fn ids_are_checked() {
        assert!(valid_id("PLabc_DEF-123"));
        for bad in ["", "a b", "../x", "x?y=1", &"a".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn lists_every_page_of_the_channels_playlists() {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = seen.clone();
        let base = serve(Arc::new(move |_m, path, head, _b| {
            log.lock().unwrap().push(path.to_string());
            assert!(head.to_lowercase().contains("authorization: bearer tok"));
            if path.contains("pageToken=P2") {
                Reply::new(
                    200,
                    json!({"items": [{"id": "PL2", "snippet": {"title": "Sains"},
                        "status": {"privacyStatus": "public"}, "contentDetails": {"itemCount": 4}}]})
                    .to_string(),
                )
            } else {
                Reply::new(
                    200,
                    json!({"nextPageToken": "P2", "items": [
                        {"id": "PL1", "snippet": {"title": "Fisika"},
                         "status": {"privacyStatus": "unlisted"}, "contentDetails": {"itemCount": 2}},
                        {"id": "bad id", "snippet": {"title": "x"}}]})
                    .to_string(),
                )
            }
        }));
        let found = list_with(&endpoints(&base), "TOK").unwrap();
        assert_eq!(
            found,
            vec![
                Playlist {
                    id: "PL1".into(),
                    title: "Fisika".into(),
                    privacy: "unlisted".into(),
                    count: 2
                },
                Playlist {
                    id: "PL2".into(),
                    title: "Sains".into(),
                    privacy: "public".into(),
                    count: 4
                },
            ]
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].contains("mine=true"));
    }

    #[test]
    fn missing_permission_is_explained() {
        let base = serve(Arc::new(|_m, _p, _h, _b| {
            Reply::new(
                403,
                json!({"error": {"errors": [{"reason": "insufficientPermissions"}]}}).to_string(),
            )
        }));
        let err = list_with(&endpoints(&base), "TOK").unwrap_err();
        assert!(err.contains("hubungkan channel YouTube lagi"), "{err}");
    }

    #[test]
    fn adds_the_video_only_where_it_is_missing_and_notes_failures() {
        let inserted = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = inserted.clone();
        let base = serve(Arc::new(move |method, path, _h, body| {
            if method == "GET" {
                // PLold already has the video.
                let items = if path.contains("playlistId=PLold") {
                    json!([{"id": "x"}])
                } else {
                    json!([])
                };
                return Reply::new(200, json!({ "items": items }).to_string());
            }
            let body: Value = serde_json::from_slice(body).unwrap();
            let playlist = body["snippet"]["playlistId"].as_str().unwrap().to_string();
            assert_eq!(body["snippet"]["resourceId"]["videoId"], "VID");
            assert_eq!(body["snippet"]["resourceId"]["kind"], "youtube#video");
            if playlist == "PLgone" {
                return Reply::new(
                    404,
                    json!({"error": {"errors": [{"reason": "playlistNotFound"}]}}).to_string(),
                );
            }
            log.lock().unwrap().push(playlist);
            Reply::new(200, "{}")
        }));
        let ep = endpoints(&base);
        let ids = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        assert_eq!(
            add_video(&ep, "TOK", "VID", &ids(&["PLnew", "PLold"])),
            None
        );
        assert_eq!(*inserted.lock().unwrap(), vec!["PLnew".to_string()]);

        let note = add_video(&ep, "TOK", "VID", &ids(&["PLgone", "PLnew"])).unwrap();
        assert!(note.starts_with("1 dari 2 playlist"), "{note}");
        assert!(note.contains("tidak ditemukan"), "{note}");
        assert_eq!(add_video(&ep, "TOK", "VID", &[]), None);
    }
}
