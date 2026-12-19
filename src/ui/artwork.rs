use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, Image, ImageFormat, ObjectFit, StyledImage, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};

use super::theme;
use crate::model::{Artwork, TrackId};

/// Restrained deterministic palette pairs for generated fallback artwork.
const PALETTES: &[(u32, u32)] = &[
    (0x0f766e, 0x134e4a),
    (0x1d4ed8, 0x1e1b4b),
    (0x7c3aed, 0x312e81),
    (0xb45309, 0x451a03),
    (0xbe123c, 0x4c0519),
    (0x0e7490, 0x083344),
    (0x4d7c0f, 0x1a2e05),
    (0x475569, 0x1e293b),
];

fn palette_for(seed: u64) -> (gpui::Rgba, gpui::Rgba) {
    let index = (seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize % PALETTES.len();
    let (from, to) = PALETTES.get(index).copied().unwrap_or(PALETTES[0]);
    (gpui::rgb(from), gpui::rgb(to))
}

fn generated_artwork(seed: u64, size: gpui::Pixels) -> AnyElement {
    let (from, to) = palette_for(seed);
    let glyph_size = (size.as_f32() * 0.30).clamp(16.0, 34.0);
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(size)
        .rounded_xl()
        .overflow_hidden()
        .bg(linear_gradient(
            135.0,
            linear_color_stop(from, 0.0),
            linear_color_stop(to, 1.0),
        ))
        .text_color(gpui::rgba(0xffffffb8))
        .text_size(px(glyph_size))
        .font_weight(FontWeight::SEMIBOLD)
        .child("♪")
        .into_any_element()
}

fn gpui_format_from_mime(mime_type: Option<&str>) -> Option<ImageFormat> {
    let mime_type = mime_type?.trim();
    if mime_type.is_empty() {
        return None;
    }
    ImageFormat::from_mime_type(mime_type)
}

fn gpui_format_from_bytes(data: &[u8]) -> Option<ImageFormat> {
    let format = image::guess_format(data).ok()?;
    match format {
        image::ImageFormat::Png => Some(ImageFormat::Png),
        image::ImageFormat::Jpeg => Some(ImageFormat::Jpeg),
        image::ImageFormat::WebP => Some(ImageFormat::Webp),
        image::ImageFormat::Gif => Some(ImageFormat::Gif),
        image::ImageFormat::Bmp => Some(ImageFormat::Bmp),
        image::ImageFormat::Tiff => Some(ImageFormat::Tiff),
        image::ImageFormat::Ico => Some(ImageFormat::Ico),
        image::ImageFormat::Pnm => Some(ImageFormat::Pnm),
        _ => None,
    }
}

/// Renders a track's artwork using the shared artwork precedence:
/// embedded image, folder cover path, or deterministic generated gradient.
/// Embedded image wrappers are cached per track id so image bytes are not cloned on every frame.
pub fn artwork_element(
    artwork: Option<&Artwork>,
    cache_key: TrackId,
    cache: &RefCell<HashMap<TrackId, Arc<Image>>>,
    size: gpui::Pixels,
) -> AnyElement {
    let fallback_seed = cache_key.as_u64();
    let container = div()
        .relative()
        .size(size)
        .rounded_xl()
        .overflow_hidden()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_subtle());

    match artwork {
        Some(Artwork::Embedded { data, mime_type }) => {
            let format = gpui_format_from_mime(mime_type.as_deref())
                .or_else(|| gpui_format_from_bytes(data));
            let Some(format) = format else {
                return container
                    .child(generated_artwork(fallback_seed, size))
                    .into_any_element();
            };
            let image = {
                let mut cache = cache.borrow_mut();
                match cache.get(&cache_key) {
                    Some(image) => Arc::clone(image),
                    None => {
                        let image = Arc::new(Image::from_bytes(format, data.to_vec()));
                        cache.insert(cache_key, Arc::clone(&image));
                        image
                    }
                }
            };
            container
                .child(
                    img(image)
                        .size(size)
                        .rounded_xl()
                        .object_fit(ObjectFit::Cover)
                        .with_fallback(move || generated_artwork(fallback_seed, size)),
                )
                .into_any_element()
        }
        Some(Artwork::Folder { path }) => {
            let image_path: Arc<std::path::Path> = Arc::from(PathBuf::from(path));
            container
                .child(
                    img(image_path)
                        .size(size)
                        .rounded_xl()
                        .object_fit(ObjectFit::Cover)
                        .with_fallback(move || generated_artwork(fallback_seed, size)),
                )
                .into_any_element()
        }
        Some(Artwork::Generated { seed }) => container
            .child(generated_artwork(*seed, size))
            .into_any_element(),
        None => container
            .child(generated_artwork(fallback_seed, size))
            .into_any_element(),
    }
}

/// Empty placeholder artwork for the player bar when no track is selected.
pub fn placeholder_artwork(size: gpui::Pixels) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(size)
        .rounded_xl()
        .bg(linear_gradient(
            135.0,
            linear_color_stop(theme::surface_hover(), 0.0),
            linear_color_stop(theme::surface(), 1.0),
        ))
        .border_1()
        .border_color(theme::border_subtle())
        .text_color(theme::text_muted())
        .text_size(px((size.as_f32() * 0.34).clamp(14.0, 28.0)))
        .child("♪")
        .into_any_element()
}

/// Small progress bar width helper shared by the slider fill.
pub fn fraction_width(fraction: f32) -> gpui::DefiniteLength {
    relative(fraction.clamp(0.0, 1.0))
}
