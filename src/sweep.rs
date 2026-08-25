use crate::color::COLORMAPS;
use crate::engine::Engine;
use crate::params::Params;

pub struct SweepSpec {
    pub param: String,
    pub min: f32,
    pub max: f32,
    pub steps: u32,
}

impl SweepSpec {
    pub fn parse(s: &str) -> Result<SweepSpec, String> {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() != 4 {
            return Err("expected PARAM:min:max:steps".into());
        }
        Ok(SweepSpec {
            param: parts[0].to_lowercase(),
            min: parts[1].parse().map_err(|_| "bad min")?,
            max: parts[2].parse().map_err(|_| "bad max")?,
            steps: parts[3].parse().map_err(|_| "bad steps")?,
        })
    }
}

fn apply(p: &mut Params, name: &str, v: f32) -> bool {
    match name {
        "cam_dist" | "dist" => p.cam_dist = v,
        "elev" | "inclination" | "elevation" => p.elev_deg = v,
        "azim" | "azimuth" => p.azim_deg = v,
        "fov" => p.fov_deg = v,
        "rin" | "r_in" => p.r_in = v,
        "rout" | "r_out" => p.r_out = v,
        "noise" => p.noise_amp = v,
        "exposure" => p.exposure = v,
        "glow" => p.glow = v,
        _ => return false,
    }
    true
}

struct Diag {
    mean: f64,
    ratio: f64,
    disk_frac: f64,
}

fn diagnose(field: &[f32], w: u32, h: u32) -> Diag {
    let n = (w * h) as usize;
    let (mut sum, mut dn) = (0.0f64, 0.0f64);
    let cx = w / 2;
    let (mut ls, mut ln_, mut rs, mut rn_) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) as usize * 4;
            let x = x as usize;
            let lum = f64::from(field[o]);
            sum += lum;
            if field[o + 3] > 1.5 {
                dn += 1.0;
                if x < cx as usize {
                    ls += lum;
                    ln_ += 1.0;
                } else {
                    rs += lum;
                    rn_ += 1.0;
                }
            }
        }
    }
    let mean = sum / n as f64;

    let (l, r) = (
        if ln_ > 0.0 { ls / ln_ } else { 0.0 },
        if rn_ > 0.0 { rs / rn_ } else { 0.0 },
    );
    let ratio = if l.min(r) > 1e-9 { l.max(r) / l.min(r) } else { 1.0 };
    Diag {
        mean,
        ratio,
        disk_frac: dn / n as f64,
        }
}

fn braille_plot(values: &[f64], width: usize, height: usize, label: &str) {
    const BITS: [[u32; 2]; 4] = [
        [0b0000_0001, 0b0000_0010],
        [0b0000_0100, 0b0001_0000],
        [0b0000_1000, 0b0010_0000],
        [0b0100_0000, 0b1000_0000],
    ];
    let vmax = values.iter().cloned().fold(f64::MIN, f64::max);
    let vmin = values.iter().cloned().fold(f64::MAX, f64::min);
    let span = (vmax - vmin).max(1e-9);
    let cols = width.max(values.len()).max(10);
    let mut grid = vec![0u32; cols];
    for (i, &v) in values.iter().enumerate() {
        let fx = i as f64 / (values.len().saturating_sub(1)).max(1) as f64;
        let cx = (fx * (cols as f64 - 1.0)).round() as usize;
        let sy = (((v - vmin) / span) * (height as f64 * 4.0 - 1.0)).round() as usize;
        let sy = sy.min(height * 4 - 1);
        grid[cx] |= BITS[sy % 4][cx % 2];
    }
    println!("{label}min={vmin:.5} max={vmax:.5}");
    for bits_row in BITS.iter() {
        let mut line = String::new();
        for &bits in &grid {
            let mut cell = 0u32;
            for &b in bits_row.iter().take(2) {
                if bits & b != 0 {
                    cell |= b;
                }
            }
            line.push(char::from_u32(0x2800 + cell).unwrap_or('\u{2800}'));
        }
        println!("  {line}");
    }
}

pub fn run(engine: &mut Engine, params: &Params, spec: &SweepSpec) -> Result<(), String> {
    let mut p = params.clone();
    p.field_w = 192;
    p.field_h = 108;
    p.supersample = 1;
    p.noise_amp = 0.0;
    engine.resize_field(p.field_w, p.field_h);

    let n = spec.steps.clamp(2, 200);
    let rows_cap = n as usize;
    let mut rows = Vec::with_capacity(rows_cap);
    for k in 0..n {
        let t = k as f32 / (n - 1) as f32;
        let v = spec.min + (spec.max - spec.min) * t;
        let mut pc = p.clone();
        if !apply(&mut pc, &spec.param, v) {
            return Err(format!(
                "unknown sweep parameter \"{}\" (try cam_dist, elevation, fov, r_in, r_out, noise, exposure, glow)",
                spec.param
            ));
        }
        let field = engine.render_still(&pc, 0.0);
        let d = diagnose(&field, pc.field_w, pc.field_h);
        println!(
            "{:>10.4}  mean={:9.6}  doppler_ratio={:7.3}  disk_coverage={:.4}",
            v,
            d.mean,
            d.ratio,
            d.disk_frac
        );
        rows.push((v, d));
    }
    println!();
    let means: Vec<f64> = rows.iter().map(|(_, d)| d.mean).collect();
    braille_plot(
        &means,
        100,
        6,
        &format!("mean brightness vs {} ", spec.param),
    );
    println!();
    println!(
        "note: colormap {} applied CPU-side; diagnostics computed on linear GPU output",
        COLORMAPS[p.colormap % COLORMAPS.len()]
    );
    Ok(())
}
