use crate::color::{bayer4, colormap_rgb, tonemap};
use std::io::{BufReader, BufWriter};
use std::path::Path;

pub fn ramp_palette(cmap: usize) -> Vec<u8> {
    let mut pal = Vec::with_capacity(768);
    for i in 0..256u32 {
        let c = colormap_rgb(i as f32 / 255.0, cmap);
        for v in c {
            pal.push((v * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    pal
}

pub fn quantize_ramp(lin: f32, exposure: f32, x: u32, y: u32) -> u8 {
    let t = tonemap(lin, exposure);
    let v = t * 255.0 + (bayer4(x, y) - 0.5) * 24.0;
    v.round().clamp(0.0, 255.0) as u8
}

pub fn open_gif(
    path: &Path,
    w: u16,
    h: u16,
    palette: &[u8],
) -> Result<gif::Encoder<BufWriter<std::fs::File>>, String> {
    assert_eq!(palette.len(), 768, "global palette must be 768 bytes");
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc =
        gif::Encoder::new(BufWriter::new(file), w, h, palette).map_err(|e| e.to_string())?;
    enc.set_repeat(gif::Repeat::Infinite)
        .map_err(|e| e.to_string())?;
    Ok(enc)
}

pub fn write_index_frame(
    enc: &mut gif::Encoder<BufWriter<std::fs::File>>,
    indices: &[u8],
    w: u16,
    h: u16,
    delay_cs: u16,
) -> Result<(), String> {
    let frame = gif::Frame {
        width: w,
        height: h,
        delay: delay_cs,
        buffer: std::borrow::Cow::Borrowed(indices),
        ..gif::Frame::default()
    };
    enc.write_frame(&frame).map_err(|e| e.to_string())
}

pub struct GifStats {
    pub width: u16,
    pub height: u16,
    pub frames: u32,
    pub total_delay_cs: u64,
    pub mean_inter_diff: f32,
    pub min_inter_diff: f32,
    pub first_last_diff: f32,
}

impl GifStats {
    pub fn duration_s(&self) -> f64 {
        self.total_delay_cs as f64 / 100.0
    }
}

fn expand_rgb(global_pal: &[u8], indices: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(indices.len() * 3);
    for &i in indices {
        let o = i as usize * 3;
        out.extend_from_slice(&global_pal[o..o + 3]);
    }
}

pub fn analyze_gif(path: &Path) -> Result<GifStats, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut dec = gif::Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    let width = dec.width();
    let height = dec.height();
    let pal = dec
        .global_palette()
        .ok_or("no global palette")?
        .to_vec();

    let n = width as usize * height as usize;
    let mut prev: Vec<u8> = Vec::with_capacity(n * 3);
    let mut cur: Vec<u8> = Vec::with_capacity(n * 3);
    let mut first: Option<Vec<u8>> = None;
    let mut sum_inter = 0.0f64;
    let mut min_inter = f64::INFINITY;
    let mut total_delay = 0u64;
    let mut frames = 0u32;

    while let Some(frame) = dec.read_next_frame().map_err(|e| e.to_string())? {
        if frame.buffer.len() != n {
            return Err(format!(
                "frame {} is {} px but header says {n}",
                frames + 1,
                frame.buffer.len()
            ));
        }
        expand_rgb(&pal, &frame.buffer, &mut cur);
        total_delay += frame.delay as u64;
        frames += 1;
        if !prev.is_empty() {
            let d: f64 = prev
                .iter()
                .zip(cur.iter())
                .map(|(a, b)| (*a as f64 - *b as f64).abs())
                .sum();
            mean_min_update(d / (n * 3) as f64, &mut sum_inter, &mut min_inter);
        }
        if first.is_none() {
            first = Some(cur.clone());
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    if frames < 2 {
        return Err(format!("only {frames} frame(s) - not an animation"));
    }
    let last = &prev;
    let first_rgb = first.as_ref().unwrap();
    let fl: f64 = first_rgb
        .iter()
        .zip(last.iter())
        .map(|(a, b)| (*a as f64 - *b as f64).abs())
        .sum();
    Ok(GifStats {
        width,
        height,
        frames,
        total_delay_cs: total_delay,
        mean_inter_diff: (sum_inter / (frames - 1) as f64) as f32,
        min_inter_diff: if min_inter.is_finite() {
            min_inter as f32
        } else {
            0.0
        },
        first_last_diff: (fl / (n * 3) as f64) as f32,
    })
}

fn mean_min_update(d: f64, sum: &mut f64, min: &mut f64) {
    *sum += d;
    if d < *min {
        *min = d;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_is_the_ramp_sampled() {
        let pal = ramp_palette(3);
        assert_eq!(&pal[0..3], &[0, 0, 0]);
        assert_eq!(&pal[765..768], &[255, 255, 255]);
        let mid = &pal[381..384];
        assert!(mid[0] > 120 && mid[0] < 136);
    }

    #[test]
    fn quantize_ramp_is_monotone_and_dithered() {
        let mut prev = -1i32;
        for k in 0..20 {
            let v = quantize_ramp(k as f32 / 20.0, 1.4, 3, 3) as i32;
            assert!(v >= prev);
            assert!(v <= 255);
            prev = v;
        }
        let vals: Vec<i32> = (0..16)
            .map(|i| quantize_ramp(0.30, 1.4, i % 4, i / 4) as i32)
            .collect();
        let spread = vals.iter().max().unwrap() - vals.iter().min().unwrap();
        assert!(spread > 0 && spread <= 24);
    }

    #[test]
    fn encode_analyze_roundtrip_moves() {
        let dir = std::env::temp_dir().join("bhtui_gifio_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rt.gif");
        let pal = ramp_palette(0);
        let mut enc = open_gif(&path, 8, 8, &pal).unwrap();
        for f in 0..4u8 {
            let idx: Vec<u8> = (0..64).map(|i| f.wrapping_mul(16).wrapping_add(i as u8)).collect();
            write_index_frame(&mut enc, &idx, 8, 8, 2).unwrap();
        }
        drop(enc);
        let st = analyze_gif(&path).unwrap();
        assert_eq!((st.width, st.height), (8, 8));
        assert_eq!(st.frames, 4);
        assert!((st.duration_s() - 0.08).abs() < 1e-9);
        assert!(st.mean_inter_diff > 10.0);
        assert!(st.first_last_diff > 10.0);
        std::fs::remove_file(&path).ok();
    }
}
