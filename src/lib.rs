//! FRACTAL ODYSSEY — Infinite Worlds.
//!
//! Layering:
//! - `model`: serializable contracts and validation (scene, camera, timeline, project).
//! - `fractal`: CPU reference distance estimators and 2D iteration.
//! - `worlds`: curated worlds, palettes, quality profiles, guided paths, random generation.
//! - `navigation`: camera basis, orbit, precision guard, ambient drift.
//! - `gpu`: accumulation uniforms and the live egui-wgpu render callback.
//! - `export`: independent-device tiled still/frame/video export.
//! - `storage`: local project persistence.
//! - `ai`: optional local LM Studio / Ollama proposal client with strict validation.
//! - `app` + `ui*`: desktop state, navigation runtime, timeline, capture jobs and interface.

pub mod ai;
pub mod app;
mod app_ops;
mod app_ops2;
mod app_runtime;
pub mod export;
pub mod fractal;
pub mod gpu;
pub mod model;
pub mod navigation;
pub mod storage;
mod ui;
mod ui_modals;
mod ui_modals2;
mod ui_modals3;
mod ui_right;
mod ui_right2;
mod tour;
pub mod worlds;
