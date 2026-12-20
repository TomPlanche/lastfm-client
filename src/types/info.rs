//! Types for the `artist.getInfo`, `album.getInfo` and `track.getInfo` methods.

use serde::Deserialize;

use crate::types::utils::{
    default_if_blank, empty_string_as_none, opt_bool_from_str, opt_u64_from_str, u32_from_str,
    vec_or_single,
};

// ── Internal deserialization helpers ─────────────────────────────────────────

#[derive(Deserialize, Debug, Default)]
struct TagListRaw {
    #[serde(default, deserialize_with = "vec_or_single")]
    tag: Vec<InfoTagRaw>,
}

#[derive(Deserialize, Debug)]
struct InfoTagRaw {
    name: String,
    #[serde(default)]
    url: String,
}

#[derive(Deserialize, Debug, Default)]
struct WikiRaw {
    #[serde(default, deserialize_with = "empty_string_as_none")]
    published: Option<String>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    content: String,
}

#[derive(Deserialize, Debug, Default)]
struct SimilarListRaw {
    #[serde(default, deserialize_with = "vec_or_single")]
    artist: Vec<SimilarArtistRaw>,
}

#[derive(Deserialize, Debug)]
struct SimilarArtistRaw {
    name: String,
    #[serde(default)]
    url: String,
}

#[derive(Deserialize, Debug, Default)]
struct StatsRaw {
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    listeners: Option<u64>,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    playcount: Option<u64>,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    userplaycount: Option<u64>,
}

/// Top-level envelope for artist.getInfo
#[derive(Deserialize, Debug)]
pub(crate) struct ArtistInfoResponse {
    artist: ArtistInfoRaw,
}

#[derive(Deserialize, Debug)]
struct ArtistInfoRaw {
    name: String,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    mbid: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default, deserialize_with = "opt_bool_from_str")]
    ontour: Option<bool>,
    #[serde(default, deserialize_with = "default_if_blank")]
    stats: StatsRaw,
    #[serde(default, deserialize_with = "default_if_blank")]
    similar: SimilarListRaw,
    #[serde(default, deserialize_with = "default_if_blank")]
    tags: TagListRaw,
    #[serde(default, deserialize_with = "default_if_blank")]
    bio: Option<WikiRaw>,
}

/// Top-level envelope for album.getInfo
#[derive(Deserialize, Debug)]
pub(crate) struct AlbumInfoResponse {
    album: AlbumInfoRaw,
}

#[derive(Deserialize, Debug)]
struct AlbumInfoRaw {
    name: String,
    artist: String,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    mbid: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    listeners: Option<u64>,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    playcount: Option<u64>,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    userplaycount: Option<u64>,
    #[serde(default, deserialize_with = "default_if_blank")]
    tracks: AlbumTrackListRaw,
    #[serde(default, deserialize_with = "default_if_blank")]
    tags: TagListRaw,
    #[serde(default, deserialize_with = "default_if_blank")]
    wiki: Option<WikiRaw>,
}

#[derive(Deserialize, Debug, Default)]
struct AlbumTrackListRaw {
    #[serde(default, deserialize_with = "vec_or_single")]
    track: Vec<AlbumTrackRaw>,
}

#[derive(Deserialize, Debug)]
struct AlbumTrackRaw {
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    duration: Option<u64>,
    #[serde(default, rename = "@attr")]
    attr: Option<RankRaw>,
    #[serde(default)]
    artist: Option<NamedRaw>,
}

#[derive(Deserialize, Debug)]
struct RankRaw {
    #[serde(deserialize_with = "u32_from_str")]
    rank: u32,
}

#[derive(Deserialize, Debug)]
struct NamedRaw {
    #[serde(default)]
    name: String,
}

/// Top-level envelope for track.getInfo
#[derive(Deserialize, Debug)]
pub(crate) struct TrackInfoResponse {
    track: TrackInfoRaw,
}

#[derive(Deserialize, Debug)]
struct TrackInfoRaw {
    name: String,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    mbid: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    duration: Option<u64>,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    listeners: Option<u64>,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    playcount: Option<u64>,
    #[serde(default, deserialize_with = "opt_u64_from_str")]
    userplaycount: Option<u64>,
    #[serde(default, deserialize_with = "opt_bool_from_str")]
    userloved: Option<bool>,
    artist: TrackArtistRaw,
    #[serde(default)]
    album: Option<TrackAlbumRaw>,
    #[serde(default, deserialize_with = "default_if_blank")]
    toptags: TagListRaw,
    #[serde(default, deserialize_with = "default_if_blank")]
    wiki: Option<WikiRaw>,
}

#[derive(Deserialize, Debug)]
struct TrackArtistRaw {
    name: String,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    mbid: Option<String>,
    #[serde(default)]
    url: String,
}

#[derive(Deserialize, Debug)]
struct TrackAlbumRaw {
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    mbid: Option<String>,
    #[serde(default)]
    url: String,
}

// ── Public types ──────────────────────────────────────────────────────────────

/// A tag that Last.fm users applied to an artist, an album, or a track.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InfoTag {
    /// Tag name (for example `"rock"`)
    pub name: String,
    /// Last.fm URL for this tag
    pub url: String,
}

impl From<InfoTagRaw> for InfoTag {
    fn from(r: InfoTagRaw) -> Self {
        Self {
            name: r.name,
            url: r.url,
        }
    }
}

/// A biography or a description from the Last.fm wiki.
///
/// The text can contain HTML links.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Wiki {
    /// Publication date as the API gives it (for example `"01 Jan 2012, 10:00"`)
    pub published: Option<String>,
    /// Short text
    pub summary: String,
    /// Full text
    pub content: String,
}

impl From<WikiRaw> for Wiki {
    fn from(r: WikiRaw) -> Self {
        Self {
            published: r.published,
            summary: r.summary,
            content: r.content,
        }
    }
}

/// Convert an optional wiki block. A block without text gives `None`.
fn wiki_from(raw: Option<WikiRaw>) -> Option<Wiki> {
    raw.filter(|w| !w.summary.is_empty() || !w.content.is_empty())
        .map(Wiki::from)
}

fn tags_from(raw: TagListRaw) -> Vec<InfoTag> {
    raw.tag.into_iter().map(InfoTag::from).collect()
}

/// An artist that is similar to another artist.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SimilarArtist {
    /// Artist name
    pub name: String,
    /// Last.fm URL for the artist
    pub url: String,
}

/// The details of an artist.
///
/// Returned by [`artist.getInfo`](https://www.last.fm/api/show/artist.getInfo).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ArtistInfo {
    /// Artist name
    pub name: String,
    /// `MusicBrainz` ID, if the artist has one
    pub mbid: Option<String>,
    /// Last.fm URL for the artist
    pub url: String,
    /// Number of listeners
    pub listeners: u64,
    /// Total number of scrobbles
    pub play_count: u64,
    /// Scrobbles of the user in the request, if the request had a user name
    pub user_play_count: Option<u64>,
    /// Whether the artist is on tour
    pub on_tour: bool,
    /// Similar artists
    pub similar: Vec<SimilarArtist>,
    /// Tags of the artist
    pub tags: Vec<InfoTag>,
    /// Biography, if the artist has one
    pub bio: Option<Wiki>,
}

impl From<ArtistInfoRaw> for ArtistInfo {
    fn from(r: ArtistInfoRaw) -> Self {
        Self {
            name: r.name,
            mbid: r.mbid,
            url: r.url,
            listeners: r.stats.listeners.unwrap_or(0),
            play_count: r.stats.playcount.unwrap_or(0),
            user_play_count: r.stats.userplaycount,
            on_tour: r.ontour.unwrap_or(false),
            similar: r
                .similar
                .artist
                .into_iter()
                .map(|a| SimilarArtist {
                    name: a.name,
                    url: a.url,
                })
                .collect(),
            tags: tags_from(r.tags),
            bio: wiki_from(r.bio),
        }
    }
}

impl From<ArtistInfoResponse> for ArtistInfo {
    fn from(r: ArtistInfoResponse) -> Self {
        Self::from(r.artist)
    }
}

/// A track in the track list of an album.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AlbumInfoTrack {
    /// Track name
    pub name: String,
    /// Last.fm URL for the track
    pub url: String,
    /// Duration in seconds, if known
    pub duration: Option<u64>,
    /// Position in the album, if known
    pub rank: Option<u32>,
    /// Artist name
    pub artist: String,
}

/// The details of an album.
///
/// Returned by [`album.getInfo`](https://www.last.fm/api/show/album.getInfo).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct AlbumInfo {
    /// Album name
    pub name: String,
    /// Artist name
    pub artist: String,
    /// `MusicBrainz` ID, if the album has one
    pub mbid: Option<String>,
    /// Last.fm URL for the album
    pub url: String,
    /// Number of listeners
    pub listeners: u64,
    /// Total number of scrobbles
    pub play_count: u64,
    /// Scrobbles of the user in the request, if the request had a user name
    pub user_play_count: Option<u64>,
    /// Tracks of the album
    pub tracks: Vec<AlbumInfoTrack>,
    /// Tags of the album
    pub tags: Vec<InfoTag>,
    /// Description, if the album has one
    pub wiki: Option<Wiki>,
}

impl From<AlbumInfoRaw> for AlbumInfo {
    fn from(r: AlbumInfoRaw) -> Self {
        Self {
            name: r.name,
            artist: r.artist,
            mbid: r.mbid,
            url: r.url,
            listeners: r.listeners.unwrap_or(0),
            play_count: r.playcount.unwrap_or(0),
            user_play_count: r.userplaycount,
            tracks: r
                .tracks
                .track
                .into_iter()
                .map(|t| AlbumInfoTrack {
                    name: t.name,
                    url: t.url,
                    duration: t.duration,
                    rank: t.attr.map(|a| a.rank),
                    artist: t.artist.map(|a| a.name).unwrap_or_default(),
                })
                .collect(),
            tags: tags_from(r.tags),
            wiki: wiki_from(r.wiki),
        }
    }
}

impl From<AlbumInfoResponse> for AlbumInfo {
    fn from(r: AlbumInfoResponse) -> Self {
        Self::from(r.album)
    }
}

/// The album of a track.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TrackInfoAlbum {
    /// Album title
    pub title: String,
    /// Artist name
    pub artist: String,
    /// `MusicBrainz` ID, if the album has one
    pub mbid: Option<String>,
    /// Last.fm URL for the album
    pub url: String,
}

/// The details of a track.
///
/// Returned by [`track.getInfo`](https://www.last.fm/api/show/track.getInfo).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TrackInfo {
    /// Track name
    pub name: String,
    /// `MusicBrainz` ID, if the track has one
    pub mbid: Option<String>,
    /// Last.fm URL for the track
    pub url: String,
    /// Duration in milliseconds. The value is `0` when Last.fm does not know the duration.
    pub duration_ms: u64,
    /// Number of listeners
    pub listeners: u64,
    /// Total number of scrobbles
    pub play_count: u64,
    /// Scrobbles of the user in the request, if the request had a user name
    pub user_play_count: Option<u64>,
    /// Whether the user in the request loved the track, if the request had a user name
    pub user_loved: Option<bool>,
    /// Artist name
    pub artist: String,
    /// `MusicBrainz` ID of the artist, if the artist has one
    pub artist_mbid: Option<String>,
    /// Last.fm URL for the artist
    pub artist_url: String,
    /// Album of the track, if Last.fm knows it
    pub album: Option<TrackInfoAlbum>,
    /// Top tags of the track
    pub tags: Vec<InfoTag>,
    /// Description, if the track has one
    pub wiki: Option<Wiki>,
}

impl From<TrackInfoRaw> for TrackInfo {
    fn from(r: TrackInfoRaw) -> Self {
        Self {
            name: r.name,
            mbid: r.mbid,
            url: r.url,
            duration_ms: r.duration.unwrap_or(0),
            listeners: r.listeners.unwrap_or(0),
            play_count: r.playcount.unwrap_or(0),
            user_play_count: r.userplaycount,
            user_loved: r.userloved,
            artist: r.artist.name,
            artist_mbid: r.artist.mbid,
            artist_url: r.artist.url,
            album: r.album.map(|a| TrackInfoAlbum {
                title: a.title,
                artist: a.artist,
                mbid: a.mbid,
                url: a.url,
            }),
            tags: tags_from(r.toptags),
            wiki: wiki_from(r.wiki),
        }
    }
}

impl From<TrackInfoResponse> for TrackInfo {
    fn from(r: TrackInfoResponse) -> Self {
        Self::from(r.track)
    }
}
