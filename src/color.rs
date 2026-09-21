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

fn oklab_of(rgb: [f32; 3]) -> [f32; 3] {
    let lin = |c: f32| {
        let c = c / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (lin(rgb[0]), lin(rgb[1]), lin(rgb[2]));
    let l = (0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn palette256_rgb(i: u8) -> [u8; 3] {
    if (16..232).contains(&i) {
        let k = usize::from(i - 16);
        [cube_level(k / 36), cube_level((k % 36) / 6), cube_level(k % 6)]
    } else {
        let v = 8 + 10 * (i.saturating_sub(232));
        [v, v, v]
    }
}

fn palette_oklab() -> &'static [[f32; 3]; 240] {
    static TABLE: std::sync::OnceLock<[[f32; 3]; 240]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [[0.0f32; 3]; 240];
        for (k, slot) in t.iter_mut().enumerate() {
            let c = palette256_rgb(16 + k as u8);
            *slot = oklab_of([f32::from(c[0]), f32::from(c[1]), f32::from(c[2])]);
        }
        t
    })
}

const PARTNER_CHROMA_PENALTY: f32 = 0.5;

fn nearest_palette(lab: [f32; 3], exclude: Option<u8>) -> u8 {
    let anchor = exclude.map(|i| palette_oklab()[usize::from(i - 16)]);
    let mut best = 16u8;
    let mut best_d = f32::INFINITY;
    for (k, p) in palette_oklab().iter().enumerate() {
        let idx = 16 + k as u8;
        if Some(idx) == exclude {
            continue;
        }
        let mut d = sq(lab[0] - p[0]) + sq(lab[1] - p[1]) + sq(lab[2] - p[2]);
        if let Some(a) = anchor {
            d += PARTNER_CHROMA_PENALTY * (sq(p[1] - a[1]) + sq(p[2] - a[2]));
        }
        if d < best_d {
            best_d = d;
            best = idx;
        }
    }
    best
}

pub fn quantize256(rgb: [f32; 3], bayer: f32) -> u8 {
    let bin = |v: f32| ((v * 255.0).clamp(0.0, 255.0) as usize) >> 3;
    let (a, b, frac) = quantize_lut()[(bin(rgb[0]) << 10) | (bin(rgb[1]) << 5) | bin(rgb[2])];
    if bayer < f32::from(frac) / 255.0 { b } else { a }
}

fn quantize_lut() -> &'static [(u8, u8, u8)] {
    static LUT: std::sync::OnceLock<Vec<(u8, u8, u8)>> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        (0..32768usize)
            .map(|i| {
                let c = |k: usize| ((((i >> k) & 31) * 8 + 4) as f32) / 255.0;
                let (a, b, frac) = quantize_pair([c(10), c(5), c(0)]);
                (a, b, (frac * 255.0).round() as u8)
            })
            .collect()
    })
}

pub fn quantize_pair(rgb: [f32; 3]) -> (u8, u8, f32) {
    let target = oklab_of([
        (rgb[0] * 255.0).clamp(0.0, 255.0),
        (rgb[1] * 255.0).clamp(0.0, 255.0),
        (rgb[2] * 255.0).clamp(0.0, 255.0),
    ]);
    let a = nearest_palette(target, None);
    let la = palette_oklab()[usize::from(a - 16)];
    let mirrored = [
        2.0 * target[0] - la[0],
        2.0 * target[1] - la[1],
        2.0 * target[2] - la[2],
    ];
    let b = nearest_palette(mirrored, Some(a));
    let lb = palette_oklab()[usize::from(b - 16)];
    let ab = [lb[0] - la[0], lb[1] - la[1], lb[2] - la[2]];
    let len2 = sq(ab[0]) + sq(ab[1]) + sq(ab[2]);
    if len2 <= 1e-12 {
        return (a, a, 0.0);
    }
    let at = [target[0] - la[0], target[1] - la[1], target[2] - la[2]];
    let frac = ((at[0] * ab[0] + at[1] * ab[1] + at[2] * ab[2]) / len2).clamp(0.0, 1.0);
    (a, b, frac)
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
    [0x01, 0x08],
    [0x02, 0x10],
    [0x04, 0x20],
    [0x40, 0x80],
];

const BRAILLE_FULL_AT: f32 = 0.9;
const BRAILLE_DOT_GAMMA: f32 = 0.75;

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
    let mut out = Vec::new();
    assemble_cells_into(&mut out, sub, sw, sh, cw, chh, charset, colors, cmap, exposure);
    out
}

#[allow(clippy::too_many_arguments)]
pub fn assemble_cells_into(
    out: &mut Vec<TermCell>,
    sub: &[f32],
    sw: u32,
    sh: u32,
    cw: u32,
    chh: u32,
    charset: Charset,
    colors: ColorMode,
    cmap: usize,
    exposure: f32,
) {
    let (gx, gy) = charset.grid();
    out.clear();
    out.reserve((cw * chh) as usize);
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
                        fg: cell_color(top, cy * 2, cx, colors),
                        bg: cell_color(bot, cy * 2 + 1, cx, colors),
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
                    // one dither offset per cell so flat regions do not checker
                    out.push(TermCell {
                        ch,
                        fg: cell_color(best_fg, cx, cy, colors),
                        bg: cell_color(best_bg, cx, cy, colors),
                    });
                }
                Charset::Braille => {
                    let mut lit_acc = [0.0f32; 3];
                    let mut lit_n = 0u32;
                    let mut bits = 0u32;
                    for (ry, row) in BRAILLE_BITS.iter().enumerate() {
                        for (rx, bit) in row.iter().enumerate() {
                            let sx = base_x + rx as u32;
                            let sy = base_y + ry as u32;
                            let c = rgb_of(sub_at(sub, sw, sh, sx, sy), cmap, exposure);
                            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                            if l >= bayer4(sx, sy) * BRAILLE_FULL_AT {
                                bits |= bit;
                                lit_acc[0] += c[0];
                                lit_acc[1] += c[1];
                                lit_acc[2] += c[2];
                                lit_n += 1;
                            }
                        }
                    }
                    let fg = if lit_n == 0 {
                        Color::Reset
                    } else {
                        let n = lit_n as f32;
                        // lift sparse dots so they keep their hue
                        let lift = |v: f32| (v / n).powf(BRAILLE_DOT_GAMMA);
                        cell_color([lift(lit_acc[0]), lift(lit_acc[1]), lift(lit_acc[2])], cx, cy, colors)
                    };
                    out.push(TermCell {
                        ch: char::from_u32(0x2800 + bits).unwrap_or('\u{2800}'),
                        fg,
                        bg: Color::Reset,
                    });
                }
            }
        }
    }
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

    fn uniform_field(sw: u32, sh: u32, v: f32) -> Vec<f32> {
        vec![v; (sw * sh * 4) as usize]
    }

    fn idx(c: Color) -> u8 {
        match c {
            Color::Indexed(i) => i,
            other => panic!("expected an indexed colour, got {other:?}"),
        }
    }

    #[test]
    fn half_charset_dither_is_unbiased_between_top_and_bottom() {
        let (sw, sh) = (8u32, 8u32);
        let sub = uniform_field(sw, sh, 0.12);
        let cells = assemble_cells(&sub, sw, sh, 8, 4, Charset::Half, ColorMode::Color256, 0, 1.0);
        let top: Vec<u8> = cells.iter().map(|c| idx(c.fg)).collect();
        let bot: Vec<u8> = cells.iter().map(|c| idx(c.bg)).collect();
        let mean = |v: &[u8]| v.iter().map(|&i| f64::from(i)).sum::<f64>() / v.len() as f64;
        let (mt, mb) = (mean(&top), mean(&bot));
        assert!((mt - mb).abs() < 0.2, "top/bottom dither bias: {mt:.2} vs {mb:.2}\n{top:?}\n{bot:?}");
        let distinct = |v: &[u8]| { let mut v = v.to_vec(); v.sort_unstable(); v.dedup(); v.len() };
        assert!(distinct(&top) > 1 && distinct(&bot) > 1, "no dithering at all");
    }

    #[test]
    fn braille_uniform_black_is_blank_and_uniform_bright_is_full() {
        let (sw, sh) = (2u32, 4u32);
        let dark = assemble_cells(&uniform_field(sw, sh, 0.0), sw, sh, 1, 1, Charset::Braille, ColorMode::TrueColor, 3, 1.0);
        assert_eq!(dark[0].ch, '\u{2800}');
        let bright = assemble_cells(&uniform_field(sw, sh, 8.0), sw, sh, 1, 1, Charset::Braille, ColorMode::TrueColor, 3, 1.0);
        assert_eq!(bright[0].ch, '\u{28FF}', "a saturated white cell must light all eight dots");
    }

    #[test]
    fn braille_dot_count_tracks_brightness() {
        let (sw, sh) = (2u32, 4u32);
        let mut last = 0u32;
        for step in 0..=20 {
            let v = step as f32 * 0.15;
            let c = assemble_cells(&uniform_field(sw, sh, v), sw, sh, 1, 1, Charset::Braille, ColorMode::TrueColor, 3, 1.0);
            let n = (c[0].ch as u32 - 0x2800).count_ones();
            assert!(n >= last, "dot count fell from {last} to {n} at v={v}");
            last = n;
        }
        assert_eq!(last, 8);
    }

    #[test]
    fn braille_dots_sit_where_the_subpixels_are() {
        let (sw, sh) = (2u32, 4u32);
        let expect: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
        for y in 0..4u32 {
            for x in 0..2u32 {
                let mut sub = uniform_field(sw, sh, 0.0);
                let o = ((y * sw + x) * 4) as usize;
                sub[o] = 8.0;
                sub[o + 1] = 8.0;
                sub[o + 2] = 8.0;
                let c = assemble_cells(&sub, sw, sh, 1, 1, Charset::Braille, ColorMode::TrueColor, 3, 1.0);
                assert_eq!(c[0].ch as u32 - 0x2800, expect[y as usize][x as usize], "subpixel ({x},{y})");
            }
        }
    }

    #[test]
    fn dark_purple_dithers_to_its_true_average() {
        let target = [54.0f32, 20.0, 91.0];
        let mut acc = [0.0f32; 3];
        for y in 0..4 {
            for x in 0..4 {
                let i = quantize256([target[0] / 255.0, target[1] / 255.0, target[2] / 255.0], bayer4(x, y));
                let c = palette256_rgb(i);
                acc[0] += f32::from(c[0]);
                acc[1] += f32::from(c[1]);
                acc[2] += f32::from(c[2]);
            }
        }
        let mean = [acc[0] / 16.0, acc[1] / 16.0, acc[2] / 16.0];
        for k in 0..3 {
            assert!((mean[k] - target[k]).abs() < 24.0, "channel {k}: mean {mean:?} vs {target:?}");
        }
    }

    #[test]
    fn lut_matches_the_exact_search_at_bin_centres() {
        for &(r, g, b) in &[(4u8, 4u8, 4u8), (52, 20, 92), (132, 132, 132), (252, 244, 180), (4, 4, 92)] {
            let rgb = [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0];
            let (a, bb, frac) = quantize_pair(rgb);
            assert_eq!(quantize256(rgb, 1.0), a, "bayer 1.0 must give the near entry for {rgb:?}");
            assert_eq!(quantize256(rgb, 0.0), if frac > 0.0 { bb } else { a }, "bayer 0.0 must give the far entry for {rgb:?}");
        }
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
