use crate::engine::{Engine, HamUniforms, ProbeUniforms};
use crate::params::{BCRIT, Params};

struct Verdict {
    name: &'static str,
    ok: bool,
    detail: String,
}

fn median(v: &mut [f32]) -> f32 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

fn check_shadow(e: &mut Engine) -> Verdict {
    const LANES: usize = 16;
    let lanes_in = vec![[0.0f32; 4]; LANES];
    let uni = ProbeUniforms {
        n: LANES as u32,
        mode: 1,
        max_steps: 40_000,
        _p: 0,
        b_lo: 5.0,
        b_hi: 5.4,
        r_start: 1.0e4,
        _p2: 0.0,
    };
    let out = e.run_probe(uni, &lanes_in);
    let mut bs: Vec<f32> = out.iter().map(|l| l[0]).collect();
    let b_meas = f64::from(median(&mut bs));
    let err = ((b_meas - BCRIT) / BCRIT).abs();
    Verdict {
        name: "SHADOW RADIUS",
        ok: err < 0.01,
        detail: format!(
            "measured b_crit = {b_meas:.6}  analytic = {BCRIT:.6}  rel_err = {:.4}% (limit 1%)",
            err * 100.0
        ),
    }
}

fn check_deflection(e: &mut Engine) -> Verdict {
    let bs = [50.0f32, 100.0, 500.0];
    let lanes_in: Vec<[f32; 4]> = bs.iter().map(|&b| [b, 0.0, 0.0, 0.0]).collect();
    let uni = ProbeUniforms {
        n: bs.len() as u32,
        mode: 0,
        max_steps: 100_000,
        _p: 0,
        b_lo: 0.0,
        b_hi: 0.0,
        r_start: 1.0e6,
        _p2: 0.0,
    };
    let out = e.run_probe(uni, &lanes_in);
    let mut rows = String::new();
    let mut errs_einstein = Vec::new();
    let mut errs_second = Vec::new();
    let mut all_ok = true;
    for (i, &b) in bs.iter().enumerate() {
        let st = out[i][0];
        let phi_end = f64::from(out[i][1]);
        let flat = 2.0 * (f64::from(b) / f64::from(uni.r_start)).clamp(-1.0, 1.0).acos();
        let alpha = phi_end - flat;
        let einstein = 4.0 / f64::from(b);
        let second = einstein + 15.0 * std::f64::consts::PI / (4.0 * f64::from(b) * f64::from(b));
        let err1 = (alpha - einstein) / einstein;
        let err2 = (alpha - second) / second;
        errs_einstein.push(err1.abs());
        errs_second.push(err2.abs());
        rows.push_str(&format!(
            "\n    b={b:>5}: alpha={:.6} rad  4/b={einstein:.6} ({:+.3}%)  4/b+15pi/4b^2={second:.6} ({:+.3}%)  status={} drift={:.1e}",
            alpha,
            err1 * 100.0,
            err2 * 100.0,
            if st < 0.5 {
                "captured?"
            } else if st < 1.5 {
                "escaped"
            } else {
                "STALLED"
            },
            out[i][3]
        ));
        all_ok &= st > 0.5 && st < 1.5;
    }
    let falling = errs_einstein[2] < errs_einstein[1] && errs_einstein[1] < errs_einstein[0];
    let accurate = errs_second.iter().all(|&e| e < 0.0075);
    all_ok &= falling && accurate;
    Verdict {
        name: "WEAK-FIELD DEFLECTION",
        ok: all_ok,
        detail: format!(
            "{rows}\n    error vs 4/b falls with b: {falling}; residual vs 2nd-order expansion <= {:.3}% (< 0.75%)",
            errs_second.iter().cloned().fold(0.0f64, f64::max) * 100.0
        ),
    }
}

fn check_photon_ring(field_w: u32, field_h: u32) -> Result<Verdict, String> {
    let p = Params {
        field_w,
        field_h,
        supersample: 3,
        disk_on: true,
        stars_on: false,
        glow: 0.02,
        cam_dist: 50.0,
        fov_deg: 14.0,
        elev_deg: 20.0,
        r_out: 8.0,
        exposure: 1.0,
        colormap: 0,
        noise_amp: 0.0,
        ..Params::default()
    };
    let mut e = Engine::new(field_w, field_h, 8, 8)?;
    let field = e.render_still(&p, 0.0);

    let cx = f64::from(field_w) / 2.0;
    let cy = f64::from(field_h) / 2.0;
    let max_r = ((cx - 1.0).min(cy - 1.0)).floor() as usize;
    let mut prof = vec![0.0f64; max_r];
    let mut cnt = vec![0.0f64; max_r];
    for y in 0..field_h as usize {
        for x in 0..field_w as usize {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            let r = dx.hypot(dy);
            let ri = r.floor() as usize;
            if ri < max_r {
                prof[ri] += f64::from(field[(y * field_w as usize + x) * 4]);
                cnt[ri] += 1.0;
            }
        }
    }
    for i in 0..max_r {
        if cnt[i] > 0.0 {
            prof[i] /= cnt[i];
        }
    }
    let half_fov = (p.fov_deg * 0.5).to_radians() as f64;
    let rcam = f64::from(p.cam_dist);
    let px_to_b = |r_px: f64| {
        let ang = ((r_px / f64::from(field_h)) * 2.0 * half_fov).atan();
        rcam * ang.sin() / (1.0 - 2.0 / rcam).sqrt()
    };
    let b_to_px = |b: f64| {
        let ang = (b / rcam * (1.0 - 2.0 / rcam).sqrt()).asin();
        (ang.tan() / half_fov.tan()) * f64::from(field_h) / 2.0
    };
    let w_lo = (b_to_px(0.99 * BCRIT).ceil() as usize).min(max_r - 1);
    let w_hi = (b_to_px(1.15 * BCRIT) as usize + 1).min(max_r - 1);
    let base_lo = (b_to_px(0.93 * BCRIT) as usize).min(max_r - 1);
    let base_hi = (b_to_px(0.98 * BCRIT) as usize + 1).min(max_r - 1);
    let baseline = prof[base_lo..base_hi].iter().sum::<f64>() / ((base_hi - base_lo) as f64);

    if std::env::var("BH_DEBUG_RING").is_ok() {
        for (i, v) in prof
            .iter()
            .enumerate()
            .take(w_hi.min(max_r - 1))
            .skip(base_lo)
        {
            println!("    r={i:>5} b={:.3} I={v:.4}", px_to_b(i as f64));
        }
    }

    let (peak_i, peak_v) = prof[w_lo..=w_hi]
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .map(|(i, v)| (i + w_lo, *v))
        .ok_or("empty radial window")?;
    let amp = peak_v - baseline;
    let half_level = baseline + amp * 0.5;
    let mut l = peak_i;
    while l > base_lo && prof[l] > half_level {
        l -= 1;
    }
    let mut r = peak_i;
    while r < w_hi.min(max_r - 2) && prof[r] > half_level {
        r += 1;
    }
    let width_px = (r - l) as f64;
    let b_peak = px_to_b(peak_i as f64 + 0.5);
    let contrast = amp / peak_v.max(1e-9);
    let ok = (BCRIT..=BCRIT * 1.08).contains(&b_peak)
        && width_px <= 6.0
        && contrast > 0.25;
    Ok(Verdict {
        name: "PHOTON RING",
        ok,
        detail: format!(
            "ring peak at {peak_i}px = b {b_peak:.4} ({:+.2}% vs b_crit {BCRIT:.4}); width(FWHM over disk floor) = {width_px:.1}px (limit 6); contrast {contrast:.2}",
            (b_peak - BCRIT) / BCRIT * 100.0
        ),
    })
}

fn check_doppler() -> Result<(Verdict, f64, f64), String> {
    let (w, h) = (512u32, 288u32);
    let mut p = Params {
        field_w: w,
        field_h: h,
        supersample: 1,
        elev_deg: 10.0,
        stars_on: false,
        glow: 0.02,
        noise_amp: 0.0,
        beaming_on: true,
        exposure: 1.0,
        ..Params::default()
    };
    if std::env::var("BH_SABOTAGE").as_deref() == Ok("2") {
        p.beaming_on = false;
    }
    let mut e = Engine::new(w, h, 8, 8)?;
    let field = e.render_still(&p, 0.0);
    let ratio_on = side_ratio(&field, w, h);

    p.beaming_on = false;
    let field_off = e.render_still(&p, 0.0);
    let ratio_off = side_ratio(&field_off, w, h);

    let v = Verdict {
        name: "DOPPLER ASYMMETRY",
        ok: ratio_on > 3.0 && ratio_off < ratio_on * 0.5,
        detail: format!(
            "approaching/receding mean brightness ratio = {ratio_on:.2} with beaming ({ratio_off:.2} without) - must be clearly > 1",
        ),
    };
    Ok((v, ratio_on, ratio_off))
}

fn side_ratio(field: &[f32], w: u32, h: u32) -> f64 {
    let cx = w / 2;
    let (mut ls, mut ln, mut rs, mut rn) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let o = (y * w as usize + x) * 4;
            if field[o + 3] > 1.5 {
                let lum = f64::from(field[o]);
                if x < cx as usize {
                    ls += lum;
                    ln += 1.0;
                } else {
                    rs += lum;
                    rn += 1.0;
                }
            }
        }
    }
    if ln == 0.0 || rn == 0.0 {
        return 0.0;
    }
    let (l, r) = (ls / ln, rs / rn);
    if l > r {
        l / r.max(1e-9)
    } else {
        r / l.max(1e-9)
    }
}

fn check_conservation(e: &mut Engine) -> Verdict {
    let mut lanes_in = Vec::new();
    for k in 0..32usize {
        let t = k as f32 / 31.0;
        let b = 5.21 + 15.0 * t * t;
        lanes_in.push([b, 0.0, 0.0, 0.0]);
    }
    let uni = HamUniforms {
        n: lanes_in.len() as u32,
        steps: 60_000,
        _p0: 0,
        _p1: 0,
        lam: 3000.0,
        h: 0.05,
        _p2: [0.0; 2],
    };
    let out = e.run_hamilton(uni, &lanes_in);
    let max_de = out.iter().map(|l| l[0]).fold(0.0f32, f32::max);
    let max_dl = out.iter().map(|l| l[1]).fold(0.0f32, f32::max);
    let max_nul = out.iter().map(|l| l[2]).fold(0.0f32, f32::max);
    let pl = vec![[5.25f32, 0.0, 0.0, 0.0], [5.4, 0.0, 0.0, 0.0], [8.0, 0.0, 0.0, 0.0]];
    let pu = ProbeUniforms {
        n: pl.len() as u32,
        mode: 0,
        max_steps: 100_000,
        _p: 0,
        b_lo: 0.0,
        b_hi: 0.0,
        r_start: 1.0e4,
        _p2: 0.0,
    };
    let po = e.run_probe(pu, &pl);
    let max_k_drift = po.iter().map(|l| l[3]).fold(0.0f32, f32::max);
    let ok = f64::from(max_de) < 2e-3
        && f64::from(max_dl) < 2e-3
        && f64::from(max_nul) < 2e-3
        && f64::from(max_k_drift) < 2e-3;
    Verdict {
        name: "CONSERVATION SELF-TEST",
        ok,
        detail: format!(
            "max |dE/E| = {:.3e}  max |dL/L| = {:.3e}  max null residual = {:.3e}  max invariant drift = {:.3e} (limits 2e-3)",
            max_de, max_dl, max_nul, max_k_drift
        ),
    }
}

pub fn run() -> i32 {
    println!("blackhole-tui self-test");
    println!("adapter-driven engine init...");
    let mut probe_engine = match Engine::new(64, 64, 8, 8) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("FATAL: no compute-capable adapter: {err}");
            return 2;
        }
    };
    println!(
        "engine on \"{}\" backend {} readback {} preset {preset}",
        probe_engine.info.adapter_name,
        probe_engine.info.backend,
        probe_engine.readback_path(),
        preset = probe_engine.info.preset.name()
    );

    let mut verdicts = Vec::new();
    println!("[1/5] shadow radius...");
    verdicts.push(check_shadow(&mut probe_engine));
    println!("[2/5] weak-field deflection...");
    verdicts.push(check_deflection(&mut probe_engine));
    println!("[3/5] photon ring (1024x1024 supersampled render)...");
    match check_photon_ring(1024, 1024) {
        Ok(v) => verdicts.push(v),
        Err(e) => verdicts.push(Verdict {
            name: "PHOTON RING",
            ok: false,
            detail: format!("failed: {e}"),
        }),
    }
    println!("[4/5] doppler asymmetry...");
    match check_doppler() {
        Ok((v, _, _)) => verdicts.push(v),
        Err(e) => verdicts.push(Verdict {
            name: "DOPPLER ASYMMETRY",
            ok: false,
            detail: format!("failed: {e}"),
        }),
    }
    println!("[5/5] conservation drift...");
    verdicts.push(check_conservation(&mut probe_engine));

    println!();
    let mut failed = 0;
    for (i, v) in verdicts.iter().enumerate() {
        println!(
            "[{}/5] {:<24} {}",
            i + 1,
            v.name,
            if v.ok { "PASS" } else { "FAIL" }
        );
        println!("      {}", v.detail);
        if !v.ok {
            failed += 1;
        }
    }
    println!();
    if failed == 0 {
        println!("ALL 5 CHECKS PASS");
        0
    } else {
        println!("{failed} CHECK(S) FAILED");
        1
    }
}
