use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use super::artwork::cover_priority;
use super::metadata::{
    MetadataError, ResolvedMetadata, parse_filename_fallback, read_metadata, resolve_metadata,
};
use crate::model::{ALL_SONGS_ID, Artwork, Library, Playlist, PlaylistId, Track, TrackId};

pub const SUPPORTED_AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "aac"];
pub const ROOT_UNCATEGORIZED_NAME: &str = "Root / Uncategorized";

#[derive(Debug)]
pub struct ScanError(String);

impl fmt::Display for ScanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ScanError {}

/// Checks whether an extension is one of the supported audio extensions.
/// `.webm` is intentionally not supported by the verified decoder stack.
pub fn is_supported_extension(extension: &OsStr) -> bool {
    let Some(extension) = extension.to_str() else {
        return false;
    };
    SUPPORTED_AUDIO_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
}

pub fn is_supported_audio_path(path: &Path) -> bool {
    path.extension().is_some_and(is_supported_extension)
}

pub fn playlist_name_for_relative_dir(relative_dir: &Path) -> String {
    if relative_dir.as_os_str().is_empty() {
        return ROOT_UNCATEGORIZED_NAME.to_string();
    }
    relative_dir
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join(" / ")
}

struct DiscoveredAudio {
    path: PathBuf,
    relative_dir: PathBuf,
    containing_dir: PathBuf,
}

struct Discovery {
    root: PathBuf,
    audio_files: Vec<DiscoveredAudio>,
    folder_covers: HashMap<PathBuf, PathBuf>,
}

struct MetadataJob {
    track_id: TrackId,
    path: PathBuf,
    playlist_name: String,
    folder_cover: Option<PathBuf>,
    artwork_seed: u64,
}

fn discover_folder(root: &Path) -> Result<Discovery, ScanError> {
    let root_metadata = std::fs::metadata(root)
        .map_err(|error| ScanError(format!("cannot read root {}: {error}", root.display())))?;
    if !root_metadata.is_dir() {
        return Err(ScanError(format!(
            "selected root is not a directory: {}",
            root.display()
        )));
    }

    let mut audio_files = Vec::new();
    let mut cover_candidates: HashMap<PathBuf, (usize, PathBuf)> = HashMap::new();

    for entry_result in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = match entry_result {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(%error, root = %root.display(), "skipping unreadable path during scan");
                continue;
            }
        };
        // Regular files only: this also avoids following file symlinks.
        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.into_path();
        if let Some(priority) = cover_priority(path.file_name().unwrap_or_default()) {
            if let Some(parent) = path.parent() {
                let replace = match cover_candidates.get(parent) {
                    Some((existing_priority, existing_path)) => {
                        priority < *existing_priority
                            || (priority == *existing_priority && path < *existing_path)
                    }
                    None => true,
                };
                if replace {
                    cover_candidates.insert(parent.to_path_buf(), (priority, path.clone()));
                }
            }
        }

        if !is_supported_audio_path(&path) {
            continue;
        }
        let Some(containing_dir) = path.parent().map(Path::to_path_buf) else {
            continue;
        };
        let relative_dir = match containing_dir.strip_prefix(root) {
            Ok(relative_dir) => relative_dir.to_path_buf(),
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "skipping file outside root");
                continue;
            }
        };
        audio_files.push(DiscoveredAudio {
            path,
            relative_dir,
            containing_dir,
        });
    }

    audio_files.sort_by(|left, right| left.path.cmp(&right.path));
    let folder_covers = cover_candidates
        .into_iter()
        .map(|(dir, (_, path))| (dir, path))
        .collect();

    Ok(Discovery {
        root: root.to_path_buf(),
        audio_files,
        folder_covers,
    })
}

fn build_library(discovery: Discovery) -> (Library, Vec<MetadataJob>) {
    let Discovery {
        root,
        audio_files,
        folder_covers,
    } = discovery;

    let mut tracks = Vec::with_capacity(audio_files.len());
    let mut jobs = Vec::with_capacity(audio_files.len());
    let mut grouped: BTreeMap<PathBuf, Vec<TrackId>> = BTreeMap::new();

    for audio in audio_files {
        let track_id = TrackId::from_path(&audio.path);
        let playlist_id = PlaylistId::from_relative_dir(&audio.relative_dir);
        let playlist_name = playlist_name_for_relative_dir(&audio.relative_dir);
        let fallback = parse_filename_fallback(&audio.path);
        let folder_cover = folder_covers.get(&audio.containing_dir).cloned();
        let artwork_seed = track_id.as_u64();
        let artwork = Some(match &folder_cover {
            Some(cover) => Artwork::folder(cover.clone()),
            None => Artwork::generated(artwork_seed),
        });

        tracks.push(Track {
            id: track_id,
            path: audio.path.clone(),
            title: fallback.title,
            artist: fallback.artist,
            album: playlist_name.clone(),
            duration: None,
            playlist_id,
            artwork,
        });
        jobs.push(MetadataJob {
            track_id,
            path: audio.path,
            playlist_name,
            folder_cover,
            artwork_seed,
        });
        grouped
            .entry(audio.relative_dir)
            .or_default()
            .push(track_id);
    }

    let all_track_ids: Vec<TrackId> = tracks.iter().map(|track| track.id).collect();
    let mut playlists = vec![Playlist::new(ALL_SONGS_ID, "All Songs", all_track_ids)];

    let mut uncategorized = None;
    let mut directory_playlists = Vec::new();
    for (relative_dir, track_ids) in grouped {
        let id = PlaylistId::from_relative_dir(&relative_dir);
        let name = playlist_name_for_relative_dir(&relative_dir);
        let playlist = Playlist::new(id, name, track_ids);
        if relative_dir.as_os_str().is_empty() {
            uncategorized = Some(playlist);
        } else {
            directory_playlists.push(playlist);
        }
    }

    directory_playlists.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.name.cmp(&right.name))
    });
    playlists.extend(directory_playlists);
    if let Some(playlist) = uncategorized {
        playlists.push(playlist);
    }

    (Library::new(root, tracks, playlists), jobs)
}

fn metadata_for_job(job: &MetadataJob) -> Result<ResolvedMetadata, MetadataError> {
    let extracted = read_metadata(&job.path)?;
    Ok(resolve_metadata(
        Some(&extracted),
        &job.path,
        &job.playlist_name,
        job.folder_cover.as_deref(),
        job.artwork_seed,
    ))
}

/// Scans `root` synchronously and returns a fully resolved library.
/// Intended for tests and non-UI callers; the UI should use [`spawn_scan`].
pub fn scan_library(root: &Path) -> Result<Library, ScanError> {
    let discovery = discover_folder(root)?;
    let (mut library, jobs) = build_library(discovery);

    for job in jobs {
        let resolved = match metadata_for_job(&job) {
            Ok(resolved) => resolved,
            Err(error) => {
                tracing::warn!(path = %job.path.display(), %error, "metadata extraction failed; keeping filename fallback");
                let resolved = resolve_metadata(
                    None,
                    &job.path,
                    &job.playlist_name,
                    job.folder_cover.as_deref(),
                    job.artwork_seed,
                );
                resolved
            }
        };
        library.apply_metadata(
            job.track_id,
            resolved.title,
            resolved.artist,
            resolved.album,
            resolved.duration,
            resolved.artwork,
        );
    }

    Ok(library)
}

#[derive(Clone, Debug)]
pub enum ScanEvent {
    LibraryBuilt {
        library: Library,
        total_tracks: usize,
    },
    TrackUpdated {
        track_id: TrackId,
        metadata: ResolvedMetadata,
    },
    Progress {
        processed: usize,
        total: usize,
    },
    Finished {
        cancelled: bool,
        failed_metadata: usize,
    },
    Failed {
        message: String,
    },
}

pub struct ScanHandle {
    pub events: Receiver<ScanEvent>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ScanHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn join(mut self) {
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                tracing::error!("scanner thread panicked");
            }
        }
    }
}

/// Default bounded metadata worker count.
pub fn default_worker_count() -> usize {
    thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(2)
        .clamp(1, 4)
}

enum WorkerMessage {
    Job {
        track_id: TrackId,
        path: PathBuf,
        result: Result<ResolvedMetadata, MetadataError>,
    },
    Done,
}

/// Starts a background scan. Discovered tracks are published immediately in
/// `LibraryBuilt`, then metadata is extracted by a bounded worker pool and
/// published through `TrackUpdated`/`Progress` events.
pub fn spawn_scan(root: PathBuf, worker_count: usize) -> ScanHandle {
    let (event_tx, event_rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    let thread_tx = event_tx.clone();
    let worker_count = worker_count.max(1);

    let thread = thread::Builder::new()
        .name("aether-scanner".to_string())
        .spawn(move || {
            run_background_scan(root, worker_count, thread_cancel, thread_tx);
        });

    let thread = match thread {
        Ok(handle) => Some(handle),
        Err(error) => {
            let _ = event_tx.send(ScanEvent::Failed {
                message: format!("could not start scanner thread: {error}"),
            });
            None
        }
    };

    ScanHandle {
        events: event_rx,
        cancel,
        thread,
    }
}

fn run_background_scan(
    root: PathBuf,
    worker_count: usize,
    cancel: Arc<AtomicBool>,
    event_tx: Sender<ScanEvent>,
) {
    let discovery = match discover_folder(&root) {
        Ok(discovery) => discovery,
        Err(error) => {
            let _ = event_tx.send(ScanEvent::Failed {
                message: error.to_string(),
            });
            return;
        }
    };
    if cancel.load(Ordering::Acquire) {
        let _ = event_tx.send(ScanEvent::Finished {
            cancelled: true,
            failed_metadata: 0,
        });
        return;
    }

    let total = discovery.audio_files.len();
    let (library, jobs) = build_library(discovery);
    if event_tx
        .send(ScanEvent::LibraryBuilt {
            library,
            total_tracks: total,
        })
        .is_err()
    {
        return;
    }
    if event_tx
        .send(ScanEvent::Progress {
            processed: 0,
            total,
        })
        .is_err()
    {
        return;
    }
    if total == 0 {
        let _ = event_tx.send(ScanEvent::Finished {
            cancelled: false,
            failed_metadata: 0,
        });
        return;
    }

    let worker_count = worker_count.min(total);
    let (job_tx, job_rx) = mpsc::channel::<MetadataJob>();
    for job in jobs {
        if job_tx.send(job).is_err() {
            break;
        }
    }
    drop(job_tx);
    let shared_jobs = Arc::new(Mutex::new(job_rx));
    let (message_tx, message_rx) = mpsc::channel::<WorkerMessage>();

    let mut handles = Vec::with_capacity(worker_count);
    for index in 0..worker_count {
        let shared_jobs = Arc::clone(&shared_jobs);
        let message_tx = message_tx.clone();
        let cancel = Arc::clone(&cancel);
        let handle = thread::Builder::new()
            .name(format!("aether-metadata-{index}"))
            .spawn(move || metadata_worker(shared_jobs, message_tx, cancel));
        match handle {
            Ok(handle) => handles.push(handle),
            Err(error) => {
                tracing::error!(%error, "could not spawn metadata worker");
            }
        }
    }
    drop(message_tx);

    let mut processed = 0usize;
    let mut failed_metadata = 0usize;
    for message in message_rx {
        match message {
            WorkerMessage::Job {
                track_id,
                path,
                result,
            } => {
                processed += 1;
                match result {
                    Ok(metadata) => {
                        if !cancel.load(Ordering::Acquire) {
                            let _ = event_tx.send(ScanEvent::TrackUpdated { track_id, metadata });
                        }
                    }
                    Err(error) => {
                        failed_metadata += 1;
                        tracing::warn!(path = %path.display(), %error, "metadata extraction failed; keeping filename fallback");
                    }
                }
                if !cancel.load(Ordering::Acquire) {
                    let _ = event_tx.send(ScanEvent::Progress { processed, total });
                }
            }
            WorkerMessage::Done => {}
        }
    }

    for handle in handles {
        if handle.join().is_err() {
            tracing::error!("metadata worker panicked");
        }
    }

    let _ = event_tx.send(ScanEvent::Finished {
        cancelled: cancel.load(Ordering::Acquire),
        failed_metadata,
    });
}

fn metadata_worker(
    shared_jobs: Arc<Mutex<Receiver<MetadataJob>>>,
    message_tx: Sender<WorkerMessage>,
    cancel: Arc<AtomicBool>,
) {
    loop {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let job = {
            let receiver = match shared_jobs.lock() {
                Ok(receiver) => receiver,
                Err(poisoned) => poisoned.into_inner(),
            };
            receiver.recv()
        };
        let Ok(job) = job else {
            break;
        };
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let result = metadata_for_job(&job);
        if message_tx
            .send(WorkerMessage::Job {
                track_id: job.track_id,
                path: job.path,
                result,
            })
            .is_err()
        {
            break;
        }
    }
    let _ = message_tx.send(WorkerMessage::Done);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{
        ROOT_UNCATEGORIZED_NAME, ScanEvent, is_supported_audio_path, is_supported_extension,
        scan_library, spawn_scan,
    };
    use crate::model::{Artwork, PlaylistId};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "aether-scan-test-{label}-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(path, b"not real audio").expect("write test file");
    }

    #[test]
    fn supported_extensions_are_case_insensitive() {
        for extension in ["mp3", "MP3", "Flac", "wAv", "OGG", "M4A", "aac"] {
            assert!(
                is_supported_extension(extension.as_ref()),
                "expected {extension} supported"
            );
        }
        for extension in ["webm", "txt", "jpg", "mp4", ""] {
            assert!(
                !is_supported_extension(extension.as_ref()),
                "expected {extension} unsupported"
            );
        }
        assert!(is_supported_audio_path(Path::new("Song.FLAC")));
        assert!(!is_supported_audio_path(Path::new("clip.webm")));
        assert!(!is_supported_audio_path(Path::new("no_extension")));
    }

    #[test]
    fn scan_maps_nested_folders_to_ordered_playlists() {
        let temp = TempDir::new("nested");
        let root = &temp.path;
        touch(&root.join("Ambient/track-01.flac"));
        touch(&root.join("Ambient/track-02.MP3"));
        touch(&root.join("Jazz/album-a/track-01.mp3"));
        touch(&root.join("Jazz/track-02.mp3"));
        touch(&root.join("Zeta/one.wav"));
        touch(&root.join("track-in-root.mp3"));
        touch(&root.join("cover.jpg"));
        fs::create_dir_all(root.join("EmptyDir")).expect("create empty dir");

        let library = scan_library(root).expect("scan library");

        assert_eq!(library.total_track_count(), 6);
        let names: Vec<&str> = library
            .playlists()
            .iter()
            .map(|playlist| playlist.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "All Songs",
                "Ambient",
                "Jazz",
                "Jazz / album-a",
                "Zeta",
                ROOT_UNCATEGORIZED_NAME,
            ]
        );

        let all_songs = library.all_songs().expect("all songs playlist");
        assert_eq!(all_songs.len(), 6);
        assert_eq!(
            library
                .playlist(PlaylistId::from_relative_dir(Path::new("Ambient")))
                .map(|playlist| playlist.len()),
            Some(2)
        );
        assert_eq!(
            library
                .playlist(PlaylistId::from_relative_dir(Path::new("Jazz/album-a")))
                .map(|playlist| playlist.name.as_str()),
            Some("Jazz / album-a")
        );
        assert_eq!(
            library.playlist(PlaylistId::from_relative_dir(Path::new("EmptyDir"))),
            None
        );
        let uncategorized = library
            .playlist(PlaylistId::from_relative_dir(Path::new("")))
            .expect("uncategorized playlist");
        assert_eq!(uncategorized.name, ROOT_UNCATEGORIZED_NAME);
        assert_eq!(uncategorized.len(), 1);
        let root_track = library
            .track(uncategorized.tracks[0])
            .expect("root track present");
        assert_eq!(root_track.path, root.join("track-in-root.mp3"));
        assert_eq!(root_track.album, ROOT_UNCATEGORIZED_NAME);
    }

    #[test]
    fn missing_metadata_keeps_filename_fallback_and_folder_cover() {
        let temp = TempDir::new("fallback");
        let root = &temp.path;
        touch(&root.join("Jazz/01 - Miles - So What.mp3"));
        fs::write(root.join("Jazz/Cover.PNG"), b"cover").expect("write cover");

        let library = scan_library(root).expect("scan library");
        let track = &library.tracks()[0];
        assert_eq!(track.title, "So What");
        assert_eq!(track.artist, "Miles");
        assert_eq!(track.album, "Jazz");
        assert_eq!(track.duration, None);
        assert_eq!(
            track.artwork,
            Some(Artwork::folder(root.join("Jazz/Cover.PNG")))
        );
    }

    #[test]
    fn folder_cover_does_not_inherit_from_parent() {
        let temp = TempDir::new("cover-scope");
        let root = &temp.path;
        touch(&root.join("Jazz/inner/song.mp3"));
        fs::write(root.join("Jazz/cover.jpg"), b"cover").expect("write cover");

        let library = scan_library(root).expect("scan library");
        let track = &library.tracks()[0];
        assert!(matches!(track.artwork, Some(Artwork::Generated { .. })));
    }

    #[test]
    fn scan_reports_invalid_root() {
        let temp = TempDir::new("invalid");
        let missing = temp.path.join("does-not-exist");
        assert!(scan_library(&missing).is_err());
    }

    #[test]
    fn background_scan_publishes_library_updates_progress_and_finish() {
        let temp = TempDir::new("background");
        let root = &temp.path;
        touch(&root.join("One/a.mp3"));
        touch(&root.join("Two/b.flac"));
        touch(&root.join("c.ogg"));

        let handle = spawn_scan(root.clone(), 2);
        let mut built_total = None;
        let mut updates = 0usize;
        let mut last_progress = None;
        let mut finished = None;

        for event in handle.events.iter() {
            match event {
                ScanEvent::LibraryBuilt {
                    library,
                    total_tracks,
                } => {
                    assert_eq!(library.total_track_count(), 3);
                    built_total = Some(total_tracks);
                }
                ScanEvent::TrackUpdated { .. } => updates += 1,
                ScanEvent::Progress { processed, total } => {
                    last_progress = Some((processed, total));
                }
                ScanEvent::Finished {
                    cancelled,
                    failed_metadata,
                } => {
                    finished = Some((cancelled, failed_metadata));
                    break;
                }
                ScanEvent::Failed { message } => panic!("scan failed: {message}"),
            }
        }

        assert_eq!(built_total, Some(3));
        // The test files are not valid audio, so metadata errors are counted and
        // filename fallbacks remain in place.
        assert_eq!(updates, 0);
        assert_eq!(last_progress, Some((3, 3)));
        assert_eq!(finished, Some((false, 3)));
        handle.join();
    }

    #[test]
    fn empty_library_has_only_all_songs() {
        let temp = TempDir::new("empty");
        let library = scan_library(&temp.path).expect("scan library");
        assert_eq!(library.total_track_count(), 0);
        assert_eq!(library.playlists().len(), 1);
        assert_eq!(library.playlists()[0].name, "All Songs");
        assert!(library.playlists()[0].is_empty());
    }
}
