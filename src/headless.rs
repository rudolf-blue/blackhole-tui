use crate::color::shade_u8;
use crate::engine::Engine;
use crate::params::Params;
use crate::pngio::write_png;
use std::path::{Path, PathBuf};

pub struct HeadlessOpts {
    pub steps: u32,
    pub every: u32,
    pub out_dir: PathBuf,
    pub prefix: String,
}

fn frame_rgb(field: &[f32], w: u32, h: u32, p: &Params) -> Vec<u8> {
    let n = (w * h) as usize;
    let mut rgb = vec![0u8; n * 3];
    for i in 0..n {
        let c = shade_u8(field[i * 4], p.exposure, p.colormap);
        rgb[i * 3] = c[0];
        rgb[i * 3 + 1] = c[1];
        rgb[i * 3 + 2] = c[2];
    }
    rgb
}

pub fn run(engine: &mut Engine, params: &mut Params, opts: &HeadlessOpts) -> Result<(), String> {
    std::fs::create_dir_all(&opts.out_dir).map_err(|e| e.to_string())?;
    let mut time = 0.0f32;
    for step in 0..opts.steps {
        engine.render_frame(params, time);
        if !params.paused {
            time += crate::params::TIME_STEP;
            params.azim_deg += params.orbit_rate;
        }
        let is_last = step + 1 == opts.steps;
        if (step + 1) % opts.every.max(1) == 0 || is_last {
            let field = engine.render_still(params, time);
            let (w, h, _, _) = engine.dims();
            let name = format!("{}_{}.png", opts.prefix, step + 1);
            let path: PathBuf = opts.out_dir.join(name);
            write_png(&path, w, h, &frame_rgb(&field, w, h, params))?;
            eprintln!(
                "wrote {} ({}x{})",
                path.display(),
                w,
                h
            );
        }
    }
    Ok(())
}

pub fn one_still(
    engine: &mut Engine,
    params: &Params,
    out_path: &Path,
) -> Result<(), String> {
    let field = engine.render_still(params, 0.0);
    let (w, h, _, _) = engine.dims();
    write_png(out_path, w, h, &frame_rgb(&field, w, h, params))
}
