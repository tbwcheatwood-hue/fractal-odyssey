//! Application state, navigation runtime, timeline/capture orchestration and
//! persistence for the desktop app. UI drawing lives in `ui.rs` / `ui_modals.rs`.

use crate::ai::{AiCancel, AiProposal, AiProvider, AiTask};
use crate::export::{self, AdapterSummary, ExportControl, ExportDevice, ExportRenderer};
use crate::gpu::{EffectiveRender, GpuUniforms, LiveRenderer, PostUniform};
use crate::model::*;
use crate::navigation::{NavMode, OrbitState, PrecisionGuard};
use crate::state::document::{CustomFormulaRef, PresetMorph};
use crate::state::history::History;
use crate::storage;
use crate::worlds::{self, RandomLocks};
use eframe::egui;
use egui::TextureHandle;
use glam::Vec3;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// Winit chooses Wayland on Linux when WAYLAND_DISPLAY or WAYLAND_SOCKET is
/// set (not empty), and X11 otherwise. Used only to pick the cursor grab mode.
fn wayland_display_present() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().any(|key| {
        std::env::var_os(key)
            .map(|v| !v.is_empty())
            .unwrap_or(false)
    })
}

pub(crate) const DISPLAY_FONT: &str = "display";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Modal {
    None,
    Gallery,
    TwoD,
    Capture,
    Journeys,
    Blend,
    Settings,
    Tutorial,
    Ai,
    AiLab,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RightTab {
    Formula,
    Material,
    Lighting,
    Camera,
    Animation,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CaptureKind {
    Still,
    Video,
    Frames,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AiWorkerKind {
    None,
    Models,
    Test,
    Proposal,
}

#[allow(clippy::large_enum_variant)]
pub(crate) enum AiResult {
    Models {
        result: Result<Vec<String>, String>,
        host: String,
        elapsed_ms: u64,
    },
    Test {
        result: Result<String, String>,
        host: String,
        elapsed_ms: u64,
    },
    Proposal {
        result: Result<AiProposal, String>,
        host: String,
        elapsed_ms: u64,
    },
}

pub(crate) struct ThumbRequest {
    pub scene: ScenePreset,
    pub pose: CameraPose,
    pub path: PathBuf,
    pub id: String,
    pub time: f32,
}

/// Request for one 128x128 AI probe preview used as a Gallery thumbnail.
pub(crate) struct AiPreviewRequest {
    pub id: String,
    pub spec: crate::ai_fractal::AiFractalSpec,
}

pub(crate) struct ThumbWorker {
    pub tx: Sender<ThumbRequest>,
    pub rx: Receiver<(String, PathBuf, Result<(), String>)>,
}

impl ThumbWorker {
    pub(crate) fn spawn(device_index: u32) -> Self {
        let (tx, job_rx) = channel::<ThumbRequest>();
        let (done_tx, rx) = channel::<(String, PathBuf, Result<(), String>)>();
        std::thread::spawn(move || {
            let device = match ExportDevice::new(device_index) {
                Ok(d) => d,
                Err(e) => {
                    for job in job_rx {
                        let _ = done_tx.send((job.id, job.path, Err(e.clone())));
                    }
                    return;
                }
            };
            let mut renderer: Option<ExportRenderer> = None;
            for job in job_rx {
                if renderer.is_none() {
                    renderer = Some(ExportRenderer::new(&device.device, &device.queue));
                }
                let mut scene = job.scene.clone();
                let base = scene.fractal.iterations;
                worlds::apply_quality(&mut scene, QualityPreset::Balanced, base);
                let effective = EffectiveRender::from_scene(&scene, false, false);
                let control = ExportControl::new();
                let result = match renderer.as_mut() {
                    Some(r) => r
                        .render_image(
                            &scene,
                            &effective,
                            &job.pose,
                            job.time,
                            640,
                            360,
                            10,
                            1,
                            &control,
                            &mut |_, _| {},
                        )
                        .and_then(|img| {
                            if let Some(parent) = job.path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            img.save(&job.path)
                                .map_err(|e| format!("Could not save thumbnail: {e}"))
                        }),
                    None => Err("Thumbnail renderer was not created.".into()),
                };
                let _ = done_tx.send((job.id, job.path.clone(), result));
            }
        });
        Self { tx, rx }
    }
}

pub(crate) struct ThumbDecodeResult {
    pub id: String,
    pub result: Result<(usize, usize, Vec<u8>), String>,
}

/// One background PNG decoder for gallery thumbnails.
pub(crate) fn spawn_thumb_decoder() -> (Sender<(String, PathBuf)>, Receiver<ThumbDecodeResult>) {
    let (job_tx, job_rx) = channel::<(String, PathBuf)>();
    let (done_tx, done_rx) = channel::<ThumbDecodeResult>();
    std::thread::spawn(move || {
        for (id, path) in job_rx {
            let result = image::open(&path)
                .map(|img| {
                    let rgba = img.to_rgba8();
                    (
                        rgba.width() as usize,
                        rgba.height() as usize,
                        rgba.into_raw(),
                    )
                })
                .map_err(|e| e.to_string());
            if done_tx.send(ThumbDecodeResult { id, result }).is_err() {
                break;
            }
        }
    });
    (job_tx, done_rx)
}

struct SaveJob {
    project: Project,
    done: Option<Sender<Result<(), String>>>,
}

/// Coalescing background project writer. Queued saves collapse into the latest
/// snapshot before serialization and disk work happen on the worker thread.
pub(crate) struct SaveWorker {
    tx: Sender<SaveJob>,
    rx: Receiver<Result<(), String>>,
}

impl SaveWorker {
    pub(crate) fn spawn() -> Self {
        let (tx, job_rx) = channel::<SaveJob>();
        let (result_tx, rx) = channel::<Result<(), String>>();
        std::thread::spawn(move || {
            while let Ok(first) = job_rx.recv() {
                let mut project = first.project;
                let mut waiters = Vec::new();
                if let Some(done) = first.done {
                    waiters.push(done);
                }
                while let Ok(job) = job_rx.try_recv() {
                    project = job.project;
                    if let Some(done) = job.done {
                        waiters.push(done);
                    }
                }
                let res = storage::save_project(&project).map(|_| ());
                for done in waiters {
                    let _ = done.send(res.clone());
                }
                let _ = result_tx.send(res);
            }
        });
        Self { tx, rx }
    }

    pub(crate) fn schedule(&self, project: Project) {
        let _ = self.tx.send(SaveJob {
            project,
            done: None,
        });
    }

    pub(crate) fn poll(&self) -> Option<Result<(), String>> {
        self.rx.try_recv().ok()
    }

    /// Queue the latest project and wait until that snapshot is written.
    pub(crate) fn flush(&self, project: Project) -> Result<(), String> {
        let (done_tx, done_rx) = channel();
        self.tx
            .send(SaveJob {
                project,
                done: Some(done_tx),
            })
            .map_err(|_| "The background save worker stopped.".to_string())?;
        done_rx
            .recv_timeout(Duration::from_secs(30))
            .map_err(|_| "Timed out while waiting for the project save.".to_string())?
    }
}

pub(crate) struct ActiveExport {
    pub control: ExportControl,
    pub handle: Option<std::thread::JoinHandle<Result<PathBuf, String>>>,
    pub kind: CaptureKind,
    pub label: String,
    pub path: PathBuf,
    pub notified: bool,
}

pub(crate) struct RecordingState {
    pub started: Instant,
    pub base_scene: ScenePreset,
    pub base_iterations: u32,
    pub keys: Vec<CameraKey>,
    pub last_t: f32,
    pub name: String,
}

pub(crate) struct TimelineState {
    pub keys: Vec<CameraKey>,
    pub scene_base: ScenePreset,
    pub duration: f32,
    pub time: f32,
    pub playing: bool,
    pub looped: bool,
    pub speed: f32,
    pub selected: Option<usize>,
    pub manual_edit: bool,
    pub name: String,
    pub journey_id: Option<String>,
}

impl TimelineState {
    pub fn empty(scene: &ScenePreset) -> Self {
        Self {
            keys: Vec::new(),
            scene_base: scene.clone(),
            duration: 12.0,
            time: 0.0,
            playing: false,
            looped: false,
            speed: 1.0,
            selected: None,
            manual_edit: false,
            name: "Timeline".into(),
            journey_id: None,
        }
    }
    pub fn last_t(&self) -> f32 {
        self.keys.iter().map(|k| k.t).fold(0.0f32, f32::max)
    }
    pub fn effective_duration(&self) -> f32 {
        self.duration.max(self.last_t()).max(0.1)
    }
}

pub struct FractalOdysseyApp {
    // ------------------------- persistent state -------------------------
    pub(crate) settings: AppSettings,
    pub(crate) project: Project,
    pub(crate) curated: Vec<WorldPreset>,
    pub(crate) known_adapters: Vec<AdapterSummary>,
    pub(crate) ffmpeg_status: Result<String, String>,
    pub(crate) data_dir_display: String,

    // ------------------------- working scene ----------------------------
    pub(crate) scene: ScenePreset,
    pub(crate) active_world_id: String,
    pub(crate) base_iterations: u32,
    pub(crate) world_start_scene: ScenePreset,
    pub(crate) world_start_iterations: u32,
    pub(crate) history: History<(ScenePreset, u32)>,
    pub(crate) history_idx: usize,
    pub(crate) last_content: ScenePreset,
    pub(crate) edit_dirty_since: Option<Instant>,
    pub(crate) project_dirty: bool,
    pub(crate) last_save: Instant,

    // ------------------------- modes & navigation -----------------------
    pub(crate) mode: NavMode,
    pub(crate) velocity: Vec3,
    pub(crate) roll_vel: f32,
    pub(crate) orbit: OrbitState,
    pub(crate) precision: PrecisionGuard,
    pub(crate) pointer_locked: bool,
    /// True on X11/XWayland, where winit supports Confined but not Locked.
    pub(crate) pointer_lock_confined: bool,
    /// Skip the pointer delta produced by our own recenter warp.
    pub(crate) look_warp_pending: bool,
    pub(crate) fullscreen: bool,
    pub(crate) typing_last_frame: bool,
    pub(crate) modal: Modal,
    pub(crate) right_tab: RightTab,
    pub(crate) right_open: bool,
    pub(crate) left_open: bool,
    pub(crate) ui_hidden: bool,
    pub(crate) hint_until: Instant,
    pub(crate) tutorial_page: usize,

    // ------------------------- guided mode -------------------------------
    pub(crate) guided_keys: Vec<CameraKey>,
    pub(crate) guided_duration: f32,
    pub(crate) guided_loop: bool,
    pub(crate) guided_time: f32,
    pub(crate) guided_speed: f32,
    pub(crate) guided_playing: bool,
    pub(crate) guided_base: ScenePreset,
    pub(crate) guided_name: String,

    // ------------------------- cinematic mode ----------------------------
    pub(crate) timeline: TimelineState,
    pub(crate) recording: Option<RecordingState>,

    // ------------------------- ambient mode ------------------------------
    pub(crate) ambient_active: bool,
    pub(crate) ambient_paused: bool,
    pub(crate) ambient_time: f32,
    pub(crate) ambient_base: Option<ScenePreset>,

    // ------------------------- sculpting tools ---------------------------
    pub(crate) random_locks: RandomLocks,
    pub(crate) random_seed: String,
    pub(crate) slot_a: (ScenePreset, u32),
    pub(crate) slot_b: (ScenePreset, u32),
    pub(crate) blend_scenes: Vec<(String, ScenePreset)>,
    pub(crate) blend_left: usize,
    pub(crate) blend_right: usize,
    pub(crate) blend_t: f32,
    pub(crate) blend_preview: bool,
    pub(crate) blend_original: Option<(ScenePreset, u32)>,

    // ------------------------- bookmarks / scene names -------------------
    pub(crate) bookmark_name: String,
    pub(crate) favorite_name: String,

    // ------------------------- timeline UI -------------------------------
    pub(crate) timeline_journey_name: String,

    // ------------------------- 2D gallery --------------------------------
    pub(crate) two_d_scenes: Vec<ScenePreset>,

    // ------------------------- capture studio ----------------------------
    pub(crate) capture_kind: CaptureKind,
    pub(crate) cap_width: u32,
    pub(crate) cap_height: u32,
    pub(crate) cap_samples: u32,
    pub(crate) cap_ss: u32,
    pub(crate) cap_fps: u32,
    pub(crate) cap_duration: f32,
    pub(crate) cap_path: String,
    pub(crate) cap_path_edited: bool,
    pub(crate) active_export: Option<ActiveExport>,
    pub(crate) last_export_note: String,

    // ------------------------- gallery / thumbnails ----------------------
    pub(crate) cap_tile_size: u32,
    pub(crate) cap_motion_blur: u32,
    pub(crate) gallery_filter_custom: bool,
    pub(crate) gallery_search: String,
    pub(crate) gallery_tex: HashMap<String, TextureHandle>,
    pub(crate) ai_preview_tex: HashMap<u64, TextureHandle>,
    pub(crate) gallery_failed: HashSet<String>,
    pub(crate) gallery_errors: HashMap<String, String>,
    pub(crate) thumb_requested: HashSet<String>,
    pub(crate) thumb_worker: Option<ThumbWorker>,
    pub(crate) thumb_decode_tx: Sender<(String, PathBuf)>,
    pub(crate) thumb_decode_rx: Receiver<ThumbDecodeResult>,
    pub(crate) worlds_cache: Vec<WorldPreset>,

    // ------------------------- AI director -------------------------------
    pub(crate) ai_provider: AiProvider,
    pub(crate) ai_base: String,
    pub(crate) ai_model: String,
    pub(crate) ai_models: Vec<String>,
    pub(crate) ai_models_status: String,
    pub(crate) ai_task: AiTask,
    pub(crate) ai_busy: bool,
    pub(crate) ai_pending: AiWorkerKind,
    pub(crate) ai_status: String,
    pub(crate) ai_error: Option<String>,
    pub(crate) ai_proposal: Option<AiProposal>,
    pub(crate) ai_undo: Option<(ScenePreset, u32)>,
    pub(crate) ai_last_note: String,
    /// Optional API key for non-local or authenticated local endpoints (sent as Bearer).
    pub(crate) ai_api_key: String,
    /// Opt-in to LAN, HTTPS and cloud endpoints. False keeps loopback-only safety.
    pub(crate) ai_allow_remote: bool,
    /// Optional PEM CA certificate file trusted for opted-in HTTPS endpoints.
    pub(crate) ai_ca_cert_path: String,
    /// Last connection test result shown in the AI screens.
    pub(crate) ai_test_status: String,
    /// Recent AI request log entries (host, status, time; never API keys).
    pub(crate) ai_request_log: Vec<String>,
    /// HTTP timeout in seconds for AI requests.
    pub(crate) ai_timeout_s: u64,
    /// When true, VLM mode attaches a downscaled viewport image to the chat message.
    pub(crate) ai_vlm: bool,
    /// True while waiting to request a viewport screenshot for VLM feedback.
    pub(crate) ai_vision_requested: bool,
    /// True after a screenshot request was sent and before its event arrives.
    pub(crate) ai_vision_waiting: bool,
    /// Frame counter for the VLM screenshot timeout.
    pub(crate) ai_vision_frames: u32,
    // ------------------------- AI Fractal Lab -----------------------------
    pub(crate) ai_lab: crate::ai_fractal::lab::AiLabState,
    pub(crate) ai_lab_probe_tx: Sender<crate::ai_fractal::ProbeRequest>,
    pub(crate) ai_lab_probe_rx: Receiver<crate::ai_fractal::ProbeRequest>,
    pub(crate) ai_lab_progress_rx: Option<Receiver<crate::ai_fractal::GenerationProgress>>,
    pub(crate) ai_preview_tx: Sender<AiPreviewRequest>,
    pub(crate) ai_preview_rx: Receiver<AiPreviewRequest>,
    pub(crate) ai_preview_done: Vec<(String, crate::ai_fractal::probe::ProbePreview)>,
    pub(crate) ai_tx: Sender<AiResult>,
    pub(crate) ai_rx: Receiver<AiResult>,
    pub(crate) ai_cancel: Option<AiCancel>,
    pub(crate) ai_models_cancel: Option<AiCancel>,
    pub(crate) ffmpeg_rx: Receiver<Result<String, String>>,
    pub(crate) save_worker: SaveWorker,

    // ------------------------- rendering runtime -------------------------
    pub(crate) anim_time: f32,
    pub(crate) last_frame: Instant,
    pub(crate) fps_smooth: f32,
    pub(crate) frame_ms_smooth: f32,
    pub(crate) moving_now: bool,
    pub(crate) adapt_scale: f32,
    pub(crate) adapt_checked: Instant,
    pub(crate) last_live: Option<(GpuUniforms, PostUniform, [u32; 2])>,
    pub(crate) viewport_rect: egui::Rect,
    pub(crate) viewport_px: [u32; 2],
    pub(crate) gpu_primary_line: String,
    pub(crate) gpu_primary_info: String,
    pub(crate) live_samples_now: u32,
    pub(crate) live_samples_target: u32,
    pub(crate) live_dispatch_ms: f32,
    pub(crate) gpu_device_lost: bool,
    pub(crate) last_high_contrast: bool,
    pub(crate) last_reduced_motion: bool,

    // ------------------------- toast --------------------------------------
    pub(crate) toast_msg: Option<(String, Instant)>,
    pub(crate) last_blocked_toast: Instant,
    pub(crate) last_autosave_error: Option<String>,

    // ------------------------- shared document metadata ------------------
    pub(crate) preset_morph: Option<PresetMorph>,
    pub(crate) custom_formula: Option<CustomFormulaRef>,
}

impl FractalOdysseyApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, String> {
        let (mut project, fixes, load_err) = storage::load_project();
        let settings = project.settings.clone();
        let curated = worlds::curated_worlds();
        let two_d_scenes = worlds::gallery_2d_scenes();

        crate::ui::setup_fonts(&cc.egui_ctx);
        crate::ui::setup_style(&cc.egui_ctx, &settings);

        // Primary GPU: register the live renderer inside egui-wgpu.
        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .ok_or("This build needs the wgpu backend. Start the app without --no-gpu options.")?;
        let adapter_info = render_state.adapter.get_info();
        let mut live = LiveRenderer::new(
            &render_state.device,
            &render_state.queue,
            adapter_info.clone(),
            render_state.target_format,
            None,
        );
        live.sample_index = 0;
        render_state
            .renderer
            .write()
            .callback_resources
            .insert(live);
        let gpu_primary_line = format!(
            "{} · {:?} · {}",
            adapter_info.name,
            adapter_info.backend,
            if adapter_info.driver_info.is_empty() {
                "wgpu".to_string()
            } else {
                adapter_info.driver_info.clone()
            }
        );
        let gpu_primary_info = format!(
            "Primary viewport: {} · backend {:?} · type {:?} · driver {} {}",
            adapter_info.name,
            adapter_info.backend,
            adapter_info.device_type,
            adapter_info.driver,
            adapter_info.driver_info
        );

        let known_adapters = export::list_adapters();
        let (ffmpeg_tx, ffmpeg_rx) = channel();
        let ffmpeg_bin = export::ffmpeg_binary();
        std::thread::spawn(move || {
            let _ = ffmpeg_tx.send(export::check_ffmpeg(&ffmpeg_bin));
        });
        let ffmpeg_status = Err("Checking FFmpeg availability…".into());

        let (ai_tx, ai_rx) = channel::<AiResult>();
        let (ai_lab_probe_tx, ai_lab_probe_rx) = channel();
        let (ai_preview_tx, ai_preview_rx) = channel::<AiPreviewRequest>();
        let (thumb_decode_tx, thumb_decode_rx) = spawn_thumb_decoder();
        let worlds_cache = worlds::all_worlds();
        let now = Instant::now();
        let placeholder_scene = ScenePreset::default();
        let mut app = Self {
            settings: settings.clone(),
            project: project.clone(),
            curated,
            known_adapters,
            ffmpeg_status,
            data_dir_display: storage::data_dir().display().to_string(),
            scene: placeholder_scene.clone(),
            active_world_id: String::new(),
            base_iterations: 12,
            world_start_scene: placeholder_scene.clone(),
            world_start_iterations: 12,
            history: History::from_vec(vec![(placeholder_scene.clone(), 12)]),
            history_idx: 0,
            last_content: placeholder_scene.clone(),
            edit_dirty_since: None,
            project_dirty: false,
            last_save: now,
            mode: NavMode::FreeFlight,
            velocity: Vec3::ZERO,
            roll_vel: 0.0,
            orbit: OrbitState::from_pose(&placeholder_scene.camera, Vec3::ZERO),
            precision: PrecisionGuard::default(),
            pointer_locked: false,
            pointer_lock_confined: !wayland_display_present(),
            look_warp_pending: false,
            fullscreen: false,
            typing_last_frame: false,
            modal: Modal::None,
            right_tab: RightTab::Formula,
            right_open: true,
            left_open: false,
            ui_hidden: false,
            hint_until: now,
            tutorial_page: 0,
            guided_keys: Vec::new(),
            guided_duration: 26.0,
            guided_loop: true,
            guided_time: 0.0,
            guided_speed: 1.0,
            guided_playing: false,
            guided_base: placeholder_scene.clone(),
            guided_name: String::new(),
            timeline: TimelineState::empty(&placeholder_scene),
            recording: None,
            ambient_active: false,
            ambient_paused: false,
            ambient_time: 0.0,
            ambient_base: None,
            random_locks: RandomLocks::default(),
            random_seed: String::new(),
            slot_a: (placeholder_scene.clone(), 12),
            slot_b: (placeholder_scene.clone(), 12),
            blend_scenes: Vec::new(),
            blend_left: 0,
            blend_right: 1,
            blend_t: 0.5,
            blend_preview: true,
            blend_original: None,
            bookmark_name: String::new(),
            favorite_name: String::new(),
            timeline_journey_name: String::new(),
            two_d_scenes,
            capture_kind: CaptureKind::Still,
            cap_width: settings.capture_resolution[0],
            cap_height: settings.capture_resolution[1],
            cap_samples: settings.capture_samples,
            cap_ss: settings.capture_supersample,
            cap_fps: settings.capture_fps,
            cap_duration: settings.capture_duration,
            cap_tile_size: crate::pipeline_contract::DEFAULT_EXPORT_TILE,
            cap_motion_blur: 1,
            cap_path: String::new(),
            cap_path_edited: false,
            active_export: None,
            last_export_note: String::new(),
            gallery_filter_custom: false,
            gallery_search: String::new(),
            gallery_tex: HashMap::new(),
            ai_preview_tex: HashMap::new(),
            gallery_failed: HashSet::new(),
            gallery_errors: HashMap::new(),
            thumb_requested: HashSet::new(),
            thumb_worker: None,
            thumb_decode_tx,
            thumb_decode_rx,
            worlds_cache,
            ai_provider: settings.ai_provider,
            ai_base: if settings.ai_base.trim().is_empty() {
                settings.ai_provider.default_base().into()
            } else {
                settings.ai_base.clone()
            },
            ai_model: if settings.ai_model.trim().is_empty() {
                settings.ai_provider.default_model().into()
            } else {
                settings.ai_model.clone()
            },
            ai_models: Vec::new(),
            ai_models_status: String::new(),
            ai_task: AiTask::Palette,
            ai_busy: false,
            ai_pending: AiWorkerKind::None,
            ai_status: String::new(),
            ai_error: None,
            ai_proposal: None,
            ai_undo: None,
            ai_last_note: String::new(),
            ai_api_key: String::new(),
            ai_allow_remote: settings.ai_allow_remote,
            ai_ca_cert_path: settings.ai_ca_cert_path.clone(),
            ai_test_status: String::new(),
            ai_request_log: Vec::new(),
            ai_timeout_s: settings.ai_timeout_s,
            ai_vlm: false,
            ai_vision_requested: false,
            ai_vision_waiting: false,
            ai_vision_frames: 0,
            ai_lab: crate::ai_fractal::lab::AiLabState::default(),
            ai_lab_probe_tx,
            ai_lab_probe_rx,
            ai_lab_progress_rx: None,
            ai_preview_tx,
            ai_preview_rx,
            ai_preview_done: Vec::new(),
            ai_tx,
            ai_rx,
            ai_cancel: None,
            ai_models_cancel: None,
            ffmpeg_rx,
            save_worker: SaveWorker::spawn(),
            anim_time: 0.0,
            last_frame: now,
            fps_smooth: 60.0,
            frame_ms_smooth: 16.7,
            moving_now: true,
            adapt_scale: 1.0,
            adapt_checked: now,
            last_live: None,
            viewport_rect: egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 720.0),
            ),
            viewport_px: [1280, 720],
            gpu_primary_line,
            gpu_primary_info,
            live_samples_now: 0,
            live_samples_target: 1,
            live_dispatch_ms: 0.0,
            gpu_device_lost: false,
            last_high_contrast: settings.high_contrast,
            last_reduced_motion: settings.reduced_motion,
            toast_msg: None,
            last_blocked_toast: now - Duration::from_secs(30),
            last_autosave_error: None,
            preset_morph: None,
            custom_formula: None,
        };

        // Restore previous working scene, or load a curated world on first run.
        if let Some(mut scene) = project.last_scene.take() {
            let fixes2 = scene.validate();
            app.scene = scene;
            app.base_iterations = app.scene.fractal.iterations;
            let wid = if !project.last_world_id.is_empty() {
                project.last_world_id.clone()
            } else {
                app.scene.id.clone()
            };
            app.active_world_id = wid.clone();
            app.world_start_scene = app
                .find_world(&wid)
                .map(|w| w.scene)
                .unwrap_or_else(|| app.scene.clone());
            app.world_start_iterations = app.world_start_scene.fractal.iterations;
            app.history.reset(
                (app.content_view(), app.base_iterations),
                &mut app.history_idx,
            );
            app.last_content = app.content_view();
            app.timeline = app.timeline_for_scene(&app.scene);
            app.guided_keys = app.guided_keys_for_active();
            app.guided_duration = app.timeline.duration.max(1.0);
            app.guided_name = app.timeline.name.clone();
            app.finish_scene_setup();
            if !fixes2.is_empty() {
                app.toast("Restored the last scene. Some values were clamped to safe ranges.");
            }
            app.project = project;
            app.project.settings = app.settings.clone();
        } else {
            let preferred = [
                project.last_world_id.clone(),
                settings.last_world_id.clone(),
            ];
            let first = app
                .curated
                .first()
                .map(|w| w.id.clone())
                .unwrap_or_else(|| "golden-cathedral".into());
            let id = preferred
                .into_iter()
                .find(|id| !id.is_empty() && app.find_world(id).is_some())
                .unwrap_or(first);
            app.load_world(&id);
            app.project_dirty = false;
        }
        if !settings.tutorial_seen {
            app.modal = Modal::Tutorial;
        }
        if !fixes.is_empty() {
            app.toast("Some project fields were clamped while loading.");
        }
        if let Some(err) = load_err {
            app.toast(err);
        }
        app.init_capture_path_default();
        if app.ai_lab_restore_draft() {
            app.toast("Recovered the AI Lab draft and last pending proposal.");
        }
        Ok(app)
    }

    fn finish_scene_setup(&mut self) {
        self.scene.validate();
        self.precision.reset(&self.scene.camera);
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.mode = NavMode::FreeFlight;
        self.recording = None;
        self.timeline = self.timeline_for_scene(&self.scene);
    }

    pub(crate) fn orbit_target_default(&self) -> Vec3 {
        if self.scene.formula == FormulaId::Julia3D {
            Vec3::new(
                self.scene.fractal.offset[0] * 0.3,
                self.scene.fractal.offset[1] * 0.3,
                self.scene.fractal.offset[2] * 0.3,
            )
        } else {
            Vec3::ZERO
        }
    }

    pub(crate) fn content_view(&self) -> ScenePreset {
        let mut c = self.scene.clone();
        c.camera = CameraPose::default();
        c.palette_offset = 0.0;
        c.render = RenderSettings::default();
        c
    }

    /// Refresh the morph-world list only when world presets change.
    pub(crate) fn refresh_world_cache(&mut self) {
        self.worlds_cache = worlds::all_worlds();
    }

    pub(crate) fn find_world(&self, id: &str) -> Option<WorldPreset> {
        self.curated
            .iter()
            .chain(self.project.custom_worlds.iter())
            .find(|w| w.id == id)
            .cloned()
    }

    pub(crate) fn all_world_ids(&self) -> Vec<(String, String, bool)> {
        self.curated
            .iter()
            .map(|w| (w.id.clone(), w.name.clone(), false))
            .chain(
                self.project
                    .custom_worlds
                    .iter()
                    .map(|w| (w.id.clone(), w.name.clone(), true)),
            )
            .collect()
    }

    pub(crate) fn active_world_name(&self) -> String {
        self.find_world(&self.active_world_id)
            .map(|w| w.name)
            .unwrap_or_else(|| self.scene.name.clone())
    }

    pub(crate) fn toast(&mut self, msg: impl Into<String>) {
        self.toast_msg = Some((msg.into(), Instant::now()));
    }

    pub(crate) fn timeline_for_scene(&self, scene: &ScenePreset) -> TimelineState {
        // Prefer the active world's curated guided path when the scene matches it.
        if let Some(w) = self.find_world(&self.active_world_id) {
            if w.scene.formula == scene.formula
                && !w.guided_path.is_empty()
                && !scene.formula.is_2d()
            {
                let mut t = TimelineState::empty(scene);
                t.keys = w.guided_path.clone();
                t.duration = w.guided_duration.max(1.0);
                t.looped = w.guided_loop;
                t.name = format!("{} — guided path", w.name);
                t.time = 0.0;
                return t;
            }
        }
        let mut t = TimelineState::empty(scene);
        let keys = worlds::auto_guided_path(scene);
        if keys.len() >= 2 {
            t.duration = keys.last().map(|k| k.t).unwrap_or(26.0);
            t.keys = keys;
            t.looped = true;
            t.name = format!("{} — auto orbit", scene.name);
        }
        t
    }

    pub(crate) fn guided_keys_for_active(&self) -> Vec<CameraKey> {
        if let Some(w) = self.find_world(&self.active_world_id) {
            if w.scene.formula == self.scene.formula && !w.guided_path.is_empty() {
                return w.guided_path.clone();
            }
        }
        worlds::auto_guided_path(&self.scene)
    }

    pub(crate) fn deapply_eval(scene: &mut ScenePreset, eval: &EvaluatedKey) {
        scene.fractal.power = (scene.fractal.power - eval.power_delta).clamp(2.0, 16.0);
        scene.fractal.fold = (scene.fractal.fold - eval.fold_delta).clamp(0.05, 3.0);
        scene.fractal.scale =
            (scene.fractal.scale / (1.0 + eval.scale_delta).max(0.2)).clamp(0.5, 4.0);
        scene.lighting.fog_density =
            (scene.lighting.fog_density / (1.0 + eval.fog_delta).max(0.2)).clamp(0.0, 1.0);
        scene.lighting.exposure = (scene.lighting.exposure - eval.exposure_delta).clamp(0.1, 5.0);
        scene.lighting.key_azimuth =
            wrap_deg(scene.lighting.key_azimuth - eval.light_azimuth_delta, 0.0);
        scene.palette_offset = 0.0;
    }

    #[cfg(test)]
    pub(crate) fn new_headless_for_tests() -> Self {
        let now = Instant::now();
        let settings = AppSettings::default();
        let project = Project::default();
        let scene = ScenePreset::default();
        let (ai_tx, ai_rx) = channel::<AiResult>();
        let (probe_tx, probe_rx) = channel();
        let (preview_tx, preview_rx) = channel::<AiPreviewRequest>();
        let (thumb_decode_tx, _thumb_job_rx) = channel::<(String, PathBuf)>();
        let (_thumb_done_tx, thumb_decode_rx) = channel::<ThumbDecodeResult>();
        let (_ffmpeg_tx, ffmpeg_rx) = channel();
        let (save_tx, _save_rx) = channel::<SaveJob>();
        let (save_done_tx, save_done_rx) = channel::<Result<(), String>>();
        let _ = save_done_tx;
        Self {
            settings: settings.clone(),
            project,
            curated: worlds::curated_worlds(),
            known_adapters: Vec::new(),
            ffmpeg_status: Err("not checked in tests".into()),
            data_dir_display: storage::data_dir().display().to_string(),
            scene: scene.clone(),
            active_world_id: String::new(),
            base_iterations: 12,
            world_start_scene: scene.clone(),
            world_start_iterations: 12,
            history: History::from_vec(vec![(scene.clone(), 12)]),
            history_idx: 0,
            last_content: scene.clone(),
            edit_dirty_since: None,
            project_dirty: false,
            last_save: now,
            mode: NavMode::FreeFlight,
            velocity: Vec3::ZERO,
            roll_vel: 0.0,
            orbit: OrbitState::from_pose(&scene.camera, Vec3::ZERO),
            precision: PrecisionGuard::default(),
            pointer_locked: false,
            pointer_lock_confined: true,
            look_warp_pending: false,
            fullscreen: false,
            typing_last_frame: false,
            modal: Modal::None,
            right_tab: RightTab::Formula,
            right_open: true,
            left_open: false,
            ui_hidden: false,
            hint_until: now,
            tutorial_page: 0,
            guided_keys: Vec::new(),
            guided_duration: 26.0,
            guided_loop: true,
            guided_time: 0.0,
            guided_speed: 1.0,
            guided_playing: false,
            guided_base: scene.clone(),
            guided_name: String::new(),
            timeline: TimelineState::empty(&scene),
            recording: None,
            ambient_active: false,
            ambient_paused: false,
            ambient_time: 0.0,
            ambient_base: None,
            random_locks: RandomLocks::default(),
            random_seed: String::new(),
            slot_a: (scene.clone(), 12),
            slot_b: (scene.clone(), 12),
            blend_scenes: Vec::new(),
            blend_left: 0,
            blend_right: 1,
            blend_t: 0.5,
            blend_preview: true,
            blend_original: None,
            bookmark_name: String::new(),
            favorite_name: String::new(),
            timeline_journey_name: String::new(),
            two_d_scenes: Vec::new(),
            capture_kind: CaptureKind::Still,
            cap_width: 1280,
            cap_height: 720,
            cap_samples: 16,
            cap_ss: 1,
            cap_fps: 30,
            cap_duration: 8.0,
            cap_path: String::new(),
            cap_path_edited: false,
            active_export: None,
            last_export_note: String::new(),
            cap_tile_size: crate::pipeline_contract::DEFAULT_EXPORT_TILE,
            cap_motion_blur: 1,
            gallery_filter_custom: false,
            gallery_search: String::new(),
            gallery_tex: HashMap::new(),
            ai_preview_tex: HashMap::new(),
            gallery_failed: HashSet::new(),
            gallery_errors: HashMap::new(),
            thumb_requested: HashSet::new(),
            thumb_worker: None,
            thumb_decode_tx,
            thumb_decode_rx,
            worlds_cache: Vec::new(),
            ai_provider: settings.ai_provider,
            ai_base: settings.ai_base.clone(),
            ai_model: settings.ai_model.clone(),
            ai_models: Vec::new(),
            ai_models_status: String::new(),
            ai_task: AiTask::Palette,
            ai_busy: false,
            ai_pending: AiWorkerKind::None,
            ai_status: String::new(),
            ai_error: None,
            ai_proposal: None,
            ai_undo: None,
            ai_last_note: String::new(),
            ai_api_key: String::new(),
            ai_allow_remote: settings.ai_allow_remote,
            ai_ca_cert_path: settings.ai_ca_cert_path.clone(),
            ai_test_status: String::new(),
            ai_request_log: Vec::new(),
            ai_timeout_s: settings.ai_timeout_s,
            ai_vlm: false,
            ai_vision_requested: false,
            ai_vision_waiting: false,
            ai_vision_frames: 0,
            ai_lab: crate::ai_fractal::lab::AiLabState::default(),
            ai_lab_probe_tx: probe_tx,
            ai_lab_probe_rx: probe_rx,
            ai_lab_progress_rx: None,
            ai_preview_tx: preview_tx,
            ai_preview_rx: preview_rx,
            ai_preview_done: Vec::new(),
            ai_tx,
            ai_rx,
            ai_cancel: None,
            ai_models_cancel: None,
            ffmpeg_rx,
            save_worker: SaveWorker {
                tx: save_tx,
                rx: save_done_rx,
            },
            anim_time: 0.0,
            last_frame: now,
            fps_smooth: 60.0,
            frame_ms_smooth: 16.7,
            moving_now: true,
            adapt_scale: 1.0,
            adapt_checked: now,
            last_live: None,
            viewport_rect: egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 720.0),
            ),
            viewport_px: [1280, 720],
            gpu_primary_line: "headless test".into(),
            gpu_primary_info: String::new(),
            live_samples_now: 0,
            live_samples_target: 1,
            live_dispatch_ms: 0.0,
            gpu_device_lost: false,
            last_high_contrast: false,
            last_reduced_motion: false,
            toast_msg: None,
            last_blocked_toast: now,
            last_autosave_error: None,
            preset_morph: None,
            custom_formula: None,
        }
    }

    pub(crate) fn init_capture_path_default(&mut self) {
        if self.cap_path_edited && !self.cap_path.is_empty() {
            return;
        }
        let dir = if self.settings.last_export_dir.trim().is_empty() {
            storage::exports_dir()
        } else {
            PathBuf::from(self.settings.last_export_dir.trim())
        };
        let stamp = short_hash(&format!("{}-{}", self.scene.id, now_ms()));
        let name = match self.capture_kind {
            CaptureKind::Still => format!("{}-{}.png", self.scene.id, stamp),
            CaptureKind::Video => format!("{}-{}.mp4", self.scene.id, stamp),
            CaptureKind::Frames => format!("frames-{}", stamp),
        };
        self.cap_path = dir.join(name).display().to_string();
        self.cap_path_edited = false;
    }
}
