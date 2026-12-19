use std::time::Duration;

use super::commands::RepeatMode;
use crate::model::TrackId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaybackStatus {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackSnapshot {
    pub status: PlaybackStatus,
    pub current_track: Option<TrackId>,
    pub current_index: Option<usize>,
    pub queue: Vec<TrackId>,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub volume: f32,
    pub muted: bool,
    pub effective_volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlaybackEvent {
    PlaybackStarted {
        track_id: TrackId,
    },
    PlaybackPaused {
        track_id: Option<TrackId>,
    },
    PlaybackResumed {
        track_id: Option<TrackId>,
    },
    PlaybackStopped {
        track_id: Option<TrackId>,
    },
    TrackChanged {
        track_id: Option<TrackId>,
        queue_index: Option<usize>,
        duration: Option<Duration>,
    },
    PositionChanged {
        position: Duration,
        duration: Option<Duration>,
    },
    DurationAvailable {
        track_id: TrackId,
        duration: Duration,
    },
    TrackEnded {
        track_id: Option<TrackId>,
    },
    PlaybackError {
        track_id: Option<TrackId>,
        message: String,
    },
    QueueChanged {
        queue: Vec<TrackId>,
    },
    StateChanged {
        snapshot: PlaybackSnapshot,
    },
}
