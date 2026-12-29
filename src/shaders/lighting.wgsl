// Light, material, shadow, fog and 3D renderer.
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
