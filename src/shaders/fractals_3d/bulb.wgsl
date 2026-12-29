// 3D formula module: bulb
fn f_bulb(p: vec3<f32>, julia: bool) -> Field {
    let iters = u.render2.x;
    let pw = clamp(u.params0.x + u.animation.z * sin(u.animation.x * 0.31), 2.0, 16.0);
    let sc = clamp(u.params0.y, 0.6, 2.5);
    let bail = clamp(u.params0.w, 1.5, 64.0);
    let c = u.params1.xyz;
    var q = domain(p);
    if (julia) {
        q = q * sc;
    } else {
        q = (q - c * 0.3) * sc;
    }
    var z = q;
    let cc = select(q, c * sc, julia);
    var dr = 1.0;
    var r = 0.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    for (var i = 0u; i < iters; i = i + 1u) {
        r = length(z);
        if (r > bail) {
            break;
        }
        let rr = max(r, 1.0e-6);
        let theta = acos(clamp(z.z / rr, -1.0, 1.0));
        let phi = atan2(z.y, z.x);
        dr = pow(rr, max(pw - 1.0, 1.0)) * pw * dr + 1.0;
        let th = theta * pw;
        let ph = phi * pw;
        let zr = pow(rr, pw);
        z = zr * vec3<f32>(sin(th) * cos(ph), sin(th) * sin(ph), cos(th)) + cc;
        trap = min(trap, abs(length(z) - 1.0));
        trap2 = min(trap2, abs(z.x) + abs(z.y) * 0.6 + abs(z.z) * 0.35);
        iter = iter + 1.0;
    }
    let rl = max(length(z), 1.0);
    let d = 0.5 * log(rl) * rl / max(dr, 1.0e-9);
    return Field(max(d, 0.0) / sc, trap, trap2, iter, rl);
}

