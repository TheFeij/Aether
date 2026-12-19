# Implementation Notes

## Phase 0 verified dependency versions

Root dependencies are pinned to the versions verified in
`docs/phase0-compatibility.md` / `spike/Cargo.lock`:

- `lofty 0.26.0`
- `walkdir 2.5.1`
- `tracing 0.1.45`
- `rodio 0.23.0` (features: `playback`, `flac`, `mp3`, `mp4`, `vorbis`,
  `wav`; default features disabled) with `cpal 0.18.2` / Symphony 0.5.5
  resolved transitively.
- Minimum Rust toolchain: 1.95 (GPUI 0.3.0 requirement, recorded in `Cargo.toml`).

Note: on machines without the Ubuntu `libasound2-dev` package installed,
building still requires the Phase 0 temporary sysroot environment overrides
(`PKG_CONFIG_SYSROOT_DIR`, `PKG_CONFIG_PATH`, `LIBRARY_PATH`).

## Phase 1 — Core models and scanner

### Module layout

- `src/model/track.rs` — `Track`, `TrackId`, `Artwork`
- `src/model/playlist.rs` — `Playlist`, `PlaylistId` (`All Songs` and `Root / Uncategorized` ids)
- `src/model/library.rs` — `Library` with track/playlist lookup and metadata updates
- `src/library/scanner.rs` — recursive scanning, playlist generation, synchronous and background scan APIs
- `src/library/metadata.rs` — lofty tag/artwork extraction, filename fallback parsing, metadata priority rules
- `src/library/artwork.rs` — folder cover recognition and deterministic selection

### Decisions

- Identifiers are stable 64-bit FNV-1a hashes of path bytes (`TrackId`) or
  relative directory bytes (`PlaylistId`), not array positions. `All Songs` and
  `Root / Uncategorized` use reserved constant ids (`0` and `1`).
- Scanning uses `walkdir` without following symlinks and only accepts regular
  files, so symlinked files/directories are skipped.
- Supported extensions: `.mp3`, `.flac`, `.wav`, `.ogg`, `.m4a`, `.aac`
  (case-insensitive). `.webm` is intentionally unsupported.
- Playlists are generated per directory containing audio. Nested directories are
  not flattened. Ordering is `All Songs`, then directory playlists alphabetically
  (case-insensitive), then `Root / Uncategorized` last.
- Folder covers are matched case-insensitively directly inside the track's
  containing directory only; parent covers are never inherited.
  Priority order: `cover.jpg`, `cover.jpeg`, `cover.png`, `cover.webp`,
  `folder.jpg`, `folder.jpeg`, `folder.png`, `album.jpg`, `album.png`.
- Artwork precedence: embedded picture (shared as `Arc<[u8]>`) → folder cover
  path → deterministic generated fallback seeded from the track id.
- Track records and playlists are published immediately with filename fallbacks;
  metadata extraction then updates title/artist/album/duration/artwork.
- `spawn_scan(root, worker_count)` runs discovery on a coordinator thread and
  metadata extraction on a bounded worker pool (`default_worker_count()` is
  1–4 threads). Progress and per-track updates are delivered over an `mpsc`
  channel; `ScanHandle::cancel()` supersedes an in-flight scan.
- Metadata errors and unreadable paths are logged with `tracing` and skipped;
  fallback values remain in place.

## Phase 2 — Audio engine

### Module layout

- `src/audio/commands.rs` — `PlaybackCommand`, `RepeatMode`, track catalog entries
- `src/audio/events.rs` — `PlaybackEvent`, `PlaybackSnapshot`, `PlaybackStatus`
- `src/audio/state.rs` — pure `PlaybackState` queue/playback logic (no audio device needed)
- `src/audio/engine.rs` — background `AudioEngine` thread using Rodio

### Behavior and decisions

- `AudioEngine` owns a dedicated audio thread and communicates through commands
  (`send`) and thread-safe `mpsc` events (`events`). It does not depend on GPUI.
- Track ids resolve to files and optional metadata durations through a
  `TrackCatalog` passed at spawn or updated with `PlaybackCommand::SetCatalog`.
  Decoder duration takes precedence; metadata duration is the fallback for
  files where Rodio cannot report a duration (such as the Phase 0 real MP3).
- The output device is opened lazily on first playback. Missing/unreadable/
  unsupported tracks emit `PlaybackError` and leave the engine usable.
- Playback state updates are polled every 100 ms for position changes and
  natural track completion.
- Queue order is kept in the visible playlist order. Shuffle uses a separate
  shuffled index order (current track first, remaining tracks permuted) so the
  visible queue is never mutated and the same track is not selected twice
  consecutively when two or more tracks exist.
- Previous restarts the current track when position is strictly greater than
  3 seconds; otherwise it moves to the previous entry and wraps at the queue
  start. Natural end-of-track applies Repeat Off (stop, retain current track),
  Repeat All (wrap to first), Repeat One (replay current).
- Volume defaults to `0.85`, is clamped to `0.0..=1.0`, and mute is stored
  separately so unmuting restores the preserved volume.
- `.webm` remains unsupported; WAV/OGG/M4A/AAC are enabled in Rodio but still
  need real-file verification in Phase 4.

## Phase 3 — Main UI

### Module layout

- `src/main.rs` — GPUI application entry point and main window setup
- `src/app.rs` — `AetherApp` state, `Render` impl, command/event wiring, keyboard input, toasts
- `src/config.rs` — `last_root` persistence in `$XDG_CONFIG_HOME/aether/config.json`
  or `~/.config/aether/config.json` (falling back to `$HOME/.config`)
- `src/search.rs` — case-insensitive title/artist/album/playlist-folder filtering
- `src/ui/theme.rs` — obsidian/emerald color palette and Inter font name
- `src/ui/widgets.rs` — shared buttons and transport controls
- `src/ui/artwork.rs` — embedded/folder/generated artwork with per-track `Image` caching
- `src/ui/header.rs` — brand, search field, Open Songs Folder button
- `src/ui/sidebar.rs` — directory playlists, root badge, counts and footer stats
- `src/ui/library_view.rs` — welcome, scanning, empty/error, search-empty and grid states
- `src/ui/track_card.rs` — square artwork card with folder badge, hover and current state
- `src/ui/player_bar.rs` — persistent transport, seek bar, mute and volume controls

### Behavior and decisions

- The GPUI app polls scanner events and audio engine events from a lightweight
  foreground timer every 50 ms; scanning, metadata extraction, folder dialogs
  and audio playback all run on background threads/executors.
- On startup the remembered `last_root` is scanned automatically when it is
  still a valid directory; otherwise the centered welcome state is shown.
- Selecting a new folder cancels any active scan, stops playback, clears the
  previous library, starts a background scan and saves `last_root`.
- The visible track list is always the selected playlist filtered by the
  current search query. Play All, Shuffle Play and track clicks build the
  playback queue from that filtered visible order.
- Embedded artwork bytes are decoded through GPUI's image element and cached
  once per track id; cache entries are invalidated when metadata updates arrive
  or a new library is scanned.
- Keyboard handling uses a root focus handle: when the search field is focused,
  printable keys, Space, Backspace, Enter and Escape edit/leave search; otherwise
  Space toggles play/pause and Left/Right seek by 5 seconds.
- Player bar seek/volume controls use pointer capture bounds from a canvas
  overlay and support click-and-drag updates; mute preserves volume.
- Non-blocking toasts report scan completion/errors, picker/config issues and
  playback errors; the player bar also retains a playback error line until a
  track starts successfully.
- Sidebar width, player bar widths and card grid columns adapt to the window
  width; the brand text collapses at narrow widths while controls remain usable.
- Real GUI verification used an isolated Xephyr display for synthetic input.
  Auto-scan from the remembered folder, MP3/FLAC playback, search and
  search-empty states, playlist switching, Play All, Shuffle Play,
  previous/next, pause/resume, mute, volume, shuffle/repeat toggles and seeking
  on both FLAC and the long real-world MP3 were verified through the UI, along
  with the welcome/empty-library states, responsive layouts at 860x600 and
  760x560, and the native folder picker opening without blocking the UI. On the
  long MP3, a previous-track restart hit Rodio's existing graceful fallback
  (`restart seek failed; reloading track`) and reloaded from zero without
  crashing; player-bar seeking on the same file then succeeded.
