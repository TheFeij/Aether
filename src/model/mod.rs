pub mod library;
pub mod playlist;
pub mod track;

pub use library::Library;
pub use playlist::{ALL_SONGS_ID, Playlist, PlaylistId, UNCATEGORIZED_ID};
pub use track::{Artwork, Track, TrackId};

/// Deterministic FNV-1a 64-bit hash used for stable identifiers.
pub fn stable_hash(parts: &[&[u8]]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    for part in parts {
        for byte in *part {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(PRIME);
        }
        // Separator so `["ab", "c"]` and `["a", "bc"]` differ.
        hash ^= 0xff;
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::stable_hash;

    #[test]
    fn stable_hash_is_deterministic_and_part_sensitive() {
        assert_eq!(stable_hash(&[b"a/b"]), stable_hash(&[b"a/b"]));
        assert_ne!(stable_hash(&[b"ab", b"c"]), stable_hash(&[b"a", b"bc"]));
    }
}
