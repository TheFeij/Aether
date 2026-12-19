# Phase 0 — Compatibility Spike Report

Date: 2026-12-19
Target: Ubuntu 24.04.3 LTS (Noble Numbat), x86_64, X11 session (`DISPLAY=:1`)

## Result

Phase 0 is **viable**; no blocking GPUI/audio/metadata/image compatibility issue was found.
The full application was **not** started. The throwaway spike lives in `spike/`.

## Toolchain and dependency versions

- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1`
  - The machine initially had `rustc 1.93.1`. GPUI 0.3.0 pulls `oo7 0.7.3`,
    which requires `rustc 1.95`. Updating the stable toolchain with
    `rustup update stable` resolved this. **Minimum toolchain for GPUI 0.3.0: Rust 1.95+.**
- GPUI / platform: `gpui 0.3.0`, `gpui_platform 0.3.0`,
  `gpui_platform_linux 0.3.0`, `gpui_renderer_wgpu 0.3.0`, `wgpu 31.0.1`
  - GPUI 0.3.0 uses a separate `gpui_platform` crate. Linux needs features
    `x11` and `wayland`; default features alone do not enable them.
  - Entry point: `gpui_platform::application().run(|cx: &mut App| { ... })`.
  - Rendering uses wgpu (Vulkan/GL), not the older blade renderer.
- Audio: `rodio 0.23.0` (features: `playback`, `flac`, `mp3`, `mp4`,
  `vorbis`, `wav`; default features disabled), `cpal 0.18.2`,
  `symphonia 0.5.5` (`bundle-mp3`, `bundle-flac`, `codec-aac`,
  `codec-vorbis`, `format-isomp4`, `format-ogg`, `format-riff`).
- Metadata/artwork: `lofty 0.26.0`, `image 0.25.10`
  (features: `png`, `jpeg`, `webp`).
- Folder picker: `rfd 0.18.0` (default `xdg-portal` + `wayland` features).
- Logging: `tracing 0.1.45`, `tracing-subscriber 0.3.24`.

## Ubuntu build/runtime packages

The build links against ALSA, XCB, FreeType, xkbcommon and xkbcommon-x11, and
uses the XDG desktop portal for the folder picker.

Fresh Ubuntu 24.04 setup (with sudo):

```bash
sudo apt update
sudo apt install -y \
  build-essential pkg-config \
  libasound2-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb1-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libwayland-dev libfontconfig-dev libfreetype-dev \
  libgl1-mesa-dev libegl1-mesa-dev libvulkan1 mesa-vulkan-drivers \
  xdg-desktop-portal xdg-desktop-portal-gnome pipewire pipewire-pulse
```

- Runtime audio: `libasound2t64` + PipeWire/PulseAudio (`pipewire`,
  `pipewire-pulse`).
- Runtime folder picker: `xdg-desktop-portal` plus a backend
  (`xdg-desktop-portal-gnome` worked; `xdg-desktop-portal-gtk` is also present).
- `libasound2-dev` and `libxkbcommon-x11-dev` were missing on this machine.
  Since sudo was unavailable in this session, the two `.deb`s were extracted
  to `/tmp/opencode/sysroot` and the spike was built with
  `PKG_CONFIG_SYSROOT_DIR`, `PKG_CONFIG_PATH` and `LIBRARY_PATH` pointing at
  that temporary sysroot. These environment overrides are **not** part of the
  application and are not needed once the apt packages above are installed.
  `libudev-dev` was not linked by the resulting binary.

## Verification evidence

### 1. Minimal native GPUI window

- `spike/target/debug/aether_phase0_spike` built in debug mode and opened a
  native 1100x700 window on X11.
- GPUI selected the Vulkan adapter `Intel(R) Graphics (RPL-P)`; llvmpipe
  (software Vulkan) was also detected as a fallback.
- Screenshot capture showed the rendered dark-themed window with working text,
  button, local cover image and self-test results.
- One warning was logged: GPUI's default `.SystemUIFont` family has no exact
  match on this system (text still rendered through fallback). Phase 3 should
  choose an available font family or bundle/load a known font instead of
  relying on `.SystemUIFont`.

### 2. Native folder picker (`rfd`)

- Clicking the spike's "Open Songs Folder" button launched a native XDG portal
  GTK folder chooser titled "Choose music folder".
- Selecting `/tmp/opencode/phase0-media` returned it to the GPUI view
  (`PICKED: /tmp/opencode/phase0-media`).
- The standalone `spike/src/bin/picker.rs` returned
  `RESULT=Some("/tmp/opencode/phase0-media")`; Escape returned `RESULT=None`.
- The picker call was executed on the GPUI background executor so it did not
  block the UI thread.

### 3. Audio playback / decoding (`rodio` + `symphonia`)

- Generated test MP3 and FLAC files (and copies with embedded PNG artwork)
  decoded and played through the default PipeWire/ALSA output sink.
- Playback position advanced, and `try_seek(3s)` moved the position near 3s
  for both MP3 and FLAC.
- The user-provided real file
  `Laura Branigan - Self Control [128].mp3` (MP3, 240.85s) decoded, played,
  and seeked to 30s successfully. File was only opened for reading.
- Caveat found: `rodio::Decoder::total_duration()` returned `None` for that
  real MP3, while `lofty` reported 240.849s. The audio engine should treat
  decoder duration as optional and fall back to metadata duration.
- Only MP3 and FLAC were actually played in Phase 0. WAV/OGG/M4A/AAC and
  .webm are **not yet verified**; feature flags are configured for WAV/OGG/M4A/AAC
  via Symphonia, and .webm is not currently supported by these features.

### 4. Metadata and artwork (`lofty`)

- `lofty::read_from_path` read title, artist, album, duration and embedded
  pictures from MP3 and FLAC test files.
- Embedded PNG artwork was extracted from both MP3 and FLAC
  (`image/png`, 4859 bytes in the test fixtures).
- The real project MP3 returned title `Self Control`, artist
  `Laura Branigan`, album `Single - [ MyMihanmusic3.in ]`, duration 240.849s,
  no embedded pictures.

### 5. Local image rendering (`image` + GPUI)

- `image 0.25.10` decoded the 400x400 PNG cover.
- GPUI rendered a local image with `img(Arc<Path>)` in the spike window.
- This confirms local file paths can feed GPUI's image element directly.
- For embedded artwork bytes, Phase 1/3 can either write/load via an appropriate
  GPUI asset source (e.g. decoded `RenderImage`/`ImageSource`) or cache
  artwork into app-local storage; not yet decided, but local image display is
  proven.

## Files added in Phase 0

- `spike/Cargo.toml`, `spike/Cargo.lock`
- `spike/src/main.rs` — minimal GPUI window + metadata/audio/image self-test
- `spike/src/bin/picker.rs` — standalone rfd folder picker check
- `spike/src/bin/probe.rs` — arbitrary file metadata + playback probe
- `docs/phase0-compatibility.md` — this report
- `.gitignore` updated to ignore `/spike/target`

Root `Cargo.toml` / `src/main.rs` were left as the original minimal scaffold;
the full application has not been implemented.

## Known limitations / notes for Phase 1+

- Require Rust >= 1.95 for GPUI 0.3.0 (document in README).
- Pin/record the tested dependency versions from `spike/Cargo.lock` when
  creating the real application manifest.
- Use lofty duration as fallback because rodio may not report duration for
  some MP3s.
- Avoid `.SystemUIFont` or load/bundle a font explicitly.
- Test WAV, OGG, M4A, AAC with real files in Phase 4 before claiming support;
  treat `.webm` as unsupported unless a decoder is added and verified.
