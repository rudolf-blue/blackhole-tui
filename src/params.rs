use crate::scenes::{scene_index, SCENES};

pub const BCRIT: f64 = 5.196_152_422_706_632;

pub const TIME_STEP: f32 = 0.06;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Half,
    Quad,
    Braille,
}

impl Charset {
    pub fn parse(s: &str) -> Option<Charset> {
        match s {
            "half" => Some(Charset::Half),
            "quad" => Some(Charset::Quad),
            "braille" => Some(Charset::Braille),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Charset::Half => "half",
            Charset::Quad => "quad",
            Charset::Braille => "braille",
        }
    }
    pub fn grid(self) -> (u32, u32) {
        match self {
            Charset::Half => (1, 2),
            Charset::Quad => (2, 2),
            Charset::Braille => (2, 4),
        }
    }
    pub fn next(self) -> Charset {
        match self {
            Charset::Half => Charset::Quad,
            Charset::Quad => Charset::Braille,
            Charset::Braille => Charset::Half,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    TrueColor,
    Color256,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResPreset {
    Fast,
    Default,
    High,
}

impl ResPreset {
    pub fn dims(self) -> (u32, u32, u32) {
        match self {
            ResPreset::Fast => (320, 180, 1),
            ResPreset::Default => (640, 360, 1),
            ResPreset::High => (1280, 720, 2),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            ResPreset::Fast => "fast",
            ResPreset::Default => "default",
            ResPreset::High => "high",
        }
    }

    pub fn field_dims(self, cell_w: u32, cell_h: u32, sub_w: u32, sub_h: u32) -> (u32, u32) {
        let aspect = cell_w.max(1) as f32 / (2 * cell_h.max(1)) as f32;
        let (pw, ph, _) = self.dims();
        let base = pw.max(ph) as f32;
        const MAX_FIELD_EDGE: f32 = 2048.0;

        let cover = if aspect >= 1.0 {
            (sub_w as f32).max(sub_h as f32 * aspect)
        } else {
            (sub_w as f32 / aspect).max(sub_h as f32)
        };
        let long = cover.max(base).min(MAX_FIELD_EDGE);

        let (fw, fh) = if aspect >= 1.0 {
            (long, long / aspect)
        } else {
            (long * aspect, long)
        };
        ((fw.round() as u32).max(16), (fh.round() as u32).max(16))
    }

    pub fn next(self) -> ResPreset {
        match self {
            ResPreset::Fast => ResPreset::Default,
            ResPreset::Default => ResPreset::High,
            ResPreset::High => ResPreset::Fast,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Params {
    pub scene: usize,
    pub field_w: u32,
    pub field_h: u32,
    pub supersample: u32,
    pub max_steps: u32,
    pub cam_dist: f32,
    pub azim_deg: f32,
    pub elev_deg: f32,
    pub fov_deg: f32,
    pub r_in: f32,
    pub r_out: f32,
    pub disk_on: bool,
    pub lensing_on: bool,
    pub beaming_on: bool,
    pub stars_on: bool,
    pub glow: f32,
    pub star_dens: f32,
    pub nebula: f32,
    pub noise_amp: f32,
    pub exposure: f32,
    pub colormap: usize,
    pub seed: u64,
    pub orbit_rate: f32,
    pub paused: bool,
    pub charset: Charset,
    pub colors: ColorMode,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            scene: 0,
            field_w: 320,
            field_h: 180,
            supersample: 1,
            max_steps: 600,
            cam_dist: 50.0,
            azim_deg: 0.0,
            elev_deg: 12.0,
            fov_deg: 14.0,
            r_in: 6.0,
            r_out: 20.0,
            disk_on: true,
            lensing_on: true,
            beaming_on: true,
            stars_on: true,
            glow: 0.05,
            star_dens: 0.30,
            nebula: 0.0,
            noise_amp: 0.15,
            exposure: 1.4,
            colormap: 0,
            seed: 1,
            orbit_rate: 0.2,
            paused: false,
            charset: Charset::Half,
            colors: ColorMode::Auto,
        }
    }
}

impl Params {
    pub fn apply_scene(&mut self, idx: usize) {
        *self = Params {
            scene: idx,
            seed: self.seed,
            charset: self.charset,
            colors: self.colors,
            field_w: self.field_w,
            field_h: self.field_h,
            supersample: self.supersample,
            max_steps: self.max_steps,
            colormap: self.colormap,
            ..Params::default()
        };
        match idx {
            0 => {
                self.elev_deg = 30.0;
                self.fov_deg = 28.0;
                self.r_out = 15.0;
                self.glow = 0.03;
                self.nebula = 1.5;
                self.exposure = 2.0;
            }
            1 => {
                self.elev_deg = 0.0;
                self.fov_deg = 22.0;
                self.glow = 0.03;
                self.nebula = 1.5;
                self.exposure = 2.0;
            }
            2 => {
                self.elev_deg = 85.0;
                self.fov_deg = 36.0;
                self.r_out = 14.0;
                self.glow = 0.03;
                self.nebula = 1.2;
                self.exposure = 2.0;
            }
            3 => {
                self.lensing_on = false;
                self.elev_deg = 30.0;
                self.fov_deg = 28.0;
                self.r_out = 15.0;
                self.glow = 0.03;
                self.nebula = 1.5;
                self.exposure = 2.0;
            }
            4 => {
                self.beaming_on = false;
                self.elev_deg = 30.0;
                self.fov_deg = 28.0;
                self.r_out = 15.0;
                self.glow = 0.03;
                self.nebula = 1.5;
                self.exposure = 2.0;
            }
            5 => {
                self.cam_dist = 9.0;
                self.fov_deg = 95.0;
                self.elev_deg = 20.0;
                self.nebula = 1.0;
                self.exposure = 2.0;
            }
            6 => {
                self.disk_on = false;
                self.stars_on = true;
                self.glow = 0.02;
                self.nebula = 8.0;
                self.exposure = 3.0;
            }
            7 => {
                self.disk_on = false;
                self.fov_deg = 14.0;
                self.glow = 0.04;
                self.stars_on = true;
                self.nebula = 6.0;
                self.exposure = 2.0;
                self.supersample = self.supersample.max(2);
            }
            8 => {
                self.r_out = 9.0;
                self.elev_deg = 60.0;
                self.fov_deg = 25.0;
                self.glow = 0.03;
                self.nebula = 1.5;
                self.exposure = 2.0;
            }
            9 => {
                self.lensing_on = false;
                self.beaming_on = false;
                self.elev_deg = 30.0;
                self.fov_deg = 28.0;
                self.r_out = 15.0;
                self.glow = 0.03;
                self.nebula = 1.5;
                self.exposure = 2.0;
            }
            _ => {}
        }
    }

    pub fn set_scene_by_name(&mut self, name: &str) -> bool {
        match scene_index(name) {
            Some(i) => {
                self.apply_scene(i);
                true
            }
            None => false,
        }
    }

    pub fn camera(&self) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
        let az = self.azim_deg.to_radians();
        let el = self.elev_deg.to_radians().clamp(-1.553, 1.553);
        let pos = [
            self.cam_dist * el.cos() * az.cos(),
            self.cam_dist * el.cos() * az.sin(),
            self.cam_dist * el.sin(),
        ];
        let fwd = norm3(neg3(pos));
        let world_up = [0.0f32, 0.0, 1.0];
        let mut right = cross3(fwd, world_up);
        if len3(right) < 1e-4 {
            right = [1.0, 0.0, 0.0];
        }
        let right = norm3(right);
        let up = norm3(cross3(right, fwd));
        (pos, right, up, fwd)
    }
}

fn neg3(a: [f32; 3]) -> [f32; 3] {
    [-a[0], -a[1], -a[2]]
}
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn len3(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn norm3(a: [f32; 3]) -> [f32; 3] {
    let l = len3(a).max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}

impl Params {
    pub fn editable_len() -> usize {
        EDITABLE.len()
    }
}

pub const EDITABLE: [&str; 13] = [
    "fov", "cam_dist", "elevation", "azimuth", "r_in", "r_out", "noise", "exposure", "glow",
    "star_dens", "nebula", "orbit_rate", "max_steps",
];

impl Params {
    pub fn get_editable(&self, i: usize) -> f32 {
        match EDITABLE[i] {
            "fov" => self.fov_deg,
            "cam_dist" => self.cam_dist,
            "elevation" => self.elev_deg,
            "azimuth" => self.azim_deg,
            "r_in" => self.r_in,
            "r_out" => self.r_out,
            "noise" => self.noise_amp,
            "exposure" => self.exposure,
            "glow" => self.glow,
            "star_dens" => self.star_dens,
            "nebula" => self.nebula,
            "orbit_rate" => self.orbit_rate,
            "max_steps" => self.max_steps as f32,
            _ => 0.0,
        }
    }

    pub fn adjust_editable(&mut self, i: usize, dir: f32) {
        let step = match EDITABLE[i] {
            "fov" => 1.0,
            "cam_dist" => 2.0,
            "elevation" | "azimuth" => 3.0,
            "r_in" | "r_out" => 0.5,
            "noise" => 0.02,
            "exposure" => 0.1,
            "glow" => 0.05,
            "star_dens" => 0.05,
            "nebula" => 0.5,
            "orbit_rate" => 0.05,
            "max_steps" => 50.0,
            _ => 0.1,
        };
        match EDITABLE[i] {
            "fov" => self.fov_deg = (self.fov_deg + dir * step).clamp(0.5, 140.0),
            "cam_dist" => self.cam_dist = (self.cam_dist + dir * step).clamp(3.5, 200.0),
            "elevation" => self.elev_deg = (self.elev_deg + dir * step).clamp(-89.0, 89.0),
            "azimuth" => self.azim_deg += dir * step,
            "r_in" => {
                self.r_in = (self.r_in + dir * step).clamp(2.5, self.r_out - 0.5);
                self.scene = usize::MAX;
            }
            "r_out" => {
                self.r_out = (self.r_out + dir * step).clamp(self.r_in + 0.5, 60.0);
                self.scene = usize::MAX;
            }
            "noise" => self.noise_amp = (self.noise_amp + dir * step).clamp(0.0, 1.0),
            "exposure" => self.exposure = (self.exposure + dir * step).clamp(0.05, 8.0),
            "glow" => self.glow = (self.glow + dir * step).clamp(0.0, 5.0),
            "star_dens" => self.star_dens = (self.star_dens + dir * step).clamp(0.0, 1.0),
            "nebula" => self.nebula = (self.nebula + dir * step).clamp(0.0, 20.0),
            "orbit_rate" => self.orbit_rate = (self.orbit_rate + dir * step).clamp(-5.0, 5.0),
            "max_steps" => {
                self.max_steps =
                    ((self.max_steps as f32 + dir * step).clamp(50.0, 8192.0)).round() as u32;
            }
            _ => {}
        }
    }
}

pub fn save_state(p: &Params, path: &std::path::Path) -> std::io::Result<()> {
    let scene_name = if p.scene < SCENES.len() {
        SCENES[p.scene].name
    } else {
        "custom"
    };
    let s = format!(
        "# blackhole-tui state v1\n\
         scene_name = {scene_name}\n\
         cam_dist = {}\n\
         azim_deg = {}\n\
         elev_deg = {}\n\
         fov_deg = {}\n\
         r_in = {}\n\
         r_out = {}\n\
         disk_on = {}\n\
         lensing_on = {}\n\
         beaming_on = {}\n\
         stars_on = {}\n\
         glow = {}\n\
         star_dens = {}\n\
         nebula = {}\n\
         noise_amp = {}\n\
         exposure = {}\n\
         colormap = {}\n\
         seed = {}\n\
         orbit_rate = {}\n\
         field_w = {}\n\
         field_h = {}\n\
         supersample = {}\n\
         max_steps = {}\n",
        p.cam_dist,
        p.azim_deg,
        p.elev_deg,
        p.fov_deg,
        p.r_in,
        p.r_out,
        p.disk_on,
        p.lensing_on,
        p.beaming_on,
        p.stars_on,
        p.glow,
        p.star_dens,
        p.nebula,
        p.noise_amp,
        p.exposure,
        p.colormap,
        p.seed,
        p.orbit_rate,
        p.field_w,
        p.field_h,
        p.supersample,
        p.max_steps,
    );
    std::fs::write(path, s)
}

pub fn load_state(p: &mut Params, path: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim();
        let v = v.trim();
        let fv = || v.parse::<f32>().map_err(|_| format!("bad value for {k}: {v}"));
        match k {
            "scene_name" => {
                if v != "custom" && !p.set_scene_by_name(v) {
                    return Err(format!("unknown scene {v}"));
                } else if v == "custom" {
                    p.scene = usize::MAX;
                }
            }
            "cam_dist" => p.cam_dist = fv()?,
            "azim_deg" => p.azim_deg = fv()?,
            "elev_deg" => p.elev_deg = fv()?,
            "fov_deg" => p.fov_deg = fv()?,
            "r_in" => p.r_in = fv()?,
            "r_out" => p.r_out = fv()?,
            "disk_on" => p.disk_on = v == "true",
            "lensing_on" => p.lensing_on = v == "true",
            "beaming_on" => p.beaming_on = v == "true",
            "stars_on" => p.stars_on = v == "true",
            "glow" => p.glow = fv()?,
            "star_dens" => p.star_dens = fv()?,
            "nebula" => p.nebula = fv()?,
            "noise_amp" => p.noise_amp = fv()?,
            "exposure" => p.exposure = fv()?,
            "colormap" => p.colormap = fv()? as usize,
            "seed" => p.seed = fv()? as u64,
            "orbit_rate" => p.orbit_rate = fv()?,
            "field_w" => p.field_w = fv()? as u32,
            "field_h" => p.field_h = fv()? as u32,
            "supersample" => p.supersample = fv()? as u32,
            "max_steps" => p.max_steps = (fv()? as u32).clamp(50, 8192),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_preset_cycles_through_all_three() {
        let mut p = ResPreset::Fast;
        let mut seen = Vec::new();
        for _ in 0..3 {
            p = p.next();
            seen.push(p.name());
        }
        assert_eq!(seen, vec!["default", "high", "fast"]);
    }

    #[test]
    fn bcrit_matches_analytic_value() {
        assert!((BCRIT - 5.196152422706632).abs() < 1e-12);
    }

    #[test]
    fn field_dims_cover_the_sub_grid_at_display_aspect() {
        for preset in [ResPreset::Fast, ResPreset::Default, ResPreset::High] {
            for &(cw, ch) in &[(112u32, 48u32), (400, 40), (30, 120), (552, 200)] {
                let (sub_w, sub_h) = (cw * 2, ch * 4);
                let (fw, fh) = preset.field_dims(cw, ch, sub_w, sub_h);

                let want = cw as f32 / (2.0 * ch as f32);
                let got = fw as f32 / fh as f32;
                assert!(
                    (got - want).abs() / want < 0.03,
                    "{cw}x{ch} on {preset:?}: aspect {got:.4} != display {want:.4}"
                );

                let capped = fw.max(fh) >= 2048;
                if !capped {
                    assert!(
                        fw >= sub_w && fh >= sub_h,
                        "{cw}x{ch} on {preset:?}: field {fw}x{fh} does not cover sub {sub_w}x{sub_h}"
                    );
                }
                assert!(fw.max(fh) <= 2048, "field long edge must be capped");
            }
        }
    }

    #[test]
    fn camera_looks_at_origin() {
        let p = Params {
            cam_dist: 42.0,
            azim_deg: 33.0,
            elev_deg: -17.0,
            ..Params::default()
        };
        let (pos, right, up, fwd) = p.camera();
        let dot = right[0] * up[0] + right[1] * up[1] + right[2] * up[2];
        assert!(dot.abs() < 1e-5);
        let n = (pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2]).sqrt();
        for i in 0..3 {
            assert!((fwd[i] + pos[i] / n).abs() < 1e-5);
        }
    }

    #[test]
    fn state_round_trip() {
        let p = Params {
            cam_dist: 37.5,
            elev_deg: -12.25,
            r_out: 24.0,
            colormap: 3,
            beaming_on: false,
            nebula: 3.25,
            ..Params::default()
        };
        let dir = std::env::temp_dir().join("bhtui_state_test.bhs");
        save_state(&p, &dir).unwrap();
        let mut q = Params::default();
        load_state(&mut q, &dir).unwrap();
        std::fs::remove_file(&dir).ok();
        assert_eq!(p.cam_dist, q.cam_dist);
        assert_eq!(p.elev_deg, q.elev_deg);
        assert_eq!(p.r_out, q.r_out);
        assert_eq!(p.colormap, q.colormap);
        assert_eq!(p.beaming_on, q.beaming_on);
        assert_eq!(p.nebula, q.nebula);
    }
}
