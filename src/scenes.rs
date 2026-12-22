//! Turns the model, or one solver result, into something the 3D view draws.

use crate::mesher::{self, add, norm, quad_area_normal, scale, Mesh, MeshStats, Xf, P3};
use crate::model::Project;
use crate::results::{self, Frame, GeoComp};
use crate::theme::{self, Ramp};
use crate::view3d::Scene;

fn rgb(c: eframe::egui::Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

const EDGE: [u8; 4] = [0, 0, 0, 110];
const EDGE_SELECTED: [u8; 4] = [255, 255, 255, 120];

pub struct ModelScene {
    pub scene: Scene,
    pub stats: Vec<(String, MeshStats)>,
    pub warnings: Vec<String>,
}

/// The model at t = 0. With `pre`, the meshes come from dust_pre's output
/// instead of the GUI's own mesher.
pub fn model(p: &Project, selected: Option<usize>, pre: Option<&[GeoComp]>) -> ModelScene {
    let mut out = ModelScene { scene: Scene::default(), stats: vec![], warnings: vec![] };
    let mut parts: Vec<(usize, String, String, Mesh)> = vec![];
    match pre {
        Some(geo) => {
            for (i, g) in geo.iter().enumerate() {
                parts.push((i, g.name.clone(), g.ref_tag.clone(), g.mesh.clone()));
            }
        }
        None => {
            for (i, c) in p.components.iter().enumerate() {
                if !c.is_parametric() {
                    out.warnings.push(format!("'{}' comes from a mesh file: it is shown after dust_pre has run.", c.name));
                    continue;
                }
                let (mesh, w) = mesher::build_component(c, p.path.as_deref());
                out.warnings.extend(w.into_iter().map(|m| format!("{}: {m}", c.name)));
                parts.push((i, c.name.clone(), c.ref_tag.clone(), mesh));
            }
        }
    }
    for (i, name, tag, mesh) in &parts {
        if mesh.quads.is_empty() {
            continue;
        }
        out.stats.push((name.clone(), mesher::stats(mesh)));
        let face = rgb(theme::series(*i));
        let edge = if selected == Some(*i) && pre.is_none() { EDGE_SELECTED } else { EDGE };
        for x in mesher::instances(p, tag) {
            out.scene.add_mesh(mesh, Some(&x), |_| face, Some(edge));
        }
    }
    // reference frames as small axis crosses
    let size = out.scene.bounds().map(|(lo, hi)| (hi - lo).length() as f64).unwrap_or(1.0).max(1e-6) * 0.07;
    let axes = |scene: &mut Scene, x: &Xf, len: f64, alpha: u8| {
        for (k, col) in [theme::SERIES[7], theme::SERIES[5], theme::SERIES[0]].into_iter().enumerate() {
            let mut d = [0.0; 3];
            d[k] = len;
            scene.add_line(x.o, x.apply(d), [col.r(), col.g(), col.b(), alpha]);
        }
    };
    axes(&mut out.scene, &Xf::IDENTITY, size * 1.6, 255);
    for r in &p.references {
        for x in mesher::instances(p, &r.tag) {
            axes(&mut out.scene, &x, size, 200);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scalar {
    Cp,
    Pressure,
    Intensity,
    Force,
    Component,
}

impl Scalar {
    pub const ALL: [Scalar; 5] = [Scalar::Cp, Scalar::Pressure, Scalar::Intensity, Scalar::Force, Scalar::Component];
    pub fn label(self) -> &'static str {
        match self {
            Scalar::Cp => "Pressure coefficient",
            Scalar::Pressure => "Pressure",
            Scalar::Intensity => "Singularity intensity",
            Scalar::Force => "Force per area",
            Scalar::Component => "Component",
        }
    }
    fn legend(self) -> &'static str {
        match self {
            Scalar::Cp => "Cp",
            Scalar::Pressure => "p [Pa]",
            Scalar::Intensity => "intensity",
            Scalar::Force => "|dF|/A [Pa]",
            Scalar::Component => "",
        }
    }
}

pub struct ColorScale {
    pub lo: f64,
    pub hi: f64,
    pub ramp: Ramp,
    pub title: &'static str,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FrameOpts {
    pub scalar: Scalar,
    pub particles: bool,
    pub wake_panels: bool,
    /// Dynamic pressure the pressure coefficient is made with.
    pub q_ref: f64,
}

/// Value below which `frac` of the finite samples lie.
fn quantile(values: &mut Vec<f64>, frac: f64) -> f64 {
    values.retain(|v| v.is_finite());
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    values[((values.len() - 1) as f64 * frac).round() as usize]
}

pub fn frame(fr: &Frame, geo: &[GeoComp], o: FrameOpts) -> (Scene, Option<ColorScale>) {
    let mut scene = Scene::default();
    let meshes: Vec<Option<Mesh>> = (0..fr.comps.len()).map(|i| results::comp_mesh(fr, geo, i)).collect();
    let q = o.q_ref.max(1e-12);

    // one value per element, per component
    let mut values: Vec<Vec<f64>> = vec![];
    for (i, c) in fr.comps.iter().enumerate() {
        let Some(mesh) = &meshes[i] else {
            values.push(vec![]);
            continue;
        };
        let closed = geo.get(i).map(|g| g.el_type == "p").unwrap_or(true);
        let n = mesh.quads.len();
        let pick = |data: &Vec<f64>, e: usize| data.get(e).copied().unwrap_or(f64::NAN);
        values.push(
            (0..n)
                .map(|e| match o.scalar {
                    Scalar::Cp => (pick(&c.pres, e) - if closed { fr.p_inf } else { 0.0 }) / q,
                    Scalar::Pressure => pick(&c.pres, e),
                    Scalar::Intensity => pick(&c.vort, e),
                    Scalar::Force => match c.df.get(e) {
                        Some(f) => norm(*f) / quad_area_normal(mesh, &mesh.quads[e]).0.max(1e-30),
                        None => f64::NAN,
                    },
                    Scalar::Component => i as f64,
                })
                .collect(),
        );
    }

    let scale_of = if o.scalar == Scalar::Component {
        None
    } else {
        let mut all: Vec<f64> = values.iter().flatten().copied().collect();
        let (lo, hi, ramp) = match o.scalar {
            // signed quantities: symmetric about zero so the neutral colour means zero
            Scalar::Cp | Scalar::Intensity => {
                let mut mags: Vec<f64> = all.iter().map(|v| v.abs()).collect();
                let m = quantile(&mut mags, 0.98).max(1e-12);
                (-m, m, Ramp::Diverging)
            }
            Scalar::Force => (0.0, quantile(&mut all, 0.98).max(1e-12), Ramp::Sequential),
            _ => {
                let lo = quantile(&mut all.clone(), 0.02);
                let hi = quantile(&mut all, 0.98);
                (lo, if hi > lo { hi } else { lo + 1.0 }, Ramp::Sequential)
            }
        };
        Some(ColorScale { lo, hi, ramp, title: o.scalar.legend() })
    };

    for (i, mesh) in meshes.iter().enumerate() {
        let Some(mesh) = mesh else { continue };
        let vals = &values[i];
        scene.add_mesh(
            mesh,
            None,
            |e| match &scale_of {
                Some(s) if vals[e].is_finite() => theme::ramp(s.ramp, (vals[e] - s.lo) / (s.hi - s.lo)),
                Some(_) => [90, 90, 90],
                None => rgb(theme::series(i)),
            },
            Some(EDGE),
        );
    }

    if o.wake_panels && !fr.panel_wake.quads.is_empty() {
        scene.add_edges(&fr.panel_wake, [200, 200, 200, 90]);
    }
    if o.particles && !fr.particles.is_empty() {
        let mut mags = fr.particle_vort.clone();
        let top = quantile(&mut mags, 0.98).max(1e-30);
        scene.add_points(&fr.particles, |k| {
            let t = (fr.particle_vort.get(k).copied().unwrap_or(0.0) / top).clamp(0.0, 1.0);
            let c = theme::ramp(Ramp::Sequential, 0.25 + 0.75 * t);
            [c[0], c[1], c[2], (110.0 + 145.0 * t) as u8]
        });
    }
    (scene, scale_of)
}

/// Centre of a mesh's bounding box, for labels.
pub fn centre(points: &[P3]) -> P3 {
    let n = points.len().max(1) as f64;
    scale(points.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / n)
}
