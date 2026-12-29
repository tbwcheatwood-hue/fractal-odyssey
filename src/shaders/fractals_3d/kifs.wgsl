// 3D formula module: kifs
fn f_kifs(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 0.6, 2.0);
    let fold = clamp(u.params0.z + u.animation.y * sin(u.animation.x * 0.23), 1.5, 3.0);
    let c = u.params1.xyz;
    let tw = u.params2.x;
    // Scale the bailout far beyond the folded space so early escape does not
    // overestimate the distance. The potential is |z| / derivative.
    let bail2 = 1.0e12;
    var z = (domain(p) - c * 0.2) * sc;
    var dr = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    let shift = vec3<f32>(fold - 1.0) * vec3<f32>(0.72 + c.x * 0.18, 0.56 + c.y * 0.18, 0.5 + c.z * 0.18);
    for (var i = 0u; i < iters; i = i + 1u) {
        z = abs(z);
        let xz = rot2(z.xz, tw * 0.45 + f32(i) * 0.21);
        z = vec3<f32>(xz.x, z.y, xz.y);
        let xy = rot2(z.xy, tw * 0.25 + f32(i) * 0.13);
        z = vec3<f32>(xy.x, xy.y, z.z);
        if (z.x < z.y) {
            let t = z.x;
            z.x = z.y;
            z.y = t;
        }
        if (z.x < z.z) {
            let t = z.x;
            z.x = z.z;
            z.z = t;
        }
        if (z.y < z.z) {
            let t = z.y;
            z.y = z.z;
            z.z = t;
        }
        z = z * fold - shift;
        dr = dr * fold + 1.0;
        trap = min(trap, abs(z.y));
        trap2 = min(trap2, abs(z.x - z.z));
        iter = iter + 1.0;
        if (dot(z, z) > bail2) {
            break;
        }
    }
    let d = length(z) / max(dr, 1.0e-9);
    return Field(max(d, 0.0) / sc, trap, trap2, iter, d);
}

