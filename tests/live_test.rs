//! Tests against the real Last.fm API.
//!
//! These tests are ignored by default, because they use the network and an API key. Run them with:
//!
//! ```text
//! LAST_FM_API_KEY=your_key cargo test --all-features --test live_test -- --ignored --test-threads=1
//! ```
//!
//! The variable `LAST_FM_TEST_USER` sets the user for the user tests. The default is `rj`.
//! The tests only read public data.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use futures::StreamExt;
use lastfm_client::{LastFmClient, LastFmError, LimitBuilder, Scrobble};

fn client() -> LastFmClient {
    LastFmClient::new().expect("set the LAST_FM_API_KEY environment variable")
}

fn user() -> String {
    std::env::var("LAST_FM_TEST_USER").unwrap_or_else(|_| "rj".to_string())
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_artist_info() {
    let info = client()
        .artist_info("Radiohead")
        .username(user())
        .fetch()
        .await
        .unwrap();

    println!("{info:#?}");
    assert_eq!(info.name, "Radiohead");
    assert!(info.listeners > 1_000_000);
    assert!(info.play_count > info.listeners);
    assert!(info.user_play_count.is_some());
    assert_ne!(info.similar.len(), 0);
    assert_ne!(info.tags.len(), 0);
    assert!(info.bio.is_some());
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_artist_info_with_special_characters() {
    for name in ["AC/DC", "Simon & Garfunkel", "Guns N' Roses", "Sigur Rós"] {
        let info = client().artist_info(name).fetch().await.unwrap();
        println!("{name} -> {}", info.name);
        assert_eq!(info.name, name);
    }
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_artist_info_in_french() {
    let info = client()
        .artist_info("Daft Punk")
        .lang("fr")
        .fetch()
        .await
        .unwrap();

    println!("{:?}", info.bio);
    assert!(info.bio.is_some());
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_artist_info_autocorrect() {
    // Last.fm can know a misspelled name as an artist of its own, so the test does not
    // check the corrected name. It checks that Last.fm accepts the parameter.
    let info = client()
        .artist_info("radiohead")
        .autocorrect(true)
        .fetch()
        .await
        .unwrap();

    println!("corrected to {}", info.name);
    assert_eq!(info.name.to_lowercase(), "radiohead");
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_unknown_artist_is_an_api_error() {
    let error = client()
        .artist_info("zzzz this artist does not exist 123456789")
        .fetch()
        .await
        .unwrap_err();

    println!("{error}");
    assert!(matches!(error, LastFmError::Api { error_code: 6, .. }));
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_album_info() {
    let info = client()
        .album_info("Radiohead", "OK Computer")
        .username(user())
        .fetch()
        .await
        .unwrap();

    println!("{info:#?}");
    assert_eq!(info.name, "OK Computer");
    assert_eq!(info.artist, "Radiohead");
    assert!(info.tracks.len() >= 12);
    assert_eq!(info.tracks[0].rank, Some(1));
    assert!(info.listeners > 0);
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_track_info() {
    let info = client()
        .track_info("Radiohead", "Karma Police")
        .username(user())
        .fetch()
        .await
        .unwrap();

    println!("{info:#?}");
    assert_eq!(info.name, "Karma Police");
    assert_eq!(info.artist, "Radiohead");
    assert!(info.duration_ms > 0);
    assert!(info.user_play_count.is_some());
    assert!(info.user_loved.is_some());
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_stream_gives_the_same_tracks_as_fetch() {
    let client = client();
    let user = user();

    // 1,200 tracks use 2 pages
    let fetched = client
        .recent_tracks(&user)
        .limit(1_200)
        .fetch()
        .await
        .unwrap();
    let streamed: Vec<_> = client
        .recent_tracks(&user)
        .limit(1_200)
        .stream()
        .await
        .unwrap()
        .map(Result::unwrap)
        .collect()
        .await;

    println!("fetched {}, streamed {}", fetched.len(), streamed.len());
    assert_ne!(streamed.len(), 0);
    // A scrobble can arrive between the two requests, so compare the oldest tracks only
    let n = streamed.len().min(fetched.len()).min(100);
    let tail = |names: Vec<Option<String>>| names[names.len() - n..].to_vec();
    let fetched_names: Vec<_> = fetched.iter().map(|t| t.name.clone()).collect();
    let streamed_names: Vec<_> = streamed.iter().map(|t| t.name.clone()).collect();
    assert_eq!(tail(fetched_names), tail(streamed_names));
}

#[tokio::test]
#[ignore = "uses the real Last.fm API"]
async fn live_stream_of_top_artists() {
    let artists: Vec<_> = client()
        .top_artists(user())
        .limit(50)
        .stream()
        .await
        .unwrap()
        .map(Result::unwrap)
        .collect()
        .await;

    println!("{} artists", artists.len());
    assert_ne!(artists.len(), 0);
    assert!(artists.len() <= 50);
}

// The tests below check that Last.fm accepts the signature of the client. They need
// LAST_FM_API_SECRET. They never change data: a token changes nothing, and the second
// test uses a session key that does not exist.

#[tokio::test]
#[ignore = "uses the real Last.fm API and needs LAST_FM_API_SECRET"]
async fn live_auth_token_accepts_the_signature() {
    let client = client();

    let token = client.auth_token().fetch().await.unwrap();

    println!("token of {} characters", token.len());
    assert_ne!(token.len(), 0);
    assert!(client.auth_url(&token).contains(&token));
}

/// A client with the real API key and secret, and a session key that does not exist.
fn client_with_a_fake_session() -> LastFmClient {
    let secret = std::env::var("LAST_FM_API_SECRET").expect("set LAST_FM_API_SECRET");
    let api_key = std::env::var("LAST_FM_API_KEY").expect("set LAST_FM_API_KEY");
    let config = lastfm_client::ConfigBuilder::new()
        .api_key(api_key)
        .api_secret(secret)
        .session_key("this-session-key-does-not-exist")
        .build()
        .unwrap();

    LastFmClient::from_config(config)
}

/// Code 13 is "Invalid method signature" and code 10 is "Invalid API key". Another code,
/// for example 9 (invalid session key), shows that Last.fm accepted the signature.
fn assert_signature_accepted(error: &LastFmError) {
    println!("{error}");
    match error {
        LastFmError::Api { error_code, .. } => {
            assert_ne!(*error_code, 13, "Last.fm rejected the signature");
            assert_ne!(*error_code, 10, "Last.fm rejected the API key");
        }
        other => panic!("expected an API error, got {other}"),
    }
}

#[tokio::test]
#[ignore = "uses the real Last.fm API and needs LAST_FM_API_SECRET"]
async fn live_write_request_with_a_fake_session_is_signed_correctly() {
    let error = client_with_a_fake_session()
        .love("Radiohead", "Karma Police")
        .send()
        .await
        .unwrap_err();

    assert_signature_accepted(&error);
}

#[tokio::test]
#[ignore = "uses the real Last.fm API and needs LAST_FM_API_SECRET"]
async fn live_scrobble_batch_with_a_fake_session_is_signed_correctly() {
    // The names `artist[0]`, `track[1]` and the UTF-8 values are the risky parts of the
    // signature. The fake session key makes Last.fm refuse the request, so nothing is scrobbled.
    let error = client_with_a_fake_session()
        .scrobble_batch([
            Scrobble::new("Sigur Rós", "Hoppípolla", 1_700_000_000).album("Takk..."),
            Scrobble::new("Björk", "Jóga", 1_700_000_300).track_number(2),
        ])
        .send()
        .await
        .unwrap_err();

    assert_signature_accepted(&error);
}
