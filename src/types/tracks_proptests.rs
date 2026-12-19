//! Property-based tests for the aggregation methods of `TrackList<RecentTrack>`.
//!
//! The generators use small sets of names, artists and albums on purpose.
//! Small sets make many tracks share the same name or the same day,
//! so the tests cover grouping and streak logic.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::track_list::TrackList;
use super::tracks::{Attributes, BaseMbidText, Date, RecentTrack};

const SECONDS_PER_DAY: u32 = 86_400;
const NAMES: [&str; 3] = ["a", "b", "c"];
const ARTISTS: [&str; 2] = ["x", "y"];
const ALBUMS: [Option<&str>; 3] = [None, Some("p"), Some("q")];

/// Build a track. A track without a timestamp is a track that plays now.
fn make_track(name: usize, artist: usize, album: usize, uts: Option<u32>) -> RecentTrack {
    RecentTrack {
        artist: BaseMbidText {
            mbid: None,
            text: Some(ARTISTS[artist].to_string()),
        },
        streamable: false,
        image: vec![],
        album: BaseMbidText {
            mbid: None,
            text: ALBUMS[album].map(ToString::to_string),
        },
        attr: uts.is_none().then(|| Attributes {
            nowplaying: "true".to_string(),
        }),
        date: uts.map(|uts| Date {
            uts,
            text: String::new(),
        }),
        name: Some(NAMES[name].to_string()),
        mbid: None,
        url: None,
    }
}

fn track_strategy() -> impl Strategy<Value = RecentTrack> {
    (
        0..NAMES.len(),
        0..ARTISTS.len(),
        0..ALBUMS.len(),
        // About 1 track in 5 plays now. The others span 10 days.
        prop::option::weighted(0.8, 0..SECONDS_PER_DAY * 10),
    )
        .prop_map(|(name, artist, album, uts)| make_track(name, artist, album, uts))
}

fn tracks_strategy() -> impl Strategy<Value = Vec<RecentTrack>> {
    prop::collection::vec(track_strategy(), 0..60)
}

/// The number of tracks that have a timestamp.
fn dated_count(tracks: &[RecentTrack]) -> usize {
    tracks.iter().filter(|track| track.date.is_some()).count()
}

/// The longest run of consecutive days, computed in a simple way.
fn reference_streak(tracks: &[RecentTrack]) -> u32 {
    let days: BTreeSet<u32> = tracks
        .iter()
        .filter_map(|track| track.date.as_ref())
        .map(|date| date.uts / SECONDS_PER_DAY)
        .collect();

    let mut longest = 0;
    let mut current = 0;
    let mut previous: Option<u32> = None;

    for day in days {
        current = if previous.is_some_and(|previous| previous + 1 == day) {
            current + 1
        } else {
            1
        };
        longest = longest.max(current);
        previous = Some(day);
    }

    longest
}

proptest! {
    #[test]
    fn by_hour_counts_every_dated_track(tracks in tracks_strategy()) {
        let expected = dated_count(&tracks);
        let hours = TrackList::from(tracks).by_hour();

        prop_assert_eq!(hours.iter().map(|&count| count as usize).sum::<usize>(), expected);
    }

    #[test]
    fn by_date_counts_every_dated_track(tracks in tracks_strategy()) {
        let expected = dated_count(&tracks);
        let by_date = TrackList::from(tracks).by_date();

        prop_assert_eq!(by_date.values().map(|&count| count as usize).sum::<usize>(), expected);
    }

    #[test]
    fn to_set_counts_every_track_once(tracks in tracks_strategy()) {
        let expected = tracks.len();
        let set = TrackList::from(tracks).to_set();

        prop_assert_eq!(set.iter().map(|track| track.play_count as usize).sum::<usize>(), expected);
    }

    #[test]
    fn to_set_is_sorted_by_play_count(tracks in tracks_strategy()) {
        let set = TrackList::from(tracks).to_set();

        for pair in set.windows(2) {
            prop_assert!(pair[0].play_count >= pair[1].play_count);
            prop_assert!(pair[0].rank <= pair[1].rank);
        }
        if let Some(first) = set.first() {
            prop_assert_eq!(first.rank, 1);
        }
    }

    #[test]
    fn top_artists_counts_every_track_once(tracks in tracks_strategy()) {
        let expected = tracks.len();
        let artists = TrackList::from(tracks).top_artists();

        prop_assert_eq!(artists.iter().map(|artist| artist.play_count as usize).sum::<usize>(), expected);
    }

    #[test]
    fn top_albums_ignores_tracks_without_album(tracks in tracks_strategy()) {
        let expected = tracks
            .iter()
            .filter(|track| track.album.text.is_some())
            .count();
        let albums = TrackList::from(tracks).top_albums();

        prop_assert_eq!(albums.iter().map(|album| album.play_count as usize).sum::<usize>(), expected);
    }

    #[test]
    fn streak_matches_the_reference(tracks in tracks_strategy()) {
        let expected = reference_streak(&tracks);

        prop_assert_eq!(TrackList::from(tracks).streak(), expected);
    }

    #[test]
    fn streak_is_zero_only_without_dated_tracks(tracks in tracks_strategy()) {
        let has_dated_track = dated_count(&tracks) > 0;
        let list = TrackList::from(tracks);

        prop_assert_eq!(list.streak() > 0, has_dated_track);
        prop_assert!(list.streak() as usize <= list.by_date().len());
    }

    #[test]
    fn without_now_playing_keeps_only_dated_tracks(tracks in tracks_strategy()) {
        let expected = dated_count(&tracks);
        let kept = TrackList::from(tracks).without_now_playing();

        prop_assert_eq!(kept.len(), expected);
        prop_assert!(kept.iter().all(|track| track.date.is_some() && track.attr.is_none()));
    }

    #[test]
    fn unique_counts_never_exceed_the_length(tracks in tracks_strategy()) {
        let list = TrackList::from(tracks);

        prop_assert!(list.unique_artist_count() <= list.len());
        prop_assert!(list.unique_track_count() <= list.len());
    }

    #[test]
    fn json_round_trip_keeps_the_track(
        name in 0..NAMES.len(),
        artist in 0..ARTISTS.len(),
        album in 0..ALBUMS.len(),
        uts in prop::option::of(0..u32::MAX),
    ) {
        let track = make_track(name, artist, album, uts);
        let json = serde_json::to_value(&track).unwrap();
        let back: RecentTrack = serde_json::from_value(json.clone()).unwrap();

        prop_assert_eq!(serde_json::to_value(&back).unwrap(), json);
    }
}
