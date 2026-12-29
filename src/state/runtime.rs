//! Transient, non-serializable runtime state: input capture, hover and GPU/UI
//! handles. Nothing in this module is written to `project.json`.

/// Input and UI transient state. The app embeds one `RuntimeState`; persistent
/// values live in `SceneDocument`, `Project` and `AppSettings`.
#[derive(Clone, Debug, Default)]
pub struct RuntimeState {
    pub pointer_locked: bool,
    /// True on X11/XWayland, where winit supports Confined but not Locked.
    pub pointer_lock_confined: bool,
    /// Skip the pointer delta produced by our own recenter warp.
    pub look_warp_pending: bool,
    pub typing: bool,
    pub fullscreen: bool,
    pub ui_hidden: bool,
    pub modal_open: bool,
    pub hovered_world: Option<String>,
    /// Last cursor position in viewport pixels, for drag/hover logic.
    pub last_cursor_px: Option<[f32; 2]>,
}
