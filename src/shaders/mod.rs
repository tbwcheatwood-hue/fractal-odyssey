//! WGSL composition, validation and custom-formula wrapping.
//!
//! Module layout under `src/shaders/`:
//! - `common.wgsl`: uniform structs/bindings, `Field`, math, noise, domain,
//!   palettes, environment and procedural pattern helpers.
//! - `fractals_3d/*.wgsl`: one distance estimator per 3D formula.
//! - `fractals_2d/*.wgsl`: Mandelbrot, Julia, Burning Ship, Newton with
//!   emulated double-float (double-single) iteration in `common2d.wgsl`.
//! - `lighting.wgsl`: normals, material colour, shadows, AO, reflections, fog
//!   and the 3D raymarcher.
//! - `entry_3d.wgsl`, `entry_2d.wgsl`, `entry_full.wgsl`: accumulation entry
//!   points (`cs_main`).
//! - `post.wgsl`: separate fullscreen/compute post pass (`cs_post`, `vs_blit`,
//!   `fs_blit`) reading the HDR accumulation target (tone map, bloom, DoF,
//!   grain, vignette).
//!
//! Custom formula ABI: a user snippet must define
//! `fn custom_de(p: vec3<f32>) -> Field`. The returned `Field` carries the
//! distance estimate (`d`) and orbit/colour data (`trap`, `trap2`, `iter`,
//! `aux`) that drive the shared palette-shaded material. The snippet is
//! prepended to the standard template so compiler diagnostics point at the
//! user's own line and column numbers.

use crate::model::{FormulaId, QualityPreset};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WgslDiagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

pub const COMMON_WGSL: &str = include_str!("common.wgsl");
pub const LIGHTING_WGSL: &str = include_str!("lighting.wgsl");
pub const POST_WGSL: &str = include_str!("post.wgsl");
pub const ENTRY_3D_WGSL: &str = include_str!("entry_3d.wgsl");
pub const ENTRY_2D_WGSL: &str = include_str!("entry_2d.wgsl");
pub const ENTRY_FULL_WGSL: &str = include_str!("entry_full.wgsl");
pub const COMMON_2D_WGSL: &str = include_str!("fractals_2d/common2d.wgsl");

const F_BULB: &str = include_str!("fractals_3d/bulb.wgsl");
const F_BOX: &str = include_str!("fractals_3d/box.wgsl");
const F_MENGER: &str = include_str!("fractals_3d/menger.wgsl");
const F_SIERPINSKI: &str = include_str!("fractals_3d/sierpinski.wgsl");
const F_KIFS: &str = include_str!("fractals_3d/kifs.wgsl");
const F_APOLLONIAN: &str = include_str!("fractals_3d/apollonian.wgsl");
const F_ORGANIC: &str = include_str!("fractals_3d/organic.wgsl");
const F_HYBRID: &str = include_str!("fractals_3d/hybrid.wgsl");
const F_FIELD_FULL: &str = include_str!("fractals_3d/field_full.wgsl");

const F2_MANDELBROT: &str = include_str!("fractals_2d/mandelbrot.wgsl");
const F2_JULIA: &str = include_str!("fractals_2d/julia.wgsl");
const F2_BURNING_SHIP: &str = include_str!("fractals_2d/burning_ship.wgsl");
const F2_NEWTON: &str = include_str!("fractals_2d/newton.wgsl");
const F2_FULL: &str = include_str!("fractals_2d/full.wgsl");

/// Validate WGSL with naga (parse + full module validation). Returns structured
/// diagnostics with 1-based line and column numbers; it never panics.
pub fn validate_wgsl(source: &str) -> Result<(), Vec<WgslDiagnostic>> {
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(m) => m,
        Err(e) => {
            let (line, column) = e
                .location(source)
                .map(|l| (l.line_number as usize, l.line_position as usize))
                .unwrap_or((1, 1));
            let mut diags = vec![WgslDiagnostic {
                line,
                column,
                message: e.message().to_string(),
            }];
            for (span, label) in e.labels().skip(1) {
                let loc = span.location(source);
                diags.push(WgslDiagnostic {
                    line: loc.line_number as usize,
                    column: loc.line_position as usize,
                    message: label.to_string(),
                });
            }
            return Err(diags);
        }
    };
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    match validator.validate(&module) {
        Ok(_) => Ok(()),
        Err(e) => {
            let (line, column) = e
                .location(source)
                .map(|l| (l.line_number as usize, l.line_position as usize))
                .unwrap_or((1, 1));
            Err(vec![WgslDiagnostic {
                line,
                column,
                message: e.as_inner().to_string(),
            }])
        }
    }
}

fn field_fn(call: &str) -> String {
    format!(
        "\nfn field(p: vec3<f32>) -> Field {{\n    var f = {call};\n    f.d = max(f.d * u.params3.w, 0.0);\n    return f;\n}}\n"
    )
}

/// Compose a lean 3D shader containing only the requested formula's distance
/// estimator, the shared lighting/raymarch code, the accumulation entry point
/// and the shared post pass. Quality is accepted for pipeline-key stability;
/// loop budgets are uniforms in this engine.
pub fn compose_3d_wgsl(formula: FormulaId, _quality: QualityPreset) -> String {
    let (modules, call): (&[&str], &str) = match formula {
        FormulaId::Mandelbulb => (&[F_BULB], "f_bulb(p, false)"),
        FormulaId::Mandelbox => (&[F_BOX], "f_box(p)"),
        FormulaId::MengerSponge => (&[F_MENGER], "f_menger(p)"),
        FormulaId::Sierpinski => (&[F_SIERPINSKI], "f_sierpinski(p)"),
        FormulaId::Kifs => (&[F_KIFS], "f_kifs(p)"),
        FormulaId::Julia3D => (&[F_BULB], "f_bulb(p, true)"),
        FormulaId::Apollonian => (&[F_APOLLONIAN], "f_apollonian(p)"),
        FormulaId::Hybrid => (&[F_BULB, F_BOX, F_HYBRID], "f_hybrid(p)"),
        FormulaId::Organic => (&[F_ORGANIC], "f_organic(p)"),
        _ => (&[F_BULB], "f_bulb(p, false)"),
    };
    let mut s = String::with_capacity(64 * 1024);
    s.push_str(COMMON_WGSL);
    for m in modules {
        s.push('\n');
        s.push_str(m);
    }
    s.push_str(&field_fn(call));
    s.push_str(LIGHTING_WGSL);
    s.push_str(ENTRY_3D_WGSL);
    s.push_str(POST_WGSL);
    s
}

/// Compose a lean 2D shader containing only the requested complex-plane
/// formula with double-float iteration, the accumulation entry and post pass.
pub fn compose_2d_wgsl(formula: FormulaId, _quality: QualityPreset) -> String {
    let (module, call) = match formula {
        FormulaId::Julia2D => (F2_JULIA, "render2d_julia"),
        FormulaId::BurningShip2D => (F2_BURNING_SHIP, "render2d_burning_ship"),
        FormulaId::Newton2D => (F2_NEWTON, "render2d_newton"),
        _ => (F2_MANDELBROT, "render2d_mandelbrot"),
    };
    let mut s = String::with_capacity(48 * 1024);
    s.push_str(COMMON_WGSL);
    s.push_str(COMMON_2D_WGSL);
    s.push('\n');
    s.push_str(module);
    s.push_str(&format!(
        "\nfn render2d(uv: vec2<f32>) -> vec4<f32> {{ return {call}(uv); }}\n"
    ));
    s.push_str(ENTRY_2D_WGSL);
    s.push_str(POST_WGSL);
    s
}

/// Full shader linking every built-in formula (used by exports and as the
/// live fallback). Built from the same modules as the lean compositions.
pub fn compose_full_wgsl() -> String {
    let mut s = String::with_capacity(80 * 1024);
    s.push_str(COMMON_WGSL);
    for m in [
        F_BULB,
        F_BOX,
        F_MENGER,
        F_SIERPINSKI,
        F_KIFS,
        F_APOLLONIAN,
        F_ORGANIC,
        F_HYBRID,
        F_FIELD_FULL,
    ] {
        s.push('\n');
        s.push_str(m);
    }
    s.push_str(LIGHTING_WGSL);
    s.push_str(COMMON_2D_WGSL);
    s.push('\n');
    s.push_str(F2_MANDELBROT);
    s.push('\n');
    s.push_str(F2_JULIA);
    s.push('\n');
    s.push_str(F2_BURNING_SHIP);
    s.push('\n');
    s.push_str(F2_NEWTON);
    s.push('\n');
    s.push_str(F2_FULL);
    s.push_str(ENTRY_FULL_WGSL);
    s.push_str(POST_WGSL);
    s
}

/// Marker between the user's snippet and the standard template.
pub const CUSTOM_TEMPLATE_MARKER: &str =
    "\n\n// ---- standard FRACTAL ODYSSEY custom formula template ----";

/// Limits on custom-formula GPU work. Loops must have literal bounds and a
/// simple induction step; the worst-case trip count per loop and the total
/// loop cost across the snippet are both capped.
pub const MAX_CUSTOM_FORMULA_BYTES: usize = 16 * 1024;
pub const MAX_CUSTOM_LOOP_ITERATIONS: u32 = 64;
pub const MAX_CUSTOM_LOOP_COST: u32 = 256;

/// Replace comments with spaces so character positions and line numbers match
/// the original snippet. Nested block comments are supported; newlines stay.
fn strip_comments(source: &str) -> Vec<char> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = chars.clone();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                out[i] = ' ';
                i += 1;
            }
        } else if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            let mut depth = 1usize;
            out[i] = ' ';
            out[i + 1] = ' ';
            i += 2;
            while i < chars.len() && depth > 0 {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out[i] = ' ';
                    out[i + 1] = ' ';
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out[i] = ' ';
                    out[i + 1] = ' ';
                    i += 2;
                } else {
                    if chars[i] != '\n' {
                        out[i] = ' ';
                    }
                    i += 1;
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn custom_diag(chars: &[char], pos: usize, message: impl Into<String>) -> WgslDiagnostic {
    let mut line = 1usize;
    let mut column = 1usize;
    for &c in chars.iter().take(pos) {
        if c == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    WgslDiagnostic {
        line,
        column,
        message: message.into(),
    }
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn skip_ws(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

fn matching_char(chars: &[char], open_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, &c) in chars.iter().enumerate().skip(open_idx) {
        if c == open {
            depth += 1;
        } else if c == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn parse_integer_literal(text: &str) -> Option<i128> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut t = compact.trim();
    if let Some(stripped) = t.strip_suffix('u').or_else(|| t.strip_suffix('i')) {
        t = stripped;
    }
    let cleaned = t.replace('_', "");
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        i128::from_str_radix(hex, 16).ok()
    } else {
        cleaned.parse::<i128>().ok()
    }
}

fn parse_update(update: &str, var: &str) -> Option<(i128, bool)> {
    let s: String = update.chars().filter(|c| !c.is_whitespace()).collect();
    if s == format!("{var}++") || s == format!("++{var}") {
        return Some((1, true));
    }
    if s == format!("{var}--") || s == format!("--{var}") {
        return Some((1, false));
    }
    if let Some(rest) = s.strip_prefix(&format!("{var}+=")) {
        return Some((parse_integer_literal(rest)?, true));
    }
    if let Some(rest) = s.strip_prefix(&format!("{var}-=")) {
        return Some((parse_integer_literal(rest)?, false));
    }
    let rest = s.strip_prefix(&format!("{var}="))?;
    if let Some(value) = rest.strip_prefix(&format!("{var}+")) {
        return Some((parse_integer_literal(value)?, true));
    }
    if let Some(value) = rest.strip_prefix(&format!("{var}-")) {
        return Some((parse_integer_literal(value)?, false));
    }
    None
}

/// True when the loop index is written or has its address taken inside the
/// body. The body is already comment-stripped, but whitespace is preserved.
fn induction_written(chars: &[char], var: &str, start: usize, end: usize) -> Option<usize> {
    let needle: Vec<char> = var.chars().collect();
    let mut i = start;
    while i < end {
        let matches_var = i + needle.len() <= end
            && chars[i..i + needle.len()] == needle[..]
            && (i == start || !is_word_char(chars[i - 1]))
            && (i + needle.len() == end || !is_word_char(chars[i + needle.len()]));
        if !matches_var {
            i += 1;
            continue;
        }
        let next = skip_ws(chars, i + needle.len()).min(end);
        let rest: String = chars[next..(next + 3).min(end)].iter().collect();
        let mut prev = i;
        while prev > start && chars[prev - 1].is_whitespace() {
            prev -= 1;
        }
        let before: String = chars[prev.saturating_sub(2).max(start)..prev]
            .iter()
            .collect();
        let assigned = (rest.starts_with('=') && !rest.starts_with("=="))
            || [
                "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--",
            ]
            .iter()
            .any(|op| rest.starts_with(op));
        if assigned || before.ends_with("++") || before.ends_with("--") || before.ends_with('&') {
            return Some(i);
        }
        i += needle.len();
    }
    None
}

/// Parse one `for` header starting at `for_idx`. Returns `(trips, body range)`.
fn parse_for_loop(
    chars: &[char],
    for_idx: usize,
) -> Result<(u32, Option<(usize, usize)>), WgslDiagnostic> {
    let fail = |message: &str| custom_diag(chars, for_idx, message);
    let open = skip_ws(chars, for_idx + 3);
    if chars.get(open) != Some(&'(') {
        return Err(fail("Malformed `for` loop header."));
    }
    let close =
        matching_char(chars, open, '(', ')').ok_or_else(|| fail("Malformed `for` loop header."))?;
    let header: String = chars[open + 1..close].iter().collect();
    let parts: Vec<&str> = header.split(';').collect();
    if parts.len() != 3 {
        return Err(fail(
            "`for` loops need an initializer, condition and update.",
        ));
    }

    let (decl, start_text) = parts[0]
        .split_once('=')
        .ok_or_else(|| fail("Malformed `for` loop initializer."))?;
    let mut words = decl.split_whitespace();
    if words.next() != Some("var") {
        return Err(fail(
            "Custom `for` loops must declare their index with `var`.",
        ));
    }
    let var = words
        .next()
        .map(|word| word.split(':').next().unwrap_or(word))
        .filter(|name| is_identifier(name))
        .ok_or_else(|| fail("Malformed `for` loop initializer."))?;
    let start = parse_integer_literal(start_text)
        .ok_or_else(|| fail("Custom `for` loop start must be a plain integer literal."))?;

    let cond = parts[1].trim();
    let (op_pos, op) = ["<=", ">=", "<", ">"]
        .iter()
        .find_map(|op| cond.find(op).map(|pos| (pos, *op)))
        .ok_or_else(|| fail("Custom `for` condition must compare the index with a literal."))?;
    if cond[..op_pos].trim() != var {
        return Err(fail(
            "Custom `for` condition must compare the index with a literal.",
        ));
    }
    let bound = parse_integer_literal(&cond[op_pos + op.len()..])
        .ok_or_else(|| fail("Custom `for` bound must be a plain integer literal."))?;

    let ascending = matches!(op, "<" | "<=");
    let (step, moves_up) = parse_update(parts[2], var).ok_or_else(|| {
        fail("Custom `for` update must be `i++`, `i--`, `i += 1u`, `i -= 1u`, or `i = i + 1u`.")
    })?;
    if step <= 0 || moves_up != ascending {
        return Err(fail(
            "Custom `for` update must move toward the bound with a positive literal step.",
        ));
    }

    let span = if ascending {
        bound.checked_sub(start).and_then(|diff| {
            if op == "<=" {
                diff.checked_add(1)
            } else {
                Some(diff)
            }
        })
    } else {
        start.checked_sub(bound).and_then(|diff| {
            if op == ">=" {
                diff.checked_add(1)
            } else {
                Some(diff)
            }
        })
    };
    let too_large = || fail("Custom `for` bounds are too large to evaluate safely.");
    let trips = match span {
        None => return Err(too_large()),
        Some(span) if span <= 0 => 0,
        Some(span) => span
            .checked_add(step - 1)
            .map(|value| value / step)
            .ok_or_else(too_large)?,
    };
    if trips > i128::from(MAX_CUSTOM_LOOP_ITERATIONS) {
        return Err(custom_diag(
            chars,
            for_idx,
            format!(
                "Custom `for` loop can run {trips} iterations; the limit is {MAX_CUSTOM_LOOP_ITERATIONS}."
            ),
        ));
    }

    let body = {
        let after = skip_ws(chars, close + 1);
        if chars.get(after) == Some(&'{') {
            matching_char(chars, after, '{', '}').map(|end| (after + 1, end))
        } else {
            None
        }
    };
    if let Some((body_start, body_end)) = body {
        if let Some(idx) = induction_written(chars, var, body_start, body_end) {
            return Err(custom_diag(
                chars,
                idx,
                "Custom `for` loop index must not be modified or addressed inside the loop body.",
            ));
        }
    }
    Ok((trips as u32, body))
}

/// Bound custom WGSL loop cost before it can reach the live GPU pipeline.
/// `loop` and `while` are rejected. `for` loops must use a literal start,
/// literal bound, and simple positive literal step over an unmodified index.
/// A single loop is capped at 64 iterations and the snippet's worst-case
/// loop cost is capped at 256 iterations.
pub fn validate_custom_snippet(snippet: &str) -> Result<(), Vec<WgslDiagnostic>> {
    let mut errors = Vec::new();
    if snippet.len() > MAX_CUSTOM_FORMULA_BYTES {
        errors.push(WgslDiagnostic {
            line: 1,
            column: 1,
            message: format!(
                "Custom WGSL is {} bytes; the limit is {MAX_CUSTOM_FORMULA_BYTES} bytes.",
                snippet.len()
            ),
        });
    }
    let chars = strip_comments(snippet);
    let mut loop_stack: Vec<(usize, u64)> = Vec::new();
    let mut total_loop_cost = 0u64;
    let mut i = 0usize;
    while i < chars.len() {
        while loop_stack.last().is_some_and(|(end, _)| *end < i) {
            loop_stack.pop();
        }
        if !(chars[i].is_ascii_alphabetic() || chars[i] == '_') {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < chars.len() && is_word_char(chars[i]) {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        match word.as_str() {
            "loop" | "while" => errors.push(custom_diag(
                &chars,
                start,
                "Custom WGSL cannot use `loop` or `while`; use a `for` loop with a literal bound of at most 64 iterations.",
            )),
            "for" => match parse_for_loop(&chars, start) {
                Ok((trips, body)) => {
                    let outer = loop_stack.last().map(|(_, cost)| *cost).unwrap_or(1);
                    let cost = outer.saturating_mul(u64::from(trips));
                    if cost > u64::from(MAX_CUSTOM_LOOP_COST) {
                        errors.push(custom_diag(
                            &chars,
                            start,
                            format!(
                                "Custom `for` loop nest can run {cost} iterations; the total loop budget is {MAX_CUSTOM_LOOP_COST}."
                            ),
                        ));
                    }
                    total_loop_cost = total_loop_cost.saturating_add(cost);
                    if total_loop_cost > u64::from(MAX_CUSTOM_LOOP_COST) {
                        errors.push(custom_diag(
                            &chars,
                            start,
                            format!(
                                "Custom WGSL loops can run {total_loop_cost} iterations in total; the budget is {MAX_CUSTOM_LOOP_COST}."
                            ),
                        ));
                    }
                    if let Some((_, body_close)) = body {
                        loop_stack.push((body_close, cost));
                    }
                }
                Err(diag) => errors.push(diag),
            },
            _ => {}
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Extract the user's snippet from a wrapped custom formula module. The
/// wrapper marker is appended after the snippet, so use the last marker.
pub fn custom_snippet_from_wrapped(wrapped: &str) -> Option<&str> {
    wrapped
        .rsplit_once(CUSTOM_TEMPLATE_MARKER)
        .map(|(snippet, _)| snippet)
}

/// Validate loop-cost limits on an already wrapped custom formula module.
pub fn validate_custom_formula_source(wrapped: &str) -> Result<(), Vec<WgslDiagnostic>> {
    let snippet = custom_snippet_from_wrapped(wrapped).unwrap_or(wrapped);
    validate_custom_snippet(snippet)
}

/// Wrap a user distance-estimator snippet in the standard 3D template.
/// The snippet must define `fn custom_de(p: vec3<f32>) -> Field`; the snippet
/// is placed first so naga diagnostics use the user's own line numbers.
pub fn wrap_custom_formula(snippet: &str) -> String {
    let mut s = String::with_capacity(64 * 1024);
    s.push_str(snippet);
    s.push_str(CUSTOM_TEMPLATE_MARKER);
    s.push('\n');
    s.push_str(COMMON_WGSL);
    s.push_str(&field_fn("custom_de(p)"));
    s.push_str(LIGHTING_WGSL);
    s.push_str(ENTRY_3D_WGSL);
    s.push_str(POST_WGSL);
    s
}

pub fn hash_source(source: &str) -> u64 {
    // FNV-1a 64-bit; stable across runs and platforms.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in source.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_3d_shader_validates_with_naga() {
        for formula in FormulaId::ALL_3D {
            let src = compose_3d_wgsl(formula, QualityPreset::Balanced);
            if let Err(d) = validate_wgsl(&src) {
                panic!("3D {formula:?} shader failed validation: {d:?}");
            }
        }
    }

    #[test]
    fn every_builtin_2d_shader_validates_with_naga() {
        for formula in FormulaId::ALL_2D {
            let src = compose_2d_wgsl(formula, QualityPreset::Balanced);
            if let Err(d) = validate_wgsl(&src) {
                panic!("2D {formula:?} shader failed validation: {d:?}");
            }
        }
    }

    #[test]
    fn full_shader_validates_with_naga() {
        let src = compose_full_wgsl();
        if let Err(d) = validate_wgsl(&src) {
            panic!("full shader failed validation: {d:?}");
        }
    }

    #[test]
    fn custom_formula_wrapper_accepts_valid_snippet() {
        let snippet = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p);\n    let d = (length(q) - 1.0) * 0.5;\n    return Field(max(d, 0.0), abs(length(q) - 1.0), length(q), 1.0, 0.0);\n}\n";
        let wrapped = wrap_custom_formula(snippet);
        if let Err(d) = validate_wgsl(&wrapped) {
            panic!("custom wrapper failed validation: {d:?}");
        }
    }

    #[test]
    fn broken_custom_snippet_returns_structured_diagnostic() {
        let snippet = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p)\n    return Field(1.0, 1.0, 1.0, 1.0, 0.0);\n}\n";
        let wrapped = wrap_custom_formula(snippet);
        let errs = validate_wgsl(&wrapped).expect_err("broken snippet must fail");
        assert!(!errs.is_empty());
        let first = &errs[0];
        assert!(
            first.line >= 2 && first.line <= 4,
            "line should point into snippet: {first:?}"
        );
        assert!(!first.message.is_empty());
        // The loop validation must not panic for arbitrary garbage either.
        assert!(validate_wgsl("this is not wgsl @@@").is_err());
    }

    #[test]
    fn custom_loop_cost_is_bounded() {
        let wrap = |body: &str| {
            format!("fn custom_de(p: vec3<f32>) -> Field {{ {body} return Field(1.0, 0.0, 0.0, 1.0, 0.0); }}")
        };
        assert!(validate_custom_snippet(&wrap("loop { }")).is_err());
        assert!(validate_custom_snippet(&wrap("while (true) { }")).is_err());
        assert!(
            validate_custom_snippet(&wrap("for (var i = 0u; i < 1000000000u; i++) { }")).is_err()
        );
        assert!(validate_custom_snippet(&wrap("for (var i = 0u; i < 64u; i++) { }")).is_ok());
        assert!(
            validate_custom_snippet(&wrap("for (var i = 0u; i < 8u; i++) { i = 0u; }")).is_err()
        );
        assert!(validate_custom_snippet(&wrap(
            "for (var i = 0u; i < 16u; i++) { for (var j = 0u; j < 16u; j++) { } }"
        ))
        .is_err());
        let nested_ok = wrap("for (var i = 0u; i < 8u; i++) { for (var j = 0u; j < 8u; j++) { } }");
        assert!(validate_custom_snippet(&nested_ok).is_ok());
        let wrapped = wrap_custom_formula(&wrap("for (var i = 0u; i < 4u; i++) { }"));
        assert!(validate_custom_formula_source(&wrapped).is_ok());
        assert!(validate_custom_snippet(&wrap(
            "// loop { }\nfor (var i = 0u; i < 4u; i += 1u) { }"
        ))
        .is_ok());
        assert!(validate_custom_snippet(&wrap(
            "/* while (true) { } */ for (var i = 4u; i > 0u; i--) { }"
        ))
        .is_ok());
    }

    #[test]
    fn custom_loop_validator_rejects_marker_trick_and_overflow() {
        let sneaky = format!(
            "fn custom_de(p: vec3<f32>) -> Field {{ /* {CUSTOM_TEMPLATE_MARKER} */ for (var i = 0u; i < 1000u; i++) {{ }} return Field(1.0, 0.0, 0.0, 1.0, 0.0); }}"
        );
        let wrapped = wrap_custom_formula(&sneaky);
        assert!(
            validate_custom_formula_source(&wrapped).is_err(),
            "a marker inside a comment must not hide the loop"
        );
        let overflow = "fn custom_de(p: vec3<f32>) -> Field { for (var i = -170141183460469231731687303715884105727; i < 170141183460469231731687303715884105727; i++) { } return Field(1.0, 0.0, 0.0, 1.0, 0.0); }";
        let errs =
            validate_custom_snippet(overflow).expect_err("overflowing bounds must be rejected");
        assert!(!errs.is_empty());
    }

    #[test]
    fn hash_source_is_stable_and_sensitive() {
        assert_eq!(hash_source("abc"), hash_source("abc"));
        assert_ne!(hash_source("abc"), hash_source("abd"));
    }
}
