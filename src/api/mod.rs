/// Last.fm `album.*` API namespace
pub mod album;
/// Last.fm `artist.*` API namespace
pub mod artist;
/// Last.fm `auth.*` API namespace
pub mod auth;
/// Extension traits shared across all API request builders
pub mod builder_ext;
/// API constants (base URL, limits, chunk sizes)
pub mod constants;
mod fetch_utils;
#[cfg(feature = "progress")]
mod progress;
/// Last.fm `track.*` methods that change data
pub mod scrobble;
mod signature;
/// Last.fm `track.*` API namespace
pub mod track;
/// Last.fm `user.*` API namespace
pub mod user;

pub use album::AlbumInfoRequestBuilder;
pub use artist::ArtistInfoRequestBuilder;
pub use auth::{AuthSessionRequestBuilder, AuthTokenRequestBuilder};
pub use builder_ext::{Analyze, FetchAndSave, FetchAndUpdate, LimitBuilder};
pub(crate) use fetch_utils::user_params;
pub use fetch_utils::{Period, ProgressCallback, ResourceContainer};
pub use scrobble::{
    LoveRequestBuilder, MAX_SCROBBLES_PER_REQUEST, NowPlayingRequestBuilder, ScrobbleRequestBuilder,
};
pub use track::TrackInfoRequestBuilder;
pub use user::{FriendsRequestBuilder, LovedTracksRequestBuilder, PersonalTagsRequestBuilder};
pub use user::{RecentTracksRequestBuilder, TopAlbumsRequestBuilder, TopArtistsRequestBuilder};
pub use user::{TopTagsRequestBuilder, TopTracksRequestBuilder, UserInfoRequestBuilder};
pub use user::{
    WeeklyAlbumChartRequestBuilder, WeeklyArtistChartRequestBuilder, WeeklyChartListRequestBuilder,
    WeeklyTrackChartRequestBuilder,
};
