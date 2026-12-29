// Julia set with double-float iteration and an editable complex constant.
fn render2d_julia(uv: vec2<f32>) -> vec4<f32> {
    let c0 = pixel_c(uv);
    let iters = u.render2.x;
    let bail2 = 256.0;
    let jc = CD(DF(u.params1.x, 0.0), DF(u.params1.y, 0.0));
    var z = c0;
    var color = vec3<f32>(0.0);
    var smooth_i = f32(iters);
    var inside = true;
    var orb = vec3<f32>(0.0);
    var n = 0u;
    for (var i = 0u; i < iters; i = i + 1u) {
        z = cd_add(cd_sqr(z), jc);
        let zf = cd_f32(z);
        let r2 = dot(zf, zf);
        orb += exp(-abs(zf.x) * 2.0 - abs(zf.y) * 2.0) * vec3<f32>(0.12, 0.05, 0.02) / f32(iters);
        if (r2 > bail2) {
            smooth_i = f32(i) + 1.0 - log2(max(log2(max(r2, 2.0)), 0.001));
            inside = false;
            n = i;
            break;
        }
    }
    color = color_2d_n(cd_f32(z), cd_f32(c0), smooth_i, inside, 10u, orb, n);
    return finish_2d(uv, color);
}
