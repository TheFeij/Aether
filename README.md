# Aether

<img src="assets/icon.png" alt="Aether logo" width="120" />

A fast, local-first desktop music player built in Rust with GPUI.

Aether scans a folder of local audio, turns each subfolder into a playlist, reads embedded metadata and artwork, and plays your music with a clean dark interface.

> **Vibe-coded** with DeepSeek Flash (`deepseek-flash`).

## Features

- Recursive local library scanning with automatic folder playlists
- Metadata, embedded artwork and folder cover support
- Playback controls: play/pause, next/previous, seek, volume, mute
- Shuffle and repeat modes (off / all / one)
- Instant search across title, artist, album and playlist
- Remembers your last selected music folder
- Native GPUI desktop UI on Linux and Windows

## Supported formats

MP3, FLAC, WAV, OGG, M4A, AAC.

## Download

Prebuilt binaries are provided by GitHub Actions:

1. Open the **Actions** tab and select the latest **Build** run, or check **Releases** for tagged versions.
2. Download `aether-linux-x86_64` or `aether-windows-x86_64`.
3. Make it executable (Linux) and run it:

```bash
chmod +x aether
./aether
```

On Windows, run `aether.exe`.

## Building from source

Requires Rust **1.95+**.

### Linux (Ubuntu/Debian)

```bash
sudo apt install -y \
  build-essential pkg-config \
  libasound2-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb1-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libwayland-dev libfontconfig-dev libfreetype-dev \
  libgl1-mesa-dev libegl1-mesa-dev libvulkan1

cargo build --release
./target/release/aether
```

### Windows

```powershell
cargo build --release
.\target\release\aether.exe
```

## Usage

1. Launch Aether and click **Open Songs Folder**.
2. Pick a folder containing audio files.
3. Click any track or use **Play All** / **Shuffle Play**.

Keyboard shortcuts:

- `Space` — play / pause
- `Left` / `Right` — seek backward / forward 5 seconds
- `Escape` — clear search / leave search field
