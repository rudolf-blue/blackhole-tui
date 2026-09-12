use crate::color::{assemble_cells_into, TermCell};
use crate::engine::Engine;
use crate::params::{load_state, save_state, Charset, ColorMode, Params, EDITABLE, ResPreset};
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
    pub preset: ResPreset,
    pub gpu_ms: Option<f32>,
    pub steps_cap: Option<u32>,
    pub input_log: Option<std::fs::File>,
}

impl App {
    pub fn new(params: Params, preset: ResPreset) -> Self {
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
            preset,
            gpu_ms: None,
            steps_cap: None,
            input_log: None,
        }
    }

    pub fn advance(&mut self) {
        if !self.params.paused {
            self.time += crate::params::TIME_STEP;
            self.params.azim_deg += self.params.orbit_rate;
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
            app.preset.name(),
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
    use crossterm::event::{poll, read, Event, KeyCode, KeyEventKind, KeyModifiers};
    let mut last_draw = std::time::Instant::now();
    let mut frames = 0u64;
    let mut window = last_draw;
    let mut frames_window = 0u64;
    let mut mouse = MouseState::default();
    let mut sub: Vec<f32> = Vec::new();
    loop {
        let size = terminal.size().map_err(|e| e.to_string())?;
        let (gx, gy) = app.params.charset.grid();
        let want_w = u32::from(size.width.saturating_sub(48)).max(10);
        let want_h = u32::from(size.height).max(6);
        engine.resize_sub(want_w * gx, want_h * gy);
        let (fw, fh) = app.preset.field_dims(want_w, want_h, want_w * gx, want_h * gy);
        engine.resize_field(fw, fh);

        engine.render_frame(&app.params, app.time);
        app.gpu_ms = engine.last_gpu_ms();
        engine.read_sub_into(&mut sub);
        let (_, _, sw, sh) = engine.dims();
        let cw = want_w;
        let ch = want_h;
        assemble_cells_into(
            &mut app.cells,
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
        app.advance();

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
            let ev = read().map_err(|e| e.to_string())?;
            if let Some(log) = app.input_log.as_mut() {
                use std::io::Write;
                let _ = writeln!(log, "{ev:?}");
            }
            match ev {
                Event::Key(k) => {
                    if k.kind == KeyEventKind::Press {
                        use crate::input::Action;
                        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
                        let a = match k.code {
                            KeyCode::Char('q') | KeyCode::Esc => Some(Action::Quit),
                            KeyCode::Char('c') if ctrl => Some(Action::Quit),
                            KeyCode::Char('p') => Some(Action::TogglePause),
                            KeyCode::Char(' ') => Some(Action::SingleStep),
                            KeyCode::Char(',') => Some(Action::SpeedHalve),
                            KeyCode::Char('.') => Some(Action::SpeedDouble),
                            KeyCode::Char('r') => Some(Action::ResetScene),
                            KeyCode::Char('m') => Some(Action::CycleScene),
                            KeyCode::Left => Some(Action::Orbit(-3.0, 0.0)),
                            KeyCode::Right => Some(Action::Orbit(3.0, 0.0)),
                            KeyCode::Up => Some(Action::Orbit(0.0, 3.0)),
                            KeyCode::Down => Some(Action::Orbit(0.0, -3.0)),
                            KeyCode::Char('i') => Some(Action::Elevate(3.0)),
                            KeyCode::Char('k') => Some(Action::Elevate(-3.0)),
                            KeyCode::Char('+') | KeyCode::Char('=') => {
                                Some(Action::AdjustSelected(1.0))
                            }
                            KeyCode::Char('-') | KeyCode::Char('_') => {
                                Some(Action::AdjustSelected(-1.0))
                            }
                            KeyCode::Tab => Some(Action::SelectNextParam),
                            KeyCode::Char('d') => Some(Action::ToggleDisk),
                            KeyCode::Char('l') => Some(Action::ToggleLensing),
                            KeyCode::Char('b') => Some(Action::ToggleBeaming),
                            KeyCode::Char('c') => Some(Action::CycleColormap),
                            KeyCode::Char('g') => Some(Action::CycleCharset),
                            KeyCode::Char('s') => Some(Action::CycleSupersample),
                            KeyCode::Char('v') => Some(Action::CycleResolution),
                            KeyCode::Char('[') => Some(Action::DiskInner(-0.5)),
                            KeyCode::Char(']') => Some(Action::DiskInner(0.5)),
                            KeyCode::Char('{') => Some(Action::DiskOuter(-0.5)),
                            KeyCode::Char('}') => Some(Action::DiskOuter(0.5)),
                            KeyCode::Char('n') => Some(Action::Randomise),
                            KeyCode::Char('x') => Some(Action::RestoreLastGood),
                            KeyCode::Char('S') => Some(Action::SaveState),
                            KeyCode::Char('L') => Some(Action::LoadState),
                            _ => None,
                        };
                        if let Some(action) = a {
                            if !crate::input::apply(app, engine, action) {
                                return Ok(());
                            }
                        }
                    }
                }
                Event::Mouse(m) => {
                    if let Some(action) = map_mouse(&mut mouse, m) {
                        let _ = crate::input::apply(app, engine, action);
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
        if let Some(action) = mouse.take_zoom() {
            let _ = crate::input::apply(app, engine, action);
        }
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct MouseState {
    last: Option<(u16, u16)>,
    wheel: i32,
}

impl MouseState {
    pub fn take_zoom(&mut self) -> Option<crate::input::Action> {
        let n = std::mem::take(&mut self.wheel).clamp(-WHEEL_MAX_TICKS, WHEEL_MAX_TICKS);
        if n == 0 {
            None
        } else {
            Some(crate::input::Action::Zoom(WHEEL_TICK.powi(-n)))
        }
    }
}

pub const DRAG_AZ_PER_COL: f32 = 0.5;
pub const DRAG_EL_PER_ROW: f32 = 1.0;
pub const WHEEL_TICK: f32 = 1.04;
pub const WHEEL_MAX_TICKS: i32 = 4;

pub fn map_mouse(
    st: &mut MouseState,
    m: crossterm::event::MouseEvent,
) -> Option<crate::input::Action> {
    use crate::input::Action;
    use crossterm::event::{MouseButton, MouseEventKind};
    match m.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            st.last = Some((m.column, m.row));
            None
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            let here = (m.column, m.row);
            let out = st.last.and_then(|(lc, lr)| {
                let dx = f32::from(m.column) - f32::from(lc);
                let dy = f32::from(m.row) - f32::from(lr);
                if dx == 0.0 && dy == 0.0 {
                    None
                } else {
                    Some(Action::Orbit(dx * DRAG_AZ_PER_COL, -dy * DRAG_EL_PER_ROW))
                }
            });
            st.last = Some(here);
            out
        }
        MouseEventKind::Up(_) => {
            st.last = None;
            None
        }
        MouseEventKind::ScrollUp => {
            st.wheel += 1;
            None
        }
        MouseEventKind::ScrollDown => {
            st.wheel -= 1;
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod mouse_tests {
    use super::*;
    use crate::input::Action;
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    fn ev(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent { kind, column, row, modifiers: KeyModifiers::empty() }
    }

    #[test]
    fn drag_up_raises_elevation_and_leaves_azimuth_alone() {
        let mut st = MouseState::default();
        assert_eq!(map_mouse(&mut st, ev(MouseEventKind::Down(MouseButton::Left), 10, 20)), None);
        let a = map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 10, 17));
        assert_eq!(a, Some(Action::Orbit(0.0, 3.0 * DRAG_EL_PER_ROW)));
    }

    #[test]
    fn drag_right_spins_azimuth_positive_only() {
        let mut st = MouseState::default();
        map_mouse(&mut st, ev(MouseEventKind::Down(MouseButton::Left), 10, 20));
        let a = map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 14, 20));
        assert_eq!(a, Some(Action::Orbit(4.0 * DRAG_AZ_PER_COL, 0.0)));
    }

    #[test]
    fn drag_deltas_chain_from_the_previous_event_not_the_press() {
        let mut st = MouseState::default();
        map_mouse(&mut st, ev(MouseEventKind::Down(MouseButton::Left), 0, 0));
        map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 5, 0));
        let a = map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 6, 0));
        assert_eq!(a, Some(Action::Orbit(DRAG_AZ_PER_COL, 0.0)));
    }

    #[test]
    fn drag_without_a_press_only_anchors() {
        let mut st = MouseState::default();
        assert_eq!(map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 40, 9)), None);
        let a = map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 40, 8));
        assert_eq!(a, Some(Action::Orbit(0.0, DRAG_EL_PER_ROW)));
    }

    #[test]
    fn release_forgets_the_anchor() {
        let mut st = MouseState::default();
        map_mouse(&mut st, ev(MouseEventKind::Down(MouseButton::Left), 0, 0));
        map_mouse(&mut st, ev(MouseEventKind::Up(MouseButton::Left), 30, 30));
        assert_eq!(map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 60, 60)), None);
    }

    #[test]
    fn wheel_ticks_fold_into_one_zoom_per_frame() {
        let mut st = MouseState::default();
        assert_eq!(st.take_zoom(), None);
        for _ in 0..3 {
            assert_eq!(map_mouse(&mut st, ev(MouseEventKind::ScrollUp, 3, 3)), None);
        }
        assert_eq!(st.take_zoom(), Some(Action::Zoom(WHEEL_TICK.powi(-3))));
        assert_eq!(st.take_zoom(), None, "ticks must be consumed");
        map_mouse(&mut st, ev(MouseEventKind::ScrollDown, 3, 3));
        assert_eq!(st.take_zoom(), Some(Action::Zoom(WHEEL_TICK)));
    }

    #[test]
    fn a_trackpad_flood_is_bounded_per_frame() {
        let mut st = MouseState::default();
        for _ in 0..60 {
            map_mouse(&mut st, ev(MouseEventKind::ScrollUp, 3, 3));
        }
        assert_eq!(st.take_zoom(), Some(Action::Zoom(WHEEL_TICK.powi(-WHEEL_MAX_TICKS))));
    }

    #[test]
    fn opposite_wheel_ticks_cancel() {
        let mut st = MouseState::default();
        for _ in 0..5 {
            map_mouse(&mut st, ev(MouseEventKind::ScrollUp, 3, 3));
            map_mouse(&mut st, ev(MouseEventKind::ScrollDown, 3, 3));
        }
        assert_eq!(st.take_zoom(), None);
    }

    #[test]
    fn stationary_drag_reports_are_silent() {
        let mut st = MouseState::default();
        map_mouse(&mut st, ev(MouseEventKind::Down(MouseButton::Left), 7, 7));
        assert_eq!(map_mouse(&mut st, ev(MouseEventKind::Drag(MouseButton::Left), 7, 7)), None);
    }
}
