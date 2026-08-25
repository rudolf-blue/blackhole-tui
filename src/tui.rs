use crate::color::{assemble_cells, TermCell};
use crate::engine::Engine;
use crate::params::{load_state, save_state, Charset, ColorMode, Params, EDITABLE};
use crate::scenes::SCENES;
use rand::{Rng, SeedableRng};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Color as RColor, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Sparkline},
    Frame, Terminal,
};
use std::io::Stdout;

pub type TuiTerminal = Terminal<CrosstermBackend<Stdout>>;

pub struct App {
    pub params: Params,
    pub cells: Vec<TermCell>,
    pub cell_w: u32,
    pub cell_h: u32,
    pub hist: Vec<u64>,
    pub steps: u64,
    pub fps: f64,
    pub sps: f64,
    pub selected_param: Option<usize>,
    pub msg: String,
    pub snapshot: Option<Params>,
    pub rng: rand::rngs::StdRng,
    pub time: f32,
    pub preset_name: &'static str,
    pub gpu_ms: Option<f32>,
    pub steps_cap: Option<u32>,
}

impl App {
    pub fn new(params: Params, preset_name: &'static str) -> Self {
        let rng = rand::rngs::StdRng::seed_from_u64(params.seed);
        App {
            params,
            cells: Vec::new(),
            cell_w: 0,
            cell_h: 0,
            hist: Vec::new(),
            steps: 0,
            fps: 0.0,
            sps: 0.0,
            selected_param: None,
            msg: String::new(),
            snapshot: None,
            rng,
            time: 0.0,
            preset_name,
            gpu_ms: None,
            steps_cap: None,
        }
    }

    pub fn randomize(&mut self) {
        self.snapshot = Some(self.params.clone());
        let p = &mut self.params;
        let r = &mut self.rng;
        p.elev_deg = r.gen_range(5.0..40.0);
        p.cam_dist = r.gen_range(20.0..70.0);
        p.fov_deg = r.gen_range(8.0..40.0);
        p.r_in = 6.0;
        p.r_out = r.gen_range(12.0..30.0);
        p.noise_amp = r.gen_range(0.05..0.35);
        p.exposure = r.gen_range(0.8..2.2);
        p.colormap = r.gen_range(0..crate::color::COLORMAPS.len());
        p.disk_on = true;
        p.lensing_on = true;
        p.beaming_on = true;
        p.scene = usize::MAX;
        self.msg = "randomised (x restores last good state)".into();
    }

    pub fn restore(&mut self) {
        if let Some(s) = self.snapshot.take() {
            self.params = s;
            self.msg = "restored last good state".into();
        } else {
            self.msg = "no snapshot to restore".into();
        }
    }

    pub fn save(&mut self) {
        let path = std::path::Path::new("state.bhs");
        match save_state(&self.params, path) {
            Ok(()) => self.msg = format!("saved {}", path.display()),
            Err(e) => self.msg = format!("save failed: {e}"),
        }
    }

    pub fn load(&mut self) {
        let path = std::path::Path::new("state.bhs");
        match load_state(&mut self.params, path) {
            Ok(()) => self.msg = format!("loaded {}", path.display()),
            Err(e) => self.msg = format!("load failed: {e}"),
        }
    }
}

fn onoff(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "OFF"
    }
}

fn color_name(m: ColorMode) -> &'static str {
    match m {
        ColorMode::Auto => "auto",
        ColorMode::TrueColor => "truecolor",
        ColorMode::Color256 => "256",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    f: &mut Frame,
    app: &App,
    info: &crate::engine::GpuInfo,
    readback: &str,
    charset: Charset,
    colors_mode: ColorMode,
) {
    let area = f.area();
    let [field_a, hud_a] =
        Layout::horizontal([Constraint::Min(20), Constraint::Length(48)]).areas(area);

    if !app.cells.is_empty() && app.cell_w > 0 {
        let h = app.cell_h.min(u32::from(field_a.height));
        let w = app.cell_w.min(u32::from(field_a.width));
        for iy in 0..h {
            for ix in 0..w {
                let c = &app.cells[(iy * app.cell_w + ix) as usize];
                if let Some(cell) = f
                    .buffer_mut()
                    .cell_mut((field_a.x + ix as u16, field_a.y + iy as u16))
                {
                    cell.set_char(c.ch).set_fg(c.fg).set_bg(c.bg);
                }
            }
        }
    } else {
        f.render_widget(Block::bordered().title(" blackhole-tui "), field_a);
    }

    let p = &app.params;
    let (scene, hint) = if p.scene < SCENES.len() {
        (
            format!("{} | {}", SCENES[p.scene].name, SCENES[p.scene].desc),
            SCENES[p.scene].hint.to_string(),
        )
    } else {
        ("custom state".to_string(), String::new())
    };
    let sel = match app.selected_param {
        Some(i) => format!("[{}] {} = {:.3}", i + 1, EDITABLE[i], p.get_editable(i)),
        None => "(Tab selects parameter; +/- adjusts it)".to_string(),
    };
    let info_lines = vec![
        Line::from(vec![Span::styled(
            "BLACKHOLE-TUI",
            Style::default().add_modifier(Modifier::BOLD),
        )]),
        Line::from(format!("adapter: {} ({})", info.adapter_name, info.backend)),
        Line::from(format!(
            "device : {} | uma {}",
            info.device_type,
            if info.uma { "yes" } else { "no" }
        )),
        Line::from(format!(
            "{} | {} | gpu {}",
            readback,
            app.preset_name,
            app.gpu_ms.map_or_else(|| "n/a".to_string(), |v| format!("{v:.2} ms")),
        )),
        Line::from(format!(
            "fps {:.1} | steps/s {:.1} | steps {}",
            app.fps, app.sps, app.steps
        )),
        Line::from(Span::styled(
            format!("scene  : {scene}"),
            Style::default().fg(RColor::Yellow),
        )),
        Line::from(Span::styled(hint, Style::default().fg(RColor::DarkGray))),
        Line::from(""),
        Line::from(format!(
            "dist {:.1} fov {:.1} elev {:.1}",
            p.cam_dist, p.fov_deg, p.elev_deg
        )),
        Line::from(format!(
            "disk {:.1}-{:.1} noise {:.2}",
            p.r_in, p.r_out, p.noise_amp
        )),
        Line::from(format!(
            "disk {} lens {} beam {} stars {}",
            onoff(p.disk_on),
            onoff(p.lensing_on),
            onoff(p.beaming_on),
            onoff(p.stars_on)
        )),
        Line::from(format!(
            "cmap {} glyph {} col {} orbit {:.2}",
            crate::color::COLORMAPS[p.colormap % crate::color::COLORMAPS.len()],
            charset.name(),
            color_name(colors_mode),
            p.orbit_rate
        )),
        Line::from(Span::styled(sel, Style::default().fg(RColor::Cyan))),
    ];
    let [top_a, spark_a, msg_a, help_a] = Layout::vertical([
        Constraint::Length(info_lines.len() as u16),
        Constraint::Length(5),
        Constraint::Length(1),
        Constraint::Min(4),
    ])
    .areas(hud_a);
    let inner_top = Rect {
        x: hud_a.x + 1,
        width: hud_a.width.saturating_sub(2),
        ..top_a
    };
    f.render_widget(Paragraph::new(info_lines), inner_top);
    let spark = Sparkline::default()
        .data(&app.hist)
        .style(Style::default().fg(RColor::Green));
    f.render_widget(spark, spark_a);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            app.msg.clone(),
            Style::default().fg(RColor::Magenta),
        ))),
        msg_a,
    );
    let help = Paragraph::new(vec![
        Line::from("p pause  space step  ,/. speed  r reset"),
        Line::from("arrows orbit  +/- dist  i/k elev  m scene"),
        Line::from("d disk l lens b beam c cmap s ss v res g glyph"),
        Line::from("[ ] rin { } rout  Tab param  n rand x undo"),
        Line::from("S save L load  mouse drag/wheel  q esc quit"),
    ]);
    f.render_widget(help, help_a);
}

pub fn mean_brightness(cells_hist_last: Option<u64>) -> f64 {
    cells_hist_last.unwrap_or(0) as f64 / 10000.0
}

pub fn run(mut engine: Engine, mut app: App, colors_mode: ColorMode) -> Result<(), String> {
    crossterm::terminal::enable_raw_mode().map_err(|e| e.to_string())?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(
        stdout,
        crossterm::terminal::EnterAlternateScreen,
        crossterm::event::EnableMouseCapture
    )
    .map_err(|e| e.to_string())?;
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = crossterm::terminal::disable_raw_mode();
        let _ = crossterm::execute!(
            std::io::stdout(),
            crossterm::terminal::LeaveAlternateScreen,
            crossterm::event::DisableMouseCapture
        );
        default_hook(info);
    }));

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(|e| e.to_string())?;
    let out = run_loop(&mut terminal, &mut engine, &mut app, colors_mode);

    let _ = crossterm::execute!(
        std::io::stdout(),
        crossterm::event::DisableMouseCapture,
        crossterm::terminal::LeaveAlternateScreen
    );
    let _ = crossterm::terminal::disable_raw_mode();
    out
}

fn run_loop(
    terminal: &mut TuiTerminal,
    engine: &mut Engine,
    app: &mut App,
    colors_mode: ColorMode,
) -> Result<(), String> {
    use crossterm::event::{
        poll, read, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    };
    let mut last_draw = std::time::Instant::now();
    let mut frames = 0u64;
    let mut window = last_draw;
    let mut frames_window = 0u64;
    loop {
        let size = terminal.size().map_err(|e| e.to_string())?;
        let (gx, gy) = app.params.charset.grid();
        let want_w = u32::from(size.width.saturating_sub(48)).max(10);
        let want_h = u32::from(size.height).max(6);
        engine.resize_sub(want_w * gx, want_h * gy);

        engine.render_frame(&app.params, app.time);
        app.gpu_ms = engine.last_gpu_ms();
        let sub = engine.read_sub();
        let (_, _, sw, sh) = engine.dims();
        let cw = want_w;
        let ch = want_h;
        app.cells = assemble_cells(
            &sub,
            sw,
            sh,
            cw,
            ch,
            app.params.charset,
            colors_mode,
            app.params.colormap % crate::color::COLORMAPS.len(),
            app.params.exposure,
        );
        app.cell_w = cw;
        app.cell_h = ch;

        let mean: f32 =
            sub.as_chunks::<4>().0.iter().map(|c| c[0]).sum::<f32>() / (sub.len() / 4).max(1) as f32;
        app.hist.push((mean * 10000.0) as u64);
        if app.hist.len() > 200 {
            app.hist.remove(0);
        }

        app.steps += 1;
        if app.steps_cap.is_some_and(|c| app.steps >= u64::from(c)) {
            return Ok(());
        }
        frames += 1;
        frames_window += 1;
        if !app.params.paused {
            app.time += 0.06;
            app.params.azim_deg += app.params.orbit_rate;
        }

        let now = std::time::Instant::now();
        let dt = now.duration_since(last_draw).as_secs_f64();
        if dt > 0.25 {
            app.fps = frames as f64 / dt;
            app.sps = app.fps;
            frames = 0;
            last_draw = now;
        }
        if now.duration_since(window).as_secs_f64() >= 1.0 {
            window = now;
            app.sps = frames_window as f64;
            frames_window = 0;
        }

        terminal
            .draw(|f| draw(f, app, &engine.info, engine.readback_path(), app.params.charset, colors_mode))
            .map_err(|e| e.to_string())?;

        while poll(std::time::Duration::from_millis(4)).unwrap_or(false) {
            match read().map_err(|e| e.to_string())? {
                Event::Key(k) => {
                    if k.kind == KeyEventKind::Press {
                        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
                        match k.code {
                            KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                            KeyCode::Char('c') if ctrl => return Ok(()),
                            KeyCode::Char('p') => app.params.paused = !app.params.paused,
                            KeyCode::Char(' ') => {
                                app.params.paused = true;
                                app.time += 0.06;
                                app.params.azim_deg += app.params.orbit_rate;
                            }
                            KeyCode::Char(',') => {
                                app.params.orbit_rate /= 2.0;
                            }
                            KeyCode::Char('.') => {
                                app.params.orbit_rate *= 2.0;
                            }
                            KeyCode::Char('r') => {
                                let seed = app.params.seed;
                                let cs = app.params.charset;
                                app.params.apply_scene(app.params.scene.min(SCENES.len() - 1));
                                app.params.seed = seed;
                                app.params.charset = cs;
                                app.msg = "scene reset".into();
                            }
                            KeyCode::Left => app.params.azim_deg -= 3.0,
                            KeyCode::Right => app.params.azim_deg += 3.0,
                            KeyCode::Up => app.params.elev_deg = (app.params.elev_deg + 3.0).min(89.0),
                            KeyCode::Down => {
                                app.params.elev_deg = (app.params.elev_deg - 3.0).max(-89.0)
                            }
                            KeyCode::Char('+') | KeyCode::Char('=') => match app.selected_param {
                                Some(i) => app.params.adjust_editable(i, 1.0),
                                None => app.params.cam_dist = (app.params.cam_dist * 0.9).max(3.5),
                            },
                            KeyCode::Char('-') | KeyCode::Char('_') => match app.selected_param {
                                Some(i) => app.params.adjust_editable(i, -1.0),
                                None => app.params.cam_dist = (app.params.cam_dist * 1.1).min(200.0),
                            },
                            KeyCode::Char('i') => {
                                app.params.elev_deg = (app.params.elev_deg + 3.0).min(89.0)
                            }
                            KeyCode::Char('k') => {
                                app.params.elev_deg = (app.params.elev_deg - 3.0).max(-89.0)
                            }
                            KeyCode::Char('d') => app.params.disk_on = !app.params.disk_on,
                            KeyCode::Char('l') => app.params.lensing_on = !app.params.lensing_on,
                            KeyCode::Char('b') => app.params.beaming_on = !app.params.beaming_on,
                            KeyCode::Tab => {
                                app.selected_param = match app.selected_param {
                                    None => Some(0),
                                    Some(i) if i + 1 < EDITABLE.len() => Some(i + 1),
                                    _ => None,
                                };
                            }
                            KeyCode::Char('n') => app.randomize(),
                            KeyCode::Char('x') => app.restore(),
                            KeyCode::Char('s') => {
                                app.params.supersample =
                                    app.params.supersample % 3 + 1;
                                app.msg = format!("supersample {}", app.params.supersample);
                            }
                            KeyCode::Char('v') => {
                                let next = match engine.info.preset {
                                    crate::params::ResPreset::Fast => {
                                        crate::params::ResPreset::Default
                                    }
                                    crate::params::ResPreset::Default => {
                                        crate::params::ResPreset::High
                                    }
                                    crate::params::ResPreset::High => crate::params::ResPreset::Fast,
                                };
                                let (w, h, _) = next.dims();
                                engine.resize_field(w, h);
                                app.params.field_w = w;
                                app.params.field_h = h;
                                app.msg = format!("resolution preset {}", next.name());
                            }
                            KeyCode::Char('g') => {
                                app.params.charset = app.params.charset.next();
                                app.msg = format!("charset {}", app.params.charset.name());
                            }
                            KeyCode::Char('c') => {
                                app.params.colormap =
                                    (app.params.colormap + 1) % crate::color::COLORMAPS.len();
                            }
                            KeyCode::Char('m') => {
                                let idx = if app.params.scene == usize::MAX {
                                    0
                                } else {
                                    (app.params.scene + 1) % SCENES.len()
                                };
                                let keep_seed = app.params.seed;
                                let cs = app.params.charset;
                                let cmap = app.params.colormap;
                                app.params.apply_scene(idx);
                                app.params.seed = keep_seed;
                                app.params.charset = cs;
                                app.params.colormap = cmap;
                                app.msg = format!("scene {}", SCENES[idx].name);
                            }
                            KeyCode::Char('[') => {
                                app.params.r_in = (app.params.r_in - 0.5).max(2.5);
                            }
                            KeyCode::Char(']') => {
                                app.params.r_in = (app.params.r_in + 0.5).min(app.params.r_out - 0.5);
                            }
                            KeyCode::Char('{') => {
                                app.params.r_out = (app.params.r_out - 0.5).max(app.params.r_in + 0.5);
                            }
                            KeyCode::Char('}') => {
                                app.params.r_out = (app.params.r_out + 0.5).min(60.0);
                            }
                            KeyCode::Char('S') => app.save(),
                            KeyCode::Char('L') => app.load(),
                            _ => {}
                        }
                    }
                }
                Event::Mouse(m) => match m.kind {
                    MouseEventKind::Drag(MouseButton::Left) => {
                        app.params.azim_deg += m.column as f32 * 0.15;
                        app.params.elev_deg = (app.params.elev_deg - m.row as f32 * 0.15).clamp(-89.0, 89.0);
                    }
                    MouseEventKind::ScrollUp => {
                        app.params.cam_dist = (app.params.cam_dist * 0.92).max(3.5);
                    }
                    MouseEventKind::ScrollDown => {
                        app.params.cam_dist = (app.params.cam_dist * 1.08).min(200.0);
                    }
                    _ => {}
                },
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
    }
}
