use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::playlist::{ALL_SONGS_ID, Playlist, PlaylistId};
use super::track::{Track, TrackId};

#[derive(Clone, Debug)]
pub struct Library {
    root: PathBuf,
    tracks: Vec<Track>,
    playlists: Vec<Playlist>,
    track_index: HashMap<TrackId, usize>,
}

impl Library {
    pub fn new(root: impl Into<PathBuf>, tracks: Vec<Track>, playlists: Vec<Playlist>) -> Self {
        let track_index = tracks
            .iter()
            .enumerate()
            .map(|(index, track)| (track.id, index))
            .collect();
        Self {
            root: root.into(),
            tracks,
            playlists,
            track_index,
        }
    }

    pub fn empty() -> Self {
        Self::new(PathBuf::new(), Vec::new(), Vec::new())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn playlists(&self) -> &[Playlist] {
        &self.playlists
    }

    pub fn total_track_count(&self) -> usize {
        self.tracks.len()
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.track_index
            .get(&id)
            .and_then(|index| self.tracks.get(*index))
    }

    pub fn playlist(&self, id: PlaylistId) -> Option<&Playlist> {
        self.playlists.iter().find(|playlist| playlist.id == id)
    }

    pub fn all_songs(&self) -> Option<&Playlist> {
        self.playlist(ALL_SONGS_ID)
    }

    /// Replaces the mutable metadata fields of a track after background extraction.
    /// Returns `false` when the track id is not present.
    pub fn apply_metadata(
        &mut self,
        id: TrackId,
        title: String,
        artist: String,
        album: String,
        duration: Option<std::time::Duration>,
        artwork: Option<super::Artwork>,
    ) -> bool {
        let Some(index) = self.track_index.get(&id).copied() else {
            return false;
        };
        let Some(track) = self.tracks.get_mut(index) else {
            return false;
        };
        track.title = title;
        track.artist = artist;
        track.album = album;
        track.duration = duration;
        track.artwork = artwork;
        true
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::Library;
    use crate::model::{ALL_SONGS_ID, Artwork, Playlist, PlaylistId, Track, TrackId};

    fn sample_track(id: u64) -> Track {
        Track {
            id: TrackId::from_path(&PathBuf::from(format!("/music/{id}.mp3"))),
            path: PathBuf::from(format!("/music/{id}.mp3")),
            title: format!("Title {id}"),
            artist: "Artist".into(),
            album: "All Songs".into(),
            duration: None,
            playlist_id: PlaylistId::from_relative_dir(&PathBuf::new()),
            artwork: Some(Artwork::generated(id)),
        }
    }

    #[test]
    fn library_looks_up_tracks_and_playlists() {
        let track = sample_track(1);
        let id = track.id;
        let playlist = Playlist::new(ALL_SONGS_ID, "All Songs", vec![id]);
        let mut library = Library::new("/music", vec![track], vec![playlist]);

        assert_eq!(library.total_track_count(), 1);
        assert_eq!(
            library.track(id).map(|track| track.title.as_str()),
            Some("Title 1")
        );
        assert_eq!(library.all_songs().map(Playlist::len), Some(1));
        assert_eq!(
            library
                .playlist(PlaylistId::from_relative_dir(&PathBuf::new()))
                .map(Playlist::len),
            None
        );

        assert!(library.apply_metadata(
            id,
            "Real Title".into(),
            "Real Artist".into(),
            "Real Album".into(),
            Some(Duration::from_secs(42)),
            Some(Artwork::folder("/music/cover.jpg")),
        ));
        let updated = library.track(id);
        assert_eq!(
            updated.map(|track| track.title.as_str()),
            Some("Real Title")
        );
        assert_eq!(
            updated.and_then(|track| track.duration),
            Some(Duration::from_secs(42))
        );
    }
}
