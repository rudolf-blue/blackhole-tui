use argh::FromArgs;
use blackhole::{
    color::{assemble_cells, COLORMAPS},
    engine::Engine,
    params::{Charset, ColorMode, Params},
    scenes::{scene_index, SCENES},
    tui::{draw, App},
};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

#[derive(FromArgs)]
/// Capture a real TUI frame through the draw() path into an SVG file.
struct Args {
    /// scene to capture
    #[argh(option)]
    scene: Option<String>,
    /// charset for the capture
    #[argh(option, default = "String::from(\"half\")")]
    charset: String,
    /// colour map override
    #[argh(option)]
    colormap: Option<String>,
    /// colours mode
    #[argh(option, default = "String::from(\"truecolor\")")]
    colors: String,
    /// terminal columns
    #[argh(option, default = "160")]
    cols: u16,
    /// terminal rows
    #[argh(option, default = "48")]
    rows: u16,
    /// camera elevation override (degrees)
    #[argh(option)]
    inclination: Option<f32>,
    /// output file
    #[argh(positional)]
    out: String,
}

fn css_color(c: ratatui::style::Color) -> Option<String> {
    use ratatui::style::Color::*;
    match c {
        Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        Indexed(i) => {
            // approximate xterm palette for the rare indexed cell
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            if (16..232).contains(&i) {
                let k = i - 16;
                let r = LEVELS[(k / 36) as usize];
                let g = LEVELS[((k % 36) / 6) as usize];
                let b = LEVELS[(k % 6) as usize];
                Some(format!("#{r:02x}{g:02x}{b:02x}"))
            } else if (232..=255).contains(&i) {
                let v = 8 + 10 * (i - 232);
                Some(format!("#{v:02x}{v:02x}{v:02x}"))
            } else {
                None
            }
        }
        Reset => None,
        _ => None,
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn main() {
    let args: Args = argh::from_env();
    std::process::exit(run(args));
}

fn run(args: Args) -> i32 {
    let mut params = Params {
        field_w: 320,
        field_h: 180,
        supersample: 1,
        ..Params::default()
    };
    if let Some(s) = &args.scene {
        match scene_index(s) {
            Some(i) => params.apply_scene(i),
            None => {
                eprintln!(
                    "unknown scene {s}; available: {}",
                    SCENES.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
                );
                return 2;
            }
        }
    }
    if let Some(cm) = &args.colormap {
        if let Some(i) = COLORMAPS.iter().position(|n| *n == cm.as_str()) {
            params.colormap = i;
        }
    }
    let charset = match args.charset.as_str() {
        "quad" => Charset::Quad,
        "braille" => Charset::Braille,
        _ => Charset::Half,
    };
    params.charset = charset;
    let colors_mode = match args.colors.as_str() {
        "256" => ColorMode::Color256,
        _ => ColorMode::TrueColor,
    };
    if let Some(el) = args.inclination {
        params.elev_deg = el;
    }

    let engine = match Engine::new(params.field_w, params.field_h, 8, 8) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("FATAL: {e}");
            return 2;
        }
    };
    let mut app = App::new(params.clone(), blackhole::params::ResPreset::Default);
    app.steps = 42;

    let field_w = (u32::from(args.cols).saturating_sub(48)).max(10);
    let field_h = u32::from(args.rows).max(6);
    let (gx, gy) = charset.grid();
    let mut eng = engine;
    eng.resize_sub(field_w * gx, field_h * gy);
    let (fw, fh) =
        blackhole::params::ResPreset::Default.field_dims(field_w, field_h, field_w * gx, field_h * gy);
    eng.resize_field(fw, fh);
    eng.render_frame(&params, 0.0);
    let sub = eng.read_sub();
    let (_, _, sw, sh) = eng.dims();
    app.cells = assemble_cells(
        &sub,
        sw,
        sh,
        field_w,
        field_h,
        charset,
        colors_mode,
        params.colormap,
        params.exposure,
    );
    app.cell_w = field_w;
    app.cell_h = field_h;

    let cols = args.cols;
    let rows = args.rows;
    let mut term = Terminal::new(TestBackend::new(cols, rows)).unwrap();
    let info = eng.info.clone();
    term.draw(|f| draw(f, &app, &info, eng.readback_path(), charset, colors_mode))
        .unwrap();

    let buf = term.backend().buffer().clone();
    let cw = 7.5f32;
    let chh = 15.0f32;
    let mut svg = String::new();
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" font-family=\"DejaVu Sans Mono, Menlo, Consolas, monospace\">\n",
        f32::from(cols) * cw,
        f32::from(rows) * chh,
        f32::from(cols) * cw,
        f32::from(rows) * chh
    ));
    svg.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#000000\"/>\n");
    let mut n_colors = std::collections::BTreeSet::new();
    for y in 0..rows {
        for x in 0..cols {
            let c = &buf[(x, y)];
            let bg = css_color(c.bg);
            let fg = css_color(c.fg);
            let px = f32::from(x) * cw;
            let py = f32::from(y) * chh;
            if let Some(bg) = bg.as_ref() {
                if c.bg != ratatui::style::Color::Reset || c.symbol() != " " {
                    svg.push_str(&format!(
                        "<rect x=\"{px}\" y=\"{py}\" width=\"{cw}\" height=\"{chh}\" fill=\"{bg}\"/>\n"
                    ));
                    n_colors.insert(bg.clone());
                }
            }
            let sym = c.symbol();
            if sym != " " && sym != "\u{2800}" {
                let fg = fg.clone().unwrap_or_else(|| "#c0c0c0".to_string());
                n_colors.insert(fg.clone());
                svg.push_str(&format!(
                    "<text x=\"{px}\" y=\"{}\" fill=\"{fg}\" font-size=\"{chh}\">{}</text>\n",
                    py + chh * 0.82,
                    xml_escape(sym)
                ));
            }
        }
    }
    svg.push_str("</svg>\n");
    if let Err(e) = std::fs::write(&args.out, svg) {
        eprintln!("write failed: {e}");
        return 1;
    }
    println!(
        "wrote {} ({}x{}, {} distinct colours)",
        args.out,
        cols,
        rows,
        n_colors.len()
    );
    0
}
