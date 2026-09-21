use argh::FromArgs;
use blackhole::{
    engine::Engine,
    headless::{self, HeadlessOpts},
    params::{load_state, Charset, ColorMode, Params},
    selftest, sweep, testcard, tui,
};
use std::path::PathBuf;

#[derive(FromArgs)]
/// GPU relativistic ray tracer around a black hole, rendered in the terminal.
/// Everything is adjustable interactively once running; see the on-screen help.
struct Cli {
    /// scene preset (--list-scenes)
    #[argh(option)]
    scene: Option<String>,
    /// list scenes and exit
    #[argh(switch)]
    list_scenes: bool,
    /// restore a saved state file
    #[argh(option)]
    load: Option<String>,
    /// RNG seed for reproducible runs
    #[argh(option)]
    seed: Option<u64>,
    /// colour map: magma | iron | ice | grey | viridis
    #[argh(option)]
    colormap: Option<String>,
    /// terminal glyphs: half | quad | braille
    #[argh(option)]
    charset: Option<String>,
    /// terminal colours: truecolor | 256
    #[argh(option)]
    colors: Option<String>,
    /// render size for --window and --headless: WxH | 1080p | 1440p | 4k
    #[argh(option)]
    resolution: Option<String>,
    /// rays per pixel edge (N x N)
    #[argh(option)]
    supersample: Option<u32>,
    /// exit after N frames
    #[argh(option)]
    steps: Option<u32>,
    /// native window instead of the terminal
    #[argh(switch)]
    window: bool,
    /// start fullscreen (window)
    #[argh(switch)]
    fullscreen: bool,
    /// disable vsync (window)
    #[argh(switch)]
    no_vsync: bool,
    /// render N steps to PNGs without a UI, then exit
    #[argh(option)]
    headless: Option<u32>,
    /// headless: write a PNG every K steps (default 25)
    #[argh(option)]
    every: Option<u32>,
    /// output directory for PNGs and screenshots (default out/)
    #[argh(option)]
    out: Option<String>,
    /// sweep PARAM:min:max:steps and print diagnostics
    #[argh(option)]
    sweep: Option<String>,
    /// run the physics self-test
    #[argh(switch)]
    self_test: bool,
    /// print the glyph/colour test card
    #[argh(switch)]
    test_card: bool,
}

fn main() {
    std::process::exit(real_main());
}

fn real_main() -> i32 {
    let cli: Cli = argh::from_env();

    if cli.list_scenes {
        for s in blackhole::scenes::SCENES.iter() {
            println!("{:<14} {}", s.name, s.desc);
        }
        return 0;
    }
    if cli.self_test {
        return selftest::run();
    }

    let mut params = Params {
        seed: cli.seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(1)
        }),
        ..Params::default()
    };
    params.charset = match cli.charset.as_deref() {
        Some(c) => match Charset::parse(c) {
            Some(cs) => cs,
            None => {
                eprintln!("unknown charset \"{c}\" (half|quad|braille)");
                return 2;
            }
        },
        None => Charset::Half,
    };
    params.colors = match cli.colors.as_deref() {
        Some("truecolor") => ColorMode::TrueColor,
        Some("256") => ColorMode::Color256,
        Some(c) => {
            eprintln!("unknown colour mode \"{c}\" (truecolor|256)");
            return 2;
        }
        None => ColorMode::Auto,
    };
    if cli.test_card {
        return match testcard::run(params.colors) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("test card failed: {e}");
                1
            }
        };
    }

    let resolution = match &cli.resolution {
        Some(spec) => match blackhole::window::parse_resolution(spec) {
            Some(r) => Some(r),
            None => {
                eprintln!("bad --resolution \"{spec}\" (WxH up to 3840x2160, or 1080p|1440p|4k)");
                return 2;
            }
        },
        None => None,
    };
    let out_dir = PathBuf::from(cli.out.unwrap_or_else(|| "out".to_string()));

    let info_engine = match Engine::new(8, 8, 8, 8) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("FATAL: {e}");
            eprintln!("this program needs a compute-shader-capable adapter (Vulkan or Metal)");
            return 2;
        }
    };
    let preset = info_engine.info.preset;
    drop(info_engine);
    let (pw, ph, pss) = preset.dims();
    params.field_w = pw;
    params.field_h = ph;
    params.supersample = pss;

    if let Some(scene) = &cli.scene {
        if !params.set_scene_by_name(scene) {
            eprintln!("unknown scene \"{scene}\"; try --list-scenes");
            return 2;
        }
    } else if cli.load.is_none() {
        params.apply_scene(0);
    }
    if let Some(path) = &cli.load {
        if let Err(e) = load_state(&mut params, std::path::Path::new(path)) {
            eprintln!("failed to load state {path}: {e}");
            return 2;
        }
    }
    if let Some(c) = &cli.colormap {
        match blackhole::color::COLORMAPS.iter().position(|n| *n == c.as_str()) {
            Some(i) => params.colormap = i,
            None => {
                eprintln!("unknown colormap \"{c}\"; available: {}", blackhole::color::COLORMAPS.join(", "));
                return 2;
            }
        }
    }
    if let Some((w, h)) = resolution {
        params.field_w = w;
        params.field_h = h;
    }
    if let Some(ss) = cli.supersample {
        params.supersample = ss.clamp(1, 4);
    }

    let mut engine = match Engine::new(params.field_w, params.field_h, 320 * 2, 100 * 2) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("FATAL: {e}");
            return 2;
        }
    };
    println!(
        "adapter \"{}\" backend={} type={} | readback={} | preset={} (storage limit {:.0} MB)",
        engine.info.adapter_name,
        engine.info.backend,
        engine.info.device_type,
        engine.readback_path(),
        preset.name(),
        engine.info.max_storage_mb
    );

    if let Some(sw) = &cli.sweep {
        let spec = match sweep::SweepSpec::parse(sw) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("bad --sweep spec: {e}");
                return 2;
            }
        };
        return match sweep::run(&mut engine, &params, &spec) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("sweep failed: {e}");
                1
            }
        };
    }

    if let Some(n) = cli.headless {
        let opts = HeadlessOpts {
            steps: n,
            every: cli.every.unwrap_or(25),
            out_dir,
            prefix: cli.scene.clone().unwrap_or_else(|| "frame".to_string()),
        };
        println!(
            "headless: {} steps, grid {}x{}, ss{}, seed {}, pngs -> {}",
            opts.steps,
            params.field_w,
            params.field_h,
            params.supersample,
            params.seed,
            opts.out_dir.display()
        );
        return match headless::run(&mut engine, &mut params, &opts) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("headless run failed: {e}");
                1
            }
        };
    }

    let colors = params.colors;
    let mut app = tui::App::new(params, preset);
    app.steps_cap = cli.steps;
    if cli.window {
        let opts = blackhole::window::WindowOpts {
            resolution,
            fullscreen: cli.fullscreen,
            vsync: !cli.no_vsync,
            out_dir,
        };
        return match blackhole::window::run(engine, app, opts) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("window failed: {e}");
                1
            }
        };
    }
    match tui::run(engine, app, colors) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("tui failed: {e}");
            1
        }
    }
}
