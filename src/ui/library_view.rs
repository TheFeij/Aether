use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, relative};

use super::{theme, track_card, widgets};
use crate::app::AetherApp;
use crate::model::ALL_SONGS_ID;

fn track_count_label(count: usize) -> String {
    if count == 1 {
        "1 track".to_string()
    } else {
        format!("{count} tracks")
    }
}

pub fn render_main_content(
    app: &AetherApp,
    viewport_width: f32,
    sidebar_width: f32,
    cx: &mut Context<AetherApp>,
) -> AnyElement {
    let main = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .bg(theme::background());

    if app.root_path.is_none() {
        return main.child(render_welcome(cx)).into_any_element();
    }

    if app.scanning && app.library.total_track_count() == 0 {
        return main.child(render_scanning(app)).into_any_element();
    }

    if app.library.total_track_count() == 0 {
        return main.child(render_empty_library(app, cx)).into_any_element();
    }

    render_loaded_library(app, viewport_width, sidebar_width, cx, main)
}

fn render_welcome(cx: &mut Context<AetherApp>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .w_full()
        .px_6()
        .py_8()
        .text_center()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(84.0))
                .rounded_2xl()
                .bg(theme::surface())
                .border_1()
                .border_color(theme::border())
                .shadow_lg()
                .text_color(theme::accent_light())
                .text_size(px(38.0))
                .child("♪"),
        )
        .child(
            div()
                .mt_6()
                .text_size(px(30.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text_primary())
                .child("Your Local Music, Organized"),
        )
        .child(
            div()
                .mt_3()
                .max_w(px(540.0))
                .text_base()
                .text_color(theme::text_secondary())
                .line_height(px(24.0))
                .child(
                    "Choose a music folder to scan your local collection. Every subfolder with audio becomes a playlist automatically, and metadata, artwork and folder covers are read locally.",
                ),
        )
        .child(
            widgets::primary_button("welcome-open-folder", "Open Songs Folder")
                .mt_7()
                .px_6()
                .py_3()
                .text_base()
                .on_click(cx.listener(|this, _, window, cx| this.open_folder_picker(window, cx))),
        )
        .child(
            div()
                .mt_7()
                .text_size(px(11.0))
                .text_color(theme::text_muted())
                .child("Supports MP3, FLAC, WAV, OGG, M4A and AAC - fully offline and private."),
        )
        .into_any_element()
}

fn render_scanning(app: &AetherApp) -> AnyElement {
    let root_name = app.folder_display_name();
    let (processed, total) = app.scan_progress;
    let progress_text = if total > 0 {
        format!("{processed} / {total} tracks processed")
    } else {
        "Looking for supported audio files...".to_string()
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .w_full()
        .px_6()
        .text_center()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(58.0))
                .rounded_full()
                .bg(theme::accent_soft())
                .border_1()
                .border_color(theme::accent_border())
                .text_color(theme::accent_light())
                .text_xl()
                .child("♪"),
        )
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("Scanning \"{root_name}\"...")),
        )
        .child(
            div()
                .max_w(px(480.0))
                .text_sm()
                .text_color(theme::text_secondary())
                .child("Building directory playlists and reading metadata in the background."),
        )
        .child(
            div()
                .mt_2()
                .text_xs()
                .text_color(theme::text_muted())
                .child(progress_text),
        )
        .into_any_element()
}

fn render_empty_library(app: &AetherApp, cx: &mut Context<AetherApp>) -> AnyElement {
    let is_error = app.load_error.is_some();
    let title = if is_error {
        "Could not load this folder"
    } else {
        "No supported audio files found"
    };
    let message = match &app.load_error {
        Some(error) => error.clone(),
        None => "This folder does not contain any MP3, FLAC, WAV, OGG, M4A, or AAC files. Choose another folder to continue.".to_string(),
    };
    let tile_color = if is_error {
        theme::error()
    } else {
        theme::accent_light()
    };
    let tile_border = if is_error {
        theme::error_border()
    } else {
        theme::border()
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .w_full()
        .px_6()
        .text_center()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(72.0))
                .rounded_2xl()
                .bg(theme::surface())
                .border_1()
                .border_color(tile_border)
                .text_color(tile_color)
                .text_size(px(28.0))
                .child(if is_error { "!" } else { "♪" }),
        )
        .child(
            div()
                .mt_5()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .mt_2()
                .max_w(px(500.0))
                .text_sm()
                .text_color(theme::text_secondary())
                .line_height(px(22.0))
                .child(message),
        )
        .child(
            widgets::primary_button("empty-open-folder", "Open Songs Folder")
                .mt_5()
                .on_click(cx.listener(|this, _, window, cx| this.open_folder_picker(window, cx))),
        )
        .into_any_element()
}

fn render_loaded_library(
    app: &AetherApp,
    viewport_width: f32,
    sidebar_width: f32,
    cx: &mut Context<AetherApp>,
    main: gpui::Div,
) -> AnyElement {
    let playlist_name = app.selected_playlist_name();
    let visible_tracks = app.visible_tracks();
    let visible_count = visible_tracks.len();
    let selected_total = app
        .library
        .playlist(app.selected_playlist)
        .map(|playlist| playlist.len())
        .unwrap_or(0);
    let query_active = !app.search_query.trim().is_empty();
    let count_text = if query_active {
        format!("{visible_count} of {}", track_count_label(selected_total))
    } else {
        track_count_label(visible_count)
    };
    let no_results = visible_count == 0;

    let titlebar = div()
        .flex()
        .flex_row()
        .items_end()
        .justify_between()
        .gap_4()
        .flex_shrink_0()
        .px_6()
        .pt_6()
        .pb_4()
        .border_b_1()
        .border_color(theme::border_subtle())
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w(px(0.0))
                .flex_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::accent())
                        .child("PLAYLIST")
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(theme::text_muted())
                                .child("•"),
                        )
                        .child(count_text),
                )
                .child(
                    div()
                        .text_size(px(28.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .truncate()
                        .child(playlist_name.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .child(
                    widgets::primary_button("play-all", "▶  Play All")
                        .opacity(if no_results { 0.45 } else { 1.0 })
                        .on_click(cx.listener(|this, _, window, cx| this.play_all(window, cx))),
                )
                .child(
                    widgets::secondary_button("shuffle-play", "⇄  Shuffle")
                        .opacity(if no_results { 0.45 } else { 1.0 })
                        .on_click(cx.listener(|this, _, window, cx| this.shuffle_play(window, cx))),
                ),
        );

    let mut scroll = div()
        .id("library-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px_6()
        .py_5()
        .gap_4();

    if app.scanning && app.library.total_track_count() > 0 {
        let (processed, total) = app.scan_progress;
        let fraction = if total > 0 {
            (processed as f32 / total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        scroll = scroll.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_4()
                .py_3()
                .rounded_xl()
                .bg(theme::surface())
                .border_1()
                .border_color(theme::border_subtle())
                .child(
                    div()
                        .text_sm()
                        .text_color(theme::text_secondary())
                        .child("Reading tags and artwork..."),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(5.0))
                        .rounded_full()
                        .bg(theme::slider_track())
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded_full()
                                .bg(theme::accent()),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::accent_light())
                        .child(format!("{processed}/{total}")),
                ),
        );
    }

    if no_results {
        if query_active {
            let query = app.search_query.trim().to_string();
            scroll = scroll.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .py(px(72.0))
                    .gap_3()
                    .text_center()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No tracks match your search"),
                    )
                    .child(
                        div()
                            .max_w(px(460.0))
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child(format!("No results for \"{query}\" in {playlist_name}.")),
                    )
                    .child(
                        widgets::secondary_button("clear-search-results", "Clear Search").on_click(
                            cx.listener(|this, _, window, cx| {
                                this.clear_search(window, cx);
                            }),
                        ),
                    ),
            );
        } else {
            scroll = scroll.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .py(px(72.0))
                    .gap_2()
                    .text_center()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No playable tracks"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child("This playlist has no tracks to display."),
                    ),
            );
        }
    } else {
        let main_inner = (viewport_width - sidebar_width - 48.0).max(200.0);
        let gap = 16.0_f32;
        let min_card = 174.0_f32;
        let columns = (((main_inner + gap) / (min_card + gap)).floor() as usize).clamp(1, 6);
        let card_width =
            ((main_inner - gap * columns.saturating_sub(1) as f32) / columns as f32).max(130.0);
        let artwork_size = px((card_width - 16.0).max(96.0));
        let show_folder_badge = app.selected_playlist == ALL_SONGS_ID;

        let cards = visible_tracks.into_iter().map(|track| {
            track_card::render_track_card(app, track, artwork_size, show_folder_badge, cx)
        });

        scroll = scroll.child(
            div()
                .id("track-grid")
                .grid()
                .grid_cols(columns as u16)
                .gap_4()
                .w_full()
                .children(cards),
        );
    }

    main.child(titlebar).child(scroll).into_any_element()
}
