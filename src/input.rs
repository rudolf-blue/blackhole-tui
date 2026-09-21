use crate::params::Params;
use crate::scenes::SCENES;
use crate::tui::App;
use crate::engine::Engine;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Quit,
    TogglePause,
    SingleStep,
    SpeedHalve,
    SpeedDouble,
    ResetScene,
    CycleScene,
    Orbit(f32, f32),
    Zoom(f32),
    Elevate(f32),
    ToggleDisk,
    ToggleLensing,
    ToggleBeaming,
    ToggleStars,
    CycleColormap,
    CycleCharset,
    CycleSupersample,
    CycleResolution,
    DiskInner(f32),
    DiskOuter(f32),
    SelectNextParam,
    AdjustSelected(f32),
    Randomise,
    RestoreLastGood,
    SaveState,
    LoadState,
}

pub fn apply(app: &mut App, engine: &mut Engine, a: Action) -> bool {
    let p = &mut app.params;
    match a {
        Action::Quit => return false,
        Action::TogglePause => p.paused = !p.paused,
        Action::SingleStep => {
            p.paused = true;
            app.time += crate::params::TIME_STEP;
            p.azim_deg += p.orbit_rate;
        }
        Action::SpeedHalve => p.orbit_rate /= 2.0,
        Action::SpeedDouble => p.orbit_rate *= 2.0,
        Action::ResetScene => {
            let seed = p.seed;
            let cs = p.charset;
            let scene = p.scene.min(SCENES.len() - 1);
            p.apply_scene(scene);
            p.seed = seed;
            p.charset = cs;
            app.msg = "scene reset".into();
        }
        Action::CycleScene => {
            let idx = if p.scene == usize::MAX {
                0
            } else {
                (p.scene + 1) % SCENES.len()
            };
            let keep = (p.seed, p.charset, p.colormap);
            p.apply_scene(idx);
            p.seed = keep.0;
            p.charset = keep.1;
            p.colormap = keep.2;
            app.msg = format!("scene {}", SCENES[idx].name);
        }
        Action::Orbit(daz, del) => {
            p.azim_deg += daz;
            p.elev_deg = (p.elev_deg + del).clamp(-89.0, 89.0);
        }
        Action::Zoom(f) => p.cam_dist = (p.cam_dist * f).clamp(3.5, 200.0),
        Action::Elevate(d) => p.elev_deg = (p.elev_deg + d).clamp(-89.0, 89.0),
        Action::ToggleDisk => {
            p.disk_on = !p.disk_on;
            app.msg = format!("disk {}", onoff(p.disk_on));
        }
        Action::ToggleLensing => {
            p.lensing_on = !p.lensing_on;
            app.msg = format!("lensing {}", onoff(p.lensing_on));
        }
        Action::ToggleBeaming => {
            p.beaming_on = !p.beaming_on;
            app.msg = format!("beaming {}", onoff(p.beaming_on));
        }
        Action::ToggleStars => {
            p.stars_on = !p.stars_on;
            app.msg = format!("stars {}", onoff(p.stars_on));
        }
        Action::CycleColormap => {
            p.colormap = (p.colormap + 1) % crate::color::COLORMAPS.len();
            app.msg = format!(
                "colormap {}",
                crate::color::COLORMAPS[p.colormap]
            );
        }
        Action::CycleCharset => {
            p.charset = p.charset.next();
            app.msg = format!("charset {}", p.charset.name());
        }
        Action::CycleSupersample => {
            p.supersample = p.supersample % 3 + 1;
            app.msg = format!("supersample {}", p.supersample);
        }
        Action::CycleResolution => {
            let next = app.preset.next();
            let (w, h, ss) = next.dims();
            engine.resize_field(w, h);
            app.preset = next;
            let p = &mut app.params;
            p.field_w = w;
            p.field_h = h;
            p.supersample = ss;
            app.msg = format!("resolution preset {}", next.name());
        }
        Action::DiskInner(d) => p.r_in = (p.r_in + d).clamp(2.5, p.r_out - 0.5),
        Action::DiskOuter(d) => p.r_out = (p.r_out + d).clamp(p.r_in + 0.5, 60.0),
        Action::SelectNextParam => {
            app.selected_param = match app.selected_param {
                None => Some(0),
                Some(i) if i + 1 < Params::editable_len() => Some(i + 1),
                _ => None,
            };
        }
        Action::AdjustSelected(dir) => {
            if let Some(i) = app.selected_param {
                p.adjust_editable(i, dir);
            } else {
                p.cam_dist = (p.cam_dist * if dir > 0.0 { 0.9 } else { 1.1 }).clamp(3.5, 200.0);
            }
        }
        Action::Randomise => app.randomize(),
        Action::RestoreLastGood => app.restore(),
        Action::SaveState => app.save(),
        Action::LoadState => app.load(),
    }
    true
}

fn onoff(b: bool) -> &'static str {
    if b { "on" } else { "OFF" }
}
