use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use super::commands::{PlaybackCommand, TrackCatalog};
use super::events::{PlaybackEvent, PlaybackStatus};
use super::state::{Navigation, PlaybackState};
use crate::model::TrackId;

const TICK_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub struct EngineError(String);

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for EngineError {}

/// Handle to the background audio engine thread.
pub struct AudioEngine {
    command_tx: Sender<PlaybackCommand>,
    events: Receiver<PlaybackEvent>,
    thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    pub fn spawn() -> Result<Self, EngineError> {
        Self::spawn_with_catalog(TrackCatalog::new())
    }

    pub fn spawn_with_catalog(catalog: TrackCatalog) -> Result<Self, EngineError> {
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("aether-audio".to_string())
            .spawn(move || {
                let mut runtime = EngineRuntime::new(catalog, event_tx);
                runtime.run(command_rx);
            })
            .map_err(|error| {
                EngineError(format!("could not start audio engine thread: {error}"))
            })?;

        Ok(Self {
            command_tx,
            events: event_rx,
            thread: Some(thread),
        })
    }

    pub fn send(&self, command: PlaybackCommand) -> Result<(), EngineError> {
        self.command_tx
            .send(command)
            .map_err(|_| EngineError("audio engine is not running".to_string()))
    }

    pub fn events(&self) -> &Receiver<PlaybackEvent> {
        &self.events
    }

    pub fn try_recv_event(&self) -> Result<PlaybackEvent, TryRecvError> {
        self.events.try_recv()
    }

    pub fn set_catalog(&self, catalog: TrackCatalog) -> Result<(), EngineError> {
        self.send(PlaybackCommand::SetCatalog(catalog))
    }

    pub fn shutdown(mut self) {
        self.stop_thread();
    }

    fn stop_thread(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = self.command_tx.send(PlaybackCommand::Shutdown);
            if thread.join().is_err() {
                tracing::error!("audio engine thread panicked");
            }
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop_thread();
    }
}

struct EngineRuntime {
    state: PlaybackState,
    catalog: TrackCatalog,
    event_tx: Sender<PlaybackEvent>,
    sink: Option<MixerDeviceSink>,
    player: Option<Player>,
    loaded_track: Option<TrackId>,
}

impl EngineRuntime {
    fn new(catalog: TrackCatalog, event_tx: Sender<PlaybackEvent>) -> Self {
        Self {
            state: PlaybackState::new(),
            catalog,
            event_tx,
            sink: None,
            player: None,
            loaded_track: None,
        }
    }

    fn emit(&self, event: PlaybackEvent) {
        let _ = self.event_tx.send(event);
    }

    fn emit_state(&self) {
        self.emit(PlaybackEvent::StateChanged {
            snapshot: self.state.snapshot(),
        });
    }

    fn run(&mut self, command_rx: Receiver<PlaybackCommand>) {
        loop {
            match command_rx.recv_timeout(TICK_INTERVAL) {
                Ok(PlaybackCommand::Shutdown) => break,
                Ok(command) => self.handle_command(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.poll();
        }
        self.unload_player();
    }

    fn handle_command(&mut self, command: PlaybackCommand) {
        match command {
            PlaybackCommand::SetCatalog(catalog) => {
                self.catalog = catalog;
            }
            PlaybackCommand::Play { track_id, queue } => {
                self.state.play(track_id, queue);
                self.emit(PlaybackEvent::QueueChanged {
                    queue: self.state.queue().to_vec(),
                });
                self.load_and_play(track_id);
            }
            PlaybackCommand::Pause => self.handle_pause(),
            PlaybackCommand::Resume => self.handle_resume(),
            PlaybackCommand::TogglePlayPause => self.handle_toggle_play_pause(),
            PlaybackCommand::Next => {
                let navigation = self.state.next();
                self.apply_navigation(navigation);
            }
            PlaybackCommand::Previous => {
                self.sync_position();
                let position = self.state.position();
                let navigation = self.state.previous(position);
                self.apply_navigation(navigation);
            }
            PlaybackCommand::Seek(position) => self.handle_seek(position),
            PlaybackCommand::SetVolume(value) => self.handle_set_volume(value),
            PlaybackCommand::SetMuted(muted) => self.handle_set_muted(muted),
            PlaybackCommand::SetShuffle(enabled) => {
                if self.state.set_shuffle(enabled) {
                    self.emit_state();
                }
            }
            PlaybackCommand::SetRepeatMode(mode) => {
                if self.state.set_repeat(mode) {
                    self.emit_state();
                }
            }
            PlaybackCommand::Stop => self.handle_stop(),
            PlaybackCommand::Shutdown => {}
        }
    }

    fn handle_pause(&mut self) {
        if self.state.pause() {
            if let Some(player) = &self.player {
                player.pause();
            }
            let track_id = self.state.current_track();
            self.emit(PlaybackEvent::PlaybackPaused { track_id });
            self.emit_state();
        }
    }

    fn handle_resume(&mut self) {
        if self.state.resume() {
            if let Some(player) = &self.player {
                player.play();
            }
            let track_id = self.state.current_track();
            self.emit(PlaybackEvent::PlaybackResumed { track_id });
            self.emit_state();
        }
    }

    fn handle_toggle_play_pause(&mut self) {
        match self.state.status() {
            PlaybackStatus::Playing => self.handle_pause(),
            PlaybackStatus::Paused => self.handle_resume(),
            PlaybackStatus::Stopped => {
                if let Some(track_id) = self.state.current_track() {
                    let queue = self.state.queue().to_vec();
                    self.state.play(track_id, queue);
                    self.emit(PlaybackEvent::QueueChanged {
                        queue: self.state.queue().to_vec(),
                    });
                    self.load_and_play(track_id);
                }
            }
        }
    }

    fn handle_seek(&mut self, position: Duration) {
        let target = self.state.clamp_position(position);
        let seek_result = match self.player.as_ref() {
            Some(player) => player.try_seek(target),
            None => return,
        };
        match seek_result {
            Ok(()) => {
                self.state.seek(target);
                let position = self.state.position();
                self.emit(PlaybackEvent::PositionChanged {
                    position,
                    duration: self.state.duration(),
                });
            }
            Err(error) => {
                tracing::warn!(%error, position = ?target, "seek failed");
                let track_id = self.state.current_track();
                self.emit(PlaybackEvent::PlaybackError {
                    track_id,
                    message: "Could not seek in this track.".to_string(),
                });
            }
        }
    }

    fn handle_set_volume(&mut self, value: f32) {
        if self.state.set_volume(value) {
            if let Some(player) = &self.player {
                player.set_volume(self.state.effective_volume());
            }
            self.emit_state();
        }
    }

    fn handle_set_muted(&mut self, muted: bool) {
        if self.state.set_muted(muted) {
            if let Some(player) = &self.player {
                player.set_volume(self.state.effective_volume());
            }
            self.emit_state();
        }
    }

    fn handle_stop(&mut self) {
        let had_player = self.player.is_some();
        self.unload_player();
        let changed = self.state.stop();
        if changed || had_player {
            let track_id = self.state.current_track();
            self.emit(PlaybackEvent::PlaybackStopped { track_id });
            self.emit_state();
        }
    }

    fn ensure_sink(&mut self) -> Result<(), String> {
        if self.sink.is_none() {
            let mut sink = DeviceSinkBuilder::open_default_sink()
                .map_err(|error| format!("open audio output: {error}"))?;
            sink.log_on_drop(false);
            self.sink = Some(sink);
        }
        Ok(())
    }

    fn unload_player(&mut self) {
        if let Some(player) = self.player.take() {
            player.stop();
        }
        self.loaded_track = None;
    }

    fn try_load_and_play(&mut self, track_id: TrackId) -> Result<(), String> {
        let entry = self
            .catalog
            .get(&track_id)
            .cloned()
            .ok_or_else(|| "track is not in the audio catalog".to_string())?;
        let file = File::open(&entry.path)
            .map_err(|error| format!("open {}: {error}", entry.path.display()))?;
        let decoder = Decoder::try_from(BufReader::new(file))
            .map_err(|error| format!("decode {}: {error}", entry.path.display()))?;
        let decoder_duration = decoder.total_duration();
        self.ensure_sink()?;
        self.unload_player();

        let player = {
            let sink = self
                .sink
                .as_ref()
                .ok_or_else(|| "audio output is not available".to_string())?;
            Player::connect_new(sink.mixer())
        };
        player.set_volume(self.state.effective_volume());
        player.append(decoder);
        if self.state.status() == PlaybackStatus::Paused {
            player.pause();
        } else {
            player.play();
        }

        let duration = decoder_duration.or(entry.duration);
        self.state.set_duration(duration);
        self.state.set_position(Duration::ZERO);
        self.player = Some(player);
        self.loaded_track = Some(track_id);
        Ok(())
    }

    fn load_and_play(&mut self, track_id: TrackId) {
        if let Err(error) = self.try_load_and_play(track_id) {
            tracing::warn!(track = track_id.as_u64(), %error, "playback failed");
            self.unload_player();
            self.state.stop();
            self.emit(PlaybackEvent::PlaybackError {
                track_id: Some(track_id),
                message:
                    "This track could not be played. It may be missing, unreadable, or unsupported."
                        .to_string(),
            });
            let current = self.state.current_track();
            self.emit(PlaybackEvent::PlaybackStopped { track_id: current });
            self.emit_state();
            return;
        }

        let duration = self.state.duration();
        let queue_index = self.state.current_index();
        self.emit(PlaybackEvent::TrackChanged {
            track_id: Some(track_id),
            queue_index,
            duration,
        });
        if let Some(duration) = duration {
            self.emit(PlaybackEvent::DurationAvailable { track_id, duration });
        }
        self.emit(PlaybackEvent::PlaybackStarted { track_id });
        self.emit_state();
    }

    fn restart_loaded_track(&mut self, track_id: TrackId) {
        if let Some(player) = self.player.as_ref() {
            match player.try_seek(Duration::ZERO) {
                Ok(()) => {
                    player.play();
                    self.state.set_position(Duration::ZERO);
                    self.emit(PlaybackEvent::PositionChanged {
                        position: Duration::ZERO,
                        duration: self.state.duration(),
                    });
                    self.emit(PlaybackEvent::PlaybackStarted { track_id });
                    self.emit_state();
                    return;
                }
                Err(error) => {
                    tracing::warn!(%error, "restart seek failed; reloading track");
                }
            }
        }
        self.load_and_play(track_id);
    }

    fn apply_navigation(&mut self, navigation: Navigation) {
        match navigation {
            Navigation::Play { index, restart } => {
                let Some(track_id) = self.state.track_at(index) else {
                    return;
                };
                if restart && self.loaded_track == Some(track_id) && self.player.is_some() {
                    self.restart_loaded_track(track_id);
                } else {
                    self.load_and_play(track_id);
                }
            }
            Navigation::StopRetainCurrent => {
                self.unload_player();
                let track_id = self.state.current_track();
                self.emit(PlaybackEvent::PlaybackStopped { track_id });
                self.emit_state();
            }
            Navigation::None => {}
        }
    }

    fn sync_position(&mut self) {
        let position = match self.player.as_ref() {
            Some(player)
                if matches!(
                    self.state.status(),
                    PlaybackStatus::Playing | PlaybackStatus::Paused
                ) =>
            {
                Some(player.get_pos())
            }
            _ => None,
        };
        if let Some(position) = position {
            self.state.set_position(position);
        }
    }

    fn poll(&mut self) {
        let (position, ended) = match self.player.as_ref() {
            Some(player) if self.state.status() == PlaybackStatus::Playing => {
                (Some(player.get_pos()), player.empty())
            }
            _ => (None, false),
        };

        if let Some(position) = position {
            let position = self.state.clamp_position(position);
            if position != self.state.position() {
                self.state.set_position(position);
                self.emit(PlaybackEvent::PositionChanged {
                    position,
                    duration: self.state.duration(),
                });
            }
        }

        if ended {
            let ended_track = self.loaded_track.or_else(|| self.state.current_track());
            self.unload_player();
            self.emit(PlaybackEvent::TrackEnded {
                track_id: ended_track,
            });
            let navigation = self.state.track_ended();
            self.apply_navigation(navigation);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::AudioEngine;
    use crate::audio::commands::{PlaybackCommand, TrackCatalog};
    use crate::audio::events::{PlaybackEvent, PlaybackStatus};
    use crate::model::TrackId;

    #[test]
    fn missing_track_reports_error_and_engine_stays_usable() {
        let engine =
            AudioEngine::spawn_with_catalog(TrackCatalog::new()).expect("spawn audio engine");
        let missing = TrackId::from_path(&PathBuf::from("/music/missing.mp3"));
        engine
            .send(PlaybackCommand::Play {
                track_id: missing,
                queue: vec![missing],
            })
            .expect("send play");

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_error = false;
        let mut saw_stopped = false;
        while Instant::now() < deadline && !(saw_error && saw_stopped) {
            match engine.events().recv_timeout(Duration::from_millis(50)) {
                Ok(PlaybackEvent::PlaybackError { track_id, .. }) => {
                    assert_eq!(track_id, Some(missing));
                    saw_error = true;
                }
                Ok(PlaybackEvent::StateChanged { snapshot })
                    if snapshot.status == PlaybackStatus::Stopped =>
                {
                    saw_stopped = true;
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        assert!(saw_error, "expected playback error event");
        assert!(saw_stopped, "expected stopped state after failed play");

        // The engine still accepts commands after a failed track.
        engine
            .send(PlaybackCommand::SetVolume(0.25))
            .expect("send volume after error");
        engine.shutdown();
    }
}
