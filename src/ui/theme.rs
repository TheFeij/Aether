use gpui::{Rgba, rgb};

pub const FONT_FAMILY: &str = "Inter";

pub fn background() -> Rgba {
    rgb(0x0f1115)
}

pub fn surface() -> Rgba {
    rgb(0x181b22)
}

pub fn surface_hover() -> Rgba {
    rgb(0x222630)
}

pub fn surface_elevated() -> Rgba {
    rgb(0x1c2029)
}

pub fn player_surface() -> Rgba {
    gpui::rgba(0x181b22f2)
}

pub fn border() -> Rgba {
    rgb(0x2a2f3c)
}

pub fn border_subtle() -> Rgba {
    rgb(0x232834)
}

pub fn text_primary() -> Rgba {
    rgb(0xf1f5f9)
}

pub fn text_secondary() -> Rgba {
    rgb(0x94a3b8)
}

pub fn text_muted() -> Rgba {
    rgb(0x64748b)
}

pub fn accent() -> Rgba {
    rgb(0x10b981)
}

pub fn accent_light() -> Rgba {
    rgb(0x34d399)
}

pub fn accent_cyan() -> Rgba {
    rgb(0x22d3ee)
}

pub fn accent_soft() -> Rgba {
    rgb(0x10b981).alpha(0.14)
}

pub fn accent_soft_strong() -> Rgba {
    rgb(0x10b981).alpha(0.22)
}

pub fn accent_border() -> Rgba {
    rgb(0x10b981).alpha(0.55)
}

pub fn error() -> Rgba {
    rgb(0xf87171)
}

pub fn error_soft() -> Rgba {
    rgb(0xf87171).alpha(0.13)
}

pub fn error_border() -> Rgba {
    rgb(0xf87171).alpha(0.45)
}

pub fn slider_track() -> Rgba {
    rgb(0x2a2f3c)
}

pub fn overlay() -> Rgba {
    gpui::rgba(0x0f1115cc)
}
