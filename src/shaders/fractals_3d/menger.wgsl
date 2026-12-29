// 3D formula module: menger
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

