//! Tests for the `artist.getInfo`, `album.getInfo` and `track.getInfo` methods.
//!
//! The tests use a mock HTTP client, so they do not use the network.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use async_trait::async_trait;
use lastfm_client::client::{HttpClient, MockClient};
use lastfm_client::{ConfigBuilder, LastFmClient, LastFmError};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::Arc;

/// An HTTP client that records every URL and answers with a fixed response.
#[derive(Debug)]
struct RecordingClient {
    response: Value,
    urls: Mutex<Vec<String>>,
}

#[async_trait]
impl HttpClient for RecordingClient {
    async fn get(&self, url: &str) -> lastfm_client::Result<Value> {
        self.urls.lock().push(url.to_string());
        Ok(self.response.clone())
    }
}

fn config() -> lastfm_client::Config {
    ConfigBuilder::new()
        .api_key("test_api_key")
        .build()
        .unwrap()
}

fn mock_client(method: &str, response: Value) -> LastFmClient {
    let mock = MockClient::new().with_response(method, response);
    LastFmClient::with_http(config(), Arc::new(mock))
}

/// A client and the list of the URLs that it requests.
fn recording_client(response: Value) -> (LastFmClient, Arc<RecordingClient>) {
    let http = Arc::new(RecordingClient {
        response,
        urls: Mutex::new(Vec::new()),
    });
    (LastFmClient::with_http(config(), http.clone()), http)
}

/// The query parameters of a recorded URL.
fn query(url: &str) -> std::collections::HashMap<String, String> {
    url::Url::parse(url)
        .unwrap()
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn artist_response() -> Value {
    json!({
        "artist": {
            "name": "Radiohead",
            "mbid": "a74b1b7f-71a5-4011-9441-d0b5e4122711",
            "url": "https://www.last.fm/music/Radiohead",
            "ontour": "0",
            "stats": {
                "listeners": "5000000",
                "playcount": "5000000000",
                "userplaycount": "42"
            },
            "similar": { "artist": [
                { "name": "Thom Yorke", "url": "https://www.last.fm/music/Thom+Yorke" },
                { "name": "Atoms for Peace", "url": "https://www.last.fm/music/Atoms+for+Peace" }
            ] },
            "tags": { "tag": [
                { "name": "alternative", "url": "https://www.last.fm/tag/alternative" }
            ] },
            "bio": {
                "published": "01 Jan 2012, 10:00",
                "summary": "Short text",
                "content": "Long text"
            }
        }
    })
}

#[tokio::test]
async fn test_artist_info_parses_the_response() {
    let client = mock_client("artist.getinfo", artist_response());

    let info = client.artist_info("Radiohead").fetch().await.unwrap();

    assert_eq!(info.name, "Radiohead");
    assert_eq!(
        info.mbid.as_deref(),
        Some("a74b1b7f-71a5-4011-9441-d0b5e4122711")
    );
    assert_eq!(info.listeners, 5_000_000);
    assert_eq!(info.play_count, 5_000_000_000);
    assert_eq!(info.user_play_count, Some(42));
    assert!(!info.on_tour);
    assert_eq!(info.similar.len(), 2);
    assert_eq!(info.similar[0].name, "Thom Yorke");
    assert_eq!(info.tags[0].name, "alternative");
    let bio = info.bio.unwrap();
    assert_eq!(bio.summary, "Short text");
    assert_eq!(bio.published.as_deref(), Some("01 Jan 2012, 10:00"));
}

#[tokio::test]
async fn test_artist_info_accepts_blank_lists() {
    // Last.fm sends "" instead of an object for an empty list, and a single item as an object.
    let client = mock_client(
        "artist.getinfo",
        json!({
            "artist": {
                "name": "Unknown",
                "mbid": "",
                "url": "https://www.last.fm/music/Unknown",
                "stats": { "listeners": "1", "playcount": "2" },
                "similar": "",
                "tags": { "tag": { "name": "rock", "url": "u" } },
                "bio": { "summary": "", "content": "" }
            }
        }),
    );

    let info = client.artist_info("Unknown").fetch().await.unwrap();

    assert_eq!(info.mbid, None);
    assert_eq!(info.user_play_count, None);
    assert_eq!(info.similar, vec![]);
    assert_eq!(info.tags.len(), 1);
    assert!(info.bio.is_none());
}

#[tokio::test]
async fn test_artist_info_encodes_the_name_and_sends_the_options() {
    let (client, http) = recording_client(artist_response());

    client
        .artist_info("Simon & Garfunkel/AC DC")
        .lang("fr")
        .autocorrect(true)
        .username("rj")
        .fetch()
        .await
        .unwrap();

    let url = {
        let urls = http.urls.lock();
        assert_eq!(urls.len(), 1);
        urls[0].clone()
    };
    let params = query(&url);
    assert_eq!(params["method"], "artist.getinfo");
    assert_eq!(params["artist"], "Simon & Garfunkel/AC DC");
    assert_eq!(params["lang"], "fr");
    assert_eq!(params["autocorrect"], "1");
    assert_eq!(params["username"], "rj");
    assert_eq!(params["api_key"], "test_api_key");
    assert_eq!(params["format"], "json");
}

#[tokio::test]
async fn test_artist_info_leaves_out_the_options_that_are_not_set() {
    let (client, http) = recording_client(artist_response());

    client.artist_info("Radiohead").fetch().await.unwrap();

    let params = query(&http.urls.lock()[0]);
    assert!(!params.contains_key("lang"));
    assert!(!params.contains_key("autocorrect"));
    assert!(!params.contains_key("username"));
}

#[tokio::test]
async fn test_artist_info_reports_an_unknown_artist() {
    let client = mock_client(
        "artist.getinfo",
        json!({ "error": 6, "message": "The artist you supplied could not be found" }),
    );

    let error = client.artist_info("Nobody").fetch().await.unwrap_err();

    assert!(matches!(error, LastFmError::Api { error_code: 6, .. }));
}

fn album_response() -> Value {
    json!({
        "album": {
            "name": "OK Computer",
            "artist": "Radiohead",
            "mbid": "",
            "url": "https://www.last.fm/music/Radiohead/OK+Computer",
            "listeners": "3000000",
            "playcount": "90000000",
            "tracks": { "track": [
                {
                    "name": "Airbag",
                    "url": "https://www.last.fm/music/Radiohead/_/Airbag",
                    "duration": "284",
                    "@attr": { "rank": "1" },
                    "artist": { "name": "Radiohead", "mbid": "", "url": "u" }
                },
                {
                    "name": "Paranoid Android",
                    "url": "https://www.last.fm/music/Radiohead/_/Paranoid+Android",
                    "duration": 387,
                    "@attr": { "rank": 2 },
                    "artist": { "name": "Radiohead", "mbid": "", "url": "u" }
                }
            ] },
            "tags": { "tag": [ { "name": "rock", "url": "u" } ] },
            "wiki": { "published": "02 Jan 2012, 11:00", "summary": "S", "content": "C" }
        }
    })
}

#[tokio::test]
async fn test_album_info_parses_the_response() {
    let client = mock_client("album.getinfo", album_response());

    let info = client
        .album_info("Radiohead", "OK Computer")
        .fetch()
        .await
        .unwrap();

    assert_eq!(info.name, "OK Computer");
    assert_eq!(info.artist, "Radiohead");
    assert_eq!(info.mbid, None);
    assert_eq!(info.listeners, 3_000_000);
    assert_eq!(info.play_count, 90_000_000);
    assert_eq!(info.user_play_count, None);
    assert_eq!(info.tracks.len(), 2);
    assert_eq!(info.tracks[0].name, "Airbag");
    assert_eq!(info.tracks[0].duration, Some(284));
    assert_eq!(info.tracks[0].rank, Some(1));
    assert_eq!(info.tracks[1].duration, Some(387));
    assert_eq!(info.tracks[1].rank, Some(2));
    assert_eq!(info.tracks[1].artist, "Radiohead");
    assert_eq!(info.wiki.unwrap().content, "C");
}

#[tokio::test]
async fn test_album_info_accepts_a_single_track_and_blank_lists() {
    let client = mock_client(
        "album.getinfo",
        json!({
            "album": {
                "name": "Single",
                "artist": "Someone",
                "tracks": { "track": { "name": "Only", "url": "u", "duration": "0" } },
                "tags": ""
            }
        }),
    );

    let info = client
        .album_info("Someone", "Single")
        .fetch()
        .await
        .unwrap();

    assert_eq!(info.tracks.len(), 1);
    assert_eq!(info.tracks[0].rank, None);
    assert_eq!(info.tracks[0].artist, "");
    assert_eq!(info.tags, vec![]);
    assert!(info.wiki.is_none());
}

#[tokio::test]
async fn test_album_info_sends_the_artist_and_the_album() {
    let (client, http) = recording_client(album_response());

    client
        .album_info("Guns N' Roses", "Appetite for Destruction")
        .username("rj")
        .fetch()
        .await
        .unwrap();

    let params = query(&http.urls.lock()[0]);
    assert_eq!(params["method"], "album.getinfo");
    assert_eq!(params["artist"], "Guns N' Roses");
    assert_eq!(params["album"], "Appetite for Destruction");
    assert_eq!(params["username"], "rj");
}

fn track_response() -> Value {
    json!({
        "track": {
            "name": "Karma Police",
            "mbid": "",
            "url": "https://www.last.fm/music/Radiohead/_/Karma+Police",
            "duration": "264000",
            "listeners": "2000000",
            "playcount": "20000000",
            "userplaycount": "7",
            "userloved": "1",
            "artist": {
                "name": "Radiohead",
                "mbid": "a74b1b7f-71a5-4011-9441-d0b5e4122711",
                "url": "https://www.last.fm/music/Radiohead"
            },
            "album": {
                "artist": "Radiohead",
                "title": "OK Computer",
                "mbid": "",
                "url": "https://www.last.fm/music/Radiohead/OK+Computer"
            },
            "toptags": { "tag": [ { "name": "alternative", "url": "u" } ] },
            "wiki": { "published": "03 Jan 2012, 12:00", "summary": "S", "content": "C" }
        }
    })
}

#[tokio::test]
async fn test_track_info_parses_the_response() {
    let client = mock_client("track.getinfo", track_response());

    let info = client
        .track_info("Radiohead", "Karma Police")
        .username("rj")
        .fetch()
        .await
        .unwrap();

    assert_eq!(info.name, "Karma Police");
    assert_eq!(info.duration_ms, 264_000);
    assert_eq!(info.listeners, 2_000_000);
    assert_eq!(info.play_count, 20_000_000);
    assert_eq!(info.user_play_count, Some(7));
    assert_eq!(info.user_loved, Some(true));
    assert_eq!(info.artist, "Radiohead");
    assert_eq!(
        info.artist_mbid.as_deref(),
        Some("a74b1b7f-71a5-4011-9441-d0b5e4122711")
    );
    let album = info.album.unwrap();
    assert_eq!(album.title, "OK Computer");
    assert_eq!(album.mbid, None);
    assert_eq!(info.tags[0].name, "alternative");
    assert_eq!(info.wiki.unwrap().summary, "S");
}

#[tokio::test]
async fn test_track_info_without_album_or_user() {
    let client = mock_client(
        "track.getinfo",
        json!({
            "track": {
                "name": "Loose",
                "url": "u",
                "duration": "0",
                "listeners": "1",
                "playcount": "2",
                "artist": { "name": "Someone", "mbid": "", "url": "u" },
                "toptags": ""
            }
        }),
    );

    let info = client.track_info("Someone", "Loose").fetch().await.unwrap();

    assert!(info.album.is_none());
    assert_eq!(info.user_play_count, None);
    assert_eq!(info.user_loved, None);
    assert_eq!(info.tags, vec![]);
    assert!(info.wiki.is_none());
}

#[tokio::test]
async fn test_track_info_sends_the_artist_and_the_track() {
    let (client, http) = recording_client(track_response());

    client
        .track_info("AC/DC", "Back in Black")
        .autocorrect(false)
        .fetch()
        .await
        .unwrap();

    let params = query(&http.urls.lock()[0]);
    assert_eq!(params["method"], "track.getinfo");
    assert_eq!(params["artist"], "AC/DC");
    assert_eq!(params["track"], "Back in Black");
    assert_eq!(params["autocorrect"], "0");
    assert!(!params.contains_key("lang"));
}
