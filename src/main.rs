use argh::FromArgs;
use blackhole::{
    engine::Engine,
    headless::{self, HeadlessOpts},
    params::{load_state, Charset, ColorMode, Params, ResPreset},
    selftest, sweep, testcard, tui,
};
use std::path::PathBuf;

#[derive(FromArgs)]
/// GPU relativistic ray tracer around a black hole, rendered in the terminal.
struct Cli {
    /// simulation grid width
    #[argh(option)]
    width: Option<u32>,
    /// simulation grid height
    #[argh(option)]
    height: Option<u32>,
    /// run at most N steps then exit (TUI/window); also the headless step count
    #[argh(option)]
    steps: Option<u32>,
    /// geodesic integrator step budget per ray (quality/perf; default 600, max 8192)
    #[argh(option)]
    max_steps: Option<u32>,
    /// run N steps headless (no TUI), writing PNGs, then exit 0
    #[argh(option)]
    headless: Option<u32>,
    /// headless: write a PNG every K steps (default 25)
    #[argh(option)]
    every: Option<u32>,
    /// RNG seed for reproducible runs
    #[argh(option)]
    seed: Option<u64>,
    /// colour map name
    #[argh(option)]
    colormap: Option<String>,
    /// scene preset name
    #[argh(option)]
    scene: Option<String>,
    /// list scenes and exit
    #[argh(switch)]
    list_scenes: bool,
    /// supersampling factor N (N x N rays per pixel)
    #[argh(option)]
    supersample: Option<u32>,
    /// terminal charset: half | quad | braille | auto
    #[argh(option)]
    charset: Option<String>,
    /// colours: auto | truecolor | 256
    #[argh(option)]
    colors: Option<String>,
    /// print the glyph/colour test card and exit
    #[argh(switch)]
    test_card: bool,
    /// sweep PARAM:min:max:steps and report diagnostics
    #[argh(option)]
    sweep: Option<String>,
    /// load a saved state file at startup
    #[argh(option)]
    load: Option<String>,
    /// vertical field of view in degrees
    #[argh(option)]
    fov: Option<f32>,
    /// camera distance in M
    #[argh(option)]
    cam_dist: Option<f32>,
    /// camera elevation above the disk plane in degrees
    #[argh(option)]
    inclination: Option<f32>,
    /// disk inner radius
    #[argh(option)]
    rin: Option<f32>,
    /// disk outer radius
    #[argh(option)]
    rout: Option<f32>,
    /// disable the accretion disk
    #[argh(switch)]
    no_disk: bool,
    /// disable lensing (straight-line rays)
    #[argh(switch)]
    no_lensing: bool,
    /// disable Doppler beaming
    #[argh(switch)]
    no_beaming: bool,
    /// background glow level
    #[argh(option)]
    glow: Option<f32>,
    /// background star density (0..1)
    #[argh(option)]
    star_dens: Option<f32>,
    /// tone-map exposure
    #[argh(option)]
    exposure: Option<f32>,
    /// resolution preset: fast | default | high (default: chosen from adapter)
    #[argh(option)]
    preset: Option<String>,
    /// output directory for PNGs (default out/)
    #[argh(option)]
    out: Option<String>,
    /// filename prefix for headless frames (default frame)
    #[argh(option)]
    prefix: Option<String>,
    /// run the five objective physics checks and exit non-zero on failure
    #[argh(switch)]
    self_test: bool,
    /// launch a native window instead of the TUI (full-resolution output)
    #[argh(switch)]
    window: bool,
    /// internal render resolution WxH | 1080p | 1440p | 4k (max 3840x2160)
    #[argh(option)]
    resolution: Option<String>,
    /// start fullscreen (window mode)
    #[argh(switch)]
    fullscreen: bool,
    /// vsync on|off (window mode; reports the chosen present mode)
    #[argh(option, default = "String::from(\"on\")")]
    vsync: String,
    /// window mode: render at physical-size x scale when --resolution unset
    #[argh(option, default = "1.0")]
    scale: f32,
    /// append every raw terminal input event to this file (TUI diagnostics)
    #[argh(option)]
    input_log: Option<String>,
}

fn main() {
    std::process::exit(real_main());
}

fn real_main() -> i32 {
    let cli: Cli = argh::from_env();

    if cli.list_scenes {
        println!("{:<14} {:<46} STEPS TO DEVELOP", "SCENE", "WHAT IT SHOWS");
        for s in blackhole::scenes::SCENES.iter() {
            println!("{:<14} {:<46} {}", s.name, s.desc, s.develop_steps);
        }
        println!();
        println!("every scene prints its \"watch for\" hint in the HUD on load");
        return 0;
    }

    let info_engine = match Engine::new(8, 8, 8, 8) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("FATAL: {e}");
            eprintln!("this program needs a compute-shader-capable adapter (Vulkan or Metal)");
            return 2;
        }
    };
    let mut params = Params {
        seed: cli.seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(1)
        }),
        ..Params::default()
    };

    let requested_preset = cli.preset.as_deref().and_then(|name| match name {
        "fast" => Some(ResPreset::Fast),
        "default" => Some(ResPreset::Default),
        "high" => Some(ResPreset::High),
        _ => None,
    });
    if cli.preset.is_some() && requested_preset.is_none() {
        eprintln!(
            "unknown preset \"{}\" (fast|default|high)",
            cli.preset.as_deref().unwrap_or("")
        );
        return 2;
    }
    let preset = requested_preset.unwrap_or(info_engine.info.preset);
    let (pw, ph, pss) = preset.dims();
    params.field_w = cli.width.unwrap_or(pw);
    params.field_h = cli.height.unwrap_or(ph);
    params.supersample = cli.supersample.unwrap_or(pss);
    drop(info_engine);

    if let Some(scene) = &cli.scene {
        if !params.set_scene_by_name(scene) {
            eprintln!("unknown scene \"{scene}\"; try --list-scenes");
            return 2;
        }
    } else if cli.load.is_none() {
        params.apply_scene(0);
    }
    if let Some(c) = &cli.colormap {
        match blackhole::color::COLORMAPS.iter().position(|n| *n == c.as_str()) {
            Some(i) => params.colormap = i,
            None => {
                eprintln!(
                    "unknown colormap \"{c}\"; available: {}",
                    blackhole::color::COLORMAPS.join(", ")
                );
                return 2;
            }
        }
    }
    params.charset = match cli.charset.as_deref() {
        Some("half") => Charset::Half,
        Some("quad") => Charset::Quad,
        Some("braille") => Charset::Braille,
        _ => Charset::Half,
    };
    params.colors = match cli.colors.as_deref() {
        Some("truecolor") => ColorMode::TrueColor,
        Some("256") => ColorMode::Color256,
        _ => ColorMode::Auto,
    };
    if let Some(v) = cli.fov {
        params.fov_deg = v;
    }
    if let Some(v) = cli.cam_dist {
        params.cam_dist = v;
    }
    if let Some(v) = cli.inclination {
        params.elev_deg = v;
    }
    if let Some(v) = cli.rin {
        params.r_in = v;
    }
    if let Some(v) = cli.rout {
        params.r_out = v;
    }
    if cli.no_disk {
        params.disk_on = false;
    }
    if cli.no_lensing {
        params.lensing_on = false;
    }
    if cli.no_beaming {
        params.beaming_on = false;
    }
    if let Some(v) = cli.glow {
        params.glow = v;
        params.stars_on = false;
    }
    if let Some(v) = cli.star_dens {
        params.star_dens = v;
        params.stars_on = true;
    }
    if let Some(v) = cli.exposure {
        params.exposure = v;
    }
    if let Some(v) = cli.max_steps {
        params.max_steps = v.clamp(50, 8192);
    }
    if let Some(path) = &cli.load {
        if let Err(e) = load_state(&mut params, std::path::Path::new(path)) {
            eprintln!("failed to load state {path}: {e}");
            return 2;
        }
    }

    if cli.test_card {
        return match testcard::run(params.colors) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("test card failed: {e}");
                1
            }
        };
    }
    if cli.self_test {
        return selftest::run();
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

    if cli.window {
        let resolution = match &cli.resolution {
            Some(spec) => match blackhole::window::parse_resolution(spec) {
                Some(r) => Some(r),
                None => {
                    eprintln!(
                        "bad --resolution \"{spec}\" (WxH up to 3840x2160, or 1080p|1440p|4k)"
                    );
                    return 2;
                }
            },
            None => None,
        };
        let vsync = match cli.vsync.as_str() {
            "on" => true,
            "off" => false,
            other => {
                eprintln!("bad --vsync \"{other}\" (on|off)");
                return 2;
            }
        };
        let opts = blackhole::window::WindowOpts {
            resolution,
            scale: cli.scale,
            fullscreen: cli.fullscreen,
            vsync,
        };
        let mut app = tui::App::new(params, preset);
        app.steps_cap = cli.steps;
        return match blackhole::window::run(engine, app, opts) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("window failed: {e}");
                1
            }
        };
    }

    if let Some(n) = cli.headless {
        let opts = HeadlessOpts {
            steps: n,
            every: cli.every.unwrap_or(25),
            out_dir: PathBuf::from(cli.out.unwrap_or_else(|| "out".to_string())),
            prefix: cli.prefix.unwrap_or_else(|| "frame".to_string()),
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
        match headless::run(&mut engine, &mut params, &opts) {
            Ok(()) => {
                println!("done");
                0
            }
            Err(e) => {
                eprintln!("headless run failed: {e}");
                1
            }
        }
    } else {
        let colors = params.colors;
        let mut app = tui::App::new(params, preset);
        app.steps_cap = cli.steps;
        if let Some(path) = &cli.input_log {
            match std::fs::OpenOptions::new().create(true).append(true).open(path) {
                Ok(f) => app.input_log = Some(f),
                Err(e) => {
                    eprintln!("cannot open --input-log {path}: {e}");
                    return 1;
                }
            }
        }
        match tui::run(engine, app, colors) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("tui failed: {e}");
                1
            }
        }
    }
}
