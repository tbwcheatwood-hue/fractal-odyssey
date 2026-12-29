// 3D formula module: organic
fn f_organic(p: vec3<f32>) -> Field {
    let iters = u.render2.x;
    let sc = clamp(u.params0.y, 0.6, 2.0);
    let fold = clamp(u.params0.z + u.animation.y * sin(u.animation.x * 0.22), 1.8, 3.0);
    let c = u.params1.xyz;
    let tw = u.params2.x;
    let bail2 = 1.0e12;
    var z = (domain(p) - c * 0.2) * sc;
    var dr = 1.0;
    var trap = 1.0e9;
    var trap2 = 1.0e9;
    var iter = 0.0;
    let centre = vec3<f32>(0.8, 0.68, 0.6) + c * 0.16;
    let shift = centre * (fold - 1.0);
    let radius = length(centre);
    for (var i = 0u; i < iters; i = i + 1u) {
        z = abs(z);
        // Full kaleidoscopic sort, then a wavy twist after the fold. The
        // varying angle bends straight arches into shell-like spirals.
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
        let phase = f32(i) * 0.62;
        let a = tw * 0.75 + sin(phase) * 0.46;
        let yz = rot2(z.yz, a * 0.65);
        z = vec3<f32>(z.x, yz.x, yz.y);
        let xy = rot2(z.xy, a * 0.4);
        z = vec3<f32>(xy.x, xy.y, z.z);
        dr = dr * fold + 1.0;
        trap = min(trap, abs(length(z) - radius));
        trap2 = min(trap2, abs(z.x - z.z) * 0.7 + abs(z.y - 0.5));
        iter = iter + 1.0;
        if (dot(z, z) > bail2) {
            break;
        }
    }
    let d = length(z) / max(dr, 1.0e-9);
    return Field(max(d, 0.0) / sc, trap, trap2, iter, d);
}

