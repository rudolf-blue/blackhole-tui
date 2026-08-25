use argh::FromArgs;
use blackhole::{
    color::COLORMAPS,
    engine::Engine,
    gifio,
    params::Params,
    scenes::scene_index,
};
use std::path::PathBuf;

#[derive(FromArgs)]
/// Render a scene animation to a looping 256-colour GIF.
struct Cli {
    /// scene preset name (--list-scenes on the main binary)
    #[argh(option)]
    scene: String,

    /// output GIF path
    #[argh(positional)]
    out: PathBuf,

    /// number of frames to encode
    #[argh(option, default = "80")]
    frames: u32,

    /// simulation steps advanced between captured frames (orbit + noise clock)
    #[argh(option, default = "10")]
    steps_per_frame: u32,

    /// frame delay in centiseconds (8 = 12.5 fps)
    #[argh(option, default = "8")]
    delay: u16,

    /// GIF/simulation grid width in pixels
    #[argh(option, default = "320")]
    width: u32,

    /// GIF/simulation grid height in pixels
    #[argh(option, default = "320")]
    height: u32,

    /// supersampling factor (N x N rays per pixel)
    #[argh(option, default = "1")]
    supersample: u32,

    /// camera orbit rate override in degrees/step (default: the scene's)
    #[argh(option)]
    orbit_rate: Option<f32>,

    /// RNG seed for reproducible starfield and sampling jitter
    #[argh(option, default = "7")]
    seed: u64,

    /// colour map name
    #[argh(option, default = "String::from(\"magma\")")]
    colormap: String,

    /// tone-map exposure override (default: the scene's)
    #[argh(option)]
    exposure: Option<f32>,
}

fn main() {
    std::process::exit(real_main());
}

fn real_main() -> i32 {
    let cli: Cli = argh::from_env();

    let Some(scene_idx) = scene_index(&cli.scene) else {
        eprintln!("unknown scene \"{}\"", cli.scene);
        return 2;
    };
    let Some(cmap_idx) = COLORMAPS.iter().position(|n| *n == cli.colormap) else {
        eprintln!("unknown colormap \"{}\"; available: {}", cli.colormap, COLORMAPS.join(", "));
        return 2;
    };

    let mut params = Params {
        seed: cli.seed,
        ..Params::default()
    };
    params.apply_scene(scene_idx);
    params.field_w = cli.width;
    params.field_h = cli.height;
    params.supersample = cli.supersample.max(1);
    if let Some(er) = cli.orbit_rate {
        params.orbit_rate = er;
    }
    if let Some(ex) = cli.exposure {
        params.exposure = ex;
    }
    params.colormap = cmap_idx;

    let mut engine = match Engine::new(cli.width, cli.height, 8, 8) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("FATAL: {e}");
            return 2;
        }
    };
    println!(
        "gif_enc: {} {}x{} ss{} | {} frames x {} steps/frame | seed {} | adapter \"{}\"",
        cli.scene,
        cli.width,
        cli.height,
        params.supersample,
        cli.frames,
        cli.steps_per_frame,
        params.seed,
        engine.info.adapter_name,
    );

    let palette = gifio::ramp_palette(params.colormap);
    let mut enc = match gifio::open_gif(&cli.out, cli.width as u16, cli.height as u16, &palette) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("failed to open {}: {e}", cli.out.display());
            return 1;
        }
    };

    let n = (cli.width * cli.height) as usize;
    let mut indices = vec![0u8; n];
    let mut time = 0.0f32;
    for f in 0..cli.frames {
        let field = engine.render_still(&params, time);
        let exposure = params.exposure;
        for y in 0..cli.height {
            for x in 0..cli.width {
                let i = (y * cli.width + x) as usize;
                indices[i] = gifio::quantize_ramp(field[i * 4], exposure, x, y);
            }
        }
        if let Err(e) =
            gifio::write_index_frame(&mut enc, &indices, cli.width as u16, cli.height as u16, cli.delay)
        {
            eprintln!("write_frame failed: {e}");
            return 1;
        }
        let k = cli.steps_per_frame as f32;
        time += 0.06 * k;
        params.azim_deg += params.orbit_rate * k;
        if (f + 1) % 10 == 0 || f + 1 == cli.frames {
            eprintln!("  frame {}/{}", f + 1, cli.frames);
        }
    }
    drop(enc);

    let bytes = std::fs::metadata(&cli.out).map(|m| m.len()).unwrap_or(0);
    println!(
        "wrote {} ({}x{}, {} frames, {:.2} s, {} bytes)",
        cli.out.display(),
        cli.width,
        cli.height,
        cli.frames,
        cli.frames as f64 * cli.delay as f64 / 100.0,
        bytes
    );
    if bytes > 5_000_000 {
        eprintln!("OVERSIZE (>5 MB): reduce --frames or --width/--height and re-encode");
        return 1;
    }
    0
}
