//! AI Fractal Lab: genome fold stacks, sandboxed custom WGSL, validation,
//! offscreen probes, generation retries, persistence and UI integration.

pub mod generator;
pub mod genome;
pub mod lab;
pub mod persistence;
pub mod presets;
pub mod probe;
pub mod prompts;
pub mod sandbox;
pub mod schema;
pub mod wgsl_template;

pub use schema::*;
