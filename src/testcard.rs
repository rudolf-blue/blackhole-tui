use crate::color::{assemble_cells, bayer4, quantize256, COLORMAPS};
use crate::params::{Charset, ColorMode};
use ratatui::{
    backend::TestBackend,
    style::Color,
    text::{Line, Span},
    widgets::Paragraph,
    Terminal,
};

fn emit(term: &Terminal<TestBackend>) {
    let buf = term.backend().buffer();
    let mut out = String::new();
    let mut cur_fg: Option<Color> = None;
    let mut cur_bg: Option<Color> = None;
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let c = &buf[(x, y)];
            let fg = c.style().fg.unwrap_or(Color::Reset);
            let bg = c.style().bg.unwrap_or(Color::Reset);
            if Some(fg) != cur_fg {
                cur_fg = Some(fg);
                match fg {
                    Color::Rgb(r, g, b) => out.push_str(&format!("\x1b[38;2;{r};{g};{b}m")),
                    Color::Indexed(i) => out.push_str(&format!("\x1b[38;5;{i}m")),
                    _ => out.push_str("\x1b[39m"),
                }
            }
            if Some(bg) != cur_bg {
                cur_bg = Some(bg);
                match bg {
                    Color::Rgb(r, g, b) => out.push_str(&format!("\x1b[48;2;{r};{g};{b}m")),
                    Color::Indexed(i) => out.push_str(&format!("\x1b[48;5;{i}m")),
                    _ => out.push_str("\x1b[49m"),
                }
            }
            out.push_str(c.symbol());
        }
        out.push_str("\x1b[0m\n");
        cur_fg = None;
        cur_bg = None;
    }
    print!("{out}");
}

pub fn run(colors: ColorMode) -> Result<(), String> {
    println!("blackhole-tui test card");
    println!();

    println!("== glyph coverage ==");
    println!("half   : \u{2580}\u{2584}\u{2588} (upper/lower/full block)");
    println!("quad   : \u{2596}\u{2597}\u{2598}\u{2599}\u{259A}\u{259B}\u{259C}\u{259D}\u{259E}\u{259F}");
    println!("braille: \u{2800}\u{28FF}\u{2840}\u{28C0} (U+2800..U+28FF)");
    println!("(missing glyphs render as boxes -> that charset is not supported here)");
    println!();

    for &mode in &[ColorMode::TrueColor, ColorMode::Color256] {
        let name = match mode {
            ColorMode::TrueColor => "truecolour",
            _ => "256-colour cube + greys (Bayer-dithered)",
        };
        println!("== {name} ramp ==");
        let mut term = Terminal::new(TestBackend::new(96, 3)).unwrap();
        term.draw(|f| {
            let area = f.area();
            let mut cells = Vec::new();
            for x in 0..area.width {
                let t = f32::from(x) / f32::from(area.width.saturating_sub(1)).max(1.0);
                let rgb = [
                    t * 1.6 - 0.15,
                    t * t * 1.2 - 0.1,
                    (1.0 - t) * 0.9,
                ];
                let col = crate::color::cell_color(rgb, u32::from(x), 0, mode);
                cells.push(col);
            }
            let lines: Vec<Line> = vec![
                Line::from(
                    cells
                        .iter()
                        .map(|&c| Span::styled("\u{2580}", ratatui::style::Style::new().fg(c)))
                        .collect::<Vec<_>>(),
                ),
                Line::from(""),
                Line::from(format!(
                    "{mode:?}: undithered top row would band; dithered rows below"
                )),
            ];
            f.render_widget(Paragraph::new(lines), area);
        })
        .unwrap();
        emit(&term);
    }

    println!("== dithering comparison (dark gradient, 256 colours) ==");
    println!("undithered:");
    for x in 0..64u32 {
        let v = x as f32 / 63.0 * 0.10;
        let idx = quantize256([v * 0.7, v * 0.8, v], 0.5);
        print!("\x1b[48;5;{idx}m ");
    }
    println!("\x1b[0m");
    println!("Bayer-dithered:");
    for y in 0..2u32 {
        for x in 0..64u32 {
            let v = x as f32 / 63.0 * 0.10;
            let idx = quantize256([v * 0.7, v * 0.8, v], bayer4(x, y));
            print!("\x1b[48;5;{idx}m ");
        }
        println!("\x1b[0m");
    }
    println!();

    for cs in [Charset::Half, Charset::Quad, Charset::Braille] {
        println!("== circle, charset {} (should look round) ==", cs.name());
        let (cw, chh) = (48u16, 24u16);
        let (gx, gy) = cs.grid();
        let sw = u32::from(cw) * gx;
        let sh = u32::from(chh) * gy;
        let mut sub = vec![0.0f32; (sw * sh * 4) as usize];
        for y in 0..sh {
            for x in 0..sw {
                let fx = (x as f32 / sw.max(1) as f32 - 0.5) * 2.0;
                let fy = (y as f32 / sh.max(1) as f32 - 0.5) * 2.0;
                let r = (fx * fx + fy * fy).sqrt();
                let v = ((r - 0.55).abs() < 0.08) as u32 as f32 * 0.9 + (r < 0.35) as u32 as f32 * 0.4;
                let o = ((y * sw + x) * 4) as usize;
                sub[o] = v;
                sub[o + 1] = v;
                sub[o + 2] = v;
            }
        }
        let cells = assemble_cells(
            &sub,
            sw,
            sh,
            u32::from(cw),
            u32::from(chh),
            cs,
            colors,
            0,
            1.0,
        );
        let mut term = Terminal::new(TestBackend::new(cw, chh)).unwrap();
        term.draw(|f| {
            for iy in 0..chh {
                for ix in 0..cw {
                    let c = &cells[(iy * cw + ix) as usize];
                    if let Some(cell) = f.buffer_mut().cell_mut((ix, iy)) {
                        cell.set_char(c.ch).set_fg(c.fg).set_bg(c.bg);
                    }
                }
            }
        })
        .unwrap();
        emit(&term);
    }
    println!();
    println!(
        "colour maps available via --colormap: {}",
        COLORMAPS.join(", ")
    );
    Ok(())
}
