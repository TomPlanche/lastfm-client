use crate::client::HttpClient;
use crate::error::Result;
use crate::url_builder::QueryParams;
use async_trait::async_trait;
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The current window of the rate limiter: when it started and how many requests it allowed.
#[derive(Debug)]
struct Window {
    start: Instant,
    count: u32,
}

/// Rate limiter using a window of fixed length
///
/// The limiter allows `max_requests` requests in each window of `per_duration`.
/// When a window is full, a request waits until the window ends.
#[derive(Debug)]
pub struct RateLimiter {
    max_requests: u32,
    per_duration: Duration,
    window: Mutex<Window>,
}

impl RateLimiter {
    /// Create a new rate limiter
    ///
    /// # Arguments
    /// * `max_requests` - Maximum number of requests allowed
    /// * `per_duration` - Time window for the rate limit
    ///
    /// # Example
    /// ```
    /// use lastfm_client::client::RateLimiter;
    /// use std::time::Duration;
    ///
    /// // Allow max 5 requests per second
    /// let limiter = RateLimiter::new(5, Duration::from_secs(1));
    /// ```
    #[must_use]
    pub fn new(max_requests: u32, per_duration: Duration) -> Self {
        Self {
            max_requests,
            per_duration,
            window: Mutex::new(Window {
                start: Instant::now(),
                count: 0,
            }),
        }
    }

    /// Acquire permission to make a request
    ///
    /// This waits until a slot is available according to the rate limit.
    /// The method cannot fail.
    pub async fn acquire(&self) {
        loop {
            // Hold the lock only to read and update the window, never during the sleep.
            let wait = {
                let mut window = self.window.lock();

                // If the window has ended, start a new one
                if window.start.elapsed() >= self.per_duration {
                    window.start = Instant::now();
                    window.count = 0;
                }

                if window.count < self.max_requests {
                    window.count += 1;
                    return;
                }

                self.per_duration.saturating_sub(window.start.elapsed())
            };

            tracing::debug!(?wait, "rate limit reached, sleeping");

            tokio::time::sleep(wait).await;
        }
    }

    /// Get the maximum requests per duration
    #[must_use]
    pub const fn max_requests(&self) -> u32 {
        self.max_requests
    }

    /// Get the time duration for the rate limit
    #[must_use]
    pub const fn per_duration(&self) -> Duration {
        self.per_duration
    }

    /// Get the current request count in the current window
    #[must_use]
    pub fn current_count(&self) -> u32 {
        self.window.lock().count
    }
}

/// HTTP client wrapper that adds rate limiting
pub struct RateLimitedClient<C> {
    inner: C,
    limiter: Arc<RateLimiter>,
}

impl<C: std::fmt::Debug> std::fmt::Debug for RateLimitedClient<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimitedClient")
            .field("inner", &self.inner)
            .field("limiter", &self.limiter)
            .finish()
    }
}

impl<C> RateLimitedClient<C> {
    /// Create a new rate-limited client wrapping an existing HTTP client
    #[must_use]
    pub const fn new(inner: C, limiter: Arc<RateLimiter>) -> Self {
        Self { inner, limiter }
    }

    /// Get a reference to the inner client
    #[must_use]
    pub const fn inner(&self) -> &C {
        &self.inner
    }

    /// Get a reference to the rate limiter
    #[must_use]
    pub fn limiter(&self) -> &RateLimiter {
        &self.limiter
    }
}

#[async_trait]
impl<C: HttpClient + Send + Sync> HttpClient for RateLimitedClient<C> {
    async fn get(&self, url: &str) -> Result<serde_json::Value> {
        self.limiter.acquire().await;
        self.inner.get(url).await
    }

    async fn post(&self, url: &str, form: &QueryParams) -> Result<serde_json::Value> {
        self.limiter.acquire().await;
        self.inner.post(url, form).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[tokio::test]
    async fn test_rate_limiter_basic() {
        let limiter = RateLimiter::new(2, Duration::from_millis(100));

        let start = Instant::now();

        // First two requests should be immediate
        limiter.acquire().await;
        limiter.acquire().await;

        let first_two = start.elapsed();
        assert!(first_two < Duration::from_millis(50));

        // Third request should wait for window to reset
        limiter.acquire().await;

        let all_three = start.elapsed();
        assert!(all_three >= Duration::from_millis(100));
    }

    #[tokio::test]
    #[allow(clippy::unwrap_used)]
    async fn test_rate_limiter_concurrent_requests() {
        let limiter = Arc::new(RateLimiter::new(2, Duration::from_millis(100)));

        let start = Instant::now();

        // 5 requests at the same time need 3 windows: 2, 2 and 1 requests.
        let tasks: Vec<_> = (0..5)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                tokio::spawn(async move { limiter.acquire().await })
            })
            .collect();

        for task in tasks {
            task.await.unwrap();
        }

        assert!(start.elapsed() >= Duration::from_millis(200));
    }

    #[tokio::test]
    async fn test_rate_limiter_window_reset() {
        let limiter = RateLimiter::new(1, Duration::from_millis(50));

        limiter.acquire().await;
        assert_eq!(limiter.current_count(), 1);

        // Wait for window to reset
        tokio::time::sleep(Duration::from_millis(60)).await;

        limiter.acquire().await;
        // Count should be 1 again after reset
        assert_eq!(limiter.current_count(), 1);
    }

    #[tokio::test]
    async fn test_rate_limited_client() {
        use crate::client::MockClient;
        use serde_json::json;

        let mock = MockClient::new().with_response("test.method", json!({"success": true}));

        let limiter = Arc::new(RateLimiter::new(5, Duration::from_secs(1)));
        let rate_limited = RateLimitedClient::new(mock, limiter);

        let result = rate_limited
            .get("http://example.com?method=test.method")
            .await;
        assert!(result.is_ok());
    }

    #[test]
    fn test_rate_limiter_properties() {
        let limiter = RateLimiter::new(10, Duration::from_secs(2));

        assert_eq!(limiter.max_requests(), 10);
        assert_eq!(limiter.per_duration(), Duration::from_secs(2));
    }
}
