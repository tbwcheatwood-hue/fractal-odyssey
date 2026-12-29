//! Tutorial & Help modal.

use crate::app::*;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Id, RichText};

impl FractalOdysseyApp {
    pub(crate) fn tutorial_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut go_start = false;
        let pages = 4usize;
        let page = self.tutorial_page.min(pages - 1);
        egui::Window::new(RichText::new("Tutorial & Help").family(display_font()).color(C_GOLD))
            .id(Id::new("tutorial_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([800.0, 620.0])
            .min_width(620.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, label) in ["Welcome", "Fly", "Cinematic & Capture", "Reference"].iter().enumerate() {
                        if ui.selectable_label(page == i, RichText::new(format!("{}. {label}", i + 1)).size(12.5)).clicked() {
                            self.tutorial_page = i;
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt("tutorial_scroll").max_height(430.0).auto_shrink([false, false]).show(ui, |ui| {
                    match page {
                        0 => {
                            ui.label(RichText::new("A living mathematical dream").family(display_font()).size(24.0).color(C_TEXT));
                            ui.label("FRACTAL ODYSSEY renders every world live from real fractal formulas on your GPU. Nothing you fly through is a pre-rendered image or a triangle mesh: the imposter is a distance-estimator raymarcher written in WGSL, working through recursive folding, sphere inversions and escape-time iterations for every pixel, every frame.");
                            ui.add_space(6.0);
                            section(ui, "FIVE WAYS TO EXPLORE");
                            ui.label("• Free Flight — WASD, Space/Ctrl, Q/E roll, Shift boost, mouse look; the central experience.");
                            ui.label("• Precision Dive — the same flight, but speed drops automatically as you approach a surface, and a precision guard watches for the float32 limit.");
                            ui.label("• Orbit — circle a picked feature, zoom and pan around it, reset to the world's framing in one click.");
                            ui.label("• Guided Exploration — a curated camera path in every world. Adjust speed, pause, rewind, or take manual control.");
                            ui.label("• Cinematic Flight — record your own flight, edit keyframes and channels, replay it, and export it as video or frames.");
                            ui.add_space(6.0);
                            section(ui, "FIRST FLIGHT IN 30 SECONDS");
                            ui.label("1. Pick a world in the top bar (try The Sapphire Abyss or Emerald Labyrinth).");
                            ui.label("2. Hold W or S to fly forward or back; use A/D and Space/Ctrl to weave around structures.");
                            ui.label("3. Press F2 to capture the mouse for direct looking (Esc or F2 releases it), or right-drag in the viewport.");
                            ui.label("4. Change any slider in the right-hand inspector and watch the geometry rebuild immediately.");
                            ui.label("5. If you ever feel lost, press R to return to the last safe camera, or choose another world from the top bar.");
                            dim(ui, "Everything works offline. Your worlds, settings, journeys and bookmarks are stored in your user data folder as plain JSON.");
                        }
                        1 => {
                            ui.label(RichText::new("Fly, dive, orbit").family(display_font()).size(24.0).color(C_TEXT));
                            let b = &self.settings.bindings;
                            section(ui, "FLIGHT CONTROLS (current bindings)");
                            ui.label(format!("Fly forward / back: {} / {}", b.forward, b.back));
                            ui.label(format!("Strafe left / right: {} / {}", b.left, b.right));
                            ui.label(format!("Rise / sink: {} / {}", b.up, b.down));
                            ui.label(format!("Roll left / right: {} / {}   ·   Boost: {} (hold)", b.roll_left, b.roll_right, b.boost));
                            ui.label(format!("{} toggles Ghost Flight. {} returns to the last safe position.", b.ghost, b.safe_return));
                            ui.label("F2 captures or releases the mouse look. Without capture, hold the right mouse button and drag to look.");
                            ui.label("Mouse wheel over the viewport changes travel speed in Free Flight and Precision Dive.");
                            ui.add_space(6.0);
                            section(ui, "STAYING SAFE");
                            ui.label("Collision avoidance checks the CPU reference distance estimate before a move and stops or slides along the surface. Thin features can be missed; it is an assistant, not a physical body.");
                            ui.label("Ghost Flight (G by default) deliberately bypasses avoidance so you can cross solid surfaces — useful for getting out of a recursive cavern.");
                            ui.label("Precision Dive lowers speed near surfaces and limits jitter, but float32 coordinates do not allow infinite depth. The guard shows a warning when it loses confidence; press R or use 'Return to safe'.");
                            ui.label("Every time you enter a world or mark a safe point, the camera position is remembered. Saving a named bookmark stores the pose in project.json; leave the world, come back, and jump to it from the Camera tab or Worlds sidebar.");
                            ui.add_space(6.0);
                            section(ui, "ORBIT & GUIDED DETAILS");
                            ui.label("Orbit: left-drag circles, right-drag pans when the target is unlocked, wheel zooms. Double-click a visible feature to pick a new target; 'Pick target from centre ray' does the same from the Camera tab.");
                            ui.label("Guided Exploration: the floating bar at the bottom controls Play/Pause, Rewind, speed and Take control. Any movement key also takes over as Free Flight at the current view.");
                            ui.label("H hides the whole interface for a clean view. Esc restores it. F11 toggles fullscreen. P (or the Ambient button) starts Ambient Mode, a slow drifting fullscreen experience; Esc leaves.");
                        }
                        2 => {
                            ui.label(RichText::new("Record, replay, render").family(display_font()).size(24.0).color(C_TEXT));
                            section(ui, "JOURNEY RECORDER");
                            ui.label("Enter Cinematic Flight from the Mode menu (or click Record Flight in the bottom timeline). Click '● Record Flight', fly with WASD / mouse look, and optionally move parameter sliders. Flight samples at 20 Hz.");
                            ui.label("Press Enter or 'Stop & Keep'. The path is stored in the timeline and in the Journeys list, including any shape, light, fog and exposure changes you made while recording.");
                            ui.label("It replays deterministically: camera positions are stored absolutely; parameter changes are stored as deltas against the base scene.");
                            ui.add_space(6.0);
                            section(ui, "TIMELINE EDITING");
                            ui.label("Space plays or pauses the timeline. The scrub slider and scrolling over the viewport move the playhead. Click a ◆ key in the strip to jump to it.");
                            ui.label("Tick 'Free camera edit' to detach the camera: fly freely, scrub to a time, then click '◆ Key camera here' to add or replace a keyframe. 'Update key from camera' refreshes the selected key.");
                            ui.label("The Motion tab edits the selected keyframe's time, easing (Linear, Smooth, Ease in, Ease out) and channel deltas: power, fold, scale, fog, exposure, palette, light azimuth, in addition to camera position, orientation, roll, FOV and focus distance.");
                            ui.label("Keys with camera and parameter animation can be saved as a named Journey. Load & Play from the Journeys window replays the exact sequence on its base scene.");
                            ui.add_space(6.0);
                            section(ui, "CAPTURE STUDIO");
                            ui.label("Still PNG: renders the current camera at your chosen resolution with accumulation samples, optional SSAA 1–3 and 512 px tiles on the export GPU. Animated worlds use the live animation clock for stills.");
                            ui.label("Video MP4: plays the timeline path rescaled to your chosen duration. Frames are rendered on the export GPU and piped as raw RGBA to FFmpeg (libx264, yuv420p). FFmpeg must be available on PATH or via FRACTAL_FFMPEG.");
                            ui.label("Frame sequence: writes numbered PNGs instead, for any external encoder or compositor.");
                            ui.label("Pause, resume and cancel are on the export thread. Progress shows real frame counts and file sizes. Closing the window does not stop a render.");
                            ui.label("The 2D Fractal Gallery (More ▾) opens Mandelbrot, Julia, Burning Ship and Newton sets: drag to pan, wheel or Space/Ctrl to zoom, R resets the view.");
                        }
                        _ => {
                            ui.label(RichText::new("Reference").family(display_font()).size(24.0).color(C_TEXT));
                            section(ui, "FIXED SHORTCUTS");
                            ui.label("H — hide/show the interface        P — Ambient Mode        F11 — fullscreen        F2 — capture/release mouse        Esc — close overlay, release mouse, restore UI or leave Ambient");
                            ui.label("Space / Enter — play/pause guided or cinematic playback (Enter also stops recording)        Ctrl+Z / Ctrl+Shift+Z — undo / redo parameter history");
                            dim(ui, "Rebindable flight keys are in Settings.");
                            ui.add_space(6.0);
                            section(ui, "PERFORMANCE & HONEST LIMITS");
                            ui.label("Eco, Balanced, Ultra and Cinematic change step budgets, iteration counts, shadows, reflection, fog steps and accumulated samples. While you fly, resolution and step budgets drop; when the camera rests, progressive samples accumulate to the full target.");
                            ui.label("The HUD shows measured frame rate and frame time from the app loop, plus current accumulation progress. The first launch compiles shaders (a few seconds on a cold driver cache); compiled pipelines stay cached in memory while the app runs.");
                            ui.label("All 3D formulas here are real distance estimators, but some are not exact bounds. Collision avoidance and precision warnings are safeguards, not guarantees. Very deep detail and extreme coordinates eventually meet float32 limits; R and 'Reset world' are always available.");
                            ui.label("2D zoom is float32; beyond about 2^11, detail degrades. Multi-precision 2D, path-traced global illumination, audio and Windows/macOS builds are not part of this tested Linux release.");
                            ui.add_space(6.0);
                            section(ui, "OPTIONAL AI DIRECTOR");
                            ui.label("More ▾ → AI Director talks only to a local LM Studio (OpenAI-compatible) or Ollama endpoint. It proposes palettes, lighting, bounded fractal parameters, names/descriptions, camera journeys, or an explanation. Proposals are validated, shown as a summary, and only applied when you press Apply; Ctrl+Z undoes. The engine never asks a model to draw geometry.");
                            ui.add_space(6.0);
                            section(ui, "SAVED DATA");
                            ui.label(format!("Project file: {}", crate::storage::project_path().display()));
                            dim(ui, "Saved thumbnails are cached under thumbnails/ in the same data folder. Use FRACTAL_ODYSSEY_HOME to relocate all data for a portable install.");
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(page > 0, egui::Button::new("← Back")).clicked() {
                        self.tutorial_page = page.saturating_sub(1);
                    }
                    if ui.add_enabled(page + 1 < pages, egui::Button::new("Next →")).clicked() {
                        self.tutorial_page = page + 1;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new(if page + 1 == pages { "Start exploring" } else { "Finish & explore" }).color(C_BG).strong()).fill(C_CYAN)).clicked() {
                            go_start = true;
                        }
                        dim(ui, &format!("{} / {}", page + 1, pages));
                    });
                });
            });
        if go_start {
            let mut settings = self.settings.clone();
            settings.tutorial_seen = true;
            let cmd_ctx = ctx.clone();
            self.dispatch(&cmd_ctx, AppCommand::SetSettings(Box::new(settings)));
            self.save_project_now();
            self.modal = Modal::None;
            self.toast("Welcome to FRACTAL ODYSSEY. Press F2 to capture the mouse, or pick a world and fly with WASD.");
            return;
        }
        if !open {
            let mut settings = self.settings.clone();
            settings.tutorial_seen = true;
            let cmd_ctx = ctx.clone();
            self.dispatch(&cmd_ctx, AppCommand::SetSettings(Box::new(settings)));
            self.close_modal();
        }
    }
}
