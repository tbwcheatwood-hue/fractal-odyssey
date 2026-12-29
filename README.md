# FRACTAL ODYSSEY — Infinite Worlds

A standalone, Linux-first native desktop app for flying through real-time, GPU-raymarched 3D fractal worlds. Geometry is evaluated directly from fractal distance estimators in WGSL compute shaders. There are no pre-rendered backdrops, no mesh stand-ins, and no network requirement.

**Repository:** [github.com/tbwcheatwood-hue/fractal-odyssey](https://github.com/tbwcheatwood-hue/fractal-odyssey) · **Licence:** MIT · **Stack:** Rust 2021, `eframe`/`egui` 0.31, `wgpu` 24, WGSL

<img src="docs/screenshots/main-golden-cathedral.jpg" alt="FRACTAL ODYSSEY desktop window showing The Golden Cathedral, the Sculpt panel and the HUD" width="100%">

*The real application window (1440×900) on the reference machine: The Golden Cathedral, live HUD and Sculpt panel.*

## Feature highlights

- **Nine curated 3D worlds** — Golden Cathedral, Emerald Labyrinth, Obsidian Citadel, Sapphire Abyss, Celestial Gardens, Infinite Machinery, White Expanse, Dreamscape and Organic Worlds. Each has its own formula, palette, material, lighting, fog, camera and guided path.
- **Four 2D fractal scenes** — Mandelbrot, Julia, Burning Ship and Newton, with GPU iteration and emulated double-float (double-single) arithmetic in the 2D shaders.
- **Five ways to move** — Free Flight, Precision Dive, Orbit, Guided Exploration and Cinematic Flight. Flight, orbit, guided playback and mouse capture were tested with real X11 pointer/key events.
- **Sculpt and blend** — formula switch, bounded fractal/material/lighting parameters, A/B compare, Blend modal, Surprise Me with locks, 80-step undo/redo, bookmarks and favorites.
- **Cinematic timeline** — record flights at 20 Hz, edit keyframes, scrub/play/loop, detach with Free camera edit, save/replay journeys, and blend between world presets.
- **Capture Studio** — high-resolution tiled stills (512 px tiles by default, 64–8192 px), accumulation samples, SSAA, raw-RGBA H.264 video through FFmpeg with optional motion-blur sub-frames and hardware-encoder probing, and PNG frame sequences.
- **PNG scene metadata** — every still embeds a versioned `SceneDocument` in a PNG `tEXt` chunk (`fractal_odyssey_scene`). Drop an exported PNG (or scene JSON) back into the window to restore the world, camera and render state.
- **Data-driven worlds** — built-in presets live in versioned RON files under `assets/worlds/`; extra presets load from `~/.config/fractal-odyssey/worlds/` and can be reloaded from the UI.
- **Custom WGSL formulas** — enter a distance-estimator snippet in the Custom WGSL Formula window; it is wrapped in the standard template and validated with naga, returning structured line/column errors without touching the active pipeline.
- **Local-first AI Director** — LM Studio, Ollama or any OpenAI-compatible local server (including llama.cpp). Model discovery, optional API key and timeout, strict JSON scene patches clamped and applied atomically, undo, and optional VLM feedback with a downscaled viewport PNG.
- **Native desktop integration** — installer, app-menu entry, 256 px icon, desktop shortcut and gallery bundle. All rendering and persistence work offline.

<table>
<tr>
<td><img src="docs/screenshots/cinematic-timeline.jpg" alt="Cinematic timeline"></td>
<td><img src="docs/screenshots/capture-studio.jpg" alt="Capture Studio"></td>
<td><img src="docs/screenshots/ai-director.jpg" alt="AI Director"></td>
</tr>
<tr>
<td><b>Cinematic timeline</b> with recorded keyframes</td>
<td><b>Capture Studio</b> with tiled still / video export</td>
<td><b>Local AI Director</b> with safe error handling</td>
</tr>
</table>

More real framebuffer captures: [docs/screenshots](docs/screenshots) · [gallery](gallery).

## Quick start

Requirements: Linux with a Vulkan-capable GPU and driver, Rust/Cargo 1.81 or newer, a C compiler, and the usual `eframe` desktop build libraries (X11/Wayland client libraries, `libxkbcommon`, `libwayland-dev`, `libxcb`/`libX11` headers; on Debian/Ubuntu also `pkg-config`, `libgtk-3-dev`). Optional: **FFmpeg** on `PATH` for video export (or set `FRACTAL_FFMPEG`).

```bash
git clone https://github.com/tbwcheatwood-hue/fractal-odyssey.git
cd fractal-odyssey
cargo build --release
./launch.sh                 # or: ./target/release/fractal-odyssey
```

Inspect adapters and version:

```bash
./target/release/fractal-odyssey --list-gpus
./target/release/fractal-odyssey --version
```

### Install with a desktop shortcut

```bash
./packaging/install.sh               # default: ~/.local, no root
# custom prefix:
PREFIX=/some/prefix ./packaging/install.sh
# custom prefix plus desktop shortcut:
PREFIX=/some/prefix INSTALL_DESKTOP_SHORTCUT=1 ./packaging/install.sh
```

With the default `~/.local` prefix, the installer copies the binary, bundled gallery, icon, app-menu entry and an executable shortcut to `~/Desktop/fractal-odyssey.desktop` (honours `XDG_DESKTOP_DIR`, marks the file trusted via `gio` when available). If your desktop asks about untrusted launchers, choose **Allow Launching**. The installed binary finds its gallery via `../share/fractal-odyssey/gallery`.

| Item | Path under `$PREFIX` |
|---|---|
| Executable | `bin/fractal-odyssey` |
| Gallery stills | `share/fractal-odyssey/gallery/*.png` |
| Icon | `share/icons/hicolor/256x256/apps/fractal-odyssey.png` |
| App-menu launcher | `share/applications/fractal-odyssey.desktop` |
| Desktop shortcut (default install) | `~/Desktop/fractal-odyssey.desktop` |

### Refresh a source checkout and local install

```bash
./scripts/update_local.sh
```

This runs `git pull --ff-only`, builds the release binary and runs the installer. Network is needed only for the pull. The app itself stays fully offline. Settings → About shows the version, a release link and this command.

## Documentation

| Guide | What is inside |
|---|---|
| [Controls](docs/controls.md) | Flight, pointer capture, Orbit, Guided/Cinematic timeline, shortcuts, capture studio, 2D controls, drag-and-drop |
| [Shaders and rendering](docs/shaders.md) | WGSL module tree, CPU↔GPU uniform contract, formula limits, double-float 2D, progressive accumulation, post-FX, pipeline cache key, custom WGSL ABI |
| [AI Director](docs/ai-director.md) | Local endpoints, model discovery, strict JSON patches, VLM feedback, safety rules and limits |
| [AI Fractal Lab](docs/ai-lab.md) | Prompt-to-fractal workflow, offline gallery, batch mode, provenance, share files, crash recovery, evaluation and modal screenshots |
| [Architecture and CLI](docs/architecture.md) | Module tree (`src/state`, `src/ui`, `src/shaders`, `assets/worlds`), command bus, persistence, export pipeline, CLI/env reference, verification results, performance, licensing |
| [Third-party notes](THIRD_PARTY.md) | Dependency and font licences, research notes |

## Verification summary

- **Tests:** `cargo test` passes **109 tests** (71 unit + 38 integration in `tests/`), covering navigation/orbit math, preset morphing and RON worlds, `SceneDocument` storage and legacy migration, PNG metadata and tile partition math, local AI request/patch validation through a loopback mock server, and naga validation of every built-in 2D/3D shader plus broken custom WGSL. No GPU is needed.
- **Code quality gates:** `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo check --all-targets` all pass with 0 warnings. CI workflow: `.github/workflows/ci.yml`.
- **Acceptance tour (after the architecture upgrade):** the release `--qa-tour` ran on an isolated Xvfb display with exit 0: 16 screenshots, a preset-morph preview, a 24-key recording/replay, a still export (988 KB in 0.2 s), a rawvideo-piped MP4 (H.264 640×360 12 fps 24 frames) and the split UI with the new accumulation badge and timeline blend controls. Headless CLI PNGs now embed the full scene document and restore from drag-and-drop (metadata round trip unit-tested; drag-and-drop GUI not clicked by the tour).
- **Not yet exercised in a running window:** the Custom WGSL editor window and live custom rendering, VLM viewport capture, 8K tiled GPU stills, motion-blur sub-frames via Capture Studio, hardware encoder variants, and a loaded local AI model — see [Verification and limits](docs/architecture.md#verification-and-known-limits).
- **Hardware-input evidence:** mouse look, F2 pointer capture, Orbit drags/pans/zoom and Space playback were exercised with OS-level X11 events (XTest) on Xvfb; native Wayland locked-pointer capture and physical-device feel still need a human check.

## Project layout

```text
fractal-odyssey/
├── Cargo.toml / Cargo.lock
├── launch.sh                     # source-checkout launcher
├── packaging/                    # install.sh + .desktop entry template
├── assets/
│   ├── icon.png, fonts/          # app icon, OFL fonts
│   └── worlds/*.ron              # versioned built-in 3D and 2D presets
├── gallery/                      # bundled 13 PNG thumbnails
├── docs/                         # guides + real screenshots
├── scripts/optimize_media.sh     # optional WebP/history-cleanup helper
├── .github/workflows/            # ci.yml and release.yml
├── tests/                        # headless integration tests
└── src/
    ├── main.rs, lib.rs           # CLI entry + module map
    ├── commands.rs               # typed AppCommand / TimelineCommand bus
    ├── pipeline_contract.rs      # uniform/layout + pipeline cache key contract
    ├── state/                    # SceneDocument, camera, fractal, render, timeline, history, dispatch
    ├── shaders/                  # composable WGSL modules (3D, 2D, post, custom template)
    ├── ui/                       # HUD, panels, modals, timeline, gallery
    ├── gpu.rs, export.rs         # live renderer + independent tiled export worker
    ├── fractal.rs, worlds.rs     # CPU reference evaluators, data-driven worlds + morph
    ├── navigation.rs, storage.rs # camera/orbit/precision math, persistence
    ├── ai.rs                     # local LLM client, strict patch validation, VLM helpers
    ├── app.rs, tour.rs           # app state, QA acceptance tour
    └── model.rs                  # compatibility re-exports of state contracts
```

Detailed architecture, module ownership and data flow: [docs/architecture.md](docs/architecture.md).

## Command-line essentials

```text
fractal-odyssey                                   Launch the desktop app
fractal-odyssey --list-gpus                       List wgpu adapters and NVIDIA telemetry
fractal-odyssey --capture-world ID --out FILE.png [options]
fractal-odyssey --capture-2d ID --out FILE.png [options]
fractal-odyssey --capture-scene FILE.json --out FILE.png [options]
fractal-odyssey --gallery [--out-dir DIR] [--width N --height N --samples N --quality NAME]
fractal-odyssey --ui-shot FILE.png                Open the app, save one screenshot, exit
fractal-odyssey --qa-tour DIR                     Run the automated in-app acceptance tour
fractal-odyssey --version
```

Full options and environment variables: [docs/architecture.md#command-line-reference](docs/architecture.md#command-line-reference).

## Honest limitations

- "Infinite Worlds" describes recursive mathematical depth, not unlimited numeric precision. Finite step/sample budgets and float32 camera coordinates impose real limits; deep 2D zoom beyond float32 precision needs the remaining high/low centre fields (`GpuUniforms::build` currently supplies zero low parts) to be wired through the camera model.
- Collision avoidance, orbit picking and hover use distance-estimator marching and can miss thin geometry. Traced reflection is a single-bounce approximation, not path tracing.
- AI output is validated and clamped, never trusted. The geometry engine never needs a model. A full round-trip with a loaded local model is still a manual check; VLM image capture was not exercised in a live window during the refactor.
- Windows/macOS builds are not provided. Audio, gamepads, camera shake, telemetry/cloud sync and GPU timestamp queries are not implemented.

## Licence and research

Project code is MIT — see [LICENSE](LICENSE). Bundled fonts are SIL OFL 1.1 (`assets/fonts/*-OFL.txt`); dependency notes are in [THIRD_PARTY.md](THIRD_PARTY.md). FFmpeg is an external optional tool, not bundled. Research references (Mandelbulber2, Fracto, Sebastian Lague's ray-marching notes, Godot volumetric fog demo) are documented in [THIRD_PARTY.md](THIRD_PARTY.md); no code, shaders or assets were copied.
