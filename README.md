# FRACTAL ODYSSEY — Infinite Worlds

A standalone, Linux-first native desktop application for flying through real-time, GPU-raymarched 3D fractal worlds. Worlds are evaluated directly from fractal distance estimators in a WGSL compute shader — there are no pre-rendered backdrops, no triangle-mesh stand-ins, and no network requirement.

**Repository:** [github.com/tbwcheatwood-hue/fractal-odyssey](https://github.com/tbwcheatwood-hue/fractal-odyssey) · **Licence:** MIT

<img src="docs/screenshots/main-golden-cathedral.jpg" alt="FRACTAL ODYSSEY desktop window showing The Golden Cathedral, the Sculpt panel and the HUD" width="100%">

*The real application window (1440×900) on the reference machine: The Golden Cathedral, live HUD and the Sculpt panel.*

- **Platform:** Linux (X11 and Wayland; verified on both)
- **Stack:** Rust 2021, `eframe`/`egui` 0.31, `wgpu` 24 on Vulkan, WGSL compute raymarcher
- **Binary:** `target/release/fractal-odyssey` (one native executable, 15.3 MB on this build)
- **Offline:** all rendering, persistence, capture and gallery features work without a network. The optional AI Director only connects to a local HTTP endpoint that you configure.

---

## Quick start

### Build from source

Requirements:

- Linux with a Vulkan-capable GPU and driver (developed on NVIDIA Vulkan; Mesa RADV also appears in the adapter list)
- Rust and Cargo 1.81 or newer (built here with Rust 1.100.1)
- A C compiler and the usual desktop build dependencies for `eframe` on Linux (X11/Wayland client libraries, `libxkbcommon`, `libwayland-dev`, `libxcb`/`libX11` headers as needed by `winit`/`eframe`)
- Optional: **FFmpeg** with `libx264` on `PATH` for MP4 export. You can point to a specific binary with `FRACTAL_FFMPEG=/path/to/ffmpeg`. The app checks FFmpeg in Capture Studio and shows the detected version. FFmpeg is not bundled.
- Optional: native file dialogs use the desktop portal / GTK file chooser through `rfd`. If no dialog service is available, type the path directly into the Capture Studio output field.

```bash
git clone https://github.com/tbwcheatwood-hue/fractal-odyssey.git
cd fractal-odyssey
cargo build --release
./launch.sh                 # or: ./target/release/fractal-odyssey
```

`launch.sh` runs the release binary when present and falls back to the debug build. `cargo run --release` works too.

Inspect this machine's GPU order and FFmpeg availability:

```bash
./target/release/fractal-odyssey --list-gpus
./target/release/fractal-odyssey --version
```

### Install with the native launcher

```bash
./packaging/install.sh               # installs under ~/.local (no root)
# or choose a prefix:
PREFIX=/some/prefix ./packaging/install.sh
```

The installer copies:

| Item | Path under `$PREFIX` |
|---|---|
| Executable | `bin/fractal-odyssey` |
| Bundled Gallery stills | `share/fractal-odyssey/gallery/*.png` |
| Application icon | `share/icons/hicolor/256x256/apps/fractal-odyssey.png` |
| Desktop launcher | `share/applications/fractal-odyssey.desktop` |
| Desktop shortcut (default `~/.local` install only) | `~/Desktop/fractal-odyssey.desktop` |

The installed binary finds its bundled gallery relative to itself (`../share/fractal-odyssey/gallery`), so Gallery thumbnails and the 2D Gallery work from any working directory. The `.desktop` entry (`packaging/fractal-odyssey.desktop.in` with the binary path filled in) starts the app with no terminal window.

With the default `~/.local` prefix, the installer also places an executable shortcut at `~/Desktop/fractal-odyssey.desktop` (it honours `XDG_DESKTOP_DIR` and marks the file trusted through `gio` when available). A custom `PREFIX` leaves your desktop alone unless you set `INSTALL_DESKTOP_SHORTCUT=1`. On desktops that ask about untrusted launchers the first time, choose **Allow Launching**.

---

## The experience

The goal is a real first-person journey, not a slideshow: move through a world, watch the geometry re-form while you move, record the flight, replay it, and render high-sample stills and video from the same scene.

### The nine curated worlds

Every world is a genuine 3D fractal with its own formula, projection, palette, material, lighting, fog, camera and guided camera path. Each start camera was checked by a CPU ray test that must hit geometry inside the opening view.

| | | |
|:--:|:--:|:--:|
| <img src="gallery/golden-cathedral.png" alt="The Golden Cathedral"> | <img src="gallery/emerald-labyrinth.png" alt="Emerald Labyrinth"> | <img src="gallery/obsidian-citadel.png" alt="Obsidian Citadel"> |
| **The Golden Cathedral**<br>Mandelbox relief · Aurum palette<br>Carved golden colonnades and ornate recursive relief walls in warm metal, lit by radiant shafts through deep haze. | **Emerald Labyrinth**<br>Apollonian packing · Emerald palette<br>Brilliant emerald crystal caverns with sharp faceted shards, deep shadowed passages and glowing formations. | **Obsidian Citadel**<br>Menger Sponge · Obsidian Ember palette<br>Dark polished recursive megastructures with amber-red glowing details and a cinematic atmosphere. |
| <img src="gallery/sapphire-abyss.png" alt="The Sapphire Abyss"> | <img src="gallery/celestial-gardens.png" alt="Celestial Gardens"> | <img src="gallery/infinite-machinery.png" alt="Infinite Machinery"> |
| **The Sapphire Abyss**<br>Mandelbulb · Sapphire palette<br>Towering blue fractal cavities and coral-like formations suspended in deep mist. | **Celestial Gardens**<br>Hybrid (bulb ↔ box) · Celestial palette<br>Luminous, branching pastel/iridescent forms with soft volumetric light. | **Infinite Machinery**<br>KIFS kaleidoscope · Machinery palette<br>Intricate clockwork-like recursive clusters, brushed metal and cold blue light. |
| <img src="gallery/white-expanse.png" alt="The White Expanse"> | <img src="gallery/dreamscape.png" alt="Dreamscape"> | <img src="gallery/organic-tides.png" alt="Organic Worlds"> |
| **The White Expanse**<br>Apollonian packing · Ivory palette<br>Elegant ivory mathematical architecture, soft diffuse light, subtle shadow and minimalist composition. | **Dreamscape**<br>3D Julia · Dreamscape palette<br>Animated surreal structures with flowing violet/pink gradients, shifting symmetry and sparkling particles. | **Organic Worlds**<br>Organic rotating inversions · Organic Tides palette<br>Shell-like spirals, fern-like branches and coral-like growth generated from the formula. |

World IDs for CLI capture: `golden-cathedral`, `emerald-labyrinth`, `obsidian-citadel`, `sapphire-abyss`, `celestial-gardens`, `infinite-machinery`, `white-expanse`, `dreamscape`, `organic-tides` (display name **Organic Worlds**).

All images above are 1280×720, 24-sample Ultra captures produced by this app (`--gallery`); the files are the bundled Gallery thumbnails.

### 2D Fractal Gallery

Open from **More → 2D Fractal Gallery** or the button inside **Gallery**. Four complex-plane scenes use exact iteration on the GPU. Open one, drag to pan, use the wheel or Space/Ctrl to zoom, and press `R` to reset the view.

| | |
|:--:|:--:|
| <img src="gallery/2d-mandelbrot.png" alt="Mandelbrot set"> | <img src="gallery/2d-julia-2d.png" alt="Julia set"> |
| **Mandelbrot** — classic quadratic escape-time set, Aurum palette | **Julia** — quadratic Julia set with editable complex constant, Sapphire palette |
| <img src="gallery/2d-burning-ship.png" alt="Burning Ship"> | <img src="gallery/2d-newton.png" alt="Newton fractal"> |
| **Burning Ship** — absolute-value fold with quadratic iteration, Sunset palette | **Newton** — Newton iteration for z³ − 1 with Voronoi basins, Emerald palette |

2D zoom uses `f32`. Beyond about 2^11 detail becomes unreliable: the app shows a precision warning and `R` resets the view. Multi-precision / arbitrary-precision 2D is **not implemented**.

---

## Controls

Default bindings; flight keys can be rebound in **Settings → Key bindings**.

### Flight — Free Flight, Precision Dive, Orbit, and manual Cinematic

| Input | Action |
|---|---|
| `W` / `S` | Fly forward / back along the view direction |
| `A` / `D` | Strafe left / right |
| `Space` / `Ctrl` | Rise / sink |
| `Q` / `E` | Roll left / right |
| `Shift` (hold) | Boost (default ×3.5) |
| Mouse wheel | Adjust flight speed (clamped; shown in the HUD) |
| Mouse look | Right-drag looks around without capturing. Click the viewport or press `F2` to capture the pointer: the cursor is hidden and held in the viewport, and look follows relative mouse motion with no screen-edge limit. The hidden cursor is recentred automatically, so you can keep turning. Press `F2` or `Esc` to release; capture also releases if the window loses focus. |
| `R` | Return to the last marked safe position |
| `G` | Toggle ghost flight (bypass distance-estimator collision avoidance) |

Orbit mode uses pointer drags in the viewport: left-drag orbits the picked point of interest, right-drag pans, the wheel zooms; the Camera tab has target fields and **Reset orientation**. **Lock target (no pan)** is off by default so right-drag pan always works; tick it when you want the pivot fixed and pan disabled. Double-clicking the viewport picks a new target and keeps your current lock choice.

In **Guided Exploration**, `Space` or `Enter` plays/pauses the path and `Ctrl` changes speed. Any directional flight key (`W`/`A`/`S`/`D`) or roll key (`Q`/`E`) starts **manual takeover** into Free Flight and shows a toast; `Space`/`Ctrl` alone do not take over. The Guided bar keeps the path ready with Play/Pause, Rewind, speed and **Take control**.

### Interface shortcuts

| Key | Action |
|---|---|
| `F2` | Capture / release the mouse pointer (Free Flight, Precision Dive and manual Cinematic camera edit; refused in Orbit and Guided) |
| `H` | Hide all interface panels; press again or `Esc` to restore |
| `P` | Toggle Ambient Mode (fullscreen evolving drift; controls hidden) |
| `F11` | Toggle fullscreen |
| `Esc` | Close modal → exit Ambient → restore hidden UI → release pointer → leave fullscreen |
| `F12` | Save a PNG screenshot of the app framebuffer (including UI) to the exports folder |
| `Enter` | Finish flight recording; in Guided toggles playback; in Cinematic toggles timeline playback (when the timeline controls the camera) |
| `Space` | In Guided toggles playback; in Cinematic with the timeline in control toggles playback; in manual flight rises; in Ambient pauses/resumes drift |
| `Ctrl+Z` | Undo parameter edit |
| `Ctrl+Shift+Z` / `Ctrl+Y` | Redo |

Guided bar: `Pause/Play`, `Rewind`, speed slider, elapsed/total time, `Take control`. Timeline: Play/Pause, Restart, Loop, speed, scrub slider, per-channel key controls, **Free camera edit**, **Key camera here**, key update/delete, journey name + Save, and Reload guided path. The timeline is visible in Cinematic mode and while recording.

2D mode: drag to pan, wheel or `Space`/`Ctrl` to zoom, `R` resets the 2D view. Clicking **Worlds** opens the 3D world browser again; leaving 2D does not destroy your saved 3D working scene until you replace it.

---

## Feature guide

### Navigation modes

| Mode | What it does |
|---|---|
| **Free Flight** | Velocity-based 6-DOF flight with inertia, boost, roll, mouse look, optional distance-estimator collision avoidance and ghost flight. |
| **Precision Dive** | Free flight with extra collision avoidance and an automatic speed limit derived from the local distance estimate near the surface; shows the guard state and a recovery warning. `R` returns to the last safe position or the world start. |
| **Orbit** | Traces a feature under the viewport centre (distance-estimator ray), then orbits, pans and zooms around that point. Pan is enabled by default; the optional **Lock target (no pan)** checkbox keeps the pivot fixed. One-click **Reset orientation** returns to the front view without changing the lock. |
| **Guided Exploration** | Plays a smooth camera path through the world with palette/light/fog/fold animation. Speed, pause, rewind and manual takeover (directional or roll keys). Curated worlds ship their own guided paths. |
| **Cinematic Flight** | Records your actual flight into keyframes, or plays the timeline with easing, roll, FOV, focus, fractal, lighting and palette channels. |

Collision avoidance and orbit picking use the fractal distance estimator. Some distance estimators are only bounds or approximations, so thin geometry can be missed. This is not a mesh collision system. Ghost flight deliberately crosses surfaces.

### Fractal engine

Implemented as original CPU reference evaluations (`src/fractal.rs`) and matching WGSL shader code (`src/shader.wgsl`). The CPU evaluator is used for reference tests, hover/orbit picking and conservative distance probing; the GPU shader is used for all visible rendering.

| Formula | Family | Documented limits (validated and clamped) |
|---|---|---|
| Mandelbulb | 3D escape-time | power 2–16 · domain scale 0.6–2.5 · iterations 4–32 |
| Mandelbox | 3D folding | scale 1.3–3.5 · fold 0.5–1.5 · min radius 0.2–0.9 · iterations 4–24 |
| Menger Sponge | recursive carving | domain scale 0.6–2.0 · iterations 2–10 (higher is very slow) |
| Sierpinski | IFS tetrahedron | domain scale 0.6–2.0 · iterations 3–14 |
| KIFS / Kaleidoscopic | folding IFS | fold 1.5–3.0 · domain scale 0.6–2.0 · twist −2–2 · iterations 3–16 |
| 3D Julia | escape-time | power 2–16 · offset xyz −1.6–1.6 · iterations 4–32 |
| Apollonian | sphere inversion packing | fold (inversion scale) 0.8–1.5 · iterations 4–12 |
| Hybrid | bulb ↔ box blend | scale 1.5–3.0 · power 2–12 · blend 0–1 · iterations 3–14 |
| Organic | rotating inversions | fold 1.8–3.0 · twist −2–2 · iterations 4–16 |
| Mandelbrot 2D | 2D escape-time | iterations 32–512 · zoom 2^x, x −2–16 |
| Julia 2D | 2D escape-time | iterations 32–512 · offset xy −1.5–1.5 · zoom x −2–16 |
| Burning Ship 2D | 2D escape-time | iterations 32–512 · zoom x −2–16 |
| Newton 2D | 2D root finding | iterations 8–128 · zoom x −2–16 |

Global clamps apply to all formulas: power 2–16 · scale 0.5–4.0 · fold 0.05–3.0 · bailout 1.5–64 · offset −2–2 · rotation −180–180° · twist −2–2 · symmetry 0–12 · repeat −6–6 (values under 0.05 snap to 0) · blend 0–1 · distance-estimator scale 0.3–2.5 · iterations 2–32 (3D) / 8–512 (2D). Every numeric field passes finite checks (`NaN`/`inf` are replaced with safe defaults). The Inspector shows each formula's current limits under its parameter grid.

Sculpting tools in the Inspector:

- Switch formula instantly; shared parameters carry over and formula-specific values are clamped.
- **Sculpt/Formula** parameters: power, scale, fold, bailout, iterations, DE scale, twist, symmetry, repeat, rotation, offset, Julia constant, hybrid blend, 2D XY/zoom.
- Seed-controlled random generator with per-group locks (formula, power, scale, fold, color, lighting, camera), **Surprise Me**, and automatic camera framing. A new scene is validated before it replaces the working scene; failures leave the current scene intact.
- **A/B compare**: Store A, Store B, View A/B, Blend A/B.
- **Blend** modal: interpolate two compatible presets with a t-slider and preview; cross-formula blends are allowed but flagged **experimental**.
- History with undo/redo (80 entries, debounced while dragging); camera motion does not consume parameter history.
- **Import JSON / Export JSON**: portable versioned scene files (`schema_version`, `kind: "fractal-odyssey.scene"`, `scene`). Imported scenes are validated and clamped; invalid JSON shows a toast and changes nothing.
- Favorites: **★ Favorite** stores the scene + camera in the Gallery with a rendered thumbnail and custom world entry.

### Materials, lighting and color

- Material: metallic, roughness, reflectance, glass, emission color/strength, iridescence, procedural surface pattern (None, Veins, Brushed, Ceramic) and pattern scale.
- Lighting: directional key/fill/rim lights (azimuth, elevation, intensity, color), a point light (position, color, intensity, radius), ambient color/intensity, fog color/density/height/falloff, volumetric shaft strength, exposure, saturation, contrast, vignette, AO strength, shadow softness, bloom threshold/strength, reflection strength, film grain, flash limit.
- Shading: normals from the fractal distance estimator, soft and hard shadow path, ambient occlusion from distance-estimator sampling, Fresnel/env-style reflection term, optional traced reflection (one reflected ray march), volumetric fog/light-shaft marching, bloom, depth of field (focus distance + aperture), filmic tonemapping/grading, vignette and grain.
- Color modes: iteration, orbit trap, distance, position, bands, palette-driven; palette gradient editor with six control colors, 11 preset palettes (Aurum, Emerald, Obsidian Ember, Sapphire, Celestial, Machinery, Ivory, Dreamscape, Organic Tides, Rose Quartz, Solaris), animated palette offset.
- **Honesty note:** reflection is an optional single-bounce screen/raymarch approximation, not path tracing or global illumination. DoF and bloom are post-processes. The app does not claim physically exact light transport.

### Cinematics

- **Journey Recorder**: Start flight recording from the bottom bar or the Motion tab. Keys are sampled at 20 Hz while you fly, relative to the base scene, including camera pose and deltas for animated shape/material/light/fog/exposure channels. Stop with Enter or the stop button. The journey is saved to the project's **Journeys** list and installed on the timeline in Cinematic mode, paused at frame 0.
- **Timeline**: per-key editing of time, easing, position, orientation, roll, FOV, focus, power, scale, fold, twist, fog, exposure, key-light azimuth and palette offset. Scrub, play, pause, loop, change speed, add/replace/delete keys, detach with **Free camera edit** to fly and key a new pose, rename and save journeys. Playback reconstructs the camera and parameter sequence deterministically.
- **Journeys** modal: replay, loop toggle and delete saved flights.
- **Guided Exploration**: animated base path plus light/palette/fog/fold channel modulation; manual takeover on movement.
- **Ambient Mode** (`P`): hides all UI and drifts slowly through the current world (slow orbit and gentle vertical drift); preferences in Settings control auto-rotation and speed. `Esc` or `P` exits.
- **Capture Studio** (top toolbar **Capture**):
  - PNG still at 64–8192 px per side, 1–128 accumulation samples, SSAA 1×–3×, quality preset selecting the export quality profile, explicit wgpu export adapter, output path with Browse.
  - Video via FFmpeg: MP4 (H.264, `libx264`, CRF 16, `yuv420p`) at 1–60 fps, 1–120 s; timeline keys are rescaled to the chosen duration. Frame-sequence export writes numbered PNG frames into a directory.
  - Pause, resume, cancel, live progress bar, elapsed time and real output size. Still rendering is tiled internally in 512 px final tiles with progressive accumulation; export runs on an independent worker thread with its own wgpu device. Exports never block live navigation.
  - **FFmpeg** must be installed; Capture Studio shows the version string or a clear error. FFmpeg is external and not bundled.

### Gallery

- **Gallery** modal shows All worlds and My favorites, with rendered thumbnails, formula, tags, descriptions and an **Enter world** button. Curated thumbnails load from the bundled `gallery/` folder; custom favorites are rendered on a dedicated thumbnail worker and cached in the app data folder.
- **2D Fractal Gallery** lives inside Gallery and under More.
- **Favorite** in the Worlds sidebar saves the current scene + camera with a rendered thumbnail.

### Interface and accessibility

- Deep obsidian shell, muted violet/cyan accents, translucent cards, embedded Fraunces + Nunito Sans (OFL) typography.
- Top toolbar: brand, world preset, navigation mode, quality preset, Worlds, Inspector, Gallery, Capture, More menu (2D Fractal Gallery, Journeys, Blend Presets, AI Director, Settings & Key Bindings, Tutorial & Help, Hide Interface, Toggle Fullscreen) and Ambient. Left world browser (collapsed by default), central viewport, right Inspector tabs (Formula, Material, Lighting, Camera, Motion), bottom context bar.
- Minimal HUD: world name, mode, speed, FPS/frame time (optional), quality, render resolution, sample progress, precision/ghost warnings.
- **Settings**: mouse sensitivity, invert Y, flight speed, boost multiplier, inertia, ambient drift speed, collision avoidance, ghost flight, Show HUD, Show FPS, High contrast, Reduced motion (slower animation/ambient speed and shorter UI animation), Remove flashes (strict bloom-energy cap), Reduce bloom (sets Remove flashes), Camera shake shown **disabled** (not implemented), key bindings for 11 flight actions, export GPU adapter list with VRAM total hints.
- **Tutorial**: four pages (Welcome, Fly, Cinematic & Capture, Reference) shown on first run; reopen from More → Tutorial & Help. `Enter` advances, `Esc` closes.
- **Tutorial → Reference** lists shortcuts and the tested/experimental/not-implemented summary; **Settings** shows wgpu adapters with VRAM hints, FFmpeg status and editable key bindings.

### GPU, quality and performance

- Primary viewport runs on the egui-wgpu adapter (discrete GPUs are ranked first by `export::list_adapters`; on the reference machine adapter 0 is the RTX 5060 Ti, adapter 1 the RTX 3050). The primary viewport GPU is chosen automatically; there is **no primary-GPU dropdown** in this build.
- Export GPU is selectable in Capture Studio and Settings (wgpu adapter index from `--list-gpus`). Export uses its own device and worker thread. Adapter 0 was used for all verification; adapter 1 was not benchmarked. There is no automatic multi-GPU pooling, SLI or CUDA selection. A secondary GPU export is supported only by explicitly selecting another adapter index.
- Export adapter enumeration and export devices use only the primary wgpu backends (Vulkan on Linux, Metal on macOS, DX12 on Windows). On this machine `--list-gpus` reports **4 adapters**: RTX 5060 Ti, RTX 3050, AMD Radeon RADV integrated GPU and llvmpipe CPU Vulkan. OpenGL/EGL adapters are intentionally not offered: they lack compute / RGBA16F storage support for the export pipeline, and a Linux GL/EGL teardown panic in the exporter worker exit path is avoided.
- Live pipeline: a WGSL compute shader accumulates RGBA16F samples via ping-pong textures; a blit pass post-processes and presents inside the egui viewport. Progressive accumulation stops at the profile's sample target, resets when camera/parameters/size change or when the target changes, and uses a reduced moving variant (1 sample, lower resolution) while navigating. Adaptive resolution reacts to smoothed frame time while moving and recovers toward 1.0 when idle.
- Shader pipeline cache: requested when the device exposes `PIPELINE_CACHE`; falls back to normal compilation otherwise. On the verified egui device the feature was not enabled, so the cache path is inactive (no crash).
- Quality presets:

| Preset | Live scale | Samples (idle target) | Iterations | Max steps | Key features |
|---|---|---|---|---|---|
| Eco | 0.55 | 4 | 0.7×, cap 8 | 72 | No traced reflections/shadows; fast integrated-GPU profile |
| Balanced | 0.78 | 12 | 1.0×, cap 12 | 110 | Soft shadows, AO, fog, bloom; no traced reflection |
| Ultra | 0.90 | 32 | 1.15×, cap 16 | 150 | Adds one traced reflection bounce and deeper budgets |
| Cinematic | 1.0 | 96 | 1.3×, cap 20 | 200 | Highest budgets, 24 fog steps, 28 shadow steps, 80 reflection steps |

- HUD overlays report observed FPS and frame time, mode, speed, render resolution and sample progress. GPU timestamp queries are **not implemented**; the export/CLI timings and HUD frame times are the measured values. `nvidia-smi` telemetry is optional; when unavailable the app says so (as on the reference machine) and VRAM is shown only as adapter total hints.

### Optional AI Director (local only)

- **More → AI Director**. Providers:
  - LM Studio — default base `http://127.0.0.1:1234/v1`, OpenAI-compatible `/v1/chat/completions` and `/models`.
  - Ollama — default base `http://127.0.0.1:11434`, `/api/chat`.
- Plain HTTP to localhost/loopback only; HTTPS/remote endpoints are rejected by validation. The client is a small dependency-free HTTP/1.1 implementation with chunked decoding; no cloud service is required.
- Tasks: suggest a color palette, lighting arrangement, bounded fractal parameters, name + description, camera journey, or explain the mathematics.
- Safety/validation: every proposal is parsed as structured JSON, clamped and validated against the scene schema before preview. Invalid or out-of-budget proposals are rejected with a message. Nothing is applied until you press **Apply proposal**; **Discard** is always available; **Undo last AI change** restores the scene before the proposal. Journey proposals become timeline keyframes relative to the current camera (bounded duration/key count) and enter Cinematic playback.
- The engine never needs the AI to generate or render geometry. AI settings are not persisted.
- **What was verified here:** LM Studio was listening on `127.0.0.1:1234` but had no model loaded; the app surfaced the server's HTTP 400 error in the AI panel without crashing. Proposal parsing/clamping/journey validation are covered by unit tests. A full proposal round-trip with a loaded model was **not** verified on this machine.

---

## Screenshots from the running app

These are framebuffer captures from the real desktop application (`--qa-tour` and `--ui-shot`), not mock-ups. The world stills above are headless GPU captures of the same scenes and renderer used by Export.

| | |
|:--:|:--:|
| <img src="docs/screenshots/emerald-guided.jpg" alt="Guided mode in Emerald Labyrinth"> **Guided Exploration** in Emerald Labyrinth, with the guided bar and generated keys. | <img src="docs/screenshots/flight-sapphire.jpg" alt="Flying in The Sapphire Abyss"> **Flying forward** into The Sapphire Abyss using injected `W` key input. |
| <img src="docs/screenshots/edit-while-flying.jpg" alt="Power edited while flying"> **Editing while moving**: power 8.00 → 6.50 while the camera keeps flying; the blue geometry re-forms. | <img src="docs/screenshots/cinematic-timeline.jpg" alt="Cinematic timeline"> **Cinematic timeline** after recording and replaying a 21-keyframe flight in Dreamscape. |
| <img src="docs/screenshots/capture-studio.jpg" alt="Capture Studio video export"> **Capture Studio** after a verified 640×360, 12 fps, 2 s MP4 export (24 frames, 1.5 MB). | <img src="docs/screenshots/gallery.jpg" alt="Gallery"> **Gallery** with bundled thumbnails, tags and descriptions. |
| <img src="docs/screenshots/2d-gallery.jpg" alt="2D Fractal Gallery"> **2D Fractal Gallery** with all four complex-plane scenes. | <img src="docs/screenshots/mandelbrot.jpg" alt="Mandelbrot in 2D mode"> **Mandelbrot** opened as an explorable 2D scene. |
| <img src="docs/screenshots/tutorial.jpg" alt="Tutorial"> **Tutorial**, page 3: Cinematic & Capture. | <img src="docs/screenshots/ai-director.jpg" alt="AI Director"> **AI Director** showing a real LM Studio HTTP 400 (no model loaded) error, safely contained. |
| <img src="docs/screenshots/settings.jpg" alt="Settings"> **Settings**: navigation, accessibility, HUD and key bindings. | <img src="docs/screenshots/exported-still-960x540.png" alt="Exported still"> A real **exported still** (960×540, 12 samples) from Capture Studio. |
| <img src="docs/screenshots/mouse-captured.jpg" alt="Mouse captured in The Golden Cathedral"> **Mouse captured** with real X11 pointer events: the view turned, HUD shows “Mouse captured · F2 or Esc releases”. | <img src="docs/screenshots/orbit-mode.jpg" alt="Orbit mode in The Golden Cathedral"> **Orbit mode** after a real left-drag orbit, right-drag pan and wheel zoom; HUD shows the Orbit hint. |

Additional images: [main-emerald-labyrinth.jpg](docs/screenshots/main-emerald-labyrinth.jpg) · [exported still](docs/screenshots/exported-still-960x540.png) · [mouse captured](docs/screenshots/mouse-captured.jpg) · [orbit mode](docs/screenshots/orbit-mode.jpg). The tour's short MP4 is not committed; regenerate it with `--qa-tour DIR`.

---

## Tested vs experimental / unavailable

### Verified in this environment (Linux desktop, RTX 5060 Ti, Vulkan)

| Area | Evidence |
|---|---|
| Build and package | `cargo build --release` succeeds with **0 compiler warnings** (`cargo check --all-targets`); release binary 15.3 MB (15,254,176 bytes). `./packaging/install.sh` installed into `~/.local` (binary, 13 gallery PNGs, app-menu entry, 256 px icon and an executable `~/Desktop/fractal-odyssey.desktop` shortcut); the installed binary ran `--version`, `--list-gpus` and `--ui-shot` (1440×900 PNG, exit 0). The custom-prefix layout was also verified earlier. |
| Unit tests | `cargo test --lib`: **25 passed, 0 failed**, covering CPU reference distances for every 3D formula, 2D Mandelbrot/Newton memberships, shader/CPU bailout agreement, camera look-at round trip, orbit/precision guard, scene validation and JSON round trip, project persistence, quality profiles, curated world distinctness and start-camera ray hits, guided path framing, seeded random clamping and locks, blend behavior, AI validation and endpoint rejection, FFmpeg probe, export pause/cancel flags, uniform alignment. |
| Desktop launch | Native window opened and rendered via the Vulkan wgpu backend on X11/XWayland (`DISPLAY=:0`, `WAYLAND_DISPLAY` unset) and via native Wayland (`WAYLAND_DISPLAY=wayland-0`, `DISPLAY` unset; release binary `--ui-shot` produced a 1440×900 PNG and exited 0). Release `--qa-tour` on an isolated X11 display (Xvfb) passed all 16 screenshots, a 24-key recording/replay, still and MP4 export, with 0 app errors. |
| Mouse look (right-drag, X11/XWayland) | Real X11 pointer events (XTest button 3 + relative motion) delivered to a running debug window on an isolated Xvfb display: a 120×30 px right-drag turned yaw +10.20° and pitch −2.55° (exact 0.085°/px), camera position unchanged. After releasing the button, +100 px of free pointer motion did not turn the camera. |
| Pointer capture (X11/XWayland) | `F2` changed `XGrabPointer` status from 0 to 1 (app holds a confined grab), hid the pointer and recentred it at the viewport centre (523,474), with toast/HUD “Mouse captured · F2 or Esc releases”. +200 px of captured motion turned yaw +17.00° exactly, pitch 0, position unchanged; +400 px more crossed the recentre threshold, turned yaw +33.15° (expected 34.00°; two warp deltas skipped at Xvfb’s low frame rate) and kept the re-centred pointer inside the window; −60 px Y changed pitch +5.10°. `Esc` released the grab (status 1 → 0). `F2` in Orbit was refused (grab stayed 0, pointer stayed free). |
| Orbit dragging (X11/XWayland) | With real X11 input in Orbit mode: left-drag 180×36 px changed yaw −39.60° and pitch −7.92° (exact 0.22°/px) and moved the camera 0.0525 units; right-drag 80×20 px panned the camera 0.0106 units with yaw/pitch unchanged (pan works by default); +3 wheel notches moved the camera 0.0281 units with yaw/pitch unchanged. |
| Playback keys & guided takeover | With real X11 key events: `Space` in Guided Exploration paused the guided path (toast “Guided Exploration: pause…”, HUD stayed GUIDED, bar switched to Play) without triggering manual takeover; `Space` in Cinematic started timeline playback (0.80 s → 5.10 s with the Pause button showing). Guided takeover now responds only to directional/roll flight keys, not `Space`/`Ctrl`. |
| Camera autosave | After look/capture/Orbit flights, `project.json` → `last_scene.camera` contained the new yaw, pitch and position within the ~1.5 s autosave window, without pressing a save key. |
| Live GPU rendering | Application framebuffer screenshots show raymarched worlds, HUD (`samples 12/12`, `1047×851`) and adapter line `NVIDIA GeForce RTX 5060 Ti · Vulkan · 620.73.04`. |
| World switching | Tour loaded Golden Cathedral → Emerald Labyrinth → Sapphire Abyss → Dreamscape → White Expanse; screenshots show different geometry and palettes. |
| Flight | Tour injected held `W` through egui's input state for 58 frames: camera moved 0.902 units, speed 1.19 u/s. Keys/mouse-look logic is the same code path used by real events. |
| Edit while moving | Power changed 8.00 → 6.50 while the camera kept moving; screenshot shows the re-formed geometry and Sculpt value 6.50. |
| Guided mode | Guided playback with 6 keys; HUD/guided bar visible in the screenshot. |
| Bookmark / recovery | Safe position saved; camera moved +4/−2/+3 units; `R` handler `safe_return` restored the bookmark with error 0.00000. |
| 2D gallery | Modal shows all four scenes; Mandelbrot opened and rendered in 2D mode. |
| Recording / replay | 21-keyframe flight recorded in Dreamscape (1.10 s), saved to Journeys, installed on timeline, played back to 1.08 s with camera moving 0.967 units; timeline UI visible. |
| Still export | Capture Studio worker exported `/tmp/fo/tour2/tour_still.png` (966,968 bytes, 960×540 RGBA) reported in 0.1 s. |
| Video export | Capture Studio worker exported `tour_clip.mp4` (1,531,152 bytes) reported in 0.3 s; `ffprobe` confirms H.264, 640×360, 12/1 fps, 24 frames, 2.000 s. |
| Gallery | Bundled thumbnails loaded for all worlds; gallery screenshots show cards and descriptions. |
| AI offline/error path | Request to local LM Studio surfaced HTTP 400 ("No models loaded…") in the UI without crashing; unit tests cover URL construction, HTTPS rejection, palette clamping/rejection and bounded journey keys. |
| Settings / tutorial / adapters | Settings shows 4 wgpu adapters (Vulkan primary backends: RTX 5060 Ti, RTX 3050, AMD RADV iGPU, llvmpipe CPU), export device 0, FFmpeg ready; tutorial page renders correctly. |
| Persistence | Project saved with `last_world=white-expanse`, 1 journey and 6 timeline keys; the installed-layout tour and the source-checkout tour both reload/save `project.json`. |

### Implemented but not fully verified end-to-end

- Physical-device feel and physical mouse motion. Mouse look, pointer capture and Orbit dragging were exercised through OS-level X11 input events (XTest) on an isolated Xvfb display with software Vulkan, not with a physical mouse on the RTX desktop. The event handling is the real winit/X11 path, but pointer acceleration, DPI/multi-monitor layouts, other window managers and subjective feel were not checked by a human. Free-flight roll/boost and recording were exercised only by the in-app tour’s injected keys.
- Native Wayland pointer capture (`CursorGrab::Locked` with raw `pointer.motion()`): selected automatically when `WAYLAND_DISPLAY`/`WAYLAND_SOCKET` is set. Native Wayland launch and screenshot were verified, but live locked-pointer capture on Wayland was not input-tested.
- Release of the X11 pointer grab on window focus loss is implemented, but could not be triggered on Xvfb (no window manager to move focus) — confirm with Alt-Tab on a real desktop.
- Frame-sequence export (`Frames`) is implemented in the same export worker; it was not executed in the QA tour (stills and MP4 were).
- AI proposal generation/apply/undo with a loaded local model.
- Export on GPU adapter 1 (RTX 3050) or simultaneous primary/export use of two GPUs; only adapter 0 was used.
- Windows and macOS builds are not provided or validated. Wayland/X11 are the only tested display servers.

### Experimental / approximate

- Cross-formula blending and formula switching from arbitrary scenes: allowed, validated, and flagged **experimental** in Blend.
- Collision avoidance, hover targeting and orbit picking rely on distance-estimator marching and can miss thin detail or misjudge non-exact distance bounds.
- Traced reflection is a single-bounce approximation; DoF, bloom, grading and fog are approximations, not path tracing.
- Seeded random worlds and **Surprise Me** are bounded and validated but vary in aesthetic quality; they never replace the project with an invalid scene.

### Not implemented / unavailable in this build

- **Audio / ambient sound**: no sound playback or sound assets.
- **Gamepad support**: no gamepad handling.
- **Camera shake**: not implemented; the Settings checkbox is shown disabled.
- **Live GPU utilization / temperature / per-process VRAM**: `nvidia-smi` is not available on the reference machine; only adapter names and total VRAM hints are shown. No GPU timestamp queries.
- **Primary viewport GPU selector**: the primary adapter is automatic; only the export GPU is explicitly selectable.
- **Multi-precision 2D / gigapixel deep zoom**: float32 only, with a warning past ~2^11 zoom.
- **Path-traced global illumination / true path tracing** and **CUDA-based rendering**: not used or claimed.
- **Curated Sierpinski world**: the Sierpinski formula is implemented and selectable in the Inspector, but none of the nine curated worlds uses it.
- **PDF export**, bundled FFmpeg, automatic updates, telemetry, cloud sync, Windows/macOS builds.

---

## Measured performance

Reference machine: AMD Ryzen 7 9800X3D (Vulkan adapter description), 29 GiB RAM, NVIDIA GeForce RTX 5060 Ti 16 GB (Vulkan, driver 620.73.04), RTX 3050 6 GB also present, Linux Wayland desktop, Rust 1.100.1, FFmpeg 7.0.2. `nvidia-smi` unavailable.

| Measurement | Result | How it was observed |
|---|---|---|
| Live viewport, Balanced, 1440×900 window | **59–62 fps** (≈16–17 ms/frame) while idle and moving, HUD reported live resolution ≈1047×851 with 12/12 samples. Frame rate is vsync-limited near 60 Hz. | HUD values visible in framebuffer screenshots 01–06 of the QA tour. |
| Adaptive resolution | While moving the HUD reports 1/1 samples at the moving scale; idle returns to 12/12 at the full Balanced resolution. | Same screenshots (`samples 1/1` in flight vs `samples 12/12` idle). |
| GUI still export | 960×540, 12 samples: 1,046,453 bytes in **0.1 s** (worker note; includes PNG encode). | `tour.log`, QA tour stage 11. |
| GUI video export | 640×360, 12 fps, 2.0 s (24 frames), 6 samples, MP4: 1,533,199 bytes in **0.3 s** (worker note, includes FFmpeg encode). | `tour.log`; `ffprobe`: h264, 24 frames, 2.000 s. |
| Headless release stills, warmed | 1920×1080, 64 samples, Ultra, two runs each: Sapphire Abyss **1.06–1.10 s**, Golden Cathedral **0.81 s**. | `target/release/fractal-odyssey --capture-world … --width 1920 --height 1080 --samples 64 --quality ultra`. |
| Cold first capture | 1280×720 first headless run after launch: **3.11 s**; later runs drop to sub-second. Includes one-time GPU pipeline/shader warm-up on this machine. | Same CLI loop; first invocation. |
| Gallery batch (debug build) | 13 stills at 1280×720, 24 samples, Ultra: 4.56 s wall total; per world 0.16–0.44 s. | `time ./target/debug/fractal-odyssey --gallery --out-dir gallery …`. |
| Test suite | 25 tests, 0 failures, <0.01 s. | `cargo test --lib`. |

These numbers are what this machine reported on 2026-12-29. They are not a guarantee for other GPUs, resolutions or worlds. 1440p/4K live navigation and GPU 1 were not benchmarked; the quality presets and adaptive resolution exist for that tuning.

---

## Command-line reference

```
fractal-odyssey                                   Launch the desktop app
fractal-odyssey --list-gpus                       List wgpu adapters and NVIDIA telemetry
fractal-odyssey --capture-world ID --out FILE.png [options]
fractal-odyssey --capture-2d ID --out FILE.png [options]
fractal-odyssey --capture-scene FILE.json --out FILE.png [options]
fractal-odyssey --gallery [--out-dir DIR] [--width N --height N --samples N --quality NAME]
fractal-odyssey --ui-shot FILE.png                Open the desktop app, save one framebuffer screenshot, exit
fractal-odyssey --qa-tour DIR                     Run the automated in-app acceptance tour into DIR
fractal-odyssey --version
```

Capture options: `--out FILE.png` (PNG or JPEG), `--width N` (default 1280), `--height N` (default 720), `--samples N` (default 24), `--ss N` (supersampling 1–3, default 1), `--quality eco|balanced|ultra|cinematic` (default ultra), `--gpu INDEX` (default 0), `--time SECONDS` (animation time for stills; default 1.5 for animated worlds). Use `--out` before/after any option order.

`--capture-scene` expects the versioned scene JSON format exported by **Export JSON** (`schema_version`, `kind`, `scene`). Invalid scenes are clamped by the same validation as the UI.

Headless captures use a dedicated wgpu device (not the egui surface) and the same WGSL raymarcher and export renderer as Capture Studio.

### Environment variables

| Variable | Effect |
|---|---|
| `FRACTAL_ODYSSEY_HOME` | Override the app data folder (default `$XDG_DATA_HOME/fractal-odyssey` or `~/.local/share/fractal-odyssey`). |
| `FRACTAL_GALLERY_DIR` | Use a different bundled gallery folder (read-only thumbnails). |
| `FRACTAL_FFMPEG` | Path to the FFmpeg binary used for video export. |
| `FRACTAL_ODYSSEY_AUTOSHOT` | Same function as `--ui-shot FILE` (used internally by the flag). |
| `FRACTAL_ODYSSEY_TOUR` | Same function as `--qa-tour DIR`. |

### Data locations and persistence

- Project file: `$FRACTAL_ODYSSEY_HOME/project.json` (atomically replaced). Stores app settings, custom favorites, saved journeys, bookmarks, last world ID and the last working scene (including camera). Loaded and validated on every start; corrupt JSON is backed up/ignored with a notice and safe defaults are used. Invalid fields are clamped on load.
- Cached user thumbnails: `$FRACTAL_ODYSSEY_HOME/thumbnails/<world-id>.png`.
- Shader cache (when the device supports it): `$FRACTAL_ODYSSEY_HOME/pipeline.cache`.
- Export default folder: your `xdg-user-dir PICTURES` / `Fractal Odyssey` (falls back to `$FRACTAL_ODYSSEY_HOME/exports`). F12 screenshots go there too. Capture Studio remembers the last export directory in settings.
- Working scene edits and camera changes autosave after ~1.5 s of change; bookmarks, custom worlds, settings toggles and journeys save immediately.

---

## Automated acceptance tour (QA helper)

```bash
FRACTAL_ODYSSEY_HOME=/tmp/fo/home FRACTAL_GALLERY_DIR=$PWD/gallery \
  ./target/release/fractal-odyssey --qa-tour /tmp/fo/tour
```

This opens the real desktop app, drives it through the normal update loop, and closes when finished (~20 s). It uses the same operations the buttons call for world/switching, modes, parameters, bookmarks, recording, gallery, capture and modals, and injects held `W` keys into egui's input state to exercise flight input. It writes 16 full-window screenshots, `tour_still.png`, `tour_clip.mp4` and a `tour.log` to the given directory.

It is an internal diagnostic harness, not a gameplay mode, and is inert unless invoked. Its flight keys are injected at the egui input layer. Mouse look, pointer capture, Orbit dragging and playback keys were verified separately with OS-level X11 pointer/key events (XTest) on Xvfb — see the verification table above. Gamepad is not implemented; physical-device feel and Wayland capture still deserve a human check.

---

## Project layout

```
fractal-odyssey/
├── Cargo.toml / Cargo.lock
├── launch.sh                         # source-checkout launcher
├── packaging/
│   ├── fractal-odyssey.desktop.in    # native desktop entry template
│   └── install.sh                    # user-level installer
├── assets/
│   ├── icon.png                      # app icon (256×256)
│   └── fonts/                        # Fraunces, Nunito Sans + OFL licence texts
├── gallery/                          # 9 world + 4 2D bundled stills/thumbnails
├── docs/screenshots/                 # genuine app framebuffer screenshots (JPG/PNG)
├── src/
│   ├── main.rs                       # CLI + desktop entry point
│   ├── lib.rs                        # module map
│   ├── model.rs                      # versioned scene/project contracts, validation, keyframes, settings
│   ├── fractal.rs                    # CPU reference distance estimators and 2D iteration
│   ├── worlds.rs                     # palettes, nine worlds, 2D scenes, guided paths, random models
│   ├── navigation.rs                 # camera basis, orbit, precision guard, ambient pose, feature picking
│   ├── shader.wgsl                   # original WGSL compute raymarcher + post + blit
│   ├── gpu.rs                        # GPU uniforms, accumulation targets, egui-wgpu callback
│   ├── export.rs                     # device selection, tiled still/video/frames worker, FFmpeg bridge
│   ├── storage.rs                    # data dirs, project persistence, bundled gallery lookup
│   ├── ai.rs                         # local LM Studio / Ollama client and strict proposal validation
│   ├── app.rs / app_ops*.rs / app_runtime.rs   # state, input, navigation, timeline, capture jobs
│   ├── ui*.rs                        # egui interface: toolbar, viewport, panels, modals, tutorial, AI
│   └── tour.rs                       # automated in-app QA tour
├── LICENSE                           # MIT (project code)
├── THIRD_PARTY.md                    # dependency, font and research notes
└── README.md
```

Layer separation: rendering (`shader.wgsl`, `gpu.rs`, `export.rs`), fractal mathematics (`fractal.rs`), navigation (`navigation.rs`), scene parameters (`model.rs`), worlds (`worlds.rs`), animation/keyframes (`model.rs` timeline contracts + app runtime), interface (`ui*.rs`), persistence (`storage.rs`), optional AI (`ai.rs`). Shared contracts: `FormulaId`/`FractalParams`, `ScenePreset`, `CameraPose`, `Material`, `Lighting`, `RenderSettings`, `SceneAnimation`, `CameraKey`, `Journey`, `Bookmark`, `KeyBindings`, `AppSettings`, `Project`, `SceneFile`.

---

## Research, originality and licensing

Before implementation, the following open-source projects were studied for proven techniques and architecture. No source code, shaders, assets or interface layouts were copied into FRACTAL ODYSSEY; the shader and all application code are original.

| Project | Licence (as published) | What was learned / not copied |
|---|---|---|
| [Mandelbulber2](https://github.com/buddhi1980/mandelbulber2) | GPL-3.0 | Formula families, distance-estimator stepping concepts, material/lighting parameter organisation, camera path ideas. No GPL code was reused. |
| [Fracto](https://github.com/Jimver/fracto) | GPL-3.0 | Real-time interactive fractal navigation ideas and user experience concerns. No code reused. |
| [Sebastian Lague — Ray Marching](https://github.com/SebLague/Ray-Marching) | MIT | Distance-field raymarching, blending/cutting and volumetric stepping fundamentals. No code reused. |
| [Godot volumetric fog demo](https://github.com/godotengine/godot-demo-projects/tree/master/3d/volumetric_fog) | MIT | Atmosphere/fog design ideas only. The app is not built with Godot. |

Project code (`src/`, shaders, build scripts, packaging and documentation created for this project) is released under the **MIT License** — see [LICENSE](LICENSE). Bundled fonts are under the SIL Open Font License 1.1; their licence texts are in `assets/fonts/` (`Fraunces-OFL.txt`, `NunitoSans-OFL.txt`). Dependency licences are summarised in [THIRD_PARTY.md](THIRD_PARTY.md). FFmpeg is an external optional program you install; its licence obligations are yours to follow when distributing binaries that include it.

### Honest limitations

- "Infinite Worlds" describes the recursive depth of the mathematics, not unlimited numeric precision. Float32 geometry and finite step/sample budgets impose real limits; the app degrades with warnings, adaptive resolution and safe-return/reset controls.
- Procedural worlds differ in visual appeal; use Surprise Me, the Gallery favorites and the tunable parameters to find your own.
- The QA tour proves the wiring and rendering on one Linux + RTX 5060 Ti machine. Treat other GPUs, display servers and input devices as needing their own check.
