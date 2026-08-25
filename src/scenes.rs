pub struct Scene {
    pub name: &'static str,
    pub desc: &'static str,
    pub hint: &'static str,
    pub develop_steps: u32,
}

pub const SCENES: [Scene; 10] = [
    Scene {
        name: "classic",
        desc: "canonical lensed disk, slightly above edge-on",
        hint: "far side arcs OVER the shadow; approaching side (left) beams brighter",
        develop_steps: 40,
    },
    Scene {
        name: "edge_on",
        desc: "camera exactly in the disk plane",
        hint: "thin disk line + the underside arc bent below the shadow",
        develop_steps: 40,
    },
    Scene {
        name: "face_on",
        desc: "camera near the pole, looking down",
        hint: "disk becomes a ring around the hole; secondary image hugs the shadow",
        develop_steps: 40,
    },
    Scene {
        name: "no_lensing",
        desc: "straight-line rays (GR switched off)",
        hint: "disk collapses to a plain ellipse - no arc, no shadow edge glow",
        develop_steps: 20,
    },
    Scene {
        name: "no_beaming",
        desc: "Doppler beaming off, gravity still on",
        hint: "left/right brightness asymmetry vanishes; compare with classic",
        develop_steps: 20,
    },
    Scene {
        name: "close_pass",
        desc: "camera skims the disk at r=9 with a wide field",
        hint: "distortion fills the sky; shadow dominates the view",
        develop_steps: 30,
    },
    Scene {
        name: "bare_shadow",
        desc: "disk off, starfield on",
        hint: "pure shadow silhouette; watch stars smear around the Einstein ring",
        develop_steps: 20,
    },
    Scene {
        name: "photon_ring",
        desc: "narrow-field zoom on the critical curve",
        hint: "razor-thin ring hugging the shadow edge (background glow lensed)",
        develop_steps: 20,
    },
    Scene {
        name: "inner_annulus",
        desc: "narrow bright annulus r=6..9",
        hint: "higher-order images: the annulus repeats as rings stacked near the shadow",
        develop_steps: 30,
    },
    Scene {
        name: "newtonian",
        desc: "instructive failure: no lensing, no beaming",
        hint: "what Newton would see: a flat ellipse, no shadow, no arcs, no asymmetry",
        develop_steps: 20,
    },
];

pub fn scene_index(name: &str) -> Option<usize> {
    SCENES.iter().position(|s| s.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Params;

    #[test]
    fn all_scenes_apply_and_are_listed() {
        for (i, s) in SCENES.iter().enumerate() {
            let mut p = Params::default();
            p.apply_scene(i);
            assert_eq!(scene_index(s.name), Some(i), "scene {} lookup", s.name);
        }
    }

    #[test]
    fn no_lensing_scene_disables_lensing() {
        let mut p = Params::default();
        p.apply_scene(scene_index("no_lensing").unwrap());
        assert!(!p.lensing_on);
        p.apply_scene(0);
        assert!(p.lensing_on);
    }
}
