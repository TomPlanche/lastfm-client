//! Tests for the fetch, save and update workflows.
//!
//! The tests use a `MockClient`, so they do not use the network. Each test writes its files
//! in its own folder in the temporary folder of the system.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use lastfm_client::api::Period;
use lastfm_client::client::MockClient;
use lastfm_client::file_handler::FileHandler;
use lastfm_client::{ConfigBuilder, LastFmClient, LimitBuilder, RecentTrack, prelude::*};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

const FIRST_UTS: u32 = 1_715_637_600;
const SECOND_UTS: u32 = 1_715_641_200;
const THIRD_UTS: u32 = 1_715_644_800;

/// A folder in the temporary folder. The folder is deleted when the value is dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("lastfm-client-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_string()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn client(method: &str, response: Value) -> LastFmClient {
    let config = ConfigBuilder::new()
        .api_key("test_api_key")
        .build()
        .unwrap();
    let mock = MockClient::new().with_response(method, response);
    LastFmClient::with_http(config, Arc::new(mock))
}

fn page_attr(total: usize) -> Value {
    json!({
        "user": "testuser",
        "totalPages": "1",
        "page": "1",
        "perPage": "50",
        "total": total.to_string()
    })
}

fn recent_track(name: &str, uts: u32) -> Value {
    json!({
        "artist": { "mbid": "artist-mbid", "#text": format!("Artist of {name}") },
        "streamable": "0",
        "image": [],
        "mbid": "track-mbid",
        "album": { "mbid": "album-mbid", "#text": "An Album" },
        "name": name,
        "url": "https://www.last.fm/music/track",
        "date": { "uts": uts.to_string(), "#text": "14 May 2024, 00:00" }
    })
}

fn extended_track(name: &str, uts: u32) -> Value {
    json!({
        "artist": {
            "mbid": "artist-mbid",
            "name": format!("Artist of {name}"),
            "url": "https://www.last.fm/music/artist"
        },
        "streamable": "0",
        "image": [],
        "mbid": "track-mbid",
        "album": {
            "mbid": "album-mbid",
            "name": "An Album",
            "url": "https://www.last.fm/music/album"
        },
        "name": name,
        "url": "https://www.last.fm/music/track",
        "date": { "uts": uts.to_string(), "#text": "14 May 2024, 00:00" }
    })
}

fn recent_response(tracks: &[Value]) -> Value {
    let total = tracks.len();
    json!({ "recenttracks": { "track": tracks, "@attr": page_attr(total) } })
}

fn first_two_tracks() -> Value {
    recent_response(&[
        recent_track("Second", SECOND_UTS),
        recent_track("First", FIRST_UTS),
    ])
}

fn newer_track() -> Value {
    recent_response(&[recent_track("Third", THIRD_UTS)])
}

fn extended_response(tracks: &[Value]) -> Value {
    let total = tracks.len();
    json!({ "recenttracks": { "track": tracks, "@attr": page_attr(total) } })
}

fn top_albums_response() -> Value {
    let album = |name: &str, plays: u32, rank: u32| {
        json!({
            "name": name,
            "artist": { "name": "An Artist", "mbid": "", "url": "https://www.last.fm/music/artist" },
            "mbid": "",
            "url": "https://www.last.fm/music/album",
            "playcount": plays.to_string(),
            "image": [],
            "@attr": { "rank": rank.to_string() }
        })
    };
    json!({
        "topalbums": {
            "album": [album("Big", 100, 1), album("Small", 5, 2)],
            "@attr": page_attr(2)
        }
    })
}

fn top_artists_response() -> Value {
    let artist = |name: &str, plays: u32, rank: u32| {
        json!({
            "name": name,
            "mbid": "artist-mbid",
            "url": "https://www.last.fm/music/artist",
            "playcount": plays.to_string(),
            "streamable": "0",
            "image": [],
            "@attr": { "rank": rank.to_string() }
        })
    };
    json!({
        "topartists": {
            "artist": [artist("Big", 100, 1), artist("Small", 5, 2)],
            "@attr": page_attr(2)
        }
    })
}

fn top_tracks_response() -> Value {
    json!({
        "toptracks": {
            "track": [{
                "streamable": { "fulltrack": "0", "#text": "0" },
                "mbid": "track-mbid",
                "name": "Top Track",
                "image": [],
                "artist": {
                    "name": "An Artist",
                    "mbid": "artist-mbid",
                    "url": "https://www.last.fm/music/artist"
                },
                "url": "https://www.last.fm/music/track",
                "@attr": { "rank": "1" },
                "playcount": "10",
                "duration": "200"
            }],
            "@attr": page_attr(1)
        }
    })
}

fn loved_tracks_response() -> Value {
    json!({
        "lovedtracks": {
            "track": [{
                "artist": {
                    "mbid": "artist-mbid",
                    "name": "An Artist",
                    "url": "https://www.last.fm/music/artist"
                },
                "date": { "uts": FIRST_UTS.to_string(), "#text": "14 May 2024, 00:00" },
                "mbid": "track-mbid",
                "url": "https://www.last.fm/music/track",
                "name": "Loved Track",
                "image": [],
                "streamable": { "fulltrack": "0", "#text": "0" }
            }],
            "@attr": page_attr(1)
        }
    })
}

fn line_count(path: &str) -> usize {
    std::fs::read_to_string(path).unwrap().lines().count()
}

// ============================================================================
// Update of a JSON file
// ============================================================================

#[tokio::test]
async fn test_update_json_creates_the_file_then_adds_new_tracks() {
    let dir = TempDir::new("update-json");
    let path = dir.file("scrobbles.json");

    let created = client("user.getrecenttracks", first_two_tracks())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();
    assert_eq!(created, 2);
    assert_eq!(FileHandler::load::<RecentTrack>(&path).unwrap().len(), 2);
    assert_eq!(FileHandler::read_sidecar_timestamp(&path), Some(SECOND_UTS));

    let added = client("user.getrecenttracks", newer_track())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();
    assert_eq!(added, 1);

    let tracks = FileHandler::load::<RecentTrack>(&path).unwrap();
    assert_eq!(tracks.len(), 3);
    // JSON files get the new tracks at the start.
    assert_eq!(tracks[0].name.as_deref(), Some("Third"));
    assert_eq!(FileHandler::read_sidecar_timestamp(&path), Some(THIRD_UTS));
}

#[tokio::test]
async fn test_update_json_without_sidecar_reads_the_timestamp_from_the_file() {
    let dir = TempDir::new("update-json-no-sidecar");
    let path = dir.file("scrobbles.json");

    client("user.getrecenttracks", first_two_tracks())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();
    std::fs::remove_file(FileHandler::sidecar_path(&path)).unwrap();

    let added = client("user.getrecenttracks", newer_track())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();

    assert_eq!(added, 1);
    assert_eq!(FileHandler::load::<RecentTrack>(&path).unwrap().len(), 3);
    assert_eq!(FileHandler::read_sidecar_timestamp(&path), Some(THIRD_UTS));
}

// ============================================================================
// Update of a CSV file and of an NDJSON file
// ============================================================================

#[tokio::test]
async fn test_update_csv_keeps_one_header() {
    let dir = TempDir::new("update-csv");
    let path = dir.file("scrobbles.csv");

    client("user.getrecenttracks", first_two_tracks())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();
    // 1 header and 2 rows
    assert_eq!(line_count(&path), 3);

    let added = client("user.getrecenttracks", newer_track())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();

    assert_eq!(added, 1);
    assert_eq!(line_count(&path), 4);
    let content = std::fs::read_to_string(&path).unwrap();
    assert_eq!(content.matches("Artist of Third").count(), 1);
    assert_eq!(content.lines().filter(|l| l.contains("artist")).count(), 4);
}

#[tokio::test]
async fn test_update_ndjson_appends_lines() {
    let dir = TempDir::new("update-ndjson");
    let path = dir.file("scrobbles.ndjson");

    client("user.getrecenttracks", first_two_tracks())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();
    assert_eq!(
        FileHandler::load_ndjson::<RecentTrack>(&path)
            .unwrap()
            .len(),
        2
    );

    let added = client("user.getrecenttracks", newer_track())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();

    assert_eq!(added, 1);
    let tracks = FileHandler::load_ndjson::<RecentTrack>(&path).unwrap();
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[2].name.as_deref(), Some("Third"));
}

#[tokio::test]
async fn test_update_with_no_new_track_does_not_touch_the_file() {
    let dir = TempDir::new("update-nothing");
    let path = dir.file("scrobbles.ndjson");

    client("user.getrecenttracks", first_two_tracks())
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();

    let added = client("user.getrecenttracks", recent_response(&[]))
        .recent_tracks("testuser")
        .fetch_and_update(&path)
        .await
        .unwrap();

    assert_eq!(added, 0);
    assert_eq!(line_count(&path), 2);
    assert_eq!(FileHandler::read_sidecar_timestamp(&path), Some(SECOND_UTS));
}

// ============================================================================
// Extended tracks
// ============================================================================

#[tokio::test]
async fn test_fetch_extended_returns_the_urls() {
    let response = extended_response(&[extended_track("First", FIRST_UTS)]);

    let tracks = client("user.getrecenttracks", response)
        .recent_tracks("testuser")
        .fetch_extended()
        .await
        .unwrap();

    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].name.as_deref(), Some("First"));
    assert_eq!(
        tracks[0].artist.url.as_deref(),
        Some("https://www.last.fm/music/artist")
    );
    assert_eq!(
        tracks[0].album.url.as_deref(),
        Some("https://www.last.fm/music/album")
    );
}

#[tokio::test]
async fn test_update_extended_json_and_csv() {
    let dir = TempDir::new("update-extended");
    let json_path = dir.file("extended.json");
    let csv_path = dir.file("extended.csv");
    let response = extended_response(&[
        extended_track("Second", SECOND_UTS),
        extended_track("First", FIRST_UTS),
    ]);

    for path in [&json_path, &csv_path] {
        let added = client("user.getrecenttracks", response.clone())
            .recent_tracks("testuser")
            .fetch_extended_and_update(path)
            .await
            .unwrap();
        assert_eq!(added, 2);
    }

    assert_eq!(
        FileHandler::load::<lastfm_client::RecentTrackExtended>(&json_path)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(line_count(&csv_path), 3);
}

/// The CSV file of extended tracks must have the layout of extended tracks, with the artist
/// name and the URLs. The layout of normal tracks has no artist name for these rows.
#[tokio::test]
async fn test_update_extended_csv_keeps_the_artist_name() {
    let dir = TempDir::new("update-extended-csv");
    let path = dir.file("extended.csv");
    let response = extended_response(&[extended_track("First", FIRST_UTS)]);

    client("user.getrecenttracks", response)
        .recent_tracks("testuser")
        .fetch_extended_and_update(&path)
        .await
        .unwrap();

    let csv = std::fs::read_to_string(&path).unwrap();
    assert!(csv.contains("Artist of First"));
    assert!(csv.contains("https://www.last.fm/music/artist"));
}

// ============================================================================
// Top albums and top artists
// ============================================================================

#[tokio::test]
async fn test_top_albums_flow() {
    let albums = client("user.gettopalbums", top_albums_response())
        .top_albums("testuser")
        .period(Period::Month)
        .limit(10)
        .fetch()
        .await
        .unwrap();

    assert_eq!(albums.len(), 2);
    assert_eq!(albums[0].name.as_deref(), Some("Big"));
    assert_eq!(albums[0].playcount, 100);
    assert_eq!(albums[0].to_string(), "#1 - Big by An Artist (100 plays)");
    assert!(albums[0] > albums[1]);
    // Empty text is stored as None.
    assert_eq!(albums[0].mbid, None);
}

#[tokio::test]
async fn test_top_artists_flow() {
    let artists = client("user.gettopartists", top_artists_response())
        .top_artists("testuser")
        .period(Period::Overall)
        .limit(10)
        .fetch()
        .await
        .unwrap();

    assert_eq!(artists.len(), 2);
    assert_eq!(artists[0].name.as_deref(), Some("Big"));
    assert_eq!(artists[0].to_string(), "#1 - Big (100 plays)");
    assert!(artists[0] > artists[1]);
    assert!(!artists[0].streamable);
}

// ============================================================================
// CSV layout
// ============================================================================

/// Write `items` in a new CSV file and return the header line of the file.
fn csv_header<T: serde::Serialize>(dir: &TempDir, name: &str, items: &[T]) -> String {
    let path = dir.file(name);
    FileHandler::append_or_create_csv(items, &path).unwrap();
    std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn test_csv_layout_matches_the_type_of_the_rows() {
    let dir = TempDir::new("csv-layout");
    let recent_client = || client("user.getrecenttracks", first_two_tracks());

    let recent = recent_client()
        .recent_tracks("testuser")
        .fetch()
        .await
        .unwrap();
    assert_eq!(
        csv_header(&dir, "recent.csv", &recent),
        "name,artist,artist_mbid,album,album_mbid,track_mbid,url,streamable,date_uts,date_text,now_playing"
    );

    let extended = client(
        "user.getrecenttracks",
        extended_response(&[extended_track("First", FIRST_UTS)]),
    )
    .recent_tracks("testuser")
    .fetch_extended()
    .await
    .unwrap();
    assert_eq!(
        csv_header(&dir, "extended.csv", &extended),
        "name,track_mbid,url,streamable,artist_name,artist_mbid,artist_url,album_name,album_mbid,album_url,date_uts,date_text,now_playing"
    );

    let loved = client("user.getlovedtracks", loved_tracks_response())
        .loved_tracks("testuser")
        .fetch()
        .await
        .unwrap();
    assert_eq!(
        csv_header(&dir, "loved.csv", &loved),
        "name,mbid,url,artist_name,artist_mbid,artist_url,date_uts,date_text,streamable_fulltrack,streamable_text"
    );

    let top_tracks = client("user.gettoptracks", top_tracks_response())
        .top_tracks("testuser")
        .fetch()
        .await
        .unwrap();
    assert_eq!(
        csv_header(&dir, "top_tracks.csv", &top_tracks),
        "name,mbid,url,duration,playcount,rank,artist_name,artist_mbid,artist_url,streamable_fulltrack,streamable_text"
    );

    let top_artists = client("user.gettopartists", top_artists_response())
        .top_artists("testuser")
        .fetch()
        .await
        .unwrap();
    assert_eq!(
        csv_header(&dir, "top_artists.csv", &top_artists),
        "name,mbid,url,playcount,streamable,rank"
    );

    let top_albums = client("user.gettopalbums", top_albums_response())
        .top_albums("testuser")
        .fetch()
        .await
        .unwrap();
    assert_eq!(
        csv_header(&dir, "top_albums.csv", &top_albums),
        "name,mbid,url,playcount,rank,artist_name,artist_mbid,artist_url"
    );

    assert_eq!(
        csv_header(&dir, "scored_tracks.csv", &recent.to_set()),
        "name,artist,artist_mbid,album,mbid,url,play_count,rank"
    );
    assert_eq!(
        csv_header(&dir, "scored_artists.csv", &recent.top_artists()),
        "name,mbid,play_count,rank"
    );
    assert_eq!(
        csv_header(&dir, "scored_albums.csv", &recent.top_albums()),
        "name,mbid,artist,play_count,rank"
    );
}

// ============================================================================
// SQLite
// ============================================================================

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn test_update_sqlite_creates_the_database_then_adds_new_tracks() {
    let dir = TempDir::new("update-sqlite");
    let path = dir.file("scrobbles.db");

    let created = client("user.getrecenttracks", first_two_tracks())
        .recent_tracks("testuser")
        .fetch_and_update_sqlite(&path)
        .await
        .unwrap();
    assert_eq!(created, 2);
    assert_eq!(
        FileHandler::read_sqlite_max_timestamp(&path, "recent_tracks"),
        Some(SECOND_UTS)
    );

    let added = client("user.getrecenttracks", newer_track())
        .recent_tracks("testuser")
        .fetch_and_update_sqlite(&path)
        .await
        .unwrap();
    assert_eq!(added, 1);

    let tracks = FileHandler::load_sqlite::<RecentTrack>(&path).unwrap();
    assert_eq!(tracks.len(), 3);
    // The tracks are on 2 consecutive days: 13 May and 14 May 2024 (UTC).
    assert_eq!(tracks.streak(), 2);
    assert_eq!(
        FileHandler::read_sqlite_max_timestamp(&path, "recent_tracks"),
        Some(THIRD_UTS)
    );
}

#[cfg(feature = "sqlite")]
#[test]
fn test_load_sqlite_reports_a_missing_database() {
    let dir = TempDir::new("missing-sqlite");
    let error = FileHandler::load_sqlite::<RecentTrack>(&dir.file("missing.db")).unwrap_err();

    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

// ============================================================================
// File handler
// ============================================================================

#[test]
fn test_sidecar_round_trip() {
    let dir = TempDir::new("sidecar");
    let path = dir.file("data.json");

    assert_eq!(FileHandler::read_sidecar_timestamp(&path), None);
    FileHandler::write_sidecar_timestamp(&path, 42).unwrap();
    assert_eq!(FileHandler::read_sidecar_timestamp(&path), Some(42));
    assert_eq!(FileHandler::sidecar_path(&path), format!("{path}.meta"));
}

#[test]
fn test_load_reports_a_missing_file() {
    let dir = TempDir::new("missing-json");

    assert!(FileHandler::load::<RecentTrack>(&dir.file("missing.json")).is_err());
    assert!(FileHandler::load_ndjson::<RecentTrack>(&dir.file("missing.ndjson")).is_err());
}

#[test]
fn test_save_single_writes_json() {
    let dir = TempDir::new("save-single");
    let path = dir.file("single.json");

    FileHandler::save_single(&json!({ "key": "value" }), &path).unwrap();

    let content: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(content["key"], "value");
}
