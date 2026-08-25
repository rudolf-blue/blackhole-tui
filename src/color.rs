use crate::params::{Charset, ColorMode};
use ratatui::style::Color;

pub const COLORMAPS: [&str; 5] = ["magma", "iron", "ice", "grey", "viridis"];

pub fn tonemap(v: f32, exposure: f32) -> f32 {
    1.0 - (-v.max(0.0) * exposure).exp()
}

pub type Stop = (f32, [f32; 3]);

pub fn colormap_stops(idx: usize) -> &'static [Stop] {
    match idx {
        0 => &MAGMA,
        1 => &IRON,
        2 => &ICE,
        3 => &GREY,
        _ => &VIRIDIS,
    }
}

const MAGMA: [Stop; 8] = [
    (0.00, [0.001, 0.000, 0.014]),
    (0.13, [0.112, 0.065, 0.271]),
    (0.25, [0.286, 0.094, 0.424]),
    (0.38, [0.485, 0.163, 0.442]),
    (0.50, [0.664, 0.260, 0.400]),
    (0.65, [0.847, 0.424, 0.333]),
    (0.80, [0.960, 0.640, 0.294]),
    (1.00, [0.987, 0.991, 0.750]),
];
const IRON: [Stop; 6] = [
    (0.00, [0.0, 0.0, 0.02]),
    (0.20, [0.35, 0.02, 0.01]),
    (0.40, [0.80, 0.18, 0.02]),
    (0.62, [1.0, 0.52, 0.06]),
    (0.82, [1.0, 0.86, 0.42]),
    (1.00, [1.0, 1.0, 0.96]),
];
const ICE: [Stop; 5] = [
    (0.00, [0.0, 0.0, 0.0]),
    (0.25, [0.02, 0.08, 0.30]),
    (0.50, [0.05, 0.36, 0.66]),
    (0.75, [0.36, 0.72, 0.93]),
    (1.00, [0.96, 1.0, 1.0]),
];
const GREY: [Stop; 2] = [(0.00, [0.0, 0.0, 0.0]), (1.00, [1.0, 1.0, 1.0])];
const VIRIDIS: [Stop; 7] = [
    (0.00, [0.267, 0.005, 0.329]),
    (0.17, [0.283, 0.141, 0.458]),
    (0.33, [0.254, 0.265, 0.530]),
    (0.50, [0.208, 0.372, 0.553]),
    (0.67, [0.164, 0.471, 0.558]),
    (0.83, [0.368, 0.602, 0.412]),
    (1.00, [0.993, 0.906, 0.144]),
];

pub fn colormap_rgb(t: f32, idx: usize) -> [f32; 3] {
    let stops: &[Stop] = match idx {
        0 => &MAGMA,
        1 => &IRON,
        2 => &ICE,
        3 => &GREY,
        _ => &VIRIDIS,
    };
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let (a, b) = (w[0], w[1]);
            let f = ((t - a.0) / (b.0 - a.0).max(1e-9)).clamp(0.0, 1.0);
            return [
                a.1[0] + (b.1[0] - a.1[0]) * f,
                a.1[1] + (b.1[1] - a.1[1]) * f,
                a.1[2] + (b.1[2] - a.1[2]) * f,
            ];
        }
    }
    stops[stops.len() - 1].1
}

pub fn shade_u8(lin: f32, exposure: f32, cmap: usize) -> [u8; 3] {
    let t = tonemap(lin, exposure);
    let c = colormap_rgb(t, cmap);
    [
        (c[0] * 255.0).round().clamp(0.0, 255.0) as u8,
        (c[1] * 255.0).round().clamp(0.0, 255.0) as u8,
        (c[2] * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn cube_level(i: usize) -> u8 {
    [0u8, 95, 135, 175, 215, 255][i]
}

pub fn quantize256(rgb: [f32; 3], bayer: f32) -> u8 {
    let d = (bayer - 0.5) * 24.0;
    let target = [
        (rgb[0] * 255.0 + d).clamp(0.0, 255.0),
        (rgb[1] * 255.0 + d).clamp(0.0, 255.0),
        (rgb[2] * 255.0 + d).clamp(0.0, 255.0),
    ];
    let mut best = 16u8;
    let mut best_d = f32::INFINITY;
    for ri in 0..6usize {
        for gi in 0..6usize {
            for bi in 0..6usize {
                let dr = target[0] - cube_level(ri) as f32;
                let dg = target[1] - cube_level(gi) as f32;
                let db = target[2] - cube_level(bi) as f32;
                let dist = dr * dr + dg * dg + db * db;
                if dist < best_d {
                    best_d = dist;
                    best = (16 + ri * 36 + gi * 6 + bi) as u8;
                }
            }
        }
    }
    for g in 0..24usize {
        let v = (8 + 10 * g) as f32;
        let dr = target[0] - v;
        let dg = target[1] - v;
        let db = target[2] - v;
        let dist = dr * dr + dg * dg + db * db;
        if dist < best_d {
            best_d = dist;
            best = (232 + g) as u8;
        }
    }
    best
}

pub fn cell_color(rgb: [f32; 3], x: u32, y: u32, mode: ColorMode) -> Color {
    let apple = is_apple_terminal();
    let use_truecolor = match mode {
        ColorMode::TrueColor => true,
        ColorMode::Color256 => false,
        ColorMode::Auto => {
            !apple
                && std::env::var("COLORTERM")
                    .map(|v| v == "truecolor" || v == "24bit")
                    .unwrap_or(false)
        }
    };
    if use_truecolor {
        Color::Rgb(
            (rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8,
            (rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8,
            (rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    } else {
        Color::Indexed(quantize256(rgb, bayer4(x, y)))
    }
}

pub fn is_apple_terminal() -> bool {
    std::env::var("TERM_PROGRAM").as_deref() == Ok("Apple_Terminal")
}

// 4x4 Bayer matrix value in 0..1 at integer coordinates
pub fn bayer4(x: u32, y: u32) -> f32 {
    const M: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    (M[((y & 3) * 4 + (x & 3)) as usize] as f32 + 0.5) / 16.0
}

pub struct TermCell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
}

const QUAD_GLYPHS: [(u8, char); 16] = [
    (0, ' '),
    (1, '\u{2597}'),
    (2, '\u{2596}'),
    (3, '\u{2584}'),
    (4, '\u{2598}'),
    (5, '\u{259E}'),
    (6, '\u{258C}'),
    (7, '\u{259B}'),
    (8, '\u{259D}'),
    (9, '\u{259A}'),
    (10, '\u{2590}'),
    (11, '\u{259C}'),
    (12, '\u{2580}'),
    (13, '\u{2599}'),
    (14, '\u{259F}'),
    (15, '\u{2588}'),
];

const BRAILLE_BITS: [[u32; 2]; 4] = [
    [1, 2],
    [8, 16],
    [64, 32],
    [4, 128],
];

fn sub_at(sub: &[f32], sw: u32, sh: u32, x: u32, y: u32) -> [f32; 3] {
    let x = x.min(sw - 1);
    let y = y.min(sh - 1);
    let o = ((y * sw + x) * 4) as usize;
    [sub[o], sub[o + 1], sub[o + 2]]
}

#[allow(clippy::too_many_arguments)]
pub fn assemble_cells(
    sub: &[f32],
    sw: u32,
    sh: u32,
    cw: u32,
    chh: u32,
    charset: Charset,
    colors: ColorMode,
    cmap: usize,
    exposure: f32,
) -> Vec<TermCell> {
    let (gx, gy) = charset.grid();
    let mut out = Vec::with_capacity((cw * chh) as usize);
    for cy in 0..chh {
        for cx in 0..cw {
            let base_x = cx * gx;
            let base_y = cy * gy;
            match charset {
                Charset::Half => {
                    let top = rgb_of(sub_at(sub, sw, sh, base_x, base_y), cmap, exposure);
                    let bot = rgb_of(sub_at(sub, sw, sh, base_x, base_y + 1), cmap, exposure);
                    out.push(TermCell {
                        ch: '\u{2580}',
                        fg: cell_color(top, cx * 2, cy * 2, colors),
                        bg: cell_color(bot, cx * 2 + 1, cy * 2, colors),
                    });
                }
                Charset::Quad => {
                    let q = [
                        rgb_of(sub_at(sub, sw, sh, base_x, base_y), cmap, exposure),
                        rgb_of(sub_at(sub, sw, sh, base_x + 1, base_y), cmap, exposure),
                        rgb_of(sub_at(sub, sw, sh, base_x, base_y + 1), cmap, exposure),
                        rgb_of(sub_at(sub, sw, sh, base_x + 1, base_y + 1), cmap, exposure),
                    ];
                    let mut best_mask = 0u8;
                    let mut best_err = f32::INFINITY;
                    let mut best_fg = q[0];
                    let mut best_bg = q[0];
                    for mask in 0..16u8 {
                        let mut fg_acc = [0.0f32; 3];
                        let mut bg_acc = [0.0f32; 3];
                        let (mut nf, mut nb) = (0usize, 0usize);
                        for (k, sub) in q.iter().enumerate() {
                            let on = (mask >> (3 - k)) & 1 == 1;
                            if on {
                                fg_acc[0] += sub[0];
                                fg_acc[1] += sub[1];
                                fg_acc[2] += sub[2];
                                nf += 1;
                            } else {
                                bg_acc[0] += sub[0];
                                bg_acc[1] += sub[1];
                                bg_acc[2] += sub[2];
                                nb += 1;
                            }
                        }
                        if nf == 0 || nb == 0 {
                            continue;
                        }
                        let fg = [
                            fg_acc[0] / nf as f32,
                            fg_acc[1] / nf as f32,
                            fg_acc[2] / nf as f32,
                        ];
                        let bg = [
                            bg_acc[0] / nb as f32,
                            bg_acc[1] / nb as f32,
                            bg_acc[2] / nb as f32,
                        ];
                        let mut err = 0.0;
                        for (k, sub) in q.iter().enumerate() {
                            let tgt = if (mask >> (3 - k)) & 1 == 1 { fg } else { bg };
                            err += sq(sub[0] - tgt[0]) + sq(sub[1] - tgt[1]) + sq(sub[2] - tgt[2]);
                        }
                        if err < best_err {
                            best_err = err;
                            best_mask = mask;
                            best_fg = fg;
                            best_bg = bg;
                        }
                    }
                    let ch = QUAD_GLYPHS[best_mask as usize].1;
                    out.push(TermCell {
                        ch,
                        fg: cell_color(best_fg, cx * 2, cy * 2, colors),
                        bg: cell_color(best_bg, cx * 2 + 1, cy * 2 + 1, colors),
                    });
                }
                Charset::Braille => {
                    let mut acc = [0.0f32; 3];
                    let mut lum_sum = 0.0;
                    let mut lums = [[0.0f32; 2]; 4];
                    for (ry, row) in BRAILLE_BITS.iter().enumerate() {
                        for (rx, _bit) in row.iter().enumerate() {
                            let c = rgb_of(
                                sub_at(sub, sw, sh, base_x + rx as u32, base_y + ry as u32),
                                cmap,
                                exposure,
                            );
                            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                            lum_sum += l;
                            acc[0] += c[0];
                            acc[1] += c[1];
                            acc[2] += c[2];
                            if ry < 4 && rx < 2 {
                                lums[ry][rx] = l;
                            }
                        }
                    }
                    let mean = lum_sum / 8.0;
                    let mut bits = 0u32;
                    for (ry, row) in BRAILLE_BITS.iter().enumerate() {
                        for (rx, bit) in row.iter().enumerate() {
                            if lums[ry][rx] > mean {
                                bits |= bit;
                            }
                        }
                    }
                    out.push(TermCell {
                        ch: char::from_u32(0x2800 + bits).unwrap_or('\u{2800}'),
                        fg: cell_color([acc[0] / 8.0, acc[1] / 8.0, acc[2] / 8.0], cx * 2, cy * 2, colors),
                        bg: Color::Reset,
                    });
                }
            }
        }
    }
    out
}

fn rgb_of(lin: [f32; 3], cmap: usize, exposure: f32) -> [f32; 3] {
    let v = (lin[0] + lin[1] + lin[2]) / 3.0;
    colormap_rgb(tonemap(v, exposure), cmap)
}

fn sq(x: f32) -> f32 {
    x * x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tonemap_is_monotonic_and_bounded() {
        let mut prev = -1.0;
        for k in 0..50 {
            let t = tonemap(k as f32 / 10.0, 1.0);
            assert!(t > prev);
            assert!((0.0..=1.0).contains(&t));
            prev = t;
        }
    }

    #[test]
    fn colormaps_cover_dark_to_bright() {
        let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        for idx in 0..COLORMAPS.len() {
            assert!(lum(colormap_rgb(0.0, idx)) < lum(colormap_rgb(0.5, idx)));
            assert!(lum(colormap_rgb(1.0, idx)) > lum(colormap_rgb(0.5, idx)));
        }
    }

    #[test]
    fn bayer_covers_unit_interval() {
        for y in 0..8u32 {
            for x in 0..8u32 {
                let v = bayer4(x, y);
                assert!((0.0..=1.0).contains(&v));
            }
        }
    }

    #[test]
    fn quantize_prefers_exact_palette_values() {
        let idx = quantize256([0.5, 0.5, 0.5], 0.5);
        assert!((232..=255).contains(&idx));
    }

    #[test]
    fn half_charset_cells_use_block_glyph() {
        let sw = 4u32;
        let sh = 4u32;
        let sub = vec![0.5f32; (sw * sh * 4) as usize];
        let cells = assemble_cells(
            &sub,
            sw,
            sh,
            4,
            2,
            Charset::Half,
            ColorMode::TrueColor,
            0,
            1.0,
        );
        assert_eq!(cells.len(), 8);
        assert!(cells.iter().all(|c| c.ch == '\u{2580}'));
    }
}
