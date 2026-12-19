use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Recognized folder cover names in priority order. Matching is case-insensitive.
pub const COVER_FILENAMES: &[&str] = &[
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "cover.webp",
    "folder.jpg",
    "folder.jpeg",
    "folder.png",
    "album.jpg",
    "album.png",
];

/// Returns the priority index of a recognized folder cover filename.
/// Lower values are preferred when a directory contains multiple covers.
pub fn cover_priority(filename: &OsStr) -> Option<usize> {
    let name = filename.to_str()?;
    COVER_FILENAMES
        .iter()
        .position(|candidate| name.eq_ignore_ascii_case(candidate))
}

/// Picks the highest-priority cover from `(priority, path)` candidates,
/// breaking ties by path ordering for determinism.
pub fn pick_cover(candidates: impl IntoIterator<Item = (usize, PathBuf)>) -> Option<PathBuf> {
    candidates
        .into_iter()
        .min_by(|(left_priority, left_path), (right_priority, right_path)| {
            left_priority
                .cmp(right_priority)
                .then_with(|| left_path.cmp(right_path))
        })
        .map(|(_, path)| path)
}

/// Finds a folder cover image directly inside `dir`. Parent folders are not searched.
pub fn find_folder_cover(dir: &Path) -> Option<PathBuf> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::debug!(path = %dir.display(), %error, "could not read directory for folder cover");
            return None;
        }
    };

    let mut candidates = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                tracing::debug!(path = %dir.display(), %error, "could not read directory entry for folder cover");
                continue;
            }
        };
        let path = entry.path();
        if let Some(priority) = cover_priority(entry.file_name().as_os_str()) {
            candidates.push((priority, path));
        }
    }
    pick_cover(candidates)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::{COVER_FILENAMES, cover_priority, find_folder_cover, pick_cover};

    #[test]
    fn cover_names_match_case_insensitively() {
        assert_eq!(cover_priority("cover.jpg".as_ref()), Some(0));
        assert_eq!(cover_priority("COVER.WEBP".as_ref()), Some(3));
        assert_eq!(cover_priority("Album.PNG".as_ref()), Some(8));
        assert_eq!(cover_priority("cover.gif".as_ref()), None);
        assert_eq!(COVER_FILENAMES.len(), 9);
    }

    #[test]
    fn cover_priority_precedes_alphabetical_order() {
        let picked = pick_cover([
            (4, PathBuf::from("/m/album.png")),
            (0, PathBuf::from("/m/z-cover.jpg")),
            (2, PathBuf::from("/m/cover.png")),
        ]);
        assert_eq!(picked, Some(PathBuf::from("/m/z-cover.jpg")));
    }

    #[test]
    fn finds_case_insensitive_cover_in_exact_directory_only() {
        let root = std::env::temp_dir().join(format!("aether-cover-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let nested = root.join("nested");
        fs::create_dir_all(&nested).expect("create temp dirs");
        fs::write(root.join("Cover.JPG"), b"cover").expect("write cover");

        assert_eq!(find_folder_cover(&root), Some(root.join("Cover.JPG")));
        assert_eq!(find_folder_cover(&nested), None);

        let _ = fs::remove_dir_all(&root);
    }
}
