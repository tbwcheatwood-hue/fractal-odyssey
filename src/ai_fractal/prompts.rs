//! Compact JSON-only prompts and few-shot examples for the AI Fractal Lab.

use super::schema::*;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};

const MAX_VIEWPORT_PNG_BYTES: usize = 8 * 1024 * 1024;

pub fn decode_viewport_png_b64(b64: &str) -> Result<Vec<u8>, String> {
    let raw = b64.trim();
    let payload = raw
        .strip_prefix("data:image/png;base64,")
        .or_else(|| raw.split_once(',').map(|(_, rest)| rest))
        .unwrap_or(raw);
    if payload.len() > MAX_VIEWPORT_PNG_BYTES * 2 {
        return Err("Viewport PNG payload is too large.".into());
    }
    let bytes = BASE64
        .decode(payload.as_bytes())
        .map_err(|e| format!("Invalid viewport PNG base64: {e}"))?;
    if bytes.len() > MAX_VIEWPORT_PNG_BYTES {
        return Err("Viewport PNG payload is too large.".into());
    }
    Ok(bytes)
}

/// Four battle-tested custom DE examples. They all use the strict
/// `ai_fractal_de` ABI and bounded loops accepted by the static safety gate.
pub fn few_shot_wgsl_examples() -> [&'static str; 4] {
    [
        // Mandelbulb
        r#"fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {
    var z = vec3<f32>(0.0);
    var dr = 1.0;
    var trap = 0.0;
    let power = clamp(u.p0.x, 2.0, 12.0);
    let bail = max(u.p1.x, 2.0);
    for (var i = 0; i < 16; i = i + 1) {
        let r = length(z);
        if (r > bail) { break; }
        let theta = acos(clamp(z.z / max(r, 1.0e-5), -1.0, 1.0)) * power;
        let phi = atan2(z.y, z.x) * power;
        dr = pow(max(r, 1.0e-5), power - 1.0) * power * dr + 1.0;
        z = pow(max(r, 1.0e-5), power) * vec3<f32>(sin(theta) * cos(phi), sin(theta) * sin(phi), cos(theta)) + p_in;
        trap += 0.03 / (1.0 + length(z));
    }
    let r = max(length(z), 1.0e-5);
    let d = 0.5 * log(r) * r / max(abs(dr), 1.0e-5);
    return vec2<f32>(max(d, 0.0001) * clamp(u.fudge_factor, 0.25, 1.0), clamp(trap, 0.0, 1.0));
}
"#,
        // Mandelbox
        r#"fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {
    var z = p_in;
    var dr = 1.0;
    var trap = 0.0;
    let scale = clamp(u.p0.x, 1.5, 3.5);
    for (var i = 0; i < 16; i = i + 1) {
        z = clamp(z, vec3<f32>(-1.0), vec3<f32>(1.0)) * 2.0 - z;
        let r2 = dot(z, z);
        if (r2 < 0.25) {
            z = z * 4.0;
            dr = dr * 4.0;
        } else if (r2 < 1.0) {
            let k = 1.0 / max(r2, 1.0e-4);
            z = z * k;
            dr = dr * k;
        }
        z = z * scale + p_in;
        dr = dr * abs(scale) + 1.0;
        trap += exp(-abs(z.x) - abs(z.y) - abs(z.z));
    }
    let d = length(z) / max(abs(dr), 1.0e-4);
    return vec2<f32>(max(d, 0.0001) * clamp(u.fudge_factor, 0.25, 1.0), clamp(trap * 0.1, 0.0, 1.0));
}
"#,
        // KIFS / Sierpinski tetrahedron
        r#"fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {
    var z = p_in;
    var dr = 1.0;
    var trap = 0.0;
    let s = clamp(u.p0.x, 1.2, 3.0);
    for (var i = 0; i < 16; i = i + 1) {
        z = abs(z);
        if (z.x < z.y) { z = z.yxz; }
        if (z.x < z.z) { z = z.zyx; }
        if (z.y < z.z) { z = z.xzy; }
        z = z * s - vec3<f32>(s - 1.0) * 0.5;
        dr = dr * s;
        trap += 0.02 / (1.0 + length(z));
    }
    let d = (length(z) - 0.5) / max(abs(dr), 1.0e-4);
    return vec2<f32>(max(d, 0.0001) * clamp(u.fudge_factor, 0.25, 1.0), clamp(trap, 0.0, 1.0));
}
"#,
        // Apollonian gasket
        r#"fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {
    var z = p_in;
    var dr = 1.0;
    var trap = 0.0;
    let s = clamp(u.p0.x, 0.5, 1.5);
    for (var i = 0; i < 16; i = i + 1) {
        z = -1.0 + 2.0 * fract(0.5 * z + 0.5);
        let r2 = dot(z, z);
        let k = s / max(r2, 1.0e-4);
        z = z * k;
        dr = dr * abs(k);
        trap += 0.03 / (1.0 + r2);
    }
    let d = (length(z) - 1.0) / max(abs(dr), 1.0e-4);
    return vec2<f32>(max(d, 0.0001) * clamp(u.fudge_factor, 0.25, 1.0), clamp(trap, 0.0, 1.0));
}
"#,
    ]
}

const GENOME_EXAMPLE_1: &str = r#"{
  "schema_version": 1,
  "id": "coral-vault",
  "name": "Coral Vault",
  "description": "Box and sphere folds carved into a glowing coral arch.",
  "prompt": "bioluminescent coral cathedral",
  "parent_ids": [],
  "mode": {"genome": {
    "steps": [
      {"op": "box_fold", "params": [1.0, 1.0, 1.0, 1.0], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true},
      {"op": "sphere_fold", "params": [0.5, 1.0, 2.0, 0.25], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true},
      {"op": "twist", "params": [0.45, 0.0, 0.0, 0.0], "vec_arg": [0.0, 1.0, 0.0, 0.0], "enabled": true},
      {"op": "scale_translate", "params": [1.35, 0.0, 0.0, 0.0], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true}
    ],
    "base_primitive": "sphere",
    "primitive_params": [1.0, 0.35, 0.0, 0.0],
    "max_iter": 12,
    "bailout": 6.0,
    "step_fudge": 0.85,
    "orbit_trap_mode": 1
  }},
  "camera": {"pos": [0.0, 0.5, 4.2], "target": [0.0, 0.0, 0.0], "fov_deg": 62.0},
  "palette": {
    "base_rgb": [0.12, 0.65, 0.72],
    "accent_rgb": [0.95, 0.35, 0.55],
    "glow_rgb": [0.85, 1.0, 0.8],
    "bg_rgb": [0.01, 0.03, 0.06],
    "fog_density": 0.04
  },
  "created_unix": 0
}"#;

const GENOME_EXAMPLE_2: &str = r#"{
  "schema_version": 1,
  "id": "brass-clockwork",
  "name": "Brass Clockwork Vault",
  "description": "Repeating Menger and kaleidoscope folds inside a metal box.",
  "prompt": "brass clockwork apollonian vault",
  "parent_ids": [],
  "mode": {"genome": {
    "steps": [
      {"op": "box_fold", "params": [1.1, 1.1, 1.1, 1.0], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true},
      {"op": "kaleido_fold", "params": [4.0, 0.3, 0.0, 0.0], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true},
      {"op": "menger_fold", "params": [0.5, 0.25, 0.0, 0.0], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true},
      {"op": "rotate", "params": [20.0, 35.0, 10.0, 0.0], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true},
      {"op": "scale_translate", "params": [1.5, 0.0, 0.0, 0.0], "vec_arg": [0.0, 0.0, 0.0, 0.0], "enabled": true}
    ],
    "base_primitive": "box",
    "primitive_params": [1.0, 1.0, 1.0, 0.15],
    "max_iter": 14,
    "bailout": 8.0,
    "step_fudge": 0.8,
    "orbit_trap_mode": 2
  }},
  "camera": {"pos": [0.0, 0.2, 5.5], "target": [0.0, 0.0, 0.0], "fov_deg": 58.0},
  "palette": {
    "base_rgb": [0.62, 0.42, 0.12],
    "accent_rgb": [0.95, 0.72, 0.22],
    "glow_rgb": [1.0, 0.94, 0.7],
    "bg_rgb": [0.03, 0.025, 0.02],
    "fog_density": 0.025
  },
  "created_unix": 0
}"#;

fn genome_help() -> String {
    let mut s = String::from(
        r#"MODE: Turbo Fold-Stack Genome (instant, crash-proof GPU interpreter).
Return `mode` as {"genome": {...}} with 4 to 12 fold steps. Each step is:
{"op": one of "box_fold","sphere_fold","kaleido_fold","octa_fold","menger_fold","plane_fold","apollonian_fold","rotate","twist","scale_translate","abs_mirror","sin_displace",
 "params": [x,y,z,w], "vec_arg": [x,y,z,w], "enabled": true}.
Parameter hints:
- box_fold params = fold limit xyz, w unused; vec_arg unused.
- sphere_fold params = min radius, fixed radius, scale, w; vec_arg unused.
- kaleido_fold params = symmetry order, fold offset, rotation, w; vec_arg unused.
- octa_fold params = scale, offset, w, unused; vec_arg unused.
- menger_fold params = scale, offset, w, unused; vec_arg unused.
- plane_fold params = plane offset, distance, w, unused; vec_arg = plane normal xyz.
- apollonian_fold params = inversion scale, offset, w, unused; vec_arg unused.
- rotate params = degrees x,y,z, unused.
- twist params = angle, strength, unused, unused; vec_arg = axis xyz.
- scale_translate params = uniform scale, unused x3; vec_arg = translation xyz.
- abs_mirror params = unused; vec_arg = mirror axis xyz.
- sin_displace params = amplitude, frequency, unused, unused; vec_arg = direction xyz.
Set enabled true/false per step. Use `orbit_trap_mode` 0..3. Keep `primitive_params` finite and small.
Base primitives: "sphere","box","octahedron","torus","cross".
Two valid JSON examples (structure must match exactly; replace values):
"#,
    );
    s.push_str(GENOME_EXAMPLE_1);
    s.push('\n');
    s.push_str(GENOME_EXAMPLE_2);
    s
}

fn wgsl_help(is_2d: bool) -> String {
    if is_2d {
        return r#"MODE: Custom WGSL math (2D escape-time).
Return `mode` as {"custom_wgsl": {"wgsl_de": "...", "is_2d": true, "max_iter": 32, "step_fudge": 0.85, "sliders": [...]}}.
The snippet MUST define:
  fn ai_fractal_2d(c: vec2<f32>, u: AiParams) -> vec2<f32>
returning vec2(iteration_value_0_to_1, orbit_trap_0_to_1). Use c as the complex coordinate (Mandelbrot/Julia-style) and guard divisions. Available: u.p0, u.p1 (vec4<f32>), u.time, u.max_iter, u.fudge_factor, rot2d. Example:
fn ai_fractal_2d(c: vec2<f32>, u: AiParams) -> vec2<f32> {
    var z = vec2<f32>(0.0);
    var trap = 0.0;
    let max_i = clamp(u.max_iter, 4, 32);
    for (var i = 0; i < 32; i = i + 1) {
        if (i >= max_i) { break; }
        z = vec2<f32>(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        trap += 0.04 / (1.0 + dot(z, z));
        if (dot(z, z) > 16.0) { break; }
    }
    return vec2<f32>(clamp(dot(z, z) / 16.0, 0.0, 1.0), clamp(trap, 0.0, 1.0));
}
HARD RULES: no while, no loop, only `for` with literal start and literal bound <= 32 (or `u.max_iter`), no @group/@binding/@compute/@fragment/@vertex, no storage/texture/sampler/atomic/workgroupBarrier. Keep snippet under 8192 bytes. Define up to 8 sliders mapping slots 0..7 to u.p0.x..u.p1.w."#
            .to_string();
    }
    let mut s = String::from(
        r#"MODE: Custom WGSL Math (3D distance estimator).
Return `mode` as {"custom_wgsl": {"wgsl_de": "...", "is_2d": false, "max_iter": 16, "step_fudge": 0.85, "sliders": [...]}}.
The snippet MUST define exactly:
  fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32>
returning vec2(distance_estimate, orbit_trap_0_to_1).
Available values in AiParams: p0: vec4<f32>, p1: vec4<f32>, time: f32, max_iter: i32, fudge_factor: f32.
Available host helpers:
  rot2d(v: vec2<f32>, a: f32) -> vec2<f32>
  smin(a: f32, b: f32, k: f32) -> f32
  box_fold(p: vec3<f32>, limit: vec3<f32>) -> vec3<f32>
  sphere_fold(p: vec3<f32>, min_radius: f32, fixed_radius: f32) -> vec3<f32>
  kaleido_fold(p: vec3<f32>, power: f32, offset: f32) -> vec3<f32>
  sd_box(p: vec3<f32>, b: vec3<f32>) -> f32
  sd_octahedron(p: vec3<f32>, s: f32) -> f32
Rules: no while, no loop, no @group/@binding/@compute/@fragment/@vertex, no storage/texture/sampler/atomic/workgroupBarrier. Every `for` loop must have a literal start/step and a literal bound <= 32 (or `u.max_iter`). Guard denominators, sqrt and pow inputs. Keep snippet under 8192 bytes. Define 0..8 sliders:
  {"slot": 0, "name": "...", "min": -2.0, "max": 2.0, "default": 0.5, "value": 0.5}
Slots 0..3 map to u.p0.x..w and slots 4..7 to u.p1.x..w. Multiply the final distance by clamp(u.fudge_factor, 0.25, 1.0). Four valid examples:
"#,
    );
    for (i, ex) in few_shot_wgsl_examples().iter().enumerate() {
        s.push_str(&format!("\n--- Example {} ---\n{}", i + 1, ex));
    }
    s
}

pub fn system_prompt(request: &GenerationRequest, mode: &AiFractalMode) -> String {
    let mode_help = match (&request, mode) {
        (_, AiFractalMode::Genome(_)) => genome_help(),
        (_, AiFractalMode::CustomWgsl(w)) => wgsl_help(w.is_2d),
    };
    format!(
        r#"You are the AI Fractal Inventor inside FRACTAL ODYSSEY, a deterministic GPU fractal engine.
Return ONLY one strict JSON object with no markdown fences, no prose, and no unknown keys.
The JSON must be a complete AiFractalSpec:
{{"schema_version":1,"id":"unique-slug","name":"Short name","description":"One or two sentences","prompt":"user prompt","parent_ids":[],"mode": {{...}},"camera":{{"pos":[x,y,z],"target":[x,y,z],"fov_deg":62.0}},"palette":{{"base_rgb":[r,g,b],"accent_rgb":[r,g,b],"glow_rgb":[r,g,b],"bg_rgb":[r,g,b],"fog_density":0.04}},"created_unix":0}}
All numbers must be finite. Use readable names and a palette with dark background, base color, accent and glow. Put the fractal centered around the origin with a bounding radius near 1.0 so the default camera at distance 3..6 sees geometry.
{}

Task context:
- Invent: create a new fractal from the prompt.
- Mutate: evolve the parent while preserving its overall identity; set parent_ids to [parent.id].
- Breed: combine both parents into a bold hybrid (interleave fold steps for genomes or combine distance fields with smin for WGSL); set parent_ids to both ids.
- VisualCritique: inspect the attached viewport PNG and refine framing, contrast, detail and slider defaults without changing the core idea.
Keep loops and shaders short and safe. No text outside the JSON object."#,
        mode_help
    )
}

/// Offline example prompts for the AI Fractal Lab. They need no model
/// and no network connection.
pub fn example_prompts() -> &'static [&'static str] {
    &[
        "Bioluminescent coral cathedral",
        "Brass clockwork apollonian vault",
        "Obsidian crystalline canyon",
        "Organic fungal cavern",
        "Frozen glass lotus garden",
        "Ember-lit mechanical labyrinth",
        "Deep-sea lantern reef",
        "Floating ivory monastery",
    ]
}

pub fn build_user_prompt(
    request: &GenerationRequest,
    mode: &AiFractalMode,
    repair: Option<(&str, &str)>,
) -> String {
    build_user_prompt_with_guidance(request, mode, repair, &[])
}

pub fn build_user_prompt_with_guidance(
    request: &GenerationRequest,
    mode: &AiFractalMode,
    repair: Option<(&str, &str)>,
    guidance: &[String],
) -> String {
    let mut out = String::new();
    match request {
        GenerationRequest::Invent { prompt, .. } => {
            out.push_str(&format!(
                "Invent a genuinely new fractal. Creative prompt: \"{}\".\nExpected mode: {}.\n",
                prompt.trim(),
                match mode {
                    AiFractalMode::Genome(_) => "genome",
                    AiFractalMode::CustomWgsl(_) => "custom_wgsl",
                }
            ));
            if let AiFractalMode::CustomWgsl(w) = mode {
                out.push_str(&format!(
                    "The host calls {}. Use is_2d = {} and up to 8 sliders.\n",
                    if w.is_2d {
                        "ai_fractal_2d(c: vec2<f32>, u: AiParams)"
                    } else {
                        "ai_fractal_de(p_in: vec3<f32>, u: AiParams)"
                    },
                    w.is_2d
                ));
            }
        }
        GenerationRequest::Mutate { parent, directive } => {
            out.push_str(&format!(
                "Evolve this parent fractal. Directive: \"{}\".\nParent JSON:\n{}\nReturn the complete child AiFractalSpec JSON.\n",
                directive.trim(),
                serde_json::to_string(parent).unwrap_or_else(|_| "{}".into())
            ));
        }
        GenerationRequest::Breed {
            parent_a,
            parent_b,
            guidance,
        } => {
            out.push_str(&format!(
                "Breed these two parent fractals into a new hybrid. Guidance: \"{}\".\nParent A:\n{}\nParent B:\n{}\nReturn one complete child AiFractalSpec JSON with both parent ids.\n",
                guidance.trim(),
                serde_json::to_string(parent_a).unwrap_or_else(|_| "{}".into()),
                serde_json::to_string(parent_b).unwrap_or_else(|_| "{}".into())
            ));
        }
        GenerationRequest::VisualCritique {
            current, directive, ..
        } => {
            out.push_str(&format!(
                "Critique the attached viewport image of the current AI fractal and propose a refined version. Directive: \"{}\".\nCurrent JSON:\n{}\nReturn the complete refined AiFractalSpec JSON.\nA downscaled PNG of the current viewport is attached.\n",
                directive.trim(),
                serde_json::to_string(current).unwrap_or_else(|_| "{}".into())
            ));
        }
    }
    if !guidance.is_empty() {
        out.push_str("\nUser priorities and notes:\n");
        for note in guidance {
            let note: String = note.trim().chars().take(300).collect();
            if !note.is_empty() {
                out.push_str("- ");
                out.push_str(&note);
                out.push('\n');
            }
        }
    }
    if let Some((reason, previous)) = repair {
        let clipped: String = previous.chars().take(4000).collect();
        out.push_str(&format!(
            "\nAUTO-REPAIR REQUIRED. The previous answer failed validation.\nExact error:\n{}\nPrevious response:\n{}\nReturn ONLY the corrected complete AiFractalSpec JSON. Fix the exact error above; do not explain.\n",
            reason.trim(),
            clipped
        ));
    }
    out.push_str("\nReturn only the single JSON object now.");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_wgsl_examples_assemble_and_validate() {
        for (i, example) in few_shot_wgsl_examples().iter().enumerate() {
            let assembled = super::super::wgsl_template::assemble(example, false)
                .unwrap_or_else(|e| panic!("example {} assembly failed: {e}", i + 1));
            if let Err(diags) = crate::shaders::validate_wgsl(&assembled.source) {
                panic!("example {} failed naga validation: {diags:?}", i + 1);
            }
        }
    }

    #[test]
    fn viewport_base64_decoder_handles_data_urls_and_limits() {
        let raw = BASE64.encode(b"png-data");
        assert_eq!(decode_viewport_png_b64(&raw).unwrap(), b"png-data");
        assert_eq!(
            decode_viewport_png_b64(&format!("data:image/png;base64,{raw}")).unwrap(),
            b"png-data"
        );
        assert!(decode_viewport_png_b64("not base64!!!").is_err());
    }
}
