// Turbo Fold-Stack genome interpreter. Included after common.wgsl.
// Reads the AI uniform tail from U: ai_steps[36], ai_base, ai_base2, ai_meta.

fn ai_safe_vec(v: vec3<f32>) -> vec3<f32> {
    let ok = all(v == v) && all(abs(v) < vec3<f32>(1.0e6));
    return select(vec3<f32>(0.0), v, ok);
}

fn ai_safe_scalar(v: f32, fallback: f32) -> f32 {
    return select(fallback, v, v == v && abs(v) < 1.0e6);
}

fn ai_sd_octahedron(p: vec3<f32>, s: f32) -> f32 {
    let q = abs(p);
    return (q.x + q.y + q.z - max(s, 0.05)) * 0.57735027;
}

fn ai_base_primitive(p: vec3<f32>, prim: vec3<f32>) -> f32 {
    let kind = i32(round(u.ai_base.x));
    let a = max(abs(prim.x), 0.05);
    if (kind == 1) {
        return sd_box(p, vec3<f32>(a, max(abs(prim.y), 0.05), max(abs(prim.z), 0.05)));
    }
    if (kind == 2) {
        return ai_sd_octahedron(p, a);
    }
    if (kind == 3) {
        let q = vec2<f32>(length(p.xz) - a, p.y);
        return length(q) - max(abs(prim.y), 0.05);
    }
    if (kind == 4) {
        let b = vec3<f32>(a * 0.35, a, a * 0.35);
        let d0 = sd_box(p, b);
        let d1 = sd_box(p, b.yxz);
        let d2 = sd_box(p, b.xyz);
        return min(d0, min(d1, d2));
    }
    return length(p) - a;
}

fn genome_de(p_in: vec3<f32>) -> Field {
    let max_iter = i32(clamp(u.ai_meta.y, 4.0, 32.0));
    let bailout = max(u.ai_base2.y, 1.5);
    let bail2 = bailout * bailout;
    let prim = u.ai_base.yzw;
    var p = ai_safe_vec(p_in);
    var dr = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    let mode = i32(clamp(u.ai_meta.w, 0.0, 3.0));
    let time = u.ai_meta.x;

    for (var i = 0; i < 32; i = i + 1) {
        if (i >= max_iter) {
            break;
        }
        for (var s = 0; s < 12; s = s + 1) {
            let hdr = u.ai_steps[s * 3];
            if (hdr.y > 0.5) {
                let op = i32(round(hdr.x));
                let par = u.ai_steps[s * 3 + 1];
                let arg = u.ai_steps[s * 3 + 2];
                if (op == 0) {
                    // Box fold.
                    let lim = max(abs(par.xyz), vec3<f32>(0.05));
                    p = clamp(p, -lim, lim) * 2.0 - p;
                } else if (op == 1) {
                    // Sphere fold.
                    let fixed = max(abs(par.x), 0.1);
                    let min_r = clamp(abs(par.y), 0.01, fixed);
                    let r2 = dot(p, p);
                    let scale = select(1.0, select((fixed * fixed) / max(r2, 1.0e-4), (fixed * fixed) / max(min_r * min_r, 1.0e-4), r2 < min_r * min_r), r2 < fixed * fixed);
                    p = p * scale;
                    dr = dr * abs(scale);
                } else if (op == 2) {
                    // Kaleidoscopic fold around Y.
                    let n = max(round(abs(par.x)), 2.0);
                    let sector = TAU / n;
                    let ang = atan2(p.z, p.x) + par.y + time * 0.05 * par.z;
                    let a2 = ang - sector * floor(ang / sector) - sector * 0.5;
                    let r = length(p.xz);
                    p = vec3<f32>(cos(a2) * r, p.y, sin(a2) * r);
                } else if (op == 3) {
                    // Octahedral fold.
                    p = abs(p);
                    let m = max(p.x, max(p.y, p.z));
                    let k = max(abs(par.x), 0.1);
                    p = p * k - vec3<f32>(m * (k - 1.0));
                } else if (op == 4) {
                    // Menger-style axis drill fold.
                    p = abs(p);
                    if (p.x < p.y) { p = p.yxz; }
                    if (p.x < p.z) { p = p.zyx; }
                    if (p.y < p.z) { p = p.xzy; }
                    let k = 3.0 + max(abs(par.x), 0.0) * 0.05;
                    p = p * k - vec3<f32>(2.0 * (k - 1.0));
                } else if (op == 5) {
                    // Plane reflection.
                    let n = normalize(safe_vec_nonzero(par.xyz));
                    let dist = dot(p, n) - par.w;
                    if (dist < 0.0) {
                        p = p - 2.0 * dist * n;
                    }
                } else if (op == 6) {
                    // Apollonian sphere inversion.
                    let k = clamp(abs(par.x), 0.2, 4.0);
                    let r2 = dot(p, p);
                    let scale = k / max(r2, 0.04);
                    let q = p * scale + arg.xyz;
                    p = ai_safe_vec(q);
                    dr = dr * abs(scale);
                } else if (op == 7) {
                    // 3D rotation.
                    p = rot_xyz(p, par.x + time * par.w, par.y, par.z);
                } else if (op == 8) {
                    // Twist around Y.
                    let a = par.x * p.y + par.y + time * 0.2 * par.z;
                    let q = rot2(p.xz, a);
                    p = vec3<f32>(q.x, p.y, q.y);
                } else if (op == 9) {
                    // Scale + translate.
                    let sc = clamp(abs(par.x), 0.2, 3.0);
                    p = p * sc + arg.xyz;
                    dr = dr * sc;
                } else if (op == 10) {
                    // Abs mirror with offset.
                    p = abs(p) - vec3<f32>(par.x, par.y, par.z);
                } else if (op == 11) {
                    // Bounded sine displacement.
                    let amp = clamp(abs(par.w), 0.0, 0.5);
                    p = p + vec3<f32>(
                        sin(p.y * par.x + time * 0.2),
                        sin(p.z * par.y + time * 0.2),
                        sin(p.x * par.z + time * 0.2)
                    ) * amp;
                }
                p = ai_safe_vec(p);
                dr = ai_safe_scalar(abs(dr), 1.0);
            }
        }

        let r2 = dot(p, p);
        let r = sqrt(max(r2, 0.0));
        if (mode == 0) {
            trap = min(trap, r);
            trap2 = min(trap2, abs(p.x) + abs(p.y) + abs(p.z));
        } else if (mode == 1) {
            trap = min(trap, abs(p.x) + abs(p.y) + abs(p.z));
            trap2 = min(trap2, max(abs(p.x), max(abs(p.y), abs(p.z))));
        } else if (mode == 2) {
            trap = min(trap, length(p - vec3<f32>(0.8, 0.3, -0.4)));
            trap2 = min(trap2, length(p + vec3<f32>(0.5, -0.4, 0.7)));
        } else {
            trap = min(trap, abs(p.x * p.y * p.z));
            trap2 = min(trap2, r);
        }
        iter = f32(i + 1);
        if (r2 > bail2) {
            break;
        }
    }

    let base = ai_base_primitive(p, prim);
    let d0 = base / max(abs(dr), 0.2);
    let fudge = clamp(u.ai_meta.z, 0.25, 1.0);
    let d = ai_safe_scalar(d0 * fudge, 1.0e4);
    let t1 = clamp(ai_safe_scalar(trap, 0.5) * 0.35, 0.0, 1.0);
    let t2 = clamp(ai_safe_scalar(trap2, 0.5) * 0.35, 0.0, 1.0);
    return Field(max(d, 0.0), t1, t2, iter, 0.0);
}

fn safe_vec_nonzero(v: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    return select(vec3<f32>(0.0, 1.0, 0.0), v, l > 1.0e-5 && l == l && l < 1.0e6);
}
