//! Typed application commands. UI interactions are expressed as `AppCommand`
//! values and routed through the single dispatch method on `FractalOdysseyApp`
//! (`dispatch(ctx, AppCommand)`), which is implemented in `state::dispatch`.

use crate::model::{
    AppSettings, CameraKey, CameraPose, FormulaId, FractalParams, Lighting, Material,
    QualityPreset, RenderSettings, SceneAnimation, ScenePreset,
};
use crate::navigation::NavMode;

/// Timeline and journey editing operations. Handled by the timeline domain
/// module; all timeline edits share the history/undo rules of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum TimelineCommand {
    PlayPause,
    Restart,
    SetTime(f32),
    Scrub(f32),
    SetSpeed(f32),
    SetLoop(bool),
    SetManualEdit(bool),
    ReplaceSelectedKey(Box<CameraKey>),
    SelectKey(Option<usize>),
    CaptureKeyHere,
    UpdateSelectedFromCamera,
    DeleteSelected,
    SaveJourney {
        name: String,
    },
    LoadJourney(usize),
    ToggleJourneyLoop(usize),
    DeleteJourney(usize),
    ResetWorldPath,
    StartRecording,
    StopRecording {
        install_on_timeline: bool,
    },
    /// Interpolate the current scene between two worlds over the timeline.
    SetMorphTarget {
        from: String,
        to: String,
        t: f32,
        playing: bool,
    },
}

/// One typed command. Commands are atomic: they either apply as a whole or
/// are rejected after validation, without partially changing the scene.
#[derive(Clone, Debug)]
pub enum AppCommand {
    // History
    Undo,
    Redo,

    // Navigation, camera and modes
    SetMode(NavMode),
    LookDelta {
        dx: f32,
        dy: f32,
    },
    SetCamera(Box<CameraPose>),
    ResetCamera,
    Reset2DView,
    SaveBookmark,
    GotoBookmark(usize),
    DeleteBookmark(usize),
    MarkSafePosition,
    ToggleGhostFlight,

    // Worlds and presets
    LoadWorld(String),
    LoadScene(Box<ScenePreset>),
    Preview2DScene(usize),
    ResetWorld,
    SetQuality(QualityPreset),
    SurpriseMe,
    SaveFavorite,
    DeleteCustomWorld(String),
    /// Smoothly interpolate between two named worlds. `t = 0` is `from`,
    /// `t = 1` is `to`. The pair is validated with `worlds::interpolate_presets`.
    SetPresetMorph {
        from: String,
        to: String,
        t: f32,
        playing: bool,
    },
    ClearPresetMorph,

    // Fractal, material, lighting and render-post parameters
    SetFormula(FormulaId),
    SetFractal(Box<FractalParams>),
    SetMaterial(Box<Material>),
    SetLighting(Box<Lighting>),
    SetRender(Box<RenderSettings>),
    SetSceneAnimation(Box<SceneAnimation>),
    SetPalette {
        name: String,
        colors: [[f32; 3]; 6],
    },
    SetPaletteOffset(f32),
    /// Validate and install app settings edited in the Settings or Camera UI.
    SetSettings(Box<AppSettings>),

    // Timeline / cinematic journey
    Timeline(TimelineCommand),

    // AI and custom formula patches (always validated before dispatch)
    /// Apply a complete validated scene (AI proposal or morph result) as one
    /// undoable change.
    ApplyScenePatch {
        summary: String,
        scene: Box<ScenePreset>,
    },
    AiUndo,
    /// Install a custom WGSL distance-estimator snippet that already passed
    /// `worlds::validate_custom_formula` (naga syntax + validation).
    SetCustomFormula {
        name: String,
        source: String,
    },
    ClearCustomFormula,
}
