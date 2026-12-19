use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};

use super::{theme, widgets};
use crate::app::AetherApp;

pub fn render_header(
    app: &AetherApp,
    viewport_width: f32,
    cx: &mut Context<AetherApp>,
) -> AnyElement {
    let compact = viewport_width < 780.0;
    let brand = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(36.0))
                .rounded_lg()
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(theme::accent_light(), 0.0),
                    linear_color_stop(theme::accent_cyan(), 1.0),
                ))
                .text_color(theme::background())
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .shadow_md()
                .child("♪"),
        )
        .when(!compact, |element| {
            element.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child("Aether"),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::accent())
                            .child("LOCAL STUDIO"),
                    ),
            )
        });

    let query_empty = app.search_query.is_empty();
    let mut input_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .when(!query_empty, |element| {
            element.child(
                div()
                    .text_sm()
                    .text_color(theme::text_primary())
                    .whitespace_nowrap()
                    .child(app.search_query.clone()),
            )
        })
        .when(app.search_focused, |element| {
            element.child(
                div()
                    .w(px(1.5))
                    .h(px(16.0))
                    .bg(theme::accent())
                    .flex_shrink_0(),
            )
        })
        .when(query_empty, |element| {
            element.child(
                div()
                    .text_sm()
                    .text_color(theme::text_muted())
                    .truncate()
                    .child("Search title, artist, album, or folder..."),
            )
        });

    if !query_empty {
        input_row = input_row.child(
            div()
                .id("search-clear")
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded_full()
                .text_color(theme::text_secondary())
                .text_sm()
                .cursor_pointer()
                .hover(|style| style.bg(theme::surface_hover()))
                .child("x")
                .on_click(cx.listener(|this, _, window, cx| this.clear_search(window, cx))),
        );
    }

    let search_field = div()
        .id("search-field")
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .max_w(px(470.0))
        .h(px(40.0))
        .px_3()
        .rounded_lg()
        .bg(theme::surface())
        .border_1()
        .border_color(if app.search_focused {
            theme::accent_border()
        } else {
            theme::border()
        })
        .cursor_text()
        .hover(|style| style.border_color(theme::border()))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _: &MouseDownEvent, window, cx| this.focus_search(window, cx)),
        )
        .child(
            div()
                .text_color(if app.search_focused {
                    theme::accent()
                } else {
                    theme::text_muted()
                })
                .text_sm()
                .flex_shrink_0()
                .child("⌕"),
        )
        .child(input_row);

    let search_wrapper = div()
        .flex_1()
        .min_w(px(100.0))
        .flex()
        .flex_row()
        .justify_center()
        .px_2()
        .child(search_field);

    let picker_label = if app.picker_open {
        "Choosing folder..."
    } else {
        "Open Songs Folder"
    };
    let folder_button = widgets::primary_button("open-folder", picker_label)
        .flex_shrink_0()
        .opacity(if app.picker_open { 0.65 } else { 1.0 })
        .on_click(cx.listener(|this, _, window, cx| this.open_folder_picker(window, cx)));

    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .w_full()
        .h(px(68.0))
        .flex_shrink_0()
        .px_6()
        .bg(theme::background())
        .border_b_1()
        .border_color(theme::border_subtle())
        .child(brand)
        .child(search_wrapper)
        .child(folder_button)
        .into_any_element()
}
