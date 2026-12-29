// Burning Ship with double-float iteration.
fn render2d_burning_ship(uv: vec2<f32>) -> vec4<f32> {
    let c = pixel_c(uv);
    let iters = u.render2.x;
    let bail2 = 256.0;
    var z = CD(DF(0.0, 0.0), DF(0.0, 0.0));
    var color = vec3<f32>(0.0);
    var smooth_i = f32(iters);
    var inside = true;
    var orb = vec3<f32>(0.0);
    var n = 0u;
    for (var i = 0u; i < iters; i = i + 1u) {
        z = cd_abs(z);
        z = cd_add(cd_sqr(z), c);
        let zf = cd_f32(z);
        let r2 = dot(zf, zf);
        orb += exp(-(abs(zf.x) + abs(zf.y)) * 2.0) * vec3<f32>(0.1, 0.04, 0.015) / f32(iters);
        if (r2 > bail2) {
            smooth_i = f32(i) + 1.0 - log2(max(log2(max(r2, 2.0)), 0.001));
            inside = false;
            n = i;
            break;
        }
    }
    color = color_2d_n(cd_f32(z), cd_f32(c), smooth_i, inside, 11u, orb, n);
    return finish_2d(uv, color);
}
