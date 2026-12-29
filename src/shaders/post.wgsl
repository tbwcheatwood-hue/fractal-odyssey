// Fullscreen/compute post-processing pass: tonemap, bloom, DoF, grain, vignette.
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
