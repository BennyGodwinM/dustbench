//! Coupling with MBDyn through preCICE: the extra DUST keywords, the preCICE
//! configuration, an MBDyn model for the built-in rigid body, the run script,
//! reading MBDyn's node motion, and estimating stability from it.
//!
//! File formats follow DUST's own coupled examples and user manual
//! (tests/hinge_test/coupled, DUST_user_manual/content/mbdyn_coupling.tex).

use crate::dustio::{fnum, fvec};
use crate::model::{Component, Coupling, Project, RunMode, DOF_SHORT, IDENTITY};
use crate::theme::Status;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

pub const PRECICE_FILE: &str = "precice-config.xml";
pub const NODES_FILE: &str = "refConfigNodes.in";
pub const RUN_SCRIPT: &str = "run_coupled.py";
const BODY_LABEL: i64 = 100;

// ---------------------------------------------------------------------------
// DUST side
// ---------------------------------------------------------------------------

/// Keywords added to a component's geometry file when it is coupled.
pub fn component_lines(p: &Project, c: &Component) -> Vec<(String, String)> {
    let cp = &p.coupling;
    let Some(cc) = cp.comp(&c.name).filter(|_| cp.enabled) else { return vec![] };
    let rigid = cp.is_rigid_body() || cc.kind != "rbf";
    let mut out = vec![("coupled".to_string(), "T".to_string()), ("coupling_type".into(), if rigid { "rigid" } else { "rbf" }.into())];
    if rigid {
        out.push(("coupling_node".into(), fvec(&cp.node)));
    } else {
        out.push(("coupling_node_file".into(), cc.node_file.clone()));
    }
    if cc.orientation != IDENTITY {
        out.push(("coupling_node_orientation".into(), fvec(&cc.orientation)));
    }
    out
}

/// Keyword added to dust.in. DUST's default is ./../precice-config.xml; here
/// everything runs from the case folder.
pub fn solver_lines(p: &Project) -> Vec<(String, String)> {
    if p.coupling.enabled {
        vec![("precice_config".into(), p.coupling.precice_path())]
    } else {
        vec![]
    }
}

pub fn precice_xml(p: &Project) -> String {
    let c = &p.coupling;
    let horizon = (10.0 * (p.real("tend").unwrap_or(1.0) - p.real("tstart").unwrap_or(0.0))).max(100.0);
    let fields = ["Position", "Rotation", "Velocity", "AngularVelocity", "Force", "Moment"];
    let mut s = String::from("<?xml version=\"1.0\"?>\n<!-- Written by Dustbench. Layout follows the coupled examples shipped with DUST (preCICE 2 syntax). -->\n<precice-configuration>\n  <solver-interface dimensions=\"3\">\n\n");
    for f in fields {
        s.push_str(&format!("    <data:vector name=\"{f}\" />\n"));
    }
    for mesh in ["MBDynNodes", "dust_mesh"] {
        s.push_str(&format!("\n    <mesh name=\"{mesh}\">\n"));
        for f in fields {
            s.push_str(&format!("      <use-data name=\"{f}\" />\n"));
        }
        s.push_str("    </mesh>\n");
    }
    s.push_str("\n    <participant name=\"MBDyn\">\n      <use-mesh name=\"MBDynNodes\" provide=\"yes\" />\n");
    for f in &fields[..4] {
        s.push_str(&format!("      <write-data name=\"{f}\" mesh=\"MBDynNodes\" />\n"));
    }
    for f in &fields[4..] {
        s.push_str(&format!("      <read-data name=\"{f}\" mesh=\"MBDynNodes\" />\n"));
    }
    s.push_str("    </participant>\n\n    <participant name=\"dust\">\n      <use-mesh name=\"dust_mesh\" provide=\"yes\" />\n      <use-mesh name=\"MBDynNodes\" from=\"MBDyn\" />\n");
    for f in &fields[4..] {
        s.push_str(&format!("      <write-data name=\"{f}\" mesh=\"dust_mesh\" />\n"));
    }
    for f in &fields[..4] {
        s.push_str(&format!("      <read-data name=\"{f}\" mesh=\"dust_mesh\" />\n"));
    }
    s.push_str("      <mapping:nearest-neighbor direction=\"read\" from=\"MBDynNodes\" to=\"dust_mesh\" constraint=\"consistent\" />\n");
    s.push_str("      <mapping:nearest-neighbor direction=\"write\" from=\"dust_mesh\" to=\"MBDynNodes\" constraint=\"conservative\" />\n");
    s.push_str("    </participant>\n\n    <!-- both programs are started in the case folder -->\n    <m2n:sockets exchange-directory=\"./\" from=\"MBDyn\" to=\"dust\" />\n\n");
    s.push_str("    <coupling-scheme:serial-implicit>\n      <participants first=\"MBDyn\" second=\"dust\" />\n");
    s.push_str(&format!("      <max-time value=\"{}\" />\n", fnum(horizon)));
    s.push_str("      <time-window-size value=\"-1\" valid-digits=\"10\" method=\"first-participant\" />\n");
    for f in &fields[..4] {
        s.push_str(&format!("      <exchange data=\"{f}\" from=\"MBDyn\" mesh=\"MBDynNodes\" to=\"dust\" />\n"));
    }
    for f in &fields[4..] {
        s.push_str(&format!("      <exchange data=\"{f}\" from=\"dust\" mesh=\"MBDynNodes\" to=\"MBDyn\" />\n"));
    }
    s.push_str(&format!("      <max-iterations value=\"{}\" />\n", c.max_iterations.max(1)));
    for f in &fields[..4] {
        s.push_str(&format!("      <relative-convergence-measure limit=\"{:e}\" data=\"{f}\" mesh=\"MBDynNodes\" />\n", c.tolerance.max(1e-14)));
    }
    s.push_str(&format!(
        "      <acceleration:aitken>\n        <data name=\"Force\" mesh=\"MBDynNodes\" />\n        <initial-relaxation value=\"{}\" />\n      </acceleration:aitken>\n",
        fnum(c.relaxation.clamp(0.001, 1.0))
    ));
    s.push_str("    </coupling-scheme:serial-implicit>\n\n  </solver-interface>\n</precice-configuration>\n");
    s
}

// ---------------------------------------------------------------------------
// MBDyn side
// ---------------------------------------------------------------------------

fn m(v: f64) -> String {
    // MBDyn reads plain decimal or exponent notation; always show a decimal point
    let s = fnum(v);
    if s.contains(['.', 'e', 'E']) {
        s
    } else {
        format!("{s}.")
    }
}

fn m3(v: [f64; 3]) -> String {
    if v == [0.0; 3] {
        "null".into()
    } else {
        format!("{}, {}, {}", m(v[0]), m(v[1]), m(v[2]))
    }
}

/// MBDyn input for the built-in rigid body: one node at the coupling node,
/// held by a ground joint in the locked directions and by springs and dampers
/// in the free ones, loaded by DUST through an external structural force.
pub fn mbdyn_model(p: &Project) -> String {
    let c = &p.coupling;
    let (t0, t1, dt) = (p.real("tstart").unwrap_or(0.0), p.real("tend").unwrap_or(1.0), p.real("dt").unwrap_or(0.01));
    let d = &c.dofs;
    let lin = |i: usize, v: f64| if d[i].free { v } else { 0.0 };
    let pos0 = [lin(0, d[0].initial), lin(1, d[1].initial), lin(2, d[2].initial)];
    let vel0 = [lin(0, d[0].initial_rate), lin(1, d[1].initial_rate), lin(2, d[2].initial_rate)];
    let ang0 = [lin(3, d[3].initial), lin(4, d[4].initial), lin(5, d[5].initial)];
    let rate0 = [lin(3, d[3].initial_rate), lin(4, d[4].initial_rate), lin(5, d[5].initial_rate)].map(f64::to_radians);
    let locked: Vec<u8> = d.iter().map(|x| u8::from(!x.free)).collect();
    let has_joint = locked.iter().any(|x| *x == 1);
    let lin_spring = (0..3).any(|i| d[i].free && (d[i].stiffness != 0.0 || d[i].damping != 0.0));
    let rot_spring = (3..6).any(|i| d[i].free && (d[i].stiffness != 0.0 || d[i].damping != 0.0));
    let n_joints = 1 + usize::from(has_joint) + usize::from(lin_spring) + usize::from(rot_spring);
    let kc = |r: std::ops::Range<usize>, pick: fn(&crate::model::BodyDof) -> f64| -> String {
        r.map(|i| m(if d[i].free { pick(&d[i]) } else { 0.0 })).collect::<Vec<_>>().join(", ")
    };

    let mut s = String::new();
    s.push_str("# Written by Dustbench. Edit in the GUI; manual changes are overwritten.\n");
    s.push_str("# Rigid body on springs, loaded by DUST through preCICE. Block layout follows\n# the coupled examples shipped with DUST.\n\n");
    s.push_str("begin: data;\n  problem: initial value;\nend: data;\n\n");
    s.push_str("begin: initial value;\n");
    s.push_str(&format!("  initial time: {};   # one step before DUST starts, as in DUST's examples\n", m(t0 - dt)));
    s.push_str(&format!("  final time: {};     # past DUST's end: the run stops when DUST does\n", m(t1 + (t1 - t0) + 10.0 * dt)));
    s.push_str(&format!("  time step: {};\n", m(dt)));
    s.push_str("  max iterations: 250;\n  tolerance: 1.e-6;\n  derivatives tolerance: 1.e-3;\n  derivatives max iterations: 100;\n");
    s.push_str("  derivatives coefficient: 1.e-3, auto, max iterations, 100, factor, 3.0;\n  linear solver: naive, colamd, pivot factor, 1.e-5;\n  method: ms, 0.6;\n  output: counter;\nend: initial value;\n\n");
    s.push_str(&format!("set: const integer GROUND = 1;\nset: const integer BODY = {BODY_LABEL};\n\n"));
    s.push_str("begin: control data;\n  structural nodes: 2;\n");
    s.push_str(&format!("  joints: {n_joints};\n  forces: 1;\n  rigid bodies: 1;\n"));
    if c.gravity {
        s.push_str("  gravity;\n");
    }
    s.push_str("  default orientation: orientation vector;   # node rotations are written as a rotation vector [rad]\nend: control data;\n\n");
    s.push_str(&format!("# the coupling node in the reference configuration\nreference: BODY,\n  reference, global, {},\n  reference, global, eye,\n  reference, global, null,\n  reference, global, null;\n\n", m3(c.node)));
    s.push_str("begin: nodes;\n  structural: GROUND, static,\n    reference, BODY, null,\n    reference, BODY, eye,\n    reference, BODY, null,\n    reference, BODY, null;\n\n");
    let orient = if ang0 == [0.0; 3] { "eye".to_string() } else { format!("euler123, {}*deg2rad, {}*deg2rad, {}*deg2rad", m(ang0[0]), m(ang0[1]), m(ang0[2])) };
    s.push_str(&format!(
        "  # initial displacement, rotation and rates of the free directions\n  structural: BODY, dynamic,\n    reference, BODY, {},\n    reference, BODY, {orient},\n    reference, BODY, {},\n    reference, BODY, {};\nend: nodes;\n\n",
        m3(pos0),
        m3(vel0),
        m3(rate0)
    ));
    s.push_str("begin: elements;\n  joint: GROUND, clamp, GROUND, node, node;\n\n");
    if has_joint {
        s.push_str("  # 1 = locked, 0 = free; order x, y, z, then rotation about x, y, z\n  joint: BODY, total joint,\n    GROUND,\n      position, reference, node, null,\n      position orientation, reference, node, eye,\n      rotation orientation, reference, node, eye,\n    BODY,\n      position, reference, node, null,\n      position orientation, reference, node, eye,\n      rotation orientation, reference, node, eye,\n");
        s.push_str(&format!("    position constraint, {}, {}, {}, null,\n    orientation constraint, {}, {}, {}, null;\n\n", locked[0], locked[1], locked[2], locked[3], locked[4], locked[5]));
    }
    if lin_spring {
        s.push_str(&format!(
            "  # springs [N/m] and dampers [N s/m] of the free translations\n  joint: BODY + 1, deformable displacement joint,\n    GROUND, position, reference, node, null,\n    BODY, position, reference, node, null,\n    linear viscoelastic generic,\n      diag, {},\n      diag, {};\n\n",
            kc(0..3, |x| x.stiffness),
            kc(0..3, |x| x.damping)
        ));
    }
    if rot_spring {
        s.push_str(&format!(
            "  # springs [N m/rad] and dampers [N m s/rad] of the free rotations\n  joint: BODY + 2, deformable hinge,\n    GROUND, orientation, reference, node, eye,\n    BODY, orientation, reference, node, eye,\n    linear viscoelastic generic,\n      diag, {},\n      diag, {};\n\n",
            kc(3..6, |x| x.stiffness),
            kc(3..6, |x| x.damping)
        ));
    }
    s.push_str(&format!(
        "  body: BODY, BODY,\n    {},\n    reference, node, {},\n    diag, {}, {}, {};\n\n",
        m(c.mass),
        m3(c.cg),
        m(c.inertia[0]),
        m(c.inertia[1]),
        m(c.inertia[2])
    ));
    if c.gravity {
        s.push_str("  gravity: uniform, 0., 0., -1., const, 9.81;\n\n");
    }
    s.push_str("  # aerodynamic loads from DUST\n  force: 9, external structural,\n    socket,\n      create, yes,\n      path, \"$MBSOCK\",\n      no signal,\n    coupling, tight,\n    sorted, yes,\n    orientation, orientation vector,\n    accelerations, yes,\n    1,\n    BODY;\nend: elements;\n");
    s
}

/// Reference positions of the nodes in MBDyn's external force element.
pub fn nodes_text(p: &Project) -> String {
    format!("{} {} {}\n", fnum(p.coupling.node[0]), fnum(p.coupling.node[1]), fnum(p.coupling.node[2]))
}

fn count_nodes(text: &str) -> usize {
    text.lines().filter(|l| l.split('#').next().unwrap_or("").split_whitespace().filter(|w| w.parse::<f64>().is_ok()).count() >= 3).count()
}

/// Number of nodes exchanged with MBDyn.
pub fn node_count(p: &Project) -> usize {
    if p.coupling.is_rigid_body() {
        1
    } else {
        std::fs::read_to_string(p.abs(&p.coupling.nodes_file)).map(|t| count_nodes(&t)).unwrap_or(0)
    }
}

const SCRIPT: &str = r#"#!/usr/bin/env python3
# Written by Dustbench. Edit in the GUI; manual changes are overwritten.
#
# One coupled DUST + MBDyn run, started from the case folder. The sequence is
# the one in the run scripts of DUST's own coupled examples: start DUST, start
# MBDyn, then let DUST's MBDyn adapter exchange data through preCICE.
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import threading

DUST = @DUST@
MBDYN = @MBDYN@
MBD_FILE = @MBD_FILE@
MBD_OUT = @MBD_OUT@
NODES_FILE = @NODES_FILE@
PRECICE_FILE = @PRECICE_FILE@
DT = @DT@
NNODES = @NNODES@
THREADS = @THREADS@
for extra in (@ADAPTER_DIR@, @MBDYN_PYTHON@):
    if extra:
        sys.path.append(extra)

children = []


def say(text):
    print(text, flush=True)


def stop_children(*_):
    for child in children:
        if child.poll() is None:
            child.terminate()


def on_signal(signum, frame):
    stop_children()
    sys.exit(130)


signal.signal(signal.SIGTERM, on_signal)
signal.signal(signal.SIGINT, on_signal)

# leftovers of an earlier run confuse preCICE
shutil.rmtree("precice-run", ignore_errors=True)
for name in os.listdir("."):
    if name.startswith("precice-") and name.endswith((".log", ".json")):
        os.remove(name)
if os.path.abspath(NODES_FILE) != os.path.abspath("refConfigNodes.in"):
    shutil.copyfile(NODES_FILE, "refConfigNodes.in")  # the adapter reads this name
os.makedirs(os.path.dirname(MBD_OUT) or ".", exist_ok=True)

sock = os.path.join(tempfile.mkdtemp("", ".mbdyn_"), "mbdyn.sock")
os.environ["MBSOCK"] = sock
env = dict(os.environ, GFORTRAN_UNBUFFERED_PRECONNECTED="y")
if THREADS > 0:
    env["OMP_NUM_THREADS"] = str(THREADS)

say(" [coupling] starting DUST")
dust = subprocess.Popen([DUST, "dust.in"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1, env=env)
children.append(dust)


def forward():
    for line in dust.stdout:
        say(line.rstrip("\n"))


threading.Thread(target=forward, daemon=True).start()

say(" [coupling] starting MBDyn: output in %s.*" % MBD_OUT)
mbdyn_log = open(MBD_OUT + ".txt", "w")
mbdyn = subprocess.Popen([MBDYN, "-f", MBD_FILE, "-o", MBD_OUT], stdout=mbdyn_log, stderr=subprocess.STDOUT)
children.append(mbdyn)

try:
    from mbdynInterface import MBDynInterface
    from mbdynAdapter import MBDynAdapter
except Exception as problem:
    say("ERROR: the MBDyn adapter could not be loaded (%s)." % problem)
    say("ERROR: it needs DUST's utils/adapter folder, MBDyn's Python module and pyprecice. See the Coupling page.")
    stop_children()
    sys.exit(2)

try:
    mbd = MBDynInterface()
    # the adapter takes the coupling nodes from mbd.rr, which only this call sets
    # (DUST's own utils/adapter/run_precice.py does the same)
    if hasattr(mbd, "refConfigNodes"):
        mbd.refConfigNodes()
    mbd.initialize(path=sock, verbose=1, nnodes=NNODES, accels=1, dumpAuxFile=True, dumpAuxFilen="./nnodes.dat")
    adapter = MBDynAdapter(mbd, config_file_name=PRECICE_FILE)
    say(" [coupling] coupled simulation running")
    adapter.runPreCICE(DT)
except BaseException as problem:  # preCICE ends the slower side with an exception when the other one finishes
    say(" [coupling] the MBDyn side ended: %r" % (problem,))

try:
    code = dust.wait(timeout=120)
except subprocess.TimeoutExpired:
    say("ERROR: DUST did not end after the coupling stopped; ending it.")
    code = 1
stop_children()
say(" [coupling] DUST ended with exit code %s" % code)
sys.exit(code)
"#;

fn py(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The script the Solver stage runs when coupling is on.
pub fn run_script(p: &Project) -> String {
    let c = &p.coupling;
    let dir = p.runner.bin_dir.trim();
    let dust = if dir.is_empty() { "dust".to_string() } else { format!("{}/dust", dir.trim_end_matches('/')) };
    let nodes = if c.is_rigid_body() { NODES_FILE.to_string() } else { c.nodes_file.clone() };
    SCRIPT
        .replace("@DUST@", &py(&dust))
        .replace("@MBDYN@", &py(c.mbdyn.trim()))
        .replace("@MBD_FILE@", &py(&c.mbd_path(&p.name)))
        .replace("@MBD_OUT@", &py(&c.mbd_output(&p.name)))
        .replace("@NODES_FILE@", &py(&nodes))
        .replace("@PRECICE_FILE@", &py(&c.precice_path()))
        .replace("@DT@", &fnum(p.real("dt").unwrap_or(0.01)))
        .replace("@NNODES@", &node_count(p).to_string())
        .replace("@THREADS@", &p.runner.threads.to_string())
        .replace("@ADAPTER_DIR@", &py(c.adapter_dir.trim()))
        .replace("@MBDYN_PYTHON@", &py(c.mbdyn_python.trim()))
}

/// Files the coupling adds to the case, as `(case-relative path, text)`.
pub fn files(p: &Project) -> Vec<(String, String)> {
    let c = &p.coupling;
    if !c.enabled {
        return vec![];
    }
    // a file the user supplies is theirs: it is never written or overwritten here
    let mut out = vec![];
    if c.precice_file.trim().is_empty() {
        out.push((PRECICE_FILE.to_string(), precice_xml(p)));
    }
    if c.run_script.trim().is_empty() {
        out.push((RUN_SCRIPT.to_string(), run_script(p)));
    }
    if c.is_rigid_body() {
        out.push((c.mbd_path(&p.name), mbdyn_model(p)));
        out.push((NODES_FILE.to_string(), nodes_text(p)));
    }
    out
}

pub fn validate(p: &Project) -> Vec<String> {
    let c = &p.coupling;
    let mut out = vec![];
    if !c.enabled {
        return out;
    }
    if c.components.is_empty() {
        out.push("Coupling is on, but no component is coupled: tick at least one on the Coupling page.".to_string());
    }
    if p.runner.mode == RunMode::Native {
        out.push("Coupled runs need DUST in WSL (or demo mode): MBDyn and preCICE are Linux programs.".into());
    }
    for cc in &c.components {
        let Some(comp) = p.components.iter().find(|x| x.name == cc.name) else {
            out.push(format!("Coupled component '{}' does not exist any more.", cc.name));
            continue;
        };
        match p.reference(&comp.ref_tag) {
            Some(r) if r.moving || r.multiple || r.orientation != IDENTITY || r.origin != [0.0; 3] || r.parent != "0" => out.push(format!(
                "Coupled component '{}' sits in frame '{}', which is moved or tilted. DUST's coupled examples use a fixed, untilted frame at the origin: MBDyn moves the component.",
                cc.name, r.tag
            )),
            _ => {}
        }
        if !c.is_rigid_body() && cc.kind == "rbf" {
            if cc.node_file.trim().is_empty() {
                out.push(format!("Coupled component '{}': rbf coupling needs a node file.", cc.name));
            } else if p.path.is_some() && !p.abs(&cc.node_file).exists() {
                out.push(format!("Coupled component '{}': node file '{}' is not in the case folder.", cc.name, cc.node_file));
            }
        }
    }
    if c.is_rigid_body() {
        if c.mass <= 0.0 {
            out.push("Coupling: the body mass must be positive.".into());
        }
        for (i, d) in c.dofs.iter().enumerate().skip(3) {
            if d.free && c.inertia[i - 3] <= 0.0 {
                out.push(format!("Coupling: the body needs a positive moment of inertia for its free {} rotation.", DOF_SHORT[i]));
            }
        }
        if c.dofs.iter().all(|d| !d.free) {
            out.push("Coupling: every direction of the body is locked, so nothing can move. Free at least one.".into());
        }
    }
    for (what, own) in [("preCICE configuration", c.precice_file.trim()), ("run script", c.run_script.trim())] {
        if !own.is_empty() && !own.starts_with('/') && p.path.is_some() && !p.abs(own).exists() {
            out.push(format!("Coupling: your own {what} '{own}' is not in the case folder."));
        }
    }
    if !c.is_rigid_body() && p.path.is_some() {
        if !p.abs(&c.mbd_file).exists() {
            out.push(format!("Coupling: MBDyn file '{}' is not in the case folder.", c.mbd_file));
        }
        if node_count(p) == 0 {
            out.push(format!("Coupling: node file '{}' is missing or has no 'x y z' lines.", c.nodes_file));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// the body's own dynamics (wind off), also used by the demo
// ---------------------------------------------------------------------------

/// Mass matrix of the body about its node for small motions, 6 x 6:
/// translations x, y, z then rotations about x, y, z.
pub fn mass_matrix(c: &Coupling) -> [[f64; 6]; 6] {
    let (mass, r) = (c.mass, c.cg);
    let mut a = [[0.0; 6]; 6];
    for i in 0..3 {
        a[i][i] = mass;
    }
    // inertia about the node: parallel axes
    let r2 = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
    for i in 0..3 {
        for j in 0..3 {
            let delta = if i == j { 1.0 } else { 0.0 };
            a[3 + i][3 + j] = mass * (r2 * delta - r[i] * r[j]) + if i == j { c.inertia[i] } else { 0.0 };
        }
    }
    // translation–rotation coupling: m [r]x
    let skew = [[0.0, -r[2], r[1]], [r[2], 0.0, -r[0]], [-r[1], r[0], 0.0]];
    for i in 0..3 {
        for j in 0..3 {
            a[3 + i][j] = mass * skew[i][j];
            a[i][3 + j] = -mass * skew[i][j];
        }
    }
    a
}

fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let piv = (col..n).max_by(|x, y| a[*x][col].abs().total_cmp(&a[*y][col].abs()))?;
        if a[piv][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            if f != 0.0 {
                for k in col..n {
                    a[row][k] -= f * a[col][k];
                }
                b[row] -= f * b[col];
            }
        }
    }
    for col in (0..n).rev() {
        let sum: f64 = (col + 1..n).map(|k| a[col][k] * b[k]).sum();
        b[col] = (b[col] - sum) / a[col][col];
    }
    Some(b)
}

/// State of the body: displacement of the node [m], rotation [rad], and their rates.
pub type BodyState = [f64; 12];

/// Loads on the node from a state, for the demo: `(force 6)`.
pub type Loading<'a> = &'a dyn Fn(&BodyState) -> [f64; 6];

/// Integrate the body on its springs under `load`, small-motion equations,
/// classical Runge–Kutta. Returns the state at `steps + 1` instants.
pub fn integrate(c: &Coupling, dt: f64, steps: usize, load: Loading) -> Vec<BodyState> {
    let free: Vec<usize> = (0..6).filter(|i| c.dofs[*i].free).collect();
    let mm = mass_matrix(c);
    let mut y: BodyState = [0.0; 12];
    for &i in &free {
        let scale = if i >= 3 { PI / 180.0 } else { 1.0 };
        y[i] = c.dofs[i].initial * scale;
        y[6 + i] = c.dofs[i].initial_rate * scale;
    }
    let accel = |y: &BodyState| -> BodyState {
        let q = load(y);
        let rhs: Vec<f64> = free
            .iter()
            .map(|&i| q[i] - c.dofs[i].stiffness * y[i] - c.dofs[i].damping * y[6 + i] - if c.gravity && i == 2 { 9.81 * c.mass } else { 0.0 })
            .collect();
        let a: Vec<Vec<f64>> = free.iter().map(|&i| free.iter().map(|&j| mm[i][j]).collect()).collect();
        let mut d = [0.0; 12];
        if let Some(acc) = solve(a, rhs) {
            for (k, &i) in free.iter().enumerate() {
                d[i] = y[6 + i];
                d[6 + i] = acc[k];
            }
        }
        d
    };
    let sub = 20;
    let h = dt / sub as f64;
    let step = |y: &BodyState, k: &BodyState, f: f64| -> BodyState { std::array::from_fn(|i| y[i] + f * k[i]) };
    let mut out = vec![y];
    for _ in 0..steps {
        for _ in 0..sub {
            let k1 = accel(&y);
            let k2 = accel(&step(&y, &k1, 0.5 * h));
            let k3 = accel(&step(&y, &k2, 0.5 * h));
            let k4 = accel(&step(&y, &k3, h));
            y = std::array::from_fn(|i| y[i] + h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
        }
        out.push(y);
    }
    out
}

/// Natural frequencies [Hz] of the body on its springs with no air loads,
/// read off a short free vibration. For orientation only.
pub fn wind_off_frequencies(c: &Coupling) -> Vec<f64> {
    let mut quiet = c.clone();
    quiet.gravity = false;
    let stiff: Vec<usize> = (0..6).filter(|i| quiet.dofs[*i].free && quiet.dofs[*i].stiffness > 0.0).collect();
    if stiff.is_empty() {
        return vec![];
    }
    for (i, d) in quiet.dofs.iter_mut().enumerate() {
        d.damping = 0.0;
        d.initial_rate = 0.0;
        // release every sprung direction a little so each mode is excited
        d.initial = if d.free && d.stiffness > 0.0 { 1.0 + 0.37 * i as f64 } else { 0.0 };
        d.free = d.free && d.stiffness > 0.0;
    }
    let mm = mass_matrix(&quiet);
    let fastest = stiff.iter().map(|&i| (quiet.dofs[i].stiffness / mm[i][i].max(1e-12)).sqrt()).fold(0.0, f64::max);
    let slowest = stiff.iter().map(|&i| (quiet.dofs[i].stiffness / mm[i][i].max(1e-12)).sqrt()).fold(f64::MAX, f64::min);
    let dt = 2.0 * PI / fastest.max(1e-9) / 40.0;
    let steps = ((2.0 * PI / slowest.max(1e-9) * 6.0 / dt) as usize).clamp(200, 6000);
    let states = integrate(&quiet, dt, steps, &|_| [0.0; 6]);
    let time: Vec<f64> = (0..states.len()).map(|k| k as f64 * dt).collect();
    let mut found: Vec<f64> = vec![];
    for &i in &stiff {
        let y: Vec<f64> = states.iter().map(|s| s[i]).collect();
        if let Some(fit) = fit_modes(&time, &y) {
            for mode in fit.modes.iter().filter(|m| m.freq_hz > 0.0) {
                if !found.iter().any(|f| (f - mode.freq_hz).abs() < 0.02 * mode.freq_hz) {
                    found.push(mode.freq_hz);
                }
            }
        }
    }
    found.sort_by(f64::total_cmp);
    found
}

// ---------------------------------------------------------------------------
// MBDyn output
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Motion {
    pub labels: Vec<i64>,
    pub time: Vec<f64>,
    /// `nodes[k][step]`: position (3), rotation vector [rad] (3), velocity (3), angular velocity (3)
    pub nodes: Vec<Vec<[f64; 12]>>,
    /// whether `time` came from MBDyn's .out file (otherwise it is assumed uniform)
    pub time_from_file: bool,
}

impl Motion {
    pub fn steps(&self) -> usize {
        self.nodes.iter().map(Vec::len).min().unwrap_or(0).min(self.time.len())
    }
}

pub fn motion_files(p: &Project) -> (PathBuf, PathBuf) {
    let prefix = p.abs(&p.coupling.mbd_output(&p.name));
    let with = |ext: &str| {
        let mut name = prefix.file_name().unwrap_or_default().to_os_string();
        name.push(ext);
        prefix.with_file_name(name)
    };
    (with(".mov"), with(".out"))
}

/// Read MBDyn's node motion (`.mov`: label, position, orientation, velocity,
/// angular velocity per line) and the step times (`.out`: `Step n time ...`).
pub fn read_motion(mov: &Path, out: &Path, t_first: f64, dt: f64) -> Result<Motion, String> {
    let text = std::fs::read_to_string(mov).map_err(|e| format!("Cannot read {}: {e}", mov.display()))?;
    let mut motion = Motion::default();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(label) = words.next().and_then(|w| w.parse::<i64>().ok()) else { continue };
        let nums: Vec<f64> = words.map_while(|w| w.parse::<f64>().ok()).collect();
        if nums.len() < 12 {
            continue;
        }
        let k = match motion.labels.iter().position(|l| *l == label) {
            Some(k) => k,
            None => {
                motion.labels.push(label);
                motion.nodes.push(vec![]);
                motion.labels.len() - 1
            }
        };
        motion.nodes[k].push(std::array::from_fn(|i| nums[i]));
    }
    if motion.labels.is_empty() {
        return Err(format!("{} has no node records yet.", mov.display()));
    }
    let n = motion.nodes.iter().map(Vec::len).min().unwrap_or(0);
    let times: Vec<f64> = std::fs::read_to_string(out)
        .map(|t| {
            t.lines()
                .filter_map(|l| {
                    let mut w = l.split_whitespace();
                    (w.next()? == "Step").then_some(())?;
                    w.next()?;
                    w.next()?.parse::<f64>().ok()
                })
                .collect()
        })
        .unwrap_or_default();
    if times.len() >= n && n > 0 {
        // the .out file may hold more lines than output steps; keep the last n
        motion.time = times[times.len() - n..].to_vec();
        motion.time_from_file = true;
    } else {
        motion.time = (0..n).map(|k| t_first + k as f64 * dt).collect();
    }
    Ok(motion)
}

/// Write node motion in the layout `read_motion` expects (used by the demo).
pub fn write_motion(mov: &Path, out: &Path, label: i64, time: &[f64], states: &[[f64; 12]]) -> Result<(), String> {
    if let Some(d) = mov.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
    }
    let mut a = String::new();
    let mut b = String::from("# demo mode: synthetic motion, NOT an MBDyn result\n");
    for (k, (t, s)) in time.iter().zip(states).enumerate() {
        a.push_str(&format!("{label:8}"));
        for v in s {
            a.push_str(&format!(" {v:16.8e}"));
        }
        a.push('\n');
        let dt = if k > 0 { t - time[k - 1] } else { 0.0 };
        b.push_str(&format!("Step {k} {t:.10e} {dt:.6e} 1 0.0\n"));
    }
    std::fs::write(mov, a).map_err(|e| format!("Cannot write {}: {e}", mov.display()))?;
    std::fs::write(out, b).map_err(|e| format!("Cannot write {}: {e}", out.display()))
}

pub fn body_label() -> i64 {
    BODY_LABEL
}

// ---------------------------------------------------------------------------
// stability from a time response
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    /// 0 for a motion that does not oscillate
    pub freq_hz: f64,
    /// growth rate [1/s]: negative decays, positive grows
    pub sigma: f64,
    /// damping ratio: positive is stable
    pub zeta: f64,
    /// amplitude at the start of the window, in the signal's unit
    pub amplitude: f64,
    /// largest size inside the window
    pub weight: f64,
}

#[derive(Clone, Debug)]
pub struct Fit {
    pub modes: Vec<Mode>,
    pub offset: f64,
    /// rms of what the modes do not explain, relative to the rms of the motion
    pub residual: f64,
    pub window: f64,
}

type Cx = (f64, f64);
fn cmul(a: Cx, b: Cx) -> Cx {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn cdiv(a: Cx, b: Cx) -> Cx {
    let d = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

/// Roots of z^p + c[0] z^(p-1) + ... + c[p-1], Durand–Kerner iteration.
fn roots(c: &[f64]) -> Vec<Cx> {
    let p = c.len();
    let radius = 1.0 + c.iter().fold(0.0f64, |a, b| a.max(b.abs()));
    let mut z: Vec<Cx> = (0..p).map(|k| {
        let a = 2.0 * PI * k as f64 / p as f64 + 0.4;
        (0.9 * radius.min(2.0) * a.cos(), 0.9 * radius.min(2.0) * a.sin())
    }).collect();
    for _ in 0..500 {
        let mut moved = 0.0f64;
        for i in 0..p {
            let mut value: Cx = (1.0, 0.0);
            for coef in c {
                value = cmul(value, z[i]);
                value.0 += coef;
            }
            let mut den: Cx = (1.0, 0.0);
            for j in 0..p {
                if j != i {
                    den = cmul(den, (z[i].0 - z[j].0, z[i].1 - z[j].1));
                }
            }
            if den.0.abs() + den.1.abs() < 1e-300 {
                continue;
            }
            let step = cdiv(value, den);
            z[i] = (z[i].0 - step.0, z[i].1 - step.1);
            moved = moved.max(step.0.abs() + step.1.abs());
        }
        if moved < 1e-14 {
            break;
        }
    }
    z
}

fn least_squares(rows: &[Vec<f64>], rhs: &[f64]) -> Option<Vec<f64>> {
    let n = rows.first()?.len();
    let scale: Vec<f64> = (0..n).map(|j| rows.iter().map(|r| r[j] * r[j]).sum::<f64>().sqrt().max(1e-300)).collect();
    let mut a = vec![vec![0.0; n]; n];
    let mut b = vec![0.0; n];
    for (r, y) in rows.iter().zip(rhs) {
        for i in 0..n {
            b[i] += r[i] / scale[i] * y;
            for j in 0..n {
                a[i][j] += r[i] / scale[i] * r[j] / scale[j];
            }
        }
    }
    let x = solve(a, b)?;
    Some(x.iter().zip(&scale).map(|(v, s)| v / s).collect())
}

/// Fit damped (or growing) sinusoids to a uniformly sampled signal and return
/// their frequency and damping: linear prediction for the poles, then least
/// squares for the amplitudes. `None` when the signal does not move.
pub fn fit_modes(t: &[f64], y: &[f64]) -> Option<Fit> {
    let n = t.len().min(y.len());
    if n < 16 {
        return None;
    }
    let (t, y) = (&t[..n], &y[..n]);
    let dt = (t[n - 1] - t[0]) / (n - 1) as f64;
    if !(dt > 0.0) || y.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mean = y.iter().sum::<f64>() / n as f64;
    let rms = (y.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
    if rms < 1e-12 * (1.0 + mean.abs()) {
        return None;
    }
    // sample about 16 times per period of the fastest visible oscillation
    let crossings = y.windows(2).filter(|w| (w[0] - mean) * (w[1] - mean) < 0.0).count();
    let mut stride = if crossings >= 2 { (2.0 * n as f64 / crossings as f64 / 16.0).round() as usize } else { n / 120 };
    stride = stride.clamp(1, (n / 30).max(1));
    let ys: Vec<f64> = y.iter().step_by(stride).copied().collect();
    let h = dt * stride as f64;
    let msamples = ys.len();

    let mut best: Option<(f64, Vec<f64>)> = None;
    for order in [2usize, 4, 6] {
        if msamples < 3 * order + 4 {
            break;
        }
        // y[k] = c + a1 y[k-1] + ... + ap y[k-p]
        let rows: Vec<Vec<f64>> = (order..msamples).map(|k| std::iter::once(rms).chain((1..=order).map(|j| ys[k - j])).collect()).collect();
        let rhs: Vec<f64> = ys[order..].to_vec();
        let Some(x) = least_squares(&rows, &rhs) else { continue };
        let err = (rows.iter().zip(&rhs).map(|(r, v)| (r.iter().zip(&x).map(|(a, b)| a * b).sum::<f64>() - v).powi(2)).sum::<f64>() / rhs.len() as f64).sqrt() / rms;
        let better = best.as_ref().is_none_or(|(e, _)| err < 0.5 * *e);
        if better {
            best = Some((err, x[1..].to_vec()));
        }
        if err < 1e-6 {
            break;
        }
    }
    let (_, a) = best?;
    let poly: Vec<f64> = a.iter().map(|v| -v).collect();
    // poles s = ln(z) / h; keep one of each conjugate pair
    let mut poles: Vec<(f64, f64)> = vec![];
    for z in roots(&poly) {
        let mag = (z.0 * z.0 + z.1 * z.1).sqrt();
        if !(mag > 1e-6) || !mag.is_finite() {
            continue;
        }
        let ang = z.1.atan2(z.0);
        if ang < -1e-9 || ang > PI - 1e-6 {
            continue; // conjugate, or a pole at the sampling limit
        }
        let (sigma, omega) = (mag.ln() / h, if ang.abs() < 1e-7 { 0.0 } else { ang / h });
        if !poles.iter().any(|p| (p.0 - sigma).abs() < 1e-9 + 1e-6 * sigma.abs() && (p.1 - omega).abs() < 1e-9 + 1e-6 * omega.abs()) {
            poles.push((sigma, omega));
        }
    }
    if poles.is_empty() {
        return None;
    }
    // amplitudes on the full signal
    let window = t[n - 1] - t[0];
    let grow = |sigma: f64, tau: f64| (sigma * tau).clamp(-60.0, 60.0).exp();
    let rows: Vec<Vec<f64>> = (0..n)
        .map(|k| {
            let tau = t[k] - t[0];
            let mut r = vec![1.0];
            for &(sigma, omega) in &poles {
                if omega > 0.0 {
                    r.push(grow(sigma, tau) * (omega * tau).cos());
                    r.push(grow(sigma, tau) * (omega * tau).sin());
                } else {
                    r.push(grow(sigma, tau));
                }
            }
            r
        })
        .collect();
    let x = least_squares(&rows, y)?;
    let residual = (rows.iter().zip(y).map(|(r, v)| (r.iter().zip(&x).map(|(a, b)| a * b).sum::<f64>() - v).powi(2)).sum::<f64>() / n as f64).sqrt() / rms;
    let mut modes = vec![];
    let mut col = 1;
    for &(sigma, omega) in &poles {
        let amplitude = if omega > 0.0 {
            col += 2;
            (x[col - 2] * x[col - 2] + x[col - 1] * x[col - 1]).sqrt()
        } else {
            col += 1;
            x[col - 1].abs()
        };
        let zeta = if omega > 0.0 { -sigma / (sigma * sigma + omega * omega).sqrt() } else if sigma > 0.0 { -1.0 } else { 1.0 };
        modes.push(Mode { freq_hz: omega / (2.0 * PI), sigma, zeta, amplitude, weight: amplitude * grow(sigma, window).max(1.0) });
    }
    let top = modes.iter().map(|m| m.weight).fold(0.0, f64::max);
    modes.retain(|m| m.weight >= 0.02 * top && m.weight > 1e-9 * rms);
    modes.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    Some(Fit { modes, offset: x[0], residual, window })
}

/// Plain-language verdict for a fitted response.
pub fn verdict(fit: &Fit) -> (Status, String) {
    // a rate too small to change the motion by a few percent inside the window cannot be told from zero
    let limit = 0.03 / fit.window.max(1e-9);
    let worst = fit.modes.iter().map(|m| m.sigma).fold(f64::MIN, f64::max);
    if fit.modes.is_empty() {
        (Status::Info, "No clear motion to judge.".into())
    } else if worst > limit {
        (Status::Bad, format!("Unstable: the motion grows, doubling every {} s.", crate::view3d::fmt_sig(2f64.ln() / worst)))
    } else if worst < -limit {
        (Status::Good, format!("Stable: the motion dies out, halving every {} s at the slowest.", crate::view3d::fmt_sig(2f64.ln() / -worst)))
    } else {
        (Status::Warn, "Neither growing nor decaying within this time window: run longer to tell.".into())
    }
}

/// Signal `k` of a node: 0..3 position [m], 3..6 rotation [deg], 6..9 velocity [m/s], 9..12 angular velocity [deg/s].
pub fn signal(node: &[[f64; 12]], k: usize) -> Vec<f64> {
    let scale = if (3..6).contains(&k) || k >= 9 { 180.0 / PI } else { 1.0 };
    node.iter().map(|s| s[k] * scale).collect()
}


// ---------------------------------------------------------------------------
// demo: a made-up air load so the coupled workflow can be tried without MBDyn
// ---------------------------------------------------------------------------

/// Quasi-steady strip-theory loads on the body node. Synthetic: for the demo only.
pub fn demo_loading(p: &Project) -> impl Fn(&BodyState) -> [f64; 6] {
    let u = p.u_ref().max(1e-6);
    let q = 0.5 * p.real("rho_inf").unwrap_or(1.225) * u * u;
    let (s, chord, span) = (p.refvals.s_ref, p.refvals.c_ref, p.refvals.b_ref);
    let slope = 5.0;
    // aerodynamic centre: quarter chord of the first coupled component
    let x_ac = p
        .coupling
        .components
        .iter()
        .find_map(|cc| p.components.iter().find(|c| c.name == cc.name))
        .map(|c| c.starting_point[0] + (0.25 - c.reference_chord_fraction) * c.sections.first().map_or(1.0, |s| s.chord))
        .unwrap_or(0.0);
    let arm = p.coupling.node[0] - x_ac;
    move |y: &BodyState| {
        let alpha = y[4] - y[8] / u;
        let lift = q * s * slope * alpha;
        [
            -q * s * 0.1 * y[6] / u,
            -q * s * 0.3 * y[7] / u,
            lift,
            -q * s * span * span * slope / 12.0 * y[9] / u,
            arm * lift - q * s * chord * chord * 0.6 * y[10] / u,
            -q * s * span * span * 0.02 * y[11] / u,
        ]
    }
}

/// The demo's body motion: node state (absolute position, rotation vector,
/// rates) at every solver step, starting at `tstart`.
pub fn demo_states(p: &Project, steps: usize) -> Vec<BodyState> {
    let dt = p.real("dt").unwrap_or(0.01);
    let load = demo_loading(p);
    let mut states = integrate(&p.coupling, dt, steps, &load);
    // The equations are for small motions. An unstable body grows without bound in
    // them, so once it has clearly left that range it is held where it is.
    let far = 3.0 * p.refvals.c_ref.max(1.0);
    if let Some(k) = states.iter().position(|s| s[3..6].iter().any(|a| a.abs() > 0.5) || s[..3].iter().any(|d| d.abs() > far)) {
        let mut hold = states[k];
        hold[6..].fill(0.0);
        states[k..].fill(hold);
    }
    states
}

/// True if the demo's body left the small-motion range and was held (see `demo_states`).
pub fn demo_ran_away(states: &[BodyState]) -> bool {
    states.len() > 2 && states[states.len() - 1] == states[states.len() - 2] && states.last().is_some_and(|s| s[..6].iter().any(|v| v.abs() > 0.4))
}

pub fn absolute(c: &Coupling, s: &BodyState) -> [f64; 12] {
    std::array::from_fn(|i| if i < 3 { s[i] + c.node[i] } else { s[i] })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_settles_in_the_demo_and_a_weak_spring_does_not() {
        let mut p = crate::model::template_aeroelastic();
        let dt = p.real("dt").unwrap();
        let states = demo_states(&p, 200);
        assert!(!demo_ran_away(&states));
        let t: Vec<f64> = (0..states.len()).map(|i| i as f64 * dt).collect();
        let pitch = signal(&states, 4);
        let fit = fit_modes(&t, &pitch).expect("a fit of the pitch response");
        assert!(fit.modes.iter().all(|m| m.sigma < 0.0), "{:?}", fit.modes);
        assert_eq!(verdict(&fit).0, Status::Good);
        assert!(pitch.iter().all(|v| v.abs() < 2.5), "pitch stays near its 2 degree release");
        // below the divergence stiffness the body runs away and is held
        p.coupling.dofs[4].stiffness = 500.0;
        let states = demo_states(&p, 200);
        assert!(demo_ran_away(&states));
        assert!(states.iter().all(|s| s[4].abs() < 1.0));
    }
    use crate::model::template_aeroelastic;

    fn wave(n: usize, dt: f64, f: impl Fn(f64) -> f64) -> (Vec<f64>, Vec<f64>) {
        let t: Vec<f64> = (0..n).map(|k| k as f64 * dt).collect();
        let y = t.iter().map(|x| f(*x)).collect();
        (t, y)
    }

    #[test]
    fn damped_oscillation_is_recovered() {
        let (t, y) = wave(400, 0.01, |t| 0.3 + 2.0 * (-0.5 * t).exp() * (2.0 * PI * 1.5 * t + 0.4).cos());
        let fit = fit_modes(&t, &y).unwrap();
        let m = fit.modes[0];
        assert!((m.freq_hz - 1.5).abs() < 2e-3, "{m:?}");
        assert!((m.sigma + 0.5).abs() < 5e-3, "{m:?}");
        assert!((m.zeta - 0.5 / (0.25 + (3.0 * PI).powi(2)).sqrt()).abs() < 1e-3);
        assert!((m.amplitude - 2.0).abs() < 0.02 && (fit.offset - 0.3).abs() < 0.01, "{fit:?}");
        assert_eq!(verdict(&fit).0, Status::Good);
    }

    #[test]
    fn growing_oscillation_is_called_unstable() {
        let (t, y) = wave(600, 0.005, |t| 0.01 * (0.8 * t).exp() * (2.0 * PI * 4.0 * t).sin());
        let fit = fit_modes(&t, &y).unwrap();
        assert!((fit.modes[0].freq_hz - 4.0).abs() < 0.01 && (fit.modes[0].sigma - 0.8).abs() < 0.01, "{fit:?}");
        assert!(fit.modes[0].zeta < 0.0);
        let (status, text) = verdict(&fit);
        assert_eq!(status, Status::Bad);
        assert!(text.contains("doubling"), "{text}");
    }

    #[test]
    fn two_modes_are_separated() {
        let (t, y) = wave(1000, 0.004, |t| (-0.3 * t).exp() * (2.0 * PI * 1.0 * t).cos() + 0.4 * (-1.2 * t).exp() * (2.0 * PI * 3.2 * t).sin());
        let fit = fit_modes(&t, &y).unwrap();
        let mut f: Vec<f64> = fit.modes.iter().map(|m| m.freq_hz).collect();
        f.sort_by(f64::total_cmp);
        assert_eq!(f.len(), 2, "{fit:?}");
        assert!((f[0] - 1.0).abs() < 0.01 && (f[1] - 3.2).abs() < 0.02, "{f:?}");
        assert!(fit.residual < 1e-3);
    }

    #[test]
    fn aperiodic_and_flat_signals() {
        let (t, y) = wave(300, 0.01, |t| 1.0 - (-2.0 * t).exp());
        let fit = fit_modes(&t, &y).unwrap();
        assert!(fit.modes[0].freq_hz == 0.0 && (fit.modes[0].sigma + 2.0).abs() < 0.02, "{fit:?}");
        let (t, y) = wave(300, 0.01, |_| 3.0);
        assert!(fit_modes(&t, &y).is_none());
    }

    #[test]
    fn body_on_a_spring_vibrates_at_its_natural_frequency() {
        let mut c = Coupling { mass: 2.0, ..Default::default() };
        c.dofs[2] = crate::model::BodyDof { free: true, stiffness: 800.0, damping: 0.0, initial: 0.1, initial_rate: 0.0 };
        let f = wind_off_frequencies(&c);
        assert_eq!(f.len(), 1);
        assert!((f[0] - (800.0f64 / 2.0).sqrt() / (2.0 * PI)).abs() < 1e-3, "{f:?}");
        // no damping, no load: the amplitude stays
        let states = integrate(&c, 0.01, 500, &|_| [0.0; 6]);
        let peak = states[250..].iter().map(|s| s[2].abs()).fold(0.0, f64::max);
        assert!((peak - 0.1).abs() < 1e-4, "{peak}");
        assert!(states.iter().all(|s| s[0] == 0.0 && s[4] == 0.0), "locked directions stay put");
    }

    #[test]
    fn offset_mass_couples_pitch_and_heave() {
        let c = template_aeroelastic().coupling;
        let f = wind_off_frequencies(&c);
        assert_eq!(f.len(), 2, "{f:?}");
        // the two coupled frequencies bracket the uncoupled ones
        let heave = (12_000.0f64 / 30.0).sqrt() / (2.0 * PI);
        let pitch = (2_500.0f64 / (2.5 + 30.0 * 0.05 * 0.05)).sqrt() / (2.0 * PI);
        assert!(f[0] < heave.min(pitch) + 1e-6 && f[1] > heave.max(pitch) - 1e-6, "{f:?} vs {heave} {pitch}");
    }

    #[test]
    fn own_coupling_files_are_used_and_never_written() {
        let mut p = template_aeroelastic();
        let names = |p: &Project| files(p).into_iter().map(|f| f.0).collect::<Vec<_>>();
        assert!(names(&p).contains(&PRECICE_FILE.to_string()) && names(&p).contains(&RUN_SCRIPT.to_string()));
        assert_eq!(solver_lines(&p)[0].1, "./precice-config.xml");
        assert!(run_script(&p).contains("PRECICE_FILE = \"./precice-config.xml\""));
        // the adapter needs the nodes read before it is created
        let s = run_script(&p);
        assert!(s.find("mbd.refConfigNodes()").unwrap() < s.find("MBDynAdapter(mbd").unwrap());

        p.coupling.precice_file = "setup\\my-precice.xml".into();
        assert!(!names(&p).contains(&PRECICE_FILE.to_string()) && names(&p).contains(&RUN_SCRIPT.to_string()));
        assert_eq!(solver_lines(&p)[0].1, "./setup/my-precice.xml");
        assert!(run_script(&p).contains("PRECICE_FILE = \"./setup/my-precice.xml\""));

        p.coupling.run_script = "my_run.py".into();
        assert!(!names(&p).iter().any(|n| n == RUN_SCRIPT || n == "my_run.py"), "{:?}", names(&p));
        assert_eq!(p.coupling.script_path(), "my_run.py");
    }

    #[test]
    fn generated_files_carry_the_coupling() {
        let mut p = template_aeroelastic();
        let lines = component_lines(&p, &p.components[0]);
        assert!(lines.contains(&("coupled".into(), "T".into())) && lines.contains(&("coupling_type".into(), "rigid".into())));
        assert!(lines.iter().any(|(k, v)| k == "coupling_node" && v == "(/0.4, 0.0, 0.0/)"), "{lines:?}");
        let mbd = mbdyn_model(&p);
        assert!(mbd.contains("joints: 4;") && mbd.contains("position constraint, 1, 1, 0, null"), "{mbd}");
        assert!(mbd.contains("orientation constraint, 1, 0, 1, null") && mbd.contains("euler123, 0.0*deg2rad, 2.0*deg2rad, 0.0*deg2rad"), "{mbd}");
        assert!(mbd.contains("diag, 0.0, 0.0, 12000.0") && mbd.contains("path, \"$MBSOCK\"") && mbd.contains("initial time: -0.01;"), "{mbd}");
        let xml = precice_xml(&p);
        assert!(xml.contains("<participant name=\"dust\">") && xml.contains("exchange-directory=\"./\"") && xml.contains("<max-iterations value=\"60\" />"));
        let script = run_script(&p);
        assert!(script.contains("NNODES = 1") && script.contains("MBD_FILE = \"structure/pitch_heave.mbd\"") && !script.contains('@'), "{script}");
        assert_eq!(files(&p).len(), 4);
        assert!(validate(&p).is_empty(), "{:?}", validate(&p));
        p.coupling.enabled = false;
        assert!(component_lines(&p, &p.components[0]).is_empty() && files(&p).is_empty());
    }

    #[test]
    fn motion_files_round_trip() {
        let dir = std::env::temp_dir().join(format!("dustbench_motion_{}", std::process::id()));
        let (mov, out) = (dir.join("a.mov"), dir.join("a.out"));
        let time: Vec<f64> = (0..5).map(|k| 0.1 * k as f64).collect();
        let states: Vec<[f64; 12]> = (0..5).map(|k| std::array::from_fn(|i| k as f64 + 0.01 * i as f64)).collect();
        write_motion(&mov, &out, 100, &time, &states).unwrap();
        let back = read_motion(&mov, &out, 0.0, 1.0).unwrap();
        assert_eq!(back.labels, vec![100]);
        assert!(back.time_from_file && (back.time[3] - 0.3).abs() < 1e-12);
        assert!((back.nodes[0][4][11] - 4.11).abs() < 1e-7);
        let _ = std::fs::remove_dir_all(dir);
    }
}
