//! Parametric surface mesher used for the instant 3D preview.
//!
//! It follows the algorithm in DUST's `src/io/mod_parametric_io.f90`
//! (sections, regions, sweep/dihedral/twist conventions, chord and span
//! spacing laws, NACA 4- and 5-digit sections) so the preview matches what
//! `dust_pre` will build. `dust_pre` remains the authority: the Geometry page
//! can load its actual output.

use crate::model::{Component, Project, Reference};
use std::f64::consts::PI;
use std::path::Path;

pub type P3 = [f64; 3];
pub const NO_VERT: u32 = u32::MAX;

#[derive(Clone, Default, Debug)]
pub struct Mesh {
    pub points: Vec<P3>,
    /// Zero-based vertex ids; `quads[k][3] == NO_VERT` marks a triangle.
    pub quads: Vec<[u32; 4]>,
}

// ---------------------------------------------------------------------------
// small vector helpers
// ---------------------------------------------------------------------------
pub fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: P3) -> P3 {
    let n = norm(a);
    if n > 0.0 {
        scale(a, 1.0 / n)
    } else {
        a
    }
}

/// Rigid transform: `global = r * local + o`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    pub r: [[f64; 3]; 3],
    pub o: P3,
}
impl Xf {
    pub const IDENTITY: Xf = Xf { r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], o: [0.0; 3] };
    pub fn rot(&self, p: P3) -> P3 {
        [dot(self.r[0], p), dot(self.r[1], p), dot(self.r[2], p)]
    }
    pub fn apply(&self, p: P3) -> P3 {
        add(self.rot(p), self.o)
    }
    /// `self ∘ child`: apply `child` first, then `self`.
    pub fn then(&self, child: &Xf) -> Xf {
        let mut r = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = (0..3).map(|k| self.r[i][k] * child.r[k][j]).sum();
            }
        }
        Xf { r, o: self.apply(child.o) }
    }
    /// From DUST's nine `orientation` numbers: the frame's axes in the parent
    /// frame, i.e. the columns of the rotation matrix.
    pub fn from_orientation(o: &[f64; 9], origin: P3) -> Xf {
        let mut r = [[0.0; 3]; 3];
        for col in 0..3 {
            for row in 0..3 {
                r[row][col] = o[col * 3 + row];
            }
        }
        Xf { r, o: origin }
    }
    pub fn axis_angle(axis: P3, angle: f64) -> Xf {
        let k = unit(axis);
        let (s, c) = angle.sin_cos();
        let v = 1.0 - c;
        Xf {
            r: [
                [c + k[0] * k[0] * v, k[0] * k[1] * v - k[2] * s, k[0] * k[2] * v + k[1] * s],
                [k[1] * k[0] * v + k[2] * s, c + k[1] * k[1] * v, k[1] * k[2] * v - k[0] * s],
                [k[2] * k[0] * v - k[1] * s, k[2] * k[1] * v + k[0] * s, c + k[2] * k[2] * v],
            ],
            o: [0.0; 3],
        }
    }
}

/// Orientation numbers (DUST layout) of `Xf`'s rotation.
pub fn orientation_of(x: &Xf) -> [f64; 9] {
    let mut o = [0.0; 9];
    for col in 0..3 {
        for row in 0..3 {
            o[col * 3 + row] = x.r[row][col];
        }
    }
    o
}

// ---------------------------------------------------------------------------
// spacing laws (DUST: define_division)
// ---------------------------------------------------------------------------
pub fn division(kind: &str, n: usize) -> Vec<f64> {
    let n = n.max(1);
    (0..=n)
        .map(|i| {
            let s = i as f64 / n as f64;
            match kind {
                "cosine" => (1.0 - (PI * s).cos()) / 2.0,
                "cosineLE" | "cosineIB" => 1.0 - (PI / 2.0 * s).cos(),
                "cosineTE" | "cosineOB" => (PI / 2.0 * s).sin(),
                "equalarea" => s.sqrt(),
                _ => s,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// airfoil sections on a unit chord, as (x, z)
// ---------------------------------------------------------------------------
struct Foil {
    mean: Vec<[f64; 2]>,
    lower: Vec<[f64; 2]>,
    upper: Vec<[f64; 2]>,
}

fn thickness(t: f64, x: f64) -> f64 {
    // closed trailing edge, as in DUST
    5.0 * t * (0.2969 * x.max(1e-16).sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4))
}

fn foil_from(csi: &[f64], t: f64, camber: impl Fn(f64) -> (f64, f64)) -> Foil {
    let mut f = Foil { mean: vec![], lower: vec![], upper: vec![] };
    for &x in csi {
        let (yc, slope) = camber(x);
        let th = slope.atan();
        let yt = thickness(t, x);
        f.mean.push([x, yc]);
        f.upper.push([x - yt * th.sin(), yc + yt * th.cos()]);
        f.lower.push([x + yt * th.sin(), yc - yt * th.cos()]);
    }
    f
}

fn naca4(code: &str, csi: &[f64]) -> Option<Foil> {
    let d: Vec<f64> = code.chars().map(|c| c.to_digit(10).map(f64::from)).collect::<Option<_>>()?;
    let (m, p, t) = (d[0] / 100.0, d[1] / 10.0, (d[2] * 10.0 + d[3]) / 100.0);
    Some(foil_from(csi, t, |x| {
        if p <= 0.0 {
            (0.0, 0.0)
        } else if x <= p {
            (m / (p * p) * (2.0 * p * x - x * x), 2.0 * m / (p * p) * (p - x))
        } else {
            (m / (1.0 - p).powi(2) * (1.0 - 2.0 * p + 2.0 * p * x - x * x), 2.0 * m / (1.0 - p).powi(2) * (p - x))
        }
    }))
}

/// Standard (non-reflex) NACA 5-digit series: 210xx … 250xx.
fn naca5(code: &str, csi: &[f64]) -> Option<Foil> {
    let d: Vec<f64> = code.chars().map(|c| c.to_digit(10).map(f64::from)).collect::<Option<_>>()?;
    let cl = d[0] * 0.15;
    let (r, k1) = match d[1] as i32 {
        1 => (0.0580, 361.4),
        2 => (0.1260, 51.64),
        3 => (0.2025, 15.957),
        4 => (0.2900, 6.643),
        5 => (0.3910, 3.230),
        _ => return None,
    };
    if d[2] != 0.0 {
        return None; // reflexed camber lines are not previewed
    }
    let t = (d[3] * 10.0 + d[4]) / 100.0;
    let f = cl / 0.3;
    Some(foil_from(csi, t, move |x| {
        if x < r {
            (
                f * k1 / 6.0 * (x.powi(3) - 3.0 * r * x * x + r * r * (3.0 - r) * x),
                f * k1 / 6.0 * (3.0 * x * x - 6.0 * r * x + r * r * (3.0 - r)),
            )
        } else {
            (f * k1 * r.powi(3) / 6.0 * (1.0 - x), -f * k1 * r.powi(3) / 6.0)
        }
    }))
}

/// Airfoil coordinate file: Selig order (TE → upper → LE → lower → TE) or
/// Lednicer order (upper LE→TE, then lower LE→TE). Resampled at `csi`.
fn foil_from_dat(path: &Path, csi: &[f64]) -> Option<Foil> {
    let text = String::from_utf8_lossy(&std::fs::read(path).ok()?).to_string();
    let mut pts: Vec<[f64; 2]> = vec![];
    for line in text.lines() {
        let nums: Vec<f64> = line.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|s| s.parse().ok()).collect();
        if nums.len() == 2 && line.split_whitespace().count() <= 3 {
            pts.push([nums[0], nums[1]]);
        }
    }
    // a leading "n_upper n_lower" count line (Lednicer) is not a coordinate
    if pts.first().is_some_and(|p| p[0] > 1.5 || p[1] > 1.5) {
        pts.remove(0);
    }
    if pts.len() < 5 {
        return None;
    }
    let (xmin, xmax) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
    let c = (xmax - xmin).max(1e-12);
    for p in &mut pts {
        *p = [(p[0] - xmin) / c, p[1] / c];
    }
    let (mut upper, mut lower): (Vec<[f64; 2]>, Vec<[f64; 2]>);
    if pts[0][0] > 0.5 {
        // Selig: split at the leading edge
        let le = pts.iter().enumerate().min_by(|a, b| a.1[0].total_cmp(&b.1[0])).map(|x| x.0)?;
        upper = pts[..=le].to_vec();
        upper.reverse();
        lower = pts[le..].to_vec();
    } else {
        let split = (1..pts.len()).find(|&i| pts[i][0] < pts[i - 1][0])?;
        upper = pts[..split].to_vec();
        lower = pts[split..].to_vec();
    }
    if upper.iter().map(|p| p[1]).sum::<f64>() < lower.iter().map(|p| p[1]).sum::<f64>() {
        std::mem::swap(&mut upper, &mut lower);
    }
    let interp = |side: &[[f64; 2]], x: f64| -> f64 {
        match side.iter().position(|p| p[0] >= x) {
            Some(0) => side[0][1],
            Some(i) => {
                let (a, b) = (side[i - 1], side[i]);
                let w = if b[0] > a[0] { (x - a[0]) / (b[0] - a[0]) } else { 0.0 };
                a[1] + w * (b[1] - a[1])
            }
            None => side.last().map(|p| p[1]).unwrap_or(0.0),
        }
    };
    let mut f = Foil { mean: vec![], lower: vec![], upper: vec![] };
    for &x in csi {
        let (u, l) = (interp(&upper, x), interp(&lower, x));
        f.upper.push([x, u]);
        f.lower.push([x, l]);
        f.mean.push([x, 0.5 * (u + l)]);
    }
    Some(f)
}

/// Section outline on a unit chord for this element type.
fn unit_section(c: &Component, airfoil: &str, root: Option<&Path>, warn: &mut Vec<String>) -> Vec<[f64; 2]> {
    if c.el_type == "l" {
        return vec![[0.0, 0.0], [1.0, 0.0]];
    }
    let csi = division(&c.type_chord, c.nelem_chord);
    let name = airfoil.trim();
    let foil = if name.to_ascii_lowercase().ends_with(".dat") {
        root.and_then(|r| foil_from_dat(&r.join(name), &csi))
    } else if let Some(code) = name.strip_prefix("NACA") {
        match code.len() {
            4 => naca4(code, &csi),
            5 => naca5(code, &csi),
            _ => None,
        }
    } else {
        None
    };
    let foil = foil.unwrap_or_else(|| {
        let m = format!("'{}': airfoil '{name}' cannot be previewed; NACA0012 is drawn instead.", c.name);
        if !warn.contains(&m) {
            warn.push(m);
        }
        naca4("0012", &csi).unwrap()
    });
    if c.el_type == "v" {
        foil.mean
    } else {
        // lower surface from trailing to leading edge, then upper surface back
        let n = c.nelem_chord.max(1);
        let mut pts: Vec<[f64; 2]> = foil.lower[1..=n].iter().rev().copied().collect();
        pts.extend_from_slice(&foil.upper);
        pts
    }
}

fn place_section(unit_pts: &[[f64; 2]], chord: f64, twist_deg: f64, ref_frac: f64, at: P3) -> Vec<P3> {
    let (s, co) = twist_deg.to_radians().sin_cos();
    unit_pts
        .iter()
        .map(|p| {
            let (x, z) = ((p[0] - ref_frac) * chord, p[1] * chord);
            // positive twist raises the leading edge
            [co * x + s * z + at[0], at[1], -s * x + co * z + at[2]]
        })
        .collect()
}

fn reflect(p: P3, point: P3, normal: P3) -> P3 {
    let n = unit(normal);
    sub(p, scale(n, 2.0 * dot(sub(p, point), n)))
}

/// Build the surface mesh of a parametric component in its own frame.
pub fn build_component(c: &Component, root: Option<&Path>) -> (Mesh, Vec<String>) {
    let mut warn = vec![];
    let mut mesh = Mesh::default();
    if !c.is_parametric() || c.sections.len() < 2 || c.regions.is_empty() {
        return (mesh, warn);
    }
    let n_reg = c.regions.len().min(c.sections.len() - 1);
    let units: Vec<Vec<[f64; 2]>> =
        c.sections[..=n_reg].iter().map(|s| unit_section(c, &s.airfoil, root, &mut warn)).collect();
    let npc = units[0].len();

    // reference line through the sections
    let mut at = vec![c.starting_point];
    for r in &c.regions[..n_reg] {
        let a = *at.last().unwrap();
        at.push([a[0] + r.span * r.sweep.to_radians().tan(), a[1] + r.span, a[2] + r.span * r.dihed.to_radians().tan()]);
    }
    let placed: Vec<Vec<P3>> = (0..=n_reg)
        .map(|i| place_section(&units[i], c.sections[i].chord, c.sections[i].twist, c.reference_chord_fraction, at[i]))
        .collect();

    for (ir, r) in c.regions[..n_reg].iter().enumerate() {
        let w = division(&r.type_span, r.nelem_span);
        for (j, &wj) in w.iter().enumerate() {
            if ir > 0 && j == 0 {
                continue; // shared with the previous region
            }
            if c.twist_linear_interpolation {
                let lerp = |a: f64, b: f64| a + wj * (b - a);
                let (s1, s2) = (&c.sections[ir], &c.sections[ir + 1]);
                let u: Vec<[f64; 2]> = units[ir]
                    .iter()
                    .zip(&units[ir + 1])
                    .map(|(a, b)| [lerp(a[0], b[0]), lerp(a[1], b[1])])
                    .collect();
                let pos = [lerp(at[ir][0], at[ir + 1][0]), lerp(at[ir][1], at[ir + 1][1]), lerp(at[ir][2], at[ir + 1][2])];
                mesh.points.extend(place_section(
                    &u,
                    lerp(s1.chord, s2.chord),
                    lerp(s1.twist, s2.twist),
                    c.reference_chord_fraction,
                    pos,
                ));
            } else {
                mesh.points.extend(
                    placed[ir].iter().zip(&placed[ir + 1]).map(|(a, b)| add(*a, scale(sub(*b, *a), wj))),
                );
            }
        }
    }
    let n_sta = mesh.points.len() / npc;
    for i in 0..n_sta.saturating_sub(1) {
        for j in 0..npc - 1 {
            let a = (i * npc + j) as u32;
            let b = ((i + 1) * npc + j) as u32;
            mesh.quads.push([b, a, a + 1, b + 1]);
        }
    }

    let mirror = |m: &Mesh, point: P3, normal: P3| Mesh {
        points: m.points.iter().map(|p| reflect(*p, point, normal)).collect(),
        quads: m.quads.iter().map(|q| [q[0], q[3], q[2], q[1]]).collect(),
    };
    if c.mesh_mirror {
        mesh = mirror(&mesh, c.mirror_point, c.mirror_normal);
    }
    if c.mesh_symmetry {
        let other = mirror(&mesh, c.symmetry_point, c.symmetry_normal);
        let off = mesh.points.len() as u32;
        mesh.points.extend(other.points);
        mesh.quads.extend(other.quads.iter().map(|q| q.map(|v| v + off)));
    }
    (mesh, warn)
}

// ---------------------------------------------------------------------------
// reference frames
// ---------------------------------------------------------------------------

/// Pose of a reference frame at t = 0, composed up its parent chain.
pub fn frame_pose(p: &Project, tag: &str) -> Xf {
    let mut chain: Vec<&Reference> = vec![];
    let mut cur = tag.to_string();
    while let Some(r) = p.reference(&cur) {
        if chain.len() > p.references.len() {
            break; // cyclic parents: validation reports it
        }
        chain.push(r);
        cur = r.parent.clone();
    }
    chain.iter().rev().fold(Xf::IDENTITY, |acc, r| acc.then(&Xf::from_orientation(&r.orientation, r.origin)))
}

/// Poses a component attached to `tag` is drawn at: one, or one per blade for
/// a rotor frame. Blade placement (azimuth about the rotor axis, hub offset
/// along the blade's span axis) is a preview approximation; hinge angles are
/// not applied.
pub fn instances(p: &Project, tag: &str) -> Vec<Xf> {
    let base = frame_pose(p, tag);
    match p.reference(tag) {
        Some(r) if r.multiple && r.mult.n_blades > 0 => (0..r.mult.n_blades)
            .map(|k| {
                let psi = r.mult.psi_0.to_radians() - 2.0 * PI * k as f64 / r.mult.n_blades as f64;
                let mut blade = Xf::axis_angle(r.mult.rot_axis, psi);
                blade.o = blade.rot([0.0, r.mult.hub_offset, 0.0]);
                base.then(&blade)
            })
            .collect(),
        _ => vec![base],
    }
}

// ---------------------------------------------------------------------------
// quality numbers
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, Default)]
pub struct MeshStats {
    pub n_points: usize,
    pub n_elems: usize,
    pub area: f64,
    pub min: P3,
    pub max: P3,
    pub min_edge: f64,
    pub max_edge: f64,
    pub max_aspect: f64,
}

pub fn quad_area_normal(m: &Mesh, q: &[u32; 4]) -> (f64, P3) {
    let p = |i: usize| m.points[q[i] as usize];
    let n = if q[3] == NO_VERT {
        scale(cross(sub(p(1), p(0)), sub(p(2), p(0))), 0.5)
    } else {
        scale(cross(sub(p(2), p(0)), sub(p(3), p(1))), 0.5)
    };
    (norm(n), unit(n))
}

pub fn quad_center(m: &Mesh, q: &[u32; 4]) -> P3 {
    let n = if q[3] == NO_VERT { 3 } else { 4 };
    let mut c = [0.0; 3];
    for v in &q[..n] {
        c = add(c, m.points[*v as usize]);
    }
    scale(c, 1.0 / n as f64)
}

pub fn stats(m: &Mesh) -> MeshStats {
    let mut s = MeshStats {
        n_points: m.points.len(),
        n_elems: m.quads.len(),
        min: [f64::MAX; 3],
        max: [f64::MIN; 3],
        min_edge: f64::MAX,
        ..Default::default()
    };
    for p in &m.points {
        for k in 0..3 {
            s.min[k] = s.min[k].min(p[k]);
            s.max[k] = s.max[k].max(p[k]);
        }
    }
    for q in &m.quads {
        let n = if q[3] == NO_VERT { 3 } else { 4 };
        let (mut lo, mut hi) = (f64::MAX, 0.0f64);
        for k in 0..n {
            let e = norm(sub(m.points[q[k] as usize], m.points[q[(k + 1) % n] as usize]));
            lo = lo.min(e);
            hi = hi.max(e);
        }
        s.area += quad_area_normal(m, q).0;
        if lo > 1e-12 {
            s.min_edge = s.min_edge.min(lo);
            s.max_aspect = s.max_aspect.max(hi / lo);
        }
        s.max_edge = s.max_edge.max(hi);
    }
    if m.points.is_empty() {
        s.min = [0.0; 3];
        s.max = [0.0; 3];
    }
    if s.min_edge == f64::MAX {
        s.min_edge = 0.0;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn spacing_laws_span_zero_to_one() {
        for k in ["uniform", "cosine", "cosineLE", "cosineTE", "cosineIB", "cosineOB", "equalarea"] {
            let d = division(k, 8);
            assert_eq!(d.len(), 9);
            assert!(close(d[0], 0.0) && close(d[8], 1.0), "{k}");
            assert!(d.windows(2).all(|w| w[1] > w[0]), "{k} must be increasing");
        }
        // cosineLE clusters points at the leading edge
        let d = division("cosineLE", 8);
        assert!(d[1] - d[0] < d[8] - d[7]);
    }

    #[test]
    fn naca0012_thickness_and_closed_trailing_edge() {
        let csi = division("uniform", 100);
        let f = naca4("0012", &csi).unwrap();
        let tmax = f.upper.iter().zip(&f.lower).map(|(u, l)| u[1] - l[1]).fold(0.0, f64::max);
        assert!((tmax - 0.12).abs() < 2e-4, "max thickness {tmax}");
        assert!(f.upper[100][1].abs() < 1e-3 && f.lower[100][1].abs() < 1e-3);
    }

    #[test]
    fn naca2412_camber_peak() {
        let csi = division("uniform", 100);
        let f = naca4("2412", &csi).unwrap();
        assert!(close(f.mean[40][1], 0.02)); // 2% camber at 40% chord
    }

    #[test]
    fn panel_wing_counts_and_extent() {
        let p = template_wing();
        let (m, warn) = build_component(&p.components[0], None);
        assert!(warn.is_empty());
        // 12 chord elems -> 25 points round the section; 16 span elems -> 17 stations; mirrored
        assert_eq!(m.points.len(), 25 * 17 * 2);
        assert_eq!(m.quads.len(), 24 * 16 * 2);
        let s = stats(&m);
        assert!(close(s.min[1], -4.0) && close(s.max[1], 4.0));
        assert!(close(s.min[0], -0.25) && close(s.max[0], 0.75)); // quarter-chord reference
    }

    #[test]
    fn panel_normals_point_outwards() {
        let mut c = template_wing().components.remove(0);
        c.mesh_symmetry = false;
        let (m, _) = build_component(&c, None);
        let centre = [0.25, 2.0, 0.0];
        for q in &m.quads {
            let (a, n) = quad_area_normal(&m, q);
            if a > 1e-9 {
                assert!(dot(n, sub(quad_center(&m, q), centre)) > -1e-6, "inward normal");
            }
        }
        // the mirrored half must also be outward-facing
        c.mesh_symmetry = true;
        let (m2, _) = build_component(&c, None);
        let half = m2.quads.len() / 2;
        for q in &m2.quads[half..] {
            let (a, n) = quad_area_normal(&m2, q);
            if a > 1e-9 {
                assert!(dot(n, sub(quad_center(&m2, q), [0.25, -2.0, 0.0])) > -1e-6);
            }
        }
    }

    #[test]
    fn sweep_dihedral_and_twist_follow_dust_conventions() {
        let c = Component {
            el_type: "v".into(),
            nelem_chord: 1,
            type_chord: "uniform".into(),
            reference_chord_fraction: 0.0,
            sections: vec![Section::default(), Section { twist: 90.0, ..Default::default() }],
            regions: vec![Region { span: 2.0, sweep: 45.0, dihed: 45.0, nelem_span: 1, ..Default::default() }],
            ..Default::default()
        };
        let (m, _) = build_component(&c, None);
        assert_eq!(m.points.len(), 4);
        // tip leading edge: x = span*tan(sweep), y = span, z = span*tan(dihed)
        assert!(close(m.points[2][0], 2.0) && close(m.points[2][1], 2.0) && close(m.points[2][2], 2.0));
        // +90 deg twist about the leading edge sends the trailing edge straight down
        assert!(close(m.points[3][0], 2.0) && close(m.points[3][2], 1.0));
    }

    #[test]
    fn frames_compose_and_pitch_is_nose_up() {
        let mut p = template_wing();
        let x = frame_pose(&p, "Wing");
        // a point on the leading edge side (local -x) must rise when pitched nose-up
        assert!(x.apply([-1.0, 0.0, 0.0])[2] > 0.0);
        p.references.push(Reference { tag: "Child".into(), parent: "Wing".into(), origin: [1.0, 0.0, 0.0], ..Default::default() });
        let c = frame_pose(&p, "Child");
        let want = x.apply([1.0, 0.0, 0.0]);
        assert!(close(c.o[0], want[0]) && close(c.o[2], want[2]));
        assert_eq!(orientation_of(&x), p.references[0].orientation);
    }

    #[test]
    fn rotor_gets_one_pose_per_blade() {
        let p = template_rotor();
        let inst = instances(&p, "Hub");
        assert_eq!(inst.len(), 2);
        let (a, b) = (inst[0].apply([0.0, 1.0, 0.0]), inst[1].apply([0.0, 1.0, 0.0]));
        assert!(close(a[1], 1.0) && close(b[1], -1.0)); // blades opposite each other
    }
}
