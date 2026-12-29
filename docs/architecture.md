# Architecture, CLI and verification

This guide describes the module layout after the architecture upgrade, how state and commands flow, how worlds/export/AI/persistence work, and what has been verified. For controls see [Controls](controls.md); for shader details see [Shaders](shaders.md); for AI see [AI Director](ai-director.md).

## Module map

```text
src/
├── main.rs                   CLI entry, headless capture/gallery, GUI launch
├── lib.rs                    Public module map
├── commands.rs               AppCommand + TimelineCommand (typed command bus)
├── pipeline_contract.rs      HDR format, tile/motion-blur limits, PipelineKey
├── app.rs                    FractalOdysseyApp state, construction, worker channels
├── model.rs                  Compatibility facade re-exporting state contracts
├── state/
│   ├── mod.rs                Domain modules + re-exports
│   ├── document.rs           SceneDocument (schema v2), ScenePreset, WorldPreset, Project, AppSettings, validation
│   ├── camera.rs             CameraPose, bookmarks
│   ├── fractal.rs            FormulaId, FractalParams, ColorMode, SurfacePattern, Material
│   ├── render.rs             Lighting, RenderSettings, QualityPreset/Profile, SceneAnimation
│   ├── timeline.rs           Easing, CameraKey, evaluate_keys, apply_evaluated, Journey
│   ├── history.rs            Bounded History<T> (80 entries) with top-entry coalescing
│   ├── dispatch.rs           Single dispatch(ctx, AppCommand) implementation
│   ├── scene.rs              Scene/world/history/bookmark/import-export/pointer handlers
│   ├── playback.rs           Modes, flight input, global keys, timeline, recording
│   └── runtime_glue.rs       Save/autosave, renderer stats, thumbnails, AI glue, capture jobs, update loop
├── ui/
│   ├── mod.rs                Theme, toolbar, viewport input, overlays, drop-file import
│   ├── hud.rs                HUD + accumulation badge
│   ├── timeline.rs           Cinematic timeline UI and blend target
│   ├── gallery.rs            Gallery and 2D gallery
│   ├── panels/               inspector.rs, formula_editor.rs (custom WGSL window)
│   └── modals/               settings.rs, capture.rs, ai_director.rs, tutorial.rs, extras.rs
├── shaders/                  Composable WGSL modules (see docs/shaders.md)
├── gpu.rs                    Uniforms, live renderer, in-memory pipeline cache, egui-wgpu callback
├── export.rs                 Independent tiled exporter, PNG metadata, FFmpeg bridge
├── fractal.rs                CPU reference DEs, double-float helpers
├── worlds.rs                 Palettes, RON world loading, user worlds, random worlds, morph, custom validation
├── navigation.rs             Camera basis, orbit, precision guard, ambient drift
├── storage.rs                Data dirs, project persistence, SceneDocument load/save + migration
├── ai.rs                     Local LLM HTTP client, strict JSON proposals, VLM helpers
└── tour.rs                   Automated in-app QA acceptance tour
assets/worlds/*.ron           Versioned built-in 3D/2D presets (embedded with include_str!)
tests/                        Headless integration tests
docs/                         Guides + screenshots
packaging/                    install.sh + .desktop template
scripts/optimize_media.sh     Optional WebP conversion + history-cleanup helper
.github/workflows/            ci.yml, release.yml
```

### Serialization boundary: SceneDocument vs transient app state

- **`SceneDocument`** (`state/document.rs`) is strictly serializable with `schema_version: u32` (current `SCENE_DOCUMENT_SCHEMA_VERSION = 2`): `scene: ScenePreset`, optional `preset_morph: PresetMorph`, optional `custom_formula: CustomFormulaRef`. It contains only plain data (no GPU handles, no pointer state) and survives JSON round trips. `validate()` clamps every nested value and drops empty morph/custom metadata.
- **`WorldPreset`** is serializable with `id`, `name`, `blurb`, `tags`, `scene`, guided path metadata, `custom`/`favorite` flags and thumbnail path. Built-in files wrap it in `WorldPresetFile { schema_version: 1, world }`; 2D files use `ScenePresetFile { schema_version: 1, scene }`.
- **`Project`** (`project.json`) stores app settings, custom worlds, journeys, bookmarks, last scene and last world id. Corrupt files are moved to a unique `project.corrupt-<timestamp>.json.bak` before a save can replace them; valid saves keep a rotating `project.json.bak`; invalid fields are clamped.
- Transient input/UI state (pointer capture, recenter warp flag, typing, fullscreen, UI hidden, open modal, gallery workers) lives directly in `FractalOdysseyApp` and is never persisted. There is no separate mirrored runtime shadow; settings and scene edits made in the UI are dispatched through `AppCommand` where they affect history, validation or dirty state.
- **Storage** (`storage.rs`): `parse_scene_document`, `scene_document_to_json`, `load_scene_document`, `save_scene_document`; forward migration accepts current `SceneDocument`, the legacy `SceneFile` wrapper (`kind: "fractal-odyssey.scene"`), unwrapped `{ "scene": ... }` and a bare legacy `ScenePreset` (schema v1). Scene import/export and drag-and-drop use this path.

### Command bus

UI actions are expressed as typed values in `src/commands.rs` and routed through one method:

```rust
FractalOdysseyApp::dispatch(&mut self, ctx: &egui::Context, cmd: AppCommand)
```

implemented in `state/dispatch.rs` with an exhaustive match over every variant. `TimelineCommand` covers play/pause, restart, time/scrub/speed/loop, key select/capture/update/delete, journeys, recording start/stop, reset path and `SetMorphTarget`.

`AppCommand` covers history (`Undo`, `Redo`), navigation/camera (`SetMode`, `LookDelta`, `SetCamera`, `ResetCamera`, `Reset2DView`, bookmarks, `MarkSafePosition`, `ToggleGhostFlight`), worlds/presets (`LoadWorld`, `LoadScene`, `Preview2DScene`, `ResetWorld`, `SetQuality`, `SurpriseMe`, `SaveFavorite`, `DeleteCustomWorld`, `SetPresetMorph`, `ClearPresetMorph`), parameters/settings (`SetFormula`, `SetFractal`, `SetMaterial`, `SetLighting`, `SetRender`, `SetSceneAnimation`, `SetPalette`, `SetPaletteOffset`, `SetSettings`), timeline (`SetManualEdit`, `ReplaceSelectedKey`, plus playback/scrub/loop/keys/journeys/recording/morph), and AI/custom patches (`ApplyScenePatch`, `AiUndo`, `SetCustomFormula`, `ClearCustomFormula`).

- World loads, mode/quality/formula changes, Surprise Me, favorites, bookmarks, resets, undo/redo, AI apply/undo, guided takeover, journey/timeline actions, morph controls, inspector/settings/camera/animation edits, orbit/zoom/camera-pose changes and custom-formula apply are wired through `dispatch`.
- Continuous slider edits update their panel immediately and dispatch one command after the widget pass, so validation, dirty state and the 650 ms debounced history path (`record_before_action` / `push_history_now`) stay centralized while drags remain smooth.
- A few dialog-driven flows (native Import/Export dialogs, transient Blend preview, Capture "Start export", AI proposal application) call their existing state methods directly because they are either modal preview or file-dialog driven.
- `ApplyScenePatch` validates the scene, pushes one history entry, installs it and shows the summary toast. `SetPresetMorph` looks up both worlds, calls `worlds::interpolate_presets`, applies the result atomically and records `preset_morph`; `ClearPresetMorph` clears it.
- `History<T>` is bounded to 80 snapshots, trims old entries, drops redo branches on new records, ignores duplicate tops and supports `coalesce_top` for slider drags. Camera motion does not consume parameter history because history compares `ScenePreset::content_view()` (camera excluded).

## Data-driven worlds

- The nine curated 3D worlds and four 2D scenes are extracted to `assets/worlds/*.ron` with an explicit version envelope and embedded via `include_str!` (`OnceLock` cache). Built-in visuals and guided paths are unchanged from the original hardcoded data; `curated_worlds()` and `gallery_2d_scenes()` keep their signatures and tests.
- **User presets:** `worlds::user_worlds_dir()` returns `$FRACTAL_ODYSSEY_WORLDS_DIR`, else `$XDG_CONFIG_HOME/fractal-odyssey/worlds`, else `~/.config/fractal-odyssey/worlds`. `load_user_worlds_from(dir)` returns `(valid_worlds, readable_errors)`, marks worlds `custom = true`, validates each file and never lets one bad file break the others. Missing folders are not errors. `load_user_worlds()` / `reload_user_worlds()` / `user_world_errors()` provide cached loading and manual hot reload; `all_worlds()` merges built-ins with user worlds (same id overrides the built-in in the merged list). The More menu has a **Reload User Worlds** action; the loading/reload functions are unit-tested, while clicking the menu action in a running window has not been exercised.
- **Preset morph:** `worlds::interpolate_presets(a, b, t) -> WorldPreset` is pure. It interpolates fractal params, material, six-colour palette, palette offset, every lighting field, camera pose (shortest-arc angles), render settings, animation and guided paths; discrete choices switch at `t = 0.5`; cross-formula morphs mark the scene experimental; endpoints reproduce the exact source scene look. Non-finite `t` falls back to 0. The result is validated and clamped.
- **Custom formulas:** `worlds::validate_custom_formula(name, source)` wraps via `shaders::wrap_custom_formula`, validates with `shaders::validate_wgsl` (naga 24 parse + validation), maps diagnostic lines back to the user snippet and returns `ValidatedCustomFormula { name, wrapped_source, hash }` or `Vec<CustomFormulaError { line, column, message }>`. Empty snippets are rejected without calling naga. The editor window stores the validated wrapped source via `SetCustomFormula`; `state/runtime_glue.rs` mirrors `SceneDocument.custom_formula` into `LiveRenderer::set_custom_formula` and resets accumulation when the source hash changes. The editor window itself was not opened by the automated tour.

## Export pipeline and PNG metadata

- **Tiled stills:** `ExportRenderer::render_image` splits the final image with `tile_rects(width, height, tile_size)` (row-major `[x, y, w, h]`, edge tiles clipped, default 512 px, clamped 64–2048 and by the GPU texture/SSAA limits). Each tile is its own short compute submission with per-tile accumulation and progress; export reports `tile_index`, `tile_total`, `tile_size`, `fraction` and checks cancellation between tiles and samples. **Still export does not yet run an 8K GPU test**; tile math is unit-tested (including the 8192×4320 → 16×9 partition).
- **PNG scene metadata:** still export calls `write_png_with_scene(path, image, doc)` which writes a `tEXt` chunk with keyword `fractal_odyssey_scene` and ASCII-escaped JSON (non-ASCII as `\uXXXX`, so the Latin-1 chunk round-trips UTF-8). `read_scene_document_from_png(path)` reads tEXt/zTXt/iTXt metadata, migrates legacy formats via storage and returns readable errors for missing/corrupt metadata. `write_png` keeps its old signature for callers that do not have a scene. Tests cover Unicode names, pixel preservation, plain PNGs and corrupt chunks. CLI PNG stills in `main.rs` call `write_png_with_scene` too (verified: a headless Golden Cathedral PNG contains schema 2, name, formula and camera yaw); JPEG stills use `write_png` without metadata because JPEG has no PNG text chunk.
- **Video:** `ExportRequest::Video` streams raw RGBA frames to FFmpeg stdin (`-f rawvideo -pix_fmt rgba ... -f h264` output pipeline, `yuv420p`). Encoder preference is probed with a two-frame smoke test in order `h264_nvenc` → `h264_vaapi` → `h264_videotoolbox` → `libx264`, cached per FFmpeg binary, with a retry on `libx264` if a hardware encoder fails. Optional temporal jitter sub-frames are configured through `ExportControl::set_motion_blur_subframes(n)` (1–16, half-frame shutter, rounded average; default 1) and reported in `ExportProgress`. `Frames` remains the opt-in PNG sequence fallback.
- Export runs on an independent worker thread/device with pause/resume/cancel. Existing `ExportRequest` variants and public helper signatures stayed compatible.

## AI and UI

- The AI Director moved from LM Studio/Ollama-only proposals to a local-first client with OpenAI-compatible + native Ollama endpoints, optional Bearer key, clamped timeout, strict JSON scene patches, atomic apply/undo, and VLM payload helpers with viewport screenshot interception. Details in [AI Director](ai-director.md).
- The UI was split from six numbered files into `src/ui/{mod,hud,timeline,gallery}.rs`, `panels/` and `modals/`. New UI surfaces: accumulation badge, custom WGSL window, morph controls and timeline blend target, AI URL/model/API-key/timeout/VLM controls, tiled-export summary/progress/cancel, drag-and-drop PNG/JSON scene import, Reload User Worlds. New windows/controls were compiled and review-checked but not all visually exercised in a running GUI after the split.

## Persistence and data locations

- Project file: `$FRACTAL_ODYSSEY_HOME/project.json` (atomic replace via a unique temporary file + fsync; rotating `project.json.bak`; corrupt files preserved as `project.corrupt-<timestamp>.json.bak` before replacement). Loaded/validated on every start.
- Cached user thumbnails: `$FRACTAL_ODYSSEY_HOME/thumbnails/<world-id>.png` (decoded off the UI thread).
- Shader pipelines are cached in memory for the running session only. Persisted `pipeline.cache` bytes are not loaded or written (the unsafe pipeline-cache API is not fed user-writable files).
- Export default folder: `xdg-user-dir PICTURES`/`Fractal Odyssey`, fallback `$FRACTAL_ODYSSEY_HOME/exports`. F12 screenshots go there; Capture Studio remembers the last export directory.
- Working scene edits and camera changes autosave after ~1.5 s of change on a coalescing background save worker; closing the app flushes the latest snapshot. While a modal is open during recording/blend, autosave pauses as before.
- World edits, scene JSON via Import/Export, and PNG metadata use `SceneDocument`; old scene JSON files import through automatic forward migration.

### Environment variables

| Variable | Effect |
|---|---|
| `FRACTAL_ODYSSEY_HOME` | Override the app data folder (default `$XDG_DATA_HOME/fractal-odyssey` or `~/.local/share/fractal-odyssey`). |
| `FRACTAL_GALLERY_DIR` | Use a different bundled gallery folder (read-only thumbnails). |
| `FRACTAL_FFMPEG` | Path to the FFmpeg binary used for video export. |
| `FRACTAL_ODYSSEY_WORLDS_DIR` | Override the user-world preset folder (default `$XDG_CONFIG_HOME/fractal-odyssey/worlds`). |
| `FRACTAL_ODYSSEY_AUTOSHOT` | Same function as `--ui-shot FILE` (used internally by the flag). |
| `FRACTAL_ODYSSEY_TOUR` | Same function as `--qa-tour DIR`. |

## Command-line reference

```text
fractal-odyssey                                   Launch the desktop app
fractal-odyssey --list-gpus                       List wgpu adapters and NVIDIA telemetry
fractal-odyssey --capture-world ID --out FILE.png [options]
fractal-odyssey --capture-2d ID --out FILE.png [options]
fractal-odyssey --capture-scene FILE.json --out FILE.png [options]
fractal-odyssey --gallery [--out-dir DIR] [--width N --height N --samples N --quality NAME]
fractal-odyssey --ui-shot FILE.png                Open the app, save one framebuffer screenshot, exit
fractal-odyssey --qa-tour DIR                     Run the automated in-app acceptance tour into DIR
fractal-odyssey --version
fractal-odyssey --help
```

Capture options: `--out FILE.png` (PNG or JPEG stills), `--width N` (default 1280), `--height N` (default 720), `--samples N` (default 24), `--ss N` (supersampling 1–3, default 1), `--quality eco|balanced|ultra|cinematic` (default ultra), `--gpu INDEX` (default 0), `--time SECONDS` (animation time for stills; default 1.5 for animated worlds).

- `--capture-world` IDs: `golden-cathedral`, `emerald-labyrinth`, `obsidian-citadel`, `sapphire-abyss`, `celestial-gardens`, `infinite-machinery`, `white-expanse`, `dreamscape`, `organic-tides`.
- `--capture-2d` IDs: `mandelbrot`, `julia-2d`, `burning-ship`, `newton`.
- `--capture-scene` accepts scene JSON (`SceneDocument`, legacy `SceneFile` or bare `ScenePreset`); invalid scenes are clamped by the same validation as the UI.
- Headless captures use a dedicated wgpu device and the same WGSL raymarcher/export renderer as Capture Studio. `--list-gpus` reports adapters in export order (primary backends only: RTX 5060 Ti, RTX 3050, AMD RADV iGPU, llvmpipe CPU Vulkan on the reference machine).

## Tests, QA tour and CI

- **Unit tests:** `cargo test --lib` — 71 tests covering CPU reference distances for every 3D formula, 2D Mandelbrot/Newton memberships, shader/CPU bailout agreement, double-float precision vs f64, camera look-at/orbit/pole/precision edge cases, naga validation of every composed 2D/3D shader + full `SHADER_SRC` + broken custom snippets, scene validation and JSON round trip, quality profiles, curated world distinctness and start-camera ray hits, RON world round trips + user-world loading, preset morphs, seeded random locks, blends, AI validation/URLs/vision/HTTP-header helpers, FFmpeg probing/encoder parsing/rawvideo arguments/real MP4 encode, PNG metadata encode/decode, tile partition math, export pause/cancel/tile/motion-blur control flags, uniform alignment, storage migration, and history coalescing.
- **Integration tests (`tests/`):** 38 tests across `ai_local.rs` (8, loopback mock HTTP server: strict scene patches, malformed rejection, API key header, model discovery, loopback-only, VLM payloads), `export_png_tiles.rs` (6, tile math, PNG round trip, corrupt/missing metadata, export control clamping, encoder preference), `shader_validation.rs` (5, all 13 built-in formulas, quality tiers, full shader, custom snippets), `worlds_and_morph.rs` (5, RON built-ins, morphs, user worlds, custom validation), `storage_documents.rs` (6, SceneDocument round trip, legacy migration, invalid input, validation, history) and `navigation_math.rs` (8, camera basis/poles/look-at, angle wrap, rays, orbit/pan/zoom, precision guard, ambient/easing).
- **CI** (`.github/workflows/ci.yml`): Ubuntu, Rust stable, Linux desktop build deps, then `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- **Release** (`.github/workflows/release.yml`): tag `v*` or manual dispatch builds release, stages a Linux tarball with binary, gallery, assets (icon/fonts/worlds), packaging installer + desktop template, docs and licences, and uploads it to the GitHub Release.
- **QA tour:** `FRACTAL_ODYSSEY_HOME=/tmp/fo/home FRACTAL_GALLERY_DIR=$PWD/gallery ./target/release/fractal-odyssey --qa-tour /tmp/fo/tour` opens the real desktop app, drives normal update-loop operations (worlds, modes, parameters, bookmarks, recording, gallery, capture, modals), injects `W` keys at the egui input layer (plus a morph preview between Golden Cathedral and Emerald Labyrinth) and writes 16 screenshots, `tour_still.png`, `tour_clip.mp4` and `tour.log` (~20 s on a GPU). It is inert unless invoked.
- **Media helper:** `scripts/optimize_media.sh` documents/optionally converts `docs/screenshots/` and `gallery/` to WebP with `cwebp` or ImageMagick, writing to a separate folder by default; in-place conversion requires an explicit flag. It prints optional `git filter-repo` history-cleanup steps and never runs destructive git commands.

## Verification and known limits

### Verified before the architecture wave (reference machine: Linux, RTX 5060 Ti, Vulkan)

| Area | Evidence |
|---|---|
| Build and package | Release build succeeded with **0 code warnings**; pre-wave binary 15.3 MB (15,254,176 bytes); Wave 4 release binary 16,485,872 bytes (16.5 MB). `./packaging/install.sh` installed binary, 13 gallery PNGs, menu entry, icon and executable `~/Desktop/fractal-odyssey.desktop` into `~/.local`; installed binary ran `--version`, `--list-gpus`, `--ui-shot` (1440×900 PNG, exit 0). |
| Desktop launch | Native window on X11/XWayland (`DISPLAY=:0`) and native Wayland (release `--ui-shot`, exit 0). Release `--qa-tour` on isolated Xvfb passed all 16 screenshots, recording/replay, still and MP4 export with 0 app errors. |
| Mouse look (X11) | Real XTest button-3 drag 120×30 px → yaw +10.20°, pitch −2.55° (exact 0.085°/px), position unchanged; +100 px free pointer motion after release did not turn. |
| Pointer capture (X11) | F2 changed `XGrabPointer` status 0→1, hid and recentred pointer at (523,474); +200 px → yaw +17.00° exactly; +400 px more → yaw +33.15° (expected 34.00°; two warp deltas skipped at low Xvfb FPS), pointer stayed inside window; −60 px Y → pitch +5.10°; Esc released grab 1→0; F2 refused in Orbit. Native Wayland lock not input-tested. |
| Orbit dragging (X11) | Left-drag 180×36 px → yaw −39.60°, pitch −7.92°, camera moved 0.0525; right-drag 80×20 px panned 0.0106 with rotation unchanged; +3 wheel notches moved 0.0281 with rotation unchanged. |
| Playback keys | Real X11 `Space` paused Guided (HUD stayed GUIDED, bar switched to Play, no takeover); `Space` started Cinematic (0.80 s → 5.10 s); Guided takeover ignores Space/Ctrl. |
| Autosave / persistence | After look/capture/Orbit flights `project.json → last_scene.camera` updated within ~1.5 s. Project saved with `last_world=white-expanse`, 1 journey, 6 keys; installed and source tours reload/save `project.json`. |
| Live rendering / worlds | Framebuffer captures showed raymarched worlds, HUD (`samples 12/12`, `1047×851`) and RTX 5060 Ti Vulkan adapter; tour switched Golden Cathedral → Emerald Labyrinth → Sapphire Abyss → Dreamscape → White Expanse. Guided playback, 2D gallery/Mandelbrot, edit-while-flying (power 8.00→6.50), bookmark recovery (`safe_return` error 0.00000), recording/replay (21 keys, 0.967 units) all captured. |
| Export | Worker still 960×540 12 samples (~1.0 MB, 0.1 s); video 640×360 12 fps 2 s (24 frames, ~1.5 MB, 0.3 s), `ffprobe` H.264 24 frames 2.000 s. Headless warmed 1920×1080 Ultra 64 samples: Sapphire Abyss 1.06–1.10 s, Golden Cathedral 0.81 s; cold first capture 3.11 s. |
| Gallery / adapters | All thumbnails loaded; Settings showed 4 primary-backend adapters (RTX 5060 Ti, RTX 3050, AMD RADV iGPU, llvmpipe CPU), export device 0, FFmpeg ready. |
| AI error path | LM Studio at `127.0.0.1:1234` with no model loaded surfaced HTTP 400 ("No models loaded…") in the panel without crashing. |

### Verified after the architecture upgrade (Wave 4)

- **Build quality:** `cargo check --all-targets` (0 warnings), `cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings` all pass.
- **Tests:** `cargo test` passes **109 tests** — 71 unit tests and 38 integration tests in `tests/` (AI local/mock server, export PNG metadata and tile math, shader validation via naga, worlds/morph/RON, storage/legacy migration, navigation math).
- **GUI acceptance tour (release, isolated Xvfb 1440×900, Lavapipe):** `--qa-tour` exited 0 with 16 screenshots, a still, an MP4 and a log. The log shows the new preset-morph preview (`golden-cathedral -> emerald-labyrinth t=0.50 formula=Apollonian experimental=true`), 24-key recording/replay, still export (988.3 KB in 0.2 s), video export (1.4 MB in 0.3 s; `ffprobe`: H.264, 640×360, 12 fps, 24 frames), settings adapters=4 and no application errors. Captured frames show the split UI with the new ACCUMULATION badge and timeline Blend target controls.
- **Headless CLI stills:** `--capture-world golden-cathedral --out …png` produced a PNG with a `fractal_odyssey_scene` `tEXt` chunk containing schema 2, name `The Golden Cathedral`, formula `mandelbox` and camera yaw −30.0. `--capture-2d mandelbrot` rendered and saved both PNG and JPG. JPEG output had been broken before Wave 4 (the `image` crate lacked the `jpeg` feature); fixed by enabling `jpeg` and converting RGBA to RGB for JPEG.
- **Wave 4 fixes:** `navigation::ambient_pose` sanitizes non-finite time/speed and base pose; `storage::parse_scene_document` rejects arrays, empty objects and objects with no scene fields; CLI stills embed `SceneDocument`; custom formulas are mirrored into the live renderer (accumulation resets on hash change); legacy `src/shader.wgsl` and the numbered `app_*`/`ui_*` files are removed; all formatting and clippy findings are resolved.
- **FFmpeg:** module tests cover rawvideo argument construction, encoder-preference parsing, a real small MP4 encode and encoder probing. The tour's Capture Studio MP4 used the raw-RGBA stdin pipeline; the specific hardware encoder chosen on a given machine is auto-probed.
- **Docs and CI:** README is an 11.8 KB landing page with detailed guides in `docs/`; CI (fmt, clippy, test) and tagged-release workflows parse as valid YAML; `scripts/optimize_media.sh` was tested with `--help`, dry run and a conversion to a temporary output directory. No source was committed or pushed during the waves.

### Not fully verified end-to-end

- In a running window: opening the Custom WGSL editor and rendering a custom snippet live (validation, wrapping and renderer wiring are tested/reviewed, but the tour does not open this window); drag-and-drop PNG/JSON import; VLM viewport screenshot capture; the **Reload User Worlds** menu action; motion-blur sub-frames via Capture Studio (default is 1; backend API and FFmpeg pipeline are tested); 8K tiled GPU stills (tile math and the default tiled worker still are verified, but no 8K image was rendered); individual NVENC/VAAPI/VideoToolbox encoder paths; AI proposal round-trip with a loaded local model and API-key-protected endpoints (mock-server tests only).
- 2D deep zoom stores the complex-plane centre as a double-float (`CameraPose.position` + `position_lo`, passed through `u.misc.xy`) and 2D pan/zoom maintains both parts; the shader, uniform builder and CPU reference are unit-tested past f32 precision.
- Physical-device feel, pointer acceleration/DPI/multi-monitor/WM behaviour, native Wayland locked-pointer capture, focus-loss grab release (no window manager on Xvfb), free-flight roll/boost via physical keys (the tour injects keys at the egui layer), export on GPU adapter 1, Windows/macOS builds.
- AgX tone mapping and chromatic aberration requested in the brief are not implemented; post-processing currently covers ACES tone mapping, bloom, DoF, grain, vignette and grading.

### Experimental / approximate and unavailable

- Experimental: cross-formula blends/morphs, formula switching from arbitrary scenes, seeded random worlds/Surprise Me (bounded/validated, aesthetics vary).
- Approximate: distance-estimator collision avoidance/hover/orbit picking (can miss thin geometry), single-bounce traced reflection, DoF/bloom/grading/fog (not path tracing or GI).
- Not implemented: audio, gamepads, camera shake (Settings checkbox disabled), live GPU utilization/temperature/per-process VRAM (`nvidia-smi` unavailable; no GPU timestamp queries), primary-GPU selector, multi-precision 2D/gigapixel zoom, path tracing/CUDA, curated Sierpinski world, PDF export, bundled FFmpeg, auto-updates, telemetry, cloud sync, Windows/macOS builds, AgX tone mapping, chromatic aberration.

## Measured performance (reference machine)

Reference: AMD Ryzen 7 9800X3D, 29 GiB RAM, NVIDIA RTX 5060 Ti 16 GB (Vulkan 620.73.04), RTX 3050 6 GB also present, Linux Wayland desktop, Rust 1.100.1, FFmpeg 7.0.2. `nvidia-smi` unavailable. Numbers were recorded on 2026-12-29 before the architecture wave; they are not a guarantee for other GPUs or scenes.

| Measurement | Result |
|---|---|
| Live viewport, Balanced, 1440×900 | **59–62 fps** (≈16–17 ms/frame) idle and moving; HUD live resolution ≈1047×851, 12/12 samples idle, 1/1 while moving. |
| GUI still export (Wave 4 tour) | 960×540, 12 samples, embedded scene metadata: 1,012,035 bytes in 0.2 s (worker note; includes PNG encode). |
| GUI video export (Wave 4 tour) | 640×360, 12 fps, 2.0 s (24 frames), 6 samples, rawvideo stdin: 1,448,462 bytes in 0.3 s; `ffprobe` h264, 24 frames, 2.000 s. |
| Headless release stills, warmed | 1920×1080, 64 samples, Ultra, two runs each: Sapphire Abyss **1.06–1.10 s**, Golden Cathedral **0.81 s**. |
| Cold first capture | 1280×720 first headless run: 3.11 s (includes shader/pipeline warm-up). |
| Gallery batch (debug, pre-wave) | 13 stills 1280×720, 24 samples, Ultra: 4.56 s wall total. |
| Test suite | 109 tests (71 unit + 38 integration, headless, no GPU timing). |

1440p/4K live navigation and GPU 1 were not benchmarked.

## Research, originality and licensing

Studied for proven techniques and architecture; no code, shaders, assets or layouts were copied:

| Project | Licence | Learned / not copied |
|---|---|---|
| [Mandelbulber2](https://github.com/buddhi1980/mandelbulber2) | GPL-3.0 | Formula families, DE stepping concepts, material/lighting organisation, camera-path ideas. No GPL code reused. |
| [Fracto](https://github.com/Jimver/fracto) | GPL-3.0 | Real-time fractal navigation ideas and UX concerns. No code reused. |
| [Sebastian Lague — Ray Marching](https://github.com/SebLague/Ray-Marching) | MIT | Distance-field raymarching, blending and volumetric stepping fundamentals. No code reused. |
| [Godot volumetric fog demo](https://github.com/godotengine/godot-demo-projects/tree/master/3d/volumetric_fog) | MIT | Atmosphere design ideas only; the app is not built with Godot. |

Project code is **MIT** — see [LICENSE](../LICENSE). Bundled fonts (Fraunces, Nunito Sans) are SIL OFL 1.1; licence texts in `assets/fonts/`. Dependency licences are summarised in [THIRD_PARTY.md](../THIRD_PARTY.md). FFmpeg is external and optional; its licence obligations are yours when distributing binaries that include it.

### Honest limitations

- "Infinite Worlds" describes recursive mathematical depth, not unlimited numeric precision. Float32 camera coordinates, finite step budgets and sample targets impose real limits; the app exposes warnings, adaptive resolution and safe-return/reset controls. 2D double-float iteration is implemented but its CPU/GPU high–low centre plumbing is incomplete.
- The QA tour and integration tests prove wiring/math on one Linux machine plus headless tests. Treat other GPUs, display servers, input devices, and the newly split UI as needing their own check.
- AI output is untrusted and clamped; the engine never depends on a model. No local loaded-model round-trip or live VLM capture has been verified yet.
