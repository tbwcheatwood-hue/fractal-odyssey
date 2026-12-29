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
pub mod ai_fractal;
pub mod app;
pub mod commands;
pub mod export;
pub mod fractal;
pub mod gpu;
pub mod model;
pub mod navigation;
pub mod pipeline_contract;
pub mod shaders;
pub mod state;
pub mod storage;
mod tour;
mod ui;
pub mod worlds;
