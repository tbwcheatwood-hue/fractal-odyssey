// 3D formula module: box
fn f_box(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 1.25, 4.0);
    let fold = clamp(u.params0.z + u.animation.y * sin(u.animation.x * 0.27), 0.5, 1.5);
    let mr = 0.5;
    let bail2 = clamp(u.params0.w, 1.5, 64.0) * clamp(u.params0.w, 1.5, 64.0);
    let c = u.params1.xyz;
    var z = domain(p);
    var dr = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    var r2 = 0.0;
    for (var i = 0u; i < iters; i = i + 1u) {
        z = clamp(z, vec3<f32>(-fold), vec3<f32>(fold)) * 2.0 - z;
        r2 = dot(z, z);
        if (r2 < mr * mr) {
            let f = (fold * fold) / (mr * mr);
            z = z * f;
            dr = dr * f;
        } else if (r2 < 1.0) {
            let f = 1.0 / max(r2, 1.0e-6);
            z = z * f;
            dr = dr * f;
        }
        z = z * sc + c;
        dr = dr * abs(sc) + 1.0;
        trap = min(trap, abs(z.z));
        trap2 = min(trap2, length(z));
        r2 = dot(z, z);
        iter = iter + 1.0;
        if (r2 > bail2) {
            break;
        }
    }
    let rl = sqrt(max(r2, 1.0001));
    let d = 0.25 * log(max(r2, 1.0001)) * rl / max(dr, 1.0e-9);
    return Field(max(d, 0.0), trap, trap2, iter, rl);
}

