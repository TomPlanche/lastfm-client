mod albums;
mod artists;
mod friends;
mod info;
mod period;
mod personal_tags;
mod scrobble;
mod tags;
mod track_list;
mod tracks;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tracks_proptests;
mod users;
pub(crate) mod utils;
mod weekly;

pub use albums::*;
pub use artists::*;
pub(crate) use friends::FriendsResponse;
pub use friends::{FriendProfile, FriendsPage};
pub use info::{
    AlbumInfo, AlbumInfoTrack, ArtistInfo, InfoTag, SimilarArtist, TrackInfo, TrackInfoAlbum, Wiki,
};
pub(crate) use info::{AlbumInfoResponse, ArtistInfoResponse, TrackInfoResponse};
pub use period::{Period, TrackLimit};
pub use personal_tags::{
    PersonalTaggedAlbum, PersonalTaggedAlbumsPage, PersonalTaggedArtist, PersonalTaggedArtistsPage,
    PersonalTaggedTrack, PersonalTaggedTracksPage,
};
pub(crate) use personal_tags::{
    PersonalTaggedAlbumsResponse, PersonalTaggedArtistsResponse, PersonalTaggedTracksResponse,
};
pub(crate) use scrobble::{
    AuthTokenResponse, NowPlayingResponse, ScrobbleResponse, SessionResponse,
};
pub use scrobble::{IgnoredMessage, Scrobble, ScrobbleOutcome, ScrobbleResult, Session};
pub(crate) use tags::TopTagsResponse;
pub use tags::UserTopTag;
pub use track_list::TrackList;
pub use tracks::*;
pub use users::UserInfo;
pub(crate) use users::UserInfoResponse;
pub use weekly::{WeeklyAlbum, WeeklyArtist, WeeklyChartRange, WeeklyTrack};
pub(crate) use weekly::{
    WeeklyAlbumChartResponse, WeeklyArtistChartResponse, WeeklyChartListResponse,
    WeeklyTrackChartResponse,
};
