//! Locked host assembly for AI custom WGSL and the fixed genome interpreter.

use crate::ai_fractal::schema::{AiFractalMode, AiFractalSpec};
use crate::shaders::{COMMON_WGSL, ENTRY_2D_WGSL, ENTRY_3D_WGSL, LIGHTING_WGSL, POST_WGSL};
use std::fmt::Write as _;

pub const AI_DE_START_MARKER: &str = "// === AI_DE_START ===";
pub const AI_DE_END_MARKER: &str = "// === AI_DE_END ===";

const AI_GENOME_WGSL: &str = include_str!("../shaders/ai_genome.wgsl");
const AI_CUSTOM_TEMPLATE_WGSL: &str = include_str!("../shaders/ai_custom_template.wgsl");

#[derive(Clone, Debug)]
pub struct AssembledWgsl {
    pub source: String,
    /// 1-based line where the AI-authored snippet begins in `source`.
    pub ai_start_line: usize,
}

impl AssembledWgsl {
    /// Translate a full-module 1-based line into a snippet-relative 1-based
    /// line. Lines outside the snippet clamp to 1.
    pub fn snippet_line(&self, full_line: usize) -> usize {
        full_line
            .saturating_sub(self.ai_start_line.saturating_sub(1))
            .max(1)
    }
}

fn host_prefix_and_tail() -> Result<(&'static str, &'static str), String> {
    let template = AI_CUSTOM_TEMPLATE_WGSL;
    let start = template
        .find(AI_DE_START_MARKER)
        .ok_or("AI WGSL template is missing the start marker.")?;
    let after_start_marker = start + AI_DE_START_MARKER.len();
    let after_start_line = template[after_start_marker..]
        .find('\n')
        .map(|n| after_start_marker + n + 1)
        .ok_or("AI WGSL template start marker has no newline.")?;
    let end = template[after_start_line..]
        .find(AI_DE_END_MARKER)
        .map(|n| after_start_line + n)
        .ok_or("AI WGSL template is missing the end marker.")?;
    let tail = template
        .get(end + AI_DE_END_MARKER.len()..)
        .ok_or("Malformed AI WGSL template markers.")?;
    Ok((&template[..after_start_line], tail))
}

/// Splice an AI snippet into the locked 3D or 2D host template. All camera,
/// normal, AO, shadow, fog, tone-map and NaN guards come from the host.
pub fn assemble(wgsl_de: &str, is_2d: bool) -> Result<AssembledWgsl, String> {
    if wgsl_de.contains(AI_DE_START_MARKER) || wgsl_de.contains(AI_DE_END_MARKER) {
        return Err("AI WGSL snippet must not contain the host marker lines.".into());
    }
    let (host, tail_3d) = host_prefix_and_tail()?;
    let mut prefix = String::with_capacity(COMMON_WGSL.len() + host.len() + 64);
    prefix.push_str(COMMON_WGSL);
    prefix.push('\n');
    prefix.push_str(host);
    let ai_start_line = prefix.matches('\n').count() + 1;

    let mut source =
        String::with_capacity(prefix.len() + wgsl_de.len() + tail_3d.len() + 32 * 1024);
    source.push_str(&prefix);
    source.push_str(wgsl_de);
    if !wgsl_de.ends_with('\n') {
        source.push('\n');
    }
    if is_2d {
        source.push_str(
            "// AI 2D host: camera ray -> complex plane, escape-time colour, finite guard.\n\
             fn render2d(uv: vec2<f32>) -> vec4<f32> {\n\
             \tlet aspect = u.target_resolution.x / max(u.target_resolution.y, 1.0);\n\
             \tlet span = 3.2 / exp2(clamp(u.params3.z, -2.0, 32.0));\n\
             \tlet c = u.cam_pos.xy + vec2<f32>((uv.x * 2.0 - 1.0) * aspect * 0.5 * span, (1.0 - uv.y * 2.0) * 0.5 * span);\n\
             \tlet r = ai_fractal_2d(c, ai_params());\n\
             \tlet ok = r.x == r.x && r.y == r.y && abs(r.x) < 1.0e6 && abs(r.y) < 1.0e6;\n\
             \tlet v = clamp(select(0.0, r.x, ok) / max(f32(u.ai_meta.y), 1.0), 0.0, 1.0);\n\
             \tlet trap = clamp(select(0.5, r.y, ok), 0.0, 1.0);\n\
             \tlet col = palette(v * 2.6 + trap * 0.55 + u.mat3.w) * 1.1;\n\
             \tlet safe = select(vec3<f32>(0.02, 0.025, 0.04), max(col, vec3<f32>(0.0)), ok);\n\
             \treturn vec4<f32>(safe, 12.0);\n\
             }\n",
        );
        source.push_str(ENTRY_2D_WGSL);
    } else {
        source.push_str(tail_3d);
        if !source.ends_with('\n') {
            source.push('\n');
        }
        source.push_str(LIGHTING_WGSL);
        source.push_str(ENTRY_3D_WGSL);
    }
    source.push_str(POST_WGSL);
    Ok(AssembledWgsl {
        source,
        ai_start_line,
    })
}

/// Compose the fixed fold-stack interpreter with the shared engine renderer.
pub fn assemble_genome() -> String {
    let mut s = String::with_capacity(COMMON_WGSL.len() + AI_GENOME_WGSL.len() + 32 * 1024);
    s.push_str(COMMON_WGSL);
    s.push('\n');
    s.push_str(AI_GENOME_WGSL);
    s.push_str(
        "\nfn field(p: vec3<f32>) -> Field {\n    var f = genome_de(p);\n    f.d = max(f.d * u.params3.w, 0.0);\n    return f;\n}\n",
    );
    s.push_str(LIGHTING_WGSL);
    s.push_str(ENTRY_3D_WGSL);
    s.push_str(POST_WGSL);
    s
}

/// Full wrapped source for a given AI spec. Genome mode uses the shared fixed
/// interpreter; custom mode splices the AI snippet into the locked host.
pub fn source_for_spec(spec: &AiFractalSpec) -> Result<String, String> {
    match &spec.mode {
        AiFractalMode::Genome(_) => Ok(assemble_genome()),
        AiFractalMode::CustomWgsl(w) => Ok(assemble(&w.wgsl_de, w.is_2d)?.source),
    }
}

/// Format useful line/column info for an auto-repair prompt.
pub fn format_source_for_repair(assembled: &AssembledWgsl) -> String {
    let mut out = String::new();
    let start = assembled.ai_start_line;
    for (i, line) in assembled.source.lines().enumerate() {
        if i + 1 >= start {
            let _ = writeln!(out, "{:4}: {line}", i + 1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::validate_wgsl;

    #[test]
    fn genome_shader_assembles_and_validates() {
        let src = assemble_genome();
        assert!(src.contains("fn genome_de"));
        assert!(src.contains("fn render3d"));
        if let Err(d) = validate_wgsl(&src) {
            panic!("assembled genome shader failed naga: {d:?}");
        }
    }

    #[test]
    fn custom_3d_and_2d_templates_validate() {
        let snippet_3d = "fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let r = length(p);\n    return vec2<f32>((r - 1.2) * 0.65, clamp(0.5 + u.p0.x + p.y * 0.1, 0.0, 1.0));\n}\n";
        let a = assemble(snippet_3d, false).expect("assemble 3d");
        assert!(a.ai_start_line > 1);
        assert!(a.source.contains("fn custom_de"));
        if let Err(d) = validate_wgsl(&a.source) {
            panic!("custom 3D template failed naga: {d:?}");
        }
        let snippet_2d = "fn ai_fractal_2d(c: vec2<f32>, u: AiParams) -> vec2<f32> {\n    var z = vec2<f32>(0.0);\n    var i = 0.0;\n    for (var n = 0; n < 32; n = n + 1) {\n        z = vec2<f32>(z.x * z.x - z.y * z.y + c.x + u.p0.x, 2.0 * z.x * z.y + c.y);\n        if (dot(z, z) > 16.0) { break; }\n        i = i + 1.0;\n    }\n    return vec2<f32>(i, clamp(length(z) * 0.1, 0.0, 1.0));\n}\n";
        let b = assemble(snippet_2d, true).expect("assemble 2d");
        assert!(b.source.contains("fn render2d"));
        if let Err(d) = validate_wgsl(&b.source) {
            panic!("custom 2D template failed naga: {d:?}");
        }
        assert!(
            assemble("fn broken( {", false).is_err()
                || validate_wgsl(&assemble("fn broken( {", false).unwrap().source).is_err()
        );
    }

    #[test]
    fn snippet_line_mapping_is_relative() {
        let a = assemble("fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> {\n    return vec2<f32>(length(p) - 1.0, 0.5);\n}\n", false).unwrap();
        assert_eq!(
            a.ai_start_line,
            "".len()
                + a.source[..a.source.find("fn ai_fractal_de").unwrap()]
                    .matches('\n')
                    .count()
                + 1
        );
        assert_eq!(a.snippet_line(a.ai_start_line), 1);
        assert_eq!(a.snippet_line(a.ai_start_line + 2), 3);
    }
}
