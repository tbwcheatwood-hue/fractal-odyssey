// 2D complex-plane helpers with emulated double-float (double-single) precision.
// A DF value is hi + lo where hi carries the f32 value and lo the rounding
// error. This keeps Mandelbrot/Julia/Burning Ship iteration stable well past
// the plain f32 zoom wall. The high/low centre is passed in cam_pos.xy /
// u.misc.xy and the zoom scale is exp2(-zoom_2d).

struct DF { hi: f32, lo: f32 };
struct CD { re: DF, im: DF };

fn ds_from_f(x: f32) -> DF { return DF(x, 0.0); }

fn ds_split(a: f32) -> DF {
    let c = 4097.0 * a;
    let hi = c - (c - a);
    return DF(hi, a - hi);
}

fn ds_two_sum(a: f32, b: f32) -> DF {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    return DF(s, e);
}

fn ds_quick_two_sum(a: f32, b: f32) -> DF {
    let s = a + b;
    let e = b - (s - a);
    return DF(s, e);
}

fn ds_two_prod(a: f32, b: f32) -> DF {
    let p = a * b;
    let sa = ds_split(a);
    let sb = ds_split(b);
    let err = ((sa.hi * sb.hi - p) + sa.hi * sb.lo + sa.lo * sb.hi) + sa.lo * sb.lo;
    return DF(p, err);
}

fn ds_add(a: DF, b: DF) -> DF {
    let s = ds_two_sum(a.hi, b.hi);
    let t = ds_two_sum(a.lo, b.lo);
    let r = ds_quick_two_sum(s.hi, s.lo + t.hi);
    return ds_quick_two_sum(r.hi, r.lo + t.lo);
}

fn ds_sub(a: DF, b: DF) -> DF {
    return ds_add(a, DF(-b.hi, -b.lo));
}

fn ds_add_f(a: DF, b: f32) -> DF {
    let s = ds_two_sum(a.hi, b);
    return ds_quick_two_sum(s.hi, s.lo + a.lo);
}

fn ds_mul(a: DF, b: DF) -> DF {
    let p = ds_two_prod(a.hi, b.hi);
    let e = a.hi * b.lo + a.lo * b.hi + a.lo * b.lo;
    return ds_quick_two_sum(p.hi, p.lo + e);
}

fn ds_sqr(a: DF) -> DF { return ds_mul(a, a); }

fn ds_abs(a: DF) -> DF {
    if (a.hi < 0.0 || (a.hi == 0.0 && a.lo < 0.0)) {
        return DF(-a.hi, -a.lo);
    }
    return a;
}

fn ds_to_f(a: DF) -> f32 { return a.hi; }

fn complex_mul(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

fn cd_add(a: CD, b: CD) -> CD {
    return CD(ds_add(a.re, b.re), ds_add(a.im, b.im));
}

fn cd_mul(a: CD, b: CD) -> CD {
    return CD(ds_sub(ds_mul(a.re, b.re), ds_mul(a.im, b.im)),
              ds_add(ds_mul(a.re, b.im), ds_mul(a.im, b.re)));
}

fn cd_sqr(a: CD) -> CD { return cd_mul(a, a); }

fn cd_abs(a: CD) -> CD {
    return CD(ds_abs(a.re), ds_abs(a.im));
}

fn cd_f32(a: CD) -> vec2<f32> { return vec2<f32>(a.re.hi, a.im.hi); }

fn pixel_c(uv: vec2<f32>) -> CD {
    let aspect = u.target_resolution.x / max(u.target_resolution.y, 1.0);
    let span = 3.2;
    let zoom = exp2(-u.params3.z);
    let dx = ds_mul(ds_from_f((uv.x - 0.5) * aspect * span), ds_from_f(zoom));
    let dy = ds_mul(ds_from_f((uv.y - 0.5) * span), ds_from_f(zoom));
    // High parts live in cam_pos.xy; low residual parts live in misc.xy.
    let center = CD(DF(u.cam_pos.x, u.misc.x), DF(u.cam_pos.y, u.misc.y));
    return cd_add(center, CD(dx, dy));
}

fn color_2d_n(z: vec2<f32>, c: vec2<f32>, smooth_i: f32, inside: bool, id: u32, orb: vec3<f32>, n: u32) -> vec3<f32> {
    let shift = u.mat3.w + u.anim2.y * u.animation.x;
    var color = vec3<f32>(0.0);
    if (inside) {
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
        color = mix(deep, color, smoothstep(1.5, 16.0, f32(n)));
    }
    return color;
}

fn finish_2d(uv: vec2<f32>, color_in: vec3<f32>) -> vec4<f32> {
    let v = uv - vec2<f32>(0.5);
    let vig = 1.0 - dot(v, v) * u.post0.w * 0.9;
    var color = color_in * max(vig, 0.0);
    // Same finite guard as the 3D path: NaN/Inf or huge values fall back to a
    // dark background before accumulation.
    if (!(color.x >= 0.0 && color.y >= 0.0 && color.z >= 0.0) || any(color > vec3<f32>(1.0e6))) {
        color = vec3<f32>(0.02, 0.025, 0.04);
    }
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(80.0)), 8.0);
}
