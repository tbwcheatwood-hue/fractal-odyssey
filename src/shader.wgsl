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

// ---------------------------------------------------------------------------
// 3D formulas — each returns distance estimate plus orbit information.
// ---------------------------------------------------------------------------

fn f_bulb(p: vec3<f32>, julia: bool) -> Field {
    let iters = u.render2.x;
    let pw = clamp(u.params0.x + u.animation.z * sin(u.animation.x * 0.31), 2.0, 16.0);
    let sc = clamp(u.params0.y, 0.6, 2.5);
    let bail = clamp(u.params0.w, 1.5, 64.0);
    let c = u.params1.xyz;
    var q = domain(p);
    if (julia) {
        q = q * sc;
    } else {
        q = (q - c * 0.3) * sc;
    }
    var z = q;
    let cc = select(q, c * sc, julia);
    var dr = 1.0;
    var r = 0.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    for (var i = 0u; i < iters; i = i + 1u) {
        r = length(z);
        if (r > bail) {
            break;
        }
        let rr = max(r, 1.0e-6);
        let theta = acos(clamp(z.z / rr, -1.0, 1.0));
        let phi = atan2(z.y, z.x);
        dr = pow(rr, max(pw - 1.0, 1.0)) * pw * dr + 1.0;
        let th = theta * pw;
        let ph = phi * pw;
        let zr = pow(rr, pw);
        z = zr * vec3<f32>(sin(th) * cos(ph), sin(th) * sin(ph), cos(th)) + cc;
        trap = min(trap, abs(length(z) - 1.0));
        trap2 = min(trap2, abs(z.x) + abs(z.y) * 0.6 + abs(z.z) * 0.35);
        iter = iter + 1.0;
    }
    let rl = max(length(z), 1.0);
    let d = 0.5 * log(rl) * rl / max(dr, 1.0e-9);
    return Field(max(d, 0.0) / sc, trap, trap2, iter, rl);
}

fn f_box(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 1.25, 4.0);
    let fold = clamp(u.params0.z + u.animation.y * sin(u.animation.x * 0.27), 0.5, 1.5);
    let mr = 0.5;
    let bail2 = clamp(u.params0.w, 1.5, 64.0) * clamp(u.params0.w, 1.5, 64.0);
    let c = u.params1.xyz;
    var z = domain(p);
    var dr = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    var r2 = 0.0;
    for (var i = 0u; i < iters; i = i + 1u) {
        z = clamp(z, vec3<f32>(-fold), vec3<f32>(fold)) * 2.0 - z;
        r2 = dot(z, z);
        if (r2 < mr * mr) {
            let f = (fold * fold) / (mr * mr);
            z = z * f;
            dr = dr * f;
        } else if (r2 < 1.0) {
            let f = 1.0 / max(r2, 1.0e-6);
            z = z * f;
            dr = dr * f;
        }
        z = z * sc + c;
        dr = dr * abs(sc) + 1.0;
        trap = min(trap, abs(z.z));
        trap2 = min(trap2, length(z));
        r2 = dot(z, z);
        iter = iter + 1.0;
        if (r2 > bail2) {
            break;
        }
    }
    let rl = sqrt(max(r2, 1.0001));
    let d = 0.25 * log(max(r2, 1.0001)) * rl / max(dr, 1.0e-9);
    return Field(max(d, 0.0), trap, trap2, iter, rl);
}

fn f_menger(p: vec3<f32>) -> Field {
    let iters = min(u.render2.x, 10u);
    let sc = clamp(u.params0.y, 0.6, 2.0);
    let drill = 2.0 + clamp(u.params0.z, 0.7, 1.3);
    var q = (domain(p) - u.params1.xyz * 0.25) * sc;
    var d = sd_box(q, vec3<f32>(1.0));
    var s = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    for (var i = 0u; i < iters; i = i + 1u) {
        let a = (fract(q * s * 0.5 + 0.5) - 0.5) * 2.0;
        s = s * 3.0;
        let r = abs(vec3<f32>(1.0) - drill * abs(a));
        let da = max(r.x, r.y);
        let db = max(r.y, r.z);
        let dc = max(r.z, r.x);
        let c = (min(da, min(db, dc)) - 1.0) / s;
        d = max(d, c);
        trap = min(trap, abs(c) * s);
        trap2 = min(trap2, abs(length(a) - 0.5));
        iter = iter + 1.0;
    }
    return Field(max(d, 0.0) / sc, trap, trap2, iter, d);
}

fn f_sierpinski(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 0.6, 2.0);
    let c = u.params1.xyz;
    var z = (domain(p) - c * 0.22) * sc;
    var s = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    for (var i = 0u; i < iters; i = i + 1u) {
        if (z.x + z.y < 0.0) {
            z = vec3<f32>(-z.x, -z.y, z.z);
        }
        if (z.x + z.z < 0.0) {
            z = vec3<f32>(-z.x, z.y, -z.z);
        }
        if (z.y + z.z < 0.0) {
            z = vec3<f32>(z.x, -z.y, -z.z);
        }
        z = z * 2.0 - vec3<f32>(0.82, 0.82, 0.82);
        s = s * 2.0;
        trap = min(trap, abs(z.x + z.y + z.z) * 0.3333333);
        trap2 = min(trap2, length(fract(z * 0.25) - 0.5));
        iter = iter + 1.0;
    }
    let d = length(z) / max(s, 1.0e-9);
    return Field(max(d, 0.0), trap, trap2, iter, d);
}

fn f_kifs(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 0.6, 2.0);
    let fold = clamp(u.params0.z + u.animation.y * sin(u.animation.x * 0.23), 1.5, 3.0);
    let c = u.params1.xyz;
    let tw = u.params2.x;
    // Scale the bailout far beyond the folded space so early escape does not
    // overestimate the distance. The potential is |z| / derivative.
    let bail2 = 1.0e12;
    var z = (domain(p) - c * 0.2) * sc;
    var dr = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    let shift = vec3<f32>(fold - 1.0) * vec3<f32>(0.72 + c.x * 0.18, 0.56 + c.y * 0.18, 0.5 + c.z * 0.18);
    for (var i = 0u; i < iters; i = i + 1u) {
        z = abs(z);
        let xz = rot2(z.xz, tw * 0.45 + f32(i) * 0.21);
        z = vec3<f32>(xz.x, z.y, xz.y);
        let xy = rot2(z.xy, tw * 0.25 + f32(i) * 0.13);
        z = vec3<f32>(xy.x, xy.y, z.z);
        if (z.x < z.y) {
            let t = z.x;
            z.x = z.y;
            z.y = t;
        }
        if (z.x < z.z) {
            let t = z.x;
            z.x = z.z;
            z.z = t;
        }
        if (z.y < z.z) {
            let t = z.y;
            z.y = z.z;
            z.z = t;
        }
        z = z * fold - shift;
        dr = dr * fold + 1.0;
        trap = min(trap, abs(z.y));
        trap2 = min(trap2, abs(z.x - z.z));
        iter = iter + 1.0;
        if (dot(z, z) > bail2) {
            break;
        }
    }
    let d = length(z) / max(dr, 1.0e-9);
    return Field(max(d, 0.0) / sc, trap, trap2, iter, d);
}

fn f_apollonian(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 0.6, 2.0);
    let kbase = clamp(u.params0.z, 0.8, 1.5);
    let tw = u.params2.x;
    var z = (domain(p) - u.params1.xyz * 0.2) * sc;
    var s = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    for (var i = 0u; i < iters; i = i + 1u) {
        z = -1.0 + 2.0 * fract(0.5 * z + 0.5);
        let yz = rot2(z.yz, tw * 0.25 + f32(i) * 0.11);
        z = vec3<f32>(z.x, yz.x, yz.y);
        let r2 = dot(z, z);
        let k = kbase / max(r2, 0.05);
        z = z * k;
        s = s * k;
        trap = min(trap, abs(length(z) - 1.0));
        trap2 = min(trap2, length(z - vec3<f32>(0.5, 0.5, 0.5)));
        iter = iter + 1.0;
    }
    let d = 0.25 * abs(z.y) / max(s, 1.0e-9);
    return Field(max(d, 0.0) / sc, trap, trap2, iter, d);
}

fn f_organic(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 0.6, 2.0);
    let fold = clamp(u.params0.z + u.animation.y * sin(u.animation.x * 0.22), 1.8, 3.0);
    let c = u.params1.xyz;
    let tw = u.params2.x;
    let bail2 = 1.0e12;
    var z = (domain(p) - c * 0.2) * sc;
    var dr = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    let centre = vec3<f32>(0.8, 0.68, 0.6) + c * 0.16;
    let shift = centre * (fold - 1.0);
    let radius = length(centre);
    for (var i = 0u; i < iters; i = i + 1u) {
        z = abs(z);
        // Full kaleidoscopic sort, then a wavy twist after the fold. The
        // varying angle bends straight arches into shell-like spirals.
        if (z.x < z.y) {
            let t = z.x;
            z.x = z.y;
            z.y = t;
        }
        if (z.x < z.z) {
            let t = z.x;
            z.x = z.z;
            z.z = t;
        }
        if (z.y < z.z) {
            let t = z.y;
            z.y = z.z;
            z.z = t;
        }
        z = z * fold - shift;
        let phase = f32(i) * 0.62;
        let a = tw * 0.75 + sin(phase) * 0.46;
        let yz = rot2(z.yz, a * 0.65);
        z = vec3<f32>(z.x, yz.x, yz.y);
        let xy = rot2(z.xy, a * 0.4);
        z = vec3<f32>(xy.x, xy.y, z.z);
        dr = dr * fold + 1.0;
        trap = min(trap, abs(length(z) - radius));
        trap2 = min(trap2, abs(z.x - z.z) * 0.7 + abs(z.y - 0.5));
        iter = iter + 1.0;
        if (dot(z, z) > bail2) {
            break;
        }
    }
    let d = length(z) / max(dr, 1.0e-9);
    return Field(max(d, 0.0) / sc, trap, trap2, iter, d);
}

fn f_hybrid(p: vec3<f32>) -> Field {
    let a = f_bulb(p, false);
    let b = f_box(p);
    let bl = clamp(u.params2.w, 0.0, 1.0);
    // Weight each shape in or out; at blend 0.5 both are present in a smooth union.
    let wa = smoothstep(0.0, 0.42, bl);
    let wb = smoothstep(0.0, 0.42, 1.0 - bl);
    let da = a.d + (1.0 - wa) * 0.8;
    let db = b.d + (1.0 - wb) * 0.8;
    let k = 0.16;
    let h = clamp(0.5 + 0.5 * (db - da) / k, 0.0, 1.0);
    let d = mix(da, db, h) - k * h * (1.0 - h);
    return Field(max(d, 0.0), mix(a.trap, b.trap, h), mix(a.trap2, b.trap2, h), mix(a.iter, b.iter, h), mix(a.aux, b.aux, h));
}

fn field(p: vec3<f32>) -> Field {
    var f: Field;
    switch u.render2.w {
        case 0u: {
            f = f_bulb(p, false);
        }
        case 1u: {
            f = f_box(p);
        }
        case 2u: {
            f = f_menger(p);
        }
        case 3u: {
            f = f_sierpinski(p);
        }
        case 4u: {
            f = f_kifs(p);
        }
        case 5u: {
            f = f_bulb(p, true);
        }
        case 6u: {
            f = f_apollonian(p);
        }
        case 7u: {
            f = f_hybrid(p);
        }
        case 8u: {
            f = f_organic(p);
        }
        default: {
            f = f_bulb(p, false);
        }
    }
    f.d = max(f.d * u.params3.w, 0.0);
    return f;
}

fn field_normal(p: vec3<f32>, e: f32) -> vec3<f32> {
    let dx = vec3<f32>(e, -e, -e);
    let dy = vec3<f32>(-e, -e, e);
    let dz = vec3<f32>(-e, e, -e);
    let a = field(p + dx).d;
    let b = field(p + dy).d;
    let c = field(p + dz).d;
    let d = field(p - dx).d;
    let ee = field(p - dy).d;
    let ff = field(p - dz).d;
    let g = vec3<f32>(a - d, b - ee, c - ff);
    let l = length(g);
    if (l < 1.0e-12) {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    return g / l;
}

// ---------------------------------------------------------------------------
// Palette and environment
// ---------------------------------------------------------------------------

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

fn distribution_ggx(nh: f32, rough: f32) -> f32 {
    let a = max(rough * rough, 0.003);
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 1.0e-5);
}

fn geometry_term(nv: f32, nl: f32, rough: f32) -> f32 {
    let k = (rough + 1.0) * (rough + 1.0) / 8.0;
    let gv = nv / (nv * (1.0 - k) + k);
    let gl = nl / (nl * (1.0 - k) + k);
    return gv * gl;
}

fn importance_ggx(n: vec3<f32>) -> vec3<f32> {
    // Sample direction for shadowing of the specular lobe only.
    return normalize(n + vec3<f32>(0.0, 0.01, 0.0));
}

fn soft_shadow(ro: vec3<f32>, rd: vec3<f32>) -> f32 {
    let steps = u32(clamp(u.render0.w, 1.0, 64.0));
    let k = max(u.post1.y, 0.5);
    var res = 1.0;
    var t = 0.012;
    for (var i = 0u; i < steps; i = i + 1u) {
        let h = field(ro + rd * t).d;
        if (h < 0.0002 * t) {
            return 0.0;
        }
        res = min(res, k * h / t);
        t = t + clamp(h * 0.85, 0.008, 0.28);
        if (t > 4.2) {
            break;
        }
    }
    return clamp(res, 0.0, 1.0);
}

fn shadow_few(ro: vec3<f32>, rd: vec3<f32>, steps: u32) -> f32 {
    var res = 1.0;
    var t = 0.05;
    for (var i = 0u; i < steps; i = i + 1u) {
        let h = field(ro + rd * t).d;
        if (h < 0.001) {
            return 0.0;
        }
        res = min(res, 2.5 * h / t);
        t = t + clamp(h * 0.9, 0.04, 0.45);
        if (t > 4.5) {
            break;
        }
    }
    return clamp(res, 0.0, 1.0);
}

fn ambient_occlusion(p: vec3<f32>, n: vec3<f32>) -> f32 {
    let steps = u32(clamp(u.render0.z, 1.0, 12.0));
    var occ = 0.0;
    var sca = 1.0;
    for (var i = 0u; i < steps; i = i + 1u) {
        let h = 0.014 + 0.085 * f32(i);
        let d = field(p + n * h).d;
        occ = occ + max(h - d, 0.0) * sca;
        sca = sca * 0.72;
    }
    return clamp(1.0 - 2.4 * occ * u.post1.x, 0.0, 1.0);
}

fn compute_base_color(p: vec3<f32>, n: vec3<f32>, f: Field, dist: f32, view_facing: f32) -> vec3<f32> {
    let mode = u.mat3.x;
    let iters = max(f32(u.render2.x), 1.0);
    var t = 0.0;
    if (mode < 0.5) {
        t = (f.iter / iters) * 2.6 + f.trap * 0.55 + f.trap2 * 0.12;
    } else if (mode < 1.5) {
        t = f.trap * 1.55 + f.trap2 * 0.38 + f.iter * 0.035;
    } else if (mode < 2.5) {
        t = dist * 0.085 + f.trap * 0.55 + f.iter * 0.02;
    } else if (mode < 3.5) {
        t = (p.y * 0.2 + p.x * 0.11 + p.z * 0.07) + f.trap2 * 0.3;
    } else {
        t = f.trap2 * 2.1 - f.trap * 0.72 + f.iter * 0.045;
    }
    let shift = u.mat3.w + u.anim2.y * u.animation.x;
    let pc = palette(t + shift);
    var base = mix(vec3<f32>(0.58), pc, 0.86) * u.mat0.rgb * 1.04;
    // Iridescence blends a second palette reading with view angle.
    let irid = palette(t + shift + 0.27 + (1.0 - view_facing) * 0.32);
    base = mix(base, irid * (0.45 + 0.55 * u.mat0.rgb), clamp(u.mat2.w, 0.0, 1.0) * 0.62);
    base = base * pattern_value(p, n);
    return max(base, vec3<f32>(0.0));
}

fn emission_color(f: Field, t_shift: f32) -> vec3<f32> {
    let iters = max(f32(u.render2.x), 1.0);
    let band = smoothstep(0.66, 0.92, fract(f.trap * 1.55 + f.trap2 * 0.38 + f.iter * 0.035 + t_shift));
    let pulse = 1.0 + u.anim2.x * sin(u.animation.x * 1.1 + f.iter * 0.4);
    return u.mat2.rgb * u.mat1.w * (0.025 + 0.95 * band) * max(pulse, 0.0);
}

fn trace_reflection(ro: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    let steps = u32(clamp(u.render1.y, 4.0, 128.0));
    let eps = max(u.render1.z * 2.0, 0.0008);
    var t = 0.025;
    for (var i = 0u; i < steps; i = i + 1u) {
        let p = ro + rd * t;
        let f = field(p);
        if (f.d < eps * max(t, 0.3)) {
            let n = field_normal(p, max(eps * 0.75, 0.0008));
            let facing = max(dot(n, -rd), 0.0);
            let base = compute_base_color(p, n, f, t, facing);
            let nl = max(dot(n, normalize(u.key_dir.xyz)), 0.0);
            let fill = max(dot(n, normalize(u.fill_dir.xyz)), 0.0);
            let lit = u.ambient.rgb * u.ambient.w * 0.6 + u.key_col.rgb * u.key_col.w * nl * 0.36
                + u.fill_col.rgb * u.fill_col.w * fill * 0.24;
            return base * lit * (1.0 - u.mat0.w) + emission_color(f, u.mat3.w) * 0.55;
        }
        t = t + max(f.d * 0.82, eps * 0.5);
        if (t > 14.0) {
            break;
        }
    }
    return env_color(rd);
}

fn light_terms(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, base: vec3<f32>, rough: f32, metal: f32, f0: vec3<f32>, use_shadow: bool) -> vec3<f32> {
    var col = vec3<f32>(0.0);
    let ndv = max(dot(n, v), 1.0e-4);

    // Key directional light.
    let lk = normalize(u.key_dir.xyz);
    let ndl = max(dot(n, lk), 0.0);
    if (ndl > 0.0 && u.key_col.w > 0.0) {
        var sh = 1.0;
        if (use_shadow && (u.render2.z & 2u) != 0u) {
            sh = soft_shadow(p + n * 0.006, lk);
        }
        let h = normalize(lk + v);
        let ndh = max(dot(n, h), 0.0);
        let vdh = max(dot(v, h), 0.0);
        let dist = distribution_ggx(ndh, rough);
        let geo = geometry_term(ndv, ndl, rough);
        let spec = min(dist * geo / max(4.0 * ndv * ndl, 1.0e-4), 10.0) * 0.18;
        let fres = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vdh, 5.0);
        let diffuse = base * (1.0 - metal);
        let spec_col = fres * spec + vec3<f32>(0.04) * (1.0 - rough) * (1.0 - rough) * spec;
        col += (diffuse * ndl * 0.44 + spec_col * ndl * 0.9) * u.key_col.rgb * u.key_col.w * sh;
    }

    // Fill directional light.
    let lf = normalize(u.fill_dir.xyz);
    let ndf = max(dot(n, lf), 0.0);
    if (ndf > 0.0 && u.fill_col.w > 0.0) {
        let h = normalize(lf + v);
        let spec = min(distribution_ggx(max(dot(n, h), 0.0), min(rough + 0.12, 1.0)) * 0.35, 6.0) * 0.11;
        col += (base * (1.0 - metal) * ndf * 0.38 + f0 * spec * ndf * 0.8) * u.fill_col.rgb * u.fill_col.w;
    }

    // Rim light.
    let lr = normalize(u.rim_dir.xyz);
    let ndr = max(dot(n, lr), 0.0);
    if (ndr > 0.0 && u.rim_col.w > 0.0) {
        let h = normalize(lr + v);
        let spec = min(distribution_ggx(max(dot(n, h), 0.0), min(rough + 0.05, 1.0)) * 0.55, 6.0) * 0.12;
        col += (base * (1.0 - metal) * ndr * 0.4 + f0 * spec * ndr * 0.8) * u.rim_col.rgb * u.rim_col.w * 0.7;
    }

    // Point light with inverse-square-like falloff.
    if (u.point_col.w > 0.0) {
        let dvec = u.point_pos.xyz - p;
        let d2 = dot(dvec, dvec);
        let dist = sqrt(max(d2, 1.0e-6));
        let lp = dvec / dist;
        let ndp = max(dot(n, lp), 0.0);
        let atten = u.point_col.w / (1.0 + d2 / max(u.point_pos.w * u.point_pos.w, 0.01));
        if (ndp > 0.0 && atten > 0.0005) {
            let h = normalize(lp + v);
            let spec = min(distribution_ggx(max(dot(n, h), 0.0), rough) * 0.5, 6.0) * 0.12;
            col += (base * (1.0 - metal) * ndp * 0.55 + f0 * spec * ndp * 0.8) * u.point_col.rgb * atten * 0.6;
        }
    }
    return col;
}

fn apply_fog(color_in: vec3<f32>, ro: vec3<f32>, rd: vec3<f32>, hit_dist: f32) -> vec3<f32> {
    let density0 = u.fog_col.w;
    if ((u.render2.z & 8u) == 0u || density0 <= 0.00001) {
        return color_in;
    }
    let steps = u32(clamp(u.render1.x, 1.0, 48.0));
    let tmax = min(hit_dist, 26.0);
    let dt = tmax / f32(steps);
    let lk = normalize(u.key_dir.xyz);
    var trans = 1.0;
    var scat = vec3<f32>(0.0);
    for (var i = 0u; i < steps; i = i + 1u) {
        let tt = (f32(i) + 0.5) * dt;
        let p = ro + rd * tt;
        var dens = density0 * exp(-max(p.y - u.fog_params.x, 0.0) * u.fog_params.y);
        dens = dens * (0.68 + 0.32 * noise3(p * 1.6 + vec3<f32>(0.0, u.animation.x * u.anim2.z * 0.08, u.animation.x * 0.03)));
        let shaft = shadow_few(p, lk, 3u);
        let phase = 0.6 + 0.4 * pow(max(dot(rd, lk), 0.0), 4.0);
        let lit = u.key_col.rgb * u.key_col.w * shaft * phase * 0.7
            + u.ambient.rgb * u.ambient.w * 0.6
            + u.fill_col.rgb * u.fill_col.w * 0.28;
        scat += trans * dens * dt * lit * u.fog_params.z * (u.fog_col.rgb * 2.8 + vec3<f32>(0.018)) * 0.03;
        trans *= exp(-dens * dt * 0.32);
        if (trans < 0.015) {
            break;
        }
    }
    return color_in * trans + scat;
}

fn render3d(uv: vec2<f32>) -> vec4<f32> {
    let ro = u.cam_pos.xyz;
    let aspect = u.target_resolution.x / max(u.target_resolution.y, 1.0);
    let tanh = u.cam_fwd.w;
    let ndc = vec2<f32>((uv.x * 2.0 - 1.0) * aspect * tanh, (1.0 - uv.y * 2.0) * tanh);
    let rd = normalize(u.cam_right.xyz * ndc.x + u.cam_up.xyz * ndc.y + u.cam_fwd.xyz);
    let eps = u.render1.z;
    let stepf = u.render1.w;
    let max_dist = 56.0;
    let max_steps = u.render2.y;
    var t = 0.02;
    var hit = false;
    var f = Field(1.0e9, 1.0e9, 1.0e9, 0.0, 0.0);
    for (var i = 0u; i < max_steps; i = i + 1u) {
        let p = ro + rd * t;
        f = field(p);
        if (f.d < eps * max(t, 0.18)) {
            hit = true;
            break;
        }
        t = t + max(f.d * stepf, eps * 0.42 * max(t, 0.2));
        if (t > max_dist) {
            break;
        }
    }

    var color = vec3<f32>(0.0);
    var depth = max_dist;
    if (hit) {
        depth = t;
        let p = ro + rd * t;
        let n = field_normal(p, max(eps * 0.55 * max(t, 0.45), 0.00045));
        let v = -rd;
        let ndv = max(dot(n, v), 1.0e-4);
        let shift = u.mat3.w + u.anim2.y * u.animation.x;
        let base = compute_base_color(p, n, f, t, ndv);
        let rough = clamp(u.mat1.x, 0.04, 1.0);
        let metal = clamp(u.mat0.w, 0.0, 1.0);
        let refl_weight = clamp(u.mat1.y, 0.0, 1.0);
        let f0 = mix(vec3<f32>(0.045), base, metal);
        let f0r = mix(f0, vec3<f32>(1.0), clamp(u.mat1.z, 0.0, 1.0) * 0.35);

        var ao = 1.0;
        if ((u.render2.z & 4u) != 0u) {
            ao = ambient_occlusion(p, n);
        }

        let lit = light_terms(p, n, v, base, rough, metal, f0, true);
        color = base * (1.0 - metal) * u.ambient.rgb * u.ambient.w * 0.62 * ao + lit;

        // Environment + optional one-bounce traced reflection.
        let fres = f0r + (vec3<f32>(1.0) - f0r) * pow(1.0 - ndv, 5.0);
        let refl_dir = reflect(rd, n);
        let refl_power = refl_weight * (0.12 + 0.88 * fres.x) * (1.0 - rough * 0.72) * u.post2.x;
        if (refl_power > 0.002) {
            var refl = env_color(refl_dir);
            if ((u.render2.z & 1u) != 0u) {
                refl = mix(refl, trace_reflection(p + n * 0.012, refl_dir), 0.78);
            }
            color = mix(color, color * 0.18 + refl * 0.92, clamp(refl_power, 0.0, 0.94));
        }

        // Emissive material. Glass-like tint adds a soft edge glow.
        let em = emission_color(f, shift);
        let edge = pow(1.0 - ndv, 2.5) * clamp(u.mat1.z, 0.0, 1.0);
        color += em * 1.15 + u.mat2.rgb * edge * (0.25 + 0.5 * emission_color(f, shift).g) * max(u.mat1.w, 0.15);
    } else {
        color = env_color(rd);
    }

    let fog_depth = select(min(depth, 12.0), depth, hit);
    color = apply_fog(color, ro, rd, fog_depth);
    if (!(color.x >= 0.0 && color.y >= 0.0 && color.z >= 0.0) || any(color > vec3<f32>(1.0e6))) {
        color = vec3<f32>(0.02, 0.025, 0.04);
    }
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(120.0)), depth);
}

// ---------------------------------------------------------------------------
// 2D fractal gallery
// ---------------------------------------------------------------------------

fn complex_mul(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

fn render2d(uv: vec2<f32>) -> vec4<f32> {
    let aspect = u.target_resolution.x / max(u.target_resolution.y, 1.0);
    let span = 3.2;
    let zm = exp2(u.params3.z);
    let center = u.cam_pos.xy;
    let c = vec2<f32>((uv.x - 0.5) * aspect * span, (uv.y - 0.5) * span) / zm + center;
    let iters = u.render2.x;
    let bail2 = 256.0;
    let id = u.render2.w;
    var z = vec2<f32>(0.0, 0.0);
    var color = vec3<f32>(0.0);
    var smooth_i = f32(iters);
    var inside = true;
    var orb = vec3<f32>(0.0);
    var n = 0u;

    if (id == 9u) {
        // Mandelbrot.
        z = vec2<f32>(0.0);
        for (var i = 0u; i < iters; i = i + 1u) {
            z = complex_mul(z, z) + c;
            let r2 = dot(z, z);
            orb += exp(-abs(z.x) * 2.0 - abs(z.y) * 2.0) * vec3<f32>(0.12, 0.05, 0.02) / f32(iters);
            if (r2 > bail2) {
                smooth_i = f32(i) + 1.0 - log2(max(log2(max(r2, 2.0)), 0.001));
                inside = false;
                n = i;
                break;
            }
        }
    } else if (id == 10u) {
        // Julia.
        z = c;
        let jc = u.params1.xy;
        for (var i = 0u; i < iters; i = i + 1u) {
            z = complex_mul(z, z) + jc;
            let r2 = dot(z, z);
            orb += exp(-abs(z.x) * 2.0 - abs(z.y) * 2.0) * vec3<f32>(0.12, 0.05, 0.02) / f32(iters);
            if (r2 > bail2) {
                smooth_i = f32(i) + 1.0 - log2(max(log2(max(r2, 2.0)), 0.001));
                inside = false;
                n = i;
                break;
            }
        }
    } else if (id == 11u) {
        // Burning Ship.
        z = vec2<f32>(0.0);
        for (var i = 0u; i < iters; i = i + 1u) {
            z = vec2<f32>(abs(z.x), abs(z.y));
            z = complex_mul(z, z) + c;
            let r2 = dot(z, z);
            orb += exp(-(abs(z.x) + abs(z.y)) * 2.0) * vec3<f32>(0.1, 0.04, 0.015) / f32(iters);
            if (r2 > bail2) {
                smooth_i = f32(i) + 1.0 - log2(max(log2(max(r2, 2.0)), 0.001));
                inside = false;
                n = i;
                break;
            }
        }
    } else {
        // Newton for z^3 - 1, with optional offset perturbation.
        z = c;
        let off = u.params1.xy * 0.15;
        for (var i = 8u; i < iters; i = i + 1u) {
            let z2 = complex_mul(z, z);
            let z3 = complex_mul(z2, z);
            let num = z3 - vec3<f32>(1.0, 0.0, 0.0).xy + off;
            let den = 3.0 * z2;
            let dl = max(dot(den, den), 1.0e-5);
            z = z - complex_mul(num, vec2<f32>(den.x, -den.y)) / dl;
            orb += vec3<f32>(0.02, 0.035, 0.06) / (0.05 + dot(z, z)) / f32(iters);
            if (dot(z, z) < 1.0e-7) {
                inside = false;
                n = i;
                break;
            }
        }
        if (inside) {
            inside = false;
        }
    }

    let shift = u.mat3.w + u.anim2.y * u.animation.x;
    if (inside) {
        // Interior of the set: deep palette-tinted shadow, never flat white.
        color = palette(shift + 0.02 + 0.06 * fract(c.x * 0.7 + c.y * 0.4)) * 0.035 + orb * 0.45;
    } else if (id == 12u) {
        let root = atan2(z.y, z.x);
        let basin = fract(root / TAU + 1.0 + shift + 0.04 * log(max(length(z), 0.01)));
        color = palette(basin * 1.6 + shift) * 0.92 + palette(basin * 1.6 + shift + 0.2) * 0.2 + orb * 0.7;
        color = mix(palette(basin * 1.6 + shift + 0.3) * 0.16, color, smoothstep(0.02, 0.35, length(z)));
    } else {
        let t = smooth_i * 0.115 + shift;
        let pc = palette(t);
        let pc2 = palette(t + 0.24);
        let deep = palette(t + 0.48) * 0.012 + vec3<f32>(0.003, 0.004, 0.01);
        color = pc * 0.92 + pc2 * 0.24 + orb * 1.25;
        // Far exterior fades to a dark palette shadow; detail bands near the
        // boundary stay vivid.
        color = mix(deep, color, smoothstep(1.5, 16.0, f32(n)));
    }

    let v = uv - vec2<f32>(0.5);
    let vig = 1.0 - dot(v, v) * u.post0.w * 0.9;
    color *= max(vig, 0.0);
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(80.0)), 8.0);
}

// ---------------------------------------------------------------------------
// Progressive HDR accumulation
// ---------------------------------------------------------------------------

@compute @workgroup_size(8, 8, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(u.resolution.xy);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let sample_i = u32(u.render0.x);
    let jx = halton(sample_i + 1u, 2u) - 0.5;
    let jy = halton(sample_i + 1u, 3u) - 0.5;
    let local = vec2<i32>(gid.xy);
    let full = u.tile_offset.xy + vec2<f32>(gid.xy) + vec2<f32>(0.5 + jx, 0.5 + jy);
    let uv = full / max(u.target_resolution.xy, vec2<f32>(1.0));
    var val: vec4<f32>;
    if (u.render2.w >= 9u) {
        val = render2d(uv);
    } else {
        val = render3d(uv);
    }
    val = vec4<f32>(clamp(val.rgb, vec3<f32>(0.0), vec3<f32>(160.0)), clamp(val.a, 0.01, 80.0));
    if (sample_i > 0u) {
        let prev = textureLoad(prev_tex, local, 0);
        let w = 1.0 / f32(sample_i + 1u);
        val = mix(prev, val, w);
    }
    textureStore(curr_tex, local, val);
}

// ---------------------------------------------------------------------------
// Shared post process (tone map, bloom, depth of field, grain, vignette)
// ---------------------------------------------------------------------------

fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn aces_film(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn grade(hdr_in: vec3<f32>, local_uv: vec2<f32>, seed: f32, post0: vec4<f32>, post1: vec4<f32>, post2: vec4<f32>, time: f32) -> vec3<f32> {
    var hdr = hdr_in;
    // Flash limiter. Lower flash_limit protects photosensitive viewers.
    let flash = max(post2.y, 0.5);
    let lum = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (lum > flash) {
        hdr = hdr * (flash / lum);
    }
    hdr = hdr * post0.x;
    hdr = aces_film(hdr);
    var c = srgb_encode(hdr);
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(l), c, post0.y);
    c = clamp((c - vec3<f32>(0.5)) * post0.z + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let v = local_uv - vec2<f32>(0.5);
    let vig = 1.0 - dot(v, v) * post0.w * 1.35;
    c = c * clamp(vig, 0.0, 1.0);
    let grain = (hash11(seed + time * 13.7) - 0.5) * post2.z;
    c = clamp(c + vec3<f32>(grain), vec3<f32>(0.0), vec3<f32>(1.0));
    return c;
}

fn bloom_and_dof_blit(frag_xy: vec2<f32>) -> vec4<f32> {
    let local = frag_xy - pu.view_size.zw;
    let view = max(pu.view_size.xy, vec2<f32>(1.0));
    let tex_dims = max(pu.tex_size.xy, vec2<f32>(1.0));
    let uv = local / view;
    let texel = tex_dims / view;
    let tdim = vec2<i32>(tex_dims);
    let center_xy = clamp(vec2<i32>(uv * tex_dims), vec2<i32>(0), tdim - vec2<i32>(1));
    let center = textureLoad(post_src, center_xy, 0);
    var color = center.rgb;

    // Depth of field from accumulated linear depth in alpha.
    let aperture = max(pu.dof.y, 0.0);
    if (aperture > 0.001) {
        let focus = max(pu.dof.x, 0.05);
        let coc = clamp(abs(center.a - focus) / max(center.a, 0.25) * aperture, 0.0, 1.0);
        let radius = coc * max(pu.dof.z, 1.0);
        if (radius > 0.35) {
            var acc = vec3<f32>(0.0);
            var wsum = 0.0;
            for (var i = 0; i < 12; i = i + 1) {
                let ang = f32(i) * 2.399963 + 0.7;
                let rr = sqrt((f32(i) + 0.5) / 12.0) * radius;
                let off = vec2<f32>(cos(ang), sin(ang)) * rr * texel;
                let xy = clamp(center_xy + vec2<i32>(off), vec2<i32>(0), tdim - vec2<i32>(1));
                let w = 1.0 + 0.35 * f32((i * 7) % 3);
                acc += textureLoad(post_src, xy, 0).rgb * w;
                wsum += w;
            }
            let blur = acc / max(wsum, 1.0);
            color = mix(color, blur, smoothstep(0.35, 1.0, radius));
        }
    }

    // Screen-space bloom from two soft rings of bright samples.
    let bloom_strength = max(pu.post1.w, 0.0);
    if (bloom_strength > 0.001 && ((bitcast<u32>(pu.time_flags.y) & 16u) != 0u)) {
        let threshold = max(pu.post1.z, 0.0);
        let flash = max(pu.post2.y, 0.5);
        var acc = vec3<f32>(0.0);
        var wsum = 0.0;
        for (var i = 0; i < 12; i = i + 1) {
            let ang = f32(i) * 2.399963;
            let rr = sqrt((f32(i) + 0.5) / 12.0);
            let base_off = vec2<f32>(cos(ang), sin(ang)) * rr;
            let xy1 = clamp(center_xy + vec2<i32>(base_off * 3.0 * texel), vec2<i32>(0), tdim - vec2<i32>(1));
            let xy2 = clamp(center_xy + vec2<i32>(base_off * 9.0 * texel), vec2<i32>(0), tdim - vec2<i32>(1));
            let s1 = textureLoad(post_src, xy1, 0).rgb;
            let s2 = textureLoad(post_src, xy2, 0).rgb;
            let l1 = max(dot(s1, vec3<f32>(0.2126, 0.7152, 0.0722)) - threshold, 0.0);
            let l2 = max(dot(s2, vec3<f32>(0.2126, 0.7152, 0.0722)) - threshold, 0.0);
            acc += s1 * min(l1, flash) * 0.55 + s2 * min(l2, flash) * 0.75;
            wsum += 1.0;
        }
        acc = acc / max(wsum, 1.0);
        color += acc * bloom_strength * 0.75;
    }

    let graded = grade(color, uv, local.x * 0.013 + local.y * 0.071, pu.post0, pu.post1, pu.post2, pu.time_flags.x);
    return vec4<f32>(graded, 1.0);
}

fn bloom_and_dof_compute(gid: vec2<f32>) -> vec4<f32> {
    let tex_dims = max(pu.tex_size.xy, vec2<f32>(1.0));
    let uv = (gid + vec2<f32>(0.5)) / tex_dims;
    let texel = vec2<f32>(1.0);
    let tdim = vec2<i32>(tex_dims);
    let center_xy = clamp(vec2<i32>(gid), vec2<i32>(0), tdim - vec2<i32>(1));
    let center = textureLoad(post_src, center_xy, 0);
    var color = center.rgb;

    let aperture = max(pu.dof.y, 0.0);
    if (aperture > 0.001) {
        let focus = max(pu.dof.x, 0.05);
        let coc = clamp(abs(center.a - focus) / max(center.a, 0.25) * aperture, 0.0, 1.0);
        let radius = coc * max(pu.dof.z, 1.0);
        if (radius > 0.35) {
            var acc = vec3<f32>(0.0);
            var wsum = 0.0;
            for (var i = 0; i < 12; i = i + 1) {
                let ang = f32(i) * 2.399963 + 0.7;
                let rr = sqrt((f32(i) + 0.5) / 12.0) * radius;
                let off = vec2<f32>(cos(ang), sin(ang)) * rr * texel;
                let xy = clamp(center_xy + vec2<i32>(off), vec2<i32>(0), tdim - vec2<i32>(1));
                let w = 1.0 + 0.35 * f32((i * 7) % 3);
                acc += textureLoad(post_src, xy, 0).rgb * w;
                wsum += w;
            }
            let blur = acc / max(wsum, 1.0);
            color = mix(color, blur, smoothstep(0.35, 1.0, radius));
        }
    }

    let bloom_strength = max(pu.post1.w, 0.0);
    if (bloom_strength > 0.001) {
        let threshold = max(pu.post1.z, 0.0);
        let flash = max(pu.post2.y, 0.5);
        var acc = vec3<f32>(0.0);
        var wsum = 0.0;
        for (var i = 0; i < 12; i = i + 1) {
            let ang = f32(i) * 2.399963;
            let rr = sqrt((f32(i) + 0.5) / 12.0);
            let base_off = vec2<f32>(cos(ang), sin(ang)) * rr;
            let xy1 = clamp(center_xy + vec2<i32>(base_off * 3.0 * texel), vec2<i32>(0), tdim - vec2<i32>(1));
            let xy2 = clamp(center_xy + vec2<i32>(base_off * 9.0 * texel), vec2<i32>(0), tdim - vec2<i32>(1));
            let s1 = textureLoad(post_src, xy1, 0).rgb;
            let s2 = textureLoad(post_src, xy2, 0).rgb;
            let l1 = max(dot(s1, vec3<f32>(0.2126, 0.7152, 0.0722)) - threshold, 0.0);
            let l2 = max(dot(s2, vec3<f32>(0.2126, 0.7152, 0.0722)) - threshold, 0.0);
            acc += s1 * min(l1, flash) * 0.55 + s2 * min(l2, flash) * 0.75;
            wsum += 1.0;
        }
        acc = acc / max(wsum, 1.0);
        color += acc * bloom_strength * 0.75;
    }

    let graded = grade(color, uv, gid.x * 0.013 + gid.y * 0.071, pu.post0, pu.post1, pu.post2, pu.time_flags.x);
    return vec4<f32>(graded, 1.0);
}

@vertex
fn vs_blit(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    return vec4<f32>(pos[vid], 0.0, 1.0);
}

@fragment
fn fs_blit(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return bloom_and_dof_blit(frag.xy);
}

@compute @workgroup_size(8, 8, 1)
fn cs_post(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(pu.tex_size.xy);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let c = bloom_and_dof_compute(vec2<f32>(gid.xy));
    textureStore(post_dst, vec2<i32>(gid.xy), c);
}
