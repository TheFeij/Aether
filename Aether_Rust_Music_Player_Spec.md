# Aether --- Native Local Music Player

## Implementation brief for an autonomous coding agent

**Target platform:** Ubuntu 24.04 LTS (Linux x86_64)\
**Language:** Rust\
**UI framework:** GPUI\
**Product type:** Offline, local-library desktop music player\
**Primary reference:** The user's uploaded
`aether_local_music_player.html`

------------------------------------------------------------------------

## 1. Mission

Build **Aether**, a small, polished native Linux music player that
reproduces the functionality and visual direction of the supplied HTML
prototype.

The application must: - Play audio files stored on the user's
computer. - Let the user choose one music root directory. - Treat each
subdirectory under that root as a playlist. - Show all tracks and
folder-based playlists. - Read embedded metadata and album artwork. -
Use folder artwork when embedded artwork is absent. - Provide search and
standard playback controls. - Work completely offline after
installation. - Be intentionally limited to the features in this
document.

Do not turn this into a streaming service, media manager, tag editor, or
general-purpose file manager.

## 2. Scope and non-goals

### Required features

1.  Choose a music directory using a native folder picker.
2.  Recursively scan that directory for supported audio files.
3.  Build an **All Songs** playlist.
4.  Build one playlist for each directory containing supported audio
    files.
5.  Put audio files directly inside the selected root into **Root /
    Uncategorized**.
6.  Read track metadata and embedded album art.
7.  Read optional folder cover images.
8.  Display a responsive library grid and playlist sidebar.
9.  Search tracks by title, artist, album, and playlist/folder.
10. Play, pause, skip, seek, change volume, and mute.
11. Support shuffle and repeat modes.
12. Keep a persistent bottom player bar visible while browsing.
13. Support the keyboard shortcuts specified below.
14. Show scanning progress and non-blocking error/status messages.
15. Remember the last selected music directory between launches.

### Explicit non-goals

Do not implement: - Streaming, internet radio, online search, or
accounts. - Lyrics, equalizers, audio effects, or visualizers. -
Playlists manually created or edited by the user. - Editing ID3 tags or
modifying music files. - Downloading album art from the internet. -
Cloud synchronization or a remote backend. - Database servers, Redis,
Docker, or microservices. - A general file browser. - Mobile layouts or
mobile-specific interactions. - A demo library or synthesized demo
tracks in the production application. - Settings pages beyond what is
strictly necessary for the listed functionality.

If a feature is not in the required list, do not add it without asking.

## 3. Technology choices

Use these libraries unless a documented compatibility problem requires a
change. Keep dependencies minimal and explain any substitution.

  -----------------------------------------------------------------------
  Concern                 Preferred technology    Responsibility
  ----------------------- ----------------------- -----------------------
  Language                Rust, stable toolchain  Entire application

  Native UI               GPUI                    Windows, controls,
                                                  rendering, events

  Audio output/playback   Rodio                   Playback, pause,
                                                  volume, seeking, track
                                                  lifecycle

  Audio decoding          Symphonia, through      MP3, FLAC, WAV, OGG,
                          Rodio where supported   AAC/M4A

  Metadata and artwork    Lofty                   Read tags and embedded
                                                  pictures

  Directory traversal     walkdir                 Recursive library scan

  Native folder picker    rfd                     Choose root directory

  Image decoding          `image` crate, if       Decode local cover
                          needed by GPUI image    images
                          pipeline                

  Persistent preferences  serde + a small TOML or Remember selected root
                          JSON config             directory

  Logging                 tracing +               Diagnostics and errors
                          tracing-subscriber      
  -----------------------------------------------------------------------

### Important compatibility checks

Before implementing the application: 1. Confirm the current stable GPUI
API and its Linux build requirements. 2. Confirm GPUI can build and run
on Ubuntu 24.04. 3. Confirm Rodio/Symphonia supports the required codecs
in the selected dependency versions. 4. Confirm the selected GPUI image
API can display decoded local images. 5. Check native Linux audio
dependencies and document required Ubuntu packages.

Do not assume that a crate's default features include every codec.
Enable only the required Symphonia/Rodio features and verify each format
with a real test file.

If GPUI's current Linux support blocks a working build, stop and report
the exact issue and evidence. Do not silently replace GPUI with GTK,
Tauri, egui, or a webview.

## 4. Architecture

Use a small modular monolith. Do not over-engineer it.

Suggested source layout:

``` text
aether/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── docs/
│   └── implementation-notes.md
└── src/
    ├── main.rs
    ├── app.rs
    ├── config.rs
    ├── model/
    │   ├── mod.rs
    │   ├── track.rs
    │   ├── playlist.rs
    │   └── library.rs
    ├── library/
    │   ├── mod.rs
    │   ├── scanner.rs
    │   ├── metadata.rs
    │   └── artwork.rs
    ├── audio/
    │   ├── mod.rs
    │   ├── engine.rs
    │   ├── commands.rs
    │   └── events.rs
    └── ui/
        ├── mod.rs
        ├── theme.rs
        ├── header.rs
        ├── sidebar.rs
        ├── library_view.rs
        ├── track_card.rs
        └── player_bar.rs
```

The exact file layout may change if GPUI conventions make another
structure cleaner. Keep responsibilities separated.

### Architectural rules

-   UI code must not decode audio or recursively scan directories.
-   The scanner must not depend on GPUI.
-   The audio engine must not depend on GPUI.
-   The UI communicates with the audio engine through commands and
    receives state/events through a thread-safe channel or equivalent.
-   Long-running scans and metadata extraction must run off the UI
    thread.
-   Never block the GPUI event/render thread on disk I/O, metadata
    parsing, or audio operations.
-   Keep one authoritative application state; avoid duplicated,
    conflicting playback state in UI components.
-   Use stable track IDs. Do not use array positions as track identity.
-   Do not hold a mutex lock while performing blocking disk or audio
    work.
-   Handle worker shutdown and resource cleanup cleanly.

## 5. Data model

Create simple Rust models.

### Track

A track should contain at least:

``` rust
struct Track {
    id: TrackId,
    path: PathBuf,
    title: String,
    artist: String,
    album: String,
    duration: Option<Duration>,
    playlist_id: PlaylistId,
    artwork: Option<Artwork>,
}
```

Use suitable newtypes or stable identifiers for `TrackId` and
`PlaylistId`.

Do not store large decoded artwork buffers redundantly in every track.
Use shared ownership or an artwork cache where appropriate.

### Playlist

``` rust
struct Playlist {
    id: PlaylistId,
    name: String,
    tracks: Vec<TrackId>,
}
```

Playlists are generated from the directory structure. They are not
user-editable.

### Library

The library should contain: - The selected root path. - All tracks. -
Generated playlists. - Track lookup by ID. - Total track count.

Avoid unnecessary database persistence. The selected root directory is
the only required persistent preference. The library can be rescanned at
application startup.

## 6. Directory scanning and playlist rules

When the user chooses a root directory:

1.  Stop current playback safely.
2.  Cancel or supersede any previous scan.
3.  Scan recursively.
4.  Identify supported audio files by extension, case-insensitively.
5.  Identify folder artwork files.
6.  Build track records using filename fallbacks immediately.
7.  Build playlists.
8.  Extract metadata and artwork in background workers.
9.  Publish progress to the UI.
10. Update track cards when metadata becomes available.

### Supported audio extensions

-   `.mp3`
-   `.flac`
-   `.wav`
-   `.ogg`
-   `.m4a`
-   `.aac`

The HTML prototype also listed `.webm`; support it only if the selected
decoder stack can reliably decode audio-only WebM. Otherwise report it
as unsupported rather than pretending it works.

### Folder-to-playlist mapping

Example:

``` text
Music/
├── Ambient/
│   ├── track-01.flac
│   └── track-02.mp3
├── Jazz/
│   ├── album-a/
│   │   └── track-01.mp3
│   └── track-02.mp3
├── track-in-root.mp3
└── cover.jpg
```

Required behavior: - `All Songs` contains every discovered track. -
`Ambient` is one playlist. - `Jazz` is one playlist. - `Jazz / album-a`
is a separate playlist because it is a separate directory containing
audio. - Files directly inside `Music/` belong to
`Root / Uncategorized`. - Do not create empty playlists for directories
without supported audio files. - Playlist names should be understandable
relative paths, not absolute paths. - Sort playlist names
alphabetically, with `All Songs` first and `Root / Uncategorized` last.

This rule is based on the relative directory containing each track. Do
not flatten nested directories into their parent playlist.

### File handling

-   Do not modify, move, rename, or delete user media files.
-   Ignore unreadable files and continue scanning.
-   Avoid following symlinks outside the selected root by default.
-   Handle non-UTF-8 paths safely; never assume every Linux path is
    valid UTF-8.
-   Avoid loading audio file contents entirely into memory.
-   Use file paths for playback.

### Folder cover image names

Recognize these names case-insensitively:

-   `cover.jpg`, `cover.jpeg`, `cover.png`, `cover.webp`
-   `folder.jpg`, `folder.jpeg`, `folder.png`
-   `album.jpg`, `album.png`

A folder cover applies to tracks whose containing directory is that
folder. Do not automatically inherit a parent's cover into nested
folders unless no local cover exists and the implementation explicitly
documents that fallback.

## 7. Metadata and artwork

Read metadata in the background.

### Metadata priority

For title and artist: 1. Embedded audio metadata, when present and
non-empty. 2. Filename fallback.

For album: 1. Embedded album tag, when present. 2. Playlist/folder name.

Filename fallback rules: - Remove the file extension. - Remove a leading
track number such as `01 -` or `01.`. - If the remaining filename
contains `-`, treat the first segment as artist and the rest as title. -
Otherwise use the remaining filename as title and `Unknown Artist` as
artist.

### Artwork priority

1.  Embedded artwork.
2.  Cover image in the track's containing directory.
3.  Deterministic generated fallback artwork.

Use the same artwork in the track card and player bar.

Generated fallback artwork must: - Be deterministic for the same
track/folder identity. - Use a restrained gradient/palette. - Look
intentional, not like a broken-image placeholder. - Require no network
access.

Do not fetch artwork from online services.

### Metadata performance

-   Scan and render track entries before expensive metadata extraction
    finishes.
-   Extract metadata with bounded concurrency.
-   Do not create an unbounded thread/task per file.
-   Update the relevant track card and current player display when
    metadata is resolved.
-   Do not freeze the interface for large libraries.
-   Show progress as processed/total.
-   A corrupt tag or malformed image must not crash the application.

## 8. Audio engine

Implement a dedicated audio engine with a small command interface.

Required commands: - `Play(track_id, queue)` - `Pause` - `Resume` -
`TogglePlayPause` - `Next` - `Previous` - `Seek(position)` -
`SetVolume(value)` - `SetMuted(bool)` - `SetShuffle(bool)` -
`SetRepeatMode(mode)` - `Stop`

Required events/state updates: - Playback started. - Playback
paused/resumed. - Track changed. - Playback position changed. - Track
duration became available. - Track ended. - Playback error. -
Queue/state changed.

### Playback behavior

-   Clicking a track starts it immediately and establishes the queue
    from the currently displayed playlist/search result.
-   Play All starts the first track in the currently displayed filtered
    list.
-   Shuffle Play enables shuffle and starts a random track from the
    currently displayed filtered list.
-   Next and Previous operate on the active queue.
-   If the current track has played for more than 3 seconds, Previous
    restarts it.
-   Otherwise Previous selects the previous queue entry.
-   At the start of the queue, Previous wraps to the last entry.
-   At the end of the queue:
    -   Repeat Off: stop playback and retain the current track
        information.
    -   Repeat All: start the first queue entry.
    -   Repeat One: replay the current track.
-   Shuffle must not select the same track twice consecutively when at
    least two tracks are available.
-   Shuffle must not mutate the visible playlist order.
-   Seeking must be accurate enough for normal music listening.
-   Volume range is 0.0--1.0.
-   Default volume is 0.85.
-   Muting must preserve the previous volume so unmuting restores it.
-   Handle a missing/unreadable track without crashing; show an error
    and allow the user to continue.

### Audio implementation notes

-   Verify that the chosen Rodio version exposes the required seek and
    playback controls.
-   If a feature cannot be implemented reliably through Rodio, evaluate
    a small alternative audio backend and document why before changing
    the stack.
-   Do not write a custom audio decoder.
-   Do not add equalization, DSP, normalization, crossfade, gapless
    playback, or audio effects.

## 9. User interface

Recreate the visual direction of the supplied HTML prototype as a native
GPUI interface.

### Visual identity

-   Product name: **Aether**
-   Subtitle: **Local Studio**
-   Dark theme.
-   Background: `#0f1115`
-   Surface: `#181b22`
-   Hover surface: `#222630`
-   Accent: `#10b981`
-   Accent secondary: `#06b6d4`
-   Text: slate/neutral whites and greys.
-   Rounded cards and controls.
-   Subtle borders.
-   Restrained shadows and translucent player-bar surface.
-   Consistent spacing and typography.
-   Use Lucide-style icons if a compatible icon source is available; do
    not introduce a large UI dependency just for icons.

Do not attempt to embed HTML/CSS or a webview. Rebuild the interface
with native GPUI components.

### Main window layout

``` text
┌───────────────────────────────────────────────────────────────────┐
│ Aether / Local Studio       Search...           Open Songs Folder │
├───────────────────┬───────────────────────────────────────────────┤
│ Directory         │ Playlist title              Play All  Shuffle│
│ Playlists         │                                               │
│                   │  ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ │
│ All Songs         │  │ Artwork│ │ Artwork│ │ Artwork│ │ Artwork│ │
│ Ambient           │  │ Title  │ │ Title  │ │ Title  │ │ Title  │ │
│ Jazz              │  │ Artist │ │ Artist │ │ Artist │ │ Artist │ │
│ Root /            │  └────────┘ └────────┘ └────────┘ └────────┘ │
│ Uncategorized     │                                               │
│                   │                                               │
│ Total Tracks      │                                               │
│ Playlists         │                                               │
├───────────────────┴───────────────────────────────────────────────┤
│ Artwork  Track / Artist      Shuffle Prev  Play  Next Repeat      │
│                              0:00 ────────●──── 4:32     Volume   │
└───────────────────────────────────────────────────────────────────┘
```

### Header

-   Aether logo/mark and name.
-   Search input.
-   `Open Songs Folder` button.
-   Do not add unrelated navigation or settings.

### Sidebar

-   Heading: `Directory Playlists`.
-   Root directory name/badge.
-   `All Songs` first.
-   One entry for each generated directory playlist.
-   `Root / Uncategorized` last, if applicable.
-   Track count per playlist.
-   Footer with total tracks and playlist count.
-   Selected playlist has a clear accent treatment.

### Main library area

Before a directory is selected: - Show a centered welcome/empty state. -
Explain that selecting a music directory generates playlists from
subdirectories. - Show `Select songs/ Directory` or
`Open Songs Folder`. - Do not include a demo-library button.

After a directory is selected: - Show selected playlist name and
filtered track count. - Show `Play All` and `Shuffle`. - Show a grid of
track cards. - Each card contains square album artwork, title, artist,
and a clear hover/selected state. - In `All Songs`, optionally show a
small folder/playlist badge on each card. - Show an empty-search-results
state when appropriate. - Use a virtualized/lazy approach if needed for
large libraries; do not render thousands of expensive image views at
once.

### Persistent bottom player

Always visible, including while changing playlists.

Left: - Artwork. - Current track title. - Artist. - Playlist/folder
label.

Center: - Shuffle. - Previous. - Play/Pause. - Next. - Repeat. - Current
time. - Seek bar. - Total duration.

Right: - Mute/unmute. - Volume slider.

The player bar must not disappear when the user scrolls the library.

### Responsive behavior

This is a desktop Linux application, not a mobile app. It must still
handle smaller desktop window sizes gracefully: - Sidebar may collapse
or become a toggleable panel. - Track grid column count should adapt to
available width. - Player controls must remain usable. - Avoid clipping
controls or making the seek bar unusably narrow.

### States and feedback

Provide: - Empty library state. - Scanning/progress state. - Loaded
library state. - No search results state. - No playable track state. -
Playback error state. - Non-blocking toast/status feedback for user
actions.

Do not use blocking modal dialogs for routine errors.

## 10. Search

Search the currently selected playlist, not only the entire library.

Search fields: - Title. - Artist. - Album. - Playlist/folder name.

Behavior: - Case-insensitive substring matching. - Update results as the
user types. - Clearing search restores the full selected playlist. -
Play All and Shuffle use the filtered results. - Clicking a track in
search results establishes the playback queue from those results.

Do not add advanced search syntax, filters, sorting menus, or saved
searches.

## 11. Keyboard shortcuts

Implement: - `Space`: toggle play/pause. - `Right Arrow`: seek forward 5
seconds. - `Left Arrow`: seek backward 5 seconds.

Do not trigger playback shortcuts while the search input or another
text-editing control has keyboard focus.

## 12. Configuration and privacy

-   Store the last selected music root directory in the standard
    per-user Linux configuration directory.
-   Use a small JSON or TOML file.
-   On startup, if the remembered directory still exists, load/scan it
    automatically.
-   If it no longer exists, show the empty state and let the user choose
    another directory.
-   Do not store track audio, copies of music files, or unnecessary
    metadata databases.
-   Do not make network requests.
-   Do not include telemetry, analytics, crash-upload services,
    accounts, or update checks.
-   Never modify the user's music files.

## 13. Linux packaging and runtime

Target Ubuntu 24.04 LTS x86_64 first.

Deliver: - A working debug build. - A working release build. - Clear
build/run instructions. - A list of Ubuntu system packages needed for
compilation/runtime. - A desktop entry (`.desktop`) with application
name, icon, and executable. - An application icon. - A simple
installation/uninstallation note.

Do not create Snap, Flatpak, AppImage, or Debian packages unless asked.
First make the application build and run reliably from source on Ubuntu
24.04.

## 14. Testing requirements

Write focused tests for logic that does not require the GPUI window or
physical audio device.

Required tests: - Supported extension detection (including uppercase
extensions). - Filename fallback parsing. - Folder-to-playlist mapping
for nested directories. - Root-level tracks become
`Root / Uncategorized`. - Empty directories do not create playlists. -
Playlist ordering. - Metadata fallback behavior. - Artwork precedence. -
Search matching across all required fields. - Queue next/previous
behavior. - Previous-track restart threshold. - Repeat Off / All / One
behavior. - Shuffle does not repeat the same track consecutively when
possible. - Volume and mute state behavior.

Manual verification on Ubuntu 24.04: - Open a real music directory. -
Scan a library with many tracks without freezing the UI. - Play MP3,
FLAC, WAV, OGG, M4A, and AAC test files. - Verify embedded artwork and
folder artwork. - Seek near the beginning, middle, and end of a track. -
Test pause/resume, next, previous, shuffle, repeat, mute, and volume. -
Search by title, artist, album, and folder. - Switch playlists while
music is playing. - Close and reopen the app; verify last directory
restoration. - Test unreadable and corrupt files. - Confirm that no
media files are modified.

Do not claim a codec works unless it has been tested with a real sample
file.

## 15. Implementation plan

Work in small, verifiable phases. Keep the application compiling at the
end of each phase.

### Phase 0 --- Compatibility spike

1.  Inspect GPUI's current Linux setup and requirements.
2.  Create the smallest GPUI window.
3.  Build and run it on Ubuntu 24.04.
4.  Verify native folder picker behavior.
5.  Verify audio output and decoding for one MP3 and one FLAC file.
6.  Verify metadata reading and local image rendering.
7.  Record exact dependency versions and any system packages.

**Exit condition:** A minimal native GPUI app builds and runs on the
target OS, and the core audio/metadata/image dependencies are proven
viable.

### Phase 1 --- Core models and scanner

1.  Implement Track, Playlist, and Library models.
2.  Implement extension detection and recursive scanning.
3.  Implement playlist generation.
4.  Implement filename fallback parsing.
5.  Implement metadata and artwork extraction.
6.  Add tests for scanning and organization.

**Exit condition:** A testable library model can be built from a real
directory without any UI.

### Phase 2 --- Audio engine

1.  Implement audio output and track loading.
2.  Implement play/pause/stop.
3.  Implement queue and next/previous.
4.  Implement seek and duration/position events.
5.  Implement volume and mute.
6.  Implement shuffle and repeat.
7.  Add unit tests for queue/state logic.

**Exit condition:** The audio engine plays local files and exposes
reliable state updates independently of GPUI.

### Phase 3 --- Main UI

1.  Implement theme and main window layout.
2.  Implement header and folder selection.
3.  Implement sidebar and playlist selection.
4.  Implement track cards and artwork.
5.  Implement persistent player bar.
6.  Connect UI commands/events to scanner and audio engine.
7.  Implement search, progress, and error feedback.

**Exit condition:** The full application works through the GUI with a
real local music directory.

### Phase 4 --- Reliability and polish

1.  Test large libraries and bounded concurrency.
2.  Fix resource leaks and worker shutdown behavior.
3.  Verify all supported codecs.
4.  Verify remembered directory behavior.
5.  Verify keyboard shortcuts and responsive desktop sizing.
6.  Add desktop entry and icon.
7.  Document build, run, and installation.

**Exit condition:** All required features work on Ubuntu 24.04 and the
README accurately describes verified behavior.

## 16. Agent working rules

These rules are important because this brief is intended for a low-cost
coding agent.

1.  Read this entire document before coding.
2.  Inspect the supplied HTML prototype for visual and behavioral
    reference when it is available in the workspace.
3.  Do not implement the original JavaScript or reproduce its browser
    architecture.
4.  Do not generate the whole project in one giant step.
5.  Work phase by phase and keep the project compiling.
6.  Prefer simple, idiomatic Rust over abstractions and frameworks.
7.  Do not add dependencies without a concrete reason.
8.  Do not silently change the requested UI framework.
9.  Do not invent unsupported codec claims.
10. Do not add features outside the scope.
11. Do not leave fake buttons or nonfunctional controls in the UI.
12. Do not swallow errors silently; log technical details and show
    concise user-facing feedback.
13. Do not use `unwrap()` or `expect()` on routine file, metadata,
    audio, or user-input operations. Handle errors.
14. Keep formatting consistent and run `cargo fmt` and relevant tests.
15. Do not claim tests/builds passed unless they were actually run.
16. At the end of each phase, report:
    -   Files created/changed.
    -   Functionality completed.
    -   Commands run and their actual results.
    -   Known limitations or blockers.
    -   The next phase to implement.

### Important execution constraint

Do not run a large implementation task before completing Phase 0. GPUI
Linux compatibility and audio codec support are gating risks. If either
is blocked, report the evidence and propose the smallest viable
correction for approval.

## 17. Definition of done

Aether is complete when a user on Ubuntu 24.04 can:

1.  Launch the native application.
2.  Select a local music directory.
3.  See all tracks and automatically generated folder playlists.
4.  See metadata and album artwork.
5.  Search the current playlist.
6.  Play a selected track or play/shuffle the filtered playlist.
7.  Pause, resume, skip, seek, repeat, shuffle, mute, and adjust volume.
8.  Keep using the library while playback continues.
9.  Close and reopen the application with the last directory remembered.
10. Use the application without an internet connection.

Nothing beyond this list is required.
