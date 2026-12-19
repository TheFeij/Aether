use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::stable_hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(u64);

impl TrackId {
    pub fn from_path(path: &Path) -> Self {
        Self(stable_hash(&[
            b"track",
            path.as_os_str().as_encoded_bytes(),
        ]))
    }

    pub fn as_u64(self) -> u64 {
        self.0
    }
}

/// Artwork source for a track. Only embedded image bytes are held in memory, and
/// they are shared through `Arc` so clones stay cheap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Artwork {
    Embedded {
        data: Arc<[u8]>,
        mime_type: Option<String>,
    },
    Folder {
        path: PathBuf,
    },
    /// Deterministic generated fallback; `seed` is derived from stable identity.
    Generated {
        seed: u64,
    },
}

impl Artwork {
    pub fn embedded(data: impl Into<Arc<[u8]>>, mime_type: Option<String>) -> Self {
        Self::Embedded {
            data: data.into(),
            mime_type,
        }
    }

    pub fn folder(path: impl Into<PathBuf>) -> Self {
        Self::Folder { path: path.into() }
    }

    pub fn generated(seed: u64) -> Self {
        Self::Generated { seed }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub id: TrackId,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
    pub playlist_id: super::PlaylistId,
    pub artwork: Option<Artwork>,
}
