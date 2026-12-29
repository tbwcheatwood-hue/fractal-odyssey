// Locked host template for AI-authored WGSL distance estimators.
// Included after common.wgsl. All camera, lighting, normals, AO, shadows,
// fog and finite guards stay in the host. Only ai_fractal_de is AI-authored.

struct AiParams {
    p0: vec4<f32>,
    p1: vec4<f32>,
    time: f32,
    max_iter: i32,
    fudge_factor: f32,
    _pad: f32,
};

fn ai_params() -> AiParams {
    return AiParams(
        u.ai_p0,
        u.ai_p1,
        u.ai_meta.x,
        i32(clamp(u.ai_meta.y, 4.0, 32.0)),
        clamp(u.ai_meta.z, 0.25, 1.0),
        0.0
    );
}

fn rot2d(v: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(v.x * c - v.y * s, v.x * s + v.y * c);
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / max(k, 1.0e-5), 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

fn box_fold(p: vec3<f32>, limit: vec3<f32>) -> vec3<f32> {
    let l = max(abs(limit), vec3<f32>(0.05));
    return clamp(p, -l, l) * 2.0 - p;
}

fn sphere_fold(p: vec3<f32>, min_radius: f32, fixed_radius: f32) -> vec3<f32> {
    let fixed = max(abs(fixed_radius), 0.1);
    let min_r = clamp(abs(min_radius), 0.01, fixed);
    let r2 = dot(p, p);
    var scale = 1.0;
    if (r2 < fixed * fixed) {
        scale = (fixed * fixed) / max(r2, min_r * min_r);
    }
    return p * scale;
}

fn kaleido_fold(p: vec3<f32>, power: f32, offset: f32) -> vec3<f32> {
    let n = max(round(abs(power)), 2.0);
    let sector = TAU / n;
    let ang = atan2(p.z, p.x) + offset;
    let a2 = ang - sector * floor(ang / sector) - sector * 0.5;
    let r = length(p.xz);
    return vec3<f32>(cos(a2) * r, p.y, sin(a2) * r);
}

fn sd_octahedron(p: vec3<f32>, s: f32) -> f32 {
    let q = abs(p);
    return (q.x + q.y + q.z - max(s, 0.05)) * 0.57735027;
}

// === AI_DE_START ===
// Must define: fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32>
// returns vec2(distance_estimate, orbit_trap_0_to_1)
// === AI_DE_END ===

fn custom_de(p: vec3<f32>) -> Field {
    let r = ai_fractal_de(p, ai_params());
    let ok = r.x == r.x && r.y == r.y && abs(r.x) < 1.0e6 && abs(r.y) < 1.0e6;
    let d = select(1.0e4, r.x, ok);
    let trap = clamp(select(0.5, r.y, ok), 0.0, 1.0);
    return Field(max(d, 0.0), trap, trap, 1.0 + f32(u.ai_meta.y), 0.0);
}

fn field(p: vec3<f32>) -> Field {
    var f = custom_de(p);
    f.d = max(f.d * clamp(u.params3.w, 0.1, 4.0), 0.0);
    return f;
}
