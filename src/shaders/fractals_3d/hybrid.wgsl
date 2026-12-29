// 3D formula module: hybrid
fn f_hybrid(p: vec3<f32>) -> Field {
    let a = f_bulb(p, false);
    let b = f_box(p);
    let bl = clamp(u.params2.w, 0.0, 1.0);
    // Weight each shape in or out; at blend 0.5 both are present in a smooth union.
    let wa = smoothstep(0.0, 0.42, bl);
    let wb = smoothstep(0.0, 0.42, 1.0 - bl);
    let da = a.d + (1.0 - wa) * 0.8;
    let db = b.d + (1.0 - wb) * 0.8;
    let k = 0.16;
    let h = clamp(0.5 + 0.5 * (db - da) / k, 0.0, 1.0);
    let d = mix(da, db, h) - k * h * (1.0 - h);
    return Field(max(d, 0.0), mix(a.trap, b.trap, h), mix(a.trap2, b.trap2, h), mix(a.iter, b.iter, h), mix(a.aux, b.aux, h));
}

