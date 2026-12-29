// 3D formula module: apollonian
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

