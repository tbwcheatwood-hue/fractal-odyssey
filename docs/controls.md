# Controls

Default bindings. Flight keys can be rebound in **More → Settings & Key Bindings → Key bindings** (11 flight actions). The interface uses the embedded Fraunces + Nunito Sans fonts and supports High contrast and Reduced motion in Settings.

## Flight — Free Flight, Precision Dive and manual Cinematic

| Input | Action |
|---|---|
| `W` / `S` | Fly forward / back along the view direction |
| `A` / `D` | Strafe left / right |
| `Space` / `Ctrl` | Rise / sink |
| `Q` / `E` | Roll left / right |
| `Shift` (hold) | Boost (default ×3.5) |
| Mouse wheel | Adjust flight speed (clamped; shown in the HUD) |
| Right-drag | Look around without capturing the pointer |
| `F2` or click viewport | Capture the pointer for direct mouse look (see below) |
| `R` | Return to the last marked safe position |
| `G` | Toggle ghost flight (bypass distance-estimator collision avoidance) |

**Pointer capture.** In Free Flight, Precision Dive and manual Cinematic camera edit, `F2` captures the mouse:

- On X11/XWayland the app hides the cursor, holds a confined pointer grab and recentres the hidden cursor when it nears the viewport edge. The camera follows relative mouse motion with no screen-edge limit.
- On native Wayland the app uses a locked pointer grab and raw pointer motion.
- Press `F2` or `Esc` to release. Capture also releases automatically if the window loses focus.
- Capture is refused in Orbit and Guided Exploration. In Orbit, use pointer drags; in Guided, use the Guided bar.

Mouse look sensitivity is adjustable in Settings (0.2–4.0, default 1.0). Default look response is 0.085° per pixel at sensitivity 1.0; Orbit drag is 0.22° per pixel.

## Orbit mode

Orbit traces a feature under the viewport centre with the distance-estimator ray, then moves around that point.

| Input | Action |
|---|---|
| Left-drag | Orbit the picked point (0.22° per pixel) |
| Right-drag | Pan the picked point; enabled by default |
| Mouse wheel | Zoom (exponential distance change, clamped 0.05–80 units) |
| Double-click viewport | Pick a new target; keeps the current lock choice |
| `F2` | Not available in Orbit (refused, pointer stays free) |

The Camera tab has target fields, **Reset orientation** (returns to the front view without changing the lock) and **Lock target (no pan)**. Lock is **off by default** so right-drag pan always works; tick it to keep the pivot fixed and disable panning. **Reset orientation** does not lock. Guided and Timeline paths remain available from their bars.

## Guided Exploration

Guided plays a smooth camera path through the world with palette, light, fog and fold animation. Curated worlds ship their own paths.

| Input / control | Action |
|---|---|
| `Space` or `Enter` | Play / pause the guided path |
| `Ctrl` | Change guided speed |
| Direction keys `W`/`A`/`S`/`D`, roll `Q`/`E` | Manual takeover into Free Flight (toast shown; path stays available on the Guided bar) |
| Guided bar | Play/Pause, Rewind, speed slider, elapsed/total time, **Take control** |

`Space`/`Ctrl` alone do **not** trigger manual takeover. Missing keys are generated automatically (`auto_guided_path`) for custom or blended worlds.

## Cinematic Flight, timeline and journeys

- Start recording from the bottom bar or the Motion tab. Keys are sampled at 20 Hz relative to the base scene, including camera pose and deltas for animated shape, material, light, fog, exposure and palette channels.
- Stop with `Enter` or the stop button. The journey is saved to **Journeys** and installed on the timeline in Cinematic mode, paused at frame 0.
- **Timeline controls:** Play/Pause, Restart, Loop checkbox, speed slider, scrub slider, per-channel key controls, **Free camera edit**, **Key camera here**, update/delete selected key, journey name + Save, Reload guided path. Visible in Cinematic mode and while recording.
- `Space` toggles timeline playback when the timeline controls the camera (not in Free camera edit, where `Space` is "rise"). `Enter` also toggles playback.
- **Free camera edit** detaches the camera so you can fly and key a new pose; keys are stored as timeline deltas.
- **Blend target** row in the timeline selects a second world and blends toward it at the playhead. It uses the same pure `worlds::interpolate_presets` function as the Motion-tab morph controls.
- **Journeys** modal (More menu): replay, toggle loop, delete saved flights.
- **Ambient Mode** (`P`): hides controls and drifts slowly around the current composition; Settings control auto-rotation and drift speed. `P` or `Esc` exits.

## Preset morph (Motion tab / timeline)

In **Inspector → Motion → Preset morph** (and the timeline Blend target row):

1. Pick **From** and **To** worlds (built-ins and user worlds).
2. Drag the `t` slider from 0 (From) to 1 (To), or press **Play morph** to animate it.
3. **Clear morph** removes the morph state.

Morphing interpolates continuous fractal, material, palette, palette-offset, lighting, camera, render, animation and guided-path values. Discrete choices (formula, flags) switch at `t = 0.5`; cross-formula morphs are marked **experimental**. `t` is clamped to 0–1; non-finite input falls back to 0. Every morph result is validated.

## Interface shortcuts

| Key | Action |
|---|---|
| `F2` | Capture / release the mouse pointer (Free Flight, Precision Dive and manual Cinematic camera edit; refused in Orbit and Guided) |
| `H` | Hide all interface panels; press again or `Esc` to restore |
| `P` | Toggle Ambient Mode |
| `F11` | Toggle fullscreen |
| `Esc` | Close modal → exit Ambient → restore hidden UI → release pointer → leave fullscreen |
| `F12` | Save a PNG screenshot of the app framebuffer (including UI) to the exports folder |
| `Enter` | Finish flight recording; in Guided toggles playback; in Cinematic toggles timeline playback (when the timeline controls the camera) |
| `Space` | Guided: play/pause. Cinematic (timeline in control): play/pause. Manual flight: rise. Ambient: pause/resume drift |
| `Ctrl+Z` | Undo parameter edit |
| `Ctrl+Shift+Z` / `Ctrl+Y` | Redo |

Undo/redo stores up to 80 scene snapshots. Continuous slider drags are coalesced by a 650 ms debounce and the bounded `History` type so one drag is one undo step. Camera motion alone does not consume parameter history. World loads, AI patches and resets start a fresh history entry.

## 2D Fractal Gallery

Open from **More → 2D Fractal Gallery** or the button inside **Gallery**. Four complex-plane scenes use exact iteration on the GPU.

| Input | Action |
|---|---|
| Left-drag | Pan in the complex plane |
| Wheel or `Space` / `Ctrl` | Zoom in / out |
| `R` or **Reset 2D view** | Return to the gallery framing |
| **Worlds** | Return to the 3D world browser (your saved 3D working scene stays until replaced) |

`zoom_2d` is clamped to `-2..=32` (2^x). The 2D shader modules implement emulated double-float (double-single) iteration; the precision warning still exists for extreme zoom because the camera centre is stored as `f32` and its high/low parts are not yet fully wired on the CPU side. See [Shaders](shaders.md#2d-deep-zoom).

## Capture Studio (top toolbar → Capture)

- **PNG still:** 64–8192 px per side, 1–128 accumulation samples, SSAA 1–3, quality preset, explicit export GPU adapter, optional output path. Shows tiled layout (default 512 px tiles) and sample count; Pause/Resume/Cancel and progress bar are live.
- **Video:** MP4 (H.264, `yuv420p`) via FFmpeg, 1–60 fps, 1–120 s, timeline keys rescaled to the selected duration. Raw RGBA frames are piped to FFmpeg; encoders are probed in order `h264_nvenc` → `h264_vaapi` → `h264_videotoolbox` → `libx264` fallback. Optional temporal sub-frames (motion blur) are available through `ExportControl::set_motion_blur_subframes` (1–16, default 1).
- **Frames:** opt-in numbered PNG sequence into a folder.
- Still exports embed scene metadata in a PNG `tEXt` chunk so they can be re-imported later.
- Export runs on an independent worker thread with its own wgpu device; Cancel is checked between tiles/frames/samples. FFmpeg must be installed (`FRACTAL_FFMPEG` overrides the binary); Capture Studio shows the detected version or a clear error.

### Drag-and-drop scene import

Drop files onto the app window:

- **`.png`** — reads the `fractal_odyssey_scene` metadata chunk (tEXt/zTXt/iTXt; current `SceneDocument` or legacy scene formats), validates/clamps, restores any embedded custom formula, then applies the scene as one undoable patch. A plain PNG without metadata shows a toast and changes nothing.
- **`.json`** — loads via `storage::load_scene_document` (versioned `SceneDocument`, legacy `SceneFile` or bare `ScenePreset`), with the same validation and atomic apply.
- Other extensions are ignored. Invalid or corrupt files show an error toast and never panic.

## Custom WGSL formula editor

Open **More → Custom WGSL Formula…**. The floating window contains:

- Name field and multiline WGSL snippet editor (state is kept in egui temp memory while the app runs).
- **Validate** — calls `worlds::validate_custom_formula` (wraps the snippet, then runs naga parse + validation). Errors appear inline with line, column and message; line numbers are mapped back to your snippet.
- **Apply** — on success dispatches `AppCommand::SetCustomFormula { name, source }` with the wrapped source and selects `FormulaId::Mandelbulb` as the base. The formula is saved in scene documents and PNG exports. Validation failure leaves the active scene and pipeline untouched.
- **Clear custom formula** — removes the installed formula and returns to built-in formulas.
- **Close / Esc** — closes the window.

The snippet must define `fn custom_de(p: vec3<f32>) -> Field`; an optional `fn custom_color(p: vec3<f32>, f: Field) -> vec3<f32>` is allowed. `Field` has `d`, `trap`, `trap2`, `iter`, `aux`; helpers such as `domain(p)` and `length` are available. Example:

```wgsl
fn custom_de(p: vec3<f32>) -> Field {
    let q = domain(p);
    let d = (length(q) - 1.0) * 0.5;
    return Field(max(d, 0.0), abs(length(q) - 1.0), length(q), 1.0, 0.0);
}
```

The GPU pipeline accepts a validated wrapped module (`LiveRenderer::set_custom_formula`). The editor validates and stores the formula; visual live use in the viewport is marked as needing end-to-end GUI verification (see [Shaders](shaders.md#custom-wgsl-formulas)).

## AI Director (More → AI Director)

- **Provider:** LM Studio / OpenAI-compatible (default `http://127.0.0.1:1234/v1`; also llama.cpp or any local `/v1` server) or Ollama (default `http://127.0.0.1:11434`).
- **Base URL** field, **Refresh models** button, model text field + discovered-model dropdown.
- **API key** field (password mode; optional, never required for local endpoints) and **Timeout** (seconds; backend clamps 1–600).
- **Vision feedback (VLM)** checkbox: attaches a downscaled (max 768 px wide) PNG of the viewport to the request for non-Explain/non-Journey tasks.
- **Task** selector: palette, lighting, bounded parameters, name/describe, camera journey, explain mathematics.
- **Ask** sends the request in a worker thread; status and errors are shown in the panel. **Apply proposal**, **Discard**, and **Undo last AI change** control the validated proposal; nothing mutates the scene until Apply.

Details and safety rules: [AI Director](ai-director.md).

## Settings and accessibility

- **Settings → navigation/controls:** mouse sensitivity, invert Y, flight speed, boost multiplier, inertia, ambient auto-rotate and speed, collision avoidance, ghost flight.
- **Settings → interface:** Show HUD, Show FPS, High contrast, Reduced motion (slower animation/ambient speed, shorter UI animation), Remove flashes (strict bloom-energy cap), Reduce bloom (sets Remove flashes), Camera shake shown **disabled** (not implemented).
- **Key bindings:** 11 flight actions, editable and validated.
- **Export:** GPU adapter list with VRAM total hints, export device, FFmpeg status, last export folder.
- **Tutorial:** four pages (Welcome, Fly, Cinematic & Capture, Reference) on first run; reopen via More → Tutorial & Help. `Enter` advances, `Esc` closes.

## World browser and Gallery

- **Worlds** sidebar (collapsed by default) lists curated and custom worlds; **More → Reload User Worlds** reloads presets from `~/.config/fractal-odyssey/worlds/`.
- **Gallery** modal shows All worlds / My favorites with thumbnails, formula, tags and descriptions; **Enter world** loads a world, and 2D Fractal Gallery opens the four complex-plane scenes.
- **★ Favorite** stores the scene + camera in Gallery with a rendered thumbnail (cached under the app data folder).
- **Import JSON / Export JSON** in the Inspector use the versioned scene document contract; invalid JSON shows a toast and changes nothing.

## Input verification notes

Mouse look, F2 capture, Orbit dragging and `Space` playback were verified with **OS-level X11 pointer/key events (XTest)** on an isolated Xvfb display, not with a physical mouse. The exact measurements are in [Architecture → Verification](architecture.md#verification-and-known-limits). Native Wayland locked-pointer capture, physical feel (acceleration/DPI/multi-monitor), and grab release on focus loss (no window manager under Xvfb) still deserve a human check.
