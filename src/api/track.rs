//! Last.fm `track.*` API namespace.

use std::sync::Arc;

use crate::api::constants::{BASE_URL, METHOD_TRACK_INFO};
use crate::api::fetch_utils::{InfoOptions, info_params};
use crate::client::HttpClient;
use crate::config::Config;
use crate::error::Result;
use crate::types::{TrackInfo, TrackInfoResponse};
use crate::url_builder::Url;

/// Builder for `track.getInfo` requests
#[derive(Debug)]
pub struct TrackInfoRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    artist: String,
    track: String,
    options: InfoOptions,
}

impl TrackInfoRequestBuilder {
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
            options: InfoOptions::default(),
        }
    }

    /// Ask Last.fm to replace a misspelled artist or track name with the name that it knows.
    #[must_use]
    pub const fn autocorrect(mut self, autocorrect: bool) -> Self {
        self.options.autocorrect = Some(autocorrect);
        self
    }

    /// Add the scrobble count of this user and whether this user loved the track.
    #[must_use]
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.options.username = Some(username.into());
        self
    }

    /// Fetch the details of the track.
    ///
    /// # Errors
    /// Returns an error if the HTTP request fails, the track does not exist, or the
    /// response cannot be parsed.
    pub async fn fetch(self) -> Result<TrackInfo> {
        let params = info_params(
            METHOD_TRACK_INFO,
            self.config.api_key(),
            &[("artist", &self.artist), ("track", &self.track)],
            &self.options,
        );
        let url = Url::new(BASE_URL).add_args(params).build();
        let value = self.http.get(&url).await?;
        let response: TrackInfoResponse = serde_json::from_value(value)?;

        Ok(TrackInfo::from(response))
    }
}
