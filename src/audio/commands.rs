use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::model::TrackId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackCatalogEntry {
    pub path: PathBuf,
    pub duration: Option<Duration>,
}

pub type TrackCatalog = HashMap<TrackId, TrackCatalogEntry>;

#[derive(Clone, Debug)]
pub enum PlaybackCommand {
    /// Replaces the lookup table used to resolve track ids to files.
    SetCatalog(TrackCatalog),
    /// Starts `track_id` immediately and replaces the active queue with `queue`.
    Play {
        track_id: TrackId,
        queue: Vec<TrackId>,
    },
    Pause,
    Resume,
    TogglePlayPause,
    Next,
    Previous,
    Seek(Duration),
    SetVolume(f32),
    SetMuted(bool),
    SetShuffle(bool),
    SetRepeatMode(RepeatMode),
    Stop,
    Shutdown,
}
