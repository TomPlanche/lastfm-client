use crate::client::HttpClient;
use crate::error::Result;
use crate::url_builder::QueryParams;
use async_trait::async_trait;
use std::time::Duration;

/// Return a pseudo-random number in `[0, 1)`.
///
/// Each `RandomState` has new random keys, so each call gives a different
/// value. This is enough for retry jitter and needs no extra dependency.
fn random_fraction() -> f64 {
    use std::hash::{BuildHasher, Hasher};

    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u8(0);
    // Keep the 53 high bits: an `f64` represents them exactly.
    #[allow(clippy::cast_precision_loss)]
    let fraction = (hasher.finish() >> 11) as f64 / (1_u64 << 53) as f64;
    fraction
}

/// Retry policy configuration
///
/// By default, every policy adds jitter to its delays: see [`RetryPolicy::delay`].
#[derive(Debug, Clone)]
pub struct RetryPolicy {
    max_attempts: u32,
    base_delay: Duration,
    max_delay: Duration,
    exponential: bool,
    jitter: bool,
}

impl RetryPolicy {
    /// Create an exponential backoff retry policy
    ///
    /// Delays increase exponentially: `base_delay` * 2^attempt
    ///
    /// # Example
    /// ```
    /// use lastfm_client::client::RetryPolicy;
    ///
    /// let policy = RetryPolicy::exponential(3); // Max 3 retries
    /// ```
    #[must_use]
    pub const fn exponential(max_attempts: u32) -> Self {
        Self {
            max_attempts,
            base_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(30),
            exponential: true,
            jitter: true,
        }
    }

    /// Create a linear backoff retry policy
    ///
    /// Delays increase linearly: `base_delay` * attempt
    ///
    /// # Example
    /// ```
    /// use lastfm_client::client::RetryPolicy;
    ///
    /// let policy = RetryPolicy::linear(3); // Max 3 retries
    /// ```
    #[must_use]
    pub const fn linear(max_attempts: u32) -> Self {
        Self {
            max_attempts,
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(10),
            exponential: false,
            jitter: true,
        }
    }

    /// Create a custom retry policy
    #[must_use]
    pub const fn custom(
        max_attempts: u32,
        base_delay: Duration,
        max_delay: Duration,
        exponential: bool,
    ) -> Self {
        Self {
            max_attempts,
            base_delay,
            max_delay,
            exponential,
            jitter: true,
        }
    }

    /// Enable or disable the jitter of the delays
    ///
    /// Jitter is enabled by default. Without jitter, clients that fail at the
    /// same time also retry at the same time, and they can overload the API again.
    ///
    /// # Example
    /// ```
    /// use lastfm_client::client::RetryPolicy;
    ///
    /// let policy = RetryPolicy::exponential(3).with_jitter(false);
    /// ```
    #[must_use]
    pub const fn with_jitter(mut self, jitter: bool) -> Self {
        self.jitter = jitter;
        self
    }

    /// Whether this policy adds jitter to its delays
    #[must_use]
    pub const fn jitter(&self) -> bool {
        self.jitter
    }

    /// Calculate the backoff delay for a given attempt, without jitter
    ///
    /// This is the maximum delay that [`RetryPolicy::delay`] can return.
    #[must_use]
    pub fn backoff(&self, attempt: u32) -> Duration {
        if self.exponential {
            let delay = self.base_delay * 2_u32.saturating_pow(attempt);
            delay.min(self.max_delay)
        } else {
            (self.base_delay * attempt).min(self.max_delay)
        }
    }

    /// Calculate the delay to wait before a given attempt
    ///
    /// With jitter (the default), the delay is a random value between half
    /// of [`RetryPolicy::backoff`] and the full backoff. Without jitter, the
    /// delay is equal to the backoff.
    #[must_use]
    pub fn delay(&self, attempt: u32) -> Duration {
        let backoff = self.backoff(attempt);
        if !self.jitter {
            return backoff;
        }

        let half = backoff / 2;
        half + half.mul_f64(random_fraction())
    }

    /// Get maximum number of attempts
    #[must_use]
    pub const fn max_attempts(&self) -> u32 {
        self.max_attempts
    }
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self::exponential(3)
    }
}

/// HTTP client wrapper that adds retry logic
pub struct RetryClient<C> {
    inner: C,
    policy: RetryPolicy,
}

impl<C: std::fmt::Debug> std::fmt::Debug for RetryClient<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetryClient")
            .field("inner", &self.inner)
            .field("policy", &self.policy)
            .finish()
    }
}

impl<C> RetryClient<C> {
    /// Create a new retry client wrapping an existing HTTP client
    pub const fn new(inner: C, policy: RetryPolicy) -> Self {
        Self { inner, policy }
    }

    /// Get a reference to the inner client
    pub const fn inner(&self) -> &C {
        &self.inner
    }

    /// Get a reference to the retry policy
    pub const fn policy(&self) -> &RetryPolicy {
        &self.policy
    }
}

#[async_trait]
impl<C: HttpClient + Send + Sync> HttpClient for RetryClient<C> {
    async fn get(&self, url: &str) -> Result<serde_json::Value> {
        self.with_retries(|| self.inner.get(url)).await
    }

    /// A POST request uses the same retry policy as a GET request. Last.fm ignores a scrobble
    /// that it already has (same artist, track and time), and the other write methods
    /// give the same result when they run again.
    async fn post(&self, url: &str, form: &QueryParams) -> Result<serde_json::Value> {
        self.with_retries(|| self.inner.post(url, form)).await
    }
}

impl<C: HttpClient + Send + Sync> RetryClient<C> {
    /// Run `request`, and run it again if the error is retryable and attempts remain.
    async fn with_retries<F, Fut>(&self, request: F) -> Result<serde_json::Value>
    where
        F: Fn() -> Fut + Send,
        Fut: std::future::Future<Output = Result<serde_json::Value>> + Send,
    {
        let mut attempts = 0;

        loop {
            match request().await {
                Ok(response) => return Ok(response),
                Err(e) if e.is_retryable() && attempts < self.policy.max_attempts => {
                    attempts += 1;

                    let delay = e
                        .retry_after()
                        .unwrap_or_else(|| self.policy.delay(attempts));

                    tracing::debug!(
                        attempt = attempts,
                        max_attempts = self.policy.max_attempts,
                        ?delay,
                        error = %e,
                        "retrying Last.fm request"
                    );

                    tokio::time::sleep(delay).await;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exponential_backoff() {
        let policy = RetryPolicy::exponential(3);

        assert_eq!(policy.backoff(0), Duration::from_millis(100));
        assert_eq!(policy.backoff(1), Duration::from_millis(200));
        assert_eq!(policy.backoff(2), Duration::from_millis(400));
        assert_eq!(policy.backoff(3), Duration::from_millis(800));
        assert_eq!(policy.backoff(10), Duration::from_secs(30)); // Max delay
    }

    #[test]
    fn test_linear_backoff() {
        let policy = RetryPolicy::linear(3);

        assert_eq!(policy.backoff(1), Duration::from_secs(1));
        assert_eq!(policy.backoff(2), Duration::from_secs(2));
        assert_eq!(policy.backoff(3), Duration::from_secs(3));
        assert_eq!(policy.backoff(20), Duration::from_secs(10)); // Max delay
    }

    #[test]
    fn test_custom_policy() {
        let policy =
            RetryPolicy::custom(5, Duration::from_millis(500), Duration::from_secs(5), true);

        assert_eq!(policy.max_attempts(), 5);
        assert_eq!(policy.backoff(0), Duration::from_millis(500));
        assert_eq!(policy.backoff(1), Duration::from_secs(1));
    }

    #[tokio::test]
    async fn test_retry_client_success() {
        use crate::client::MockClient;
        use serde_json::json;

        let mock = MockClient::new().with_response("test.method", json!({"success": true}));

        let retry_client = RetryClient::new(mock, RetryPolicy::exponential(3));

        let result = retry_client
            .get("http://example.com?method=test.method")
            .await;
        assert!(result.is_ok());
    }

    #[test]
    fn test_random_fraction_range() {
        for _ in 0..1_000 {
            let fraction = random_fraction();
            assert!((0.0..1.0).contains(&fraction), "{fraction}");
        }
    }

    #[test]
    fn test_delay_with_jitter() {
        let policy = RetryPolicy::exponential(3);
        assert!(policy.jitter());

        let backoff = policy.backoff(3);
        let delays: Vec<Duration> = (0..100).map(|_| policy.delay(3)).collect();

        for delay in &delays {
            assert!(*delay >= backoff / 2 && *delay <= backoff, "{delay:?}");
        }
        // 100 random delays must not all be equal
        assert!(delays.iter().any(|delay| *delay != delays[0]));
    }

    #[test]
    fn test_delay_without_jitter() {
        let policy = RetryPolicy::exponential(3).with_jitter(false);
        assert!(!policy.jitter());

        for attempt in 0..5 {
            assert_eq!(policy.delay(attempt), policy.backoff(attempt));
        }
    }

    /// Fails with the given errors, then returns `{"ok": true}`.
    #[derive(Debug)]
    struct FlakyClient {
        failures: parking_lot::Mutex<Vec<crate::error::LastFmError>>,
        calls: std::sync::atomic::AtomicU32,
    }

    #[async_trait]
    impl HttpClient for FlakyClient {
        async fn get(&self, _url: &str) -> Result<serde_json::Value> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let failure = self.failures.lock().pop();
            failure.map_or_else(|| Ok(serde_json::json!({ "ok": true })), Err)
        }

        async fn post(&self, url: &str, _form: &QueryParams) -> Result<serde_json::Value> {
            self.get(url).await
        }
    }

    #[tokio::test(start_paused = true)]
    async fn test_retry_client_retries_post_requests() {
        use crate::error::LastFmError;

        let flaky = FlakyClient {
            failures: parking_lot::Mutex::new(vec![LastFmError::Http {
                status: 503,
                source: None,
            }]),
            calls: std::sync::atomic::AtomicU32::new(0),
        };
        let retry_client = RetryClient::new(flaky, RetryPolicy::exponential(3));

        let result = retry_client
            .post("http://example.com", &QueryParams::new())
            .await;

        assert!(result.is_ok());
        assert_eq!(
            retry_client
                .inner()
                .calls
                .load(std::sync::atomic::Ordering::SeqCst),
            2
        );
    }

    #[tokio::test(start_paused = true)]
    async fn test_retry_client_retries_server_errors() {
        use crate::error::LastFmError;

        let flaky = FlakyClient {
            failures: parking_lot::Mutex::new(vec![
                LastFmError::Http {
                    status: 502,
                    source: None,
                },
                LastFmError::Http {
                    status: 503,
                    source: None,
                },
            ]),
            calls: std::sync::atomic::AtomicU32::new(0),
        };
        let retry_client = RetryClient::new(flaky, RetryPolicy::exponential(3));

        let result = retry_client.get("http://example.com").await;

        assert!(result.is_ok());
        assert_eq!(
            retry_client
                .inner()
                .calls
                .load(std::sync::atomic::Ordering::SeqCst),
            3
        );
    }

    #[tokio::test(start_paused = true)]
    async fn test_retry_client_does_not_retry_client_errors() {
        use crate::error::LastFmError;

        let flaky = FlakyClient {
            failures: parking_lot::Mutex::new(vec![LastFmError::Http {
                status: 404,
                source: None,
            }]),
            calls: std::sync::atomic::AtomicU32::new(0),
        };
        let retry_client = RetryClient::new(flaky, RetryPolicy::exponential(3));

        let result = retry_client.get("http://example.com").await;

        assert!(matches!(result, Err(LastFmError::Http { status: 404, .. })));
        assert_eq!(
            retry_client
                .inner()
                .calls
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }

    #[test]
    fn test_default_policy() {
        let policy = RetryPolicy::default();
        assert_eq!(policy.max_attempts(), 3);
    }
}
