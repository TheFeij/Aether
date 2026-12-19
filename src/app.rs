use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, Bounds, Context, FocusHandle, Image, KeyDownEvent, Pixels, Render, Window, div,
    prelude::*, px, relative,
};

use crate::audio::{
    AudioEngine, PlaybackCommand, PlaybackEvent, PlaybackSnapshot, PlaybackState, PlaybackStatus,
    RepeatMode, TrackCatalog, TrackCatalogEntry,
};
use crate::config::{Config, load_config, save_config};
use crate::library::scanner::{ScanEvent, ScanHandle, default_worker_count, spawn_scan};
use crate::model::{ALL_SONGS_ID, Library, PlaylistId, Track, TrackId};
use crate::search::filter_playlist;
use crate::ui::{header, library_view, player_bar, sidebar, theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct ToastMessage {
    pub message: String,
    pub kind: ToastKind,
    pub expires_at: Instant,
}

pub struct AetherApp {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) library: Library,
    pub(crate) root_path: Option<PathBuf>,
    pub(crate) selected_playlist: PlaylistId,
    pub(crate) search_query: String,
    pub(crate) search_focused: bool,
    pub(crate) scanning: bool,
    pub(crate) scan_progress: (usize, usize),
    pub(crate) load_error: Option<String>,
    pub(crate) scan_handle: Option<ScanHandle>,
    pub(crate) audio: Option<AudioEngine>,
    pub(crate) playback: PlaybackSnapshot,
    pub(crate) playback_error: Option<String>,
    pub(crate) audio_error_shown: bool,
    pub(crate) picker_open: bool,
    pub(crate) artwork_cache: RefCell<HashMap<TrackId, Arc<Image>>>,
    pub(crate) is_seeking: bool,
    pub(crate) is_adjusting_volume: bool,
    pub(crate) toast: Option<ToastMessage>,
}

impl AetherApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let (audio, audio_start_error) = match AudioEngine::spawn() {
            Ok(engine) => (Some(engine), None),
            Err(error) => {
                tracing::error!(%error, "could not start audio engine");
                (None, Some(format!("Audio engine could not start: {error}")))
            }
        };

        let mut app = Self {
            focus_handle,
            library: Library::empty(),
            root_path: None,
            selected_playlist: ALL_SONGS_ID,
            search_query: String::new(),
            search_focused: false,
            scanning: false,
            scan_progress: (0, 0),
            load_error: None,
            scan_handle: None,
            audio,
            playback: PlaybackState::new().snapshot(),
            playback_error: None,
            audio_error_shown: false,
            picker_open: false,
            artwork_cache: RefCell::new(HashMap::new()),
            is_seeking: false,
            is_adjusting_volume: false,
            toast: None,
        };

        let config = load_config();
        if let Some(last_root) = config.last_root {
            if last_root.is_dir() {
                app.start_scan(last_root, cx);
            } else {
                app.show_toast(
                    "Your previously selected music folder was not found. Choose a folder to begin.",
                    ToastKind::Info,
                    cx,
                );
            }
        }
        if let Some(message) = audio_start_error {
            app.audio_error_shown = true;
            app.show_toast(message, ToastKind::Error, cx);
        }

        app.start_background_polling(cx);
        app
    }

    fn start_background_polling(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let updated = this.update(cx, |app, cx| app.poll_background(cx));
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll_background(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;

        let mut audio_events = Vec::new();
        if let Some(engine) = &self.audio {
            loop {
                match engine.try_recv_event() {
                    Ok(event) => audio_events.push(event),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                }
            }
        }
        for event in audio_events {
            changed = true;
            self.handle_playback_event(event, cx);
        }

        let mut scan_events = Vec::new();
        if let Some(handle) = &self.scan_handle {
            loop {
                match handle.events.try_recv() {
                    Ok(event) => scan_events.push(event),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                }
            }
        }
        let mut scan_terminal = false;
        for event in scan_events {
            changed = true;
            if matches!(event, ScanEvent::Finished { .. } | ScanEvent::Failed { .. }) {
                scan_terminal = true;
            }
            self.handle_scan_event(event, cx);
        }
        if scan_terminal {
            self.finish_scan_handle(cx);
        }

        if self
            .toast
            .as_ref()
            .is_some_and(|toast| Instant::now() >= toast.expires_at)
        {
            self.toast = None;
            changed = true;
        }

        if changed {
            cx.notify();
        }
    }

    fn handle_scan_event(&mut self, event: ScanEvent, cx: &mut Context<Self>) {
        match event {
            ScanEvent::LibraryBuilt {
                library,
                total_tracks,
            } => {
                self.library = library;
                self.selected_playlist = ALL_SONGS_ID;
                self.load_error = None;
                self.scan_progress = (0, total_tracks);
                self.artwork_cache.borrow_mut().clear();
                let catalog = catalog_for(&self.library);
                self.send_playback(PlaybackCommand::SetCatalog(catalog), cx);
            }
            ScanEvent::TrackUpdated { track_id, metadata } => {
                self.artwork_cache.borrow_mut().remove(&track_id);
                self.library.apply_metadata(
                    track_id,
                    metadata.title,
                    metadata.artist,
                    metadata.album,
                    metadata.duration,
                    metadata.artwork,
                );
            }
            ScanEvent::Progress { processed, total } => {
                self.scan_progress = (processed, total);
            }
            ScanEvent::Finished {
                cancelled,
                failed_metadata,
            } => {
                self.scanning = false;
                if cancelled {
                    return;
                }
                let catalog = catalog_for(&self.library);
                self.send_playback(PlaybackCommand::SetCatalog(catalog), cx);
                let total = self.library.total_track_count();
                let message = if failed_metadata > 0 {
                    format!(
                        "Loaded {total} tracks. {failed_metadata} metadata entries were unreadable."
                    )
                } else {
                    format!("Loaded {total} tracks.")
                };
                self.show_toast(message, ToastKind::Info, cx);
            }
            ScanEvent::Failed { message } => {
                self.scanning = false;
                self.load_error = Some(message.clone());
                self.show_toast(
                    format!("Could not scan folder: {message}"),
                    ToastKind::Error,
                    cx,
                );
            }
        }
    }

    fn finish_scan_handle(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.scan_handle.take() {
            cx.background_executor()
                .spawn(async move {
                    handle.join();
                })
                .detach();
        }
    }

    fn cancel_current_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.scan_handle.take() {
            handle.cancel();
            cx.background_executor()
                .spawn(async move {
                    handle.join();
                })
                .detach();
        }
    }

    fn handle_playback_event(&mut self, event: PlaybackEvent, cx: &mut Context<Self>) {
        match event {
            PlaybackEvent::StateChanged { snapshot } => {
                self.playback = snapshot;
            }
            PlaybackEvent::PositionChanged { position, duration } => {
                self.playback.position = position;
                if duration.is_some() {
                    self.playback.duration = duration;
                }
            }
            PlaybackEvent::DurationAvailable { track_id, duration } => {
                if self.playback.current_track == Some(track_id) {
                    self.playback.duration = Some(duration);
                }
            }
            PlaybackEvent::QueueChanged { queue } => {
                self.playback.queue = queue;
            }
            PlaybackEvent::PlaybackStarted { .. } => {
                self.playback_error = None;
            }
            PlaybackEvent::PlaybackError { message, .. } => {
                self.playback_error = Some(message.clone());
                self.show_toast(format!("Playback error: {message}"), ToastKind::Error, cx);
            }
            PlaybackEvent::PlaybackPaused { .. } => {
                self.playback.status = PlaybackStatus::Paused;
            }
            PlaybackEvent::PlaybackResumed { .. } => {
                self.playback.status = PlaybackStatus::Playing;
            }
            PlaybackEvent::PlaybackStopped { .. } => {
                self.playback.status = PlaybackStatus::Stopped;
                self.playback.position = Duration::ZERO;
            }
            PlaybackEvent::TrackChanged { .. } | PlaybackEvent::TrackEnded { .. } => {}
        }
    }

    fn start_scan(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.cancel_current_scan(cx);
        self.send_playback(PlaybackCommand::Stop, cx);
        self.send_playback(PlaybackCommand::SetCatalog(TrackCatalog::new()), cx);

        self.root_path = Some(root.clone());
        self.library = Library::empty();
        self.selected_playlist = ALL_SONGS_ID;
        self.search_query.clear();
        self.search_focused = false;
        self.playback_error = None;
        self.load_error = None;
        self.is_seeking = false;
        self.is_adjusting_volume = false;
        self.artwork_cache.borrow_mut().clear();
        self.scanning = true;
        self.scan_progress = (0, 0);

        let handle = spawn_scan(root, default_worker_count());
        self.scan_handle = Some(handle);
        cx.notify();
    }

    pub fn load_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !path.is_dir() {
            self.show_toast(
                format!("That folder is not available: {}", path.display()),
                ToastKind::Error,
                cx,
            );
            return;
        }
        self.start_scan(path.clone(), cx);
        let config = Config {
            last_root: Some(path.clone()),
        };
        if let Err(error) = save_config(&config) {
            tracing::warn!(%error, "could not persist last selected folder");
            self.show_toast(
                "Could not save the last selected folder preference.",
                ToastKind::Error,
                cx,
            );
        } else {
            let name = folder_display_name(&path);
            self.show_toast(format!("Scanning \"{name}\"..."), ToastKind::Info, cx);
        }
    }

    pub(crate) fn open_folder_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        if self.picker_open {
            return;
        }
        self.picker_open = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("Choose songs folder")
                        .pick_folder()
                })
                .await;
            this.update(cx, |this, cx| {
                this.picker_open = false;
                if let Some(path) = picked {
                    this.load_folder(path, cx);
                } else {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn select_playlist(
        &mut self,
        playlist_id: PlaylistId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.blur_search(window, cx);
        if self.selected_playlist != playlist_id {
            self.selected_playlist = playlist_id;
            cx.notify();
        }
    }

    pub(crate) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_focused = true;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn blur_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.search_focused;
        self.search_focused = false;
        window.focus(&self.focus_handle, cx);
        if changed {
            cx.notify();
        }
    }

    pub(crate) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_query.clear();
        self.search_focused = true;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn dismiss_toast(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        self.toast = None;
        cx.notify();
    }

    pub(crate) fn show_toast(
        &mut self,
        message: impl Into<String>,
        kind: ToastKind,
        cx: &mut Context<Self>,
    ) {
        self.toast = Some(ToastMessage {
            message: message.into(),
            kind,
            expires_at: Instant::now() + Duration::from_secs(4),
        });
        cx.notify();
    }

    pub(crate) fn visible_tracks(&self) -> Vec<&Track> {
        filter_playlist(&self.library, self.selected_playlist, &self.search_query)
    }

    pub(crate) fn visible_track_ids(&self) -> Vec<TrackId> {
        self.visible_tracks()
            .into_iter()
            .map(|track| track.id)
            .collect()
    }

    pub(crate) fn current_track(&self) -> Option<&Track> {
        self.playback
            .current_track
            .and_then(|track_id| self.library.track(track_id))
    }

    pub(crate) fn selected_playlist_name(&self) -> String {
        self.library
            .playlist(self.selected_playlist)
            .map(|playlist| playlist.name.clone())
            .unwrap_or_else(|| "All Songs".to_string())
    }

    pub(crate) fn playlist_name_for_track(&self, track: &Track) -> String {
        self.library
            .playlist(track.playlist_id)
            .map(|playlist| playlist.name.clone())
            .unwrap_or_else(|| track.album.clone())
    }

    pub(crate) fn folder_display_name(&self) -> String {
        self.root_path
            .as_deref()
            .map(folder_display_name)
            .unwrap_or_else(|| "No Folder".to_string())
    }

    pub(crate) fn playlist_count(&self) -> usize {
        self.library.playlists().len().saturating_sub(1)
    }

    fn send_playback(&mut self, command: PlaybackCommand, cx: &mut Context<Self>) {
        let result = match &self.audio {
            Some(engine) => engine.send(command).map_err(|error| error.to_string()),
            None => Err("audio engine is not available".to_string()),
        };
        if let Err(error) = result {
            tracing::warn!(%error, "could not send playback command");
            if !self.audio_error_shown {
                self.audio_error_shown = true;
                self.show_toast(format!("Audio engine error: {error}"), ToastKind::Error, cx);
            }
        }
    }

    pub(crate) fn play_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        let queue = self.visible_track_ids();
        let Some(first) = queue.first().copied() else {
            self.show_toast("There are no tracks to play.", ToastKind::Info, cx);
            return;
        };
        self.playback_error = None;
        self.send_playback(
            PlaybackCommand::Play {
                track_id: first,
                queue,
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn shuffle_play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        let queue = self.visible_track_ids();
        let Some(first_track) = queue.first().copied() else {
            self.show_toast("There are no tracks to shuffle.", ToastKind::Info, cx);
            return;
        };
        let index = random_index(queue.len());
        let track_id = queue.get(index).copied().unwrap_or(first_track);
        self.playback_error = None;
        self.send_playback(PlaybackCommand::SetShuffle(true), cx);
        self.send_playback(PlaybackCommand::Play { track_id, queue }, cx);
        cx.notify();
    }

    pub(crate) fn on_track_clicked(
        &mut self,
        track_id: TrackId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.blur_search(window, cx);
        let mut queue = self.visible_track_ids();
        if queue.is_empty() {
            queue.push(track_id);
        }
        self.playback_error = None;
        self.send_playback(PlaybackCommand::Play { track_id, queue }, cx);
        cx.notify();
    }

    pub(crate) fn toggle_play_pause(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        if self.current_track().is_none() {
            if self.visible_tracks().is_empty() {
                self.show_toast("There are no playable tracks.", ToastKind::Info, cx);
            } else {
                self.play_all(window, cx);
            }
            return;
        }
        self.send_playback(PlaybackCommand::TogglePlayPause, cx);
    }

    pub(crate) fn play_previous(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        if self.current_track().is_some() {
            self.send_playback(PlaybackCommand::Previous, cx);
        }
    }

    pub(crate) fn play_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        if self.current_track().is_some() {
            self.send_playback(PlaybackCommand::Next, cx);
        }
    }

    pub(crate) fn toggle_shuffle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        let enabled = !self.playback.shuffle;
        self.send_playback(PlaybackCommand::SetShuffle(enabled), cx);
    }

    pub(crate) fn cycle_repeat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        let next = match self.playback.repeat {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        self.send_playback(PlaybackCommand::SetRepeatMode(next), cx);
    }

    pub(crate) fn toggle_mute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur_search(window, cx);
        let muted = !self.playback.muted;
        self.playback.muted = muted;
        self.playback.effective_volume = if muted { 0.0 } else { self.playback.volume };
        self.send_playback(PlaybackCommand::SetMuted(muted), cx);
        cx.notify();
    }

    pub(crate) fn adjust_volume_fraction(
        &mut self,
        fraction: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.blur_search(window, cx);
        let volume = fraction.clamp(0.0, 1.0);
        self.playback.volume = volume;
        let was_muted = self.playback.muted;
        if was_muted {
            self.playback.muted = false;
        }
        self.playback.effective_volume = if self.playback.muted { 0.0 } else { volume };
        self.send_playback(PlaybackCommand::SetVolume(volume), cx);
        if was_muted {
            self.send_playback(PlaybackCommand::SetMuted(false), cx);
        }
        cx.notify();
    }

    pub(crate) fn seek_fraction(&mut self, fraction: f32, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        let Some(duration) = self
            .playback
            .duration
            .or_else(|| self.current_track().and_then(|track| track.duration))
        else {
            return;
        };
        let fraction = fraction.clamp(0.0, 1.0);
        let target = duration.mul_f64(f64::from(fraction));
        self.playback.position = target;
        self.send_playback(PlaybackCommand::Seek(target), cx);
        cx.notify();
    }

    pub(crate) fn seek_from_pointer(
        &mut self,
        position: gpui::Point<Pixels>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let width = bounds.size.width.as_f32();
        if width <= 0.0 {
            return;
        }
        let fraction = ((position.x - bounds.left()).as_f32() / width).clamp(0.0, 1.0);
        self.seek_fraction(fraction, cx);
    }

    fn seek_relative(&mut self, seconds: i64, cx: &mut Context<Self>) {
        if self.playback.status == PlaybackStatus::Stopped || self.current_track().is_none() {
            return;
        }
        let current = self.playback.position.as_secs_f64();
        let mut target = (current + seconds as f64).max(0.0);
        let duration = self
            .playback
            .duration
            .or_else(|| self.current_track().and_then(|track| track.duration));
        if let Some(duration) = duration {
            target = target.min(duration.as_secs_f64());
        }
        let target = Duration::from_secs_f64(target);
        self.playback.position = target;
        self.send_playback(PlaybackCommand::Seek(target), cx);
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.as_str();
        let modifiers = keystroke.modifiers;

        if self.search_focused {
            match key {
                "escape" => {
                    self.search_query.clear();
                    self.search_focused = false;
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                }
                "enter" => {
                    self.search_focused = false;
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                }
                "backspace" => {
                    if self.search_query.pop().is_some() {
                        cx.notify();
                    }
                }
                "space" => {
                    if !modifiers.control && !modifiers.alt && !modifiers.platform {
                        self.search_query.push(' ');
                        cx.notify();
                    }
                }
                _ => {
                    if modifiers.control || modifiers.alt || modifiers.platform {
                        return;
                    }
                    if let Some(text) = &keystroke.key_char {
                        if !text.is_empty() && !text.chars().any(char::is_control) {
                            self.search_query.push_str(text);
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }

        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.shift {
            return;
        }
        match key {
            "space" => self.toggle_play_pause(window, cx),
            "right" => self.seek_relative(5, cx),
            "left" => self.seek_relative(-5, cx),
            _ => {}
        }
    }

    fn render_toast(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(toast) = &self.toast else {
            return div().into_any_element();
        };
        let is_error = toast.kind == ToastKind::Error;
        let accent = if is_error {
            theme::error()
        } else {
            theme::accent()
        };
        div()
            .absolute()
            .top(px(80.0))
            .right(px(24.0))
            .w(px(400.0))
            .max_w(relative(0.86))
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .rounded_xl()
            .bg(theme::surface_elevated())
            .border_1()
            .border_color(if is_error {
                theme::error_border()
            } else {
                theme::accent_border()
            })
            .shadow_xl()
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(8.0))
                    .rounded_full()
                    .bg(accent),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_sm()
                    .text_color(theme::text_primary())
                    .whitespace_normal()
                    .child(toast.message.clone()),
            )
            .child(
                div()
                    .id("toast-dismiss")
                    .flex_shrink_0()
                    .size(px(24.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme::text_muted())
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::surface_hover()))
                    .child("x")
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_toast(window, cx))),
            )
            .into_any_element()
    }
}

impl Render for AetherApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_width = window.viewport_size().width.as_f32();
        let sidebar_width = sidebar::sidebar_width(viewport_width);
        let header = header::render_header(self, viewport_width, cx);
        let sidebar = sidebar::render_sidebar(self, sidebar_width, cx);
        let main_content =
            library_view::render_main_content(self, viewport_width, sidebar_width, cx);
        let player_bar = player_bar::render_player_bar(self, viewport_width, cx);
        let toast = self.toast.as_ref().map(|_| self.render_toast(cx));

        let mut root = div()
            .id("aether-root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme::background())
            .text_color(theme::text_primary())
            .font_family(theme::FONT_FAMILY)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(sidebar)
                    .child(main_content),
            )
            .child(player_bar);
        if let Some(toast) = toast {
            root = root.child(toast);
        }
        root
    }
}

impl Drop for AetherApp {
    fn drop(&mut self) {
        if let Some(handle) = self.scan_handle.take() {
            handle.cancel();
        }
    }
}

fn catalog_for(library: &Library) -> TrackCatalog {
    library
        .tracks()
        .iter()
        .map(|track| {
            (
                track.id,
                TrackCatalogEntry {
                    path: track.path.clone(),
                    duration: track.duration,
                },
            )
        })
        .collect()
}

fn folder_display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn random_index(len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    let mixed = nanos ^ (nanos >> 17) ^ (nanos << 13);
    (mixed as usize) % len
}
