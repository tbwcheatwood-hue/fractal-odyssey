//! Built-in offline AI fractal gallery. These worlds are bundled with the app,
//! need no model and no network, and use the same validated schema as
//! generated worlds.

use super::prompts::few_shot_wgsl_examples;
use super::schema::*;

const SPIRAL_2D_WGSL: &str = r#"fn ai_fractal_2d(c: vec2<f32>, u: AiParams) -> vec2<f32> {
    var z = vec2<f32>(0.0);
    var trap = 0.0;
    let max_i = clamp(u.max_iter, 4, 32);
    let power = clamp(u.p0.x, 2.0, 10.0);
    for (var i = 0; i < 32; i = i + 1) {
        if (i >= max_i) { break; }
        let r = pow(dot(z, z), power * 0.5);
        let a = atan2(z.y, z.x) * power;
        z = vec2<f32>(r * cos(a), r * sin(a)) + c;
        trap += 0.04 / (1.0 + dot(z, z));
        if (dot(z, z) > 16.0) { break; }
    }
    return vec2<f32>(clamp(dot(z, z) / 16.0, 0.0, 1.0), clamp(trap, 0.0, 1.0));
}
"#;

fn slider(slot: u8, name: &str, min: f32, max: f32, default: f32) -> DynamicSliderSpec {
    DynamicSliderSpec {
        slot,
        name: name.into(),
        min,
        max,
        default,
        value: default,
    }
}

fn genome_coral() -> AiFractalSpec {
    AiFractalSpec {
        id: "coral-vault".into(),
        name: "Coral Vault".into(),
        description: "Box and sphere folds carved into a glowing coral arch.".into(),
        prompt: "Bioluminescent coral cathedral".into(),
        mode: AiFractalMode::Genome(FoldStackSpec {
            steps: vec![
                FoldStep {
                    op: FoldOpKind::BoxFold,
                    params: [1.0, 1.0, 1.0, 1.0],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::SphereFold,
                    params: [0.5, 1.0, 2.0, 0.25],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::Twist,
                    params: [0.45, 0.2, 0.0, 0.0],
                    vec_arg: [0.0, 1.0, 0.0, 0.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::ScaleTranslate,
                    params: [1.35, 0.0, 0.0, 0.0],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
            ],
            base_primitive: BasePrimitive::Sphere,
            primitive_params: [1.0, 0.35, 0.0, 0.0],
            max_iter: 12,
            bailout: 6.0,
            step_fudge: 0.85,
            orbit_trap_mode: 1,
        }),
        palette: AiPaletteHint {
            base_rgb: [0.12, 0.65, 0.72],
            accent_rgb: [0.95, 0.35, 0.55],
            glow_rgb: [0.85, 1.0, 0.8],
            bg_rgb: [0.01, 0.03, 0.06],
            fog_density: 0.04,
        },
        ..AiFractalSpec::default()
    }
}

fn genome_clockwork() -> AiFractalSpec {
    AiFractalSpec {
        id: "brass-clockwork".into(),
        name: "Brass Clockwork Vault".into(),
        description: "Spherical folds and a gentle twist in a warm brass vault.".into(),
        prompt: "Brass clockwork apollonian vault".into(),
        mode: AiFractalMode::Genome(FoldStackSpec {
            steps: vec![
                FoldStep {
                    op: FoldOpKind::BoxFold,
                    params: [1.1, 1.1, 1.1, 1.0],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::SphereFold,
                    params: [0.5, 1.0, 2.0, 0.25],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::Twist,
                    params: [0.5, 0.3, 0.0, 0.0],
                    vec_arg: [0.0, 1.0, 0.0, 0.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::ScaleTranslate,
                    params: [1.3, 0.0, 0.0, 0.0],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
            ],
            base_primitive: BasePrimitive::Sphere,
            primitive_params: [1.0, 0.4, 0.0, 0.0],
            max_iter: 12,
            bailout: 6.0,
            step_fudge: 0.8,
            orbit_trap_mode: 2,
        }),
        palette: AiPaletteHint {
            base_rgb: [0.62, 0.42, 0.12],
            accent_rgb: [0.95, 0.72, 0.22],
            glow_rgb: [1.0, 0.94, 0.7],
            bg_rgb: [0.03, 0.025, 0.02],
            fog_density: 0.025,
        },
        ..AiFractalSpec::default()
    }
}

fn wgsl_lantern() -> AiFractalSpec {
    AiFractalSpec {
        id: "mandelbulb-lantern".into(),
        name: "Mandelbulb Lantern".into(),
        description: "A classic Mandelbulb distance estimator wrapped in a warm lantern palette."
            .into(),
        prompt: "Frozen glass lotus garden".into(),
        mode: AiFractalMode::CustomWgsl(WgslDeSpec {
            wgsl_de: few_shot_wgsl_examples()[0].to_string(),
            is_2d: false,
            max_iter: 16,
            step_fudge: 0.85,
            sliders: vec![
                slider(0, "Power", 2.0, 12.0, 8.0),
                slider(4, "Bailout", 2.0, 16.0, 6.0),
            ],
        }),
        palette: AiPaletteHint {
            base_rgb: [0.85, 0.45, 0.2],
            accent_rgb: [0.4, 0.85, 0.95],
            glow_rgb: [1.0, 0.95, 0.75],
            bg_rgb: [0.02, 0.02, 0.05],
            fog_density: 0.03,
        },
        ..AiFractalSpec::default()
    }
}

fn wgsl_spiral() -> AiFractalSpec {
    AiFractalSpec {
        id: "glass-spiral-2d".into(),
        name: "Glass Spiral 2D".into(),
        description: "A power-spiral escape-time fractal for the 2D gallery.".into(),
        prompt: "Floating ivory monastery".into(),
        mode: AiFractalMode::CustomWgsl(WgslDeSpec {
            wgsl_de: SPIRAL_2D_WGSL.to_string(),
            is_2d: true,
            max_iter: 32,
            step_fudge: 0.85,
            sliders: vec![slider(0, "Power", 2.0, 8.0, 3.0)],
        }),
        palette: AiPaletteHint {
            base_rgb: [0.25, 0.75, 0.85],
            accent_rgb: [0.95, 0.55, 0.8],
            glow_rgb: [0.95, 1.0, 0.95],
            bg_rgb: [0.01, 0.02, 0.04],
            fog_density: 0.0,
        },
        ..AiFractalSpec::default()
    }
}

fn genome_torus_knot() -> AiFractalSpec {
    AiFractalSpec {
        id: "silk-torus-knot".into(),
        name: "Silk Torus Knot".into(),
        description: "A twisted torus threaded through a plane fold and soft mirrored loops."
            .into(),
        prompt: "Woven silk torus knot floating in mist".into(),
        mode: AiFractalMode::Genome(FoldStackSpec {
            steps: vec![
                FoldStep {
                    op: FoldOpKind::BoxFold,
                    params: [1.0, 0.8, 0.5, 0.0],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::PlaneFold,
                    params: [0.2, 0.6, 0.0, 0.0],
                    vec_arg: [0.0, 1.0, 1.0, 0.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::Twist,
                    params: [0.7, 0.5, 0.0, 0.0],
                    vec_arg: [0.0, 0.0, 1.0, 0.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::ScaleTranslate,
                    params: [1.4, 0.0, 0.0, 0.0],
                    vec_arg: [0.05, 0.0, 0.0, 0.0],
                    enabled: true,
                },
            ],
            base_primitive: BasePrimitive::Sphere,
            primitive_params: [1.0, 0.35, 0.0, 0.0],
            max_iter: 11,
            bailout: 7.0,
            step_fudge: 0.55,
            orbit_trap_mode: 3,
        }),
        palette: AiPaletteHint {
            base_rgb: [0.9, 0.35, 0.55],
            accent_rgb: [0.55, 0.8, 0.95],
            glow_rgb: [1.0, 0.92, 0.85],
            bg_rgb: [0.03, 0.015, 0.04],
            fog_density: 0.03,
        },
        ..AiFractalSpec::default()
    }
}

fn genome_octa_flower() -> AiFractalSpec {
    AiFractalSpec {
        id: "jade-octa-flower".into(),
        name: "Jade Octa Flower".into(),
        description: "Layered folds and twisted petals built on a small jade seed.".into(),
        prompt: "Faceted jade flower opening in a dark cave".into(),
        mode: AiFractalMode::Genome(FoldStackSpec {
            steps: vec![
                FoldStep {
                    op: FoldOpKind::BoxFold,
                    params: [1.0, 0.8, 0.5, 0.0],
                    vec_arg: [0.0; 4],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::PlaneFold,
                    params: [0.2, 0.6, 0.0, 0.0],
                    vec_arg: [0.0, 1.0, 1.0, 0.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::Twist,
                    params: [0.7, 0.5, 0.0, 0.0],
                    vec_arg: [0.0, 0.0, 1.0, 0.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::ScaleTranslate,
                    params: [1.55, 0.0, 0.0, 0.0],
                    vec_arg: [-0.05, 0.0, 0.0, 0.0],
                    enabled: true,
                },
            ],
            base_primitive: BasePrimitive::Sphere,
            primitive_params: [1.0, 0.5, 0.0, 0.0],
            max_iter: 12,
            bailout: 7.0,
            step_fudge: 0.55,
            orbit_trap_mode: 0,
        }),
        palette: AiPaletteHint {
            base_rgb: [0.15, 0.75, 0.45],
            accent_rgb: [0.95, 0.85, 0.35],
            glow_rgb: [0.85, 1.0, 0.8],
            bg_rgb: [0.01, 0.035, 0.025],
            fog_density: 0.035,
        },
        ..AiFractalSpec::default()
    }
}

fn wgsl_mandelbox() -> AiFractalSpec {
    AiFractalSpec {
        id: "copper-mandelbox".into(),
        name: "Copper Mandelbox".into(),
        description: "A compact Mandelbox estimator with a cold copper and cyan palette.".into(),
        prompt: "Copper mandelbox machine in a quiet hall".into(),
        mode: AiFractalMode::CustomWgsl(WgslDeSpec {
            wgsl_de: few_shot_wgsl_examples()[1].to_string(),
            is_2d: false,
            max_iter: 16,
            step_fudge: 0.85,
            sliders: vec![slider(0, "Scale", 1.5, 3.5, 2.4)],
        }),
        palette: AiPaletteHint {
            base_rgb: [0.7, 0.38, 0.22],
            accent_rgb: [0.3, 0.8, 0.9],
            glow_rgb: [1.0, 0.9, 0.75],
            bg_rgb: [0.02, 0.02, 0.03],
            fog_density: 0.02,
        },
        ..AiFractalSpec::default()
    }
}

fn wgsl_sierpinski() -> AiFractalSpec {
    AiFractalSpec {
        id: "violet-sierpinski".into(),
        name: "Violet Sierpinski".into(),
        description: "A folded Sierpinski tetrahedron with deep violet highlights.".into(),
        prompt: "Violet glass Sierpinski tetrahedron floating in space".into(),
        mode: AiFractalMode::CustomWgsl(WgslDeSpec {
            wgsl_de: few_shot_wgsl_examples()[2].to_string(),
            is_2d: false,
            max_iter: 16,
            step_fudge: 0.85,
            sliders: vec![slider(0, "Fold scale", 1.2, 3.0, 2.0)],
        }),
        palette: AiPaletteHint {
            base_rgb: [0.55, 0.3, 0.95],
            accent_rgb: [0.95, 0.55, 0.85],
            glow_rgb: [0.95, 0.9, 1.0],
            bg_rgb: [0.015, 0.01, 0.04],
            fog_density: 0.025,
        },
        ..AiFractalSpec::default()
    }
}

/// Return the sanitized built-in AI gallery worlds.
pub fn builtin_ai_specs() -> Vec<AiFractalSpec> {
    [
        genome_coral(),
        genome_clockwork(),
        wgsl_lantern(),
        wgsl_spiral(),
        genome_torus_knot(),
        genome_octa_flower(),
        wgsl_mandelbox(),
        wgsl_sierpinski(),
    ]
    .into_iter()
    .map(|mut spec| {
        spec.model = "built-in".into();
        spec.tags = match &spec.mode {
            AiFractalMode::Genome(_) => vec!["AI".into(), "Genome".into(), "3D".into()],
            AiFractalMode::CustomWgsl(w) if w.is_2d => {
                vec!["AI".into(), "WGSL".into(), "2D".into()]
            }
            AiFractalMode::CustomWgsl(_) => {
                vec!["AI".into(), "WGSL".into(), "3D".into()]
            }
        };
        spec.sanitize();
        spec
    })
    .collect()
}
