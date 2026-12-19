//! Connecting a YouTube channel: OAuth 2.0 for desktop apps (browser login, loopback redirect,
//! PKCE). Tokens and the client secret are never put in error messages or logs; callers keep
//! them in the Windows Credential Manager (`secrets`).

use crate::store::Store;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Upload videos, read the channel (name, statistics, playlists), and put videos into the
/// channel's playlists (`playlistItems.insert` needs `youtube.force-ssl`). A channel connected
/// before playlists were added lacks the last one and has to be connected again for them.
pub const SCOPES: [&str; 3] = [
    "https://www.googleapis.com/auth/youtube.upload",
    "https://www.googleapis.com/auth/youtube.readonly",
    "https://www.googleapis.com/auth/youtube.force-ssl",
];

/// How long the browser login may take before we give up.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub channels: String,
    /// `videos.list`, for the numbers of uploaded videos.
    pub videos: String,
    pub revoke: String,
    /// Start of a resumable video upload.
    pub upload: String,
    /// `thumbnails.set`, to give an uploaded video its picture.
    pub thumbnails: String,
    /// `playlists.list`, the channel's own playlists.
    pub playlists: String,
    /// `playlistItems.list` / `.insert`, to put a video into a playlist.
    pub playlist_items: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".to_string(),
            token: "https://oauth2.googleapis.com/token".to_string(),
            channels: "https://www.googleapis.com/youtube/v3/channels".to_string(),
            videos: "https://www.googleapis.com/youtube/v3/videos".to_string(),
            revoke: "https://oauth2.googleapis.com/revoke".to_string(),
            upload: "https://www.googleapis.com/upload/youtube/v3/videos".to_string(),
            thumbnails: "https://www.googleapis.com/upload/youtube/v3/thumbnails/set".to_string(),
            playlists: "https://www.googleapis.com/youtube/v3/playlists".to_string(),
            playlist_items: "https://www.googleapis.com/youtube/v3/playlistItems".to_string(),
        }
    }
}

/// The user's own OAuth client from Google Cloud Console.
#[derive(Debug, Clone)]
pub struct Client {
    pub id: String,
    pub secret: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// The scopes Google granted, space separated, when it says.
    pub scope: Option<String>,
}

impl Tokens {
    /// Whether the grant lets the app put videos into playlists. A grant from before playlists
    /// were added lacks it. When Google does not list the scopes, assume yes and let the call tell.
    pub fn can_fill_playlists(&self) -> bool {
        match &self.scope {
            None => true,
            Some(scope) => scope.split_whitespace().any(|s| {
                s == "https://www.googleapis.com/auth/youtube.force-ssl"
                    || s == "https://www.googleapis.com/auth/youtube"
            }),
        }
    }
}

/// Result of a successful login.
#[derive(Debug, Clone, PartialEq)]
pub struct Linked {
    pub refresh_token: String,
    pub channel: Channel,
}

// ---- PKCE and URLs ----

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

/// S256 challenge: base64url(sha256(verifier)) without padding (RFC 7636).
pub fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("the OS random generator is available");
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn new_pkce() -> Pkce {
    // 64 random bytes give an 86-character verifier (the RFC allows 43 to 128).
    let verifier = random_token(64);
    let challenge = challenge_for(&verifier);
    Pkce {
        verifier,
        challenge,
    }
}

pub fn random_state() -> String {
    random_token(24)
}

pub fn auth_url(
    ep: &Endpoints,
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
) -> String {
    let mut url = url::Url::parse(&ep.auth).expect("the auth endpoint is a valid URL");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", &SCOPES.join(" "))
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        // Without these Google may not return a refresh token.
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    url.to_string()
}

// ---- the loopback redirect ----

#[derive(Debug, PartialEq)]
enum Callback {
    Code(String),
    Failure(String),
    /// Something else (a favicon request, a stray probe): keep waiting.
    Ignore,
}

#[cfg(test)]
fn classify(request_line: &str, state: &str) -> Callback {
    classify_for(request_line, state, "Google")
}

/// `who` names the service whose consent page sent the browser back ("Google").
fn classify_for(request_line: &str, state: &str, who: &str) -> Callback {
    let target = request_line.split_whitespace().nth(1).unwrap_or("");
    let Ok(url) = url::Url::parse(&format!("http://127.0.0.1{target}")) else {
        return Callback::Ignore;
    };
    let get = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.to_string())
    };
    if let Some(error) = get("error") {
        return Callback::Failure(if error == "access_denied" {
            format!("Izin ditolak di halaman {who}. Hubungkan lagi dan pilih Izinkan.")
        } else {
            format!("{who} menolak login ({error}).")
        });
    }
    match get("code") {
        None => Callback::Ignore,
        Some(_) if get("state").as_deref() != Some(state) => {
            Callback::Failure("Login tidak cocok dengan permintaan awal. Coba lagi.".to_string())
        }
        Some(code) => Callback::Code(code),
    }
}

fn respond(stream: &mut TcpStream, status: &str, title: &str, text: &str) {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>SiniBelajar</title>\
         <body style=\"font-family:Segoe UI,sans-serif;max-width:32rem;margin:4rem auto\">\
         <h1>{title}</h1><p>{text}</p></body>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// Waits for the browser to come back to the loopback address.
fn wait_for_callback(
    listener: &TcpListener,
    state: &str,
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<String, String> {
    wait_for_code(listener, state, cancel, timeout, "Google", "Channel terhubung")
}

/// [`wait_for_callback`] for any service: `who` names it in messages, `done` titles the page
/// the browser shows once the code arrived.
pub(crate) fn wait_for_code(
    listener: &TcpListener,
    state: &str,
    cancel: &AtomicBool,
    timeout: Duration,
    who: &str,
    done: &str,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Gagal menyiapkan penerima login: {e}"))?;
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".to_string());
        }
        if started.elapsed() > timeout {
            return Err(format!("Waktu habis menunggu login {who}. Coba lagi."));
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(e) => return Err(format!("Gagal menerima login: {e}")),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = [0u8; 8192];
        let n = stream.read(&mut buf).unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]);
        let first_line = request.lines().next().unwrap_or("");
        match classify_for(first_line, state, who) {
            Callback::Code(code) => {
                respond(
                    &mut stream,
                    "200 OK",
                    done,
                    "Anda bisa menutup tab ini dan kembali ke SiniBelajar.",
                );
                return Ok(code);
            }
            Callback::Failure(message) => {
                respond(&mut stream, "400 Bad Request", "Login gagal", &message);
                return Err(message);
            }
            Callback::Ignore => respond(&mut stream, "404 Not Found", "Tidak ada", ""),
        }
    }
}

// ---- talking to Google ----

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

fn explain(body: &Value, status: u16) -> String {
    match body["error"].as_str() {
        Some("invalid_client") => {
            "Client ID atau Client secret salah. Periksa di Pengaturan.".to_string()
        }
        Some("invalid_grant") => {
            "Izin sudah kedaluwarsa atau dicabut. Hubungkan channel lagi.".to_string()
        }
        Some("access_denied") => "Izin ditolak oleh Google.".to_string(),
        Some(other) => match body["error_description"].as_str() {
            Some(text) => format!("Google menolak: {text}"),
            None => format!("Google menolak permintaan ({other})."),
        },
        None => format!("Google mengembalikan kode {status}."),
    }
}

pub fn parse_tokens(body: &Value) -> Result<Tokens, String> {
    let access_token = body["access_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .ok_or("Balasan token dari Google tidak lengkap.")?;
    Ok(Tokens {
        access_token: access_token.to_string(),
        refresh_token: body["refresh_token"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(str::to_string),
        scope: body["scope"].as_str().map(str::to_string),
    })
}

pub fn parse_channel(body: &Value) -> Result<Channel, String> {
    let item = body["items"]
        .as_array()
        .and_then(|items| items.first())
        .ok_or("Akun Google ini belum punya channel YouTube. Buat channel dulu di youtube.com.")?;
    let id = item["id"].as_str().ok_or("Data channel tidak lengkap.")?;
    Ok(Channel {
        id: id.to_string(),
        title: item["snippet"]["title"]
            .as_str()
            .unwrap_or("Channel tanpa nama")
            .to_string(),
    })
}

fn token_request(ep: &Endpoints, form: &[(&str, &str)]) -> Result<Tokens, String> {
    let mut response = agent()
        .post(&ep.token)
        .send_form(form.iter().copied())
        .map_err(|e| format!("Tidak bisa terhubung ke Google: {e}"))?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status != 200 {
        return Err(explain(&body, status));
    }
    parse_tokens(&body)
}

pub fn fetch_channel(ep: &Endpoints, access_token: &str) -> Result<Channel, String> {
    let mut response = agent()
        .get(&ep.channels)
        .query("part", "snippet")
        .query("mine", "true")
        .header("Authorization", format!("Bearer {access_token}"))
        .call()
        .map_err(|e| format!("Tidak bisa terhubung ke YouTube: {e}"))?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status != 200 {
        return Err(match body["error"]["message"].as_str() {
            Some(message) => format!("YouTube menolak permintaan: {message}"),
            None => format!("YouTube mengembalikan kode {status}."),
        });
    }
    parse_channel(&body)
}

/// A fresh access token from the stored refresh token (they last about an hour).
pub fn access_token(
    ep: &Endpoints,
    client: &Client,
    refresh_token: &str,
) -> Result<String, String> {
    fresh_tokens(ep, client, refresh_token).map(|t| t.access_token)
}

/// Like [`access_token`], with the granted scopes.
pub fn fresh_tokens(
    ep: &Endpoints,
    client: &Client,
    refresh_token: &str,
) -> Result<Tokens, String> {
    token_request(
        ep,
        &[
            ("client_id", &client.id),
            ("client_secret", &client.secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ],
    )
}

/// Tells Google to forget the grant. Best effort: the caller removes its copy regardless.
pub fn revoke(ep: &Endpoints, token: &str) -> Result<(), String> {
    agent()
        .post(&ep.revoke)
        .send_form([("token", token)])
        .map(|_| ())
        .map_err(|e| format!("Tidak bisa menghubungi Google: {e}"))
}

/// The whole login: open the browser at Google's consent page, wait for the redirect to the
/// loopback address, trade the code for tokens and read the channel's name.
pub fn connect(
    ep: &Endpoints,
    client: &Client,
    cancel: &AtomicBool,
    timeout: Duration,
    open_url: impl FnOnce(&str) -> Result<(), String>,
) -> Result<Linked, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Gagal membuka penerima login di komputer ini: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Gagal membaca alamat penerima login: {e}"))?
        .port();
    let redirect = format!("http://127.0.0.1:{port}");
    let pkce = new_pkce();
    let state = random_state();

    open_url(&auth_url(
        ep,
        &client.id,
        &redirect,
        &pkce.challenge,
        &state,
    ))?;
    let code = wait_for_callback(&listener, &state, cancel, timeout)?;
    drop(listener);

    let tokens = token_request(
        ep,
        &[
            ("code", &code),
            ("client_id", &client.id),
            ("client_secret", &client.secret),
            ("redirect_uri", &redirect),
            ("grant_type", "authorization_code"),
            ("code_verifier", &pkce.verifier),
        ],
    )?;
    let refresh_token = tokens.refresh_token.ok_or(
        "Google tidak memberi izin berkelanjutan. Buka myaccount.google.com/permissions, \
         cabut akses aplikasi ini, lalu hubungkan lagi.",
    )?;
    let channel = fetch_channel(ep, &tokens.access_token)?;
    Ok(Linked {
        refresh_token,
        channel,
    })
}

// ---- the channel's name, remembered between runs ----

pub fn load_channel(path: &Path) -> Option<Channel> {
    Store::read_json(path).ok()
}

pub fn save_channel(path: &Path, channel: &Channel) -> Result<(), String> {
    Store::write_json(path, channel)
}

pub fn forget_channel(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    // ---- pure helpers ----

    #[test]
    fn challenge_matches_the_rfc_7636_example() {
        assert_eq!(
            challenge_for("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn verifier_is_long_url_safe_and_different_each_time() {
        let a = new_pkce();
        let b = new_pkce();
        assert!(
            (43..=128).contains(&a.verifier.len()),
            "{}",
            a.verifier.len()
        );
        assert!(
            a.verifier
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
        assert_ne!(a.verifier, b.verifier);
        assert_eq!(a.challenge, challenge_for(&a.verifier));
        assert_ne!(random_state(), random_state());
    }

    #[test]
    fn auth_url_asks_for_offline_access_with_pkce_and_all_scopes() {
        let url = auth_url(
            &Endpoints::default(),
            "abc.apps.googleusercontent.com",
            "http://127.0.0.1:5555",
            "CHAL",
            "STATE",
        );
        let parsed = url::Url::parse(&url).unwrap();
        let q: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(parsed.host_str(), Some("accounts.google.com"));
        assert_eq!(q["client_id"], "abc.apps.googleusercontent.com");
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:5555");
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["code_challenge"], "CHAL");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["state"], "STATE");
        assert_eq!(q["access_type"], "offline");
        assert_eq!(q["prompt"], "consent");
        assert!(q["scope"].contains("youtube.upload") && q["scope"].contains("youtube.readonly"));
        assert!(
            q["scope"].contains("youtube.force-ssl"),
            "playlists need it"
        );
    }

    #[test]
    fn classify_reads_code_error_and_noise() {
        assert_eq!(
            classify("GET /?code=4%2F0abc&state=S HTTP/1.1", "S"),
            Callback::Code("4/0abc".to_string())
        );
        assert!(matches!(
            classify("GET /?code=x&state=OTHER HTTP/1.1", "S"),
            Callback::Failure(m) if m.contains("tidak cocok")
        ));
        assert!(matches!(
            classify("GET /?error=access_denied&state=S HTTP/1.1", "S"),
            Callback::Failure(m) if m.contains("ditolak")
        ));
        assert_eq!(classify("GET /favicon.ico HTTP/1.1", "S"), Callback::Ignore);
        assert_eq!(classify("", "S"), Callback::Ignore);
    }

    #[test]
    fn parses_tokens_and_channel_answers() {
        let t =
            parse_tokens(&json!({"access_token": "a", "refresh_token": "r", "expires_in": 3599}))
                .unwrap();
        assert_eq!(t.refresh_token.as_deref(), Some("r"));
        assert_eq!(
            parse_tokens(&json!({"access_token": "a"}))
                .unwrap()
                .refresh_token,
            None
        );
        assert!(parse_tokens(&json!({"error": "x"})).is_err());

        let old = parse_tokens(&json!({"access_token": "a",
            "scope": "https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.readonly"}))
        .unwrap();
        assert!(!old.can_fill_playlists(), "a grant from before playlists");
        let new = parse_tokens(&json!({"access_token": "a",
            "scope": "https://www.googleapis.com/auth/youtube.readonly https://www.googleapis.com/auth/youtube.force-ssl"}))
        .unwrap();
        assert!(new.can_fill_playlists());
        assert!(parse_tokens(&json!({"access_token": "a"})).unwrap().can_fill_playlists());

        let c = parse_channel(
            &json!({"items": [{"id": "UC1", "snippet": {"title": "Belajar Bareng"}}]}),
        )
        .unwrap();
        assert_eq!(
            c,
            Channel {
                id: "UC1".to_string(),
                title: "Belajar Bareng".to_string()
            }
        );
        let err = parse_channel(&json!({"items": []})).unwrap_err();
        assert!(err.contains("belum punya channel"), "{err}");
        assert!(parse_channel(&json!({})).is_err());
    }

    #[test]
    fn google_errors_are_explained_in_plain_words() {
        assert!(explain(&json!({"error": "invalid_client"}), 401).contains("Client secret"));
        assert!(
            explain(&json!({"error": "invalid_grant"}), 400).contains("Hubungkan channel lagi")
        );
        assert!(
            explain(
                &json!({"error": "weird", "error_description": "kenapa"}),
                400
            )
            .contains("kenapa")
        );
        assert!(explain(&Value::Null, 500).contains("500"));
    }

    #[test]
    fn channel_name_round_trips_and_can_be_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("youtube.json");
        assert_eq!(load_channel(&path), None);
        let c = Channel {
            id: "UC1".to_string(),
            title: "T".to_string(),
        };
        save_channel(&path, &c).unwrap();
        assert_eq!(load_channel(&path), Some(c));
        forget_channel(&path);
        assert_eq!(load_channel(&path), None);
    }

    // ---- the whole login against a pretend Google ----

    type Handler = dyn Fn(&str, &str, &str, &str) -> (u16, String) + Send + Sync;

    /// Serves `handler(method, path_and_query, headers, body)` on a local port.
    fn pretend_google(handler: Arc<Handler>) -> String {
        crate::testserver::serve(Arc::new(move |method, path, head, body| {
            let (status, reply) = handler(method, path, head, &String::from_utf8_lossy(body));
            crate::testserver::Reply::new(status, reply)
        }))
    }

    fn form(body: &str) -> std::collections::HashMap<String, String> {
        url::form_urlencoded::parse(body.as_bytes())
            .into_owned()
            .collect()
    }

    fn client() -> Client {
        Client {
            id: "id.apps.googleusercontent.com".to_string(),
            secret: "geheim".to_string(),
        }
    }

    fn endpoints(base: &str) -> Endpoints {
        Endpoints {
            auth: format!("{base}/auth"),
            token: format!("{base}/token"),
            channels: format!("{base}/channels"),
            revoke: format!("{base}/revoke"),
            upload: format!("{base}/upload"),
            thumbnails: format!("{base}/thumbnails"),
            videos: format!("{base}/videos"),
            playlists: format!("{base}/playlists"),
            playlist_items: format!("{base}/playlistItems"),
        }
    }

    /// Plays the browser: opens the redirect with `query` appended, like Google would.
    fn browser(
        query: &'static str,
        seen_auth: Arc<Mutex<Option<url::Url>>>,
    ) -> impl FnOnce(&str) -> Result<(), String> {
        move |auth: &str| {
            let url = url::Url::parse(auth).unwrap();
            let redirect = url
                .query_pairs()
                .find(|(k, _)| k == "redirect_uri")
                .unwrap()
                .1
                .to_string();
            let state = url
                .query_pairs()
                .find(|(k, _)| k == "state")
                .unwrap()
                .1
                .to_string();
            *seen_auth.lock().unwrap() = Some(url);
            let target = query.replace("STATE", &state);
            std::thread::spawn(move || {
                let _ = ureq::get(&format!("{redirect}/?{target}")).call();
            });
            Ok(())
        }
    }

    /// A Google that checks the PKCE verifier and the client secret, like the real one.
    fn strict_google(seen_auth: Arc<Mutex<Option<url::Url>>>, with_refresh: bool) -> Arc<Handler> {
        Arc::new(move |method, path, head, body| {
            if method == "POST" && path == "/token" {
                let f = form(body);
                let auth = seen_auth
                    .lock()
                    .unwrap()
                    .clone()
                    .expect("the browser opened first");
                let challenge = auth
                    .query_pairs()
                    .find(|(k, _)| k == "code_challenge")
                    .unwrap()
                    .1
                    .to_string();
                let redirect = auth
                    .query_pairs()
                    .find(|(k, _)| k == "redirect_uri")
                    .unwrap()
                    .1
                    .to_string();
                if f["grant_type"] == "refresh_token" {
                    return if f["refresh_token"] == "R-TOKEN" && f["client_secret"] == "geheim" {
                        (200, json!({"access_token": "A-NEW"}).to_string())
                    } else {
                        (400, json!({"error": "invalid_grant"}).to_string())
                    };
                }
                let ok = f["code"] == "KODE-1"
                    && f["client_secret"] == "geheim"
                    && f["redirect_uri"] == redirect
                    && challenge_for(&f["code_verifier"]) == challenge;
                return if ok {
                    let mut reply = json!({"access_token": "A-TOKEN", "expires_in": 3599});
                    if with_refresh {
                        reply["refresh_token"] = json!("R-TOKEN");
                    }
                    (200, reply.to_string())
                } else {
                    (400, json!({"error": "invalid_grant"}).to_string())
                };
            }
            if method == "GET" && path.starts_with("/channels") {
                return if head.contains("Bearer A-TOKEN") && path.contains("mine=true") {
                    (
                        200,
                        json!({"items": [{"id": "UCabc", "snippet": {"title": "Belajar Bareng"}}]})
                            .to_string(),
                    )
                } else {
                    (
                        401,
                        json!({"error": {"message": "Invalid Credentials"}}).to_string(),
                    )
                };
            }
            if method == "POST" && path == "/revoke" {
                return (200, "{}".to_string());
            }
            (404, "{}".to_string())
        })
    }

    #[test]
    fn full_login_trades_the_code_with_pkce_and_finds_the_channel() {
        let seen = Arc::new(Mutex::new(None));
        let base = pretend_google(strict_google(seen.clone(), true));
        let linked = connect(
            &endpoints(&base),
            &client(),
            &AtomicBool::new(false),
            Duration::from_secs(20),
            browser("code=KODE-1&state=STATE", seen),
        )
        .unwrap();
        assert_eq!(linked.refresh_token, "R-TOKEN");
        assert_eq!(
            linked.channel,
            Channel {
                id: "UCabc".to_string(),
                title: "Belajar Bareng".to_string()
            }
        );
    }

    #[test]
    fn refresh_token_gives_a_new_access_token_and_revoked_one_is_explained() {
        let seen = Arc::new(Mutex::new(None));
        // The strict handler reads the auth URL, so run one login first.
        let base = pretend_google(strict_google(seen.clone(), true));
        let ep = endpoints(&base);
        connect(
            &ep,
            &client(),
            &AtomicBool::new(false),
            Duration::from_secs(20),
            browser("code=KODE-1&state=STATE", seen),
        )
        .unwrap();

        assert_eq!(access_token(&ep, &client(), "R-TOKEN").unwrap(), "A-NEW");
        let err = access_token(&ep, &client(), "SALAH").unwrap_err();
        assert!(err.contains("Hubungkan channel lagi"), "{err}");
        revoke(&ep, "R-TOKEN").unwrap();
    }

    #[test]
    fn denied_consent_is_reported_without_asking_google_for_tokens() {
        let seen = Arc::new(Mutex::new(None));
        let base = pretend_google(Arc::new(|_, _, _, _| panic!("no request may reach Google")));
        let err = connect(
            &endpoints(&base),
            &client(),
            &AtomicBool::new(false),
            Duration::from_secs(20),
            browser("error=access_denied&state=STATE", seen),
        )
        .unwrap_err();
        assert!(err.contains("ditolak"), "{err}");
    }

    #[test]
    fn answer_without_refresh_token_tells_the_user_what_to_do() {
        let seen = Arc::new(Mutex::new(None));
        let base = pretend_google(strict_google(seen.clone(), false));
        let err = connect(
            &endpoints(&base),
            &client(),
            &AtomicBool::new(false),
            Duration::from_secs(20),
            browser("code=KODE-1&state=STATE", seen),
        )
        .unwrap_err();
        assert!(err.contains("permissions"), "{err}");
    }

    #[test]
    fn wrong_client_secret_is_a_clear_error() {
        let seen = Arc::new(Mutex::new(None));
        let base = pretend_google(Arc::new(|_, _, _, _| {
            (401, json!({"error": "invalid_client"}).to_string())
        }));
        let err = connect(
            &endpoints(&base),
            &client(),
            &AtomicBool::new(false),
            Duration::from_secs(20),
            browser("code=KODE-1&state=STATE", seen),
        )
        .unwrap_err();
        assert!(err.contains("Client secret"), "{err}");
    }

    #[test]
    fn login_can_be_cancelled_and_times_out() {
        let ep = endpoints("http://127.0.0.1:9");
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let err =
            connect(&ep, &client(), &cancel, Duration::from_secs(20), |_| Ok(())).unwrap_err();
        canceller.join().unwrap();
        assert_eq!(err, "Dibatalkan");

        let err = connect(
            &ep,
            &client(),
            &AtomicBool::new(false),
            Duration::from_millis(300),
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(err.contains("Waktu habis"), "{err}");
    }

    #[test]
    fn a_browser_that_cannot_open_is_an_error_before_waiting() {
        let ep = endpoints("http://127.0.0.1:9");
        let err = connect(
            &ep,
            &client(),
            &AtomicBool::new(false),
            Duration::from_secs(20),
            |_| Err("tidak ada browser".to_string()),
        )
        .unwrap_err();
        assert_eq!(err, "tidak ada browser");
    }

    #[test]
    fn stray_requests_do_not_end_the_wait() {
        let seen = Arc::new(Mutex::new(None));
        let base = pretend_google(strict_google(seen.clone(), true));
        let seen2 = seen.clone();
        let linked = connect(
            &endpoints(&base),
            &client(),
            &AtomicBool::new(false),
            Duration::from_secs(20),
            move |auth| {
                let url = url::Url::parse(auth).unwrap();
                let redirect = url
                    .query_pairs()
                    .find(|(k, _)| k == "redirect_uri")
                    .unwrap()
                    .1
                    .to_string();
                let state = url
                    .query_pairs()
                    .find(|(k, _)| k == "state")
                    .unwrap()
                    .1
                    .to_string();
                *seen2.lock().unwrap() = Some(url);
                std::thread::spawn(move || {
                    let _ = ureq::get(&format!("{redirect}/favicon.ico")).call();
                    let _ = ureq::get(&format!("{redirect}/?code=KODE-1&state={state}")).call();
                });
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(linked.channel.title, "Belajar Bareng");
    }
}
