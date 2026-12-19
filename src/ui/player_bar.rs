use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, Bounds, Context, FontWeight, MouseButton, Pixels, Point, div, prelude::*, px,
    relative,
};

use super::{artwork, theme, widgets};
use crate::app::AetherApp;
use crate::audio::{PlaybackStatus, RepeatMode};

pub fn format_time(duration: Duration) -> String {
    let total_seconds = duration.as_secs();
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn pointer_fraction(position: Point<Pixels>, bounds: Bounds<Pixels>) -> Option<f32> {
    let width = bounds.size.width.as_f32();
    if width <= 0.0 {
        return None;
    }
    Some(((position.x - bounds.left()).as_f32() / width).clamp(0.0, 1.0))
}

pub fn render_player_bar(
    app: &AetherApp,
    viewport_width: f32,
    cx: &mut Context<AetherApp>,
) -> AnyElement {
    let narrow = viewport_width < 900.0;
    let bar_padding = if narrow { 16.0 } else { 24.0 };
    let left_width = if viewport_width < 980.0 { 210.0 } else { 280.0 };
    let right_width = if narrow { 140.0 } else { 180.0 };
    let volume_slider_width = if narrow { 76.0 } else { 104.0 };

    let current_track = app.current_track();
    let duration = app
        .playback
        .duration
        .or_else(|| current_track.and_then(|track| track.duration));
    let elapsed = app.playback.position;
    let seek_fraction = match duration {
        Some(duration) if duration.as_secs_f64() > 0.0 => {
            (elapsed.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0) as f32
        }
        _ => 0.0,
    };

    // ----- Left: artwork + current track metadata -----
    let art = match current_track {
        Some(track) => artwork::artwork_element(
            track.artwork.as_ref(),
            track.id,
            &app.artwork_cache,
            px(56.0),
        ),
        None => artwork::placeholder_artwork(px(56.0)),
    };
    let title = current_track
        .map(|track| track.title.clone())
        .unwrap_or_else(|| "Nothing playing".to_string());
    let artist = current_track
        .map(|track| track.artist.clone())
        .unwrap_or_else(|| "Select a track to begin".to_string());
    let folder = current_track
        .map(|track| app.playlist_name_for_track(track))
        .unwrap_or_else(|| "Local Library".to_string());

    let mut track_meta = div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w(px(0.0))
        .flex_1()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .text_color(if current_track.is_some() {
                    theme::text_primary()
                } else {
                    theme::text_secondary()
                })
                .child(title),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::text_secondary())
                .truncate()
                .child(artist),
        );
    if let Some(error) = &app.playback_error {
        track_meta = track_meta.child(
            div()
                .text_size(px(10.0))
                .text_color(theme::error())
                .truncate()
                .child(format!("Playback error: {error}")),
        );
    } else {
        track_meta = track_meta.child(
            div()
                .text_size(px(10.0))
                .text_color(theme::text_muted())
                .truncate()
                .child(folder),
        );
    }

    let left_section = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .w(px(left_width))
        .flex_shrink_0()
        .min_w(px(0.0))
        .child(art)
        .child(track_meta);

    // ----- Center: transport controls + progress -----
    let is_playing = app.playback.status == PlaybackStatus::Playing;
    let repeat_glyph = match app.playback.repeat {
        RepeatMode::One => "↻1",
        RepeatMode::Off | RepeatMode::All => "↻",
    };
    let repeat_active = app.playback.repeat != RepeatMode::Off;

    let controls = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_3()
        .child(
            widgets::icon_button("player-shuffle", "⇄", app.playback.shuffle, 32.0)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_shuffle(window, cx))),
        )
        .child(
            widgets::icon_button("player-previous", "⏮", false, 32.0)
                .on_click(cx.listener(|this, _, window, cx| this.play_previous(window, cx))),
        )
        .child(
            widgets::play_pause_button(is_playing)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_play_pause(window, cx))),
        )
        .child(
            widgets::icon_button("player-next", "⏭", false, 32.0)
                .on_click(cx.listener(|this, _, window, cx| this.play_next(window, cx))),
        )
        .child(
            widgets::icon_button("player-repeat", repeat_glyph, repeat_active, 32.0)
                .on_click(cx.listener(|this, _, window, cx| this.cycle_repeat(window, cx))),
        );

    let seek_bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
    let seek_bounds_prepaint = Rc::clone(&seek_bounds);
    let seek_bounds_down = Rc::clone(&seek_bounds);
    let seek_bounds_move = Rc::clone(&seek_bounds);
    let seek_bar = div()
        .relative()
        .flex()
        .items_center()
        .h(px(18.0))
        .flex_1()
        .min_w(px(80.0))
        .cursor_pointer()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(5.0))
                .rounded_full()
                .bg(theme::slider_track())
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(seek_fraction))
                        .rounded_full()
                        .bg(theme::accent()),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(relative(seek_fraction))
                .ml(px(-6.0))
                .size(px(12.0))
                .rounded_full()
                .bg(theme::accent())
                .border_2()
                .border_color(theme::background()),
        )
        .child(
            gpui::canvas(
                move |bounds, _, _| {
                    seek_bounds_prepaint.set(Some(bounds));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                this.blur_search(window, cx);
                this.is_seeking = true;
                if let Some(bounds) = seek_bounds_down.get() {
                    this.seek_from_pointer(event.position, bounds, cx);
                }
                cx.notify();
            }),
        )
        .on_mouse_move(
            cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.is_seeking {
                    if let Some(bounds) = seek_bounds_move.get() {
                        this.seek_from_pointer(event.position, bounds, cx);
                    }
                }
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if this.is_seeking {
                    this.is_seeking = false;
                    cx.notify();
                }
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if this.is_seeking {
                    this.is_seeking = false;
                    cx.notify();
                }
            }),
        );

    let progress_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .max_w(px(560.0))
        .child(
            div()
                .w(px(42.0))
                .flex()
                .justify_end()
                .text_size(px(11.0))
                .text_color(theme::text_muted())
                .child(format_time(elapsed)),
        )
        .child(seek_bar)
        .child(
            div()
                .w(px(42.0))
                .text_size(px(11.0))
                .text_color(theme::text_muted())
                .child(format_time(duration.unwrap_or(Duration::ZERO))),
        );

    let center_section = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .flex_1()
        .min_w(px(0.0))
        .child(controls)
        .child(progress_row);

    // ----- Right: mute + volume -----
    let mute_glyph = if app.playback.muted {
        "🔇"
    } else if app.playback.volume <= 0.001 {
        "🔈"
    } else {
        "🔊"
    };
    let mute_button = widgets::icon_button("player-mute", mute_glyph, app.playback.muted, 32.0)
        .on_click(cx.listener(|this, _, window, cx| this.toggle_mute(window, cx)));

    let volume_fraction = app.playback.volume.clamp(0.0, 1.0);
    let volume_bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
    let volume_bounds_prepaint = Rc::clone(&volume_bounds);
    let volume_bounds_down = Rc::clone(&volume_bounds);
    let volume_bounds_move = Rc::clone(&volume_bounds);
    let volume_bar = div()
        .relative()
        .flex()
        .items_center()
        .h(px(18.0))
        .w(px(volume_slider_width))
        .flex_shrink_0()
        .cursor_pointer()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(4.0))
                .rounded_full()
                .bg(theme::slider_track())
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(volume_fraction))
                        .rounded_full()
                        .bg(if app.playback.muted {
                            theme::text_secondary()
                        } else {
                            theme::accent()
                        }),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(4.0))
                .left(relative(volume_fraction))
                .ml(px(-5.0))
                .size(px(10.0))
                .rounded_full()
                .bg(if app.playback.muted {
                    theme::text_secondary()
                } else {
                    theme::accent()
                })
                .border_1()
                .border_color(theme::background()),
        )
        .child(
            gpui::canvas(
                move |bounds, _, _| {
                    volume_bounds_prepaint.set(Some(bounds));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                this.is_adjusting_volume = true;
                if let Some(bounds) = volume_bounds_down.get() {
                    if let Some(fraction) = pointer_fraction(event.position, bounds) {
                        this.adjust_volume_fraction(fraction, window, cx);
                    }
                }
                cx.notify();
            }),
        )
        .on_mouse_move(
            cx.listener(move |this, event: &gpui::MouseMoveEvent, window, cx| {
                if this.is_adjusting_volume {
                    if let Some(bounds) = volume_bounds_move.get() {
                        if let Some(fraction) = pointer_fraction(event.position, bounds) {
                            this.adjust_volume_fraction(fraction, window, cx);
                        }
                    }
                }
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if this.is_adjusting_volume {
                    this.is_adjusting_volume = false;
                    cx.notify();
                }
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if this.is_adjusting_volume {
                    this.is_adjusting_volume = false;
                    cx.notify();
                }
            }),
        );

    let right_section = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap_2()
        .w(px(right_width))
        .flex_shrink_0()
        .child(mute_button)
        .child(volume_bar);

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_4()
        .w_full()
        .h(px(96.0))
        .flex_shrink_0()
        .px(px(bar_padding))
        .py_3()
        .bg(theme::player_surface())
        .border_t_1()
        .border_color(theme::border())
        .shadow_lg()
        .child(left_section)
        .child(center_section)
        .child(right_section)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::format_time;

    #[test]
    fn formats_track_times() {
        assert_eq!(format_time(Duration::from_secs(0)), "0:00");
        assert_eq!(format_time(Duration::from_secs(65)), "1:05");
        assert_eq!(format_time(Duration::from_secs(3661)), "1:01:01");
    }
}
