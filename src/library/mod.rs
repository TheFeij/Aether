pub mod artwork;
pub mod metadata;
pub mod scanner;

pub use metadata::{ExtractedMetadata, ResolvedMetadata, parse_filename_fallback, read_metadata};
pub use scanner::{
    ScanError, ScanEvent, ScanHandle, is_supported_audio_path, scan_library, spawn_scan,
};
