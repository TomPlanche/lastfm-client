use crate::client::{HttpClient, redact_url};
use crate::config::Config;
use crate::error::{LastFmError, Result};
use crate::types::TrackLimit;
use crate::url_builder::{QueryParams, Url};

/// Build the four standard parameters every Last.fm `user.*` request requires.
///
/// Inserts `method`, `user`, `api_key`, and `format=json` into a fresh [`QueryParams`].
pub(crate) fn user_params(method: &str, username: &str, api_key: &str) -> QueryParams {
    let mut params = QueryParams::new();
    params.insert("method".to_string(), method.to_string());
    params.insert("user".to_string(), username.to_string());
    params.insert("api_key".to_string(), api_key.to_string());
    params.insert("format".to_string(), "json".to_string());
    params
}

/// Optional parameters that the `artist.getInfo`, `album.getInfo` and `track.getInfo`
/// methods share.
#[derive(Debug, Clone, Default)]
pub(crate) struct InfoOptions {
    pub(crate) lang: Option<String>,
    pub(crate) autocorrect: Option<bool>,
    pub(crate) username: Option<String>,
}

/// Build the parameters of a request to a method that does not take a user name.
///
/// Inserts `method`, `api_key`, and `format=json`, then the parameters in `extra`, then the
/// optional parameters in `options`.
pub(crate) fn info_params(
    method: &str,
    api_key: &str,
    extra: &[(&str, &str)],
    options: &InfoOptions,
) -> QueryParams {
    let mut params = QueryParams::new();
    params.insert("method".to_string(), method.to_string());
    params.insert("api_key".to_string(), api_key.to_string());
    params.insert("format".to_string(), "json".to_string());
    for (key, value) in extra {
        params.insert((*key).to_string(), (*value).to_string());
    }
    if let Some(lang) = &options.lang {
        params.insert("lang".to_string(), lang.clone());
    }
    if let Some(autocorrect) = options.autocorrect {
        params.insert("autocorrect".to_string(), u8::from(autocorrect).to_string());
    }
    if let Some(username) = &options.username {
        params.insert("username".to_string(), username.clone());
    }
    params
}

use futures::stream::BoxStream;
use futures::{StreamExt, future, stream};
use serde::de::DeserializeOwned;
use std::sync::Arc;

use super::constants::{API_MAX_LIMIT, BASE_URL};

/// Callback invoked with `(fetched, total)` after each batch of tracks is received.
pub type ProgressCallback = Arc<dyn Fn(u32, u32) + Send + Sync>;

/// Period options for Last.fm time range filters
///
/// These periods define the time range for calculating top tracks.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum Period {
    /// All-time top tracks (no time limit)
    Overall,
    /// Top tracks from the last 7 days
    Week,
    /// Top tracks from the last month (30 days)
    Month,
    /// Top tracks from the last 3 months (90 days)
    ThreeMonth,
    /// Top tracks from the last 6 months (180 days)
    SixMonth,
    /// Top tracks from the last 12 months (365 days)
    TwelveMonth,
}

impl Period {
    /// Convert to the Last.fm API string representation
    #[must_use]
    pub const fn as_api_str(self) -> &'static str {
        match self {
            Self::Overall => "overall",
            Self::Week => "7day",
            Self::Month => "1month",
            Self::ThreeMonth => "3month",
            Self::SixMonth => "6month",
            Self::TwelveMonth => "12month",
        }
    }
}

/// Trait for containers that hold Last.fm resources (tracks, artists, etc.)
pub trait ResourceContainer {
    /// The type of items contained in this resource
    type ItemType;

    /// Get the total number of items available
    fn total(&self) -> u32;
    /// Extract the items from this container
    fn items(self) -> Vec<Self::ItemType>;

    /// Whether Last.fm returned this item on top of the requested `limit`.
    ///
    /// `user.getrecenttracks` puts the track that plays now first in the
    /// page, in addition to the `limit` scrobbles, and `total` does not count
    /// it. Such an item must not count toward the limit: if it did, the
    /// oldest scrobble of the page would be cut.
    fn is_extra(_item: &Self::ItemType) -> bool {
        false
    }
}

/// Keeps the first `limit` items that count toward the limit, and all the
/// extra items (see [`ResourceContainer::is_extra`]) among them.
fn take_counted<R: ResourceContainer>(items: Vec<R::ItemType>, limit: u32) -> Vec<R::ItemType> {
    let mut counted = 0;
    items
        .into_iter()
        .filter(|item| {
            if R::is_extra(item) {
                return true;
            }
            counted += 1;
            counted <= limit
        })
        .collect()
}

/// The pages of a paginated request, in order.
type PageStream<T> = BoxStream<'static, Result<Vec<T>>>;

/// Ask Last.fm for the total, then build the stream of the pages.
///
/// Returns the number of items that the stream gives, and the stream of pages. At most
/// `max_concurrent_requests` pages are in memory at the same time, so a stream of a very
/// large list does not fill the memory.
async fn fetch_pages<T, R>(
    http: Arc<dyn HttpClient>,
    config: &Config,
    username: String,
    method: &str,
    limit: TrackLimit,
    additional_params: QueryParams,
) -> Result<(u32, PageStream<T>)>
where
    T: Send + 'static,
    R: DeserializeOwned + ResourceContainer<ItemType = T> + Send + 'static,
{
    let mut base_params = QueryParams::new();
    base_params.insert("api_key".to_string(), config.api_key().to_string());
    base_params.insert("method".to_string(), method.to_string());
    base_params.insert("user".to_string(), username);
    base_params.insert("format".to_string(), "json".to_string());
    base_params.extend(additional_params);

    // Make an initial request to get the total number of tracks
    let mut initial_params = base_params.clone();
    initial_params.insert("limit".to_string(), "1".to_string());
    initial_params.insert("page".to_string(), "1".to_string());

    let initial_response: R = fetch_json(&http, &initial_params).await?;
    let total_tracks = initial_response.total();

    let final_limit = match limit {
        TrackLimit::Limited(l) => l.min(total_tracks),
        TrackLimit::Unlimited => total_tracks,
    };

    if final_limit == 0 {
        return Ok((0, stream::empty().boxed()));
    }

    if final_limit <= API_MAX_LIMIT {
        // If we need less than the API limit, just make a single request
        let mut single_params = base_params;
        single_params.insert("limit".to_string(), final_limit.to_string());
        single_params.insert("page".to_string(), "1".to_string());

        let page = async move {
            let response: R = fetch_json(&http, &single_params).await?;
            Ok(take_counted::<R>(response.items(), final_limit))
        };
        return Ok((final_limit, stream::once(page).boxed()));
    }

    // Fetch every page, at most `max_concurrent_requests` pages at the same
    // time. Every request uses `limit=API_MAX_LIMIT`: Last.fm computes the
    // offset of a page as `(page - 1) * limit`, so a smaller `limit` on the
    // last page would return items of the previous page again. The last page
    // is cut to the requested limit instead.
    let page_count = final_limit.div_ceil(API_MAX_LIMIT);
    let pages = stream::iter(1..=page_count)
        .map(move |page| {
            let mut page_params = base_params.clone();
            page_params.insert("limit".to_string(), API_MAX_LIMIT.to_string());
            page_params.insert("page".to_string(), page.to_string());

            let page_limit = (final_limit - (page - 1) * API_MAX_LIMIT).min(API_MAX_LIMIT);
            let http = http.clone();
            async move {
                let response: R = fetch_json(&http, &page_params).await?;
                Ok::<Vec<T>, LastFmError>(take_counted::<R>(response.items(), page_limit))
            }
        })
        // `buffered` keeps the pages in order
        .buffered(config.max_concurrent_requests());

    Ok((final_limit, pages.boxed()))
}

/// Generic function to fetch things with pagination
pub(in crate::api) async fn fetch<T, R>(
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    username: String,
    method: &str,
    limit: TrackLimit,
    additional_params: QueryParams,
    on_progress: Option<&ProgressCallback>,
) -> Result<Vec<T>>
where
    T: Send + 'static,
    R: DeserializeOwned + ResourceContainer<ItemType = T> + Send + 'static,
{
    let (final_limit, mut pages) =
        fetch_pages::<T, R>(http, &config, username, method, limit, additional_params).await?;

    if final_limit == 0 {
        return Ok(Vec::new());
    }

    // Report initial state (total known, nothing fetched yet)
    if let Some(cb) = on_progress {
        cb(0, final_limit);
    }

    let mut all_items = Vec::new();
    while let Some(items) = pages.next().await {
        all_items.extend(items?);

        if let Some(cb) = on_progress {
            #[allow(clippy::cast_possible_truncation)]
            cb(all_items.len() as u32, final_limit);
        }
    }

    Ok(all_items)
}

/// Generic function to fetch things with pagination, one item at a time.
///
/// The function makes the first request and then returns. The stream makes the other
/// requests while the caller reads it. After the first error, the stream ends.
pub(in crate::api) async fn fetch_stream<T, R>(
    http: Arc<dyn HttpClient>,
    config: Arc<Config>,
    username: String,
    method: &str,
    limit: TrackLimit,
    additional_params: QueryParams,
) -> Result<BoxStream<'static, Result<T>>>
where
    T: Send + 'static,
    R: DeserializeOwned + ResourceContainer<ItemType = T> + Send + 'static,
{
    let (_, pages) =
        fetch_pages::<T, R>(http, &config, username, method, limit, additional_params).await?;

    let items = pages
        .flat_map(|page| match page {
            Ok(items) => stream::iter(items.into_iter().map(Ok)).left_stream(),
            Err(error) => stream::once(future::ready(Err(error))).right_stream(),
        })
        .scan(false, |failed, item| {
            // Stop after the first error
            let done = *failed;
            *failed = item.is_err();
            future::ready((!done).then_some(item))
        });

    Ok(items.boxed())
}

async fn fetch_json<T: DeserializeOwned>(
    http: &Arc<dyn HttpClient>,
    params: &QueryParams,
) -> Result<T> {
    let url = Url::new(BASE_URL).add_args(params.clone()).build();
    let response = http.get(&url).await?;

    match serde_json::from_value::<T>(response) {
        Ok(parsed) => Ok(parsed),
        Err(err) => {
            tracing::debug!(
                url = %redact_url(&url),
                error = %err,
                "failed to deserialize the Last.fm response"
            );
            Err(err.into())
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::config::ConfigBuilder;
    use async_trait::async_trait;
    use parking_lot::Mutex;
    use serde::Deserialize;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Deserialize)]
    struct NumberPage {
        total: u32,
        items: Vec<u32>,
    }

    impl ResourceContainer for NumberPage {
        type ItemType = u32;

        fn total(&self) -> u32 {
            self.total
        }

        fn items(self) -> Vec<u32> {
            self.items
        }
    }

    /// Fake server that pages the numbers `0..total` the way Last.fm does:
    /// page `p` with limit `l` holds the items `(p - 1) * l .. p * l`.
    #[derive(Debug)]
    struct PagedServer {
        total: u32,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
        requests: Mutex<Vec<(u32, u32)>>,
    }

    impl PagedServer {
        fn new(total: u32) -> Self {
            Self {
                total,
                in_flight: AtomicUsize::new(0),
                max_in_flight: AtomicUsize::new(0),
                requests: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl HttpClient for PagedServer {
        async fn get(&self, url: &str) -> Result<serde_json::Value> {
            let url = url::Url::parse(url)?;
            let param = |name: &str| -> u32 {
                url.query_pairs()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.parse().unwrap())
                    .unwrap()
            };
            let (page, limit) = (param("page"), param("limit"));
            self.requests.lock().push((page, limit));

            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(now, Ordering::SeqCst);
            tokio::task::yield_now().await;
            self.in_flight.fetch_sub(1, Ordering::SeqCst);

            let start = ((page - 1) * limit).min(self.total);
            let end = (page * limit).min(self.total);
            Ok(
                serde_json::json!({ "total": self.total, "items": (start..end).collect::<Vec<_>>() }),
            )
        }
    }

    async fn fetch_numbers(
        server: &Arc<PagedServer>,
        limit: TrackLimit,
        concurrency: usize,
    ) -> Vec<u32> {
        let config = ConfigBuilder::new()
            .api_key("test_key")
            .max_concurrent_requests(concurrency)
            .build()
            .unwrap();

        fetch::<u32, NumberPage>(
            server.clone(),
            Arc::new(config),
            "testuser".to_string(),
            "user.test",
            limit,
            QueryParams::new(),
            None,
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn test_fetch_all_pages_without_gaps_or_duplicates() {
        for total in [2_500, 5_000, 10_000] {
            let server = Arc::new(PagedServer::new(total));
            let items = fetch_numbers(&server, TrackLimit::Unlimited, 5).await;

            assert_eq!(items, (0..total).collect::<Vec<_>>(), "total = {total}");
        }
    }

    #[tokio::test]
    async fn test_fetch_limited_cuts_the_last_page() {
        let server = Arc::new(PagedServer::new(2_500));
        let items = fetch_numbers(&server, TrackLimit::Limited(1_500), 5).await;

        assert_eq!(items, (0..1_500).collect::<Vec<_>>());

        // Every page request (the first one only reads `total`) uses the full limit
        let requests = server.requests.lock().clone();
        assert_eq!(requests[1..], [(1, API_MAX_LIMIT), (2, API_MAX_LIMIT)]);
    }

    #[tokio::test]
    async fn test_fetch_respects_max_concurrent_requests() {
        let server = Arc::new(PagedServer::new(8_000));
        let items = fetch_numbers(&server, TrackLimit::Unlimited, 2).await;

        assert_eq!(items.len(), 8_000);
        assert_eq!(server.max_in_flight.load(Ordering::SeqCst), 2);
    }
}
