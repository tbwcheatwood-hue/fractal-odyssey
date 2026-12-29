// Newton iteration for z^3 - 1 with Voronoi root basins.
fn render2d_newton(uv: vec2<f32>) -> vec4<f32> {
    let c = cd_f32(pixel_c(uv));
    let iters = u.render2.x;
    var z = c;
    let off = u.params1.xy * 0.15;
    var orb = vec3<f32>(0.0);
    var n = 0u;
    for (var i = 8u; i < iters; i = i + 1u) {
        let z2 = complex_mul(z, z);
        let z3 = complex_mul(z2, z);
        let num = vec2<f32>(z3.x - 1.0 + off.x, z3.y + off.y);
        let den = 3.0 * z2;
        let dl = max(dot(den, den), 1.0e-5);
        z = z - complex_mul(num, vec2<f32>(den.x, -den.y)) / dl;
        orb += vec3<f32>(0.02, 0.035, 0.06) / (0.05 + dot(z, z)) / f32(iters);
        n = i;
        if (dot(z, z) < 1.0e-7) {
            break;
        }
    }
    let color = color_2d_n(z, c, f32(iters), false, 12u, orb, n);
    return finish_2d(uv, color);
}
