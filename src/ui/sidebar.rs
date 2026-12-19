use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};

use super::theme;
use crate::app::AetherApp;
use crate::model::ALL_SONGS_ID;

pub fn sidebar_width(viewport_width: f32) -> f32 {
    if viewport_width < 860.0 {
        184.0
    } else if viewport_width < 1080.0 {
        216.0
    } else {
        248.0
    }
}

pub fn render_sidebar(app: &AetherApp, width: f32, cx: &mut Context<AetherApp>) -> AnyElement {
    let header = div()
        .flex()
        .flex_col()
        .gap_2()
        .px_4()
        .py_4()
        .border_b_1()
        .border_color(theme::border_subtle())
        .child(
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_secondary())
                .child("DIRECTORY PLAYLISTS"),
        )
        .child(
            div()
                .self_start()
                .max_w_full()
                .px_2()
                .py(px(3.0))
                .rounded_md()
                .bg(theme::surface_hover())
                .border_1()
                .border_color(theme::border_subtle())
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_secondary())
                .truncate()
                .child(app.folder_display_name()),
        );

    let mut nav = div()
        .id("sidebar-nav")
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .p_3();

    if app.library.playlists().is_empty() {
        let hint = if app.scanning {
            "Scanning folder for tracks..."
        } else {
            "Choose a folder to generate playlists from its subdirectories."
        };
        nav = nav.child(
            div()
                .px_3()
                .py_6()
                .text_center()
                .text_size(px(11.0))
                .text_color(theme::text_muted())
                .child(hint),
        );
    } else {
        for playlist in app.library.playlists() {
            let is_selected = playlist.id == app.selected_playlist;
            let playlist_id = playlist.id;
            let is_all_songs = playlist.id == ALL_SONGS_ID;
            let name = playlist.name.clone();
            let count = playlist.len();

            nav = nav.child(
                div()
                    .id(("sidebar-playlist", playlist.id.as_u64()))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(if is_selected {
                        theme::accent_border()
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .bg(if is_selected {
                        theme::accent_soft()
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .cursor_pointer()
                    .hover(move |style| {
                        style.bg(if is_selected {
                            theme::accent_soft_strong()
                        } else {
                            theme::surface_hover()
                        })
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_playlist(playlist_id, window, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .min_w(px(0.0))
                            .flex_1()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.0))
                                    .text_color(if is_selected {
                                        theme::accent()
                                    } else {
                                        theme::text_muted()
                                    })
                                    .child(if is_all_songs { "♫" } else { "▸" }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_sm()
                                    .font_weight(if is_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if is_selected {
                                        theme::accent_light()
                                    } else {
                                        theme::text_secondary()
                                    })
                                    .child(name),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py(px(1.0))
                            .rounded_full()
                            .bg(if is_selected {
                                theme::accent_soft_strong()
                            } else {
                                theme::surface_hover()
                            })
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_selected {
                                theme::accent_light()
                            } else {
                                theme::text_secondary()
                            })
                            .child(count.to_string()),
                    ),
            );
        }
    }

    let stat_row = |label: &'static str, value: String| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .text_size(px(11.0))
            .child(div().text_color(theme::text_muted()).child(label))
            .child(
                div()
                    .text_color(theme::text_secondary())
                    .font_weight(FontWeight::MEDIUM)
                    .child(value),
            )
    };

    let footer = div()
        .flex()
        .flex_col()
        .gap_1()
        .px_4()
        .py_3()
        .border_t_1()
        .border_color(theme::border_subtle())
        .child(stat_row(
            "Total Tracks",
            app.library.total_track_count().to_string(),
        ))
        .child(stat_row("Playlists", app.playlist_count().to_string()));

    div()
        .flex()
        .flex_col()
        .w(px(width))
        .h_full()
        .flex_shrink_0()
        .bg(theme::surface())
        .border_r_1()
        .border_color(theme::border_subtle())
        .child(header)
        .child(nav)
        .child(footer)
        .into_any_element()
}
