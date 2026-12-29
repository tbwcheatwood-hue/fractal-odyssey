//! Static safety gate and CPU naga validation for AI-authored WGSL snippets.

use crate::ai_fractal::schema::MAX_AI_WGSL_BYTES;
use crate::ai_fractal::wgsl_template::{self, AssembledWgsl};
use crate::shaders::WgslDiagnostic;

const MAX_FOR_BOUND: i128 = 32;
const MAX_LOOP_COST: i128 = 1024;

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

fn diag(chars: &[char], pos: usize, message: impl Into<String>) -> WgslDiagnostic {
    let mut line = 1usize;
    let mut column = 1usize;
    for &c in chars.iter().take(pos.min(chars.len())) {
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

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn skip_ws(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

fn matching_char(chars: &[char], open: usize, a: char, b: char) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, &c) in chars.iter().enumerate().skip(open) {
        if c == a {
            depth += 1;
        } else if c == b {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn parse_int(text: &str) -> Option<i128> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut t = compact.trim();
    if let Some(s) = t.strip_suffix('u').or_else(|| t.strip_suffix('i')) {
        t = s;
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

fn condition_bound(cond: &str, var: &str) -> Option<(bool, bool, i128, bool)> {
    // Returns (ascending, inclusive, bound, uses_max_iter).
    let (op_pos, op) = ["<=", ">=", "<", ">"]
        .iter()
        .find_map(|op| cond.find(op).map(|p| (p, *op)))?;
    if cond[..op_pos].trim() != var {
        return None;
    }
    let rhs = cond[op_pos + op.len()..].trim();
    let uses_max_iter = rhs == "u.max_iter" || rhs == "(u.max_iter)";
    let bound = if uses_max_iter {
        MAX_FOR_BOUND
    } else {
        parse_int(rhs)?
    };
    Some((
        matches!(op, "<" | "<="),
        matches!(op, "<=" | ">="),
        bound,
        uses_max_iter,
    ))
}

fn update_step(update: &str, var: &str) -> Option<(i128, bool)> {
    let s: String = update.chars().filter(|c| !c.is_whitespace()).collect();
    if s == format!("{var}++") || s == format!("++{var}") {
        return Some((1, true));
    }
    if s == format!("{var}--") || s == format!("--{var}") {
        return Some((1, false));
    }
    if let Some(rest) = s.strip_prefix(&format!("{var}+=")) {
        return Some((parse_int(rest)?, true));
    }
    if let Some(rest) = s.strip_prefix(&format!("{var}-=")) {
        return Some((parse_int(rest)?, false));
    }
    if let Some(rest) = s.strip_prefix(&format!("{var}=")) {
        if let Some(v) = rest.strip_prefix(&format!("{var}+")) {
            return Some((parse_int(v)?, true));
        }
        if let Some(v) = rest.strip_prefix(&format!("{var}-")) {
            return Some((parse_int(v)?, false));
        }
    }
    None
}

fn audit_for_loop(chars: &[char], for_idx: usize) -> Result<i128, WgslDiagnostic> {
    let fail = |msg: &str| diag(chars, for_idx, msg);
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
        .map(|w| w.split(':').next().unwrap_or(w))
        .filter(|w| !w.is_empty())
        .ok_or_else(|| fail("Malformed `for` loop initializer."))?;
    let start = parse_int(start_text)
        .ok_or_else(|| fail("Custom `for` loop start must be a plain integer literal."))?;
    let (ascending, inclusive, bound, uses_max_iter) = condition_bound(parts[1].trim(), var)
        .ok_or_else(|| {
            fail("Custom `for` condition must compare the index with a literal or u.max_iter.")
        })?;
    if !uses_max_iter && !(0..=MAX_FOR_BOUND).contains(&bound) {
        return Err(diag(
            chars,
            for_idx,
            format!("Custom `for` loop bound {bound} exceeds the hard cap of {MAX_FOR_BOUND}."),
        ));
    }
    if uses_max_iter && bound > MAX_FOR_BOUND {
        return Err(diag(
            chars,
            for_idx,
            "`u.max_iter` must stay at or below 32.",
        ));
    }
    let (step, moves_up) = update_step(parts[2], var)
        .ok_or_else(|| fail("Custom `for` update must be `i++`, `i--`, `i += 1`, or `i -= 1`."))?;
    if step <= 0 || moves_up != ascending {
        return Err(fail(
            "Custom `for` update must move toward the bound with a positive literal step.",
        ));
    }
    let span = if ascending {
        if inclusive {
            bound.checked_sub(start).and_then(|d| d.checked_add(1))
        } else {
            bound.checked_sub(start)
        }
    } else if inclusive {
        start.checked_sub(bound).and_then(|d| d.checked_add(1))
    } else {
        start.checked_sub(bound)
    }
    .ok_or_else(|| fail("Custom `for` bounds overflow."))?;
    if span <= 0 {
        return Ok(0);
    }
    let trips = span
        .checked_add(step - 1)
        .map(|v| v / step)
        .ok_or_else(|| fail("Custom `for` bounds overflow."))?;
    if trips > MAX_FOR_BOUND {
        return Err(diag(
            chars,
            for_idx,
            format!("Custom `for` loop can run {trips} iterations; the limit is {MAX_FOR_BOUND}."),
        ));
    }
    Ok(trips)
}

/// Audit a raw AI snippet before it is spliced into the host template.
/// Diagnostics use line/column positions relative to the snippet.
pub fn validate_static(wgsl_de: &str, is_2d: bool) -> Result<(), Vec<WgslDiagnostic>> {
    let mut errors = Vec::new();
    if wgsl_de.trim().is_empty() {
        errors.push(WgslDiagnostic {
            line: 1,
            column: 1,
            message: "The WGSL snippet is empty.".into(),
        });
        return Err(errors);
    }
    if wgsl_de.len() > MAX_AI_WGSL_BYTES {
        errors.push(WgslDiagnostic {
            line: 1,
            column: 1,
            message: format!(
                "AI WGSL snippet is {} bytes; the limit is {MAX_AI_WGSL_BYTES} bytes.",
                wgsl_de.len()
            ),
        });
        return Err(errors);
    }
    let chars = strip_comments(wgsl_de);
    let text: String = chars.iter().collect();
    for attr in [
        "@vertex",
        "@fragment",
        "@compute",
        "@group",
        "@binding",
        "workgroupBarrier",
        "texture_",
        "sampler",
        "atomic",
    ] {
        if let Some(pos) = text.find(attr) {
            errors.push(diag(
                &chars,
                pos,
                format!("Forbidden token `{attr}` in AI WGSL snippet."),
            ));
        }
    }

    let mut loop_cost_total = 0i128;
    let mut i = 0usize;
    while i < chars.len() {
        if !is_ident_start(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < chars.len() && is_ident_char(chars[i]) {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        match word.as_str() {
            "while" => errors.push(diag(
                &chars,
                start,
                "AI WGSL cannot use `while` loops. Use a bounded `for` loop.",
            )),
            "loop" => errors.push(diag(
                &chars,
                start,
                "AI WGSL cannot use unbounded `loop`. Use a bounded `for` loop.",
            )),
            "storage" => errors.push(diag(&chars, start, "AI WGSL cannot use storage resources.")),
            "for" => match audit_for_loop(&chars, start) {
                Ok(trips) => {
                    loop_cost_total = loop_cost_total.saturating_add(trips.max(1));
                    if loop_cost_total > MAX_LOOP_COST {
                        errors.push(diag(
                            &chars,
                            start,
                            format!(
                                "AI WGSL loop cost exceeds the total budget of {MAX_LOOP_COST}."
                            ),
                        ));
                    }
                }
                Err(e) => errors.push(e),
            },
            _ => {}
        }
    }

    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let signature = if is_2d {
        "fn ai_fractal_2d("
    } else {
        "fn ai_fractal_de("
    };
    let compact_signature = if is_2d {
        "fnai_fractal_2d("
    } else {
        "fnai_fractal_de("
    };
    if !compact.contains(compact_signature) {
        errors.push(WgslDiagnostic {
            line: 1,
            column: 1,
            message: format!(
                "Missing required entry signature `{signature}`. Define the full function before any other code."
            ),
        });
    }

    if errors.is_empty() {
        Ok(())
    } else {
        errors.sort_by_key(|d| (d.line, d.column));
        errors.dedup_by(|a, b| a.line == b.line && a.column == b.column && a.message == b.message);
        Err(errors)
    }
}

/// Validate the snippet's static safety rules and full assembled WGSL with
/// naga. Compiler line numbers are translated back to snippet-relative lines.
pub fn validate_static_and_naga(
    wgsl_de: &str,
    is_2d: bool,
) -> Result<AssembledWgsl, Vec<WgslDiagnostic>> {
    validate_static(wgsl_de, is_2d)?;
    let assembled = wgsl_template::assemble(wgsl_de, is_2d).map_err(|message| {
        vec![WgslDiagnostic {
            line: 1,
            column: 1,
            message,
        }]
    })?;
    if let Err(diags) = crate::shaders::validate_wgsl(&assembled.source) {
        let translated = diags
            .into_iter()
            .map(|d| {
                let line = if d.line >= assembled.ai_start_line {
                    d.line - (assembled.ai_start_line - 1)
                } else {
                    1
                };
                let mut message = d.message;
                if d.line < assembled.ai_start_line {
                    message = format!("host template: {message}");
                }
                WgslDiagnostic {
                    line: line.max(1),
                    column: d.column.max(1),
                    message,
                }
            })
            .collect();
        return Err(translated);
    }
    Ok(assembled)
}

/// Validate a complete assembled shader source (used by tests and last-gate
/// checks before a source reaches the live GPU pipeline).
pub fn validate_assembled_source(source: &str) -> Result<(), Vec<WgslDiagnostic>> {
    crate::shaders::validate_wgsl(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(body: &str) -> String {
        format!(
            "fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> {{\n{body}\n    return vec2<f32>(length(p) - 1.0, 0.5);\n}}\n"
        )
    }

    #[test]
    fn static_gate_rejects_forbidden_tokens() {
        for src in [
            "fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> { while (true) {} return vec2<f32>(1.0, 0.0); }",
            "fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> { loop {} return vec2<f32>(1.0, 0.0); }",
            "@group(0) fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(1.0, 0.0); }",
            "@binding(0) fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(1.0, 0.0); }",
            "@fragment fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(1.0, 0.0); }",
            "var<storage> buf: array<f32>; fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(1.0, 0.0); }",
            "fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> { texture_foo(); return vec2<f32>(1.0, 0.0); }",
        ] {
            assert!(validate_static(src, false).is_err(), "should reject: {src}");
        }
    }

    #[test]
    fn static_gate_accepts_clean_bounded_function() {
        let src = wrapped("for (var i = 0; i < 8; i = i + 1) { let q = p * 1.1; }");
        assert!(
            validate_static(&src, false).is_ok(),
            "{:?}",
            validate_static(&src, false)
        );
        let src2 = wrapped("for (var i = 0; i < u.max_iter; i++) { }");
        assert!(validate_static(&src2, false).is_ok());
        let wrong = wrapped("for (var i = 0; i < 64; i++) { }");
        let err = validate_static(&wrong, false).unwrap_err();
        assert!(
            err.iter().any(|e| e.message.contains("hard cap")),
            "{err:?}"
        );
    }

    #[test]
    fn static_gate_checks_signature_and_size() {
        assert!(validate_static("fn wrong() {}", false).is_err());
        let huge = format!(
            "fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> {{ // {}\n return vec2<f32>(1.0, 0.0); }}",
            "x".repeat(MAX_AI_WGSL_BYTES + 1)
        );
        assert!(validate_static(&huge, false).is_err());
    }
}
