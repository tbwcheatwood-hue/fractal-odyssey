# Third-party notices

FRACTAL ODYSSEY's own source code is licensed under the MIT License (see `LICENSE`).
It depends on the open-source crates below. This summary is provided for convenience; the
authoritative licence texts ship with each crate's source distribution and in `Cargo.lock`.

## Direct Rust dependencies

| Crate | Version used | Licence | Purpose |
|---|---|---|---|
| `eframe` | 0.31.1 | MIT OR Apache-2.0 | Native window + egui + wgpu integration |
| `egui` | 0.31.1 | MIT OR Apache-2.0 | Immediate-mode interface |
| `egui-wgpu` | 0.31.1 | MIT OR Apache-2.0 | egui wgpu renderer and paint callbacks |
| `wgpu` | 24.0.5 | MIT OR Apache-2.0 | Vulkan/GL abstraction, device selection, compute pipelines |
| `bytemuck` | 1.x | Zlib OR Apache-2.0 OR MIT | GPU uniform byte casting |
| `glam` | 0.29 | MIT OR Apache-2.0 | Vector/matrix math |
| `serde` / `serde_json` | 1.x | MIT OR Apache-2.0 | Versioned scene/project serialisation |
| `pollster` | 0.4 | Apache-2.0 OR MIT | Blocking on wgpu async adapter/device requests |
| `image` | 0.25 (PNG feature) | MIT OR Apache-2.0 | PNG stills, thumbnails, screenshots |
| `rfd` | 0.15.4 | MIT | Native open/save file dialogs |
| `dirs-next` | 2.0 | MIT OR Apache-2.0 | XDG data/picture directories |

Transitive dependencies (winit, wgpu-hal, naga, epaint, naga, ash, etc.) are listed in
`Cargo.lock`; they are predominantly MIT / Apache-2.0 / BSD-style licensed. Run
`cargo metadata` or `cargo about` if you need a machine-generated full report for a
redistribution.

## Fonts (bundled)

| Font | Licence | Files |
|---|---|---|
| Fraunces | SIL Open Font License 1.1 | `assets/fonts/Fraunces.ttf`, `assets/fonts/Fraunces-OFL.txt` |
| Nunito Sans | SIL Open Font License 1.1 | `assets/fonts/NunitoSans.ttf`, `assets/fonts/NunitoSans-OFL.txt` |

egui's default font bundle (Ubuntu Light, Hack, Noto Emoji, emoji-icon-font) is embedded
transitively by `epaint`; those fonts remain under their own licences (UFL/OFL/MIT as
distributed in the `epaint_default_fonts` crate).

## External programs and data

- **FFmpeg** — optional, not bundled. Video export invokes an FFmpeg binary from `PATH` or
  `FRACTAL_FFMPEG`. FFmpeg builds may be LGPL-2.1+ or GPL-2.0+ depending on configuration;
  comply with the licence of the binary you use or redistribute.
- **LM Studio / Ollama** — optional local AI providers; not bundled and not required. The
  app speaks plain HTTP to a local endpoint you configure and sends only the prompt plus
  the current scene summary when you press **Ask Director**.
- **Gallery stills and screenshots** in `gallery/` and `docs/screenshots/` were rendered
  by this project's own engine and are covered by the project's MIT licence.
- **Icon** (`assets/icon.png`) was generated procedurally for this project.

## Research references (no code copied)

- Mandelbulber2 — https://github.com/buddhi1980/mandelbulber2 (GPL-3.0): formula families,
  distance-estimator concepts, material and camera-path organisation studied.
- Fracto — https://github.com/Jimver/fracto (GPL-3.0): real-time fractal exploration ideas.
- Sebastian Lague, Ray-Marching — https://github.com/SebLague/Ray-Marching (MIT): ray
  marching and volumetric fundamentals studied.
- Godot volumetric fog demo —
  https://github.com/godotengine/godot-demo-projects/tree/master/3d/volumetric_fog
  (MIT): atmosphere ideas studied; Godot is not used.

All FRACTAL ODYSSEY code, shaders, textual content and procedural assets are original to
this project.
