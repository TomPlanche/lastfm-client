# lastfm-client

An async Rust library that fetches, exports and analyzes the data of a Last.fm user.

The library gives you a builder API for the `user.*` endpoints of Last.fm. It handles pagination, retries and rate limits for you. It exports data to JSON, NDJSON, CSV and SQLite.

## Installation

Add the crate and a `tokio` runtime to your `Cargo.toml`:

```toml
[dependencies]
lastfm-client = "6.0"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

This crate enables only the `time` feature of `tokio`. Your crate must enable the runtime features that it uses. For example, enable `macros` for `#[tokio::main]`.

### Optional features

| Feature | Description |
|---------|-------------|
| `default-tls` | Use the default TLS backend of `reqwest`: `rustls` with `aws-lc-rs`. This feature is on by default. |
| `native-tls` | Use the TLS library of the operating system. |
| `rustls-tls` | Use the `rustls` TLS backend of `reqwest`. |
| `sqlite` | Export to SQLite with `rusqlite`. The crate bundles SQLite, so it needs no system library. |
| `progress` | Show a progress bar in the terminal with `indicatif`. This feature adds `.with_progress()` to the builders. |
| `full` | Enable `sqlite` and `progress`. |

At least one TLS feature must be on. If no TLS feature is on, the requests to Last.fm fail at runtime. If you set `default-features = false`, enable `rustls-tls` or `native-tls`.

```toml
# All optional features
lastfm-client = { version = "6.0", features = ["full"] }

# Chosen features
lastfm-client = { version = "6.0", features = ["sqlite", "progress"] }
```

## Quick start

Create a Last.fm API key. Then put the key in a `.env` file or in the environment:

```env
LAST_FM_API_KEY=your_api_key_here
```

Fetch the 50 latest scrobbles of a user:

```rust
use lastfm_client::{LastFmClient, prelude::*};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The client reads the API key from LAST_FM_API_KEY.
    let client = LastFmClient::new()?;

    let tracks = client
        .recent_tracks("username")
        .limit(50)
        .fetch()
        .await?;

    println!("Fetched {} tracks", tracks.len());
    Ok(())
}
```

## Features

- **Builder API**: each endpoint has a builder with `limit`, `unlimited`, `period` and other methods.
- **Pagination**: the library fetches all pages with concurrent requests.
- **Retries**: choose exponential or linear backoff.
- **Rate limiting**: a sliding window limits the requests per time period.
- **Export**: save data as JSON, NDJSON, CSV or SQLite, with timestamped file names.
- **Incremental updates**: `fetch_and_update` writes only the new entries to an existing file.
- **Analytics**: compute top tracks, top artists, top albums, listening hours and streaks for any date range.
- **Testable**: an HTTP abstraction layer and a `MockClient` let you test without the network.
- **Typed errors**: `LastFmError` has retry hints.

## Examples

The [`examples/`](examples/) folder has runnable programs. Set `LAST_FM_API_KEY` and, if you want, `LASTFM_USERNAME`. Run each example from the crate root, so that relative paths such as `data/` match the file helpers of the library.

| Example | Command | What it shows |
|---------|---------|---------------|
| `scrobbles_file_workflow` | `cargo run --example scrobbles_file_workflow` | Save and update in JSON, CSV and NDJSON, load files, aggregate, analyze, top charts and loved tracks |
| `scrobbles_sqlite` | `cargo run --example scrobbles_sqlite --features sqlite` | Save, update and load SQLite files |
| `with_progress` | `cargo run --example with_progress --features progress` | The terminal progress bar |
| `new_api_demo` | `cargo run --example new_api_demo` | The basic recent-track builders |
| `advanced_features` | `cargo run --example advanced_features` | Retry, rate limiting and configuration |
| `loved_tracks_demo` | `cargo run --example loved_tracks_demo` | Loved tracks and recent tracks |
| `check_user_exists` | `cargo run --example check_user_exists` | `user_exists` |
| `validate_env` | `cargo run --example validate_env` | `validate_env_vars` |

## Usage

The examples in this section use a `client` that you create with `LastFmClient::new()?`.

### Custom configuration

```rust
use lastfm_client::LastFmClient;
use std::time::Duration;

let client = LastFmClient::builder()
    .api_key("your_api_key")
    .user_agent("MyApp/1.0")
    .timeout(Duration::from_secs(60))
    .max_concurrent_requests(10)
    .retry_attempts(5)
    .rate_limit(10, Duration::from_secs(1)) // 10 requests per second
    .build_client()?;
```

### Recent tracks

```rust
// The latest 100 tracks
let tracks = client.recent_tracks("username").limit(100).fetch().await?;

// All tracks
let all_tracks = client.recent_tracks("username").unlimited().fetch().await?;

// Tracks since a Unix timestamp
let recent = client.recent_tracks("username").since(1_704_067_200).fetch().await?;

// Tracks between two Unix timestamps
let range = client
    .recent_tracks("username")
    .between(1_704_067_200, 1_706_745_600)
    .fetch()
    .await?;

// Extended tracks have the full artist details
let extended = client
    .recent_tracks("username")
    .limit(50)
    .fetch_extended()
    .await?;

// The track that the user plays now, or None (Option<RecentTrack>)
let currently_playing = client
    .recent_tracks("username")
    .check_currently_playing()
    .await?;

// Compute statistics
let stats = client.recent_tracks("username").limit(100).analyze(5).await?;
```

### Stream a long history

`fetch` keeps all the items in memory. For a long history, use `stream`. It gives one item at a time and keeps at most `max_concurrent_requests` pages in memory. The method makes the first request and then returns. The stream makes the other requests while you read it.

`stream` is available for recent tracks, loved tracks, top tracks, top artists and top albums. Recent tracks also have `stream_extended`. You need the `futures` crate to read the stream.

```rust
use futures::StreamExt;

let mut tracks = client.recent_tracks("username").unlimited().stream().await?;
while let Some(track) = tracks.next().await {
    let track = track?;
    println!("{:?}", track.name);
}
```

The progress callback is not called for a stream. After the first error, the stream ends.

### Save and update files

`fetch_and_save` writes a new timestamped file. `fetch_and_update` writes only the entries that are newer than the last entry of the file. On the first call, `fetch_and_update` creates the file with a full fetch.

```rust
// Save to a new file
let filename = client
    .recent_tracks("username")
    .limit(50)
    .fetch_and_save(FileFormat::Json, "my_tracks")
    .await?;

// Update an existing file. The path decides the format: .json, .csv or .ndjson.
let new_count = client
    .recent_tracks("username")
    .fetch_and_update("data/scrobbles.json")
    .await?;
println!("{new_count} new scrobbles");

// Update a file of extended tracks
let new_count = client
    .recent_tracks("username")
    .fetch_extended_and_update("data/scrobbles_extended.json")
    .await?;
```

For JSON, the library adds the new entries at the start of the file. For CSV and NDJSON, it adds them at the end. A small sidecar file with the extension `.meta` stores the latest timestamp. Thus a repeated call does not read the whole data file.

### SQLite export

Enable the `sqlite` feature:

```toml
lastfm-client = { version = "6.0", features = ["sqlite"] }
```

All resource types have `fetch_and_save_sqlite(prefix)`. Recent tracks and loved tracks also have `fetch_and_update_sqlite(db_path)`. This method reads `MAX(date_uts)` from the database, so it needs no sidecar file. Extended recent tracks have `fetch_extended_and_save_sqlite(prefix)` and `fetch_extended_and_update_sqlite(db_path)`.

```rust
// Save to a new .db file
let db_path = client
    .recent_tracks("username")
    .unlimited()
    .fetch_and_save_sqlite("recent_tracks")
    .await?;

// Insert only the new tracks
let new_count = client
    .recent_tracks("username")
    .fetch_and_update_sqlite("data/scrobbles.db")
    .await?;
```

You can query the database with any SQLite tool:

```bash
sqlite3 data/recent_tracks_20240101_120000.db \
  "SELECT artist, COUNT(*) AS plays FROM recent_tracks GROUP BY artist ORDER BY plays DESC LIMIT 10"
```

| Resource | Table | Notable columns |
|----------|-------|-----------------|
| `RecentTrack` | `recent_tracks` | `name`, `artist`, `album`, `date_uts` (NULL for a track that plays now) |
| `RecentTrackExtended` | `recent_tracks_extended` | `name`, `url`, `mbid`, `artist`, `artist_url`, `album`, `album_url`, `date_uts` (NULL for a track that plays now) |
| `LovedTrack` | `loved_tracks` | `name`, `artist`, `date_uts` |
| `TopTrack` | `top_tracks` | `name`, `artist`, `playcount`, `rank` |
| `TopArtist` | `top_artists` | `name`, `playcount`, `rank` |
| `TopAlbum` | `top_albums` | `name`, `artist`, `playcount`, `rank` |

To load a database back into memory, use `FileHandler::load_sqlite`. It returns a `TrackList<T>` that supports all the analysis methods. The supported types are `RecentTrack`, `RecentTrackExtended`, `LovedTrack`, `TopTrack`, `TopArtist` and `TopAlbum`.

```rust
use lastfm_client::{file_handler::FileHandler, RecentTrack};

let tracks = FileHandler::load_sqlite::<RecentTrack>("data/recent_tracks.db")?;
let streak = tracks.streak();
```

The schema does not store some fields: images, streamable flags and human-readable dates. The loader sets these fields to empty defaults. The analysis methods are not affected.

### Progress

With the `progress` feature, one call shows a progress bar:

```rust
let tracks = client
    .recent_tracks("username")
    .unlimited()
    .with_progress()
    .fetch()
    .await?;
```

To get your own progress report, use `.on_progress(callback)`. The library calls the callback once when the total is known (with `fetched = 0`). Then it calls the callback after each batch of about 5000 tracks.

```rust
let filename = client
    .recent_tracks("username")
    .unlimited()
    .on_progress(|fetched, total| println!("{fetched}/{total}"))
    .fetch_extended_and_save(FileFormat::Json, "all_tracks")
    .await?;
```

### Aggregate recent tracks for any period

The top-tracks, top-artists and top-albums endpoints of Last.fm accept only fixed periods, for example `7day` or `1month`. To get the same views for any date range, fetch the recent tracks and use these methods. They work on `TrackList<RecentTrack>` and on `TrackList<RecentTrackExtended>`.

```rust
use chrono::{Duration, Utc};

let now = Utc::now();
let two_weeks_ago = now - Duration::weeks(2);

let recent = client
    .recent_tracks("username")
    .between(two_weeks_ago.timestamp(), now.timestamp())
    .fetch()
    .await?;

let top_tracks  = recent.to_set();       // TrackList<ScoredTrack>, sorted by play count
let top_artists = recent.top_artists();  // TrackList<ScoredArtist>
let top_albums  = recent.top_albums();   // TrackList<ScoredAlbum>, tracks without an album are excluded
let hours       = recent.by_hour();      // [u32; 24], plays per UTC hour (index 0 is midnight)
let by_date     = recent.by_date();      // BTreeMap<NaiveDate, u32>, useful for heatmaps
let streak      = recent.streak();       // longest streak of consecutive listening days
let scrobbles   = recent.without_now_playing();

println!(
    "{} unique artists, {} unique tracks",
    recent.unique_artist_count(),
    recent.unique_track_count(),
);
```

### Loved tracks, top tracks, top artists and top albums

```rust
use lastfm_client::api::Period;

let loved = client.loved_tracks("username").limit(50).fetch().await?;

let top_tracks = client
    .top_tracks("username")
    .limit(50)
    .period(Period::ThreeMonth)
    .fetch()
    .await?;

let top_artists = client
    .top_artists("username")
    .limit(25)
    .period(Period::SixMonth)
    .fetch()
    .await?;

let top_albums = client
    .top_albums("username")
    .limit(25)
    .period(Period::TwelveMonth)
    .fetch()
    .await?;
```

### Other user endpoints

```rust
// Profile, and a check that the user exists
let info = client.user_info("username").fetch().await?;
if client.user_exists("username").await? { /* ... */ }

// Top tags (the API allows 50 at most)
let tags = client.top_tags("username").limit(20).fetch().await?;

// Friends, with automatic pagination
let friends = client.friends("username").fetch_all().await?;

// Personal tags: tracks, artists or albums
let page = client.personal_tags("username", "shoegaze").fetch_tracks().await?;

// Weekly charts
let ranges = client.weekly_chart_list("username").fetch().await?;
if let Some(range) = ranges.first() {
    let tracks  = client.weekly_track_chart("username").range(range).fetch().await?;
    let artists = client.weekly_artist_chart("username").range(range).fetch().await?;
    let albums  = client.weekly_album_chart("username").range(range).fetch().await?;
}
```

### Authentication and write methods

The write methods change the data of a user: `scrobble`, `now_playing`, `love` and `unlove`. They need an API secret and a session key. The API secret is the "shared secret" of your Last.fm API account. The session key identifies a user who authorized your application.

Get a session key once, in 3 steps:

```rust
let client = LastFmClient::builder()
    .api_key("your_api_key")
    .api_secret("your_shared_secret")
    .build_client()?;

// 1. Get a token
let token = client.auth_token().fetch().await?;

// 2. Send the user to this URL. The user authorizes the application.
println!("Open {}", client.auth_url(&token));

// 3. After the authorization, get the session
let session = client.auth_session(&token).fetch().await?;
println!("Session key of {}: {}", session.name, session.key);
```

The session key does not expire. Store it in a safe place. Then set it in the configuration. You can also use the environment variables `LAST_FM_API_SECRET` and `LAST_FM_SESSION_KEY`.

```rust
use lastfm_client::{LastFmClient, Scrobble};

let client = LastFmClient::builder()
    .api_key("your_api_key")
    .api_secret("your_shared_secret")
    .session_key("your_session_key")
    .build_client()?;

// Tell Last.fm which track plays now
client.now_playing("Radiohead", "Karma Police").album("OK Computer").send().await?;

// Scrobble a track that the user played (Unix timestamp of the start)
let result = client
    .scrobble(Scrobble::new("Radiohead", "Karma Police", 1_700_000_000).album("OK Computer"))
    .send()
    .await?;
println!("{} accepted, {} ignored", result.accepted, result.ignored);

// Scrobble up to 50 tracks in one request
let result = client.scrobble_batch(vec![/* Scrobble values */]).send().await?;

// Love and unlove a track
client.love("Radiohead", "Karma Police").send().await?;
client.unlove("Radiohead", "Karma Police").send().await?;
```

Last.fm can ignore a scrobble, for example when the timestamp is more than 14 days old. In this case the request succeeds, and `result.scrobbles[i].ignored` shows the reason. Scrobble only the tracks that the user played. The Last.fm terms of service forbid false scrobbles.

The client retries a write request after a temporary error, as it does for a read request. Last.fm ignores a scrobble that it already has, so a retry does not make a double scrobble.

### Error handling

`LastFmError` tells you if you can retry a request:

```rust
match client.recent_tracks("username").limit(50).fetch().await {
    Ok(tracks) => println!("Success: {} tracks", tracks.len()),
    Err(e) if e.is_retryable() => {
        if let Some(retry_after) = e.retry_after() {
            tokio::time::sleep(retry_after).await;
            // Send the request again.
        }
    }
    Err(e) => eprintln!("Error: {e}"),
}
```

Print errors with `Display` (`{}`), not with `Debug` (`{:?}`). The library gives a clear message for each error through `Display`. If `main` returns a `Result`, the Rust runtime prints the error with `Debug`. To keep the clear message, handle the error in `main`:

```rust
#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}
```

## Advanced features

### Retry policy

The `retry_attempts` method of the builder sets the number of attempts. The delay grows exponentially. To control the delays, create a `RetryPolicy`. The delays have jitter by default. Call `with_jitter(false)` to turn it off.

```rust
use lastfm_client::client::RetryPolicy;
use std::time::Duration;

let exponential = RetryPolicy::exponential(3);
let linear = RetryPolicy::linear(3);
let custom = RetryPolicy::custom(
    3,                          // maximum attempts
    Duration::from_millis(200), // base delay
    Duration::from_secs(10),    // maximum delay
    true,                       // exponential backoff
)
.with_jitter(false);
```

### Rate limiting

A sliding window limits the requests. This example allows 10 requests per second:

```rust
let client = LastFmClient::builder()
    .api_key("your_key")
    .rate_limit(10, Duration::from_secs(1))
    .build_client()?;
```

### Tests with a mock client

`MockClient` returns the JSON responses that you give it. Use it to test your code without the network.

```rust
use lastfm_client::client::http::MockClient;
use std::collections::HashMap;

let mut responses = HashMap::new();
responses.insert(
    "test_url".to_string(),
    serde_json::json!({"recenttracks": {"track": []}}),
);

let mock_client = MockClient::new(responses);
```

## API reference

Each builder starts from the `client`. The comments show the result of each call.

### Recent tracks

```rust
client.recent_tracks("username")
    .limit(u32)                              // Limit the number of tracks
    .unlimited()                             // Fetch all tracks
    .since(i64)                              // Tracks since a timestamp
    .between(i64, i64)                       // Tracks between two timestamps
    .on_progress(|fetched, total| { ... })   // Progress callback
    .fetch()                                 // TrackList<RecentTrack>
    .fetch_extended()                        // TrackList<RecentTrackExtended>
    .stream()                                // Stream of Result<RecentTrack>
    .stream_extended()                       // Stream of Result<RecentTrackExtended>
    .check_currently_playing()               // Option<RecentTrack>
    .analyze(usize)                          // Statistics
    .analyze_and_print(usize)                // Statistics, printed
    .fetch_and_save(format, prefix)          // New timestamped file
    .fetch_extended_and_save(format, prefix) // New timestamped file, extended
    .fetch_and_update(file_path)             // Number of new tracks (usize)
    .fetch_extended_and_update(file_path)    // Number of new extended tracks (usize)
    // sqlite feature only:
    .fetch_and_save_sqlite(prefix)           // Path of the new .db file (String)
    .fetch_and_update_sqlite(db_path)        // Number of inserted tracks (usize)
    .fetch_extended_and_save_sqlite(prefix)  // Path of the new .db file (String)
    .fetch_extended_and_update_sqlite(db_path) // Number of inserted tracks (usize)
```

The methods of `TrackList<RecentTrack>` and `TrackList<RecentTrackExtended>` take `&self` and return new values:

| Method | Result |
|--------|--------|
| `to_set()` | `TrackList<ScoredTrack>`, with no duplicates and with play counts |
| `top_artists()` | `TrackList<ScoredArtist>` |
| `top_albums()` | `TrackList<ScoredAlbum>`, grouped by album and artist |
| `by_hour()` | `[u32; 24]`, plays per UTC hour |
| `by_date()` | `BTreeMap<NaiveDate, u32>`, plays per calendar date |
| `streak()` | `u32`, the longest streak of consecutive days |
| `without_now_playing()` | A list without the track that plays now |
| `unique_artist_count()` | `usize` |
| `unique_track_count()` | `usize` |

### Loved tracks

```rust
client.loved_tracks("username")
    .limit(u32)
    .unlimited()
    .on_progress(|fetched, total| { ... })
    .fetch()                                 // TrackList<LovedTrack>
    .analyze(usize)
    .analyze_and_print(usize)
    .fetch_and_save(format, prefix)
    .fetch_and_update(file_path)             // usize
    // sqlite feature only:
    .fetch_and_save_sqlite(prefix)           // String
    .fetch_and_update_sqlite(db_path)        // usize
```

### Top tracks, top artists and top albums

`top_tracks`, `top_artists` and `top_albums` have the same methods. This example uses `top_tracks`:

```rust
client.top_tracks("username")
    .limit(u32)
    .unlimited()
    .period(Period)
    .on_progress(|fetched, total| { ... })
    .fetch()                                 // TrackList<TopTrack>
    .fetch_and_save(format, prefix)
    .fetch_and_save_sqlite(prefix)           // sqlite feature only
```

`top_artists` returns `TrackList<TopArtist>`. `top_albums` returns `TrackList<TopAlbum>`.

### Artist, album and track details

These methods do not need a user name. Last.fm accepts any artist, album, or track name. The library encodes special characters, so names like `AC/DC` and `Simon & Garfunkel` work.

```rust
let artist = client.artist_info("Radiohead").lang("fr").fetch().await?;
println!("{}: {} listeners", artist.name, artist.listeners);

let album = client.album_info("Radiohead", "OK Computer").fetch().await?;
for track in &album.tracks {
    println!("{:?}. {}", track.rank, track.name);
}

// Add a user name to get the play count of this user and the loved state
let track = client
    .track_info("Radiohead", "Karma Police")
    .username("username")
    .fetch()
    .await?;
println!("{:?} scrobbles, loved: {:?}", track.user_play_count, track.user_loved);
```

### User info

```rust
client.user_info("username").fetch()         // UserInfo
client.user_exists("username").await?        // bool
```

### Artist info, album info and track info

```rust
client.artist_info("artist")
    .lang("fr")            // ISO 639 alpha-2 code of the biography
    .autocorrect(true)     // Let Last.fm correct a misspelled name
    .username("username")  // Add the play count of this user
    .fetch()               // ArtistInfo

client.album_info("artist", "album")
    .lang("fr")
    .autocorrect(true)
    .username("username")
    .fetch()               // AlbumInfo

client.track_info("artist", "track")
    .autocorrect(true)
    .username("username")  // Add the play count and the loved state of this user
    .fetch()               // TrackInfo
```

### Authentication and write methods (API reference)

```rust
client.auth_token().fetch()                  // String, needs the API secret
client.auth_url(&token)                      // String, no request
client.auth_session(token).fetch()           // Session { name, key, subscriber }

// These methods need the API secret and the session key
client.scrobble(Scrobble)                    // ScrobbleRequestBuilder
    .push(Scrobble)                          // Add a scrobble (50 at most)
    .send()                                  // ScrobbleResult
client.scrobble_batch(impl IntoIterator<Item = Scrobble>) // The same, from a list
client.now_playing("artist", "track")
    .album(&str)                             // Optional
    .album_artist(&str)                      // Optional
    .track_number(u32)                       // Optional
    .duration(u32)                           // Optional, in seconds
    .mbid(&str)                              // Optional
    .send()                                  // ()
client.love("artist", "track").send()        // ()
client.unlove("artist", "track").send()      // ()

Scrobble::new("artist", "track", timestamp)
    .album(&str)
    .album_artist(&str)
    .track_number(u32)
    .duration(u32)                           // In seconds
    .mbid(&str)
    .chosen_by_user(bool)
```

### Top tags

```rust
client.top_tags("username")
    .limit(u32)    // 1 to 50. The library lowers a larger value to 50.
    .fetch()       // Vec<UserTopTag>
```

### Friends

```rust
client.friends("username")
    .limit(u32)          // Results per page (default 50, maximum 200)
    .page(u32)           // Page number, from 1
    .recent_tracks(bool) // Include the recent track of each friend
    .fetch_page()        // FriendsPage
    .fetch_all()         // Vec<FriendProfile>, all pages
```

### Personal tags

```rust
client.personal_tags("username", "tag")
    .limit(u32)        // Results per page (default 50, maximum 1000)
    .page(u32)         // Page number, from 1
    .fetch_tracks()    // PersonalTaggedTracksPage
    .fetch_artists()   // PersonalTaggedArtistsPage
    .fetch_albums()    // PersonalTaggedAlbumsPage
```

### Weekly charts

```rust
client.weekly_chart_list("username").fetch()  // Vec<WeeklyChartRange>

client.weekly_track_chart("username")
    .from(u32)                 // Start Unix timestamp (optional)
    .to(u32)                   // End Unix timestamp (optional)
    .range(&WeeklyChartRange)  // Set `from` and `to` from a range
    .fetch()                   // Vec<WeeklyTrack>

client.weekly_artist_chart("username")  // Same builder, Vec<WeeklyArtist>
client.weekly_album_chart("username")   // Same builder, Vec<WeeklyAlbum>
```

### Parameter types

- `limit`: `impl Into<TrackLimit>`. Use `Some(n)` for a number of results. Use `None` or `TrackLimit::Unlimited` for all results.
- `from` and `to`: `Option<i64>`. These are Unix timestamps in seconds.
- `period`: `Option<Period>`.
- `format`: `FileFormat::Json`, `FileFormat::Csv` or `FileFormat::Ndjson`.

### Period values

| Value | Meaning |
|-------|---------|
| `Period::Overall` | All time |
| `Period::Week` | The last 7 days |
| `Period::Month` | The last month |
| `Period::ThreeMonth` | The last 3 months |
| `Period::SixMonth` | The last 6 months |
| `Period::TwelveMonth` | The last 12 months |

## Architecture

```
src/
├── client/
│   ├── lastfm.rs            # LastFmClient: one http client, one config, all builder methods
│   ├── http.rs              # HttpClient trait, ReqwestClient and MockClient
│   ├── retry.rs             # RetryClient and RetryPolicy (exponential or linear backoff)
│   └── rate_limiter.rs      # RateLimiter and RateLimitedClient (sliding window)
├── api/
│   ├── builder_ext.rs       # Shared extension traits (LimitBuilder, FetchAndSave, ...)
│   ├── constants.rs         # Names of the API methods
│   ├── fetch_utils.rs       # Generic pagination, ResourceContainer, user_params helper
│   ├── progress.rs          # Progress bar (progress feature)
│   └── user/
│       ├── recent_tracks/   # Builder, extended fetch methods and trait impls
│       ├── loved_tracks.rs
│       ├── top/             # tracks.rs, artists.rs, albums.rs, tags.rs
│       ├── info.rs
│       ├── friends.rs
│       ├── personal_tags.rs
│       └── weekly/charts.rs # Weekly chart builders
├── types/                   # Response types, TrackList<T>, Period and TrackLimit
├── config.rs                # Config and ConfigBuilder
├── error.rs                 # LastFmError with retry hints
├── analytics.rs             # TrackAnalyzable trait and AnalysisHandler
├── file_handler.rs          # JSON, NDJSON, CSV and SQLite export and load
├── csv_export.rs            # CSV writer
├── url_builder.rs           # Request URL builder
└── sqlite.rs                # SqliteExportable and SqliteLoadable (sqlite feature)
```

The design follows 3 principles:

- **Trait-based HTTP abstraction**: you can replace the HTTP client with a mock.
- **Builder pattern**: each endpoint has a builder that you can discover with auto-completion.
- **Type safety**: the response types and the options are Rust types.

## Testing

Run the test suite with all features:

```bash
cargo test --all-features
```

The tests use mock HTTP clients, so they do not need the network or an API key.

## Migration guides

### From 5.x to 6.0

Version 6.0 updates `reqwest`, `rusqlite` and `tokio`. These changes break the public API. The [changelog](CHANGELOG.md) has the full list.

1. Update your `reqwest` dependency to 0.13 if you use `LastFmError::Network` or `ReqwestClient::with_client`. Both contain `reqwest` types.
2. Update your `rusqlite` dependency to 0.43 if you implement `SqliteExportable` or `SqliteLoadable`.
3. Enable the `tokio` features that you use. This crate now enables only `time`. For `#[tokio::main]`, add `macros` and `rt-multi-thread`.
4. Check the TLS backend. The `default-tls` feature now uses `rustls` and no longer uses the TLS library of the operating system. To keep the old behavior, set `default-features = false` and enable `native-tls`.

### From 2.x to 3.0

Version 3.0 removes the `LastFMHandler` type and the `lastfm_handler` module. Use `LastFmClient`:

| 2.x (removed) | 3.0 and later |
|---|---|
| `LastFMHandler::new("user")` | `LastFmClient::new()?` |
| `handler.get_user_recent_tracks(Some(100))` | `client.recent_tracks("user").limit(100).fetch().await?` |
| `handler.get_user_recent_tracks_between(from, to, false)` | `client.recent_tracks("user").between(from, to).fetch().await?` |
| `handler.get_user_top_tracks(Some(50), Some(Period::Week))` | `client.top_tracks("user").limit(50).period(Period::Week).fetch().await?` |
| `handler.get_user_loved_tracks(Some(100))` | `client.loved_tracks("user").limit(100).fetch().await?` |

`TrackPlayInfo` moved from `lastfm_client::lastfm_handler::TrackPlayInfo` to `lastfm_client::types::TrackPlayInfo`.

## License

This project uses the MIT license. Read the [LICENSE](LICENSE) file for the full text.

## Acknowledgments

This library uses Rust and the Last.fm API.
