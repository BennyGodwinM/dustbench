//! Demo runner: a stand-in for DUST that needs nothing installed.
//!
//! It writes files in DUST's layout (geometry, results, integral loads) so
//! every part of the GUI can be tried, but the numbers are SYNTHETIC: a
//! closed-form pressure guess with a start-up transient and a wake that is
//! simply carried along. It solves no flow equations and must never be read
//! as an aerodynamic result. Every log it prints says so.

use crate::coupling::{self, BodyState};
use crate::dustio;
use crate::mesher::{self, add, cross, dot, norm, quad_area_normal, quad_center, scale, sub, unit, Mesh, Xf, NO_VERT, P3};
use crate::model::{Component, Project};
use crate::results;
use crate::runner::Stage;
use hdf5_pure::{FileBuilder, FormatError, GroupBuilder};
use std::f64::consts::PI;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Wall time a demo solver run is stretched to, so the live view has something to show.
pub const PACE_MS: u64 = 12_000;
pub const NOTICE: &str = "DEMO MODE: synthetic data from the GUI's built-in stand-in, NOT a DUST result.";
const MAX_PARTICLES: usize = 40_000;

struct Inst {
    name: String,
    el_type: String,
    tag: String,
    blade: usize,
    /// moved by the structural model (coupled runs)
    coupled: bool,
    mesh: Mesh,
    /// (first point index, station fraction 0..1) of each trailing-edge point, grouped in runs
    te: Vec<Vec<(usize, f64)>>,
}

/// Pose of a frame at time `t`. Only rotor multiplicity moves; `t = 0` matches the mesh preview.
fn pose(p: &Project, tag: &str, blade: usize, t: f64) -> Xf {
    let base = mesher::frame_pose(p, tag);
    match p.reference(tag) {
        Some(r) if r.multiple && r.mult.n_blades > 0 => {
            let psi = r.mult.psi_0.to_radians() - 2.0 * PI * blade as f64 / r.mult.n_blades as f64 + r.mult.rot_rate * t;
            let mut b = Xf::axis_angle(r.mult.rot_axis, psi);
            b.o = b.rot([0.0, r.mult.hub_offset, 0.0]);
            base.then(&b)
        }
        _ => base,
    }
}

/// Hub centre and angular velocity (global) of a rotor frame.
fn spin(p: &Project, tag: &str) -> Option<(P3, P3)> {
    let r = p.reference(tag).filter(|r| r.multiple && r.mult.n_blades > 0 && r.mult.rot_rate != 0.0)?;
    let base = mesher::frame_pose(p, tag);
    Some((base.o, scale(base.rot(unit(r.mult.rot_axis)), r.mult.rot_rate)))
}

fn points_per_section(c: &Component) -> usize {
    if c.el_type == "p" {
        2 * c.nelem_chord + 1
    } else {
        c.nelem_chord + 1
    }
}

/// Trailing-edge points: in each section the point furthest aft along the chord.
fn trailing_edge(c: &Component, mesh: &Mesh) -> Vec<Vec<(usize, f64)>> {
    let npc = points_per_section(c).max(2);
    let n_sta = mesh.points.len() / npc;
    let halves = if c.mesh_symmetry { 2 } else { 1 };
    let per = n_sta / halves;
    if per < 2 || n_sta * npc != mesh.points.len() {
        return vec![];
    }
    (0..halves)
        .map(|h| {
            (0..per)
                .map(|s| {
                    let first = (h * per + s) * npc;
                    let sec = &mesh.points[first..first + npc];
                    let lo = sec.iter().map(|q| q[0]).fold(f64::MAX, f64::min);
                    let k = (0..npc).max_by(|a, b| (sec[*a][0] - lo).total_cmp(&(sec[*b][0] - lo))).unwrap_or(0);
                    (first + k, s as f64 / (per - 1) as f64)
                })
                .collect()
        })
        .collect()
}

fn instances(p: &Project, emit: &dyn Fn(String)) -> Result<Vec<Inst>, String> {
    let mut out = vec![];
    for c in &p.components {
        if !c.is_parametric() {
            emit(format!(" demo: component '{}' uses a mesh file, which the demo cannot read: skipped", c.name));
            continue;
        }
        let (mesh, warnings) = mesher::build_component(c, p.path.as_deref());
        for w in warnings {
            emit(format!(" demo: {w}"));
        }
        if mesh.quads.is_empty() {
            emit(format!(" demo: component '{}' has no elements: skipped", c.name));
            continue;
        }
        let n = mesher::instances(p, &c.ref_tag).len();
        let te = trailing_edge(c, &mesh);
        for blade in 0..n {
            out.push(Inst {
                name: if n > 1 { format!("{}__{:02}", c.name, blade + 1) } else { c.name.clone() },
                el_type: c.el_type.clone(),
                tag: c.ref_tag.clone(),
                blade,
                coupled: p.coupling.enabled && p.coupling.comp(&c.name).is_some(),
                mesh: mesh.clone(),
                te: te.clone(),
            });
        }
    }
    if out.is_empty() {
        return Err("The demo needs at least one parametric component with elements.".into());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// HDF5 output in DUST's layout
// ---------------------------------------------------------------------------

fn flat(points: &[P3]) -> Vec<f64> {
    points.iter().flatten().copied().collect()
}

fn put_points(g: &mut GroupBuilder, name: &str, pts: &[P3]) {
    if !pts.is_empty() {
        g.create_dataset(name).with_f64_data(&flat(pts)).with_shape(&[pts.len() as u64, 3]);
    }
}

fn put_text(g: &mut GroupBuilder, name: &str, value: &str) -> Result<(), FormatError> {
    g.create_dataset(name).with_ascii_strings(&[value])?;
    Ok(())
}

fn put_geometry(g: &mut GroupBuilder, mesh: &Mesh) -> Result<(), FormatError> {
    g.create_group_with("Geometry", |gg| {
        put_points(gg, "rr", &mesh.points);
        // one-based node numbers, 0 for the missing fourth node of a triangle
        let ee: Vec<i32> = mesh.quads.iter().flatten().map(|v| if *v == NO_VERT { 0 } else { *v as i32 + 1 }).collect();
        gg.create_dataset("ee").with_i32_data(&ee).with_shape(&[mesh.quads.len() as u64, 4]);
        Ok(())
    })
}

fn save(builder: FileBuilder, path: &Path) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
    }
    // write beside the target, then rename: a reader never sees half a file
    let tmp = path.with_extension("h5.part");
    builder.write(&tmp).map_err(|e| format!("Cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Cannot write {}: {e}", path.display()))
}

/// `(name, element type, reference tag, mesh in the component's own frame)`
pub fn write_geo(path: &Path, comps: &[(String, String, String, Mesh)]) -> Result<(), String> {
    let mut b = FileBuilder::new();
    b.create_group_with("Components", |g| {
        g.create_dataset("NComponents").with_i32_data(&[comps.len() as i32]);
        for (i, (name, el_type, ref_tag, mesh)) in comps.iter().enumerate() {
            g.create_group_with(&format!("Comp{:03}", i + 1), |c| {
                put_text(c, "CompName", name)?;
                put_text(c, "ElType", el_type)?;
                put_text(c, "RefTag", ref_tag)?;
                put_geometry(c, mesh)
            })?;
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    save(b, path)
}

struct CompOut {
    name: String,
    tag: String,
    pose: Xf,
    rr: Vec<P3>,
    vort: Vec<f64>,
    pres: Vec<f64>,
    df: Vec<P3>,
}

struct FrameOut {
    time: f64,
    u_inf: P3,
    p_inf: f64,
    rho: f64,
    comps: Vec<CompOut>,
    particles: Vec<P3>,
    particle_vort: Vec<P3>,
    wake_rows: Vec<Vec<P3>>,
    stripes: Vec<[i32; 2]>,
}

fn write_result(path: &Path, f: &FrameOut, detailed_geo: bool) -> Result<(), String> {
    let mut b = FileBuilder::new();
    b.create_dataset("time").with_f64_data(&[f.time]);
    (|| -> Result<(), hdf5_pure::Error> {
        b.create_group_with("Parameters", |g| {
            g.create_dataset("u_inf").with_f64_data(&f.u_inf);
            g.create_dataset("P_inf").with_f64_data(&[f.p_inf]);
            g.create_dataset("rho_inf").with_f64_data(&[f.rho]);
            Ok(())
        })?;
        b.create_group_with("Components", |g| {
            g.create_dataset("NComponents").with_i32_data(&[f.comps.len() as i32]);
            for (i, c) in f.comps.iter().enumerate() {
                g.create_group_with(&format!("Comp{:03}", i + 1), |cg| {
                    put_text(cg, "CompName", &c.name)?;
                    put_text(cg, "RefTag", &c.tag)?;
                    cg.create_dataset("RefId").with_i32_data(&[i as i32 + 1]);
                    cg.create_group_with("Solution", |s| {
                        s.create_dataset("Vort").with_f64_data(&c.vort);
                        s.create_dataset("Pres").with_f64_data(&c.pres);
                        put_points(s, "dF", &c.df);
                        Ok(())
                    })?;
                    if detailed_geo {
                        cg.create_group_with("Geometry", |gg| {
                            put_points(gg, "rr", &c.rr);
                            Ok(())
                        })?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })?;
        b.create_group_with("References", |g| {
            let poses = std::iter::once(("0".to_string(), Xf::IDENTITY)).chain(f.comps.iter().map(|c| (c.name.clone(), c.pose)));
            for (i, (tag, x)) in poses.enumerate() {
                g.create_group_with(&format!("Ref{i:03}"), |rg| {
                    put_text(rg, "Tag", &tag)?;
                    // Fortran R(i, j) lands at file position [j][i]
                    let r: Vec<f64> = (0..9).map(|k| x.r[k % 3][k / 3]).collect();
                    rg.create_dataset("R").with_f64_data(&r).with_shape(&[3, 3]);
                    rg.create_dataset("Offset").with_f64_data(&x.o);
                    Ok(())
                })?;
            }
            Ok(())
        })?;
        if !f.particles.is_empty() {
            b.create_group_with("ParticleWake", |g| {
                put_points(g, "WakePoints", &f.particles);
                put_points(g, "WakeVort", &f.particle_vort);
                Ok(())
            })?;
        }
        if f.wake_rows.len() > 1 && !f.stripes.is_empty() {
            b.create_group_with("PanelWake", |g| {
                let n_pts = f.wake_rows[0].len() as u64;
                let data: Vec<f64> = f.wake_rows.iter().flatten().flatten().copied().collect();
                g.create_dataset("WakePoints").with_f64_data(&data).with_shape(&[f.wake_rows.len() as u64, n_pts, 3]);
                let sp: Vec<i32> = f.stripes.iter().flatten().copied().collect();
                g.create_dataset("StartPoints").with_i32_data(&sp).with_shape(&[f.stripes.len() as u64, 2]);
                Ok(())
            })?;
        }
        Ok(())
    })()
    .map_err(|e| e.to_string())?;
    save(b, path)
}

// ---------------------------------------------------------------------------
// the synthetic "solution"
// ---------------------------------------------------------------------------

/// Start-up transient borrowed from Wagner's indicial lift curve, stretched over the run.
fn build_up(progress: f64) -> f64 {
    // not held at 1: when the end time is not a whole number of steps the last
    // step runs past it, and a curve held there would put a kink in the history
    let s = 60.0 * progress.max(0.0);
    1.0 - 0.165 * (-0.0455 * s).exp() - 0.335 * (-0.3 * s).exp()
}

struct Setup<'a> {
    p: &'a Project,
    insts: Vec<Inst>,
    t0: f64,
    t1: f64,
    dt: f64,
    u_inf: P3,
    rho: f64,
    p_inf: f64,
    wake_rows: usize,
    /// coupled runs: state of the structural body at every step, starting at `t0`
    body: Vec<BodyState>,
}

impl Setup<'_> {
    fn progress(&self, t: f64) -> f64 {
        (t - self.t0) / (self.t1 - self.t0).max(1e-12)
    }

    /// Where an instance is at time `t`: its frame, then the body motion if it is coupled.
    fn pose_of(&self, inst: &Inst, t: f64) -> Xf {
        let x = pose(self.p, &inst.tag, inst.blade, t);
        if !inst.coupled || self.body.is_empty() {
            return x;
        }
        let k = (((t - self.t0) / self.dt).round().max(0.0) as usize).min(self.body.len() - 1);
        let s = &self.body[k];
        let (node, theta) = (self.p.coupling.node, [s[3], s[4], s[5]]);
        // global' = node + d + R (global - node)
        let mut m = if norm(theta) > 1e-14 { Xf::axis_angle(theta, norm(theta)) } else { Xf::IDENTITY };
        m.o = sub(add(node, [s[0], s[1], s[2]]), m.rot(node));
        m.then(&x)
    }

    /// Velocity the wake is carried with: the free stream, plus a downwash guess for rotors.
    fn carry(&self, inst: &Inst) -> P3 {
        match spin(self.p, &inst.tag) {
            Some((centre, omega)) => {
                let axis = unit(omega);
                let x0 = pose(self.p, &inst.tag, inst.blade, 0.0);
                let radius = inst
                    .te
                    .iter()
                    .flatten()
                    .map(|(i, _)| {
                        let d = sub(x0.apply(inst.mesh.points[*i]), centre);
                        norm(sub(d, scale(axis, dot(d, axis))))
                    })
                    .fold(0.0, f64::max);
                add(self.u_inf, scale(axis, -0.06 * norm(omega) * radius))
            }
            None => self.u_inf,
        }
    }

    fn frame(&self, t: f64) -> FrameOut {
        let k = build_up(self.progress(t));
        let mut out = FrameOut {
            time: t,
            u_inf: self.u_inf,
            p_inf: self.p_inf,
            rho: self.rho,
            comps: vec![],
            particles: vec![],
            particle_vort: vec![],
            wake_rows: vec![vec![]; self.wake_rows + 1],
            stripes: vec![],
        };
        let n_te: usize = self.insts.iter().map(|i| i.te.iter().map(Vec::len).sum::<usize>()).sum();
        let steps_done = ((t - self.t0) / self.dt).round().max(0.0) as usize;
        let emitted = steps_done.saturating_sub(self.wake_rows);
        let stride = (emitted * n_te).div_ceil(MAX_PARTICLES).max(1);

        for inst in &self.insts {
            let x = self.pose_of(inst, t);
            let rotor = spin(self.p, &inst.tag);
            let global = Mesh { points: inst.mesh.points.iter().map(|q| x.apply(*q)).collect(), quads: inst.mesh.quads.clone() };
            let mut c = CompOut { name: inst.name.clone(), tag: inst.tag.clone(), pose: x, rr: vec![], vort: vec![], pres: vec![], df: vec![] };
            for q in &global.quads {
                let (area, n) = quad_area_normal(&global, q);
                let centre = quad_center(&global, q);
                let v = match rotor {
                    Some((hub, omega)) => sub(self.u_inf, cross(omega, sub(centre, hub))),
                    None => self.u_inf,
                };
                let speed = norm(v);
                let (qdyn, s) = if speed > 1e-9 { (0.5 * self.rho * speed * speed, dot(n, scale(v, 1.0 / speed))) } else { (0.0, 0.0) };
                if inst.el_type == "p" {
                    // closed surface: pressure up where the surface faces the flow, suction behind
                    let cp = (-2.0 * k * s).min(1.0);
                    c.pres.push(self.p_inf + cp * qdyn);
                    c.df.push(scale(n, -cp * qdyn * area));
                } else {
                    // open lifting surface: pressure jump across it
                    let jump = 4.0 * k * s * qdyn;
                    c.pres.push(jump);
                    c.df.push(scale(n, jump * area));
                }
                c.vort.push(k * speed * s * area.sqrt());
            }

            // wake: rows of trailing-edge points for the panel sheet, then particles
            let carry = self.carry(inst);
            let te_at = |i: usize, when: f64| -> P3 {
                let born = when.max(self.t0);
                add(self.pose_of(inst, born).apply(inst.mesh.points[i]), scale(carry, t - born))
            };
            let scale_v = norm(carry).max(match rotor {
                Some((_, omega)) => norm(omega),
                None => 0.0,
            });
            for run in &inst.te {
                let first = out.wake_rows[0].len() as i32;
                for (row, points) in out.wake_rows.iter_mut().enumerate() {
                    points.extend(run.iter().map(|(i, _)| te_at(*i, t - row as f64 * self.dt)));
                }
                out.stripes.extend((0..run.len().saturating_sub(1) as i32).map(|j| [first + j + 1, first + j + 2]));
                for step in (0..emitted).step_by(stride) {
                    let born = self.t0 + step as f64 * self.dt;
                    let strength = build_up(self.progress(born)) * scale_v;
                    for (i, eta) in run {
                        out.particles.push(te_at(*i, born));
                        // stronger towards the ends of the span, where the loading falls off
                        out.particle_vort.push(scale(unit(carry), strength * (0.15 + (2.0 * eta - 1.0).abs().powi(4))));
                    }
                }
            }
            c.rr = global.points;
            out.comps.push(c);
        }
        out
    }
}

fn setup<'a>(p: &'a Project, emit: &dyn Fn(String)) -> Result<Setup<'a>, String> {
    let (t0, t1, dt) = (p.real("tstart").unwrap_or(0.0), p.real("tend").unwrap_or(0.0), p.real("dt").unwrap_or(0.0));
    if dustio::n_steps(p) == 0 {
        return Err("Time settings are incomplete: set start, end and time step on the Solver page.".into());
    }
    let n_wake = p.sim.get("n_wake_panels").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(1.0, 20.0) as usize;
    Ok(Setup {
        p,
        insts: instances(p, emit)?,
        t0,
        t1,
        dt,
        u_inf: p.vec3("u_inf").unwrap_or([1.0, 0.0, 0.0]),
        rho: p.real("rho_inf").unwrap_or(1.225),
        p_inf: p.real("P_inf").unwrap_or(101325.0),
        wake_rows: n_wake,
        body: if p.coupling.enabled { coupling::demo_states(p, dustio::n_steps(p)) } else { vec![] },
    })
}

/// Coupled demo runs: the body motion in MBDyn's file layout, for the Dynamics tab.
fn write_body_motion(s: &Setup, steps: usize) -> Result<(), String> {
    if s.body.is_empty() {
        return Ok(());
    }
    let n = (steps + 1).min(s.body.len());
    let time: Vec<f64> = (0..n).map(|k| s.t0 + k as f64 * s.dt).collect();
    let states: Vec<[f64; 12]> = s.body[..n].iter().map(|b| coupling::absolute(&s.p.coupling, b)).collect();
    let (mov, out) = coupling::motion_files(s.p);
    coupling::write_motion(&mov, &out, coupling::body_label(), &time, &states)
}

// ---------------------------------------------------------------------------
// the three stages
// ---------------------------------------------------------------------------

pub fn run(p: &Project, stage: Stage, emit: &dyn Fn(String), stop: &AtomicBool, pace_ms: u64) -> Result<String, String> {
    emit(format!(" {NOTICE}"));
    match stage {
        Stage::Pre => pre(p, emit),
        Stage::Solver => solver(p, emit, stop, pace_ms),
        Stage::Post => post(p, emit),
    }
}

fn pre(p: &Project, emit: &dyn Fn(String)) -> Result<String, String> {
    let mut comps = vec![];
    for c in p.components.iter().filter(|c| c.is_parametric()) {
        let (mesh, warnings) = mesher::build_component(c, p.path.as_deref());
        for w in warnings {
            emit(format!(" demo: {w}"));
        }
        emit(format!(" component {:<16} {:>6} points {:>6} elements", c.name, mesh.points.len(), mesh.quads.len()));
        comps.push((c.name.clone(), c.el_type.clone(), c.ref_tag.clone(), mesh));
    }
    if comps.is_empty() {
        return Err("The demo needs at least one parametric component.".into());
    }
    let path = p.abs(&p.pre_output);
    write_geo(&path, &comps)?;
    emit(format!(" wrote {}", path.display()));
    Ok("Demo preprocessor finished (synthetic stand-in).".into())
}

fn solver(p: &Project, emit: &dyn Fn(String), stop: &AtomicBool, pace_ms: u64) -> Result<String, String> {
    let s = setup(p, emit)?;
    let n = dustio::n_steps(p);
    let base = p.abs(&p.basename());
    let file = |suffix: &str| -> std::path::PathBuf {
        let mut name = base.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        base.with_file_name(name)
    };
    let geo: Vec<_> = s.insts.iter().map(|i| (i.name.clone(), i.el_type.clone(), i.tag.clone(), i.mesh.clone())).collect();
    write_geo(&file("_geo.h5"), &geo)?;
    emit(" >>>>>> demo solver beginning >>>>>>".into());
    let elements = s.insts.iter().map(|i| i.mesh.quads.len()).sum::<usize>();
    emit(format!(" {}, {}", crate::widgets::plural(s.insts.len(), "component", "components"), crate::widgets::plural(elements, "element", "elements")));

    let detailed = p.flag("output_detailed_geo");
    let dt_out = p.real("dt_out").unwrap_or(s.dt).max(s.dt);
    let sleep = if pace_ms == 0 { 0 } else { (pace_ms / n as u64).clamp(4, 80) };
    let mut written = 0;
    let mut next_out = s.t0 + dt_out;
    let write = |t: f64, written: &mut usize| -> Result<(), String> {
        *written += 1;
        write_result(&file(&format!("_res_{:04}.h5", *written)), &s.frame(t), detailed)?;
        emit(format!(" output {:04} written, time {:.6}", *written, t));
        Ok(())
    };
    if p.flag("output_start") {
        write(s.t0, &mut written)?;
    }
    for it in 1..=n {
        if stop.load(Ordering::Relaxed) {
            write_body_motion(&s, it - 1)?;
            return Err(format!("Stopped at step {} of {n}.", it - 1));
        }
        let t = s.t0 + it as f64 * s.dt;
        emit(format!(" --> Step {it} of {n} simulation time: {t:.6}"));
        if sleep > 0 {
            std::thread::sleep(Duration::from_millis(sleep));
        }
        if t >= next_out - 1e-9 * dt_out {
            write(t, &mut written)?;
            next_out += dt_out;
        }
    }
    if !s.body.is_empty() {
        write_body_motion(&s, n)?;
        emit(format!(" demo: made-up body motion written to {}.mov (NOT an MBDyn result)", p.coupling.mbd_output(&p.name)));
        if coupling::demo_ran_away(&s.body) {
            emit(" demo: the body left the small-motion range (it diverged or fluttered) and was held where it was".into());
        }
    }
    emit(" <<<<<< demo solver end <<<<<<".into());
    emit(format!(" {NOTICE}"));
    Ok(format!("Demo solver finished: {}.", crate::widgets::plural(written, "synthetic result file", "synthetic result files")))
}

fn post(p: &Project, emit: &dyn Fn(String)) -> Result<String, String> {
    let files = dustio::result_files(p);
    if files.is_empty() {
        return Err("No result files yet: run the solver first.".into());
    }
    let base = p.abs(&p.basename());
    let geo_path = base.with_file_name(format!("{}_geo.h5", base.file_name().unwrap_or_default().to_string_lossy()));
    let geo = results::read_geo(&geo_path)?;
    let mut done = 0;
    for a in &p.analyses {
        if a.kind != "integral_loads" {
            emit(format!(" analysis '{}' ({}): not produced in demo mode", a.name, a.kind));
            continue;
        }
        let frame_of = mesher::frame_pose(p, &a.reference_tag);
        let last = if a.end_res > 0 { a.end_res } else { usize::MAX };
        let mut text = String::from("# Integral loads: demo mode, synthetic data, NOT a DUST result\n");
        text.push_str("#  t , Fx , Fy , Fz , Mx , My , Mz , ref_mat(9) , ref_off(3)\n");
        let mut rows = 0;
        for (idx, path) in files.iter().filter(|(i, _)| *i >= a.start_res.max(1) && *i <= last).step_by(a.step_res.max(1)) {
            let fr = results::read_frame(path, *idx, false)?;
            let sample = results::loads(&fr, &geo, frame_of.o);
            let mut total = results::Load::default();
            for (i, c) in fr.comps.iter().enumerate() {
                // a rotor's blades are named <component>__NN
                let owner = c.name.split("__").next().unwrap_or(&c.name);
                if a.components.is_empty() || a.components.iter().any(|n| n == owner || n == &c.name) {
                    total.f = add(total.f, sample.comps[i].f);
                    total.m = add(total.m, sample.comps[i].m);
                }
            }
            // express in the requested frame: columns of R are its axes
            let local = |v: P3| -> P3 { std::array::from_fn(|j| (0..3).map(|i| frame_of.r[i][j] * v[i]).sum()) };
            let (f, m) = (local(total.f), local(total.m));
            let mut nums = vec![fr.time, f[0], f[1], f[2], m[0], m[1], m[2]];
            nums.extend(mesher::orientation_of(&frame_of));
            nums.extend(frame_of.o);
            text.push_str(&nums.iter().map(|v| format!("{v:16.8E}")).collect::<Vec<_>>().join(" "));
            text.push('\n');
            rows += 1;
        }
        let out = p.abs(&format!("{}_{}.dat", p.post_basename, a.name));
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
        }
        std::fs::write(&out, text).map_err(|e| format!("Cannot write {}: {e}", out.display()))?;
        emit(format!(" analysis '{}': {} -> {}", a.name, crate::widgets::plural(rows, "row", "rows"), out.display()));
        done += 1;
    }
    Ok(format!("Demo post-processor finished: {done} of {} written (integral loads only).", crate::widgets::plural(p.analyses.len(), "analysis", "analyses")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{template_rotor, template_wing};
    use crate::schema::Val;

    fn case(name: &str, mut p: Project) -> Project {
        let dir = std::env::temp_dir().join(format!("dustgui_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        p.path = Some(dir);
        p
    }

    fn run_all(p: &Project) -> Vec<String> {
        let log = std::sync::Mutex::new(vec![]);
        let stop = AtomicBool::new(false);
        for stage in [Stage::Pre, Stage::Solver, Stage::Post] {
            run(p, stage, &|l| log.lock().unwrap().push(l), &stop, 0).unwrap();
        }
        log.into_inner().unwrap()
    }

    #[test]
    fn wing_demo_round_trips_through_hdf5() {
        let mut p = case("wing", template_wing());
        p.set("tend", Val::Real(0.2));
        p.set("output_detailed_geo", Val::Bool(true));
        p.analyses[0].reference_tag = "Wing".into(); // loads file in the pitched wing frame
        assert_eq!(dustio::n_steps(&template_wing()), 100);
        let log = run_all(&p);
        assert!(log.iter().any(|l| l.contains("DEMO MODE")));
        assert!(log.iter().any(|l| crate::runner::parse_step(l) == Some((20, 20, 0.2))));

        // geometry written by the demo preprocessor reads back as the mesher built it
        let (mesh, _) = mesher::build_component(&p.components[0], None);
        let pre = results::read_geo(&p.abs(&p.pre_output)).unwrap();
        assert_eq!((pre[0].name.as_str(), pre[0].el_type.as_str(), pre[0].ref_tag.as_str()), ("wing", "p", "Wing"));
        assert_eq!(pre[0].mesh.quads, mesh.quads);
        assert!(pre[0].mesh.points.iter().zip(&mesh.points).all(|(a, b)| norm(sub(*a, *b)) < 1e-12));

        let files = dustio::result_files(&p);
        assert_eq!(files.len(), dustio::expected_results(&p));
        let geo = results::read_geo(&p.abs("./Output/wing_geo.h5")).unwrap();
        let (idx, path) = files.last().unwrap();
        let fr = results::read_frame(path, *idx, true).unwrap();
        assert!((fr.time - 0.2).abs() < 1e-9);
        assert_eq!(fr.u_inf, [30.0, 0.0, 0.0]);
        assert_eq!(fr.comps[0].df.len(), mesh.quads.len());
        assert_eq!(fr.comps[0].pres.len(), mesh.quads.len());
        assert!(!fr.particles.is_empty() && fr.particles.len() == fr.particle_vort.len());
        assert!(!fr.panel_wake.quads.is_empty());

        // reference frame read back: 5 degrees nose up
        let x = fr.refs[fr.comps[0].ref_id];
        assert!((x.r[2][0] + 5f64.to_radians().sin()).abs() < 1e-12, "{:?}", x.r);
        // stored node positions agree with geometry moved by that frame
        let stored = results::comp_mesh(&fr, &geo, 0).unwrap();
        let mut no_rr = fr.clone();
        no_rr.comps[0].rr = None;
        let moved = results::comp_mesh(&no_rr, &geo, 0).unwrap();
        assert!(stored.points.iter().zip(&moved.points).all(|(a, b)| norm(sub(*a, *b)) < 1e-9));

        // lift is up and of a sensible size for a wing at 5 degrees
        let sample = results::loads(&fr, &geo, [0.0; 3]);
        let cl = sample.total.f[2] / (0.5 * 1.225 * 900.0 * 8.0);
        assert!(cl > 0.1 && cl < 0.8, "CL = {cl}");
        assert!(sample.total.f[1].abs() < 1e-6 * sample.total.f[2], "symmetric wing has no side force");

        // integral loads file agrees with the loads computed from the result files
        let dat = results::read_dat(&p.abs("./Postpro/wing_loads.dat")).unwrap();
        assert_eq!(dat.rows.len(), files.len());
        let last = dat.rows.last().unwrap();
        assert_eq!(last.len(), 19);
        // file is in the wing frame, pitched 5 degrees: rotate back to compare
        let fz = x.r[2][0] * last[1] + x.r[2][2] * last[3];
        assert!((fz - sample.total.f[2]).abs() < 1e-6 * sample.total.f[2].abs(), "{fz} vs {}", sample.total.f[2]);
        let _ = std::fs::remove_dir_all(p.path.unwrap());
    }

    #[test]
    fn rotor_demo_turns_the_blades_and_makes_thrust() {
        let mut p = case("rotor", template_rotor());
        p.set("tend", Val::Real(0.0349)); // 20 steps
        p.set("output_detailed_geo", Val::Bool(false));
        let _ = run_all(&p);
        let files = dustio::result_files(&p);
        let geo = results::read_geo(&p.abs("./Output/rotor_geo.h5")).unwrap();
        assert_eq!(geo.len(), 2, "one component per blade");
        let first = results::read_frame(&files[0].1, 1, false).unwrap();
        let last = results::read_frame(&files.last().unwrap().1, files.len(), true).unwrap();
        // no stored node positions here: the frames must carry the motion
        assert!(last.comps[0].rr.is_none());
        let (a, b) = (results::comp_mesh(&first, &geo, 0).unwrap(), results::comp_mesh(&last, &geo, 0).unwrap());
        let tip = a.points.len() - 1;
        // compare cosines: the blade has turned past half a revolution, where acos folds back
        // (in the rotor plane: the twisted tip sits slightly above it)
        let flat = |q: P3| [q[0], q[1], 0.0];
        let (pa, pb) = (flat(a.points[tip]), flat(b.points[tip]));
        let cos_turned = dot(pa, pb) / (norm(pa) * norm(pb));
        assert!((cos_turned - (100.0 * last.time).cos()).abs() < 1e-6, "cos {cos_turned} after {} s", last.time);
        assert!(b.points[tip][0] > 0.0, "positive rotation about z carries a blade on +y towards -x, then round to +x");
        let thrust = results::loads(&last, &geo, [0.0; 3]).total.f;
        assert!(thrust[2] > 0.0 && thrust[0].abs() < 1e-6 * thrust[2], "{thrust:?}");
        let _ = std::fs::remove_dir_all(p.path.unwrap());
    }

    #[test]
    fn t0_pose_matches_the_mesh_preview() {
        let p = template_rotor();
        for (k, x) in mesher::instances(&p, "Hub").iter().enumerate() {
            assert_eq!(*x, pose(&p, "Hub", k, 0.0));
        }
    }
}
