use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::commands::RepeatMode;
use super::events::{PlaybackSnapshot, PlaybackStatus};
use crate::model::TrackId;

pub const DEFAULT_VOLUME: f32 = 0.85;
pub const PREVIOUS_RESTART_THRESHOLD: Duration = Duration::from_secs(3);

/// Result of a queue navigation decision. The engine turns this into audio work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Play { index: usize, restart: bool },
    StopRetainCurrent,
    None,
}

struct SimpleRng {
    state: u64,
}

impl SimpleRng {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut value = self.state;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.state = value;
        value.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % bound as u64) as usize
    }
}

/// Pure queue and playback state. It contains no audio output code and is fully
/// testable without a physical audio device.
pub struct PlaybackState {
    queue: Vec<TrackId>,
    current_index: Option<usize>,
    repeat: RepeatMode,
    shuffle: bool,
    volume: f32,
    muted: bool,
    status: PlaybackStatus,
    position: Duration,
    duration: Option<Duration>,
    rng: SimpleRng,
    shuffle_order: Option<Vec<usize>>,
    shuffle_position: Option<usize>,
}

impl PlaybackState {
    pub fn new() -> Self {
        Self::with_seed(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos() as u64)
                .unwrap_or(0x1234_5678_9abc_def0),
        )
    }

    pub fn with_seed(seed: u64) -> Self {
        Self {
            queue: Vec::new(),
            current_index: None,
            repeat: RepeatMode::Off,
            shuffle: false,
            volume: DEFAULT_VOLUME,
            muted: false,
            status: PlaybackStatus::Stopped,
            position: Duration::ZERO,
            duration: None,
            rng: SimpleRng::new(seed),
            shuffle_order: None,
            shuffle_position: None,
        }
    }

    pub fn queue(&self) -> &[TrackId] {
        &self.queue
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn current_track(&self) -> Option<TrackId> {
        self.current_index
            .and_then(|index| self.queue.get(index))
            .copied()
    }

    pub fn track_at(&self, index: usize) -> Option<TrackId> {
        self.queue.get(index).copied()
    }

    pub fn status(&self) -> PlaybackStatus {
        self.status
    }

    pub fn position(&self) -> Duration {
        self.position
    }

    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn effective_volume(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume }
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// Establishes a new active queue and selects `track_id` at its start.
    pub fn play(&mut self, track_id: TrackId, mut queue: Vec<TrackId>) -> usize {
        let index = match queue.iter().position(|id| *id == track_id) {
            Some(index) => index,
            None => {
                queue.insert(0, track_id);
                0
            }
        };
        self.queue = queue;
        self.current_index = Some(index);
        self.status = PlaybackStatus::Playing;
        self.position = Duration::ZERO;
        self.duration = None;
        self.rebuild_shuffle_order();
        index
    }

    pub fn pause(&mut self) -> bool {
        if self.status == PlaybackStatus::Playing {
            self.status = PlaybackStatus::Paused;
            true
        } else {
            false
        }
    }

    pub fn resume(&mut self) -> bool {
        if self.status == PlaybackStatus::Paused {
            self.status = PlaybackStatus::Playing;
            true
        } else {
            false
        }
    }

    pub fn stop(&mut self) -> bool {
        let changed = self.status != PlaybackStatus::Stopped;
        self.status = PlaybackStatus::Stopped;
        self.position = Duration::ZERO;
        changed
    }

    pub fn clamp_position(&self, position: Duration) -> Duration {
        match self.duration {
            Some(duration) if position > duration => duration,
            _ => position,
        }
    }

    pub fn seek(&mut self, position: Duration) -> Duration {
        let position = self.clamp_position(position);
        self.position = position;
        position
    }

    pub fn set_position(&mut self, position: Duration) {
        self.position = self.clamp_position(position);
    }

    pub fn set_duration(&mut self, duration: Option<Duration>) {
        self.duration = duration;
        if let Some(duration) = duration {
            if self.position > duration {
                self.position = duration;
            }
        }
    }

    pub fn set_volume(&mut self, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(0.0, 1.0);
        if (value - self.volume).abs() <= f32::EPSILON {
            return false;
        }
        self.volume = value;
        true
    }

    pub fn set_muted(&mut self, muted: bool) -> bool {
        if self.muted == muted {
            return false;
        }
        self.muted = muted;
        true
    }

    pub fn set_shuffle(&mut self, enabled: bool) -> bool {
        if self.shuffle == enabled {
            return false;
        }
        self.shuffle = enabled;
        self.rebuild_shuffle_order();
        true
    }

    pub fn set_repeat(&mut self, mode: RepeatMode) -> bool {
        if self.repeat == mode {
            return false;
        }
        self.repeat = mode;
        true
    }

    fn rebuild_shuffle_order(&mut self) {
        if !self.shuffle || self.queue.is_empty() {
            self.shuffle_order = None;
            self.shuffle_position = None;
            return;
        }
        let valid_current = self.current_index.filter(|index| *index < self.queue.len());
        let mut order: Vec<usize> = (0..self.queue.len())
            .filter(|index| Some(*index) != valid_current)
            .collect();
        for index in (1..order.len()).rev() {
            let swap_with = self.rng.below(index + 1);
            order.swap(index, swap_with);
        }
        if let Some(current) = valid_current {
            order.insert(0, current);
            self.shuffle_position = Some(0);
        } else {
            self.shuffle_position = None;
        }
        self.shuffle_order = Some(order);
    }

    fn first_queue_index(&self) -> Option<usize> {
        if self.shuffle {
            self.shuffle_order
                .as_ref()
                .and_then(|order| order.first().copied())
                .or_else(|| (!self.queue.is_empty()).then_some(0))
        } else if self.queue.is_empty() {
            None
        } else {
            Some(0)
        }
    }

    fn begin_play(&mut self, index: usize, restart: bool) {
        if !restart && self.current_index != Some(index) {
            self.duration = None;
        }
        self.current_index = Some(index);
        self.status = PlaybackStatus::Playing;
        self.position = Duration::ZERO;
    }

    fn navigation_at_end(&mut self) -> Navigation {
        match self.repeat {
            RepeatMode::Off => {
                self.status = PlaybackStatus::Stopped;
                self.position = Duration::ZERO;
                Navigation::StopRetainCurrent
            }
            RepeatMode::All => {
                let Some(index) = self.first_queue_index() else {
                    self.status = PlaybackStatus::Stopped;
                    return Navigation::None;
                };
                let restart = self.current_index == Some(index);
                if self.shuffle {
                    self.shuffle_position = Some(0);
                }
                self.begin_play(index, restart);
                Navigation::Play { index, restart }
            }
            RepeatMode::One => {
                let Some(index) = self.current_index.or_else(|| self.first_queue_index()) else {
                    self.status = PlaybackStatus::Stopped;
                    return Navigation::None;
                };
                self.begin_play(index, true);
                Navigation::Play {
                    index,
                    restart: true,
                }
            }
        }
    }

    fn next_shuffle_index(&mut self) -> Option<(usize, bool)> {
        if self.queue.len() == 1 {
            return self.current_index.map(|index| (index, true));
        }
        if self.shuffle_order.is_none() {
            self.rebuild_shuffle_order();
        }
        let order = self.shuffle_order.as_ref()?;
        if self.current_index.is_none() {
            let index = *order.first()?;
            self.shuffle_position = Some(0);
            return Some((index, false));
        }
        let position = self.shuffle_position.unwrap_or(0);
        if position + 1 < order.len() {
            let next_position = position + 1;
            let index = *order.get(next_position)?;
            self.shuffle_position = Some(next_position);
            Some((index, self.current_index == Some(index)))
        } else {
            None
        }
    }

    /// Advances to the next entry. At the end of the queue the repeat mode is
    /// applied (Repeat Off stops and retains the current track).
    pub fn next(&mut self) -> Navigation {
        if self.queue.is_empty() {
            return Navigation::None;
        }
        if self.shuffle {
            if let Some((index, restart)) = self.next_shuffle_index() {
                self.begin_play(index, restart);
                return Navigation::Play { index, restart };
            }
            return self.navigation_at_end();
        }

        let next_index = match self.current_index {
            None => Some(0),
            Some(index) if index + 1 < self.queue.len() => Some(index + 1),
            Some(_) => None,
        };
        match next_index {
            Some(index) => {
                let restart = self.current_index == Some(index);
                self.begin_play(index, restart);
                Navigation::Play { index, restart }
            }
            None => self.navigation_at_end(),
        }
    }

    /// Handles natural end-of-track behavior, including Repeat One.
    pub fn track_ended(&mut self) -> Navigation {
        if self.queue.is_empty() {
            self.status = PlaybackStatus::Stopped;
            return Navigation::None;
        }
        if self.repeat == RepeatMode::One {
            if let Some(index) = self.current_index.or_else(|| self.first_queue_index()) {
                self.begin_play(index, true);
                return Navigation::Play {
                    index,
                    restart: true,
                };
            }
        }
        self.next()
    }

    /// Previous-track behavior: restart the current track after more than three
    /// seconds of playback, otherwise move back and wrap at the start.
    pub fn previous(&mut self, current_position: Duration) -> Navigation {
        if self.queue.is_empty() {
            return Navigation::None;
        }
        let Some(current) = self.current_index else {
            let Some(index) = self.first_queue_index() else {
                return Navigation::None;
            };
            self.begin_play(index, false);
            return Navigation::Play {
                index,
                restart: false,
            };
        };

        if current_position > PREVIOUS_RESTART_THRESHOLD {
            self.begin_play(current, true);
            return Navigation::Play {
                index: current,
                restart: true,
            };
        }

        let index = if self.shuffle {
            if self.queue.len() == 1 {
                current
            } else {
                if self.shuffle_order.is_none() {
                    self.rebuild_shuffle_order();
                }
                let order = match self.shuffle_order.as_ref() {
                    Some(order) if !order.is_empty() => order,
                    _ => {
                        self.begin_play(current, true);
                        return Navigation::Play {
                            index: current,
                            restart: true,
                        };
                    }
                };
                let position = self.shuffle_position.unwrap_or(0);
                let previous_position = if position == 0 {
                    order.len() - 1
                } else {
                    position - 1
                };
                let index = order[previous_position];
                self.shuffle_position = Some(previous_position);
                index
            }
        } else if current == 0 {
            self.queue.len() - 1
        } else {
            current - 1
        };

        let restart = index == current;
        self.begin_play(index, restart);
        Navigation::Play { index, restart }
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        PlaybackSnapshot {
            status: self.status,
            current_track: self.current_track(),
            current_index: self.current_index,
            queue: self.queue.clone(),
            position: self.position,
            duration: self.duration,
            volume: self.volume,
            muted: self.muted,
            effective_volume: self.effective_volume(),
            shuffle: self.shuffle,
            repeat: self.repeat,
        }
    }
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{DEFAULT_VOLUME, Navigation, PlaybackState};
    use crate::audio::commands::RepeatMode;
    use crate::audio::events::PlaybackStatus;
    use crate::model::TrackId;

    fn id(number: u64) -> TrackId {
        TrackId::from_path(&PathBuf::from(format!("/music/{number}.mp3")))
    }

    fn queue_of(count: u64) -> Vec<TrackId> {
        (1..=count).map(id).collect()
    }

    #[test]
    fn queue_next_and_previous_move_and_wrap() {
        let mut state = PlaybackState::with_seed(7);
        let queue = queue_of(3);
        state.play(queue[0], queue.clone());
        assert_eq!(state.current_track(), Some(queue[0]));

        assert_eq!(
            state.next(),
            Navigation::Play {
                index: 1,
                restart: false
            }
        );
        assert_eq!(state.current_track(), Some(queue[1]));
        assert_eq!(
            state.next(),
            Navigation::Play {
                index: 2,
                restart: false
            }
        );
        assert_eq!(state.current_track(), Some(queue[2]));

        // Previous at the start of the queue wraps to the last entry.
        state.play(queue[0], queue.clone());
        assert_eq!(
            state.previous(std::time::Duration::from_secs(1)),
            Navigation::Play {
                index: 2,
                restart: false
            }
        );
        assert_eq!(state.current_track(), Some(queue[2]));
    }

    #[test]
    fn previous_restarts_after_three_seconds_only() {
        let mut state = PlaybackState::with_seed(7);
        let queue = queue_of(3);
        state.play(queue[1], queue.clone());

        assert_eq!(
            state.previous(std::time::Duration::from_secs(3)),
            Navigation::Play {
                index: 0,
                restart: false
            }
        );

        state.play(queue[1], queue.clone());
        assert_eq!(
            state.previous(std::time::Duration::from_millis(3001)),
            Navigation::Play {
                index: 1,
                restart: true
            }
        );
        assert_eq!(state.position(), std::time::Duration::ZERO);
    }

    #[test]
    fn repeat_off_stops_and_retains_current_track() {
        let mut state = PlaybackState::with_seed(7);
        let queue = queue_of(2);
        state.play(queue[1], queue.clone());

        assert_eq!(state.track_ended(), Navigation::StopRetainCurrent);
        assert_eq!(state.status(), PlaybackStatus::Stopped);
        assert_eq!(state.current_track(), Some(queue[1]));
        assert_eq!(state.current_index(), Some(1));
    }

    #[test]
    fn repeat_all_wraps_to_first_and_repeat_one_replays_current() {
        let mut state = PlaybackState::with_seed(7);
        let queue = queue_of(3);
        state.set_repeat(RepeatMode::All);
        state.play(queue[2], queue.clone());
        assert_eq!(
            state.track_ended(),
            Navigation::Play {
                index: 0,
                restart: false
            }
        );
        assert_eq!(state.current_track(), Some(queue[0]));

        state.set_repeat(RepeatMode::One);
        state.play(queue[1], queue.clone());
        assert_eq!(
            state.track_ended(),
            Navigation::Play {
                index: 1,
                restart: true
            }
        );
        assert_eq!(state.current_track(), Some(queue[1]));
    }

    #[test]
    fn shuffle_does_not_repeat_consecutively_and_preserves_queue() {
        let mut state = PlaybackState::with_seed(42);
        let queue = queue_of(5);
        state.set_shuffle(true);
        state.set_repeat(RepeatMode::All);
        state.play(queue[0], queue.clone());
        assert_eq!(state.queue(), queue.as_slice());

        let mut previous = state.current_track();
        for _ in 0..25 {
            let navigation = state.track_ended();
            assert!(matches!(navigation, Navigation::Play { .. }));
            let current = state.current_track();
            assert!(current.is_some());
            assert_ne!(
                current, previous,
                "shuffle repeated the same track consecutively"
            );
            assert_eq!(state.queue(), queue.as_slice());
            previous = current;
        }
    }

    #[test]
    fn volume_and_mute_state_preserve_previous_volume() {
        let mut state = PlaybackState::with_seed(7);
        assert!((state.volume() - DEFAULT_VOLUME).abs() < f32::EPSILON);
        assert!((state.effective_volume() - DEFAULT_VOLUME).abs() < f32::EPSILON);

        assert!(state.set_volume(1.5));
        assert_eq!(state.volume(), 1.0);
        assert!(state.set_volume(0.4));
        assert_eq!(state.volume(), 0.4);
        assert!(!state.set_volume(f32::NAN));

        assert!(state.set_muted(true));
        assert_eq!(state.effective_volume(), 0.0);
        assert_eq!(state.volume(), 0.4);

        assert!(state.set_muted(false));
        assert_eq!(state.effective_volume(), 0.4);
        assert_eq!(state.volume(), 0.4);
    }

    #[test]
    fn seek_clamps_to_duration_and_stop_resets_status() {
        let mut state = PlaybackState::with_seed(7);
        let queue = queue_of(1);
        state.set_duration(Some(std::time::Duration::from_secs(10)));
        state.play(queue[0], queue);
        state.set_duration(Some(std::time::Duration::from_secs(10)));

        assert_eq!(
            state.seek(std::time::Duration::from_secs(20)),
            std::time::Duration::from_secs(10)
        );
        assert!(state.stop());
        assert_eq!(state.status(), PlaybackStatus::Stopped);
        assert_eq!(state.position(), std::time::Duration::ZERO);
    }
}
