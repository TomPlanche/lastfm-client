//! Tests for the `stream` methods of the request builders.
//!
//! The tests use a fake Last.fm server that pages the tracks the way Last.fm does, so they
//! do not use the network.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use async_trait::async_trait;
use futures::StreamExt;
use lastfm_client::client::HttpClient;
use lastfm_client::{ConfigBuilder, LastFmClient, LastFmError, LimitBuilder};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::Arc;

/// A fake server with `total` scrobbles. The track `i` is named `Track i`.
///
/// Page `p` with limit `l` holds the tracks `(p - 1) * l .. p * l`, as on Last.fm.
#[derive(Debug)]
struct PagedServer {
    total: u32,
    /// The page that answers with an error
    failing_page: Option<u32>,
    requests: Mutex<Vec<(u32, u32)>>,
}

impl PagedServer {
    fn new(total: u32) -> Arc<Self> {
        Arc::new(Self {
            total,
            failing_page: None,
            requests: Mutex::new(Vec::new()),
        })
    }

    fn failing_on(total: u32, page: u32) -> Arc<Self> {
        Arc::new(Self {
            total,
            failing_page: Some(page),
            requests: Mutex::new(Vec::new()),
        })
    }

    fn request_count(&self) -> usize {
        self.requests.lock().len()
    }
}

fn track(index: u32, extended: bool) -> Value {
    let artist = if extended {
        json!({ "mbid": "", "name": "An Artist", "url": "https://www.last.fm/music/artist" })
    } else {
        json!({ "mbid": "", "#text": "An Artist" })
    };
    let album = if extended {
        json!({ "mbid": "", "name": "An Album", "url": "https://www.last.fm/music/album" })
    } else {
        json!({ "mbid": "", "#text": "An Album" })
    };
    json!({
        "artist": artist,
        "streamable": "0",
        "image": [],
        "mbid": "",
        "album": album,
        "name": format!("Track {index}"),
        "url": "https://www.last.fm/music/track",
        "date": { "uts": (1_700_000_000 + index).to_string(), "#text": "date" }
    })
}

#[async_trait]
impl HttpClient for PagedServer {
    async fn get(&self, url: &str) -> lastfm_client::Result<Value> {
        let url = url::Url::parse(url).unwrap();
        let param = |name: &str| url.query_pairs().find(|(key, _)| key == name);
        let number = |name: &str| -> u32 { param(name).unwrap().1.parse().unwrap() };
        let (page, limit) = (number("page"), number("limit"));
        let extended = param("extended").is_some();
        self.requests.lock().push((page, limit));

        if self.failing_page == Some(page) {
            return Err(LastFmError::Config("the server failed".to_string()));
        }

        let start = ((page - 1) * limit).min(self.total);
        let end = (page * limit).min(self.total);
        let tracks: Vec<Value> = (start..end).map(|i| track(i, extended)).collect();
        Ok(json!({
            "recenttracks": {
                "track": tracks,
                "@attr": {
                    "user": "testuser",
                    "totalPages": "1",
                    "page": page.to_string(),
                    "perPage": limit.to_string(),
                    "total": self.total.to_string()
                }
            }
        }))
    }
}

fn client(server: &Arc<PagedServer>) -> LastFmClient {
    let config = ConfigBuilder::new()
        .api_key("test_api_key")
        .max_concurrent_requests(3)
        .build()
        .unwrap();
    LastFmClient::with_http(config, server.clone())
}

#[tokio::test]
async fn test_stream_gives_every_track_in_order() {
    let server = PagedServer::new(2_500);
    let client = client(&server);

    let names: Vec<String> = client
        .recent_tracks("testuser")
        .stream()
        .await
        .unwrap()
        .map(|track| track.unwrap().name.unwrap())
        .collect()
        .await;

    let expected: Vec<String> = (0..2_500).map(|i| format!("Track {i}")).collect();
    assert_eq!(names, expected);
}

#[tokio::test]
async fn test_stream_gives_the_same_tracks_as_fetch() {
    let server = PagedServer::new(1_200);
    let client = client(&server);

    let fetched = client.recent_tracks("testuser").fetch().await.unwrap();
    let streamed: Vec<_> = client
        .recent_tracks("testuser")
        .stream()
        .await
        .unwrap()
        .map(Result::unwrap)
        .collect()
        .await;

    assert_eq!(streamed.len(), fetched.len());
    assert_eq!(streamed[0].name, fetched[0].name);
    assert_eq!(streamed[1_199].name, fetched[1_199].name);
}

#[tokio::test]
async fn test_stream_respects_the_limit() {
    let server = PagedServer::new(2_500);
    let client = client(&server);

    let count = client
        .recent_tracks("testuser")
        .limit(1_500)
        .stream()
        .await
        .unwrap()
        .count()
        .await;

    assert_eq!(count, 1_500);
}

#[tokio::test]
async fn test_stream_of_an_empty_history_is_empty() {
    let server = PagedServer::new(0);
    let client = client(&server);

    let count = client
        .recent_tracks("testuser")
        .stream()
        .await
        .unwrap()
        .count()
        .await;

    assert_eq!(count, 0);
}

#[tokio::test]
async fn test_stream_makes_only_the_first_request_before_it_is_read() {
    let server = PagedServer::new(5_000);
    let client = client(&server);

    let stream = client.recent_tracks("testuser").stream().await.unwrap();

    // Only the request that reads the total
    assert_eq!(server.request_count(), 1);
    drop(stream);
    assert_eq!(server.request_count(), 1);
}

#[tokio::test]
async fn test_stream_does_not_request_every_page_for_a_short_read() {
    let server = PagedServer::new(10_000);
    let client = client(&server);

    let first: Vec<_> = client
        .recent_tracks("testuser")
        .stream()
        .await
        .unwrap()
        .take(5)
        .map(|track| track.unwrap().name.unwrap())
        .collect()
        .await;

    assert_eq!(first[0], "Track 0");
    assert_eq!(first[4], "Track 4");
    // The first request, plus at most 3 pages (the concurrency of the client) and a margin
    assert!(
        server.request_count() <= 5,
        "{} requests",
        server.request_count()
    );
}

#[tokio::test]
async fn test_stream_ends_after_the_first_error() {
    // Page 2 fails. The stream gives the 1,000 tracks of page 1, then one error, then ends.
    let server = PagedServer::failing_on(3_000, 2);
    let client = client(&server);

    let items: Vec<_> = client
        .recent_tracks("testuser")
        .stream()
        .await
        .unwrap()
        .collect()
        .await;

    assert_eq!(items.len(), 1_001);
    assert!(items[..1_000].iter().all(Result::is_ok));
    assert!(matches!(items[1_000], Err(LastFmError::Config(_))));
}

#[tokio::test]
async fn test_stream_reports_an_error_of_the_first_request() {
    let server = PagedServer::failing_on(10, 1);
    let client = client(&server);

    let error = client
        .recent_tracks("testuser")
        .stream()
        .await
        .err()
        .expect("the first request fails");

    assert!(matches!(error, LastFmError::Config(_)));
}

#[tokio::test]
async fn test_stream_rejects_an_invalid_date_range_before_any_request() {
    let server = PagedServer::new(10);
    let client = client(&server);

    let result = client
        .recent_tracks("testuser")
        .between(2_000, 1_000)
        .stream()
        .await;

    assert!(result.is_err());
    assert_eq!(server.request_count(), 0);
}

#[tokio::test]
async fn test_stream_extended_gives_the_artist_and_the_album() {
    let server = PagedServer::new(1_500);
    let client = client(&server);

    let tracks: Vec<_> = client
        .recent_tracks("testuser")
        .stream_extended()
        .await
        .unwrap()
        .map(Result::unwrap)
        .collect()
        .await;

    assert_eq!(tracks.len(), 1_500);
    assert_eq!(tracks[0].name.as_deref(), Some("Track 0"));
    assert_eq!(tracks[0].artist.name.as_deref(), Some("An Artist"));
    assert_eq!(tracks[0].album.name.as_deref(), Some("An Album"));
}
