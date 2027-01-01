//! Readers for DUST's HDF5 files and the load calculations done by the GUI.
//!
//! Layout (from `src/io/mod_dust_io.f90` and `src/geo/mod_build_geo.f90`):
//!
//! * geometry file (`geo_input.h5`, `<basename>_geo.h5`):
//!   `Components/CompNNN/{CompName, ElType, RefTag, Geometry/{rr, ee}}`
//! * result file (`<basename>_res_NNNN.h5`):
//!   `time`, `Parameters/{u_inf, P_inf, rho_inf}`,
//!   `Components/CompNNN/{CompName, RefId, Solution/{Vort, Pres, dF}, [Geometry/rr]}`,
//!   `References/RefNNN/{R, Offset}`, `ParticleWake/{WakePoints, WakeVort}`,
//!   `PanelWake/{WakePoints, StartPoints}`
//!
//! DUST is Fortran, so an array declared `rr(3, n)` appears in the file with
//! shape `(n, 3)`: one row per point.

use crate::mesher::{add, cross, dot, norm, quad_center, scale, sub, unit, Mesh, Xf, NO_VERT, P3};
use hdf5_pure::File;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct GeoComp {
    pub name: String,
    pub el_type: String,
    pub ref_tag: String,
    /// Points in the component's own reference frame.
    pub mesh: Mesh,
}

#[derive(Clone, Debug, Default)]
pub struct CompFrame {
    pub name: String,
    pub ref_id: usize,
    /// Node positions in the global frame, when the result file stores them.
    pub rr: Option<Vec<P3>>,
    pub vort: Vec<f64>,
    pub pres: Vec<f64>,
    pub df: Vec<P3>,
}

#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub index: usize,
    pub time: f64,
    pub u_inf: P3,
    pub p_inf: f64,
    pub rho_inf: f64,
    pub comps: Vec<CompFrame>,
    pub refs: Vec<Xf>,
    pub particles: Vec<P3>,
    pub particle_vort: Vec<f64>,
    pub panel_wake: Mesh,
}

fn f64s(file: &File, path: &str) -> Option<(Vec<f64>, Vec<usize>)> {
    let ds = file.dataset(path).ok()?;
    let shape: Vec<usize> = ds.shape().ok()?.iter().map(|d| *d as usize).collect();
    Some((ds.read_f64().ok()?, shape))
}

fn ints(file: &File, path: &str) -> Option<(Vec<i64>, Vec<usize>)> {
    let ds = file.dataset(path).ok()?;
    let shape: Vec<usize> = ds.shape().ok()?.iter().map(|d| *d as usize).collect();
    let data = ds.read_i64().ok().or_else(|| ds.read_f64().ok().map(|v| v.iter().map(|x| x.round() as i64).collect()))?;
    Some((data, shape))
}

fn scalar(file: &File, path: &str) -> Option<f64> {
    f64s(file, path)?.0.first().copied()
}

fn string(file: &File, path: &str) -> Option<String> {
    let s = file.dataset(path).ok()?.read_string().ok()?;
    Some(s.first()?.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string())
}

/// Rows of `width` numbers; accepts `(n, width)` and the transposed `(width, n)`.
fn rows<const W: usize>(data: &[f64], shape: &[usize]) -> Vec<[f64; W]> {
    if shape.len() == 2 && shape[1] != W && shape[0] == W {
        let n = shape[1];
        return (0..n).map(|i| std::array::from_fn(|k| data[k * n + i])).collect();
    }
    data.chunks_exact(W).map(|c| std::array::from_fn(|k| c[k])).collect()
}

fn points(file: &File, path: &str) -> Option<Vec<P3>> {
    let (d, s) = f64s(file, path)?;
    Some(rows::<3>(&d, &s))
}

fn comp_groups(file: &File) -> Vec<String> {
    let mut names = file.group("Components").and_then(|g| g.groups()).unwrap_or_default();
    names.retain(|n| n.starts_with("Comp"));
    names.sort();
    names
}

pub fn read_geo(path: &Path) -> Result<Vec<GeoComp>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = vec![];
    for g in comp_groups(&file) {
        let base = format!("Components/{g}");
        let pts = points(&file, &format!("{base}/Geometry/rr")).unwrap_or_default();
        let mut quads = vec![];
        if let Some((d, s)) = ints(&file, &format!("{base}/Geometry/ee")) {
            let transposed = s.len() == 2 && s[1] != 4 && s[0] == 4;
            let ne = if transposed { s[1] } else { d.len() / 4 };
            for e in 0..ne {
                let q: [i64; 4] = std::array::from_fn(|k| if transposed { d[k * ne + e] } else { d[e * 4 + k] });
                // one-based in the file; 0 marks the missing fourth node of a triangle
                let v = q.map(|i| if i <= 0 || i as usize > pts.len() { NO_VERT } else { (i - 1) as u32 });
                if v[..3].iter().all(|x| *x != NO_VERT) {
                    quads.push(v);
                }
            }
        }
        out.push(GeoComp {
            name: string(&file, &format!("{base}/CompName")).unwrap_or_else(|| g.clone()),
            el_type: string(&file, &format!("{base}/ElType")).unwrap_or_default(),
            ref_tag: string(&file, &format!("{base}/RefTag")).unwrap_or_default(),
            mesh: Mesh { points: pts, quads },
        });
    }
    if out.is_empty() {
        return Err(format!("{}: no components found", path.display()));
    }
    Ok(out)
}

/// Read one result file. `wake = false` skips the (large) wake arrays.
pub fn read_frame(path: &Path, index: usize, wake: bool) -> Result<Frame, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut fr = Frame { index, ..Default::default() };
    fr.time = scalar(&file, "time").ok_or_else(|| format!("{}: no 'time' dataset", path.display()))?;
    if let Some((u, _)) = f64s(&file, "Parameters/u_inf") {
        if u.len() >= 3 {
            fr.u_inf = [u[0], u[1], u[2]];
        }
    }
    fr.p_inf = scalar(&file, "Parameters/P_inf").unwrap_or(101325.0);
    fr.rho_inf = scalar(&file, "Parameters/rho_inf").unwrap_or(1.225);

    for g in comp_groups(&file) {
        let base = format!("Components/{g}");
        fr.comps.push(CompFrame {
            name: string(&file, &format!("{base}/CompName")).unwrap_or_else(|| g.clone()),
            ref_id: ints(&file, &format!("{base}/RefId")).and_then(|(d, _)| d.first().copied()).unwrap_or(0).max(0) as usize,
            rr: points(&file, &format!("{base}/Geometry/rr")),
            vort: f64s(&file, &format!("{base}/Solution/Vort")).map(|x| x.0).unwrap_or_default(),
            pres: f64s(&file, &format!("{base}/Solution/Pres")).map(|x| x.0).unwrap_or_default(),
            df: points(&file, &format!("{base}/Solution/dF")).unwrap_or_default(),
        });
    }

    let mut ref_names = file.group("References").and_then(|g| g.groups()).unwrap_or_default();
    ref_names.retain(|n| n.starts_with("Ref"));
    ref_names.sort();
    for name in ref_names {
        let id: usize = name[3..].parse().unwrap_or(fr.refs.len());
        let mut x = Xf::IDENTITY;
        if let Some((r, _)) = f64s(&file, &format!("References/{name}/R")) {
            if r.len() == 9 {
                // Fortran R(i, j) is stored at file position [j][i]
                for i in 0..3 {
                    for j in 0..3 {
                        x.r[i][j] = r[j * 3 + i];
                    }
                }
            }
        }
        if let Some((o, _)) = f64s(&file, &format!("References/{name}/Offset")) {
            if o.len() >= 3 {
                x.o = [o[0], o[1], o[2]];
            }
        }
        if fr.refs.len() <= id {
            fr.refs.resize(id + 1, Xf::IDENTITY);
        }
        fr.refs[id] = x;
    }

    if wake {
        if let Some(p) = points(&file, "ParticleWake/WakePoints") {
            fr.particle_vort = points(&file, "ParticleWake/WakeVort").map(|v| v.iter().map(|x| norm(*x)).collect()).unwrap_or_default();
            fr.particle_vort.resize(p.len(), 0.0);
            fr.particles = p;
        }
        if let (Some((d, s)), Some((sp, sps))) = (f64s(&file, "PanelWake/WakePoints"), ints(&file, "PanelWake/StartPoints")) {
            // Fortran (3, n_te_points, n_rows) -> file (n_rows, n_te_points, 3)
            if s.len() == 3 && s[2] == 3 {
                let (n_rows, n_pts) = (s[0], s[1]);
                fr.panel_wake.points = d.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
                let n_stripes = if sps.len() == 2 && sps[1] == 2 { sps[0] } else { sp.len() / 2 };
                let transposed = sps.len() == 2 && sps[1] != 2 && sps[0] == 2;
                for st in 0..n_stripes {
                    let (a, b) = if transposed { (sp[st], sp[n_stripes + st]) } else { (sp[st * 2], sp[st * 2 + 1]) };
                    if a < 1 || b < 1 || a as usize > n_pts || b as usize > n_pts {
                        continue;
                    }
                    let (a, b) = ((a - 1) as usize, (b - 1) as usize);
                    for row in 0..n_rows.saturating_sub(1) {
                        let id = |r: usize, p: usize| (r * n_pts + p) as u32;
                        fr.panel_wake.quads.push([id(row, a), id(row, b), id(row + 1, b), id(row + 1, a)]);
                    }
                }
            }
        }
    }
    Ok(fr)
}

/// Mesh of component `i` in the global frame at this result: stored node
/// positions if present, else the geometry file moved by its reference frame.
pub fn comp_mesh(frame: &Frame, geo: &[GeoComp], i: usize) -> Option<Mesh> {
    let (g, c) = (geo.get(i)?, frame.comps.get(i)?);
    let points = match &c.rr {
        Some(rr) if rr.len() == g.mesh.points.len() => rr.clone(),
        _ => {
            let x = frame.refs.get(c.ref_id).copied().unwrap_or(Xf::IDENTITY);
            g.mesh.points.iter().map(|p| x.apply(*p)).collect()
        }
    };
    Some(Mesh { points, quads: g.mesh.quads.clone() })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub f: P3,
    pub m: P3,
}

#[derive(Clone, Debug, Default)]
pub struct LoadSample {
    pub index: usize,
    pub time: f64,
    pub comps: Vec<Load>,
    pub total: Load,
}

/// Integral loads in the global frame: F = Σ dF, M = Σ (centre − point) × dF.
/// Distributed element moments (`dMom`) are not included.
pub fn loads(frame: &Frame, geo: &[GeoComp], moment_point: P3) -> LoadSample {
    let mut s = LoadSample { index: frame.index, time: frame.time, ..Default::default() };
    for (i, c) in frame.comps.iter().enumerate() {
        let mut l = Load::default();
        let mesh = comp_mesh(frame, geo, i);
        for (e, df) in c.df.iter().enumerate() {
            l.f = add(l.f, *df);
            if let Some(q) = mesh.as_ref().and_then(|m| m.quads.get(e).map(|q| (m, q))) {
                l.m = add(l.m, cross(sub(quad_center(q.0, q.1), moment_point), *df));
            }
        }
        s.total.f = add(s.total.f, l.f);
        s.total.m = add(s.total.m, l.m);
        s.comps.push(l);
    }
    s
}

/// Wind axes: drag along the free stream, lift along `lift_axis` made
/// perpendicular to it, side force completing the right-handed set.
pub fn wind_axes(u_inf: P3, lift_axis: P3) -> Option<(P3, P3, P3)> {
    if norm(u_inf) < 1e-12 {
        return None;
    }
    let d = unit(u_inf);
    let l = sub(lift_axis, scale(d, dot(lift_axis, d)));
    if norm(l) < 1e-9 {
        return None;
    }
    let l = unit(l);
    Some((d, cross(l, d), l))
}

/// Change of the total force between consecutive samples, as a fraction of
/// the largest `|F|` the run has reached so far: the GUI's convergence
/// measure. First entry is `None`.
///
/// The largest force, not the current one, is the yardstick because a load
/// that settles at zero (a wing on springs coming to rest at no incidence)
/// would otherwise be divided by almost nothing and never look settled.
pub fn relative_change(history: &[LoadSample]) -> Vec<Option<f64>> {
    let mut out = vec![None; history.len().min(1)];
    let mut peak = history.first().map_or(0.0, |s| norm(s.total.f));
    for w in history.windows(2) {
        peak = peak.max(norm(w[1].total.f));
        out.push(Some(norm(sub(w[1].total.f, w[0].total.f)) / peak.max(1e-30)));
    }
    out
}

/// Mean and standard deviation of each force and moment component over the
/// samples with `time >= t_from`.
pub fn statistics(history: &[LoadSample], comp: Option<usize>, t_from: f64) -> Option<([f64; 6], [f64; 6], usize)> {
    let pick = |s: &LoadSample| -> Option<[f64; 6]> {
        let l = match comp {
            Some(i) => *s.comps.get(i)?,
            None => s.total,
        };
        Some([l.f[0], l.f[1], l.f[2], l.m[0], l.m[1], l.m[2]])
    };
    let rows: Vec<[f64; 6]> = history.iter().filter(|s| s.time >= t_from - 1e-12).filter_map(pick).collect();
    if rows.is_empty() {
        return None;
    }
    let n = rows.len() as f64;
    let mean: [f64; 6] = std::array::from_fn(|k| rows.iter().map(|r| r[k]).sum::<f64>() / n);
    let std: [f64; 6] = std::array::from_fn(|k| (rows.iter().map(|r| (r[k] - mean[k]).powi(2)).sum::<f64>() / n).sqrt());
    Some((mean, std, rows.len()))
}

// ---------------------------------------------------------------------------
// dust_post text output
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct DatTable {
    pub header: Vec<String>,
    /// Sectional files only: section centre coordinates along the span.
    pub y_cen: Vec<f64>,
    pub rows: Vec<Vec<f64>>,
}

impl DatTable {
    pub fn is_sectional(&self) -> bool {
        !self.y_cen.is_empty()
    }
}

/// Parse a `dust_post` `.dat` file (integral, sectional, probe output).
pub fn read_dat(path: &Path) -> Result<DatTable, String> {
    let text = String::from_utf8_lossy(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?).to_string();
    let mut t = DatTable::default();
    let mut n_sec: Option<usize> = None;
    let mut pre_rows = 0;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if let Some(h) = l.strip_prefix('#') {
            if let Some(pos) = h.find("n_sec") {
                n_sec = h[pos..].split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()).and_then(|s| s.parse().ok());
            }
            t.header.push(h.trim().to_string());
            continue;
        }
        let nums: Vec<f64> = l.split_whitespace().filter_map(|s| s.replace(['D', 'd'], "e").parse().ok()).collect();
        if nums.is_empty() {
            continue;
        }
        // sectional files start with three rows of n_sec values: y_cen, y_span, chord
        if let Some(n) = n_sec {
            if pre_rows < 3 && nums.len() == n {
                if pre_rows == 0 {
                    t.y_cen = nums;
                }
                pre_rows += 1;
                continue;
            }
        }
        t.rows.push(nums);
    }
    if t.rows.is_empty() {
        return Err(format!("{}: no numeric rows", path.display()));
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_accept_both_orientations() {
        let d = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        assert_eq!(rows::<3>(&d, &[2, 3]), vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        // (3, 2): x row, y row, z row
        assert_eq!(rows::<3>(&d, &[3, 2]), vec![[1.0, 3.0, 5.0], [2.0, 4.0, 6.0]]);
    }

    #[test]
    fn wind_axes_are_orthonormal() {
        let (d, s, l) = wind_axes([10.0, 0.0, 1.0], [0.0, 0.0, 1.0]).unwrap();
        assert!(dot(d, l).abs() < 1e-12 && dot(d, s).abs() < 1e-12 && dot(s, l).abs() < 1e-12);
        assert!(l[2] > 0.9 && s[1] > 0.99);
        assert!(wind_axes([0.0; 3], [0.0, 0.0, 1.0]).is_none());
    }

    #[test]
    fn loads_sum_forces_and_moments() {
        let mesh = Mesh { points: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]], quads: vec![[0, 1, 2, 3]] };
        let geo = vec![GeoComp { name: "a".into(), mesh, ..Default::default() }];
        let frame = Frame {
            comps: vec![CompFrame { df: vec![[0.0, 0.0, 3.0]], ..Default::default() }],
            refs: vec![Xf { o: [10.0, 0.0, 0.0], ..Xf::IDENTITY }],
            ..Default::default()
        };
        let s = loads(&frame, &geo, [10.0, 0.0, 0.0]);
        assert_eq!(s.total.f, [0.0, 0.0, 3.0]);
        // centre at (11, 1, 0); arm (1, 1, 0) x (0, 0, 3) = (3, -3, 0)
        assert_eq!(s.total.m, [3.0, -3.0, 0.0]);
    }

    #[test]
    fn convergence_measure() {
        let mk = |fz: f64| LoadSample { total: Load { f: [0.0, 0.0, fz], m: [0.0; 3] }, ..Default::default() };
        let h = vec![mk(1.0), mk(2.0), mk(2.0)];
        assert_eq!(relative_change(&h), vec![None, Some(0.5), Some(0.0)]);
        // a load that dies out around zero counts as settling: each swing is
        // measured against the largest force of the run, not against itself
        let decaying: Vec<LoadSample> = (0..200).map(|k| mk(100.0 * (-0.05 * k as f64).exp() * (0.7 * k as f64).cos())).collect();
        let change: Vec<f64> = relative_change(&decaying).into_iter().flatten().collect();
        assert!(change.iter().all(|c| *c <= 2.0));
        let (early, late) = (change[..20].iter().cloned().fold(0.0, f64::max), change[179..].iter().cloned().fold(0.0, f64::max));
        assert!(late < early * 1e-3, "early {early}, late {late}");
        let (mean, std, n) = statistics(&h, None, 0.0).unwrap();
        assert_eq!(n, 3);
        assert!((mean[2] - 5.0 / 3.0).abs() < 1e-12 && std[2] > 0.0);
    }

    #[test]
    fn parses_integral_and_sectional_dat() {
        let dir = std::env::temp_dir().join("dustgui_dat_test");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("loads.dat");
        std::fs::write(&f, " # Integral loads: N.components: 1\n #  t , Fx , Fy , Fz\n 0.0 1.0 2.0 3.0\n 0.1 1.5 2.5 3.5\n").unwrap();
        let t = read_dat(&f).unwrap();
        assert_eq!(t.rows.len(), 2);
        assert!(!t.is_sectional());
        let g = dir.join("sec.dat");
        std::fs::write(&g, "# Sectional load Fz\n# n_sec : 2 ; n_time : 1 . Next lines: y_cen , y_span , chord\n 0.5 1.5\n 1.0 1.0\n 0.4 0.4\n# t , sec(n_sec)\n 0.0 7.0 8.0 1 0 0 0 1 0 0 0 1 0 0 0\n").unwrap();
        let t = read_dat(&g).unwrap();
        assert_eq!(t.y_cen, vec![0.5, 1.5]);
        assert_eq!(t.rows.len(), 1);
        assert_eq!(&t.rows[0][..3], &[0.0, 7.0, 8.0]);
    }
}
