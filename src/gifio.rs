use crate::color::{bayer4, colormap_rgb, tonemap};
use std::io::BufWriter;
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
}
