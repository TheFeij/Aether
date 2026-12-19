use crate::model::{Library, PlaylistId, Track};

/// Returns true when any required search field contains `query`, ignoring case.
/// An empty or whitespace-only query matches every track.
pub fn track_matches_search(track: &Track, playlist_name: &str, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    [
        track.title.as_str(),
        track.artist.as_str(),
        track.album.as_str(),
        playlist_name,
    ]
    .iter()
    .any(|field| field.to_lowercase().contains(&needle))
}

/// Filters the selected playlist/playlist search results in their visible order.
/// Matches title, artist, album, and the track's playlist/folder name.
pub fn filter_playlist<'a>(
    library: &'a Library,
    playlist_id: PlaylistId,
    query: &str,
) -> Vec<&'a Track> {
    let Some(playlist) = library.playlist(playlist_id) else {
        return Vec::new();
    };
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return playlist
            .tracks
            .iter()
            .filter_map(|id| library.track(*id))
            .collect();
    }
    playlist
        .tracks
        .iter()
        .filter_map(|id| library.track(*id))
        .filter(|track| {
            let playlist_name = library
                .playlist(track.playlist_id)
                .map(|playlist| playlist.name.as_str())
                .unwrap_or(track.album.as_str());
            [
                track.title.as_str(),
                track.artist.as_str(),
                track.album.as_str(),
                playlist_name,
            ]
            .iter()
            .any(|field| field.to_lowercase().contains(&needle))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{filter_playlist, track_matches_search};
    use crate::model::{ALL_SONGS_ID, Library, Playlist, PlaylistId, Track, TrackId};

    fn make_track(
        number: usize,
        title: &str,
        artist: &str,
        album: &str,
        folder: &str,
        playlist_name: &str,
    ) -> (Track, Playlist) {
        let relative_dir = PathBuf::from(folder);
        let playlist_id = PlaylistId::from_relative_dir(&relative_dir);
        let track = Track {
            id: TrackId::from_path(&PathBuf::from(format!("/music/{folder}/{number}.mp3"))),
            path: PathBuf::from(format!("/music/{folder}/{number}.mp3")),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            duration: None,
            playlist_id,
            artwork: None,
        };
        let playlist = Playlist::new(playlist_id, playlist_name, vec![track.id]);
        (track, playlist)
    }

    #[test]
    fn search_matches_title_artist_album_and_folder_case_insensitively() {
        let (track, _) = make_track(
            1,
            "Midnight City",
            "M83",
            "Hurry Up, We're Dreaming",
            "Electronic",
            "Electronic / Night Drive",
        );

        assert!(track_matches_search(
            &track,
            "Electronic / Night Drive",
            "midnight"
        ));
        assert!(track_matches_search(
            &track,
            "Electronic / Night Drive",
            "M83"
        ));
        assert!(track_matches_search(
            &track,
            "Electronic / Night Drive",
            "DREAMING"
        ));
        assert!(track_matches_search(
            &track,
            "Electronic / Night Drive",
            "night drive"
        ));
        assert!(track_matches_search(
            &track,
            "Electronic / Night Drive",
            "electronic"
        ));
        assert!(track_matches_search(
            &track,
            "Electronic / Night Drive",
            "   "
        ));
        assert!(!track_matches_search(
            &track,
            "Electronic / Night Drive",
            "jazz"
        ));
    }

    #[test]
    fn filter_searches_only_the_selected_playlist_and_preserves_order() {
        let (track_one, playlist_one) = make_track(
            1,
            "Blue in Green",
            "Miles Davis",
            "Kind of Blue",
            "Jazz",
            "Jazz",
        );
        let (track_two, playlist_two) = make_track(
            2,
            "Blue Monday",
            "New Order",
            "Power, Corruption & Lies",
            "Electronic",
            "Electronic",
        );
        let all_ids = vec![track_one.id, track_two.id];
        let all_songs = Playlist::new(ALL_SONGS_ID, "All Songs", all_ids);
        let library = Library::new(
            "/music",
            vec![track_one.clone(), track_two.clone()],
            vec![all_songs, playlist_one.clone(), playlist_two.clone()],
        );

        let jazz_blue = filter_playlist(&library, playlist_one.id, "blue");
        assert_eq!(jazz_blue.len(), 1);
        assert_eq!(jazz_blue[0].id, track_one.id);

        let all_blue = filter_playlist(&library, ALL_SONGS_ID, "BLUE");
        assert_eq!(
            all_blue.iter().map(|track| track.id).collect::<Vec<_>>(),
            vec![track_one.id, track_two.id]
        );

        let by_folder = filter_playlist(&library, ALL_SONGS_ID, "electronic");
        assert_eq!(by_folder.len(), 1);
        assert_eq!(by_folder[0].id, track_two.id);

        let all_tracks = filter_playlist(&library, ALL_SONGS_ID, "");
        assert_eq!(all_tracks.len(), 2);
        assert!(filter_playlist(&library, playlist_one.id, "monday").is_empty());
    }
}
