use crate::input::{apply, Action};
use crate::tui::App;
use crate::engine::Engine;
use std::path::Path;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Fullscreen, Window};

#[derive(Clone, Debug)]
pub struct WindowOpts {
    pub resolution: Option<(u32, u32)>,
    pub scale: f32,
    pub fullscreen: bool,
    pub vsync: bool,
}

pub fn parse_resolution(s: &str) -> Option<(u32, u32)> {
    const MAX_W: u32 = 3840;
    const MAX_H: u32 = 2160;
    let r = match s.to_lowercase().as_str() {
        "1080p" => (1920, 1080),
        "1440p" => (2560, 1440),
        "2160p" | "4k" => (3840, 2160),
        other => {
            let (a, b) = other.split_once('x')?;
            (
                a.trim().parse().ok()?,
                b.trim().parse().ok()?,
            )
        }
    };
    if r.0 > MAX_W || r.1 > MAX_H {
        return None;
    }
    Some(r)
}

pub struct OffscreenStats {
    pub ms: f64,
    pub mean: f64,
    pub std: f64,
    pub distinct_colors: usize,
    pub h_change_frac: f64,
}

pub fn render_offscreen(
    engine: &mut Engine,
    params: &crate::params::Params,
    w: u32,
    h: u32,
    time: f32,
    out: Option<&Path>,
) -> Result<OffscreenStats, String> {
    if w > crate::engine::MAX_WINDOW_DIMENSION || h > crate::engine::MAX_WINDOW_DIMENSION {
        return Err(format!("{w}x{h} exceeds the {}x{} cap",
            crate::engine::MAX_WINDOW_DIMENSION, crate::engine::MAX_WINDOW_DIMENSION));
    }
    engine.resize_field(w, h);
    engine.ensure_present(params.exposure, params.colormap % crate::color::COLORMAPS.len());

    let t0 = std::time::Instant::now();
    let tex = engine.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let bytes_per_row = ((w * 4).div_ceil(256)) * 256;
    let buf = engine.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("offscreen-read"),
        size: (bytes_per_row as u64) * (h as u64),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut enc = engine
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("offscreen") });
    engine.encode_trace(&mut enc, params, time);
    engine.encode_present(&mut enc, &view, false, wgpu::TextureFormat::Rgba8Unorm);
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    let _submit = engine.queue.submit([enc.finish()]);
    engine.device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    }).map_err(|e| e.to_string())?;

    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    engine.device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    }).map_err(|e| e.to_string())?;
    rx.recv().map_err(|_| "map dropped")?.map_err(|e| e.to_string())?;
    let view_data = slice.get_mapped_range().map_err(|e| e.to_string())?;

    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    let mut sum = 0.0f64;
    let mut sum2 = 0.0f64;
    let mut distinct = std::collections::HashSet::new();
    let mut changes = 0u64;
    let mut prev_row_first = 0u32;
    let n = (w * h) as f64;
    for y in 0..h {
        let row_start = (y * bytes_per_row) as usize;
        for x in 0..w {
            let o = row_start + (x * 4) as usize;
            let (r, g, b) = (view_data[o], view_data[o + 1], view_data[o + 2]);
            rgb.push(r);
            rgb.push(g);
            rgb.push(b);
            let lum = (u32::from(r) + u32::from(g) + u32::from(b)) as f64 / 3.0;
            sum += lum;
            sum2 += lum * lum;
            distinct.insert((u32::from(r)) << 16 | (u32::from(g)) << 8 | u32::from(b));
            if x > 0 {
                let po = o - 4;
                if view_data[po] != r || view_data[po + 1] != g || view_data[po + 2] != b {
                    changes += 1;
                }
            }
            if x == 0 && y > 0 && u32::from(r) != prev_row_first {
                changes += 1;
            }
            if x == 0 {
                prev_row_first = r as u32;
            }
        }
    }
    drop(view_data);
    buf.unmap();
    let ms = t0.elapsed().as_secs_f64() * 1000.0;

    if let Some(path) = out {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        crate::pngio::write_png(path, w, h, &rgb)?;
    }
    let mean = sum / n;
    Ok(OffscreenStats {
        ms,
        mean,
        std: (sum2 / n - mean * mean).max(0.0).sqrt(),
        distinct_colors: distinct.len(),
        h_change_frac: changes as f64 / n,
    })
}

struct WindowState {
    surface: Option<wgpu::Surface<'static>>,
    window: Option<Box<Window>>,
    config: Option<wgpu::SurfaceConfiguration>,
    app: App,
    opts: WindowOpts,
    target_encodes_srgb: bool,
    present_mode_name: &'static str,
    internal: (u32, u32),
    dragging: bool,
    last_pos: Option<(f64, f64)>,
    shift_down: bool,
    occluded: bool,
    vsync_paced: bool,
    frame_interval: Duration,
    next_frame: Instant,
    logged: Option<(u32, u32, &'static str)>,
    init_error: Option<String>,
    hud_frames: u32,
    hud_last: Instant,
    engine: Engine,
}

impl WindowState {
    fn choose_internal(&self, phys: (u32, u32)) -> (u32, u32) {
        match self.opts.resolution {
            Some(r) => r,
            None => {
                let s = if self.opts.scale <= 0.0 { 1.0 } else { self.opts.scale };
                (
                    ((phys.0 as f32 * s).round() as u32).clamp(160, 3840),
                    ((phys.1 as f32 * s).round() as u32).clamp(90, 2160),
                )
            }
        }
    }

    fn configure_surface(&mut self) {
        let Some(window) = &self.window else { return };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.occluded = true;
            self.config = None;
            return;
        }
        self.occluded = false;
        let internal = self.choose_internal((size.width, size.height));
        if internal != self.internal {
            self.internal = internal;
            self.engine.resize_field(internal.0, internal.1);
        }
        let surface = self.surface.as_ref().unwrap();
        let caps = surface.get_capabilities(&self.engine.adapter);
        let format = caps
            .formats
            .iter()
            .find(|f| !f.is_srgb())
            .copied()
            .unwrap_or(caps.formats[0]);
        self.target_encodes_srgb = format.is_srgb();
        let present_mode = if self.opts.vsync {
            wgpu::PresentMode::Fifo
        } else if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::Fifo
        };
        self.present_mode_name = match present_mode {
            wgpu::PresentMode::Fifo => "Fifo (vsync)",
            wgpu::PresentMode::FifoRelaxed => "FifoRelaxed (vsync)",
            wgpu::PresentMode::Mailbox => "Mailbox",
            _ => "Immediate (uncapped)",
        };
        self.vsync_paced = matches!(
            present_mode,
            wgpu::PresentMode::Fifo | wgpu::PresentMode::FifoRelaxed
        );
        if !self.vsync_paced {
            let hz = window
                .current_monitor()
                .and_then(|m| m.refresh_rate_millihertz())
                .map_or(240.0, |mhz| (mhz as f64 / 1000.0).max(60.0) * 2.0);
            self.frame_interval = Duration::from_secs_f64(1.0 / hz);
        }
        self.config = Some(wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width,
            height: size.height,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            color_space: wgpu::SurfaceColorSpace::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        });
        surface.configure(&self.engine.device, self.config.as_ref().unwrap());
        let stamp = (size.width, size.height, self.present_mode_name);
        if self.logged != Some(stamp) {
            self.logged = Some(stamp);
            println!(
                "window: surface {}x{} (physical), internal render {}x{}, format {}, present {}",
                size.width,
                size.height,
                self.internal.0,
                self.internal.1,
                if self.target_encodes_srgb { "sRGB (target encodes)" } else { "linear (shader encodes)" },
                self.present_mode_name
            );
        }
    }

    fn draw(&mut self) {
        if self.occluded {
            return;
        }
        if self.config.is_none() {
            self.configure_surface();
        }
        let Some(config) = self.config.clone() else { return };
        let Some(surface) = &self.surface else { return };
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            _ => {
                surface.configure(&self.engine.device, &config);
                return;
            }
        };

        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        self.engine.ensure_present(
            self.app.params.exposure,
            self.app.params.colormap % crate::color::COLORMAPS.len(),
        );
        let mut enc = self
            .engine
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("window-frame") });
        self.engine.encode_trace(&mut enc, &self.app.params, self.app.time);
        let format = self.config.as_ref().map_or(
            wgpu::TextureFormat::Rgba8Unorm,
            |c| c.format,
        );
        self.engine
            .encode_present(&mut enc, &view, self.target_encodes_srgb, format);
        self.engine.queue.submit([enc.finish()]);

        self.app.advance();
        self.app.steps += 1;
        self.update_hud();
        self.engine.queue.present(frame);
    }

    fn update_hud(&mut self) {
        self.hud_frames += 1;
        let dt = self.hud_last.elapsed().as_secs_f64();
        if dt < 0.5 {
            return;
        }
        self.app.fps = self.hud_frames as f64 / dt;
        self.hud_frames = 0;
        self.hud_last = Instant::now();

        let p = &self.app.params;
        let scene = if p.scene < crate::scenes::SCENES.len() {
            crate::scenes::SCENES[p.scene].name
        } else {
            "custom"
        };
        let sel = match self.app.selected_param {
            Some(i) => format!("  ·  {} = {:.3}", crate::params::EDITABLE[i], p.get_editable(i)),
            None => String::new(),
        };
        let paused = if p.paused { "  ·  paused" } else { "" };
        let title = format!(
            "blackhole-tui  ·  {scene}  ·  {:.0} fps  ·  {}x{}{sel}{paused}",
            self.app.fps, self.internal.0, self.internal.1
        );
        if let Some(w) = &self.window {
            w.set_title(&title);
        }
    }

    fn screenshot(&mut self) {
        let (w, h) = self.internal;
        let name = format!(
            "out/screenshot_{}x{}_{}.png",
            w,
            h,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        );
        match render_offscreen(&mut self.engine, &self.app.params, w, h, self.app.time, Some(Path::new(&name))) {
            Ok(st) => {
                self.app.msg = format!("saved {name}");
                println!("screenshot {} (mean {:.2}, std {:.2}, {:.0} ms)", name, st.mean, st.std, st.ms);
            }
            Err(e) => {
                self.app.msg = format!("screenshot failed: {e}");
            }
        }
        if let Some(w2) = &self.window {
            w2.set_title(&format!("blackhole-tui - {}", self.app.msg));
        }
    }
}

impl WindowState {
    fn fail(&mut self, el: &ActiveEventLoop, msg: String) {
        eprintln!("window: {msg}");
        self.init_error = Some(msg);
        el.exit();
    }

    fn create_surface(
        &self,
        el: &ActiveEventLoop,
        window: &Window,
    ) -> Result<wgpu::Surface<'static>, String> {
        unsafe {
            let raw_display_handle = el
                .display_handle()
                .map_err(|e| format!("event loop display handle: {e}"))?
                .as_raw();
            let raw_window_handle = window
                .window_handle()
                .map_err(|e| format!("raw window handle: {e}"))?
                .as_raw();
            self.engine
                .instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(raw_display_handle),
                    raw_window_handle,
                })
                .map_err(|e| format!("surface creation failed: {e}"))
        }
    }
}

impl ApplicationHandler for WindowState {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("blackhole-tui")
            .with_inner_size(LogicalSize::new(1280.0f64, 720.0f64))
            .with_window_level(winit::window::WindowLevel::Normal);
        let window = match el.create_window(attrs) {
            Ok(w) => w,
            Err(e) => return self.fail(el, format!("create_window failed: {e}")),
        };
        if self.opts.fullscreen {
            let mon = window.current_monitor();
            window.set_fullscreen(Some(Fullscreen::Borderless(mon)));
        }
        let surface = match self.create_surface(el, &window) {
            Ok(s) => s,
            Err(e) => return self.fail(el, e),
        };
        self.surface = Some(surface);
        self.internal = self.opts.resolution.unwrap_or((960, 540));
        window.request_redraw();
        self.window = Some(Box::new(window));
        self.configure_surface();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: winit::window::WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(_) => self.configure_surface(),
            WindowEvent::Occluded(occ) => {
                self.occluded = occ;
                if !occ {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.config = None;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    let code = event.physical_key;
                    if code == PhysicalKey::Code(KeyCode::F11) {
                        if let Some(window) = &self.window {
                            if window.fullscreen().is_some() {
                                window.set_fullscreen(None);
                                self.app.msg = "windowed".into();
                            } else {
                                let mon = window.current_monitor();
                                window.set_fullscreen(Some(Fullscreen::Borderless(mon)));
                                self.app.msg = "fullscreen".into();
                            }
                        }
                        return;
                    }
                    if code == PhysicalKey::Code(KeyCode::KeyS) {
                        if !self.shift_down {
                            self.screenshot();
                            return;
                        }
                    }
                    use Action::*;
                    let a = match code {
                        PhysicalKey::Code(KeyCode::Escape) | PhysicalKey::Code(KeyCode::KeyQ) => {
                            Some(Quit)
                        }
                        PhysicalKey::Code(KeyCode::KeyP) => Some(TogglePause),
                        PhysicalKey::Code(KeyCode::Space) => Some(SingleStep),
                        PhysicalKey::Code(KeyCode::Comma) => Some(SpeedHalve),
                        PhysicalKey::Code(KeyCode::Period) => Some(SpeedDouble),
                        PhysicalKey::Code(KeyCode::KeyR) => Some(ResetScene),
                        PhysicalKey::Code(KeyCode::KeyM) => Some(CycleScene),
                        PhysicalKey::Code(KeyCode::ArrowLeft) => Some(Orbit(-3.0, 0.0)),
                        PhysicalKey::Code(KeyCode::ArrowRight) => Some(Orbit(3.0, 0.0)),
                        PhysicalKey::Code(KeyCode::ArrowUp) => Some(Orbit(0.0, 3.0)),
                        PhysicalKey::Code(KeyCode::ArrowDown) => Some(Orbit(0.0, -3.0)),
                        PhysicalKey::Code(KeyCode::KeyI) => Some(Elevate(3.0)),
                        PhysicalKey::Code(KeyCode::KeyK) => Some(Elevate(-3.0)),
                        PhysicalKey::Code(KeyCode::Equal) | PhysicalKey::Code(KeyCode::NumpadAdd) => {
                            Some(AdjustSelected(1.0))
                        }
                        PhysicalKey::Code(KeyCode::Minus) | PhysicalKey::Code(KeyCode::NumpadSubtract) => {
                            Some(AdjustSelected(-1.0))
                        }
                        PhysicalKey::Code(KeyCode::Tab) => Some(SelectNextParam),
                        PhysicalKey::Code(KeyCode::KeyD) => Some(ToggleDisk),
                        PhysicalKey::Code(KeyCode::KeyL) => Some(ToggleLensing),
                        PhysicalKey::Code(KeyCode::KeyB) => Some(ToggleBeaming),
                        PhysicalKey::Code(KeyCode::KeyC) => Some(CycleColormap),
                        PhysicalKey::Code(KeyCode::KeyG) => Some(CycleCharset),
                        PhysicalKey::Code(KeyCode::KeyV) => Some(CycleResolution),
                        PhysicalKey::Code(KeyCode::BracketLeft) => {
                            Some(if self.shift_down { DiskOuter(-0.5) } else { DiskInner(-0.5) })
                        }
                        PhysicalKey::Code(KeyCode::BracketRight) => {
                            Some(if self.shift_down { DiskOuter(0.5) } else { DiskInner(0.5) })
                        }
                        PhysicalKey::Code(KeyCode::KeyN) => Some(Randomise),
                        PhysicalKey::Code(KeyCode::KeyX) => Some(RestoreLastGood),
                        _ => None,
                    };
                    if let Some(action) = a {
                        if !apply(&mut self.app, &mut self.engine, action) {
                            el.exit();
                        }
                    }
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift_down = m.state().shift_key();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == winit::event::MouseButton::Left {
                    self.dragging = state == ElementState::Pressed;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.dragging {
                    if let Some((lx, ly)) = self.last_pos {
                        let dx = position.x - lx;
                        let dy = position.y - ly;
                        let _ = apply(
                            &mut self.app,
                            &mut self.engine,
                            Action::Orbit(dx as f32 * 0.05, -(dy as f32) * 0.05),
                        );
                    }
                }
                self.last_pos = Some((position.x, position.y));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(p) => (p.y as f32) / 20.0,
                };
                let f = if lines > 0.0 { 0.92 } else { 1.08 };
                let _ = apply(&mut self.app, &mut self.engine, Action::Zoom(f));
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.app.steps_cap.is_some_and(|c| self.app.steps >= u64::from(c)) {
            el.exit();
            return;
        }
        if self.occluded || self.window.is_none() {
            el.set_control_flow(ControlFlow::Wait);
            return;
        }
        if self.vsync_paced {
            self.window.as_ref().unwrap().request_redraw();
            el.set_control_flow(ControlFlow::Poll);
        } else {
            let now = Instant::now();
            if now >= self.next_frame {
                self.window.as_ref().unwrap().request_redraw();
                self.next_frame = now + self.frame_interval;
            }
            el.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
        }
    }
}

pub fn run(engine: Engine, app: App, opts: WindowOpts) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut state = WindowState {
        surface: None,
        window: None,
        config: None,
        app,
        opts,
        target_encodes_srgb: true,
        present_mode_name: "?",
        internal: (960, 540),
        dragging: false,
        last_pos: None,
        shift_down: false,
        occluded: false,
        vsync_paced: true,
        frame_interval: Duration::from_millis(4),
        next_frame: Instant::now(),
        logged: None,
        init_error: None,
        hud_frames: 0,
        hud_last: Instant::now(),
        engine,
    };
    event_loop.run_app(&mut state).map_err(|e| e.to_string())?;
    match state.init_error.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
