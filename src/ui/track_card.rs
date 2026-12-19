use gpui::{AnyElement, Context, FontWeight, Pixels, div, prelude::*, px, relative};

use super::{artwork, theme};
use crate::app::AetherApp;
use crate::audio::PlaybackStatus;
use crate::model::Track;

pub fn render_track_card(
    app: &AetherApp,
    track: &Track,
    art_size: Pixels,
    show_folder_badge: bool,
    cx: &mut Context<AetherApp>,
) -> AnyElement {
    let track_id = track.id;
    let is_current = app.playback.current_track == Some(track_id);
    let is_playing = is_current && app.playback.status == PlaybackStatus::Playing;
    let folder_name = app.playlist_name_for_track(track);
    let artwork_element = artwork::artwork_element(
        track.artwork.as_ref(),
        track_id,
        &app.artwork_cache,
        art_size,
    );

    let mut artwork_wrap = div()
        .relative()
        .w_full()
        .flex_shrink_0()
        .child(artwork_element);

    if show_folder_badge {
        artwork_wrap = artwork_wrap.child(
            div()
                .absolute()
                .top_2()
                .left_2()
                .max_w(relative(0.86))
                .px_2()
                .py(px(3.0))
                .rounded_md()
                .bg(theme::overlay())
                .border_1()
                .border_color(theme::border_subtle())
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_primary())
                .truncate()
                .child(folder_name),
        );
    }

    if is_current {
        artwork_wrap = artwork_wrap.child(
            div()
                .absolute()
                .bottom_2()
                .right_2()
                .px_2()
                .py(px(3.0))
                .rounded_md()
                .bg(theme::overlay())
                .border_1()
                .border_color(theme::accent_border())
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(div().size(px(6.0)).rounded_full().bg(if is_playing {
                    theme::accent()
                } else {
                    theme::text_secondary()
                }))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_playing {
                            theme::accent_light()
                        } else {
                            theme::text_secondary()
                        })
                        .child(if is_playing { "Playing" } else { "Paused" }),
                ),
        );
    }

    div()
        .id(("track-card", track_id.as_u64()))
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .p_2()
        .rounded_xl()
        .bg(if is_current {
            theme::surface_hover()
        } else {
            theme::surface()
        })
        .border_1()
        .border_color(if is_current {
            theme::accent_border()
        } else {
            theme::border_subtle()
        })
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(theme::surface_hover())
                .border_color(theme::border())
        })
        .on_click(
            cx.listener(move |this, _, window, cx| this.on_track_clicked(track_id, window, cx)),
        )
        .child(artwork_wrap)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w(px(0.0))
                .px(px(6.0))
                .pt_3()
                .pb_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .text_color(if is_current {
                            theme::accent_light()
                        } else {
                            theme::text_primary()
                        })
                        .child(track.title.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .truncate()
                        .child(track.artist.clone()),
                ),
        )
        .into_any_element()
}
