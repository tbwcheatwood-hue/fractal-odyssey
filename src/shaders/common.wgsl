// FRACTAL ODYSSEY — GPU raymarcher, progressive accumulation and post process.
// Original WGSL implementation. Technique references (not copied code):
// Seb Lague's MIT ray-marching notes and general distance-estimator literature.

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;

struct U {
    resolution: vec4<f32>,
    tile_offset: vec4<f32>,
    target_resolution: vec4<f32>,
    cam_pos: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    params0: vec4<f32>,       // power, scale, fold, bailout
    params1: vec4<f32>,       // offset xyz, rotation y (deg)
    params2: vec4<f32>,       // twist, symmetry, repeat, blend
    params3: vec4<f32>,       // rotation x, rotation z, zoom2d, de_scale
    animation: vec4<f32>,     // time, fold_amp, power_amp, rotation_speed
    anim2: vec4<f32>,         // pulse_amp, palette_speed, fog_speed, unused
    mat0: vec4<f32>,          // albedo rgb, metallic
    mat1: vec4<f32>,          // roughness, reflectance, glass, emission_strength
    mat2: vec4<f32>,          // emission rgb, iridescence
    mat3: vec4<f32>,          // color_mode, pattern, pattern_strength, palette_offset
    pal: array<vec4<f32>, 6>,
    key_dir: vec4<f32>,       // xyz direction to light, w intensity
    key_col: vec4<f32>,
    fill_dir: vec4<f32>,
    fill_col: vec4<f32>,
    rim_dir: vec4<f32>,
    rim_col: vec4<f32>,
    point_pos: vec4<f32>,     // xyz, w radius
    point_col: vec4<f32>,     // rgb, w intensity
    ambient: vec4<f32>,       // rgb, w intensity
    fog_col: vec4<f32>,       // rgb, w density
    fog_params: vec4<f32>,    // height, falloff, volumetric strength, unused
    post0: vec4<f32>,         // exposure, saturation, contrast, vignette
    post1: vec4<f32>,         // ao_strength, shadow_softness, bloom_threshold, bloom_strength
    post2: vec4<f32>,         // reflection_strength, flash_limit, film_grain, unused
    render0: vec4<f32>,       // sample index, sample count, ao steps, shadow steps
    render1: vec4<f32>,       // fog steps, reflection steps, epsilon, step factor
    render2: vec4<u32>,       // iterations, max steps, flags, formula id
    misc: vec4<f32>,
    // AI Fractal Lab tail. Built-in formulas ignore these fields.
    ai_p0: vec4<f32>,         // dynamic slider slots 0..3
    ai_p1: vec4<f32>,         // dynamic slider slots 4..7
    ai_meta: vec4<f32>,       // time, max_iter, step_fudge, orbit_trap_mode
    ai_base: vec4<f32>,       // primitive id, primitive params xyz
    ai_base2: vec4<f32>,      // primitive param w, bailout, unused, unused
    ai_steps: array<vec4<f32>, 36>, // 12 fold steps x {header, params, vec_arg}
};

struct PostU {
    view_size: vec4<f32>,     // width, height, origin x, origin y in framebuffer pixels
    tex_size: vec4<f32>,      // render texture width, height
    post0: vec4<f32>,
    post1: vec4<f32>,
    post2: vec4<f32>,
    time_flags: vec4<f32>,    // time, flags, unused, unused
    dof: vec4<f32>,           // focus distance, aperture, max blur px, unused
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var prev_tex: texture_2d<f32>;
@group(0) @binding(2) var curr_tex: texture_storage_2d<rgba16float, write>;

// Post-process resources use group 1 so binding numbers never collide with
// the compute bind group layout.
@group(1) @binding(0) var<uniform> pu: PostU;
@group(1) @binding(1) var post_src: texture_2d<f32>;
@group(1) @binding(2) var post_dst: texture_storage_2d<rgba8unorm, write>;

struct Field {
    d: f32,
    trap: f32,
    trap2: f32,
    iter: f32,
    aux: f32,
};

// ---------------------------------------------------------------------------
// Math helpers
// ---------------------------------------------------------------------------

fn rot2(v: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(v.x * c - v.y * s, v.x * s + v.y * c);
}

fn rot_xyz(p: vec3<f32>, rx: f32, ry: f32, rz: f32) -> vec3<f32> {
    var q = p;
    let yz = rot2(q.yz, rx);
    q = vec3<f32>(q.x, yz.x, yz.y);
    let xz = rot2(q.xz, ry);
    q = vec3<f32>(xz.x, q.y, xz.y);
    let xy = rot2(q.xy, rz);
    q = vec3<f32>(xy.x, xy.y, q.z);
    return q;
}

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1 + 311.7) * 43758.5453123);
}

fn hash13(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let n000 = hash13(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash13(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash13(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash13(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash13(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash13(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash13(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash13(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, w.x);
    let nx10 = mix(n010, n110, w.x);
    let nx01 = mix(n001, n101, w.x);
    let nx11 = mix(n011, n111, w.x);
    return mix(mix(nx00, nx10, w.y), mix(nx01, nx11, w.y), w.z);
}

fn fbm3(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    var a = 0.5;
    var sum = 0.0;
    for (var i = 0; i < 3; i = i + 1) {
        sum += a * noise3(p);
        p = p * 2.03 + vec3<f32>(17.1, 3.7, 9.2);
        a *= 0.5;
    }
    return sum;
}

fn sd_box(p: vec3<f32>, b: vec3<f32>) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0);
}

fn halton(index_in: u32, base: u32) -> f32 {
    var index = index_in;
    var f = 1.0;
    var r = 0.0;
    for (var i = 0; i < 16; i = i + 1) {
        if (index == 0u) {
            break;
        }
        f = f / f32(base);
        r = r + f * f32(index % base);
        index = index / base;
    }
    return r;
}

// ---------------------------------------------------------------------------
// Domain transform
// ---------------------------------------------------------------------------

fn domain(p_in: vec3<f32>) -> vec3<f32> {
    let rx = radians(u.params3.x);
    let ry = radians(u.params1.w + u.animation.w * u.animation.x);
    let rz = radians(u.params3.y);
    var p = rot_xyz(p_in, rx, ry, rz);

    // Domain repetition.
    let rep = u.params2.z;
    if (rep > 0.05) {
        p = p - rep * round(p / rep);
    }

    // Rotational symmetry around the vertical axis.
    let sym = u.params2.y;
    if (sym >= 2.0) {
        let sector = TAU / sym;
        let a = atan2(p.z, p.x);
        let a2 = a - sector * round(a / sector);
        let r = length(p.xz);
        p = vec3<f32>(cos(a2) * r, p.y, sin(a2) * r);
    }
    return p;
}


fn palette(t_in: f32) -> vec3<f32> {
    var t = fract(t_in);
    let s = t * 5.0;
    let i = i32(floor(s));
    let f = smoothstep(0.0, 1.0, fract(s));
    let a = u.pal[clamp(i, 0, 5)].rgb;
    let b = u.pal[clamp(i + 1, 0, 5)].rgb;
    return mix(a, b, f);
}

fn env_color(dir_in: vec3<f32>) -> vec3<f32> {
    let dir = normalize(dir_in);
    let h = smoothstep(-0.25, 0.7, dir.y);
    let low = u.fog_col.rgb * 0.5 + u.pal[0].rgb * 0.14;
    let high = mix(u.fog_col.rgb * 0.9, palette(0.58 + 0.1 * dir.x) * 0.6, 0.48) + u.ambient.rgb * 0.1;
    var c = mix(low, high, h) * 0.62;
    let sun = pow(max(dot(dir, normalize(u.key_dir.xyz)), 0.0), 48.0);
    c += u.key_col.rgb * min(u.key_col.w, 4.0) * sun * 0.16;
    c += palette(0.86) * pow(max(dot(dir, normalize(u.fill_dir.xyz)), 0.0), 6.0) * 0.05;
    let stars = step(0.9993, hash13(floor(dir * 520.0))) * smoothstep(0.12, 0.5, dir.y);
    c += vec3<f32>(stars) * (0.25 + 0.3 * palette(0.3));
    return c;
}

// Triplanar procedural pattern. Returns a brightness multiplier.
fn pattern_value(p: vec3<f32>, n: vec3<f32>) -> f32 {
    let kind = u.mat3.y;
    if (kind < 0.5) {
        return 1.0;
    }
    let aw = pow(abs(n), vec3<f32>(4.0)) + vec3<f32>(1.0e-5);
    let w = aw / (aw.x + aw.y + aw.z);
    var val = 0.0;
    if (kind < 1.5) {
        // Triplanar veins.
        let vx = 1.0 - abs(noise3(vec3<f32>(p.y, p.z, 0.0) * 2.6 + vec3<f32>(1.0, 4.0, 0.0)) * 2.0 - 1.0);
        let vy = 1.0 - abs(noise3(vec3<f32>(p.x, p.z, 7.0) * 2.6 + vec3<f32>(9.0, 2.0, 0.0)) * 2.0 - 1.0);
        let vz = 1.0 - abs(noise3(vec3<f32>(p.x, p.y, 13.0) * 2.6 + vec3<f32>(3.0, 8.0, 0.0)) * 2.0 - 1.0);
        val = (w.x * vx + w.y * vy + w.z * vz) * 0.8 + 0.15 * fbm3(p * 1.7);
    } else if (kind < 2.5) {
        // Brushed metal: stretched noise along the dominant surface axis.
        let bx = noise3(vec3<f32>(p.x * 1.2, p.y * 38.0, p.z * 1.2));
        let by = noise3(vec3<f32>(p.x * 38.0, p.y * 1.2, p.z * 1.2));
        let bz = noise3(vec3<f32>(p.x * 1.2, p.y * 38.0, p.z * 1.2) + vec3<f32>(11.0));
        val = w.x * bx + w.y * by + w.z * bz;
    } else {
        // Ceramic speckle.
        let sp = hash13(floor(p * 46.0)) * 0.65 + noise3(p * 7.0) * 0.35;
        val = 0.2 + 0.8 * sp;
    }
    return mix(1.0, 0.48 + 0.95 * val, clamp(u.mat3.z, 0.0, 1.0));
}

// ---------------------------------------------------------------------------
// Lighting
// ---------------------------------------------------------------------------

