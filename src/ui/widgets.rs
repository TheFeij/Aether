use gpui::{AnyElement, Div, FontWeight, SharedString, Stateful, Styled, div, prelude::*, px};

use super::theme;

/// Compact accent button used for primary actions such as Open Songs Folder / Play All.
pub fn primary_button(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .px_4()
        .py_2()
        .rounded_lg()
        .bg(theme::accent())
        .text_color(theme::background())
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(theme::accent_light()))
        .child(label.into())
}

/// Secondary surface button used for actions such as Shuffle and Open Songs Folder.
pub fn secondary_button(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .px_4()
        .py_2()
        .rounded_lg()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border())
        .text_color(theme::text_primary())
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_hover()))
        .child(label.into())
}

/// Small round icon control for the persistent player bar.
pub fn icon_button(
    id: &'static str,
    glyph: &'static str,
    active: bool,
    size: f32,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(if active {
            theme::accent_soft()
        } else {
            gpui::transparent_black().into()
        })
        .text_color(if active {
            theme::accent()
        } else {
            theme::text_secondary()
        })
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_hover()))
        .child(glyph)
}

/// Circular play/pause control in the player bar.
pub fn play_pause_button(playing: bool) -> Stateful<Div> {
    let icon: AnyElement = if playing {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .w(px(4.0))
                    .h(px(14.0))
                    .rounded_sm()
                    .bg(theme::background()),
            )
            .child(
                div()
                    .w(px(4.0))
                    .h(px(14.0))
                    .rounded_sm()
                    .bg(theme::background()),
            )
            .into_any_element()
    } else {
        div()
            .ml(px(2.0))
            .text_color(theme::background())
            .text_base()
            .font_weight(FontWeight::BOLD)
            .child("▶")
            .into_any_element()
    };
    div()
        .id("player-play-pause")
        .flex()
        .items_center()
        .justify_center()
        .size(px(42.0))
        .rounded_full()
        .bg(theme::accent())
        .cursor_pointer()
        .shadow_md()
        .hover(|style| style.bg(theme::accent_light()))
        .child(icon)
}

/// A small pill used for format hints and folder badges.
pub fn hint_pill(label: impl Into<SharedString>) -> Div {
    div()
        .px(px(10.0))
        .py(px(4.0))
        .rounded_full()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_subtle())
        .text_color(theme::text_muted())
        .text_size(px(11.0))
        .child(label.into())
}
