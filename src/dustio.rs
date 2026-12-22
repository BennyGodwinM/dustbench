//! Read and write DUST text input files: `dust_pre.in`, geometry files,
//! `References.in`, `dust.in`, `dust_post.in`.

use crate::model::*;
use crate::schema::{self, Kind, Val};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub const HEADER: &str = "! Written by Dustbench. Edit in the GUI; manual changes are overwritten.\n";
/// Present in every file the app writes, whatever its comment syntax.
const OURS: &str = "Written by Dustbench";

// ---------------------------------------------------------------------------
// Value formatting
// ---------------------------------------------------------------------------

/// Fortran-readable real: always has a decimal point or an exponent.
pub fn fnum(v: f64) -> String {
    if v == 0.0 {
        return "0.0".into();
    }
    let a = v.abs();
    if !(1e-4..1e7).contains(&a) {
        let s = format!("{v:e}"); // e.g. 1.8e-5, 1e-8
        let (m, e) = s.split_once('e').unwrap();
        let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
        return format!("{m}e{e}");
    }
    let s = format!("{v}");
    if s.contains('.') {
        s
    } else {
        format!("{s}.0")
    }
}

pub fn fvec(v: &[f64]) -> String {
    format!("(/{}/)", v.iter().map(|x| fnum(*x)).collect::<Vec<_>>().join(", "))
}

pub fn fivec(v: &[i64]) -> String {
    format!("(/{}/)", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "))
}

pub fn fbool(b: bool) -> &'static str {
    if b {
        "T"
    } else {
        "F"
    }
}

pub fn fval(v: &Val, kind: Kind) -> String {
    match (v, kind) {
        (Val::Bool(b), _) => fbool(*b).into(),
        (Val::Vec(x), Kind::IVec3) => fivec(&x.iter().map(|f| f.round() as i64).collect::<Vec<_>>()),
        (Val::Vec(x), _) => fvec(x),
        (Val::Int(i), Kind::Real) => fnum(*i as f64),
        (Val::Int(i), _) => i.to_string(),
        (Val::Real(r), Kind::Int) => (r.round() as i64).to_string(),
        (Val::Real(r), _) => fnum(*r),
        (Val::Str(s), _) => s.clone(),
    }
}

struct W(String, usize);
impl W {
    fn new() -> Self {
        W(HEADER.to_string(), 0)
    }
    fn kv(&mut self, key: &str, val: impl AsRef<str>) {
        let _ = writeln!(self.0, "{}{} = {}", " ".repeat(self.1), key, val.as_ref());
    }
    fn raw(&mut self, line: &str) {
        let _ = writeln!(self.0, "{}{}", " ".repeat(self.1), line);
    }
    fn open(&mut self, key: &str) {
        self.raw(&format!("{key} = {{"));
        self.1 += 2;
    }
    fn close(&mut self) {
        self.1 -= 2;
        self.raw("}");
    }
    /// The user's own lines, as typed: `keyword = value`, or a bare line such as the `}` of a block.
    fn extra(&mut self, items: &[(String, String)]) {
        for (k, v) in items {
            if v.is_empty() {
                self.raw(k);
            } else {
                self.kv(k, v);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Writers
// ---------------------------------------------------------------------------

pub fn write_pre(p: &Project) -> String {
    let mut w = W::new();
    for c in &p.components {
        w.kv("comp_name", &c.name);
        w.kv("geo_file", &c.geo_file);
        w.kv("ref_tag", &c.ref_tag);
        w.raw("");
    }
    w.kv("file_name", &p.pre_output);
    w.extra(&p.pre_extra);
    w.0
}

pub fn write_component(c: &Component) -> String {
    let mut w = W::new();
    w.raw(&format!("! component: {}", c.name));
    w.kv("mesh_file_type", &c.mesh_file_type);
    if !c.is_parametric() {
        w.kv("mesh_file", &c.mesh_file);
    }
    w.kv("el_type", &c.el_type);
    if !c.is_parametric() {
        if c.scaling_factor != 1.0 {
            w.kv("scaling_factor", fnum(c.scaling_factor));
        }
        if c.offset.iter().any(|x| *x != 0.0) {
            w.kv("offset", fvec(&c.offset));
        }
    }
    if c.mesh_symmetry {
        w.kv("mesh_symmetry", "T");
        w.kv("symmetry_point", fvec(&c.symmetry_point));
        w.kv("symmetry_normal", fvec(&c.symmetry_normal));
    }
    if c.mesh_mirror {
        w.kv("mesh_mirror", "T");
        w.kv("mirror_point", fvec(&c.mirror_point));
        w.kv("mirror_normal", fvec(&c.mirror_normal));
    }
    if c.is_parametric() {
        let ll = c.el_type == "l";
        if c.airfoil_table_correction && !ll {
            w.kv("airfoil_table_correction", "T");
        }
        if !ll {
            w.kv("nelem_chord", c.nelem_chord.to_string());
            w.kv("type_chord", &c.type_chord);
        }
        w.kv("starting_point", fvec(&c.starting_point));
        w.kv("reference_chord_fraction", fnum(c.reference_chord_fraction));
        if c.twist_linear_interpolation {
            w.kv("twist_linear_interpolation", "T");
        }
        for (i, s) in c.sections.iter().enumerate() {
            w.raw(&format!("\n! section {}", i + 1));
            w.kv("chord", fnum(s.chord));
            w.kv("twist", fnum(s.twist));
            if !ll {
                w.kv("airfoil", &s.airfoil);
            }
            if c.uses_tables() {
                w.kv("airfoil_table", &s.airfoil_table);
            }
            if let Some(r) = c.regions.get(i) {
                w.raw(&format!("\n! region {}", i + 1));
                w.kv("span", fnum(r.span));
                w.kv("sweep", fnum(r.sweep));
                w.kv("dihed", fnum(r.dihed));
                w.kv("nelem_span", r.nelem_span.to_string());
                w.kv("type_span", &r.type_span);
            }
        }
    }
    if !c.extra.is_empty() {
        w.raw("\n! extra lines (your own, or kept from an imported file)");
        w.extra(&c.extra);
    }
    w.0
}

/// A component's geometry file, including the coupling keywords when it is coupled to MBDyn.
pub fn component_text(p: &Project, c: &Component) -> String {
    let mut text = write_component(c);
    let lines = crate::coupling::component_lines(p, c);
    if !lines.is_empty() {
        text.push_str("\n! coupling with MBDyn through preCICE\n");
        for (k, v) in lines {
            let _ = writeln!(text, "{k} = {v}");
        }
    }
    text
}

/// References with parents before children.
pub fn ordered_references(p: &Project) -> Vec<&Reference> {
    let mut done: Vec<&str> = vec!["0"];
    let mut pending: Vec<&Reference> = p.references.iter().collect();
    let mut out = vec![];
    while !pending.is_empty() {
        let pos = pending.iter().position(|r| done.contains(&r.parent.as_str())).unwrap_or(0);
        let r = pending.remove(pos);
        done.push(&r.tag);
        out.push(r);
    }
    out
}

pub fn write_references(p: &Project) -> String {
    let mut w = W::new();
    for r in ordered_references(p) {
        w.raw("");
        w.kv("reference_tag", &r.tag);
        w.kv("parent_tag", &r.parent);
        w.kv("origin", fvec(&r.origin));
        w.kv("orientation", fvec(&r.orientation));
        w.kv("multiple", fbool(r.multiple));
        w.kv("moving", fbool(r.moving));
        if r.moving {
            let (pl, ro) = (&r.pole, &r.rotation);
            w.open("motion");
            w.open("pole");
            w.kv("input", &pl.input);
            w.kv("input_type", &pl.input_type);
            if pl.input_type == "from_file" {
                w.kv("file", &pl.file);
            } else {
                w.kv("function", fivec(&pl.function));
                w.kv("amplitude", fnum(pl.amplitude));
                w.kv("vector", fvec(&pl.vector));
                w.kv("omega", fvec(&pl.omega));
                w.kv("phase", fvec(&pl.phase));
                w.kv("offset", fvec(&pl.offset));
            }
            if pl.input == "velocity" {
                w.kv("position_0", fvec(&pl.position_0));
            }
            w.close();
            w.open("rotation");
            w.kv("input", &ro.input);
            w.kv("input_type", &ro.input_type);
            if ro.input_type == "from_file" {
                w.kv("file", &ro.file);
            } else {
                w.kv("function", ro.function.to_string());
            }
            w.kv("Axis", fvec(&ro.axis));
            if ro.input_type != "from_file" {
                w.kv("amplitude", fnum(ro.amplitude));
                w.kv("omega", fnum(ro.omega));
                w.kv("phase", fnum(ro.phase));
                w.kv("offset", fnum(ro.offset));
            }
            if ro.input == "velocity" {
                w.kv("psi_0", fnum(ro.psi_0));
            }
            w.close();
            w.close();
        }
        if r.multiple {
            let m = &r.mult;
            w.open("multiplicity");
            w.kv("mult_type", &m.mult_type);
            w.kv("n_blades", m.n_blades.to_string());
            w.kv("rot_axis", fvec(&m.rot_axis));
            w.kv("rot_rate", fnum(m.rot_rate));
            w.kv("psi_0", fnum(m.psi_0));
            w.kv("hub_offset", fnum(m.hub_offset));
            w.kv("n_dofs", m.dofs.len().to_string());
            for d in &m.dofs {
                w.open("dof");
                w.kv("hinge_type", &d.hinge_type);
                w.kv("hinge_offset", fvec(&d.hinge_offset));
                w.kv("collective", fnum(d.collective));
                w.kv("cyclic_ampl", fnum(d.cyclic_ampl));
                w.kv("cyclic_phas", fnum(d.cyclic_phas));
                w.close();
            }
            w.close();
        }
        w.extra(&r.extra);
    }
    w.0
}

pub fn write_solver(p: &Project) -> String {
    let mut w = W::new();
    for g in schema::groups() {
        let mut lines: Vec<(String, String)> = vec![];
        for prm in &g.params {
            let Some(v) = p.sim.get(prm.key) else { continue };
            if matches!(v, Val::Str(s) if s.is_empty()) || !schema::active(prm, &p.sim) {
                continue;
            }
            let differs = prm.default.as_ref() != Some(v);
            // parameters DUST has no default for must be written whenever they are relevant
            let required = prm.default.is_none() && prm.when.is_some();
            if prm.always || required || differs {
                lines.push((prm.key.to_string(), fval(v, prm.kind)));
            }
        }
        if !lines.is_empty() {
            w.raw(&format!("\n! --- {} ---", g.title));
            for (k, v) in lines {
                w.kv(&k, v);
            }
        }
    }
    let coupled = crate::coupling::solver_lines(p);
    if !coupled.is_empty() {
        w.raw("\n! --- coupling with MBDyn through preCICE ---");
        for (k, v) in coupled {
            w.kv(&k, v);
        }
    }
    if !p.sim_extra.is_empty() {
        w.raw("\n! --- extra lines (your own, or kept from an imported file) ---");
        let own: Vec<(String, String)> = p.sim_extra.iter().filter(|(k, _)| !(p.coupling.enabled && k == "precice_config")).cloned().collect();
        w.extra(&own);
    }
    w.0
}

/// Number of time steps the solver will take.
pub fn n_steps(p: &Project) -> usize {
    match (p.real("tstart"), p.real("tend"), p.real("dt")) {
        // the guard goes down: 100.00000000000001 steps are 100, not 101
        (Some(t0), Some(t1), Some(dt)) if dt > 0.0 && t1 > t0 => ((t1 - t0) / dt - 1e-9).ceil().max(1.0) as usize,
        _ => 0,
    }
}

/// Number of result files a complete run writes.
pub fn expected_results(p: &Project) -> usize {
    let n = match (p.real("tstart"), p.real("tend"), p.real("dt_out")) {
        (Some(t0), Some(t1), Some(dt)) if dt > 0.0 && t1 > t0 => ((t1 - t0) / dt + 1e-9).floor() as usize,
        _ => 0,
    };
    (n + usize::from(p.flag("output_start"))).max(1)
}

pub fn write_post(p: &Project, n_results: Option<usize>) -> String {
    let n_results = n_results.unwrap_or_else(|| expected_results(p));
    let mut w = W::new();
    w.kv("data_basename", p.basename());
    w.kv("basename", &p.post_basename);
    for a in &p.analyses {
        let end = if a.end_res > 0 { a.end_res } else { n_results };
        w.raw("");
        w.open("analysis");
        w.kv("type", &a.kind);
        w.kv("name", &a.name);
        w.kv("start_res", a.start_res.clamp(1, end.max(1)).to_string());
        w.kv("end_res", end.to_string());
        w.kv("step_res", a.step_res.max(1).to_string());
        w.kv("format", &a.format);
        let k = a.kind.as_str();
        if matches!(k, "viz" | "integral_loads" | "sectional_loads" | "chordwise_loads" | "flow_field") {
            w.kv("average", fbool(a.average));
        }
        if matches!(k, "viz" | "integral_loads" | "sectional_loads" | "chordwise_loads") {
            if a.components.is_empty() {
                w.kv("component", "All");
            }
            for c in &a.components {
                w.kv("component", c);
            }
        }
        let vars = |w: &mut W, fallback: &str| {
            if a.variables.is_empty() {
                w.kv("variable", fallback);
            }
            for v in &a.variables {
                w.kv("variable", v);
            }
        };
        match k {
            "viz" => {
                vars(&mut w, "Vorticity");
                w.kv("wake", fbool(a.wake));
                if a.separate_wake {
                    w.kv("separate_wake", "T");
                }
            }
            "integral_loads" => w.kv("reference_tag", &a.reference_tag),
            "sectional_loads" => {
                w.kv("axis_nod", fvec(&a.axis_nod));
                w.kv("axis_dir", fvec(&a.axis_dir));
                if a.lifting_line_data {
                    w.kv("lifting_line_data", "T");
                }
                if a.vortex_lattice_data {
                    w.kv("vortex_lattice_data", "T");
                }
            }
            "chordwise_loads" => {
                w.kv("n_station", a.span_station.len().to_string());
                w.kv("span_station", fvec(&a.span_station));
                w.kv("axis_nod", fvec(&a.axis_nod));
                w.kv("axis_dir", fvec(&a.axis_dir));
            }
            "probes" => {
                vars(&mut w, "Velocity");
                w.kv("input_type", "point_list");
                for pt in &a.points {
                    w.kv("point", fvec(pt));
                }
            }
            "flow_field" => {
                vars(&mut w, "Velocity");
                w.kv("n_xyz", fivec(&a.n_xyz));
                w.kv("min_xyz", fvec(&a.min_xyz));
                w.kv("max_xyz", fvec(&a.max_xyz));
            }
            _ => {}
        }
        w.extra(&a.extra);
        w.close();
    }
    if !p.post_extra.is_empty() {
        w.raw("");
        w.extra(&p.post_extra);
    }
    w.0
}

fn airfoil_ok(name: &str, p: &Project) -> bool {
    let n = name.trim();
    if n.to_ascii_lowercase().ends_with(".dat") {
        return p.path.is_none() || p.abs(n).exists();
    }
    n.len() >= 8 && n.len() <= 9 && n.starts_with("NACA") && n[4..].chars().all(|c| c.is_ascii_digit())
}

/// Problems that would make DUST stop, in plain words.
pub fn validate(p: &Project) -> Vec<String> {
    let mut m = vec![];
    if p.components.is_empty() {
        m.push("No components yet: add at least one on the Geometry page.".to_string());
    }
    let tags = p.ref_tags();
    for (i, c) in p.components.iter().enumerate() {
        if p.components[..i].iter().any(|o| o.name == c.name) {
            m.push(format!("Component name '{}' is used more than once.", c.name));
        }
        if p.components[..i].iter().any(|o| o.geo_file == c.geo_file) {
            m.push(format!("Geometry file '{}' is used by more than one component.", c.geo_file));
        }
        if !tags.contains(&c.ref_tag) {
            m.push(format!("Component '{}' uses reference frame '{}', which is not defined.", c.name, c.ref_tag));
        }
        if c.is_parametric() {
            if c.sections.len() != c.regions.len() + 1 {
                m.push(format!("Component '{}' needs exactly one more section than regions.", c.name));
            }
            for (k, s) in c.sections.iter().enumerate() {
                if c.uses_tables() {
                    if s.airfoil_table.trim().is_empty() {
                        m.push(format!("Component '{}', section {}: an airfoil table (.c81) is required.", c.name, k + 1));
                    } else if p.path.is_some() && !p.abs(&s.airfoil_table).exists() {
                        m.push(format!(
                            "Component '{}', section {}: table '{}' is not in the case folder.",
                            c.name,
                            k + 1,
                            s.airfoil_table
                        ));
                    }
                }
                if c.el_type != "l" && !airfoil_ok(&s.airfoil, p) {
                    m.push(format!(
                        "Component '{}', section {}: airfoil '{}' must be NACAxxxx, NACAxxxxx or an existing .dat file.",
                        c.name,
                        k + 1,
                        s.airfoil
                    ));
                }
            }
        } else if c.mesh_file.trim().is_empty() {
            m.push(format!("Component '{}': no mesh file selected.", c.name));
        }
    }
    for (i, r) in p.references.iter().enumerate() {
        if r.tag == "0" || p.references[..i].iter().any(|o| o.tag == r.tag) {
            m.push(format!("Reference tag '{}' is used more than once ('0' is reserved).", r.tag));
        }
        if !tags.contains(&r.parent) || r.parent == r.tag {
            m.push(format!("Reference '{}' has an invalid parent '{}'.", r.tag, r.parent));
        }
    }
    match (p.real("tstart"), p.real("tend"), p.real("dt"), p.real("dt_out")) {
        (Some(t0), Some(t1), Some(dt), Some(dto)) => {
            if t1 <= t0 {
                m.push("End time must be after start time.".into());
            }
            if dt <= 0.0 {
                m.push("Time step must be positive.".into());
            } else if dto < dt * 0.999 {
                m.push("Output interval is shorter than the time step.".into());
            }
        }
        _ => m.push("Time settings are incomplete.".into()),
    }
    for (i, a) in p.analyses.iter().enumerate() {
        if p.analyses[..i].iter().any(|o| o.name == a.name) {
            m.push(format!("Post-processing analysis name '{}' is used more than once.", a.name));
        }
    }
    m.extend(crate::coupling::validate(p));
    m
}

/// Highest result index present on disk for this project.
pub fn count_results(p: &Project) -> Option<usize> {
    result_files(p).last().map(|(i, _)| *i)
}

/// `(index, path)` of every `<basename>_res_NNNN.h5`, sorted.
pub fn result_files(p: &Project) -> Vec<(usize, PathBuf)> {
    let base = p.abs(&p.basename());
    let (Some(dir), Some(stem)) = (base.parent(), base.file_name().and_then(|s| s.to_str())) else { return vec![] };
    let prefix = format!("{stem}_res_");
    let mut out: Vec<(usize, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let idx = name.strip_prefix(&prefix)?.strip_suffix(".h5")?.parse::<usize>().ok()?;
            Some((idx, e.path()))
        })
        .collect();
    out.sort();
    out
}

/// Write every input file into the project folder. Returns the files written.
/// A hand-written file that would be overwritten is first copied (once) to
/// `inputs_before_gui/`.
pub fn write_case(p: &Project) -> Result<Vec<PathBuf>, String> {
    let root = p.path.clone().ok_or("Choose a project folder first.")?;
    let mut files: Vec<(String, String)> = vec![
        ("dust_pre.in".into(), write_pre(p)),
        ("References.in".into(), write_references(p)),
        ("dust.in".into(), write_solver(p)),
        ("dust_post.in".into(), write_post(p, count_results(p))),
    ];
    if let Some(Val::Str(s)) = p.sim.get("reference_file") {
        if !s.is_empty() && s != "no_set" {
            files[1].0 = s.clone();
        }
    }
    for c in &p.components {
        files.push((c.geo_file.clone(), component_text(p, c)));
    }
    files.extend(crate::coupling::files(p));
    let mut written = vec![];
    for (name, text) in files {
        let f = root.join(&name);
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
        }
        if let Ok(old) = std::fs::read_to_string(&f) {
            let keep = root.join("inputs_before_gui").join(&name);
            let ours = old.lines().take(3).any(|l| l.contains(OURS) || l.contains("Written by DUST GUI"));
            if !ours && !keep.exists() {
                if let Some(d) = keep.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                std::fs::write(&keep, &old).map_err(|e| format!("Cannot back up {}: {e}", f.display()))?;
            }
        }
        std::fs::write(&f, text).map_err(|e| format!("Cannot write {}: {e}", f.display()))?;
        written.push(f);
    }
    // DUST stops if the output folders do not exist
    for base in [p.basename(), p.post_basename.clone()] {
        if let Some(d) = p.abs(&base).parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
        }
    }
    Ok(written)
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Value(String),
    Block(Vec<(String, Node)>),
}

/// Parse DUST's `key = value` format. Keys keep their spelling; duplicates
/// are kept in order; `!` starts a comment.
pub fn parse_in(text: &str) -> Vec<(String, Node)> {
    fn insert(root: &mut Vec<(String, Node)>, depth_path: &[usize], item: (String, Node)) {
        let mut cur = root;
        for &i in depth_path {
            cur = match &mut cur[i].1 {
                Node::Block(b) => b,
                Node::Value(_) => unreachable!(),
            };
        }
        cur.push(item);
    }
    fn len_at(root: &Vec<(String, Node)>, depth_path: &[usize]) -> usize {
        let mut cur = root;
        for &i in depth_path {
            cur = match &cur[i].1 {
                Node::Block(b) => b,
                Node::Value(_) => unreachable!(),
            };
        }
        cur.len()
    }
    let mut root = vec![];
    let mut path: Vec<usize> = vec![];
    for raw in text.lines() {
        let line = raw.split('!').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('}') {
            path.pop();
            continue;
        }
        let Some((key, val)) = line.split_once('=') else { continue };
        let (key, val) = (key.trim().to_string(), val.trim());
        if let Some(rest) = val.strip_prefix('{') {
            let idx = len_at(&root, &path);
            insert(&mut root, &path, (key, Node::Block(vec![])));
            if !rest.trim_end().ends_with('}') {
                path.push(idx);
            }
        } else {
            insert(&mut root, &path, (key, Node::Value(val.to_string())));
        }
    }
    root
}

fn pnum(s: &str) -> Option<f64> {
    s.trim().to_ascii_lowercase().replace('d', "e").parse::<f64>().ok()
}

pub fn pvec(raw: &str) -> Option<Vec<f64>> {
    let inner = raw.trim().trim_start_matches("(/").trim_end_matches("/)");
    inner.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).map(pnum).collect()
}

fn pvec3(raw: &str) -> Option<[f64; 3]> {
    let v = pvec(raw)?;
    (v.len() >= 3).then(|| [v[0], v[1], v[2]])
}

pub fn pbool(raw: &str) -> Option<bool> {
    match raw.trim().trim_matches('.').to_ascii_uppercase().as_str() {
        "T" | "TRUE" => Some(true),
        "F" | "FALSE" => Some(false),
        _ => None,
    }
}

pub fn pval(raw: &str, kind: Kind) -> Option<Val> {
    Some(match kind {
        Kind::Real => Val::Real(pnum(raw)?),
        Kind::Int => Val::Int(pnum(raw)?.round() as i64),
        Kind::Bool => Val::Bool(pbool(raw)?),
        Kind::Str | Kind::Choice => Val::Str(raw.trim().to_string()),
        Kind::Vec3 | Kind::IVec3 => Val::Vec(pvec(raw)?),
    })
}

fn get<'a>(items: &'a [(String, Node)], key: &str) -> Option<&'a str> {
    items.iter().find_map(|(k, n)| match n {
        Node::Value(v) if k.eq_ignore_ascii_case(key) => Some(v.as_str()),
        _ => None,
    })
}

fn all<'a>(items: &'a [(String, Node)], key: &str) -> Vec<&'a str> {
    items
        .iter()
        .filter_map(|(k, n)| match n {
            Node::Value(v) if k.eq_ignore_ascii_case(key) => Some(v.as_str()),
            _ => None,
        })
        .collect()
}

fn block<'a>(items: &'a [(String, Node)], key: &str) -> Option<&'a [(String, Node)]> {
    items.iter().find_map(|(k, n)| match n {
        Node::Block(b) if k.eq_ignore_ascii_case(key) => Some(b.as_slice()),
        _ => None,
    })
}

// ---------------------------------------------------------------------------
// Importer
// ---------------------------------------------------------------------------

/// A parsed entry as the lines it is written as. Carries what the forms have
/// no field for, whole blocks included, through an import unchanged.
fn flatten(key: &str, node: &Node, out: &mut Vec<(String, String)>) {
    match node {
        Node::Value(v) => out.push((key.to_string(), v.trim().to_string())),
        Node::Block(items) => {
            out.push((key.to_string(), "{".to_string()));
            for (k, n) in items {
                flatten(k, n, out);
            }
            out.push(("}".to_string(), String::new()));
        }
    }
}

/// Returns the component and the names of nested blocks that have no editor;
/// those are kept as they are among the component's extra lines.
pub fn import_component(text: &str, name: &str, ref_tag: &str, geo_file: &str) -> (Component, Vec<String>) {
    let mut c = Component {
        name: name.into(),
        ref_tag: ref_tag.into(),
        geo_file: geo_file.into(),
        sections: vec![],
        regions: vec![],
        ..Default::default()
    };
    let mut dropped = vec![];
    #[derive(Default)]
    struct Sec(Option<f64>, Option<f64>, Option<String>, Option<String>);
    #[derive(Default)]
    struct Reg(Option<f64>, Option<f64>, Option<f64>, Option<usize>, Option<String>);
    let (mut sec, mut reg) = (Sec::default(), Reg::default());
    let sec_any = |s: &Sec| s.0.is_some() || s.1.is_some() || s.2.is_some() || s.3.is_some();
    let reg_any = |r: &Reg| r.0.is_some() || r.1.is_some() || r.2.is_some() || r.3.is_some() || r.4.is_some();
    fn flush_sec(c: &mut Component, s: &mut Sec) {
        let s = std::mem::take(s);
        c.sections.push(Section {
            chord: s.0.unwrap_or(1.0),
            twist: s.1.unwrap_or(0.0),
            airfoil: s.2.unwrap_or_else(|| "NACA0012".into()),
            airfoil_table: s.3.unwrap_or_default(),
        });
    }
    fn flush_reg(c: &mut Component, r: &mut Reg) {
        let r = std::mem::take(r);
        c.regions.push(Region {
            span: r.0.unwrap_or(1.0),
            sweep: r.1.unwrap_or(0.0),
            dihed: r.2.unwrap_or(0.0),
            nelem_span: r.3.unwrap_or(10),
            type_span: r.4.unwrap_or_else(|| "uniform".into()),
        });
    }
    for (k, node) in parse_in(text) {
        let kl = k.to_ascii_lowercase();
        if matches!(node, Node::Block(_)) {
            flatten(&k, &node, &mut c.extra);
            dropped.push(k);
            continue;
        }
        let Node::Value(v) = node else { continue };
        let is_sec = matches!(kl.as_str(), "chord" | "twist" | "airfoil" | "airfoil_table");
        let is_reg = matches!(kl.as_str(), "span" | "sweep" | "dihed" | "nelem_span" | "type_span");
        if is_sec {
            if reg_any(&reg) {
                flush_reg(&mut c, &mut reg);
            }
            let dup = match kl.as_str() {
                "chord" => sec.0.is_some(),
                "twist" => sec.1.is_some(),
                "airfoil" => sec.2.is_some(),
                _ => sec.3.is_some(),
            };
            if dup {
                flush_sec(&mut c, &mut sec);
            }
            match kl.as_str() {
                "chord" => sec.0 = pnum(&v),
                "twist" => sec.1 = pnum(&v),
                "airfoil" => sec.2 = Some(v.trim().into()),
                _ => sec.3 = Some(v.trim().into()),
            }
            continue;
        }
        if is_reg {
            if sec_any(&sec) {
                flush_sec(&mut c, &mut sec);
            }
            let dup = match kl.as_str() {
                "span" => reg.0.is_some(),
                "sweep" => reg.1.is_some(),
                "dihed" => reg.2.is_some(),
                "nelem_span" => reg.3.is_some(),
                _ => reg.4.is_some(),
            };
            if dup {
                flush_reg(&mut c, &mut reg);
            }
            match kl.as_str() {
                "span" => reg.0 = pnum(&v),
                "sweep" => reg.1 = pnum(&v),
                "dihed" => reg.2 = pnum(&v),
                "nelem_span" => reg.3 = pnum(&v).map(|x| x.round().max(1.0) as usize),
                _ => reg.4 = Some(v.trim().into()),
            }
            continue;
        }
        let b = |d: bool| pbool(&v).unwrap_or(d);
        match kl.as_str() {
            "mesh_file_type" => c.mesh_file_type = v.trim().to_ascii_lowercase(),
            "mesh_file" => c.mesh_file = v.trim().into(),
            "el_type" => c.el_type = v.trim().to_ascii_lowercase(),
            "nelem_chord" => c.nelem_chord = pnum(&v).map(|x| x.round().max(1.0) as usize).unwrap_or(c.nelem_chord),
            "type_chord" => c.type_chord = v.trim().into(),
            "starting_point" => c.starting_point = pvec3(&v).unwrap_or(c.starting_point),
            "reference_chord_fraction" => c.reference_chord_fraction = pnum(&v).unwrap_or(0.0),
            "twist_linear_interpolation" => c.twist_linear_interpolation = b(false),
            "airfoil_table_correction" => c.airfoil_table_correction = b(false),
            "mesh_symmetry" => c.mesh_symmetry = b(false),
            "symmetry_point" => c.symmetry_point = pvec3(&v).unwrap_or(c.symmetry_point),
            "symmetry_normal" => c.symmetry_normal = pvec3(&v).unwrap_or(c.symmetry_normal),
            "mesh_mirror" => c.mesh_mirror = b(false),
            "mirror_point" => c.mirror_point = pvec3(&v).unwrap_or(c.mirror_point),
            "mirror_normal" => c.mirror_normal = pvec3(&v).unwrap_or(c.mirror_normal),
            "scaling_factor" => c.scaling_factor = pnum(&v).unwrap_or(1.0),
            "offset" => c.offset = pvec3(&v).unwrap_or(c.offset),
            _ => c.extra.push((k, v)),
        }
    }
    if sec_any(&sec) {
        flush_sec(&mut c, &mut sec);
    }
    if reg_any(&reg) {
        flush_reg(&mut c, &mut reg);
    }
    (c, dropped)
}

pub fn import_references(text: &str) -> Vec<Reference> {
    let mut refs: Vec<Reference> = vec![];
    for (k, node) in parse_in(text) {
        let kl = k.to_ascii_lowercase();
        if kl == "reference_tag" {
            if let Node::Value(v) = &node {
                refs.push(Reference { tag: v.trim().into(), ..Default::default() });
            }
            continue;
        }
        let Some(cur) = refs.last_mut() else { continue };
        match (kl.as_str(), &node) {
            ("parent_tag", Node::Value(v)) => cur.parent = v.trim().into(),
            ("origin", Node::Value(v)) => cur.origin = pvec3(v).unwrap_or(cur.origin),
            ("orientation", Node::Value(v)) => {
                if let Some(o) = pvec(v).filter(|o| o.len() == 9) {
                    cur.orientation.copy_from_slice(&o);
                }
            }
            ("moving", Node::Value(v)) => cur.moving = pbool(v).unwrap_or(false),
            ("multiple", Node::Value(v)) => cur.multiple = pbool(v).unwrap_or(false),
            ("motion", Node::Block(b)) => {
                if let Some(pb) = block(b, "pole") {
                    let p = &mut cur.pole;
                    let s = |k: &str, d: &str| get(pb, k).map(|x| x.trim().to_string()).unwrap_or_else(|| d.into());
                    p.input = s("input", &p.input);
                    p.input_type = s("input_type", &p.input_type);
                    p.file = s("file", "");
                    if let Some(f) = get(pb, "function").and_then(pvec3) {
                        p.function = [f[0] as i64, f[1] as i64, f[2] as i64];
                    }
                    p.amplitude = get(pb, "amplitude").and_then(pnum).unwrap_or(1.0);
                    p.vector = get(pb, "vector").and_then(pvec3).unwrap_or([1.0; 3]);
                    p.omega = get(pb, "omega").and_then(pvec3).unwrap_or([1.0; 3]);
                    p.phase = get(pb, "phase").and_then(pvec3).unwrap_or([0.0; 3]);
                    p.offset = get(pb, "offset").and_then(pvec3).unwrap_or([0.0; 3]);
                    p.position_0 = get(pb, "position_0").and_then(pvec3).unwrap_or([0.0; 3]);
                }
                if let Some(rb) = block(b, "rotation") {
                    let r = &mut cur.rotation;
                    let s = |k: &str, d: &str| get(rb, k).map(|x| x.trim().to_string()).unwrap_or_else(|| d.into());
                    r.input = s("input", &r.input);
                    r.input_type = s("input_type", &r.input_type);
                    r.file = s("file", "");
                    r.function = get(rb, "function").and_then(pnum).unwrap_or(0.0) as i64;
                    r.axis = get(rb, "Axis").and_then(pvec3).unwrap_or(r.axis);
                    r.amplitude = get(rb, "amplitude").and_then(pnum).unwrap_or(1.0);
                    r.omega = get(rb, "omega").and_then(pnum).unwrap_or(1.0);
                    r.phase = get(rb, "phase").and_then(pnum).unwrap_or(0.0);
                    r.offset = get(rb, "offset").and_then(pnum).unwrap_or(0.0);
                    r.psi_0 = get(rb, "psi_0").and_then(pnum).unwrap_or(0.0);
                }
            }
            ("multiplicity", Node::Block(b)) => {
                let m = &mut cur.mult;
                m.mult_type = get(b, "mult_type").unwrap_or("rotor").trim().into();
                m.n_blades = get(b, "n_blades").and_then(pnum).unwrap_or(1.0).max(1.0) as usize;
                m.rot_axis = get(b, "rot_axis").and_then(pvec3).unwrap_or(m.rot_axis);
                m.rot_rate = get(b, "rot_rate").and_then(pnum).unwrap_or(0.0);
                m.psi_0 = get(b, "psi_0").and_then(pnum).unwrap_or(0.0);
                m.hub_offset = get(b, "hub_offset").and_then(pnum).unwrap_or(0.0);
                m.dofs = b
                    .iter()
                    .filter_map(|(k, n)| match n {
                        Node::Block(d) if k.eq_ignore_ascii_case("dof") => Some(Dof {
                            hinge_type: get(d, "hinge_type").unwrap_or("Flap").trim().into(),
                            hinge_offset: get(d, "hinge_offset").and_then(pvec3).unwrap_or([0.0; 3]),
                            collective: get(d, "collective").and_then(pnum).unwrap_or(0.0),
                            cyclic_ampl: get(d, "cyclic_ampl").and_then(pnum).unwrap_or(0.0),
                            cyclic_phas: get(d, "cyclic_phas").and_then(pnum).unwrap_or(0.0),
                        }),
                        _ => None,
                    })
                    .collect();
            }
            _ => flatten(&k, &node, &mut cur.extra),
        }
    }
    refs
}

pub fn import_analyses(text: &str) -> (Vec<Analysis>, Option<String>) {
    let items = parse_in(text);
    let mut out = vec![];
    for (k, node) in &items {
        let Node::Block(b) = node else { continue };
        if !k.eq_ignore_ascii_case("analysis") {
            continue;
        }
        let d = Analysis::default();
        let int = |key: &str, dflt: usize| get(b, key).and_then(pnum).map(|x| x.max(0.0) as usize).unwrap_or(dflt);
        let flag = |key: &str, dflt: bool| get(b, key).and_then(pbool).unwrap_or(dflt);
        let v3 = |key: &str, dflt: [f64; 3]| get(b, key).and_then(pvec3).unwrap_or(dflt);
        let pts: Vec<[f64; 3]> = all(b, "point").into_iter().filter_map(pvec3).collect();
        out.push(Analysis {
            kind: get(b, "type").unwrap_or("viz").trim().to_ascii_lowercase(),
            name: get(b, "name").unwrap_or("analysis").trim().into(),
            start_res: int("start_res", 1),
            end_res: int("end_res", 0),
            step_res: int("step_res", 1),
            format: get(b, "format").unwrap_or("dat").trim().to_ascii_lowercase(),
            average: flag("average", false),
            components: all(b, "component")
                .into_iter()
                .filter(|c| !c.trim().eq_ignore_ascii_case("all"))
                .map(|c| c.trim().to_string())
                .collect(),
            variables: all(b, "variable").into_iter().map(|c| c.trim().to_string()).collect(),
            wake: flag("wake", true),
            separate_wake: flag("separate_wake", false),
            reference_tag: get(b, "reference_tag").unwrap_or("0").trim().into(),
            axis_nod: v3("axis_nod", d.axis_nod),
            axis_dir: v3("axis_dir", d.axis_dir),
            lifting_line_data: flag("lifting_line_data", false),
            vortex_lattice_data: flag("vortex_lattice_data", false),
            span_station: get(b, "span_station").and_then(pvec).unwrap_or(d.span_station),
            points: if pts.is_empty() { d.points } else { pts },
            n_xyz: get(b, "n_xyz").and_then(pvec3).map(|v| [v[0] as i64, v[1] as i64, v[2] as i64]).unwrap_or(d.n_xyz),
            min_xyz: v3("min_xyz", d.min_xyz),
            max_xyz: v3("max_xyz", d.max_xyz),
            extra: {
                const KNOWN: &[&str] = &[
                    "type", "name", "start_res", "end_res", "step_res", "format", "average", "component", "variable", "wake", "separate_wake",
                    "reference_tag", "axis_nod", "axis_dir", "lifting_line_data", "vortex_lattice_data", "n_station", "span_station", "point",
                    "input_type", "n_xyz", "min_xyz", "max_xyz",
                ];
                let mut extra = vec![];
                for (key, n) in b.iter().filter(|(key, _)| !KNOWN.contains(&key.to_ascii_lowercase().as_str())) {
                    flatten(key, n, &mut extra);
                }
                extra
            },
        });
    }
    (out, get(&items, "basename").map(|s| s.trim().to_string()))
}

/// Build a project from an existing DUST case folder. The second value lists
/// anything that could not be carried over.
pub fn import_case(folder: &Path) -> (Project, Vec<String>) {
    let mut p = Project { name: folder.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), ..Default::default() };
    p.path = Some(folder.to_path_buf());
    let mut notes = vec![];
    let read = |name: &str| std::fs::read(folder.join(name)).ok().map(|b| String::from_utf8_lossy(&b).to_string());

    if let Some(text) = read("dust_pre.in") {
        let items = parse_in(&text);
        if let Some(f) = get(&items, "file_name") {
            p.pre_output = f.trim().into();
        }
        for (k, n) in items.iter().filter(|(k, _)| !matches!(k.to_ascii_lowercase().as_str(), "comp_name" | "geo_file" | "ref_tag" | "file_name")) {
            flatten(k, n, &mut p.pre_extra);
        }
        let (names, files, tags) = (all(&items, "comp_name"), all(&items, "geo_file"), all(&items, "ref_tag"));
        for ((n, f), t) in names.iter().zip(&files).zip(&tags) {
            let (n, f, t) = (n.trim(), f.trim(), t.trim());
            let mut c = match read(f) {
                Some(gtext) => {
                    let (c, dropped) = import_component(&gtext, n, t, f);
                    for d in dropped {
                        notes.push(format!(
                            "{f}: the '{d}' block has no form here. It was kept as it is and is written back unchanged: see Extra lines on the Geometry page."
                        ));
                    }
                    if !matches!(c.mesh_file_type.as_str(), "parametric" | "cgns" | "basic") {
                        notes.push(format!("{f}: mesh type '{}' is kept as-is but has no editor.", c.mesh_file_type));
                    }
                    c
                }
                None => {
                    notes.push(format!("{f} was not found; '{n}' was given default geometry."));
                    Component { name: n.into(), ref_tag: t.into(), geo_file: f.into(), ..Default::default() }
                }
            };
            // DUST lets two components share one geometry file; the GUI writes one file each
            if p.components.iter().any(|o| o.geo_file == c.geo_file) {
                let stem = Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                c.geo_file = format!("{stem}_{n}.in");
            }
            p.components.push(c);
        }
    } else {
        notes.push("dust_pre.in was not found in that folder.".into());
    }

    if let Some(text) = read("dust.in") {
        p.set("output_detailed_geo", Val::Bool(false)); // DUST's default unless the file says otherwise
        for (k, node) in parse_in(&text) {
            let Node::Value(v) = node else {
                flatten(&k, &node, &mut p.sim_extra);
                continue;
            };
            match schema::find(&k).and_then(|prm| pval(&v, prm.kind).map(|val| (prm.key, val))) {
                Some((key, val)) => p.set(key, val),
                None => p.sim_extra.push((k, v)),
            }
        }
    } else {
        notes.push("dust.in was not found in that folder.".into());
    }

    let ref_file = p.sim.get("reference_file").and_then(Val::as_str).unwrap_or("References.in").to_string();
    if let Some(text) = read(&ref_file) {
        p.references = import_references(&text);
    }
    if let Some(text) = read("dust_post.in") {
        let (an, base) = import_analyses(&text);
        p.analyses = an;
        if let Some(b) = base {
            p.post_basename = b;
        }
        for (k, n) in parse_in(&text).iter().filter(|(k, _)| !matches!(k.to_ascii_lowercase().as_str(), "analysis" | "basename" | "data_basename")) {
            flatten(k, n, &mut p.post_extra);
        }
    }
    (p, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_fortran_readable() {
        assert_eq!(fnum(1.0), "1.0");
        assert_eq!(fnum(0.0), "0.0");
        assert_eq!(fnum(-0.25), "-0.25");
        assert_eq!(fnum(101325.0), "101325.0");
        assert_eq!(fnum(1.8e-5), "1.8e-5");
        assert_eq!(fnum(1e-8), "1.0e-8");
        assert_eq!(fvec(&[1.0, 0.0, -2.5]), "(/1.0, 0.0, -2.5/)");
    }

    #[test]
    fn parses_nested_blocks_and_comments() {
        let t = "a = 1 ! c\nmotion = {\n pole = {\n  input = position\n }\n rotation = {\n  Axis = (/0,1,0/)\n }\n}\nb = T\n";
        let p = parse_in(t);
        assert_eq!(p.len(), 3);
        let Node::Block(m) = &p[1].1 else { panic!() };
        assert_eq!(get(block(m, "pole").unwrap(), "input"), Some("position"));
        assert_eq!(pvec(get(block(m, "rotation").unwrap(), "axis").unwrap()), Some(vec![0.0, 1.0, 0.0]));
        assert_eq!(get(&p, "b").and_then(pbool), Some(true));
    }

    #[test]
    fn own_lines_reach_every_input_file() {
        let kv = |k: &str, v: &str| (k.to_string(), v.to_string());
        let mut p = template_wing();
        p.pre_extra = vec![kv("tol_se_wing", "0.001")];
        p.sim_extra = vec![kv("my_solver_key", "7")];
        p.post_extra = vec![kv("analysis = {", ""), kv("type", "my_kind"), kv("}", "")];
        p.components[0].extra = vec![kv("hinge = {", ""), kv("hinge_tag", "flap"), kv("}", "")];
        p.references[0].extra = vec![kv("my_frame_key", "T")];
        p.analyses[0].extra = vec![kv("my_analysis_key", "2.5")];

        assert!(write_pre(&p).contains("\ntol_se_wing = 0.001\n"));
        assert!(write_solver(&p).contains("\nmy_solver_key = 7\n"));
        // a bare line is written bare, so a whole block can be typed in
        assert!(write_component(&p.components[0]).contains("\nhinge = {\nhinge_tag = flap\n}\n"));
        let refs = write_references(&p);
        assert!(refs.contains("\nmy_frame_key = T\n"), "{refs}");
        let post = write_post(&p, Some(10));
        assert!(post.contains("\n  my_analysis_key = 2.5\n}"), "{post}");
        assert!(post.ends_with("\nanalysis = {\ntype = my_kind\n}\n"), "{post}");
        // and the files still parse as DUST input
        let parsed = parse_in(&post);
        assert_eq!(parsed.iter().filter(|(k, _)| k == "analysis").count(), p.analyses.len() + 1);
    }

    #[test]
    fn blocks_without_a_form_survive_an_import() {
        let wing = write_component(&template_wing().components[0]);
        let text = format!("{wing}\nn_hinges = 1\nhinge = {{\n  hinge_tag = aileron\n  node1 = (/0.3, 1.0, 0.0/)\n  inner = {{\n    depth = 2\n  }}\n}}\n");
        let (c, kept) = import_component(&text, "wing", "Wing", "wing.in");
        assert_eq!(kept, vec!["hinge".to_string()]);
        let again = write_component(&c);
        let parsed = parse_in(&again);
        let Some(Node::Block(h)) = parsed.iter().find(|(k, _)| k == "hinge").map(|(_, n)| n) else { panic!("{again}") };
        assert_eq!(get(h, "hinge_tag"), Some("aileron"));
        assert_eq!(get(block(h, "inner").unwrap(), "depth"), Some("2"));
        assert_eq!(get(&parsed, "n_hinges"), Some("1"));
        // a second trip changes nothing more
        assert_eq!(import_component(&again, "wing", "Wing", "wing.in").0, c);

        let (an, _) = import_analyses("basename = x\nanalysis = {\n type = viz\n name = v\n my_key = 3\n}\n");
        assert_eq!(an[0].extra, vec![("my_key".to_string(), "3".to_string())]);
        let refs = import_references("reference_tag = A\nparent_tag = 0\nmy_frame_key = T\n");
        assert_eq!(refs[0].extra, vec![("my_frame_key".to_string(), "T".to_string())]);
    }

    #[test]
    fn component_round_trip() {
        let p = template_wing();
        let c = &p.components[0];
        let (back, dropped) = import_component(&write_component(c), &c.name, &c.ref_tag, &c.geo_file);
        assert!(dropped.is_empty());
        assert_eq!(&back, c);
    }

    #[test]
    fn imports_the_dust_simple_wings_example_layout() {
        // text of examples/simple_wings/wing.in from the DUST repository
        let t = "mesh_file_type = parametric\nel_type = v\nnelem_chord = 5\ntype_chord = uniform   ! uniform  cosineLE  cosineTE\n\
                 starting_point = (/0.0,0.0,0.0/)\nreference_chord_fraction = 0.25\n! First section\nchord = 0.4\ntwist = 8.0\n\
                 airfoil = NACA0012\n! First region\nspan = 5.0\nsweep = 0.0\ndihed = 0.0\nnelem_span = 20\ntype_span = uniform\n\
                 ! Second section\nchord = 0.4\ntwist = 8.0\nairfoil = NACA0012\n";
        let (c, _) = import_component(t, "w", "Right", "wing.in");
        assert_eq!((c.sections.len(), c.regions.len()), (2, 1));
        assert_eq!(c.el_type, "v");
        assert_eq!(c.nelem_chord, 5);
        assert_eq!(c.regions[0].span, 5.0);
        assert_eq!(c.sections[1].twist, 8.0);
    }

    #[test]
    fn references_round_trip() {
        let mut p = template_rotor();
        p.references[0].mult.dofs.push(Dof { hinge_type: "Pitch".into(), collective: 6.5, ..Default::default() });
        let mut moving = Reference { tag: "Flap".into(), parent: "Hub".into(), moving: true, ..Default::default() };
        moving.rotation.function = 1;
        moving.rotation.amplitude = 0.1;
        moving.rotation.omega = 0.5;
        moving.rotation.axis = [0.0, 1.0, 0.0];
        p.references.push(moving);
        let back = import_references(&write_references(&p));
        assert_eq!(back, p.references);
    }

    #[test]
    fn solver_file_writes_required_keys_only_when_relevant() {
        let mut p = template_wing();
        let t = write_solver(&p);
        assert!(t.contains("u_inf = (/30.0, 0.0, 0.0/)"));
        assert!(t.contains("fmm = F"));
        assert!(!t.contains("box_length"), "octree keys must not appear when fmm is off");
        assert!(!t.contains("ll_tol"), "values equal to DUST defaults are not written");
        p.set("fmm", Val::Bool(true));
        let t = write_solver(&p);
        assert!(t.contains("box_length = 10.0") && t.contains("n_box = (/2, 2, 2/)"));
    }

    #[test]
    fn post_file_resolves_last_result() {
        let p = template_wing();
        assert_eq!(expected_results(&p), 101);
        let t = write_post(&p, None);
        assert!(t.contains("end_res = 101"));
        let (an, base) = import_analyses(&t);
        assert_eq!(an.len(), 2);
        assert_eq!(an[1].variables, vec!["Vorticity", "Cp"]);
        assert_eq!(base.as_deref(), Some("./Postpro/wing"));
    }

    #[test]
    fn validation_flags_missing_reference_and_tables() {
        let mut p = template_wing();
        assert!(validate(&p).is_empty(), "{:?}", validate(&p));
        p.components[0].ref_tag = "Nope".into();
        assert!(validate(&p).iter().any(|m| m.contains("not defined")));
        let r = template_rotor();
        assert!(validate(&r).is_empty(), "table existence is only checked once a folder is set");
    }
}
