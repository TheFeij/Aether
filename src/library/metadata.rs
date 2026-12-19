use std::fmt;
use std::path::Path;
use std::time::Duration;

use crate::model::Artwork;

pub const UNKNOWN_ARTIST: &str = "Unknown Artist";
pub const UNKNOWN_TITLE: &str = "Unknown Title";

#[derive(Debug)]
pub struct MetadataError(String);

impl fmt::Display for MetadataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for MetadataError {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractedMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<Duration>,
    pub embedded_artwork: Option<Artwork>,
}

/// Final metadata values written into a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
    pub artwork: Option<Artwork>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilenameFallback {
    pub title: String,
    pub artist: String,
}

fn non_empty(value: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Extracts embedded metadata and artwork. Errors are reported to the caller so
/// scanning can keep the filename fallback instead of failing the whole scan.
pub fn read_metadata(path: &Path) -> Result<ExtractedMetadata, MetadataError> {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::Accessor;

    let tagged = lofty::read_from_path(path).map_err(|error| MetadataError(error.to_string()))?;

    let duration = tagged.properties().duration();
    let duration = (!duration.is_zero()).then_some(duration);

    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let Some(tag) = tag else {
        return Ok(ExtractedMetadata {
            duration,
            ..Default::default()
        });
    };

    let embedded_artwork = tag
        .pictures()
        .iter()
        .find(|picture| !picture.data().is_empty())
        .map(|picture| {
            let mime_type = picture.mime_type().map(|mime| mime.to_string());
            Artwork::embedded(picture.data().to_vec(), mime_type)
        });

    Ok(ExtractedMetadata {
        title: non_empty(tag.title()),
        artist: non_empty(tag.artist()),
        album: non_empty(tag.album()),
        duration,
        embedded_artwork,
    })
}

/// Parses title/artist from a filename according to the project fallback rules.
pub fn parse_filename_fallback(path: &Path) -> FilenameFallback {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_string())
        .unwrap_or_default();
    let without_track_number = strip_leading_track_number(&stem);
    let trimmed = without_track_number.trim();

    if let Some((artist, title)) = trimmed.split_once('-') {
        let artist = artist.trim();
        let title = title.trim();
        if !artist.is_empty() && !title.is_empty() {
            return FilenameFallback {
                title: title.to_string(),
                artist: artist.to_string(),
            };
        }
    }

    let title = if trimmed.is_empty() {
        UNKNOWN_TITLE.to_string()
    } else {
        trimmed.to_string()
    };
    FilenameFallback {
        title,
        artist: UNKNOWN_ARTIST.to_string(),
    }
}

fn strip_leading_track_number(stem: &str) -> &str {
    let digits = stem
        .bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if digits == 0 {
        return stem;
    }
    let rest = stem[digits..].trim_start();
    if let Some(rest) = rest.strip_prefix('-').or_else(|| rest.strip_prefix('.')) {
        rest.trim_start_matches([' ', '-', '.']).trim()
    } else {
        stem
    }
}

/// Applies metadata priority rules: embedded non-empty tags first, then filename
/// fallback for title/artist and the playlist/folder name for album.
pub fn resolve_metadata(
    extracted: Option<&ExtractedMetadata>,
    path: &Path,
    playlist_name: &str,
    folder_cover: Option<&Path>,
    artwork_seed: u64,
) -> ResolvedMetadata {
    let fallback = parse_filename_fallback(path);
    let title = extracted
        .and_then(|metadata| metadata.title.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback.title);
    let artist = extracted
        .and_then(|metadata| metadata.artist.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback.artist);
    let album = extracted
        .and_then(|metadata| metadata.album.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| playlist_name.to_string());
    let duration = extracted.and_then(|metadata| metadata.duration);
    let resolved_artwork = resolve_artwork(
        extracted.and_then(|metadata| metadata.embedded_artwork.as_ref()),
        folder_cover,
        artwork_seed,
    );

    ResolvedMetadata {
        title,
        artist,
        album,
        duration,
        artwork: resolved_artwork,
    }
}

/// Artwork precedence: embedded, then folder cover, then deterministic generated art.
pub fn resolve_artwork(
    embedded: Option<&Artwork>,
    folder_cover: Option<&Path>,
    artwork_seed: u64,
) -> Option<Artwork> {
    if let Some(embedded) = embedded {
        return Some(embedded.clone());
    }
    if let Some(cover) = folder_cover {
        return Some(Artwork::folder(cover));
    }
    Some(Artwork::generated(artwork_seed))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{
        ExtractedMetadata, UNKNOWN_ARTIST, parse_filename_fallback, resolve_artwork,
        resolve_metadata,
    };
    use crate::model::Artwork;

    #[test]
    fn filename_fallback_parses_track_numbers_and_artist_title() {
        let cases = [
            ("01 - Artist - Song.mp3", "Song", "Artist"),
            ("02.Artist - Song.flac", "Song", "Artist"),
            ("03 - Just A Title.wav", "Just A Title", UNKNOWN_ARTIST),
            ("04. Plain Title.ogg", "Plain Title", UNKNOWN_ARTIST),
            ("Artist - Title (Live).m4a", "Title (Live)", "Artist"),
        ];
        for (filename, expected_title, expected_artist) in cases {
            let fallback = parse_filename_fallback(Path::new(filename));
            assert_eq!(fallback.title, expected_title, "title for {filename}");
            assert_eq!(fallback.artist, expected_artist, "artist for {filename}");
        }
    }

    #[test]
    fn filename_without_hyphen_uses_unknown_artist() {
        let fallback = parse_filename_fallback(Path::new("/music/Ambient/07. Morning Dew.flac"));
        assert_eq!(fallback.title, "Morning Dew");
        assert_eq!(fallback.artist, UNKNOWN_ARTIST);
    }

    #[test]
    fn metadata_falls_back_when_tags_missing_or_empty() {
        let path = Path::new("/music/01 - Fallback Artist - Fallback Title.mp3");
        let extracted = ExtractedMetadata {
            title: Some("  ".into()),
            artist: None,
            album: Some(String::new()),
            duration: Some(Duration::from_secs(120)),
            embedded_artwork: None,
        };
        let resolved = resolve_metadata(Some(&extracted), path, "Jazz / album-a", None, 42);
        assert_eq!(resolved.title, "Fallback Title");
        assert_eq!(resolved.artist, "Fallback Artist");
        assert_eq!(resolved.album, "Jazz / album-a");
        assert_eq!(resolved.duration, Some(Duration::from_secs(120)));
        assert_eq!(resolved.artwork, Some(Artwork::generated(42)));
    }

    #[test]
    fn embedded_metadata_overrides_fallback() {
        let extracted = ExtractedMetadata {
            title: Some("Tagged Title".into()),
            artist: Some("Tagged Artist".into()),
            album: Some("Tagged Album".into()),
            duration: Some(Duration::from_secs(90)),
            embedded_artwork: Some(Artwork::embedded(vec![1, 2, 3], Some("image/png".into()))),
        };
        let resolved = resolve_metadata(
            Some(&extracted),
            Path::new("/music/01 - Wrong - Wrong.mp3"),
            "Folder",
            Some(Path::new("/music/cover.jpg")),
            7,
        );
        assert_eq!(resolved.title, "Tagged Title");
        assert_eq!(resolved.artist, "Tagged Artist");
        assert_eq!(resolved.album, "Tagged Album");
        assert_eq!(
            resolved.artwork,
            Some(Artwork::embedded(vec![1, 2, 3], Some("image/png".into())))
        );
    }

    #[test]
    fn artwork_precedence_embedded_then_folder_then_generated() {
        let embedded = Artwork::embedded(vec![9, 9], Some("image/jpeg".into()));
        let folder = PathBuf::from("/music/cover.png");

        assert_eq!(
            resolve_artwork(Some(&embedded), Some(&folder), 5),
            Some(embedded.clone())
        );
        assert_eq!(
            resolve_artwork(None, Some(&folder), 5),
            Some(Artwork::folder(folder))
        );
        assert_eq!(resolve_artwork(None, None, 5), Some(Artwork::generated(5)));
    }

    #[test]
    fn generated_artwork_seed_is_deterministic() {
        assert_eq!(Artwork::generated(123), Artwork::generated(123));
        assert_ne!(Artwork::generated(123), Artwork::generated(124));
    }
}
