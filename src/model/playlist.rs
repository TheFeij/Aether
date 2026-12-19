use std::path::Path;

use super::stable_hash;
use super::track::TrackId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaylistId(u64);

pub const ALL_SONGS_ID: PlaylistId = PlaylistId(0);
pub const UNCATEGORIZED_ID: PlaylistId = PlaylistId(1);

impl PlaylistId {
    pub fn from_relative_dir(relative_dir: &Path) -> Self {
        if relative_dir.as_os_str().is_empty() {
            return UNCATEGORIZED_ID;
        }
        let mut hash = stable_hash(&[b"playlist", relative_dir.as_os_str().as_encoded_bytes()]);
        // Reserve the fixed identifiers used by All Songs and Root / Uncategorized.
        if hash <= UNCATEGORIZED_ID.0 {
            hash = hash.wrapping_add(2);
        }
        Self(hash)
    }

    pub fn as_u64(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: String,
    pub tracks: Vec<TrackId>,
}

impl Playlist {
    pub fn new(id: PlaylistId, name: impl Into<String>, tracks: Vec<TrackId>) -> Self {
        Self {
            id,
            name: name.into(),
            tracks,
        }
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
}
