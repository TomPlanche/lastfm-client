//! Last.fm `album.*` API namespace.

use std::sync::Arc;

use crate::api::constants::{BASE_URL, METHOD_ALBUM_INFO};
use crate::api::fetch_utils::{InfoOptions, info_params};
use crate::client::HttpClient;
use crate::config::Config;
use crate::error::Result;
use crate::types::{AlbumInfo, AlbumInfoResponse};
use crate::url_builder::Url;

/// Builder for `album.getInfo` requests
#[derive(Debug)]
pub struct AlbumInfoRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    artist: String,
    album: String,
    options: InfoOptions,
}

impl AlbumInfoRequestBuilder {
    pub(crate) fn new(
        http: Arc<dyn HttpClient>,
        config: Arc<Config>,
        artist: String,
        album: String,
    ) -> Self {
        Self {
            http,
            config,
            artist,
            album,
            options: InfoOptions::default(),
        }
    }

    /// Set the language of the description, as an ISO 639 alpha-2 code (for example `"fr"`).
    #[must_use]
    pub fn lang(mut self, lang: impl Into<String>) -> Self {
        self.options.lang = Some(lang.into());
        self
    }

    /// Ask Last.fm to replace a misspelled artist or album name with the name that it knows.
    #[must_use]
    pub const fn autocorrect(mut self, autocorrect: bool) -> Self {
        self.options.autocorrect = Some(autocorrect);
        self
    }

    /// Add the scrobble count of this user for the album to the result.
    #[must_use]
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.options.username = Some(username.into());
        self
    }

    /// Fetch the details of the album.
    ///
    /// # Errors
    /// Returns an error if the HTTP request fails, the album does not exist, or the
    /// response cannot be parsed.
    pub async fn fetch(self) -> Result<AlbumInfo> {
        let params = info_params(
            METHOD_ALBUM_INFO,
            self.config.api_key(),
            &[("artist", &self.artist), ("album", &self.album)],
            &self.options,
        );
        let url = Url::new(BASE_URL).add_args(params).build();
        let value = self.http.get(&url).await?;
        let response: AlbumInfoResponse = serde_json::from_value(value)?;

        Ok(AlbumInfo::from(response))
    }
}
