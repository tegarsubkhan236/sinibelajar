//! LottieFiles through its official MCP server (https://mcp.lottiefiles.com/mcp).
//!
//! The user signs in with their own LottieFiles account (OAuth 2.1 with PKCE and a loopback
//! redirect, like the YouTube login); there is no API key. The app then sends exactly one
//! read-only GraphQL document, [`SEARCH_DOCUMENT`], through the server's `graphql_execute`
//! tool, and downloads the Lottie JSON of a hit from a LottieFiles host. It never sends a
//! mutation and never uses LottieFiles' undocumented public endpoint or scrapes its site.
//!
//! The search document and the tool's argument names are not documented by LottieFiles
//! yet; they must be confirmed once with a real account (plan, Task 1) and adjusted here.

use crate::lottie_auto::{Hit, NOT_CONNECTED, Source, UNREACHABLE};
use crate::youtube::{new_pkce, random_state};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const MCP_URL: &str = "https://mcp.lottiefiles.com/mcp";
pub const SCOPE: &str = "mcp:full";
const PROTOCOL_VERSION: &str = "2025-06-18";
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const STATE_FILE: &str = "lottiefiles.json";
const MAX_RETRY_AFTER_SECS: u64 = 30;

/// The tool the server offers for GraphQL, and its argument names.
pub const GRAPHQL_TOOL: &str = "graphql_execute";
pub const QUERY_ARGUMENT: &str = "query";
pub const VARIABLES_ARGUMENT: &str = "variables";

/// The only GraphQL document the app sends: a search of the free public library.
pub const SEARCH_DOCUMENT: &str = "query SiniBelajarSearch($query: String!, $first: Int!) { \
searchPublicAnimations(query: $query, first: $first) { edges { node { id name jsonUrl url createdBy { username } } } } }";

/// Hosts a Lottie file may be downloaded from (LottieFiles' own file hosts).
const DOWNLOAD_HOSTS: [&str; 2] = ["lottiefiles.com", "lottie.host"];

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub mcp: String,
    /// Exact hosts (or parent domains) a download may come from.
    pub download_hosts: Vec<String>,
    /// Tests run against a local http server; the app only uses https.
    pub allow_http: bool,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            mcp: MCP_URL.to_string(),
            download_hosts: DOWNLOAD_HOSTS.iter().map(|h| h.to_string()).collect(),
            allow_http: false,
        }
    }
}

/// What the login leaves behind. The refresh token goes to the Credential Manager;
/// the rest, which is not secret, to `lottiefiles.json`.
#[derive(Debug, Clone)]
pub struct Linked {
    pub refresh_token: String,
    pub state: SavedState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedState {
    pub client_id: String,
    pub token_endpoint: String,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

fn unreachable(e: impl std::fmt::Display) -> String {
    format!("{UNREACHABLE}: {e}")
}

fn origin(url: &str) -> Result<String, String> {
    let u = url::Url::parse(url).map_err(|_| "Alamat LottieFiles tidak valid.".to_string())?;
    Ok(u.origin().ascii_serialization())
}

fn get_json(url: &str) -> Result<Value, String> {
    let mut response = agent().get(url).call().map_err(unreachable)?;
    if response.status().as_u16() != 200 {
        return Err(format!("{UNREACHABLE}: kode {}", response.status().as_u16()));
    }
    response.body_mut().read_json().map_err(unreachable)
}

/// Where to sign in: the protected-resource metadata names the authorization server,
/// whose own metadata names the endpoints (RFC 9728, RFC 8414).
#[derive(Debug, Clone, PartialEq)]
pub struct AuthServer {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
}

pub fn discover(ep: &Endpoints) -> Result<AuthServer, String> {
    let base = origin(&ep.mcp)?;
    let resource = get_json(&format!("{base}/.well-known/oauth-protected-resource"))?;
    let issuer = resource["authorization_servers"][0]
        .as_str()
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or(base);
    let meta = get_json(&format!("{issuer}/.well-known/oauth-authorization-server"))?;
    let field = |k: &str| meta[k].as_str().map(str::to_string);
    Ok(AuthServer {
        authorization_endpoint: field("authorization_endpoint")
            .ok_or("LottieFiles tidak memberi alamat login.".to_string())?,
        token_endpoint: field("token_endpoint")
            .ok_or("LottieFiles tidak memberi alamat token.".to_string())?,
        registration_endpoint: field("registration_endpoint"),
    })
}

/// Registers this copy of the app as a public client for one redirect address (RFC 7591).
fn register(endpoint: &str, redirect: &str) -> Result<String, String> {
    let mut response = agent()
        .post(endpoint)
        .send_json(json!({
            "client_name": "SiniBelajar",
            "redirect_uris": [redirect],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
            "scope": SCOPE,
        }))
        .map_err(unreachable)?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status != 200 && status != 201 {
        return Err(format!("LottieFiles menolak pendaftaran aplikasi (kode {status})."));
    }
    body["client_id"]
        .as_str()
        .map(str::to_string)
        .ok_or("LottieFiles tidak memberi client id.".to_string())
}

struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
}

fn token_request(endpoint: &str, form: &[(&str, &str)]) -> Result<Tokens, String> {
    let mut response = agent()
        .post(endpoint)
        .send_form(form.iter().copied())
        .map_err(unreachable)?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status != 200 {
        return Err(match body["error"].as_str() {
            Some("invalid_grant") => format!("{NOT_CONNECTED}: izin kedaluwarsa atau dicabut. Hubungkan lagi."),
            Some(other) => format!("LottieFiles menolak login ({other})."),
            None => format!("LottieFiles mengembalikan kode {status}."),
        });
    }
    Ok(Tokens {
        access_token: body["access_token"]
            .as_str()
            .ok_or("LottieFiles tidak memberi token akses.".to_string())?
            .to_string(),
        refresh_token: body["refresh_token"].as_str().map(str::to_string),
    })
}

/// The whole login: register, open the consent page, wait for the loopback redirect,
/// trade the code for tokens.
pub fn connect(
    ep: &Endpoints,
    cancel: &AtomicBool,
    timeout: Duration,
    open_url: impl FnOnce(&str) -> Result<(), String>,
) -> Result<Linked, String> {
    let server = discover(ep)?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Gagal membuka penerima login di komputer ini: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Gagal membaca alamat penerima login: {e}"))?
        .port();
    let redirect = format!("http://127.0.0.1:{port}");
    let registration = server
        .registration_endpoint
        .as_deref()
        .ok_or("LottieFiles tidak mengizinkan aplikasi mendaftar sendiri.".to_string())?;
    let client_id = register(registration, &redirect)?;
    let pkce = new_pkce();
    let state = random_state();

    let mut url = url::Url::parse(&server.authorization_endpoint)
        .map_err(|_| "Alamat login LottieFiles tidak valid.".to_string())?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &redirect)
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", &pkce.challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("resource", &ep.mcp);
    open_url(url.as_str())?;
    let code = crate::youtube::wait_for_code(
        &listener,
        &state,
        cancel,
        timeout,
        "LottieFiles",
        "LottieFiles terhubung",
    )?;
    drop(listener);

    let tokens = token_request(
        &server.token_endpoint,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("client_id", &client_id),
            ("code_verifier", &pkce.verifier),
            ("resource", &ep.mcp),
        ],
    )?;
    let refresh_token = tokens
        .refresh_token
        .ok_or("LottieFiles tidak memberi izin berkelanjutan. Coba hubungkan lagi.".to_string())?;
    Ok(Linked {
        refresh_token,
        state: SavedState { client_id, token_endpoint: server.token_endpoint },
    })
}

/// A signed-in MCP session. Requests go one at a time.
pub struct Session {
    ep: Endpoints,
    saved: SavedState,
    access_token: String,
    refresh_token: String,
    session_id: Option<String>,
    next_id: u64,
    /// Called with each new refresh token the server rotates in.
    on_rotate: Box<dyn FnMut(&str)>,
}

/// The JSON-RPC answer with `id`, from a JSON body or from the `data:` lines of an SSE stream.
pub fn parse_rpc(body: &str, id: u64) -> Option<Value> {
    let matches = |v: &Value| v["id"].as_u64() == Some(id);
    if let Ok(v) = serde_json::from_str::<Value>(body.trim()) {
        return matches(&v).then_some(v);
    }
    body.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
        .find(matches)
}

/// The GraphQL answer inside a `tools/call` result (structured content or a JSON text part).
fn tool_payload(result: &Value) -> Result<Value, String> {
    if result["isError"].as_bool().unwrap_or(false) {
        let text = result["content"][0]["text"].as_str().unwrap_or("kesalahan");
        return Err(format!("LottieFiles menolak pencarian: {text}"));
    }
    if let Some(v) = result.get("structuredContent").filter(|v| !v.is_null()) {
        return Ok(v.clone());
    }
    result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str())
        .find_map(|t| serde_json::from_str::<Value>(t).ok())
        .ok_or("Jawaban pencarian LottieFiles tidak terbaca.".to_string())
}

/// Hits from the GraphQL answer; entries without a file address are left out.
pub fn parse_hits(payload: &Value) -> Vec<Hit> {
    let data = if payload.get("data").is_some() { &payload["data"] } else { payload };
    data["searchPublicAnimations"]["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|edge| {
            let n = &edge["node"];
            let id = match &n["id"] {
                Value::String(s) => s.clone(),
                Value::Number(x) => x.to_string(),
                _ => return None,
            };
            Some(Hit {
                source_id: id,
                name: n["name"].as_str().unwrap_or("Animasi LottieFiles").to_string(),
                json_url: n["jsonUrl"].as_str().filter(|u| !u.is_empty())?.to_string(),
                page_url: n["url"].as_str().unwrap_or("").to_string(),
                author: n["createdBy"]["username"].as_str().unwrap_or("").to_string(),
            })
        })
        .collect()
}

fn host_allowed(ep: &Endpoints, url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    let scheme_ok = u.scheme() == "https" || (ep.allow_http && u.scheme() == "http");
    let host = u.host_str().unwrap_or("").to_lowercase();
    scheme_ok
        && ep
            .download_hosts
            .iter()
            .any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

impl Session {
    /// Trades the refresh token for an access token and starts an MCP session.
    pub fn open(
        ep: Endpoints,
        saved: SavedState,
        refresh_token: &str,
        on_rotate: Box<dyn FnMut(&str)>,
    ) -> Result<Session, String> {
        let mut s = Session {
            ep,
            saved,
            access_token: String::new(),
            refresh_token: refresh_token.to_string(),
            session_id: None,
            next_id: 0,
            on_rotate,
        };
        s.refresh()?;
        s.initialize()?;
        Ok(s)
    }

    fn refresh(&mut self) -> Result<(), String> {
        let tokens = token_request(
            &self.saved.token_endpoint,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &self.refresh_token),
                ("client_id", &self.saved.client_id),
                ("resource", &self.ep.mcp),
            ],
        )
        .map_err(|e| {
            if e.starts_with(UNREACHABLE) {
                e
            } else {
                format!("{NOT_CONNECTED}: {e}")
            }
        })?;
        self.access_token = tokens.access_token;
        if let Some(rotated) = tokens.refresh_token.filter(|t| *t != self.refresh_token) {
            (self.on_rotate)(&rotated);
            self.refresh_token = rotated;
        }
        Ok(())
    }

    /// One POST to the MCP endpoint. Returns the status and the body.
    fn post(&mut self, message: &Value) -> Result<(u16, String, Option<u64>), String> {
        let mut req = agent()
            .post(&self.ep.mcp)
            .header("Accept", "application/json, text/event-stream")
            .header("Authorization", format!("Bearer {}", self.access_token))
            .header("MCP-Protocol-Version", PROTOCOL_VERSION);
        if let Some(sid) = &self.session_id {
            req = req.header("Mcp-Session-Id", sid);
        }
        let mut response = req.send_json(message).map_err(unreachable)?;
        let status = response.status().as_u16();
        if let Some(sid) = response.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            self.session_id = Some(sid.to_string());
        }
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let body = response.body_mut().read_to_string().unwrap_or_default();
        Ok((status, body, retry_after))
    }

    /// Sends a request and returns its `result`; refreshes once on 401, waits once on 429.
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut refreshed = false;
        let mut waited = false;
        loop {
            let (status, body, retry_after) = self.post(&message)?;
            match status {
                200 => {
                    let reply = parse_rpc(&body, id)
                        .ok_or("Jawaban LottieFiles tidak terbaca.".to_string())?;
                    if let Some(err) = reply.get("error") {
                        let text = err["message"].as_str().unwrap_or("kesalahan");
                        return Err(format!("LottieFiles menolak permintaan: {text}"));
                    }
                    return Ok(reply["result"].clone());
                }
                401 if !refreshed => {
                    refreshed = true;
                    self.refresh()?;
                }
                401 | 403 => return Err(format!("{NOT_CONNECTED}: izin ditolak. Hubungkan lagi.")),
                429 if !waited => {
                    waited = true;
                    let secs = retry_after.unwrap_or(2).min(MAX_RETRY_AFTER_SECS);
                    std::thread::sleep(Duration::from_secs(secs));
                }
                429 => return Err(format!("{UNREACHABLE}: terlalu banyak permintaan, coba lagi nanti.")),
                404 if self.session_id.is_some() && method != "initialize" => {
                    // The server ended an idle session: start a new one and send again.
                    self.session_id = None;
                    self.initialize()?;
                }
                other => return Err(format!("{UNREACHABLE}: kode {other}")),
            }
        }
    }

    fn initialize(&mut self) -> Result<(), String> {
        self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "SiniBelajar", "version": env!("CARGO_PKG_VERSION")},
            }),
        )?;
        // A notification has no answer worth reading.
        self.post(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(())
    }
}

impl Source for Session {
    fn search(&mut self, query: &str, first: u32) -> Result<Vec<Hit>, String> {
        let mut arguments = serde_json::Map::new();
        arguments.insert(QUERY_ARGUMENT.to_string(), json!(SEARCH_DOCUMENT));
        arguments.insert(
            VARIABLES_ARGUMENT.to_string(),
            json!({"query": query, "first": first}),
        );
        let result = self.request(
            "tools/call",
            json!({"name": GRAPHQL_TOOL, "arguments": Value::Object(arguments)}),
        )?;
        Ok(parse_hits(&tool_payload(&result)?))
    }

    fn download(&mut self, hit: &Hit) -> Result<Vec<u8>, String> {
        download(&self.ep, hit)
    }
}

/// Downloads a hit's Lottie JSON from a LottieFiles host, at most 3 MB.
pub fn download(ep: &Endpoints, hit: &Hit) -> Result<Vec<u8>, String> {
    if !host_allowed(ep, &hit.json_url) {
        return Err("Alamat file bukan dari LottieFiles.".to_string());
    }
    let mut response = agent().get(&hit.json_url).call().map_err(unreachable)?;
    if response.status().as_u16() != 200 {
        return Err(format!("File LottieFiles tidak bisa diunduh (kode {}).", response.status().as_u16()));
    }
    let kind = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if kind.contains("html") {
        return Err("LottieFiles mengirim halaman web, bukan file Lottie.".to_string());
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(crate::lottie::MAX_BYTES as u64 + 1)
        .read_to_vec()
        .map_err(|_| "File LottieFiles terlalu besar atau terputus.".to_string())?;
    // A page served under the wrong type still starts with a tag.
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<') {
        return Err("LottieFiles mengirim halaman web, bukan file Lottie.".to_string());
    }
    Ok(bytes)
}

// ---- what is kept between runs ----

pub fn load_state(app_dir: &Path) -> Option<SavedState> {
    crate::store::Store::read_json(&app_dir.join(STATE_FILE)).ok()
}

pub fn save_state(app_dir: &Path, state: &SavedState) -> Result<(), String> {
    crate::store::Store::write_json(&app_dir.join(STATE_FILE), state)
}

pub fn forget_state(app_dir: &Path) {
    let _ = std::fs::remove_file(app_dir.join(STATE_FILE));
}

pub fn is_connected(app_dir: &Path) -> bool {
    load_state(app_dir).is_some()
        && crate::secrets::get_lottiefiles_refresh_token()
            .ok()
            .flatten()
            .is_some()
}

/// The connection the video step uses, or why there is none.
pub fn open_session(app_dir: &Path) -> Result<Box<dyn Source>, String> {
    let state = load_state(app_dir).ok_or(NOT_CONNECTED.to_string())?;
    let token = crate::secrets::get_lottiefiles_refresh_token()
        .ok()
        .flatten()
        .ok_or(NOT_CONNECTED.to_string())?;
    let session = Session::open(
        Endpoints::default(),
        state,
        &token,
        Box::new(|rotated| {
            let _ = crate::secrets::set_lottiefiles_refresh_token(rotated);
        }),
    )?;
    Ok(Box::new(session))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Reply, serve};
    use std::sync::{Arc, Mutex};

    const TOKEN: &str = "rahasia-akses-123";
    const REFRESH: &str = "rahasia-refresh-456";

    #[derive(Default)]
    struct Seen {
        mcp_bodies: Vec<Value>,
        token_forms: Vec<String>,
        auth_headers: Vec<String>,
        posts: u32,
    }

    /// A fake LottieFiles: OAuth metadata, a token endpoint and an MCP endpoint.
    /// `mcp_status` decides the status of the n-th MCP POST (1-based) before it is served.
    fn fake(
        mcp_status: impl Fn(u32) -> u16 + Send + Sync + 'static,
        sse: bool,
        hits: Value,
    ) -> (String, Arc<Mutex<Seen>>) {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let s = seen.clone();
        let base = Arc::new(Mutex::new(String::new()));
        let b = base.clone();
        let url = serve(Arc::new(move |method, path, head, body| {
            let base = b.lock().unwrap().clone();
            let text = String::from_utf8_lossy(body).to_string();
            match (method, path) {
                ("GET", "/.well-known/oauth-protected-resource") => {
                    Reply::new(200, json!({"authorization_servers": [format!("{base}/auth")]}).to_string())
                }
                ("GET", "/auth/.well-known/oauth-authorization-server") => Reply::new(
                    200,
                    json!({
                        "authorization_endpoint": format!("{base}/auth/authorize"),
                        "token_endpoint": format!("{base}/auth/token"),
                        "registration_endpoint": format!("{base}/auth/register"),
                    })
                    .to_string(),
                ),
                ("POST", "/auth/register") => Reply::new(201, json!({"client_id": "klien-1"}).to_string()),
                ("POST", "/auth/token") => {
                    s.lock().unwrap().token_forms.push(text.clone());
                    if text.contains("refresh_token=bad") {
                        return Reply::new(400, json!({"error": "invalid_grant"}).to_string());
                    }
                    Reply::new(200, json!({"access_token": TOKEN, "refresh_token": "putaran-baru"}).to_string())
                }
                ("POST", "/mcp") => {
                    let mut g = s.lock().unwrap();
                    g.posts += 1;
                    let n = g.posts;
                    let auth = head
                        .lines()
                        .find(|l| l.to_lowercase().starts_with("authorization:"))
                        .unwrap_or("")
                        .to_string();
                    g.auth_headers.push(auth);
                    let msg: Value = serde_json::from_str(&text).unwrap();
                    g.mcp_bodies.push(msg.clone());
                    drop(g);
                    let status = mcp_status(n);
                    if status != 200 {
                        return Reply::new(status, "{}").header("Retry-After", "0");
                    }
                    let Some(id) = msg["id"].as_u64() else {
                        return Reply::new(202, "");
                    };
                    let result = if msg["method"] == "initialize" {
                        json!({"protocolVersion": PROTOCOL_VERSION, "capabilities": {}, "serverInfo": {"name": "fake"}})
                    } else {
                        json!({"content": [{"type": "text", "text": json!({"data": {"searchPublicAnimations": {"edges": hits}}}).to_string()}]})
                    };
                    let reply = json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string();
                    let body = if sse { format!("event: message\ndata: {reply}\n\n") } else { reply };
                    Reply::new(200, body).header("Mcp-Session-Id", "sesi-1")
                }
                ("GET", p) if p.starts_with("/files/") => {
                    if p.ends_with("big.json") {
                        return Reply::new(200, "x".repeat(crate::lottie::MAX_BYTES + 10));
                    }
                    if p.ends_with("page.json") {
                        return Reply::new(200, "<html></html>").header("Content-Type", "text/html");
                    }
                    Reply::new(200, r#"{"v":"5","fr":30,"ip":0,"op":30,"w":10,"h":10,"layers":[]}"#)
                }
                _ => Reply::new(404, "{}"),
            }
        }));
        *base.lock().unwrap() = url.clone();
        (url, seen)
    }

    fn endpoints(base: &str) -> Endpoints {
        Endpoints {
            mcp: format!("{base}/mcp"),
            download_hosts: vec!["127.0.0.1".to_string()],
            allow_http: true,
        }
    }

    fn saved(base: &str) -> SavedState {
        SavedState { client_id: "klien-1".into(), token_endpoint: format!("{base}/auth/token") }
    }

    fn edges() -> Value {
        json!([
            {"node": {"id": 11, "name": "Kucing", "jsonUrl": "https://lottie.host/a.json", "url": "https://lottiefiles.com/free-animation/kucing", "createdBy": {"username": "ani"}}},
            {"node": {"id": "x", "name": "Tanpa file", "jsonUrl": ""}}
        ])
    }

    fn open(base: &str) -> Session {
        Session::open(endpoints(base), saved(base), REFRESH, Box::new(|_| {})).unwrap()
    }

    #[test]
    fn every_mcp_request_is_initialize_initialized_or_the_fixed_search() {
        let (base, seen) = fake(|_| 200, false, edges());
        let mut s = open(&base);
        let hits = s.search("cat", 8).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source_id, "11");
        assert_eq!(hits[0].author, "ani");
        let seen = seen.lock().unwrap();
        let methods: Vec<&str> = seen.mcp_bodies.iter().map(|b| b["method"].as_str().unwrap()).collect();
        assert_eq!(methods, vec!["initialize", "notifications/initialized", "tools/call"]);
        let call = &seen.mcp_bodies[2]["params"];
        assert_eq!(call["name"], GRAPHQL_TOOL);
        assert_eq!(call["arguments"][QUERY_ARGUMENT], SEARCH_DOCUMENT);
        assert_eq!(call["arguments"][VARIABLES_ARGUMENT], json!({"query": "cat", "first": 8}));
        assert!(!SEARCH_DOCUMENT.contains("mutation"));
        assert!(seen.auth_headers.iter().all(|h| h.ends_with(TOKEN)));
    }

    #[test]
    fn search_answers_in_sse_are_read_too() {
        let (base, _) = fake(|_| 200, true, edges());
        assert_eq!(open(&base).search("cat", 8).unwrap().len(), 1);
    }

    #[test]
    fn a_401_refreshes_once_then_reports_not_connected() {
        // POSTs 1-2 are initialize; 3 is the search (401), 4 the retry after refresh.
        let (base, seen) = fake(|n| if n == 3 { 401 } else { 200 }, false, edges());
        let rotated = Arc::new(Mutex::new(Vec::new()));
        let r = rotated.clone();
        let mut s = Session::open(endpoints(&base), saved(&base), REFRESH, Box::new(move |t| r.lock().unwrap().push(t.to_string()))).unwrap();
        assert_eq!(s.search("cat", 8).unwrap().len(), 1);
        assert_eq!(seen.lock().unwrap().token_forms.len(), 2, "one refresh to open, one after the 401");
        assert_eq!(*rotated.lock().unwrap(), vec!["putaran-baru".to_string()]);

        let (base, _) = fake(|n| if n >= 3 { 401 } else { 200 }, false, edges());
        let err = open(&base).search("cat", 8).unwrap_err();
        assert!(err.starts_with(NOT_CONNECTED), "{err}");
    }

    #[test]
    fn a_revoked_refresh_token_is_not_connected() {
        let (base, _) = fake(|_| 200, false, edges());
        let err = Session::open(endpoints(&base), saved(&base), "bad", Box::new(|_| {})).err().unwrap();
        assert!(err.starts_with(NOT_CONNECTED), "{err}");
    }

    #[test]
    fn a_429_waits_once_then_gives_up() {
        let (base, seen) = fake(|n| if n == 3 { 429 } else { 200 }, false, edges());
        assert!(open(&base).search("cat", 8).is_ok());
        assert_eq!(seen.lock().unwrap().posts, 4);
        let (base, _) = fake(|n| if n >= 3 { 429 } else { 200 }, false, edges());
        assert!(open(&base).search("cat", 8).unwrap_err().starts_with(UNREACHABLE));
    }

    #[test]
    fn no_server_is_unreachable() {
        let ep = Endpoints { mcp: "http://127.0.0.1:9/mcp".into(), download_hosts: vec![], allow_http: true };
        let err = Session::open(ep.clone(), SavedState { client_id: "c".into(), token_endpoint: "http://127.0.0.1:9/token".into() }, REFRESH, Box::new(|_| {})).err().unwrap();
        assert!(err.starts_with(UNREACHABLE), "{err}");
    }

    #[test]
    fn download_takes_only_lottiefiles_hosts_small_json_files() {
        let (base, _) = fake(|_| 200, false, edges());
        let ep = endpoints(&base);
        let hit = |file: &str| Hit {
            source_id: "1".into(),
            name: "n".into(),
            json_url: format!("{base}/files/{file}"),
            page_url: String::new(),
            author: String::new(),
        };
        assert!(download(&ep, &hit("ok.json")).is_ok());
        assert!(download(&ep, &hit("big.json")).unwrap_err().contains("besar"));
        assert!(download(&ep, &hit("page.json")).unwrap_err().contains("halaman web"));
        let mut other = hit("ok.json");
        other.json_url = "https://evil.example/a.json".into();
        assert!(download(&ep, &other).unwrap_err().contains("bukan dari LottieFiles"));
        let real = Endpoints::default();
        assert!(host_allowed(&real, "https://assets5.lottiefiles.com/a.json"));
        assert!(host_allowed(&real, "https://lottie.host/a/b.json"));
        assert!(!host_allowed(&real, "http://lottie.host/a.json"));
        assert!(!host_allowed(&real, "https://lottiefiles.com.evil.example/a.json"));
    }

    #[test]
    fn errors_never_contain_tokens() {
        let (base, _) = fake(|n| if n >= 3 { 500 } else { 200 }, false, edges());
        let err = open(&base).search("cat", 8).unwrap_err();
        assert!(!err.contains(TOKEN) && !err.contains(REFRESH), "{err}");
    }

    #[test]
    fn login_registers_the_app_and_trades_the_code_with_pkce() {
        let (base, seen) = fake(|_| 200, false, edges());
        let linked = connect(&endpoints(&base), &AtomicBool::new(false), Duration::from_secs(10), |url| {
            let u = url::Url::parse(url).unwrap();
            let q: std::collections::HashMap<String, String> = u.query_pairs().into_owned().collect();
            assert_eq!(q["client_id"], "klien-1");
            assert_eq!(q["code_challenge_method"], "S256");
            assert_eq!(q["scope"], SCOPE);
            assert_eq!(q["resource"], format!("{base}/mcp"));
            let redirect = q["redirect_uri"].clone();
            let state = q["state"].clone();
            std::thread::spawn(move || {
                let _ = agent().get(&format!("{redirect}/?code=kode-1&state={state}")).call();
            });
            Ok(())
        })
        .unwrap();
        assert_eq!(linked.refresh_token, "putaran-baru");
        assert_eq!(linked.state, saved(&base));
        let forms = &seen.lock().unwrap().token_forms;
        assert!(forms[0].contains("code=kode-1") && forms[0].contains("code_verifier="));
    }

    /// By hand, after connecting LottieFiles in the app (plan Task 1):
    /// `SINIBELAJAR_APP_DIR=<folder of settings.json> cargo test live_lottiefiles -- --ignored`.
    /// Confirms the tool's argument names and the search document against the real server.
    #[test]
    #[ignore]
    fn live_lottiefiles_search_and_download() {
        let dir = std::path::PathBuf::from(std::env::var("SINIBELAJAR_APP_DIR").expect("SINIBELAJAR_APP_DIR"));
        let mut source = open_session(&dir).unwrap();
        let hits = source.search("plant", 3).unwrap();
        assert!(!hits.is_empty(), "no hits: check SEARCH_DOCUMENT and the argument names");
        let bytes = source.download(&hits[0]).unwrap();
        crate::lottie::check(&bytes).unwrap();
    }

    #[test]
    fn parse_rpc_picks_the_answer_with_the_id() {
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{}}\n";
        assert!(parse_rpc(sse, 7).is_some());
        assert!(parse_rpc(sse, 8).is_none());
        assert!(parse_rpc(r#"{"jsonrpc":"2.0","id":3,"result":1}"#, 3).is_some());
    }
}
