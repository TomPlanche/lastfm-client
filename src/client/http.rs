use async_trait::async_trait;
use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

use crate::config::Config;
use crate::error::{LastFmError, LastFmErrorResponse, Result};
use crate::url_builder::QueryParams;

/// Last.fm error code for "Rate limit exceeded"
const RATE_LIMIT_ERROR_CODE: u32 = 29;

/// Default delay before a retry when Last.fm returns error code 29
///
/// [`crate::ConfigBuilder::api_rate_limit_delay`] changes this delay.
pub(crate) const RATE_LIMIT_DEFAULT_DELAY: Duration = Duration::from_mins(1);

/// Query parameters whose values must never appear in logs
const SECRET_PARAMS: &[&str] = &["api_key"];

/// Determine if a Last.fm API error code is retryable
///
/// Based on Last.fm API documentation:
/// - <https://www.last.fm/api/errorcodes>
/// - <https://lastfm-docs.github.io/api-docs/codes>
const fn is_api_error_retryable(error_code: u32) -> bool {
    matches!(
        error_code,
        8  // Operation failed (temporary server issue)
        | 11  // Service Offline (temporary maintenance)
        | 16  // Temporary error processing request
        | 29 // Rate limit exceeded
    )
}

/// Extract the Last.fm API method name from a URL
///
/// Parses the URL query parameters to find the "method" parameter.
/// Returns "unknown" if the method cannot be extracted.
fn extract_method_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| {
            url.query_pairs()
                .find(|(key, _)| key == "method")
                .map(|(_, value)| value.to_string())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// Return a copy of `url` that is safe to log: the values of the secret
/// query parameters (such as `api_key`) are replaced with `REDACTED`.
///
/// If `url` cannot be parsed, a fixed placeholder is returned, so that a
/// secret in a malformed URL cannot leak either.
pub(crate) fn redact_url(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        return "<invalid url>".to_string();
    };

    if parsed.query().is_some() {
        let pairs: Vec<(String, String)> = parsed
            .query_pairs()
            .map(|(key, value)| {
                let value = if SECRET_PARAMS.contains(&key.as_ref()) {
                    "REDACTED".to_string()
                } else {
                    value.into_owned()
                };
                (key.into_owned(), value)
            })
            .collect();
        parsed.query_pairs_mut().clear().extend_pairs(pairs);
    }

    parsed.into()
}

/// Parse the value of a `Retry-After` header
///
/// The value is a number of seconds (`120`) or an HTTP date
/// (`Wed, 21 Oct 2015 07:28:00 GMT`). For a date, the delay is the time from
/// `now` to this date, or zero if the date is in the past.
/// Returns `None` if the value has neither format.
fn parse_retry_after(value: &str, now: chrono::DateTime<chrono::Utc>) -> Option<Duration> {
    let value = value.trim();

    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }

    let date = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    Some(
        date.with_timezone(&chrono::Utc)
            .signed_duration_since(now)
            .to_std()
            .unwrap_or(Duration::ZERO),
    )
}

/// Convert a Last.fm error payload (`{"error": <code>, "message": "..."}`)
/// into a [`LastFmError`].
///
/// Returns `None` if `json` is not an error payload. Error code 29 becomes
/// [`LastFmError::RateLimited`] with `rate_limit_delay` as its delay. Every
/// other code becomes [`LastFmError::Api`].
fn api_error_from_json(
    json: &serde_json::Value,
    url: &str,
    rate_limit_delay: Duration,
) -> Option<LastFmError> {
    json.get("error")?;
    let error = LastFmErrorResponse::deserialize(json).ok()?;

    if error.error == RATE_LIMIT_ERROR_CODE {
        return Some(LastFmError::RateLimited {
            retry_after: Some(rate_limit_delay),
        });
    }

    Some(LastFmError::Api {
        method: extract_method_from_url(url),
        message: error.message,
        error_code: error.error,
        retryable: is_api_error_retryable(error.error),
    })
}

/// HTTP client abstraction for making API requests
#[async_trait]
// `async_trait` adds `#[must_use]` to the boxed future that it returns.
#[allow(clippy::double_must_use)]
pub trait HttpClient: Send + Sync + std::fmt::Debug {
    /// Perform a GET request and return the response as JSON
    async fn get(&self, url: &str) -> Result<serde_json::Value>;

    /// Perform a POST request with a form body and return the response as JSON
    ///
    /// Last.fm needs POST requests for the methods that change data. The default
    /// implementation returns an error, so an existing implementation of this trait keeps
    /// compiling. It then cannot call these methods.
    ///
    /// # Errors
    /// The default implementation always returns [`LastFmError::Config`].
    async fn post(&self, url: &str, form: &QueryParams) -> Result<serde_json::Value> {
        let _ = (url, form);
        Err(LastFmError::Config(
            "this HTTP client does not support POST requests".to_string(),
        ))
    }
}

/// Production HTTP client using reqwest
#[derive(Debug)]
pub struct ReqwestClient {
    client: reqwest::Client,
    rate_limit_delay: Duration,
}

impl ReqwestClient {
    /// Create a client with the reqwest defaults (no timeout, reqwest user agent)
    ///
    /// Prefer [`ReqwestClient::from_config`], which applies the timeout and the
    /// user agent of a [`Config`].
    ///
    /// # Panics
    /// Panics if the underlying HTTP client cannot be constructed.
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .build()
                .expect("failed to build reqwest client"),
            rate_limit_delay: RATE_LIMIT_DEFAULT_DELAY,
        }
    }

    /// Create a client that applies the timeout, the user agent and the API
    /// rate limit delay of `config`
    ///
    /// # Errors
    /// Returns [`LastFmError::Network`] if the underlying HTTP client cannot be
    /// constructed (for example, if the TLS backend cannot start).
    pub fn from_config(config: &Config) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(config.timeout())
            .user_agent(config.user_agent())
            .build()?;

        Ok(Self {
            client,
            rate_limit_delay: config.api_rate_limit_delay(),
        })
    }

    /// Create a new client with an existing reqwest client
    #[must_use]
    pub const fn with_client(client: reqwest::Client) -> Self {
        Self {
            client,
            rate_limit_delay: RATE_LIMIT_DEFAULT_DELAY,
        }
    }
}

impl Default for ReqwestClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestClient {
    /// Read the response of a request: rate limit, HTTP status, JSON body and API error
    async fn read_response(
        &self,
        response: reqwest::Response,
        url: &str,
    ) -> Result<serde_json::Value> {
        let status = response.status();

        // Check for rate limiting via HTTP 429
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            // The Retry-After header can hold seconds or an HTTP date
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| parse_retry_after(v, chrono::Utc::now()));

            return Err(LastFmError::RateLimited { retry_after });
        }

        let body_text = response.text().await?;
        let parsed = serde_json::from_str::<serde_json::Value>(&body_text);

        if !status.is_success() {
            tracing::debug!(
                status = status.as_u16(),
                url = %redact_url(url),
                body = %body_text,
                "Last.fm returned an HTTP error"
            );

            // Last.fm usually puts an error payload in the body
            if let Some(error) = parsed
                .as_ref()
                .ok()
                .and_then(|json| api_error_from_json(json, url, self.rate_limit_delay))
            {
                return Err(error);
            }

            return Err(LastFmError::Http {
                status: status.as_u16(),
                source: None,
            });
        }

        match parsed {
            Ok(json) => {
                // Last.fm can also return an error payload with HTTP 200
                if let Some(error) = api_error_from_json(&json, url, self.rate_limit_delay) {
                    return Err(error);
                }

                Ok(json)
            }
            Err(err) => {
                tracing::debug!(
                    url = %redact_url(url),
                    error = %err,
                    body = %body_text,
                    "Last.fm response is not valid JSON"
                );
                Err(err.into())
            }
        }
    }
}

#[async_trait]
impl HttpClient for ReqwestClient {
    async fn get(&self, url: &str) -> Result<serde_json::Value> {
        let response = self.client.get(url).send().await?;
        self.read_response(response, url).await
    }

    async fn post(&self, url: &str, form: &QueryParams) -> Result<serde_json::Value> {
        // The body holds the API key, the session key and the signature, so the code never
        // logs it. The `url` does not hold them.
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        let response = self
            .client
            .post(url)
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(body)
            .send()
            .await?;

        // The method is in the body, not in the URL. An error and a log line name the method
        // from the URL, so this URL has the method (and no secret) for them.
        let named_url = form.get("method").map_or_else(
            || url.to_string(),
            |method| {
                crate::url_builder::Url::new(url)
                    .add_args(QueryParams::from([("method".to_string(), method.clone())]))
                    .build()
            },
        );
        self.read_response(response, &named_url).await
    }
}

/// Mock HTTP client for testing
#[derive(Debug, Clone)]
pub struct MockClient {
    responses: HashMap<String, serde_json::Value>,
}

impl MockClient {
    /// Create a new empty mock client
    #[must_use]
    pub fn new() -> Self {
        Self {
            responses: HashMap::new(),
        }
    }

    /// Add a mock response for the given API method
    #[must_use]
    pub fn with_response(mut self, method: &str, data: serde_json::Value) -> Self {
        self.responses.insert(method.to_string(), data);
        self
    }
}

impl Default for MockClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl HttpClient for MockClient {
    async fn get(&self, url: &str) -> Result<serde_json::Value> {
        // Extract method from URL query parameters
        let url_obj = url::Url::parse(url)?;

        let method = url_obj
            .query_pairs()
            .find(|(key, _)| key == "method")
            .map(|(_, value)| value.to_string())
            .ok_or_else(|| LastFmError::Config("No method parameter in mock URL".to_string()))?;

        let json =
            self.responses.get(&method).cloned().ok_or_else(|| {
                LastFmError::Config(format!("No mock response for method: {method}"))
            })?;

        // Last.fm returns errors with HTTP 200, so the mock does the same check
        if let Some(error) = api_error_from_json(&json, url, RATE_LIMIT_DEFAULT_DELAY) {
            return Err(error);
        }

        Ok(json)
    }

    async fn post(&self, url: &str, form: &QueryParams) -> Result<serde_json::Value> {
        // The method is in the form body, as for a real request
        let method = form
            .get("method")
            .ok_or_else(|| LastFmError::Config("No method parameter in mock form".to_string()))?;

        let json =
            self.responses.get(method).cloned().ok_or_else(|| {
                LastFmError::Config(format!("No mock response for method: {method}"))
            })?;

        if let Some(error) = api_error_from_json(&json, url, RATE_LIMIT_DEFAULT_DELAY) {
            return Err(error);
        }

        Ok(json)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn test_mock_client_with_response() {
        let mock = MockClient::new().with_response(
            "user.getrecenttracks",
            json!({
                "recenttracks": {
                    "track": [],
                    "@attr": {
                        "user": "test",
                        "totalPages": "0",
                        "page": "1",
                        "perPage": "50",
                        "total": "0"
                    }
                }
            }),
        );

        let response = mock
            .get("http://example.com?method=user.getrecenttracks")
            .await
            .unwrap();

        assert!(response.is_object());
        assert!(response["recenttracks"].is_object());
    }

    #[tokio::test]
    async fn test_mock_client_missing_method() {
        let mock = MockClient::new();

        let result = mock
            .get("http://example.com?method=user.getrecenttracks")
            .await;

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), LastFmError::Config(_)));
    }

    #[tokio::test]
    async fn test_mock_client_invalid_url() {
        let mock = MockClient::new();

        let result = mock.get("not a valid url").await;

        assert!(result.is_err());
    }

    #[test]
    fn test_redact_url_hides_api_key() {
        let redacted = redact_url(
            "https://ws.audioscrobbler.com/2.0/?method=user.getinfo&api_key=secret123&user=rj",
        );

        assert!(!redacted.contains("secret123"));
        assert!(redacted.contains("api_key=REDACTED"));
        assert!(redacted.contains("method=user.getinfo"));
        assert!(redacted.contains("user=rj"));
    }

    #[test]
    fn test_redact_url_without_query() {
        assert_eq!(
            redact_url("https://ws.audioscrobbler.com/2.0/"),
            "https://ws.audioscrobbler.com/2.0/"
        );
    }

    #[test]
    fn test_redact_url_invalid() {
        assert_eq!(redact_url("not a url api_key=secret"), "<invalid url>");
    }

    #[test]
    fn test_api_error_from_json() {
        let url = "https://example.com/?method=user.getinfo";

        assert!(
            api_error_from_json(&json!({ "user": {} }), url, RATE_LIMIT_DEFAULT_DELAY).is_none()
        );

        let error = api_error_from_json(
            &json!({ "error": 8, "message": "Failed" }),
            url,
            RATE_LIMIT_DEFAULT_DELAY,
        )
        .unwrap();
        assert!(matches!(
            error,
            LastFmError::Api { ref method, error_code: 8, retryable: true, .. } if method == "user.getinfo"
        ));

        let error = api_error_from_json(
            &json!({ "error": 29, "message": "Slow down" }),
            url,
            Duration::from_secs(7),
        )
        .unwrap();
        assert!(matches!(
            error,
            LastFmError::RateLimited { retry_after: Some(delay) } if delay == Duration::from_secs(7)
        ));
    }

    #[test]
    fn test_parse_retry_after() {
        let now = chrono::DateTime::parse_from_rfc2822("Wed, 21 Oct 2015 07:28:00 GMT")
            .unwrap()
            .with_timezone(&chrono::Utc);

        assert_eq!(
            parse_retry_after("120", now),
            Some(Duration::from_secs(120))
        );
        assert_eq!(parse_retry_after(" 5 ", now), Some(Duration::from_secs(5)));
        assert_eq!(
            parse_retry_after("Wed, 21 Oct 2015 07:30:30 GMT", now),
            Some(Duration::from_secs(150))
        );
        // A date in the past means "retry now"
        assert_eq!(
            parse_retry_after("Wed, 21 Oct 2015 07:00:00 GMT", now),
            Some(Duration::ZERO)
        );
        assert_eq!(parse_retry_after("soon", now), None);
        assert_eq!(parse_retry_after("-5", now), None);
    }

    #[test]
    fn test_reqwest_client_from_config() {
        let config = crate::ConfigBuilder::new()
            .api_key("test_key")
            .timeout(Duration::from_secs(5))
            .user_agent("my-app/1.0")
            .build()
            .unwrap();

        assert!(ReqwestClient::from_config(&config).is_ok());
    }
}
