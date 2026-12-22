//! Aerodynamic characterization: sweeps of angle of attack, sideslip and
//! speed run as a batch of DUST cases, the polars they give, and the static
//! stability derivatives fitted to them.
//!
//! Axes: x downstream, y to the right wing, z up (DUST's usual set-up).
//! The free stream for angle of attack a and sideslip b is
//! U (cos a cos b, -sin b, sin a cos b): positive a brings the flow from
//! below, positive b from the right.

use crate::dustio;
use crate::mesher::{add, cross, dot, norm, scale, P3};
use crate::model::Project;
use crate::results;
use crate::schema::Val;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

pub const DIR: &str = "sweep";
const RESULTS: &str = "sweep_results.json";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Range {
    pub on: bool,
    pub from: f64,
    pub to: f64,
    pub n: usize,
}
impl Default for Range {
    fn default() -> Self {
        Range { on: false, from: 0.0, to: 1.0, n: 5 }
    }
}
impl Range {
    pub fn values(&self) -> Vec<f64> {
        if !self.on {
            return vec![];
        }
        let n = self.n.max(2);
        (0..n).map(|k| self.from + (self.to - self.from) * k as f64 / (n - 1) as f64).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Study {
    /// degrees
    pub alpha: Range,
    /// degrees
    pub beta: Range,
    /// m/s
    pub speed: Range,
    /// angle of attack of the sideslip and speed sweeps [deg]
    pub alpha0: f64,
    /// sideslip of the angle-of-attack and speed sweeps [deg]
    pub beta0: f64,
    /// end time of each run; 0 = the project's own
    pub t_end: f64,
    /// last part of each run that is averaged, 0..1
    pub avg_fraction: f64,
    /// angle-of-attack range the straight lines are fitted over [deg]; equal = whole sweep
    pub fit_from: f64,
    pub fit_to: f64,
    /// Direction the air moves at zero angle of attack and sideslip. With `up_axis` it
    /// fixes what the angles mean; the defaults are DUST's usual x downstream, z up.
    pub wind_axis: [f64; 3],
    /// The direction lift points at zero angle of attack.
    pub up_axis: [f64; 3],
}
impl Default for Study {
    fn default() -> Self {
        Study {
            alpha: Range { on: true, from: -4.0, to: 10.0, n: 8 },
            beta: Range { on: false, from: -6.0, to: 6.0, n: 5 },
            speed: Range { on: false, from: 20.0, to: 40.0, n: 3 },
            alpha0: 2.0,
            beta0: 0.0,
            t_end: 0.0,
            avg_fraction: 0.3,
            fit_from: 0.0,
            fit_to: 0.0,
            wind_axis: [1.0, 0.0, 0.0],
            up_axis: [0.0, 0.0, 1.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub alpha: f64,
    pub beta: f64,
    pub speed: f64,
}

pub fn base_speed(p: &Project) -> f64 {
    let u = p.vec3("u_inf").unwrap_or([1.0, 0.0, 0.0]);
    dot(u, u).sqrt()
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
}

/// Every run of the study, without repeats.
pub fn points(p: &Project) -> Vec<Point> {
    let s = &p.study;
    let u = base_speed(p);
    let mut out: Vec<Point> = vec![];
    let mut push = |pt: Point| {
        if !out.iter().any(|o| same(o.alpha, pt.alpha) && same(o.beta, pt.beta) && same(o.speed, pt.speed)) {
            out.push(pt);
        }
    };
    for a in s.alpha.values() {
        push(Point { alpha: a, beta: s.beta0, speed: u });
    }
    for b in s.beta.values() {
        push(Point { alpha: s.alpha0, beta: b, speed: u });
    }
    for v in s.speed.values().into_iter().filter(|v| *v > 0.0) {
        push(Point { alpha: s.alpha0, beta: s.beta0, speed: v });
    }
    out
}

pub fn label(pt: &Point) -> String {
    let angle = |v: f64| format!("{}{:05.2}", if v < 0.0 { 'm' } else { 'p' }, v.abs());
    format!("a{}_b{}_u{:.2}", angle(pt.alpha), angle(pt.beta), pt.speed)
}

/// The axes the angles and coefficients are measured in: `x` downstream at
/// zero angles, `z` up, `y` to the right (starboard), all unit vectors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    pub x: P3,
    pub y: P3,
    pub z: P3,
}
impl Default for Axes {
    fn default() -> Self {
        Axes { x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] }
    }
}

/// The study's axes from its two directions. The up direction is squared up
/// against the wind direction; directions that cannot make a frame (zero, or
/// parallel) fall back to x downstream, z up.
pub fn axes(s: &Study) -> Axes {
    let nx = norm(s.wind_axis);
    if !(nx > 1e-9) {
        return Axes::default();
    }
    let x = scale(s.wind_axis, 1.0 / nx);
    let z = add(s.up_axis, scale(x, -dot(s.up_axis, x)));
    let nz = norm(z);
    if !(nz > 1e-9) {
        return Axes::default();
    }
    let z = scale(z, 1.0 / nz);
    Axes { x, y: cross(z, x), z }
}

/// False when the two directions cannot make a frame and the default is used.
pub fn norm_ok(s: &Study) -> bool {
    let nx = norm(s.wind_axis);
    nx > 1e-9 && norm(add(s.up_axis, scale(s.wind_axis, -dot(s.up_axis, s.wind_axis) / (nx * nx)))) > 1e-9
}

/// Unit vector of the free stream: angle of attack turns it towards `z`,
/// positive sideslip brings it from the right.
pub fn flow_dir(ax: &Axes, alpha_deg: f64, beta_deg: f64) -> P3 {
    let (sa, ca) = alpha_deg.to_radians().sin_cos();
    let (sb, cb) = beta_deg.to_radians().sin_cos();
    add(add(scale(ax.x, ca * cb), scale(ax.y, -sb)), scale(ax.z, sa * cb))
}
/// Unit vector lift is measured along: square to the stream, in the plane of symmetry.
pub fn lift_dir(ax: &Axes, alpha_deg: f64) -> P3 {
    let (sa, ca) = alpha_deg.to_radians().sin_cos();
    add(scale(ax.x, -sa), scale(ax.z, ca))
}

fn up(file: &str) -> String {
    if file.trim().is_empty() || Path::new(file).is_absolute() || file.starts_with('/') {
        file.to_string()
    } else {
        format!("../../{}", file.trim_start_matches("./"))
    }
}

/// The DUST case of one sweep point: the project with its free stream turned,
/// in its own folder under `sweep/`.
pub fn case_for(p: &Project, pt: &Point) -> Project {
    let mut c = p.clone();
    c.path = Some(p.path.clone().unwrap_or_default().join(DIR).join(label(pt)));
    c.set("u_inf", Val::Vec(scale(flow_dir(&axes(&p.study), pt.alpha, pt.beta), pt.speed).to_vec()));
    if p.real("u_ref").is_some_and(|v| v > 0.0) {
        c.set("u_ref", Val::Real(pt.speed));
    }
    if p.study.t_end > p.real("tstart").unwrap_or(0.0) {
        c.set("tend", Val::Real(p.study.t_end));
    }
    c.set("basename", Val::Str("./Output/case".into()));
    c.post_basename = "./Postpro/case".into();
    c.analyses.clear();
    c.coupling.enabled = false;
    // files that sit next to the project are two folders up from here
    for comp in &mut c.components {
        comp.mesh_file = up(&comp.mesh_file);
        for s in &mut comp.sections {
            s.airfoil_table = up(&s.airfoil_table);
            if s.airfoil.to_ascii_lowercase().ends_with(".dat") {
                s.airfoil = up(&s.airfoil);
            }
        }
    }
    c
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Row {
    pub alpha: f64,
    pub beta: f64,
    pub speed: f64,
    pub cl: f64,
    pub cd: f64,
    /// side force along y
    pub cy: f64,
    /// rolling moment, positive right wing down
    pub croll: f64,
    /// pitching moment, positive nose up
    pub cm: f64,
    /// yawing moment, positive nose right
    pub cn: f64,
    /// standard deviation of CL over the averaged results
    pub cl_scatter: f64,
    pub averaged: usize,
    /// spanwise loading: (y [m], lift per unit span / (q c_ref))
    pub span: Vec<[f64; 2]>,
    /// from the built-in demo solver: synthetic, not a DUST result
    pub demo: bool,
}

/// Where an element starts and ends along the span direction.
fn span_extent(m: &crate::mesher::Mesh, q: &[u32; 4], y: P3) -> (f64, f64) {
    let n = if q[3] == crate::mesher::NO_VERT { 3 } else { 4 };
    q[..n].iter().map(|v| dot(m.points[*v as usize], y)).fold((f64::MAX, f64::MIN), |(lo, hi), s| (lo.min(s), hi.max(s)))
}

/// Add `value`, which acts between `a` and `b`, to equal strips covering
/// `lo..hi`, each strip getting the share of `a..b` that lies inside it.
fn spread(bins: &mut [f64], lo: f64, hi: f64, a: f64, b: f64, value: f64) {
    let n = bins.len();
    let w = (hi - lo) / n as f64;
    let strip = |s: f64| (((s - lo) / w).floor().max(0.0) as usize).min(n - 1);
    if b - a <= 1e-9 * (hi - lo) {
        bins[strip(0.5 * (a + b))] += value;
        return;
    }
    for k in strip(a)..=strip(b) {
        let (left, right) = (lo + k as f64 * w, lo + (k + 1) as f64 * w);
        let inside = (b.min(right) - a.max(left)).max(0.0);
        bins[k] += value * inside / (b - a);
    }
}

const BINS: usize = 32;
/// Average the last part of a finished sweep run into coefficients.
pub fn evaluate(case: &Project, base: &Project, pt: &Point) -> Result<Row, String> {
    let files = dustio::result_files(case);
    if files.is_empty() {
        return Err("the run wrote no result files".into());
    }
    let b = case.abs(&case.basename());
    let geo = results::read_geo(&b.with_file_name(format!("{}_geo.h5", b.file_name().unwrap_or_default().to_string_lossy())))?;
    let keep = ((files.len() as f64 * base.study.avg_fraction.clamp(0.01, 1.0)).ceil() as usize).clamp(1, files.len());
    let tail = &files[files.len() - keep..];
    let stride = tail.len().div_ceil(40).max(1);
    let rv = &base.refvals;
    let rho = base.real("rho_inf").unwrap_or(1.225);
    let q = 0.5 * rho * pt.speed * pt.speed;
    if !(q > 0.0 && rv.s_ref > 0.0 && rv.c_ref > 0.0 && rv.b_ref > 0.0) {
        return Err("reference area, chord and span must be positive (Results page), and the speed above zero".into());
    }
    let ax = axes(&base.study);
    let (d_hat, l_hat) = (flow_dir(&ax, pt.alpha, pt.beta), lift_dir(&ax, pt.alpha));

    let mut sum = [0.0f64; 6];
    let mut cls = vec![];
    let mut bins = vec![0.0f64; BINS];
    let mut y_range: Option<(f64, f64)> = None;
    let mut n = 0usize;
    for (idx, path) in tail.iter().step_by(stride) {
        let fr = results::read_frame(path, *idx, false)?;
        let s = results::loads(&fr, &geo, rv.moment_point);
        let (f, m) = (s.total.f, s.total.m);
        let row = [dot(f, l_hat), dot(f, d_hat), dot(f, ax.y), -dot(m, ax.x), dot(m, ax.y), -dot(m, ax.z)];
        for k in 0..6 {
            sum[k] += row[k];
        }
        cls.push(row[0] / (q * rv.s_ref));
        // spanwise loading: each element's lift is spread over the strips its own
        // span covers, so the curve does not depend on how strips and panels line up
        let meshes: Vec<_> = (0..fr.comps.len()).map(|i| results::comp_mesh(&fr, &geo, i)).collect();
        let extents: Vec<Vec<(f64, f64)>> = meshes.iter().map(|m| m.as_ref().map(|m| m.quads.iter().map(|q| span_extent(m, q, ax.y)).collect()).unwrap_or_default()).collect();
        let (lo, hi) = *y_range.get_or_insert_with(|| {
            let all = extents.iter().flatten();
            (all.clone().map(|e| e.0).fold(f64::MAX, f64::min), all.map(|e| e.1).fold(f64::MIN, f64::max))
        });
        if hi > lo {
            for (c, es) in fr.comps.iter().zip(&extents) {
                for (df, (a, b)) in c.df.iter().zip(es) {
                    spread(&mut bins, lo, hi, *a, *b, dot(*df, l_hat));
                }
            }
        }
        n += 1;
    }
    let nf = n as f64;
    let mean = cls.iter().sum::<f64>() / nf;
    let span = match y_range {
        Some((lo, hi)) if hi > lo => {
            let w = (hi - lo) / BINS as f64;
            (0..BINS).map(|k| [lo + (k as f64 + 0.5) * w, bins[k] / nf / w / (q * rv.c_ref)]).collect()
        }
        _ => vec![],
    };
    Ok(Row {
        alpha: pt.alpha,
        beta: pt.beta,
        speed: pt.speed,
        cl: sum[0] / nf / (q * rv.s_ref),
        cd: sum[1] / nf / (q * rv.s_ref),
        cy: sum[2] / nf / (q * rv.s_ref),
        croll: sum[3] / nf / (q * rv.s_ref * rv.b_ref),
        cm: sum[4] / nf / (q * rv.s_ref * rv.c_ref),
        cn: sum[5] / nf / (q * rv.s_ref * rv.b_ref),
        cl_scatter: (cls.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / nf).sqrt(),
        averaged: n,
        span,
        demo: base.runner.mode == crate::model::RunMode::Demo,
    })
}

pub fn results_file(p: &Project) -> Option<PathBuf> {
    Some(p.path.as_ref()?.join(DIR).join(RESULTS))
}

pub fn load(p: &Project) -> Vec<Row> {
    results_file(p).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(p: &Project, rows: &[Row]) -> Result<(), String> {
    let f = results_file(p).ok_or("The project has no folder yet.")?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
    }
    std::fs::write(&f, serde_json::to_string_pretty(rows).map_err(|e| e.to_string())?).map_err(|e| format!("Cannot write {}: {e}", f.display()))
}

pub fn csv(rows: &[Row]) -> String {
    let mut s = String::from("alpha_deg,beta_deg,speed_m_s,CL,CD,CY,Cl_roll,Cm,Cn,L_over_D,CL_scatter,results_averaged,source\n");
    for r in rows {
        let ld = if r.cd.abs() > 1e-12 { r.cl / r.cd } else { f64::NAN };
        s.push_str(&format!(
            "{},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.4},{:.2e},{},{}\n",
            r.alpha,
            r.beta,
            r.speed,
            r.cl,
            r.cd,
            r.cy,
            r.croll,
            r.cm,
            r.cn,
            ld,
            r.cl_scatter,
            r.averaged,
            if r.demo { "demo (synthetic)" } else { "DUST" }
        ));
    }
    s
}

// ---------------------------------------------------------------------------
// derivatives
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub slope: f64,
    pub intercept: f64,
    pub r2: f64,
    pub n: usize,
}

pub fn fit_line(points: &[(f64, f64)]) -> Option<Line> {
    let n = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx < 1e-30 {
        return None;
    }
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let syy: f64 = points.iter().map(|p| (p.1 - my).powi(2)).sum();
    let slope = sxy / sxx;
    let r2 = if syy < 1e-30 { 1.0 } else { (sxy * sxy / (sxx * syy)).min(1.0) };
    Some(Line { slope, intercept: my - slope * mx, r2, n: points.len() })
}

#[derive(Clone, Debug, Default)]
pub struct Derived {
    /// lift-curve slope [1/rad]
    pub cl_alpha: Option<Line>,
    /// angle of zero lift [deg]
    pub alpha_zero_lift: Option<f64>,
    /// pitch stiffness [1/rad]
    pub cm_alpha: Option<Line>,
    /// pitching moment at zero lift
    pub cm0: Option<f64>,
    /// -dCm/dCL: positive is stable, in reference chords
    pub static_margin: Option<f64>,
    /// x of the neutral point [m]
    pub x_np: Option<f64>,
    /// CD = cd0 + k CL^2
    pub cd0: Option<f64>,
    pub k: Option<f64>,
    pub oswald: Option<f64>,
    pub polar_r2: Option<f64>,
    /// (L/D, alpha [deg]) of the best point run
    pub best_ld: Option<(f64, f64)>,
    /// highest CL reached and its alpha, only if the curve turns over inside the sweep
    pub cl_max: Option<(f64, f64)>,
    /// weathercock stability [1/rad]: positive is stable
    pub cn_beta: Option<Line>,
    /// dihedral effect [1/rad]: negative is stable
    pub croll_beta: Option<Line>,
    pub cy_beta: Option<Line>,
    /// fitted angle-of-attack range [deg]
    pub fit_range: Option<(f64, f64)>,
}

/// The angle-of-attack sweep: rows at the study's sideslip and the base speed, by alpha.
pub fn alpha_rows<'a>(rows: &'a [Row], p: &Project) -> Vec<&'a Row> {
    let u = base_speed(p);
    let mut v: Vec<&Row> = rows.iter().filter(|r| same(r.beta, p.study.beta0) && same(r.speed, u)).collect();
    v.sort_by(|a, b| a.alpha.total_cmp(&b.alpha));
    if p.study.alpha.on || v.len() > 1 {
        v
    } else {
        vec![]
    }
}
pub fn beta_rows<'a>(rows: &'a [Row], p: &Project) -> Vec<&'a Row> {
    let u = base_speed(p);
    let mut v: Vec<&Row> = rows.iter().filter(|r| same(r.alpha, p.study.alpha0) && same(r.speed, u)).collect();
    v.sort_by(|a, b| a.beta.total_cmp(&b.beta));
    v
}
pub fn speed_rows<'a>(rows: &'a [Row], p: &Project) -> Vec<&'a Row> {
    let mut v: Vec<&Row> = rows.iter().filter(|r| same(r.alpha, p.study.alpha0) && same(r.beta, p.study.beta0)).collect();
    v.sort_by(|a, b| a.speed.total_cmp(&b.speed));
    v
}

pub fn derive(rows: &[Row], p: &Project) -> Derived {
    let mut d = Derived::default();
    let rv = &p.refvals;
    let a = alpha_rows(rows, p);
    let (lo, hi) = if p.study.fit_to > p.study.fit_from { (p.study.fit_from, p.study.fit_to) } else { (f64::MIN, f64::MAX) };
    let lin: Vec<&&Row> = a.iter().filter(|r| r.alpha >= lo - 1e-9 && r.alpha <= hi + 1e-9).collect();
    if lin.len() >= 2 {
        d.fit_range = Some((lin[0].alpha, lin[lin.len() - 1].alpha));
        d.cl_alpha = fit_line(&lin.iter().map(|r| (r.alpha.to_radians(), r.cl)).collect::<Vec<_>>());
        d.cm_alpha = fit_line(&lin.iter().map(|r| (r.alpha.to_radians(), r.cm)).collect::<Vec<_>>());
        if let (Some(cl), Some(cm)) = (d.cl_alpha, d.cm_alpha) {
            if cl.slope.abs() > 1e-9 {
                let a0 = -cl.intercept / cl.slope;
                d.alpha_zero_lift = Some(a0.to_degrees());
                d.cm0 = Some(cm.intercept + cm.slope * a0);
                let margin = -cm.slope / cl.slope;
                d.static_margin = Some(margin);
                d.x_np = Some(dot(rv.moment_point, axes(&p.study).x) + margin * rv.c_ref);
            }
        }
        if let Some(polar) = fit_line(&lin.iter().map(|r| (r.cl * r.cl, r.cd)).collect::<Vec<_>>()) {
            d.cd0 = Some(polar.intercept);
            d.k = Some(polar.slope);
            d.polar_r2 = Some(polar.r2);
            let ar = rv.b_ref * rv.b_ref / rv.s_ref.max(1e-12);
            if polar.slope > 1e-9 && ar > 0.0 {
                d.oswald = Some(1.0 / (PI * ar * polar.slope));
            }
        }
    }
    d.best_ld = a.iter().filter(|r| r.cd > 1e-9).map(|r| (r.cl / r.cd, r.alpha)).max_by(|x, y| x.0.total_cmp(&y.0));
    if let Some((k, top)) = a.iter().enumerate().max_by(|x, y| x.1.cl.total_cmp(&y.1.cl)) {
        if k > 0 && k + 1 < a.len() {
            d.cl_max = Some((top.cl, top.alpha));
        }
    }
    let b = beta_rows(rows, p);
    if p.study.beta.on && b.len() >= 2 {
        let line = |pick: fn(&Row) -> f64| fit_line(&b.iter().map(|r| (r.beta.to_radians(), pick(r))).collect::<Vec<_>>());
        d.cn_beta = line(|r| r.cn);
        d.croll_beta = line(|r| r.croll);
        d.cy_beta = line(|r| r.cy);
    }
    d
}

/// Loads at a point, for tests and the guide: coefficient → force helper kept
/// next to the conventions it follows.
#[allow(dead_code)]
pub fn force_from(cl: f64, cd: f64, q_s: f64, alpha_deg: f64, beta_deg: f64) -> P3 {
    add(scale(lift_dir(&Axes::default(), alpha_deg), cl * q_s), scale(flow_dir(&Axes::default(), alpha_deg, beta_deg), cd * q_s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{template_wing, RunMode};

    #[test]
    fn spread_keeps_the_total_and_leaves_no_gaps() {
        // 5 wide panels over 32 strips: every strip gets its share, the sum is kept
        let mut bins = vec![0.0; 32];
        for k in 0..5 {
            spread(&mut bins, -4.0, 4.0, -4.0 + 1.6 * k as f64, -4.0 + 1.6 * (k + 1) as f64, 10.0);
        }
        assert!((bins.iter().sum::<f64>() - 50.0).abs() < 1e-9);
        assert!(bins.iter().all(|b| (b - 50.0 / 32.0).abs() < 1e-9), "{bins:?}");
        // a panel with no width, and one that pokes past the end, still lose nothing
        let mut bins = vec![0.0; 4];
        spread(&mut bins, 0.0, 4.0, 2.5, 2.5, 3.0);
        spread(&mut bins, 0.0, 4.0, 3.5, 4.0, 1.0);
        assert_eq!(bins, vec![0.0, 0.0, 3.0, 1.0]);
    }

    #[test]
    fn points_do_not_repeat() {
        let mut p = template_wing();
        p.study.alpha = Range { on: true, from: 0.0, to: 4.0, n: 3 };
        p.study.beta = Range { on: true, from: -2.0, to: 2.0, n: 3 };
        p.study.alpha0 = 2.0;
        // (2, 0) is in both sweeps
        let pts = points(&p);
        assert_eq!(pts.len(), 5, "{pts:?}");
        assert!(pts.iter().all(|x| (x.speed - 30.0).abs() < 1e-12));
        assert_eq!(label(&Point { alpha: -2.5, beta: 1.0, speed: 30.0 }), "am02.50_bp01.00_u30.00");
    }

    #[test]
    fn free_stream_and_lift_are_perpendicular() {
        for (a, b) in [(0.0, 0.0), (5.0, 0.0), (8.0, -6.0), (-3.0, 10.0)] {
            // a model built nose along -y with z down: wind along +y, up is -z
        let s = Study { wind_axis: [0.0, 3.0, 0.0], up_axis: [0.0, 0.4, -2.0], ..Default::default() };
        let ax = axes(&s);
        assert_eq!((ax.x, ax.z), ([0.0, 1.0, 0.0], [0.0, 0.0, -1.0]));
        assert!(dot(ax.y, [1.0, 0.0, 0.0]).abs() > 0.999 && dot(cross(ax.x, ax.y), ax.z) > 0.999, "right-handed: {ax:?}");
        let up10 = flow_dir(&ax, 10.0, 0.0);
        assert!(up10[2] < 0.0 && up10[1] > 0.9 && dot(up10, lift_dir(&ax, 10.0)).abs() < 1e-12);
        assert_eq!(axes(&Study { wind_axis: [0.0; 3], ..Default::default() }), Axes::default());
        assert_eq!(axes(&Study { up_axis: [2.0, 0.0, 0.0], ..Default::default() }), Axes::default());
        let (d, l) = (flow_dir(&Axes::default(), a, b), lift_dir(&Axes::default(), a));
            assert!((dot(d, d) - 1.0).abs() < 1e-12 && (dot(l, l) - 1.0).abs() < 1e-12);
            // exactly perpendicular without sideslip; sideslip leaves the lift axis in the symmetry plane
            assert!(dot(d, l).abs() < 1e-12, "{a} {b}");
        }
        let f = force_from(1.0, 0.0, 1.0, 5.0, 0.0);
        assert!(f[2] > 0.99 && f[0] < 0.0);
    }

    #[test]
    fn derivatives_of_a_known_polar() {
        let mut p = template_wing();
        p.refvals.moment_point = [0.25, 0.0, 0.0];
        p.study.beta = Range { on: true, from: -4.0, to: 4.0, n: 3 };
        p.study.alpha0 = 2.0;
        let ar = 8.0 * 8.0 / 8.0;
        let k = 1.0 / (PI * ar * 0.8);
        let mut rows = vec![];
        for a in [-2.0f64, 0.0, 2.0, 4.0, 6.0] {
            let cl = 4.5 * (a + 1.5).to_radians();
            rows.push(Row { alpha: a, beta: 0.0, speed: 30.0, cl, cd: 0.01 + k * cl * cl, cm: 0.02 - 0.12 * cl, ..Default::default() });
        }
        for b in [-4.0f64, 4.0] {
            let br = b.to_radians();
            rows.push(Row { alpha: 2.0, beta: b, speed: 30.0, cn: 0.08 * br, croll: -0.05 * br, cy: -0.3 * br, ..Default::default() });
        }
        let d = derive(&rows, &p);
        assert!((d.cl_alpha.unwrap().slope - 4.5).abs() < 1e-9 && (d.alpha_zero_lift.unwrap() + 1.5).abs() < 1e-9);
        assert!((d.static_margin.unwrap() - 0.12).abs() < 1e-9 && (d.x_np.unwrap() - 0.37).abs() < 1e-9);
        assert!((d.cm0.unwrap() - 0.02).abs() < 1e-9);
        assert!((d.cd0.unwrap() - 0.01).abs() < 1e-9 && (d.oswald.unwrap() - 0.8).abs() < 1e-9);
        assert!(d.cl_max.is_none(), "the curve never turns over");
        // the sideslip sweep borrows its middle point from the alpha sweep (cn = 0 there)
        assert!((d.cn_beta.unwrap().slope - 0.08).abs() < 1e-9 && (d.croll_beta.unwrap().slope + 0.05).abs() < 1e-9);
        assert!(d.best_ld.unwrap().0 > 10.0);
        assert!(csv(&rows).lines().count() == rows.len() + 1);
    }

    #[test]
    fn demo_sweep_point_gives_more_lift_at_more_incidence() {
        let dir = std::env::temp_dir().join(format!("dustbench_sweep_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = template_wing();
        p.runner.mode = RunMode::Demo;
        p.path = Some(dir.clone());
        p.set("tend", Val::Real(0.1));
        p.components[0].nelem_chord = 4;
        p.components[0].regions[0].nelem_span = 4;
        let stop = std::sync::atomic::AtomicBool::new(false);
        let mut cls = vec![];
        for a in [0.0, 4.0] {
            let pt = Point { alpha: a, beta: 0.0, speed: 30.0 };
            let case = case_for(&p, &pt);
            dustio::write_case(&case).unwrap();
            for stage in [crate::runner::Stage::Pre, crate::runner::Stage::Solver] {
                crate::demo::run(&case, stage, &|_| {}, &stop, 0).unwrap();
            }
            let row = evaluate(&case, &p, &pt).unwrap();
            assert!(row.demo && row.averaged >= 1 && row.span.len() == BINS);
            cls.push(row.cl);
        }
        assert!(cls[1] > cls[0] + 0.05, "{cls:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
