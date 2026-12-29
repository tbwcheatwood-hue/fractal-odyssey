// 3D formula module: sierpinski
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

