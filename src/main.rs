use fractal_odyssey::app::FractalOdysseyApp;
use fractal_odyssey::export::{self, write_png, ExportControl, ExportDevice};
use fractal_odyssey::gpu::EffectiveRender;
use fractal_odyssey::model::{CameraPose, QualityPreset};
use fractal_odyssey::state::SceneDocument;
use fractal_odyssey::worlds;
use std::path::PathBuf;
use std::time::Instant;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "FRACTAL ODYSSEY {VERSION} — Infinite Worlds\n\
\n\
USAGE:\n\
  fractal-odyssey                       Launch the desktop app\n\
  fractal-odyssey --list-gpus           List wgpu adapters and NVIDIA telemetry\n\
  fractal-odyssey --capture-world ID --out FILE.png [options]\n\
  fractal-odyssey --capture-2d ID --out FILE.png [options]\n\
  fractal-odyssey --capture-scene FILE.json --out FILE.png [options]\n\
  fractal-odyssey --gallery [--out-dir DIR] [--width N --height N --samples N --quality NAME]\n\
  fractal-odyssey --ui-shot FILE.png  Open the desktop app, save one framebuffer screenshot, then exit\n\
  fractal-odyssey --qa-tour DIR      Run the automated in-app acceptance tour and write screenshots/logs to DIR\n\
  fractal-odyssey --ai-modal-tour DIR  Open both AI modals with sample state, save screenshots to DIR, then exit\n\
  fractal-odyssey --version\n\
\n\
CAPTURE OPTIONS:\n\
  --out FILE.png        Output file (PNG or JPEG for stills)\n\
  --width N             Image width (default 1280)\n\
  --height N            Image height (default 720)\n\
  --samples N           Accumulation samples (default 24)\n\
  --ss N                Supersampling factor 1–3 (default 1)\n\
  --quality NAME        eco | balanced | ultra | cinematic (default ultra)\n\
  --gpu INDEX           Adapter index from --list-gpus (default 0)\n\
  --time SECONDS        Animation time for stills (default: 1.5 for animated worlds)\n\
\n\
World IDs: golden-cathedral, emerald-labyrinth, obsidian-citadel, sapphire-abyss,\n\
celestial-gardens, infinite-machinery, white-expanse, dreamscape, organic-tides\n\
2D IDs: mandelbrot, julia-2d, burning-ship, newton\n"
    );
}

fn parse_quality(s: &str) -> QualityPreset {
    match s.to_ascii_lowercase().as_str() {
        "eco" => QualityPreset::Eco,
        "balanced" => QualityPreset::Balanced,
        "ultra" => QualityPreset::Ultra,
        "cinematic" => QualityPreset::Cinematic,
        other => {
            eprintln!("Unknown quality '{other}', using ultra.");
            QualityPreset::Ultra
        }
    }
}

struct CaptureOpts {
    out: Option<PathBuf>,
    width: u32,
    height: u32,
    samples: u32,
    supersample: u32,
    quality: QualityPreset,
    gpu: u32,
    time: Option<f32>,
}

impl Default for CaptureOpts {
    fn default() -> Self {
        Self {
            out: None,
            width: 1280,
            height: 720,
            samples: 24,
            supersample: 1,
            quality: QualityPreset::Ultra,
            gpu: 0,
            time: None,
        }
    }
}

fn next_value(args: &[String], i: &mut usize, flag: &str) -> String {
    *i += 1;
    if *i >= args.len() {
        eprintln!("Missing value for {flag}");
        std::process::exit(2);
    }
    args[*i].clone()
}

fn parse_opts(args: &[String]) -> CaptureOpts {
    let mut o = CaptureOpts::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => o.out = Some(PathBuf::from(next_value(args, &mut i, "--out"))),
            "--width" => o.width = next_value(args, &mut i, "--width").parse().unwrap_or(1280),
            "--height" => o.height = next_value(args, &mut i, "--height").parse().unwrap_or(720),
            "--samples" => o.samples = next_value(args, &mut i, "--samples").parse().unwrap_or(24),
            "--ss" => o.supersample = next_value(args, &mut i, "--ss").parse().unwrap_or(1),
            "--quality" => o.quality = parse_quality(&next_value(args, &mut i, "--quality")),
            "--gpu" => o.gpu = next_value(args, &mut i, "--gpu").parse().unwrap_or(0),
            "--time" => o.time = next_value(args, &mut i, "--time").parse().ok(),
            _ => {}
        }
        i += 1;
    }
    o
}

fn cmd_list_gpus() {
    let adapters = export::list_adapters();
    let smi = export::nvidia_live();
    println!("wgpu adapters (export order):");
    for a in &adapters {
        let vram = a
            .vram_hint_mb
            .map(|m| format!(" · {m} MiB total"))
            .unwrap_or_default();
        println!(
            "  [{}] {} · {} · {} · {}{}",
            a.index, a.name, a.backend, a.device_type, a.driver, vram
        );
    }
    if smi.is_empty() {
        println!("nvidia-smi telemetry: not available");
    } else {
        println!("nvidia-smi live telemetry:");
        for (name, total, used, util, temp) in smi {
            println!("  {name}: {used}/{total} MiB · util {util}% · {temp}°C");
        }
    }
}

fn capture_scene(
    scene: &mut fractal_odyssey::model::ScenePreset,
    opts: &CaptureOpts,
    label: &str,
) -> Result<(), String> {
    let out = opts.out.clone().ok_or("Missing --out FILE.png")?;
    let base_iters = scene.fractal.iterations;
    let formula = scene.formula;
    let mut world_scene = scene.clone();
    worlds::apply_quality(&mut world_scene, opts.quality, base_iters);
    if formula.is_2d() {
        // 2D reference scenes use their own iteration counts, not the 3D scaling.
        world_scene.fractal.iterations = base_iters.clamp(32, 512);
    }
    let effective = EffectiveRender::from_scene(&world_scene, false, false);
    let pose: CameraPose = world_scene.camera.clone();
    let time = opts.time.unwrap_or(if world_scene.animation.auto_animate {
        1.5
    } else {
        0.0
    });
    let dev = ExportDevice::new(opts.gpu)?;
    println!("Device [{}]: {}", dev.index, dev.name());
    println!(
        "Rendering {label} · {}×{} · {} samples · SSAA {} · {} · {} steps · {} iterations · {:.3} eps",
        opts.width,
        opts.height,
        opts.samples,
        opts.supersample,
        opts.quality.name(),
        effective.max_steps,
        effective.iterations,
        effective.epsilon
    );
    let start = Instant::now();
    let control = ExportControl::new();
    let img = export::render_still_sync(
        &dev,
        &world_scene,
        &effective,
        &pose,
        time,
        opts.width,
        opts.height,
        opts.samples,
        opts.supersample,
        &control,
    )?;
    // Embed the full validated scene in PNG metadata so dragged-back files
    // restore the exact world, camera and render state. Non-PNG outputs keep
    // the plain encoder path.
    let is_png = out
        .extension()
        .map(|e| e.eq_ignore_ascii_case("png"))
        .unwrap_or(true);
    let doc = SceneDocument::from_scene(world_scene.clone());
    let bytes = if is_png {
        export::write_png_with_scene(&out, &img, &doc)?
    } else {
        write_png(&out, &img)?
    };
    let elapsed = start.elapsed().as_secs_f32();
    println!("Wrote {} ({bytes} bytes) in {elapsed:.2}s", out.display());
    Ok(())
}

fn cmd_capture_world(args: &[String]) -> Result<(), String> {
    let id = args.first().ok_or("Missing world id")?;
    let opts = parse_opts(&args[1..]);
    let mut ws = worlds::curated_worlds();
    let world = ws
        .drain(..)
        .find(|w| w.id == *id)
        .ok_or_else(|| format!("Unknown world id '{id}'."))?;
    let mut scene = world.scene.clone();
    capture_scene(&mut scene, &opts, &world.name)
}

fn cmd_capture_2d(args: &[String]) -> Result<(), String> {
    let id = args.first().ok_or("Missing 2D scene id")?;
    let opts = parse_opts(&args[1..]);
    let mut scenes = worlds::gallery_2d_scenes();
    let mut scene = scenes
        .drain(..)
        .find(|s| s.id == *id)
        .ok_or_else(|| format!("Unknown 2D id '{id}'."))?;
    if let Some(t) = opts.time {
        let _ = t;
    }
    let label = scene.name.clone();
    let opts2 = CaptureOpts {
        samples: opts.samples.max(8),
        ..opts
    };
    capture_scene(&mut scene, &opts2, &label)
}

fn cmd_capture_scene(args: &[String]) -> Result<(), String> {
    let file = args.first().ok_or("Missing scene JSON file")?;
    let opts = parse_opts(&args[1..]);
    let text = std::fs::read_to_string(file).map_err(|e| format!("Cannot read {file}: {e}"))?;
    let mut scene = fractal_odyssey::model::parse_scene_json(&text)?;
    let label = scene.name.clone();
    capture_scene(&mut scene, &opts, &label)
}

fn cmd_gallery(args: &[String]) -> Result<(), String> {
    let mut opts = CaptureOpts::default();
    let mut out_dir = PathBuf::from("gallery");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" => out_dir = PathBuf::from(next_value(args, &mut i, "--out-dir")),
            "--width" => opts.width = next_value(args, &mut i, "--width").parse().unwrap_or(1280),
            "--height" => opts.height = next_value(args, &mut i, "--height").parse().unwrap_or(720),
            "--samples" => {
                opts.samples = next_value(args, &mut i, "--samples").parse().unwrap_or(24)
            }
            "--quality" => opts.quality = parse_quality(&next_value(args, &mut i, "--quality")),
            "--gpu" => opts.gpu = next_value(args, &mut i, "--gpu").parse().unwrap_or(0),
            _ => {}
        }
        i += 1;
    }
    let worlds = worlds::curated_worlds();
    let scenes2d = worlds::gallery_2d_scenes();
    let mut jobs: Vec<(String, fractal_odyssey::model::ScenePreset, bool)> = worlds
        .iter()
        .map(|w| (w.id.clone(), w.scene.clone(), true))
        .collect();
    for s in &scenes2d {
        jobs.push((format!("2d-{}", s.id), s.clone(), false));
    }
    for (id, scene, is3d) in jobs {
        let out = out_dir.join(format!("{id}.png"));
        let mut o = CaptureOpts {
            out: Some(out),
            width: opts.width,
            height: opts.height,
            samples: if is3d {
                opts.samples
            } else {
                opts.samples.max(12)
            },
            supersample: opts.supersample,
            quality: opts.quality,
            gpu: opts.gpu,
            time: None,
        };
        let mut sc = scene;
        // 2D scenes keep their own iteration counts.
        if !is3d {
            o.samples = o.samples.max(16);
        }
        capture_scene(&mut sc, &o, &id).map_err(|e| format!("{id}: {e}"))?;
    }
    Ok(())
}

fn load_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn run_gui() -> Result<(), String> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("FRACTAL ODYSSEY — Infinite Worlds")
        .with_app_id("fractal-odyssey")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1080.0, 680.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "FRACTAL ODYSSEY — Infinite Worlds",
        options,
        Box::new(|cc| {
            let app = FractalOdysseyApp::new(cc).map_err(std::io::Error::other)?;
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| format!("Could not start the desktop interface: {e}"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        if let Err(e) = run_gui() {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args[0] == "--qa-tour" {
        let Some(dir) = args.get(1) else {
            eprintln!("--qa-tour needs an output directory.");
            std::process::exit(2);
        };
        std::env::set_var("FRACTAL_ODYSSEY_TOUR", dir);
        if let Err(e) = run_gui() {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args[0] == "--ai-modal-tour" {
        let Some(dir) = args.get(1) else {
            eprintln!("--ai-modal-tour needs an output directory.");
            std::process::exit(2);
        };
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_root = std::env::temp_dir().join(format!(
            "fractal-odyssey-ai-modal-tour-{}-{stamp}",
            std::process::id()
        ));
        let temp_worlds = temp_root.join("worlds");
        if let Err(e) = std::fs::create_dir_all(&temp_worlds) {
            eprintln!("Could not create temporary tour folder: {e}");
            std::process::exit(1);
        }
        std::env::set_var("FRACTAL_ODYSSEY_HOME", &temp_root);
        std::env::set_var("FRACTAL_ODYSSEY_WORLDS_DIR", &temp_worlds);
        std::env::set_var("FRACTAL_ODYSSEY_AI_MODAL_TOUR", dir);
        let result = run_gui();
        let _ = std::fs::remove_dir_all(&temp_root);
        if let Err(e) = result {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args[0] == "--ui-shot" {
        let Some(file) = args.get(1) else {
            eprintln!("--ui-shot needs an output PNG path.");
            std::process::exit(2);
        };
        // The app reads this variable after the window has drawn a few frames,
        // saves one image of the whole window, and closes itself.
        std::env::set_var("FRACTAL_ODYSSEY_AUTOSHOT", file);
        if let Err(e) = run_gui() {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return;
    }
    let result = match args[0].as_str() {
        "--help" | "-h" => {
            print_help();
            Ok(())
        }
        "--version" | "-V" => {
            println!("fractal-odyssey {VERSION}");
            Ok(())
        }
        "--list-gpus" => {
            cmd_list_gpus();
            Ok(())
        }
        "--capture-world" => cmd_capture_world(&args[1..]),
        "--capture-2d" => cmd_capture_2d(&args[1..]),
        "--capture-scene" => cmd_capture_scene(&args[1..]),
        "--gallery" => cmd_gallery(&args[1..]),
        other => Err(format!("Unknown option '{other}'. Use --help.")),
    };
    if let Err(e) = result {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
