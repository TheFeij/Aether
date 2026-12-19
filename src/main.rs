#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use aether::app::AetherApp;

fn load_icon() -> Option<Arc<image::RgbaImage>> {
    image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()
        .map(|icon| Arc::new(icon.to_rgba8()))
}

fn main() {
    let _ = tracing_subscriber::fmt::try_init();

    gpui_platform::application().run(|cx: &mut App| {
        cx.activate(true);
        cx.set_app_identity("io.github.aether", "Aether");
        let bounds = Bounds::centered(None, size(px(1220.0), px(800.0)), cx);
        let icon = load_icon();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Aether - Local Studio".into()),
                    ..Default::default()
                }),
                app_id: Some("aether".to_string()),
                icon,
                ..Default::default()
            },
            |window, cx| cx.new(|cx| AetherApp::new(window, cx)),
        )
        .detach_and_log_err(cx);
    });
}
