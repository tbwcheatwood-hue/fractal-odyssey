//! Automated in-app acceptance tour (QA helper).
//!
//! Set `FRACTAL_ODYSSEY_TOUR=<output dir>` before starting the desktop app.
//! The real application runs its normal update loop, executes the same
//! operations the interface buttons call, injects flight keys through egui's
//! input state for the flight stages, records a journey, exports a still and a
//! video through the real worker threads, and saves framebuffer screenshots of
//! the actual interface at each stage. Results are written to `tour.log`.
//!
//! This is a diagnostic harness, not a gameplay mode. It is inert unless the
//! environment variable is set.

use crate::ai::AiProvider;
use crate::app::*;
use crate::commands::AppCommand;
use crate::gpu::{EffectiveRender, GpuUniforms};
use crate::navigation::NavMode;
use eframe::egui;
use glam::Vec3;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

struct TourState {
    frame: u32,
    hold_w: bool,
    dir: PathBuf,
    saved_pos: [f32; 3],
    cam_before: [f32; 3],
    pan_before: [f64; 2],
    pan_lo_before: [f32; 2],
    end_done: bool,
}

static STATE: OnceLock<Mutex<Option<TourState>>> = OnceLock::new();

fn log_line(dir: &Path, msg: &str) {
    println!("[tour] {msg}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("tour.log"))
    {
        let _ = writeln!(f, "{msg}");
    }
}

fn shot(ctx: &egui::Context, st: &TourState, name: &str) {
    let path = st.dir.join(name);
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
        path.display().to_string(),
    )));
    log_line(&st.dir, &format!("screenshot requested: {name}"));
}

fn set_key(ctx: &egui::Context, key: egui::Key, down: bool) {
    ctx.input_mut(|i| {
        if down {
            i.keys_down.insert(key);
        } else {
            i.keys_down.remove(&key);
        }
    });
}

/// Preview helper used by the tour: smoothly interpolate two curated worlds at
/// normalized time `t` (clamped 0..1) through the same preset-morph path as
/// the timeline. Returns `None` if either world id is unknown.
fn morph_preview_world(from_id: &str, to_id: &str, t: f32) -> Option<crate::model::WorldPreset> {
    let worlds = crate::worlds::curated_worlds();
    let from = worlds.iter().find(|w| w.id == from_id)?;
    let to = worlds.iter().find(|w| w.id == to_id)?;
    Some(crate::worlds::interpolate_presets(
        from,
        to,
        t.clamp(0.0, 1.0),
    ))
}

/// Automated screenshot tour for the two AI modals. Set
/// `FRACTAL_ODYSSEY_AI_MODAL_TOUR=<output dir>` or run `--ai-modal-tour DIR`.
/// It opens the real modals with sample state, requests screenshots and closes
/// the window. It never sends a model request.
#[allow(dead_code)]
pub(crate) fn tick_ai_modals(app: &mut FractalOdysseyApp, ctx: &egui::Context) {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    let Ok(dir) = std::env::var("FRACTAL_ODYSSEY_AI_MODAL_TOUR") else {
        return;
    };
    if dir.trim().is_empty() {
        return;
    }
    static FRAME: AtomicU32 = AtomicU32::new(0);
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Ordering::SeqCst) {
        return;
    }
    let f = FRAME.fetch_add(1, Ordering::SeqCst) + 1;
    let dir = PathBuf::from(&dir);
    let _ = std::fs::create_dir_all(&dir);
    match f {
        10 => {
            app.ai_models = vec!["local-model".into(), "vision-model".into()];
            app.ai_models_status = "2 model(s) available.".into();
            app.ai_test_status = "Connection OK · 127.0.0.1:1234 · 2 model(s) available.".into();
            app.ai_request_log = vec!["127.0.0.1:1234 · OK · 25 ms · connection test".into()];
            app.open_modal(ctx, Modal::Ai);
            log_line(&dir, "ai modal tour: opened AI Director");
        }
        30 => {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                dir.join("ai_director.png").display().to_string(),
            )));
        }
        70 => {
            app.ai_models = vec!["local-model".into()];
            app.open_modal(ctx, Modal::AiLab);
            let builtin = crate::ai_fractal::presets::builtin_ai_specs();
            if let Some(first) = builtin.first() {
                app.ai_lab_load_builtin(first.clone());
            }
            let mut saved = builtin.clone();
            if saved.len() > 2 {
                saved[1].favorite = true;
                saved[1].tags.push("demo".into());
            }
            app.ai_lab.saved_specs = saved;
            if let Some(first) = builtin.first() {
                let key = crate::ai_fractal::probe::preview_key(first);
                app.ai_lab
                    .store_probe_preview(key, crate::ai_fractal::probe::sample_preview(1));
            }
            app.ai_lab.pending_spec = builtin.get(1).cloned();
            if let Some(pending) = builtin.get(1) {
                let key = crate::ai_fractal::probe::preview_key(pending);
                app.ai_lab
                    .store_probe_preview(key, crate::ai_fractal::probe::sample_preview(2));
            }
            app.ai_lab.batch_results = builtin.iter().take(3).cloned().collect();
            app.ai_lab.failed_attempts = vec!["Only 2.0% of rays hit geometry".into()];
            app.ai_lab.progress = crate::ai_fractal::GenerationProgress::Failed(
                "Only 2.0% of rays hit geometry".into(),
            );
            app.ai_lab.total_requests = 3;
            app.ai_lab.total_failures = 1;
            app.ai_lab.total_retries = 2;
            app.ai_lab.last_elapsed_ms = 1840;
            app.ai_lab.probe_count = 5;
            app.ai_lab.probe_passed = 4;
            app.toast_msg = None;
            app.ai_lab.last_report = Some(crate::ai_fractal::ProbeReport {
                hit_rate: 0.42,
                median_ray_dist: 1.2,
                avg_steps: 18.0,
                nan_rate: 0.0,
                luma_stddev: 0.18,
                verdict: crate::ai_fractal::ProbeVerdict::Pass,
                suggested_camera_pos: None,
            });
            log_line(&dir, "ai modal tour: opened AI Lab with sample state");
        }
        95 => {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                dir.join("ai_lab.png").display().to_string(),
            )));
        }
        125 => {
            log_line(&dir, "ai modal tour: done");
            DONE.store(true, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        _ => {}
    }
}

pub(crate) fn tick(app: &mut FractalOdysseyApp, ctx: &egui::Context) {
    let Ok(dir) = std::env::var("FRACTAL_ODYSSEY_TOUR") else {
        return;
    };
    if dir.trim().is_empty() {
        return;
    }
    let cell = STATE.get_or_init(|| Mutex::new(None));
    let mut guard = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.is_none() {
        let dir = PathBuf::from(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("tour.log"), "");
        *guard = Some(TourState {
            frame: 0,
            hold_w: false,
            dir,
            saved_pos: [0.0; 3],
            cam_before: [0.0; 3],
            pan_before: [0.0; 2],
            pan_lo_before: [0.0; 2],
            end_done: false,
        });
    }
    let Some(st) = guard.as_mut() else {
        return;
    };
    if st.end_done {
        return;
    }
    st.frame += 1;
    let f = st.frame;

    // Flight keys are injected into the live egui input state every held frame,
    // exactly where real winit keyboard events would appear.
    if st.hold_w {
        set_key(ctx, egui::Key::W, true);
        app.typing_last_frame = false;
    }

    match f {
        2 => {
            app.modal = Modal::None;
            app.typing_last_frame = false;
            app.right_open = true;
            app.left_open = false;
            log_line(
                &st.dir,
                &format!(
                    "start world={} mode={:?} adapter={}",
                    app.scene.id, app.mode, app.gpu_primary_line
                ),
            );
        }
        40 => shot(ctx, st, "01_golden.png"),
        46 => {
            app.load_world("emerald-labyrinth");
            app.modal = Modal::None;
            log_line(
                &st.dir,
                &format!(
                    "world switched: id={} name={} formula={:?}",
                    app.scene.id,
                    app.active_world_name(),
                    app.scene.formula
                ),
            );
        }
        104 => {
            // Preset morph preview halfway between the first two worlds, using
            // the same interpolate_presets path as timeline morph targets.
            if let Some(morphed) = morph_preview_world("golden-cathedral", "emerald-labyrinth", 0.5)
            {
                app.scene = morphed.scene.clone();
                let _ = app.scene.validate();
                log_line(
                    &st.dir,
                    &format!(
                        "preset morph preview: golden-cathedral -> emerald-labyrinth t=0.50 formula={:?} experimental={}",
                        app.scene.formula, app.scene.experimental
                    ),
                );
            }
        }
        107 => {
            // Restore the target world before the emerald screenshot so the
            // existing screenshot sequence is unchanged.
            app.load_world("emerald-labyrinth");
            app.modal = Modal::None;
        }
        110 => shot(ctx, st, "02_emerald.png"),
        116 => {
            app.enter_mode(ctx, NavMode::Guided);
            app.guided_playing = true;
            app.guided_time = 0.0;
            log_line(
                &st.dir,
                &format!(
                    "guided mode: keys={} playing={} mode={:?}",
                    app.guided_keys.len(),
                    app.guided_playing,
                    app.mode
                ),
            );
        }
        150 => shot(ctx, st, "03_guided.png"),
        158 => {
            app.load_world("sapphire-abyss");
            app.enter_mode(ctx, NavMode::FreeFlight);
            app.typing_last_frame = false;
            app.modal = Modal::None;
            st.cam_before = app.scene.camera.position;
            st.hold_w = true;
            log_line(
                &st.dir,
                &format!(
                    "flight start: pos={:?} mode={:?}",
                    app.scene.camera.position, app.mode
                ),
            );
        }
        216 => {
            st.hold_w = false;
            set_key(ctx, egui::Key::W, false);
            let moved = (Vec3::from_array(app.scene.camera.position)
                - Vec3::from_array(st.cam_before))
            .length();
            log_line(
                &st.dir,
                &format!(
                    "flight after {} frames holding W: moved={:.3} units pos={:?} speed={:.2}",
                    58,
                    moved,
                    app.scene.camera.position,
                    app.velocity.length()
                ),
            );
        }
        222 => shot(ctx, st, "04_flight.png"),
        228 => {
            st.hold_w = true;
            app.typing_last_frame = false;
            st.cam_before = app.scene.camera.position;
        }
        236 => {
            app.record_before_action();
            let old = app.scene.fractal.power;
            app.scene.fractal.power = (old - 1.5).max(2.0);
            app.scene.validate();
            app.after_action();
            log_line(&st.dir, &format!("parameter edit while moving: power {:.2} -> {:.2} (crafted, geometry changed on GPU)", old, app.scene.fractal.power));
        }
        256 => {
            st.hold_w = false;
            set_key(ctx, egui::Key::W, false);
            let moved = (Vec3::from_array(app.scene.camera.position)
                - Vec3::from_array(st.cam_before))
            .length();
            log_line(
                &st.dir,
                &format!(
                    "flight while editing: moved={:.3} units in 28 frames",
                    moved
                ),
            );
        }
        262 => shot(ctx, st, "05_edited.png"),
        268 => {
            app.mark_safe_position();
            st.saved_pos = app.scene.camera.position;
            app.scene.camera.position =
                (Vec3::from_array(st.saved_pos) + Vec3::new(4.0, -2.0, 3.0)).to_array();
            log_line(
                &st.dir,
                &format!(
                    "bookmark saved at {:?}; camera moved away to {:?}",
                    st.saved_pos, app.scene.camera.position
                ),
            );
        }
        274 => {
            app.safe_return(ctx);
            let err = (Vec3::from_array(app.scene.camera.position)
                - Vec3::from_array(st.saved_pos))
            .length();
            log_line(
                &st.dir,
                &format!(
                    "safe return: pos={:?} error={:.5}",
                    app.scene.camera.position, err
                ),
            );
        }
        286 => shot(ctx, st, "06_return.png"),
        292 => {
            app.modal = Modal::TwoD;
            log_line(
                &st.dir,
                &format!("2D gallery modal: entries={}", app.two_d_scenes.len()),
            );
        }
        326 => shot(ctx, st, "07_2d_gallery.png"),
        332 => {
            app.modal = Modal::None;
            app.preview_2d_scene(0);
            app.enter_mode(ctx, NavMode::FreeFlight);
            // Deep centre with a non-zero low part, then pan with the real W key.
            app.scene
                .camera
                .set_center_2d_f64(-0.743643887037151, 0.131825904205330);
            app.scene.fractal.zoom_2d = 20.0;
            let (cx, cy) = app.scene.camera.center_2d();
            st.pan_before = [cx.to_f64(), cy.to_f64()];
            st.pan_lo_before = [
                app.scene.camera.position_lo[0],
                app.scene.camera.position_lo[1],
            ];
            st.hold_w = true;
            app.typing_last_frame = false;
            log_line(
                &st.dir,
                &format!(
                    "2D preview: id={} formula={:?} zoom={:.2} center={:.12},{:.12} lo={:?}",
                    app.scene.id,
                    app.scene.formula,
                    app.scene.fractal.zoom_2d,
                    st.pan_before[0],
                    st.pan_before[1],
                    st.pan_lo_before
                ),
            );
        }
        360 => {
            st.hold_w = false;
            set_key(ctx, egui::Key::W, false);
            let (cx, cy) = app.scene.camera.center_2d();
            let after = [cx.to_f64(), cy.to_f64()];
            let lo = [
                app.scene.camera.position_lo[0],
                app.scene.camera.position_lo[1],
            ];
            let eff = EffectiveRender::from_scene(&app.scene, app.settings.remove_flashes, false);
            let uniforms = GpuUniforms::build(
                &app.scene,
                &eff,
                &app.scene.camera,
                [640, 360],
                [0, 0],
                [640, 360],
                0,
                1,
                0.0,
            );
            let uniform_ok = uniforms.misc[0] == lo[0] && uniforms.misc[1] == lo[1];
            log_line(
                &st.dir,
                &format!(
                    "2D pan result: delta=({:+.3e},{:+.3e}) lo={:?} low_changed={} uniform_misc=({:.9},{:.9}) uniform_ok={}",
                    after[0] - st.pan_before[0],
                    after[1] - st.pan_before[1],
                    lo,
                    lo != st.pan_lo_before,
                    uniforms.misc[0],
                    uniforms.misc[1],
                    uniform_ok
                ),
            );
        }
        386 => shot(ctx, st, "08_mandelbrot.png"),
        392 => {
            app.load_world("dreamscape");
            app.enter_mode(ctx, NavMode::FreeFlight);
            app.modal = Modal::None;
            app.typing_last_frame = false;
            st.hold_w = true;
            st.cam_before = app.scene.camera.position;
        }
        402 => {
            app.start_recording(ctx);
            log_line(
                &st.dir,
                &format!("recording started: active={}", app.recording.is_some()),
            );
        }
        470 => {
            st.hold_w = false;
            set_key(ctx, egui::Key::W, false);
            let keys = app.recording.as_ref().map(|r| r.keys.len()).unwrap_or(0);
            log_line(
                &st.dir,
                &format!(
                    "recording finished input: keyframes={keys} moved={:.3}",
                    (Vec3::from_array(app.scene.camera.position) - Vec3::from_array(st.cam_before))
                        .length()
                ),
            );
            app.finish_recording(true, ctx, true);
            log_line(&st.dir, &format!("journey saved/installed: keys={} duration={:.2} mode={:?} playing={} journeys={}", app.timeline.keys.len(), app.timeline.duration, app.mode, app.timeline.playing, app.project.journeys.len()));
        }
        478 => {
            app.timeline.time = 0.0;
            app.timeline.playing = true;
            st.cam_before = app.scene.camera.position;
            log_line(&st.dir, "timeline playback started");
        }
        560 => {
            app.timeline.playing = false;
            log_line(
                &st.dir,
                &format!(
                    "timeline playback: time={:.2}s camera moved from start by {:.3} units",
                    app.timeline.time,
                    (Vec3::from_array(app.scene.camera.position) - Vec3::from_array(st.cam_before))
                        .length()
                ),
            );
        }
        566 => shot(ctx, st, "09_cinematic.png"),
        572 => {
            app.modal = Modal::Gallery;
            log_line(&st.dir, "gallery modal opened");
        }
        610 => {
            log_line(
                &st.dir,
                &format!(
                    "gallery thumbnails: loaded={} failed={} requested={}",
                    app.gallery_tex.len(),
                    app.gallery_failed.len(),
                    app.thumb_requested.len()
                ),
            );
            shot(ctx, st, "10_gallery.png");
        }
        616 => {
            app.modal = Modal::Capture;
            app.capture_kind = CaptureKind::Still;
            app.cap_width = 960;
            app.cap_height = 540;
            app.cap_samples = 12;
            app.cap_ss = 1;
            app.cap_tile_size = 256;
            app.cap_path = st.dir.join("tour_still.png").display().to_string();
            app.start_export(ctx);
            let controls = app
                .active_export
                .as_ref()
                .map(|j| (j.control.tile_size(), j.control.motion_blur_subframes()));
            log_line(
                &st.dir,
                &format!(
                    "still export started: active={} tile_motion_controls={controls:?}",
                    app.active_export.is_some()
                ),
            );
        }
        710 => {
            let p = st.dir.join("tour_still.png");
            let active = app.active_export.is_some();
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            log_line(
                &st.dir,
                &format!(
                    "still export result: active={active} file={} bytes={size} last_note={}",
                    p.exists(),
                    app.last_export_note
                ),
            );
        }
        718 => shot(ctx, st, "11_capture_still.png"),
        724 => {
            app.capture_kind = CaptureKind::Video;
            app.cap_fps = 10;
            app.cap_duration = 1.5;
            app.cap_samples = 4;
            app.cap_width = 640;
            app.cap_height = 360;
            app.cap_ss = 1;
            app.cap_motion_blur = 2;
            app.cap_path = st.dir.join("tour_clip.mp4").display().to_string();
            app.start_export(ctx);
            let controls = app
                .active_export
                .as_ref()
                .map(|j| (j.control.tile_size(), j.control.motion_blur_subframes()));
            log_line(
                &st.dir,
                &format!(
                    "video export started: active={} tile_motion_controls={controls:?}",
                    app.active_export.is_some()
                ),
            );
        }
        860 => {
            let p = st.dir.join("tour_clip.mp4");
            let active = app.active_export.is_some();
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            log_line(
                &st.dir,
                &format!(
                    "video export result: active={active} file={} bytes={size} last_note={}",
                    p.exists(),
                    app.last_export_note
                ),
            );
        }
        868 => shot(ctx, st, "12_capture_video.png"),
        874 => {
            // Accept the request and hold the connection open so Cancel has
            // time to interrupt a real in-flight read.
            let listener =
                std::net::TcpListener::bind("127.0.0.1:0").expect("tour AI test listener");
            let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
            std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    use std::io::Read;
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(400)));
                    let mut buf = [0u8; 2048];
                    let _ = stream.read(&mut buf);
                    std::thread::sleep(std::time::Duration::from_secs(4));
                }
            });
            app.modal = Modal::Ai;
            app.ai_set_provider(AiProvider::LmStudio);
            app.ai_base = format!("http://127.0.0.1:{port}/v1");
            app.ai_model = "tour-slow-model".into();
            app.ai_run_task();
            log_line(
                &st.dir,
                &format!("AI cancel test started: port={port} busy={}", app.ai_busy),
            );
        }
        880 => {
            let busy_before = app.ai_busy;
            app.cancel_ai();
            log_line(
                &st.dir,
                &format!(
                    "AI cancel requested: busy_before={busy_before} status={:?}",
                    app.ai_status
                ),
            );
        }
        925 => {
            log_line(
                &st.dir,
                &format!(
                    "AI cancel result: busy={} status={:?} error={:?}",
                    app.ai_busy, app.ai_status, app.ai_error
                ),
            );
        }
        931 => shot(ctx, st, "13_ai_director.png"),
        937 => {
            app.modal = Modal::Tutorial;
            app.tutorial_page = 2;
            log_line(&st.dir, "tutorial modal page 3 opened");
        }
        975 => shot(ctx, st, "14_tutorial.png"),
        981 => {
            app.modal = Modal::Settings;
            log_line(
                &st.dir,
                &format!(
                    "settings modal opened: adapters={} export_device={} ffmpeg={}",
                    app.known_adapters.len(),
                    app.settings.export_device,
                    app.ffmpeg_status.is_ok()
                ),
            );
        }
        1015 => shot(ctx, st, "15_settings.png"),
        1021 => {
            app.modal = Modal::None;
            app.right_tab = RightTab::Camera;
            app.load_world("white-expanse");
            app.modal = Modal::None;
            log_line(
                &st.dir,
                &format!(
                    "white expanse + camera tab: id={} mode={:?}",
                    app.scene.id, app.mode
                ),
            );
        }
        1065 => shot(ctx, st, "16_white_camera_tab.png"),
        1072 => {
            app.save_project_now();
            let mut marker = app.settings.clone();
            marker.ambient_speed = 0.73;
            app.dispatch(ctx, AppCommand::SetSettings(Box::new(marker)));
            log_line(
                &st.dir,
                &format!(
                    "close autosave marker set: ambient_speed={:.2} dirty={} (close must flush)",
                    app.settings.ambient_speed, app.project_dirty
                ),
            );
        }
        1082 => {
            st.end_done = true;
            log_line(&st.dir, "tour complete: closing to test autosave on close");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        _ => {}
    }

    // Curve the recorded flight so the path is not a straight line.
    if (403..470).contains(&f) && st.hold_w {
        app.apply_look_delta(1.4, 0.35);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tour_morph_preview_interpolates_curated_worlds() {
        let a = crate::worlds::curated_worlds()
            .into_iter()
            .find(|w| w.id == "golden-cathedral")
            .unwrap();
        let b = crate::worlds::curated_worlds()
            .into_iter()
            .find(|w| w.id == "emerald-labyrinth")
            .unwrap();
        let start = morph_preview_world("golden-cathedral", "emerald-labyrinth", 0.0).unwrap();
        let mid = morph_preview_world("golden-cathedral", "emerald-labyrinth", 0.5).unwrap();
        let end = morph_preview_world("golden-cathedral", "emerald-labyrinth", 1.0).unwrap();
        assert_eq!(start.scene.formula, a.scene.formula);
        assert_eq!(end.scene.formula, b.scene.formula);
        // Cross-formula morph is marked experimental and stays valid at midpoint.
        assert!(mid.scene.experimental);
        assert!(mid.scene.camera.position.iter().all(|v| v.is_finite()));
        assert!(mid.scene.lighting.exposure.is_finite());
        assert!(mid.scene.palette.iter().flatten().all(|v| v.is_finite()));
        // Out-of-range t is clamped.
        let under = morph_preview_world("golden-cathedral", "emerald-labyrinth", -5.0).unwrap();
        let over = morph_preview_world("golden-cathedral", "emerald-labyrinth", 5.0).unwrap();
        assert_eq!(under.scene.formula, a.scene.formula);
        assert_eq!(over.scene.formula, b.scene.formula);
        // Unknown ids return None instead of panicking.
        assert!(morph_preview_world("does-not-exist", "emerald-labyrinth", 0.5).is_none());
    }
}
