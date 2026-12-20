//! Last.fm `artist.*` API namespace.

use std::sync::Arc;

use crate::api::constants::{BASE_URL, METHOD_ARTIST_INFO};
use crate::api::fetch_utils::{InfoOptions, info_params};
use crate::client::HttpClient;
use crate::config::Config;
use crate::error::Result;
use crate::types::{ArtistInfo, ArtistInfoResponse};
use crate::url_builder::Url;

/// Builder for `artist.getInfo` requests
#[derive(Debug)]
pub struct ArtistInfoRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    artist: String,
    options: InfoOptions,
}

impl ArtistInfoRequestBuilder {
    pub(crate) fn new(http: Arc<dyn HttpClient>, config: Arc<Config>, artist: String) -> Self {
        Self {
            http,
            config,
            artist,
            options: InfoOptions::default(),
        }
    }

    /// Set the language of the biography, as an ISO 639 alpha-2 code (for example `"fr"`).
    #[must_use]
    pub fn lang(mut self, lang: impl Into<String>) -> Self {
        self.options.lang = Some(lang.into());
        self
    }

    /// Ask Last.fm to replace a misspelled artist name with the name that it knows.
    #[must_use]
    pub const fn autocorrect(mut self, autocorrect: bool) -> Self {
        self.options.autocorrect = Some(autocorrect);
        self
    }

    /// Add the scrobble count of this user to the result.
    #[must_use]
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.options.username = Some(username.into());
        self
    }

    /// Fetch the details of the artist.
    ///
    /// # Errors
    /// Returns an error if the HTTP request fails, the artist does not exist, or the
    /// response cannot be parsed.
    pub async fn fetch(self) -> Result<ArtistInfo> {
        let params = info_params(
            METHOD_ARTIST_INFO,
            self.config.api_key(),
            &[("artist", &self.artist)],
            &self.options,
        );
        let url = Url::new(BASE_URL).add_args(params).build();
        let value = self.http.get(&url).await?;
        let response: ArtistInfoResponse = serde_json::from_value(value)?;

        Ok(ArtistInfo::from(response))
    }
}
