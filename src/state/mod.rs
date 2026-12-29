//! Domain state modules: serializable document, camera, fractal, render,
//! timeline, history, transient runtime state and command dispatch.
//! Built on the stable contracts in `crate::commands` and
//! `crate::pipeline_contract`.

pub mod camera;
pub mod dispatch;
pub mod document;
pub mod fractal;
pub mod history;
pub mod playback;
pub mod render;
pub mod runtime;
pub mod runtime_glue;
pub mod scene;
pub mod timeline;

pub use document::{CustomFormulaRef, PresetMorph, SceneDocument, SCENE_DOCUMENT_SCHEMA_VERSION};
pub use runtime::RuntimeState;
