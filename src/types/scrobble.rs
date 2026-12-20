//! Types for the authentication and the methods that change data.

use serde::Deserialize;

use crate::types::utils::{u32_from_str, vec_or_single};

// ── Internal deserialization helpers ─────────────────────────────────────────

/// Top-level envelope for auth.getToken
#[derive(Deserialize, Debug)]
pub(crate) struct AuthTokenResponse {
    pub(crate) token: String,
}

/// Top-level envelope for auth.getSession
#[derive(Deserialize, Debug)]
pub(crate) struct SessionResponse {
    session: SessionRaw,
}

#[derive(Deserialize, Debug)]
struct SessionRaw {
    name: String,
    key: String,
    #[serde(default, deserialize_with = "u32_from_str")]
    subscriber: u32,
}

#[derive(Deserialize, Debug, Default)]
pub(crate) struct IgnoredMessageRaw {
    #[serde(default, deserialize_with = "u32_from_str")]
    pub(crate) code: u32,
    #[serde(default, rename = "#text")]
    pub(crate) text: String,
}

#[derive(Deserialize, Debug, Default)]
struct TextRaw {
    #[serde(default, rename = "#text")]
    text: String,
}

/// Top-level envelope for track.scrobble
#[derive(Deserialize, Debug)]
pub(crate) struct ScrobbleResponse {
    scrobbles: ScrobblesRaw,
}

#[derive(Deserialize, Debug)]
struct ScrobblesRaw {
    #[serde(default, deserialize_with = "vec_or_single")]
    scrobble: Vec<ScrobbleRaw>,
    #[serde(rename = "@attr")]
    attr: ScrobbleAttrRaw,
}

#[derive(Deserialize, Debug)]
struct ScrobbleAttrRaw {
    #[serde(deserialize_with = "u32_from_str")]
    accepted: u32,
    #[serde(deserialize_with = "u32_from_str")]
    ignored: u32,
}

#[derive(Deserialize, Debug)]
struct ScrobbleRaw {
    #[serde(default)]
    track: TextRaw,
    #[serde(default)]
    artist: TextRaw,
    #[serde(default, deserialize_with = "u32_from_str")]
    timestamp: u32,
    #[serde(default, rename = "ignoredMessage")]
    ignored_message: IgnoredMessageRaw,
}

/// Top-level envelope for track.updateNowPlaying
#[derive(Deserialize, Debug)]
pub(crate) struct NowPlayingResponse {
    nowplaying: NowPlayingRaw,
}

#[derive(Deserialize, Debug)]
struct NowPlayingRaw {
    #[serde(default, rename = "ignoredMessage")]
    ignored_message: IgnoredMessageRaw,
}

impl NowPlayingResponse {
    /// The reason why Last.fm ignored the track, if it did
    pub(crate) fn ignored(self) -> Option<IgnoredMessage> {
        IgnoredMessage::from_raw(self.nowplaying.ignored_message)
    }
}

// ── Public types ──────────────────────────────────────────────────────────────

/// A session that Last.fm gave to a user who authorized the application.
///
/// Returned by [`auth.getSession`](https://www.last.fm/api/show/auth.getSession). The session
/// key does not expire. Keep it secret.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Session {
    /// Last.fm username
    pub name: String,
    /// Session key. Give it to [`ConfigBuilder::session_key`](crate::ConfigBuilder::session_key).
    pub key: String,
    /// Whether the user has a Last.fm Pro subscription
    pub subscriber: bool,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("name", &self.name)
            .field("key", &"<hidden>")
            .field("subscriber", &self.subscriber)
            .finish()
    }
}

impl From<SessionResponse> for Session {
    fn from(r: SessionResponse) -> Self {
        Self {
            name: r.session.name,
            key: r.session.key,
            subscriber: r.session.subscriber != 0,
        }
    }
}

/// A track to scrobble.
///
/// Last.fm accepts a scrobble with a timestamp in the last 14 days. The timestamp is the time
/// when the track started, in seconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Scrobble {
    /// Artist name
    pub artist: String,
    /// Track name
    pub track: String,
    /// Time when the track started, as a Unix timestamp
    pub timestamp: u32,
    /// Album name
    pub album: Option<String>,
    /// Album artist, if it is not the artist of the track
    pub album_artist: Option<String>,
    /// Position of the track in the album
    pub track_number: Option<u32>,
    /// Duration of the track in seconds
    pub duration: Option<u32>,
    /// `MusicBrainz` ID of the track
    pub mbid: Option<String>,
    /// Whether the user chose the track (`true`), or a recommendation system chose it
    /// (`false`)
    pub chosen_by_user: Option<bool>,
}

impl Scrobble {
    /// Create a scrobble with the three values that Last.fm requires.
    #[must_use]
    pub fn new(artist: impl Into<String>, track: impl Into<String>, timestamp: u32) -> Self {
        Self {
            artist: artist.into(),
            track: track.into(),
            timestamp,
            album: None,
            album_artist: None,
            track_number: None,
            duration: None,
            mbid: None,
            chosen_by_user: None,
        }
    }

    /// Set the album name.
    #[must_use]
    pub fn album(mut self, album: impl Into<String>) -> Self {
        self.album = Some(album.into());
        self
    }

    /// Set the album artist.
    #[must_use]
    pub fn album_artist(mut self, album_artist: impl Into<String>) -> Self {
        self.album_artist = Some(album_artist.into());
        self
    }

    /// Set the position of the track in the album.
    #[must_use]
    pub const fn track_number(mut self, track_number: u32) -> Self {
        self.track_number = Some(track_number);
        self
    }

    /// Set the duration of the track in seconds.
    #[must_use]
    pub const fn duration(mut self, duration: u32) -> Self {
        self.duration = Some(duration);
        self
    }

    /// Set the `MusicBrainz` ID of the track.
    #[must_use]
    pub fn mbid(mut self, mbid: impl Into<String>) -> Self {
        self.mbid = Some(mbid.into());
        self
    }

    /// Say whether the user chose the track.
    #[must_use]
    pub const fn chosen_by_user(mut self, chosen_by_user: bool) -> Self {
        self.chosen_by_user = Some(chosen_by_user);
        self
    }
}

/// The reason why Last.fm ignored a scrobble or a now playing update.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct IgnoredMessage {
    /// Last.fm code. For example `1` is "artist ignored" and `3` is "timestamp too old".
    pub code: u32,
    /// Message of Last.fm. It can be empty.
    pub message: String,
}

impl IgnoredMessage {
    /// The code `0` means that Last.fm did not ignore the item.
    fn from_raw(raw: IgnoredMessageRaw) -> Option<Self> {
        (raw.code != 0).then_some(Self {
            code: raw.code,
            message: raw.text,
        })
    }
}

/// The result of Last.fm for one scrobble of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScrobbleOutcome {
    /// Artist name, as Last.fm has it after corrections
    pub artist: String,
    /// Track name, as Last.fm has it after corrections
    pub track: String,
    /// Timestamp of the scrobble
    pub timestamp: u32,
    /// The reason why Last.fm ignored the scrobble, or `None` if it accepted it
    pub ignored: Option<IgnoredMessage>,
}

/// The result of a `track.scrobble` request.
///
/// Returned by [`track.scrobble`](https://www.last.fm/api/show/track.scrobble).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScrobbleResult {
    /// Number of scrobbles that Last.fm accepted
    pub accepted: u32,
    /// Number of scrobbles that Last.fm ignored
    pub ignored: u32,
    /// The result for each scrobble, in the order of the request
    pub scrobbles: Vec<ScrobbleOutcome>,
}

impl From<ScrobbleResponse> for ScrobbleResult {
    fn from(r: ScrobbleResponse) -> Self {
        Self {
            accepted: r.scrobbles.attr.accepted,
            ignored: r.scrobbles.attr.ignored,
            scrobbles: r
                .scrobbles
                .scrobble
                .into_iter()
                .map(|s| ScrobbleOutcome {
                    artist: s.artist.text,
                    track: s.track.text,
                    timestamp: s.timestamp,
                    ignored: IgnoredMessage::from_raw(s.ignored_message),
                })
                .collect(),
        }
    }
}
