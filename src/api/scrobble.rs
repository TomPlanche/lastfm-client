//! Last.fm `track.*` methods that change data: scrobble, now playing, love and unlove.
//!
//! These methods need an API secret and the session key of the user. See
//! [`ConfigBuilder::api_secret`](crate::ConfigBuilder::api_secret) and
//! [`ConfigBuilder::session_key`](crate::ConfigBuilder::session_key).

use std::sync::Arc;

use crate::api::constants::{
    BASE_URL, METHOD_TRACK_LOVE, METHOD_TRACK_SCROBBLE, METHOD_TRACK_UNLOVE,
    METHOD_TRACK_UPDATE_NOW_PLAYING,
};
use crate::api::signature::signed_params;
use crate::client::HttpClient;
use crate::config::Config;
use crate::error::{LastFmError, Result};
use crate::types::{NowPlayingResponse, Scrobble, ScrobbleResponse, ScrobbleResult};

/// The most scrobbles that Last.fm accepts in one request
pub const MAX_SCROBBLES_PER_REQUEST: usize = 50;

/// Builder for `track.scrobble` requests
#[derive(Debug)]
pub struct ScrobbleRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    scrobbles: Vec<Scrobble>,
}

impl ScrobbleRequestBuilder {
    pub(crate) fn new(
        http: Arc<dyn HttpClient>,
        config: Arc<Config>,
        scrobbles: Vec<Scrobble>,
    ) -> Self {
        Self {
            http,
            config,
            scrobbles,
        }
    }

    /// Add a scrobble to the request.
    #[must_use]
    pub fn push(mut self, scrobble: Scrobble) -> Self {
        self.scrobbles.push(scrobble);
        self
    }

    /// Send the scrobbles to Last.fm.
    ///
    /// A request has 1 to 50 scrobbles. Last.fm can ignore a scrobble, for example if the
    /// timestamp is too old. In this case the request succeeds, and the result shows the
    /// reason for each ignored scrobble.
    ///
    /// # Errors
    /// Returns an error if the request has no scrobble or more than 50, the API secret or
    /// the session key is not set, the HTTP request fails, or the response cannot be parsed.
    pub async fn send(self) -> Result<ScrobbleResult> {
        if self.scrobbles.is_empty() || self.scrobbles.len() > MAX_SCROBBLES_PER_REQUEST {
            return Err(LastFmError::Config(format!(
                "a scrobble request needs 1 to {MAX_SCROBBLES_PER_REQUEST} scrobbles, not {}",
                self.scrobbles.len()
            )));
        }

        let mut extra = Vec::new();
        for (index, scrobble) in self.scrobbles.iter().enumerate() {
            let mut add =
                |name: &str, value: String| extra.push((format!("{name}[{index}]"), value));

            add("artist", scrobble.artist.clone());
            add("track", scrobble.track.clone());
            add("timestamp", scrobble.timestamp.to_string());
            if let Some(album) = &scrobble.album {
                add("album", album.clone());
            }
            if let Some(album_artist) = &scrobble.album_artist {
                add("albumArtist", album_artist.clone());
            }
            if let Some(track_number) = scrobble.track_number {
                add("trackNumber", track_number.to_string());
            }
            if let Some(duration) = scrobble.duration {
                add("duration", duration.to_string());
            }
            if let Some(mbid) = &scrobble.mbid {
                add("mbid", mbid.clone());
            }
            if let Some(chosen_by_user) = scrobble.chosen_by_user {
                add("chosenByUser", u8::from(chosen_by_user).to_string());
            }
        }

        let form = signed_params(&self.config, METHOD_TRACK_SCROBBLE, extra, true)?;
        let value = self.http.post(BASE_URL, &form).await?;
        let response: ScrobbleResponse = serde_json::from_value(value)?;

        Ok(ScrobbleResult::from(response))
    }
}

/// Builder for `track.updateNowPlaying` requests
#[derive(Debug)]
pub struct NowPlayingRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    artist: String,
    track: String,
    album: Option<String>,
    album_artist: Option<String>,
    track_number: Option<u32>,
    duration: Option<u32>,
    mbid: Option<String>,
}

impl NowPlayingRequestBuilder {
    pub(crate) fn new(
        http: Arc<dyn HttpClient>,
        config: Arc<Config>,
        artist: String,
        track: String,
    ) -> Self {
        Self {
            http,
            config,
            artist,
            track,
            album: None,
            album_artist: None,
            track_number: None,
            duration: None,
            mbid: None,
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

    /// Tell Last.fm which track the user plays now.
    ///
    /// # Errors
    /// Returns an error if the API secret or the session key is not set, the HTTP request
    /// fails, the response cannot be parsed, or Last.fm ignores the track. In the last case
    /// the error is [`LastFmError::Api`] with the code of Last.fm.
    pub async fn send(self) -> Result<()> {
        let mut extra = vec![
            ("artist".to_string(), self.artist),
            ("track".to_string(), self.track),
        ];
        if let Some(album) = self.album {
            extra.push(("album".to_string(), album));
        }
        if let Some(album_artist) = self.album_artist {
            extra.push(("albumArtist".to_string(), album_artist));
        }
        if let Some(track_number) = self.track_number {
            extra.push(("trackNumber".to_string(), track_number.to_string()));
        }
        if let Some(duration) = self.duration {
            extra.push(("duration".to_string(), duration.to_string()));
        }
        if let Some(mbid) = self.mbid {
            extra.push(("mbid".to_string(), mbid));
        }

        let form = signed_params(&self.config, METHOD_TRACK_UPDATE_NOW_PLAYING, extra, true)?;
        let value = self.http.post(BASE_URL, &form).await?;
        let response: NowPlayingResponse = serde_json::from_value(value)?;

        match response.ignored() {
            None => Ok(()),
            Some(ignored) => Err(LastFmError::Api {
                method: METHOD_TRACK_UPDATE_NOW_PLAYING.to_string(),
                message: ignored.message,
                error_code: ignored.code,
                retryable: false,
            }),
        }
    }
}

/// Builder for `track.love` and `track.unlove` requests
#[derive(Debug)]
pub struct LoveRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    artist: String,
    track: String,
    love: bool,
}

impl LoveRequestBuilder {
    pub(crate) fn new(
        http: Arc<dyn HttpClient>,
        config: Arc<Config>,
        artist: String,
        track: String,
        love: bool,
    ) -> Self {
        Self {
            http,
            config,
            artist,
            track,
            love,
        }
    }

    /// Love the track (`track.love`), or remove the love (`track.unlove`).
    ///
    /// # Errors
    /// Returns an error if the API secret or the session key is not set, the HTTP request
    /// fails, or Last.fm does not know the track.
    pub async fn send(self) -> Result<()> {
        let method = if self.love {
            METHOD_TRACK_LOVE
        } else {
            METHOD_TRACK_UNLOVE
        };
        let extra = [
            ("artist".to_string(), self.artist),
            ("track".to_string(), self.track),
        ];

        let form = signed_params(&self.config, method, extra, true)?;
        self.http.post(BASE_URL, &form).await?;

        Ok(())
    }
}
