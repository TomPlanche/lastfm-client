//! Last.fm `auth.*` API namespace.
//!
//! The authentication has 3 steps:
//!
//! 1. Call [`LastFmClient::auth_token`](crate::LastFmClient::auth_token) to get a token.
//! 2. Send the user to the URL of [`LastFmClient::auth_url`](crate::LastFmClient::auth_url).
//!    The user authorizes the application on the Last.fm site.
//! 3. Call [`LastFmClient::auth_session`](crate::LastFmClient::auth_session) with the same
//!    token to get a session key.

use std::sync::Arc;

use crate::api::constants::{BASE_URL, METHOD_AUTH_GET_SESSION, METHOD_AUTH_GET_TOKEN};
use crate::api::signature::signed_params;
use crate::client::HttpClient;
use crate::config::Config;
use crate::error::Result;
use crate::types::{AuthTokenResponse, Session, SessionResponse};
use crate::url_builder::Url;

/// Builder for `auth.getToken` requests
#[derive(Debug)]
pub struct AuthTokenRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
}

impl AuthTokenRequestBuilder {
    pub(crate) fn new(http: Arc<dyn HttpClient>, config: Arc<Config>) -> Self {
        Self { http, config }
    }

    /// Fetch a token. The token is valid for 60 minutes and works only once.
    ///
    /// # Errors
    /// Returns an error if the API secret is not set, the HTTP request fails, or the
    /// response cannot be parsed.
    pub async fn fetch(self) -> Result<String> {
        let params = signed_params(&self.config, METHOD_AUTH_GET_TOKEN, [], false)?;
        let url = Url::new(BASE_URL).add_args(params).build();
        let value = self.http.get(&url).await?;
        let response: AuthTokenResponse = serde_json::from_value(value)?;

        Ok(response.token)
    }
}

/// Builder for `auth.getSession` requests
#[derive(Debug)]
pub struct AuthSessionRequestBuilder {
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    token: String,
}

impl AuthSessionRequestBuilder {
    pub(crate) fn new(http: Arc<dyn HttpClient>, config: Arc<Config>, token: String) -> Self {
        Self {
            http,
            config,
            token,
        }
    }

    /// Fetch the session of the user who authorized the token.
    ///
    /// # Errors
    /// Returns an error if the API secret is not set, the user did not authorize the token
    /// (Last.fm error 14), the token is not valid (error 4) or expired (error 15), the HTTP
    /// request fails, or the response cannot be parsed.
    pub async fn fetch(self) -> Result<Session> {
        let params = signed_params(
            &self.config,
            METHOD_AUTH_GET_SESSION,
            [("token".to_string(), self.token)],
            false,
        )?;
        let url = Url::new(BASE_URL).add_args(params).build();
        let value = self.http.get(&url).await?;
        let response: SessionResponse = serde_json::from_value(value)?;

        Ok(Session::from(response))
    }
}

/// Build the URL where the user authorizes the application.
pub(crate) fn auth_url(config: &Config, token: &str) -> String {
    let mut params = crate::url_builder::QueryParams::new();
    params.insert("api_key".to_string(), config.api_key().to_string());
    params.insert("token".to_string(), token.to_string());

    Url::new(AUTH_URL).add_args(params).build()
}

/// The page where the user authorizes the application
const AUTH_URL: &str = "https://www.last.fm/api/auth/";
