//! Tests for the authentication and for the methods that change data.
//!
//! The tests use a recording HTTP client, so they do not use the network. They check the
//! signature and the form that the client sends.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use async_trait::async_trait;
use lastfm_client::client::HttpClient;
use lastfm_client::url_builder::QueryParams;
use lastfm_client::{ConfigBuilder, LastFmClient, LastFmError, Scrobble};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::Arc;

/// What the client sent
#[derive(Debug, Clone)]
enum Request {
    Get(String),
    Post { url: String, form: QueryParams },
}

/// An HTTP client that records every request and answers with a fixed response.
#[derive(Debug)]
struct RecordingClient {
    response: Value,
    requests: Mutex<Vec<Request>>,
}

#[async_trait]
impl HttpClient for RecordingClient {
    async fn get(&self, url: &str) -> lastfm_client::Result<Value> {
        self.requests.lock().push(Request::Get(url.to_string()));
        Ok(self.response.clone())
    }

    async fn post(&self, url: &str, form: &QueryParams) -> lastfm_client::Result<Value> {
        self.requests.lock().push(Request::Post {
            url: url.to_string(),
            form: form.clone(),
        });
        Ok(self.response.clone())
    }
}

impl RecordingClient {
    fn only_request(&self) -> Request {
        let requests = self.requests.lock();
        assert_eq!(requests.len(), 1, "expected one request");
        requests[0].clone()
    }

    fn only_form(&self) -> QueryParams {
        match self.only_request() {
            Request::Post { form, .. } => form,
            Request::Get(url) => panic!("expected a POST request, got GET {url}"),
        }
    }
}

fn client_with(
    config: lastfm_client::ConfigBuilder,
    response: Value,
) -> (LastFmClient, Arc<RecordingClient>) {
    let http = Arc::new(RecordingClient {
        response,
        requests: Mutex::new(Vec::new()),
    });
    let client = LastFmClient::with_http(config.build().unwrap(), http.clone());
    (client, http)
}

/// A client that has the key, the secret and the session key
fn full_client(response: Value) -> (LastFmClient, Arc<RecordingClient>) {
    client_with(
        ConfigBuilder::new()
            .api_key("abc")
            .api_secret("secret")
            .session_key("123"),
        response,
    )
}

fn scrobble_response(accepted: u32, ignored: u32, items: &[Value]) -> Value {
    json!({
        "scrobbles": {
            "scrobble": items,
            "@attr": { "accepted": accepted, "ignored": ignored }
        }
    })
}

fn scrobble_item(artist: &str, track: &str, timestamp: u32, ignored_code: u32) -> Value {
    json!({
        "track": { "corrected": "0", "#text": track },
        "artist": { "corrected": "0", "#text": artist },
        "album": { "corrected": "0", "#text": "" },
        "albumArtist": { "corrected": "0", "#text": "" },
        "timestamp": timestamp.to_string(),
        "ignoredMessage": { "code": ignored_code.to_string(), "#text": "" }
    })
}

// ============================================================================
// Scrobble
// ============================================================================

#[tokio::test]
async fn test_scrobble_sends_a_signed_form() {
    let item = scrobble_item("Sigur Rós", "Hoppípolla", 1_700_000_000, 0);
    let (client, http) = full_client(scrobble_response(1, 0, &[item]));

    client
        .scrobble(Scrobble::new("Sigur Rós", "Hoppípolla", 1_700_000_000))
        .send()
        .await
        .unwrap();

    let Request::Post { url, form } = http.only_request() else {
        panic!("expected a POST request");
    };
    assert_eq!(url, "https://ws.audioscrobbler.com/2.0/");
    assert_eq!(form["method"], "track.scrobble");
    assert_eq!(form["api_key"], "abc");
    assert_eq!(form["sk"], "123");
    assert_eq!(form["artist[0]"], "Sigur Rós");
    assert_eq!(form["track[0]"], "Hoppípolla");
    assert_eq!(form["timestamp[0]"], "1700000000");
    assert_eq!(form["format"], "json");
    // The value comes from md5("api_keyabcartist[0]Sigur Rósmethodtrack.scrobblesk123timestamp[0]1700000000track[0]Hoppípollasecret") in Python
    assert_eq!(form["api_sig"], "41d88b7b3faf714ffbd859b37c22c055");
    // The secret never goes in the form
    assert!(!form.values().any(|value| value == "secret"));
}

#[tokio::test]
async fn test_scrobble_sends_the_optional_fields() {
    let item = scrobble_item("A", "T", 1_700_000_000, 0);
    let (client, http) = full_client(scrobble_response(1, 0, &[item]));

    client
        .scrobble(
            Scrobble::new("A", "T", 1_700_000_000)
                .album("Al")
                .album_artist("AA")
                .track_number(3)
                .duration(240)
                .mbid("mb")
                .chosen_by_user(false),
        )
        .send()
        .await
        .unwrap();

    let form = http.only_form();
    assert_eq!(form["album[0]"], "Al");
    assert_eq!(form["albumArtist[0]"], "AA");
    assert_eq!(form["trackNumber[0]"], "3");
    assert_eq!(form["duration[0]"], "240");
    assert_eq!(form["mbid[0]"], "mb");
    assert_eq!(form["chosenByUser[0]"], "0");
}

#[tokio::test]
async fn test_scrobble_batch_numbers_each_scrobble() {
    let items = [
        scrobble_item("A", "One", 1_700_000_000, 0),
        scrobble_item("B", "Two", 1_700_000_100, 3),
    ];
    let (client, http) = full_client(scrobble_response(1, 1, &items));

    let result = client
        .scrobble_batch([
            Scrobble::new("A", "One", 1_700_000_000),
            Scrobble::new("B", "Two", 1_700_000_100),
        ])
        .send()
        .await
        .unwrap();

    let form = http.only_form();
    assert_eq!(form["artist[0]"], "A");
    assert_eq!(form["track[1]"], "Two");
    assert_eq!(form["timestamp[1]"], "1700000100");

    assert_eq!(result.accepted, 1);
    assert_eq!(result.ignored, 1);
    assert_eq!(result.scrobbles.len(), 2);
    assert_eq!(result.scrobbles[0].artist, "A");
    assert_eq!(result.scrobbles[0].ignored, None);
    let ignored = result.scrobbles[1].ignored.clone().unwrap();
    assert_eq!(ignored.code, 3);
}

#[tokio::test]
async fn test_scrobble_accepts_a_single_object_in_the_response() {
    // Last.fm sends an object, not an array, when the request has one scrobble
    let response = json!({
        "scrobbles": {
            "scrobble": scrobble_item("A", "T", 1_700_000_000, 0),
            "@attr": { "accepted": "1", "ignored": "0" }
        }
    });
    let (client, _) = full_client(response);

    let result = client
        .scrobble(Scrobble::new("A", "T", 1_700_000_000))
        .send()
        .await
        .unwrap();

    assert_eq!(result.accepted, 1);
    assert_eq!(result.scrobbles.len(), 1);
    assert_eq!(result.scrobbles[0].timestamp, 1_700_000_000);
}

#[tokio::test]
async fn test_scrobble_rejects_an_empty_or_too_large_request() {
    let (client, http) = full_client(json!({}));

    let empty = client.scrobble_batch(Vec::new()).send().await.unwrap_err();
    assert!(matches!(empty, LastFmError::Config(_)));

    let many: Vec<Scrobble> = (0..51)
        .map(|i| Scrobble::new("A", "T", 1_700_000_000 + i))
        .collect();
    let too_many = client.scrobble_batch(many).send().await.unwrap_err();
    assert!(matches!(too_many, LastFmError::Config(_)));

    // 50 is the limit and is valid
    let fifty: Vec<Scrobble> = (0..50)
        .map(|i| Scrobble::new("A", "T", 1_700_000_000 + i))
        .collect();
    let _ = client.scrobble_batch(fifty).send().await;

    assert_eq!(
        http.requests.lock().len(),
        1,
        "only the request of 50 is sent"
    );
}

#[tokio::test]
async fn test_scrobble_needs_the_secret_and_the_session_key() {
    if std::env::var("LAST_FM_API_SECRET").is_ok() || std::env::var("LAST_FM_SESSION_KEY").is_ok() {
        return;
    }

    let (client, http) = client_with(ConfigBuilder::new().api_key("abc"), json!({}));
    let error = client
        .scrobble(Scrobble::new("A", "T", 1))
        .send()
        .await
        .unwrap_err();
    assert!(matches!(error, LastFmError::Config(m) if m.contains("API secret")));

    let (client, _) = client_with(
        ConfigBuilder::new().api_key("abc").api_secret("secret"),
        json!({}),
    );
    let error = client
        .scrobble(Scrobble::new("A", "T", 1))
        .send()
        .await
        .unwrap_err();
    assert!(matches!(error, LastFmError::Config(m) if m.contains("session key")));

    assert!(
        http.requests.lock().is_empty(),
        "no request without a secret"
    );
}

// ============================================================================
// Now playing, love and unlove
// ============================================================================

#[tokio::test]
async fn test_now_playing_sends_the_track() {
    let response = json!({
        "nowplaying": {
            "track": { "corrected": "0", "#text": "T" },
            "artist": { "corrected": "0", "#text": "A" },
            "ignoredMessage": { "code": "0", "#text": "" }
        }
    });
    let (client, http) = full_client(response);

    client
        .now_playing("A", "T")
        .album("Al")
        .duration(200)
        .send()
        .await
        .unwrap();

    let form = http.only_form();
    assert_eq!(form["method"], "track.updateNowPlaying");
    assert_eq!(form["artist"], "A");
    assert_eq!(form["track"], "T");
    assert_eq!(form["album"], "Al");
    assert_eq!(form["duration"], "200");
    assert_eq!(form["sk"], "123");
    assert!(form.contains_key("api_sig"));
}

#[tokio::test]
async fn test_now_playing_reports_an_ignored_track() {
    let response = json!({
        "nowplaying": { "ignoredMessage": { "code": "1", "#text": "Artist ignored" } }
    });
    let (client, _) = full_client(response);

    let error = client.now_playing("A", "T").send().await.unwrap_err();

    assert!(matches!(
        error,
        LastFmError::Api { error_code: 1, ref message, .. } if message == "Artist ignored"
    ));
}

#[tokio::test]
async fn test_love_and_unlove_use_their_own_method() {
    let (client, http) = full_client(json!({}));
    client.love("A", "T").send().await.unwrap();
    assert_eq!(http.only_form()["method"], "track.love");

    let (client, http) = full_client(json!({}));
    client.unlove("A", "T").send().await.unwrap();
    let form = http.only_form();
    assert_eq!(form["method"], "track.unlove");
    assert_eq!(form["artist"], "A");
    assert_eq!(form["track"], "T");
    assert!(form.contains_key("api_sig"));
}

#[tokio::test]
async fn test_a_write_request_without_a_post_client_fails_clearly() {
    // An HTTP client that only has `get` uses the default `post`, which returns an error
    #[derive(Debug)]
    struct GetOnly;

    #[async_trait]
    impl HttpClient for GetOnly {
        async fn get(&self, _url: &str) -> lastfm_client::Result<Value> {
            Ok(json!({}))
        }
    }

    let config = ConfigBuilder::new()
        .api_key("abc")
        .api_secret("secret")
        .session_key("123")
        .build()
        .unwrap();
    let client = LastFmClient::with_http(config, Arc::new(GetOnly));

    let error = client.love("A", "T").send().await.unwrap_err();

    assert!(matches!(error, LastFmError::Config(m) if m.contains("POST")));
}

// ============================================================================
// Authentication
// ============================================================================

#[tokio::test]
async fn test_auth_token_is_signed_and_returned() {
    let (client, http) = client_with(
        ConfigBuilder::new().api_key("xxx").api_secret("zzz"),
        json!({ "token": "tok123" }),
    );

    let token = client.auth_token().fetch().await.unwrap();

    assert_eq!(token, "tok123");
    let Request::Get(url) = http.only_request() else {
        panic!("expected a GET request");
    };
    let params: std::collections::HashMap<_, _> = url::Url::parse(&url)
        .unwrap()
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert_eq!(params["method"], "auth.getToken");
    assert_eq!(params["api_key"], "xxx");
    assert_eq!(params["format"], "json");
    // md5("api_keyxxxmethodauth.getTokenzzz") in Python
    assert_eq!(params["api_sig"], "7e77e73df60e695249c585d04805c0c3");
    assert!(!url.contains("zzz"), "the secret never goes in the URL");
}

#[tokio::test]
async fn test_auth_session_returns_the_session() {
    let (client, http) = client_with(
        ConfigBuilder::new().api_key("xxx").api_secret("zzz"),
        json!({ "session": { "name": "rj", "key": "sessionkey", "subscriber": 0 } }),
    );

    let session = client.auth_session("yyy").fetch().await.unwrap();

    assert_eq!(session.name, "rj");
    assert_eq!(session.key, "sessionkey");
    assert!(!session.subscriber);
    // The Debug output hides the session key
    assert!(!format!("{session:?}").contains("sessionkey"));

    let Request::Get(url) = http.only_request() else {
        panic!("expected a GET request");
    };
    let params: std::collections::HashMap<_, _> = url::Url::parse(&url)
        .unwrap()
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert_eq!(params["method"], "auth.getSession");
    assert_eq!(params["token"], "yyy");
    // md5("api_keyxxxmethodauth.getSessiontokenyyyzzz")
    assert_eq!(params["api_sig"], "75df1fdb6b738160924a52b1732fdde7");
}

#[test]
fn test_auth_url_has_the_key_and_the_token() {
    let (client, _) = client_with(ConfigBuilder::new().api_key("my key"), json!({}));

    let url = client.auth_url("a&b");

    assert_eq!(
        url::Url::parse(&url)
            .unwrap()
            .origin()
            .ascii_serialization(),
        "https://www.last.fm"
    );
    assert!(url.starts_with("https://www.last.fm/api/auth/?"));
    assert!(url.contains("api_key=my+key"));
    assert!(url.contains("token=a%26b"));
}

#[test]
fn test_config_debug_hides_the_secret_and_the_session_key() {
    let config = ConfigBuilder::new()
        .api_key("abc")
        .api_secret("very-secret")
        .session_key("very-session")
        .build()
        .unwrap();

    let debug = format!("{config:?}");

    assert!(!debug.contains("very-secret"));
    assert!(!debug.contains("very-session"));
    assert!(debug.contains("<hidden>"));
}

// ============================================================================
// The real POST request of the reqwest client
// ============================================================================

/// Start a local HTTP server that answers one request. Returns the URL of the server and a
/// handle that gives the raw request (the head and the body) after the answer.
async fn one_shot_server(
    status_line: &'static str,
    body: &'static str,
) -> (String, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/2.0/", listener.local_addr().unwrap());

    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut received = Vec::new();
        let mut buffer = [0_u8; 4096];

        // Read until the head and the whole body arrived
        loop {
            let read = socket.read(&mut buffer).await.unwrap();
            received.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&received).to_string();
            if let Some(head_end) = text.find("\r\n\r\n") {
                let length = text[..head_end]
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if received.len() >= head_end + 4 + length {
                    break;
                }
            }
            if read == 0 {
                break;
            }
        }

        let response = format!(
            "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.shutdown().await.unwrap();

        String::from_utf8_lossy(&received).to_string()
    });

    (url, handle)
}

#[tokio::test]
async fn test_reqwest_client_posts_an_encoded_form() {
    let (url, server) = one_shot_server("HTTP/1.1 200 OK", r#"{"ok":true}"#).await;
    let client = lastfm_client::client::ReqwestClient::new();
    let mut form = QueryParams::new();
    form.insert("artist".to_string(), "Sigur Rós & Co".to_string());
    form.insert("method".to_string(), "track.love".to_string());

    let value = client.post(&url, &form).await.unwrap();

    assert_eq!(value, json!({ "ok": true }));
    let request = server.await.unwrap();
    let head = request.to_lowercase();
    assert!(request.starts_with("POST /2.0/ HTTP/1.1"), "{request}");
    assert!(head.contains("content-type: application/x-www-form-urlencoded"));
    let body = request.split("\r\n\r\n").nth(1).unwrap();
    let decoded: std::collections::HashMap<String, String> =
        url::form_urlencoded::parse(body.as_bytes())
            .into_owned()
            .collect();
    assert_eq!(decoded["artist"], "Sigur Rós & Co");
    assert_eq!(decoded["method"], "track.love");
    // The special characters are encoded in the body
    assert!(body.contains("%26"), "{body}");
}

#[tokio::test]
async fn test_reqwest_client_reads_an_api_error_of_a_post_request() {
    let (url, _server) = one_shot_server(
        "HTTP/1.1 200 OK",
        r#"{"error":9,"message":"Invalid session key - Please re-authenticate"}"#,
    )
    .await;
    let client = lastfm_client::client::ReqwestClient::new();
    let mut form = QueryParams::new();
    form.insert("method".to_string(), "track.love".to_string());

    let error = client.post(&url, &form).await.unwrap_err();

    // The error names the method of the form, not "unknown"
    assert!(matches!(
        error,
        LastFmError::Api { error_code: 9, ref method, .. } if method == "track.love"
    ));
}
