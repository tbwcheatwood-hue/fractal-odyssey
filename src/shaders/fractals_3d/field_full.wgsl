// Formula dispatch for the full shader (all formulas linked).
fn field(p: vec3<f32>) -> Field {
    var f: Field;
    switch u.render2.w {
        case 0u: {
            f = f_bulb(p, false);
        }
        case 1u: {
            f = f_box(p);
        }
        case 2u: {
            f = f_menger(p);
        }
        case 3u: {
            f = f_sierpinski(p);
        }
        case 4u: {
            f = f_kifs(p);
        }
        case 5u: {
            f = f_bulb(p, true);
        }
        case 6u: {
            f = f_apollonian(p);
        }
        case 7u: {
            f = f_hybrid(p);
        }
        case 8u: {
            f = f_organic(p);
        }
        default: {
            f = f_bulb(p, false);
        }
    }
    f.d = max(f.d * u.params3.w, 0.0);
    return f;
}

