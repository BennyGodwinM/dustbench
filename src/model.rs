//! Project data model: everything the GUI edits. Saved as JSON next to the
//! DUST input files (`project.dustgui.json`).

use crate::schema::{self, Sim, Val};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PROJECT_FILE: &str = "project.dustbench.json";
/// The name used before the app was called Dustbench; still opened.
pub const OLD_PROJECT_FILE: &str = "project.dustgui.json";
pub const IDENTITY: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Section {
    pub chord: f64,
    pub twist: f64,
    pub airfoil: String,
    pub airfoil_table: String,
}
impl Default for Section {
    fn default() -> Self {
        Section { chord: 1.0, twist: 0.0, airfoil: "NACA0012".into(), airfoil_table: String::new() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Region {
    pub span: f64,
    pub sweep: f64,
    pub dihed: f64,
    pub nelem_span: usize,
    pub type_span: String,
}
impl Default for Region {
    fn default() -> Self {
        Region { span: 1.0, sweep: 0.0, dihed: 0.0, nelem_span: 10, type_span: "uniform".into() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Component {
    pub name: String,
    pub ref_tag: String,
    pub geo_file: String,
    /// parametric | cgns | basic (other DUST types are kept but not editable)
    pub mesh_file_type: String,
    pub mesh_file: String,
    /// p | v | l
    pub el_type: String,
    pub nelem_chord: usize,
    pub type_chord: String,
    pub starting_point: [f64; 3],
    pub reference_chord_fraction: f64,
    pub twist_linear_interpolation: bool,
    pub airfoil_table_correction: bool,
    pub mesh_symmetry: bool,
    pub symmetry_point: [f64; 3],
    pub symmetry_normal: [f64; 3],
    pub mesh_mirror: bool,
    pub mirror_point: [f64; 3],
    pub mirror_normal: [f64; 3],
    pub scaling_factor: f64,
    pub offset: [f64; 3],
    pub sections: Vec<Section>,
    pub regions: Vec<Region>,
    /// `key = raw value` lines kept from an imported file.
    pub extra: Vec<(String, String)>,
}
impl Default for Component {
    fn default() -> Self {
        Component {
            name: "wing".into(),
            ref_tag: "0".into(),
            geo_file: "wing.in".into(),
            mesh_file_type: "parametric".into(),
            mesh_file: String::new(),
            el_type: "p".into(),
            nelem_chord: 10,
            type_chord: "cosineLE".into(),
            starting_point: [0.0; 3],
            reference_chord_fraction: 0.25,
            twist_linear_interpolation: false,
            airfoil_table_correction: false,
            mesh_symmetry: false,
            symmetry_point: [0.0; 3],
            symmetry_normal: [0.0, 1.0, 0.0],
            mesh_mirror: false,
            mirror_point: [0.0; 3],
            mirror_normal: [1.0, 0.0, 0.0],
            scaling_factor: 1.0,
            offset: [0.0; 3],
            sections: vec![Section::default(), Section::default()],
            regions: vec![Region::default()],
            extra: vec![],
        }
    }
}
impl Component {
    pub fn is_parametric(&self) -> bool {
        self.mesh_file_type == "parametric"
    }
    pub fn uses_tables(&self) -> bool {
        self.el_type == "l" || self.airfoil_table_correction
    }
}

/// Translation of a moving frame's origin ("pole").
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pole {
    pub input: String,      // position | velocity
    pub input_type: String, // simple_function | from_file
    pub function: [i64; 3], // 0 constant, 1 sine
    pub file: String,
    pub amplitude: f64,
    pub vector: [f64; 3],
    pub omega: [f64; 3],
    pub phase: [f64; 3],
    pub offset: [f64; 3],
    pub position_0: [f64; 3],
}
impl Default for Pole {
    fn default() -> Self {
        Pole {
            input: "position".into(),
            input_type: "simple_function".into(),
            function: [0; 3],
            file: String::new(),
            amplitude: 0.0,
            vector: [1.0; 3],
            omega: [0.0; 3],
            phase: [0.0; 3],
            offset: [0.0; 3],
            position_0: [0.0; 3],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rotation {
    pub input: String,
    pub input_type: String,
    pub function: i64,
    pub file: String,
    pub axis: [f64; 3],
    pub amplitude: f64,
    pub omega: f64,
    pub phase: f64,
    pub offset: f64,
    pub psi_0: f64,
}
impl Default for Rotation {
    fn default() -> Self {
        Rotation {
            input: "position".into(),
            input_type: "simple_function".into(),
            function: 0,
            file: String::new(),
            axis: [0.0, 0.0, 1.0],
            amplitude: 0.0,
            omega: 0.0,
            phase: 0.0,
            offset: 0.0,
            psi_0: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Dof {
    pub hinge_type: String, // Flap | Lag | Pitch
    pub hinge_offset: [f64; 3],
    pub collective: f64,
    pub cyclic_ampl: f64,
    pub cyclic_phas: f64,
}
impl Default for Dof {
    fn default() -> Self {
        Dof { hinge_type: "Flap".into(), hinge_offset: [0.0; 3], collective: 0.0, cyclic_ampl: 0.0, cyclic_phas: 0.0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Multiplicity {
    pub mult_type: String,
    pub n_blades: usize,
    pub rot_axis: [f64; 3],
    pub rot_rate: f64,
    pub psi_0: f64,
    pub hub_offset: f64,
    pub dofs: Vec<Dof>,
}
impl Default for Multiplicity {
    fn default() -> Self {
        Multiplicity {
            mult_type: "rotor".into(),
            n_blades: 2,
            rot_axis: [0.0, 0.0, 1.0],
            rot_rate: 10.0,
            psi_0: 0.0,
            hub_offset: 0.0,
            dofs: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Reference {
    pub tag: String,
    pub parent: String,
    pub origin: [f64; 3],
    /// Nine numbers as DUST reads them: the frame's x, y, z axes expressed in the parent frame.
    pub orientation: [f64; 9],
    pub moving: bool,
    pub multiple: bool,
    pub pole: Pole,
    pub rotation: Rotation,
    pub mult: Multiplicity,
    /// The user's own lines, written into this frame's entry as they are.
    pub extra: Vec<(String, String)>,
}
impl Default for Reference {
    fn default() -> Self {
        Reference {
            tag: "Frame".into(),
            parent: "0".into(),
            origin: [0.0; 3],
            orientation: IDENTITY,
            moving: false,
            multiple: false,
            pole: Pole::default(),
            rotation: Rotation::default(),
            mult: Multiplicity::default(),
            extra: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Analysis {
    pub kind: String,
    pub name: String,
    pub start_res: usize,
    /// 0 = last available result
    pub end_res: usize,
    pub step_res: usize,
    pub format: String, // dat | vtk | tecplot
    pub average: bool,
    /// empty = all components
    pub components: Vec<String>,
    pub variables: Vec<String>,
    pub wake: bool,
    pub separate_wake: bool,
    pub reference_tag: String,
    pub axis_nod: [f64; 3],
    pub axis_dir: [f64; 3],
    pub lifting_line_data: bool,
    pub vortex_lattice_data: bool,
    pub span_station: Vec<f64>,
    pub points: Vec<[f64; 3]>,
    pub n_xyz: [i64; 3],
    pub min_xyz: [f64; 3],
    pub max_xyz: [f64; 3],
    /// The user's own lines, written inside this analysis block as they are.
    pub extra: Vec<(String, String)>,
}
impl Default for Analysis {
    fn default() -> Self {
        Analysis {
            kind: "integral_loads".into(),
            name: "loads".into(),
            start_res: 1,
            end_res: 0,
            step_res: 1,
            format: "dat".into(),
            average: false,
            components: vec![],
            variables: vec![],
            wake: true,
            separate_wake: false,
            reference_tag: "0".into(),
            axis_nod: [0.0; 3],
            axis_dir: [0.0, 1.0, 0.0],
            lifting_line_data: false,
            vortex_lattice_data: false,
            span_station: vec![0.5],
            points: vec![[1.0, 0.0, 0.0]],
            n_xyz: [40, 1, 40],
            min_xyz: [-1.0, 0.0, -1.0],
            max_xyz: [3.0, 0.0, 1.0],
            extra: vec![],
        }
    }
}
impl Analysis {
    pub fn of_kind(kind: &str, name: &str) -> Self {
        let mut a = Analysis { kind: kind.into(), name: name.into(), ..Default::default() };
        a.format = match kind {
            "viz" | "flow_field" => "vtk".into(),
            _ => "dat".into(),
        };
        a.variables = match kind {
            "viz" => vec!["Vorticity".into(), "Cp".into()],
            "probes" | "flow_field" => vec!["Velocity".into()],
            _ => vec![],
        };
        a
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RunMode {
    /// DUST inside Windows Subsystem for Linux
    Wsl,
    /// DUST executables built for Windows
    Native,
    /// Built-in synthetic solver: exercises the GUI, computes no physics
    Demo,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RunnerSettings {
    pub mode: RunMode,
    /// empty = default WSL distribution
    pub distro: String,
    /// folder with the dust executables; empty = on PATH
    pub bin_dir: String,
    /// OMP_NUM_THREADS; 0 = leave to DUST
    pub threads: usize,
    /// Program for the preprocessor, solver and post-processor. Empty = DUST's
    /// own name (dust_pre, dust, dust_post). A name is looked up in `bin_dir`
    /// or on PATH; anything with a slash is used as the full path it is.
    pub programs: [String; 3],
    /// WSL only: a shell line run before each program, e.g. `source ~/dust-env.sh`
    /// or `module load dust`.
    pub setup: String,
    /// Extra environment variables for every program.
    pub env: Vec<(String, String)>,
}
impl Default for RunnerSettings {
    fn default() -> Self {
        RunnerSettings { mode: RunMode::Wsl, distro: String::new(), bin_dir: String::new(), threads: 0, programs: Default::default(), setup: String::new(), env: vec![] }
    }
}

/// Reference quantities for coefficients computed by the GUI.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RefValues {
    pub s_ref: f64,
    pub c_ref: f64,
    pub b_ref: f64,
    pub moment_point: [f64; 3],
    pub lift_axis: [f64; 3],
}
impl Default for RefValues {
    fn default() -> Self {
        RefValues { s_ref: 1.0, c_ref: 1.0, b_ref: 1.0, moment_point: [0.0; 3], lift_axis: [0.0, 0.0, 1.0] }
    }
}

/// One degree of freedom of the built-in rigid body. Translations are in
/// metres and N/m, rotations in degrees for the initial values and N m/rad
/// for the stiffness.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct BodyDof {
    pub free: bool,
    pub stiffness: f64,
    pub damping: f64,
    pub initial: f64,
    pub initial_rate: f64,
}

pub const DOF_NAMES: [&str; 6] = ["x  (surge)", "y  (sway)", "z  (heave)", "roll  (about x)", "pitch  (about y)", "yaw  (about z)"];
pub const DOF_SHORT: [&str; 6] = ["x", "y", "z", "roll", "pitch", "yaw"];

/// How one DUST component is tied to the structural model.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CoupledComp {
    pub name: String,
    /// rigid | rbf
    pub kind: String,
    /// rbf: file listing the structural nodes of this component
    pub node_file: String,
    pub orientation: [f64; 9],
}
impl Default for CoupledComp {
    fn default() -> Self {
        CoupledComp { name: String::new(), kind: "rigid".into(), node_file: String::new(), orientation: IDENTITY }
    }
}

/// Coupling with the multibody solver MBDyn through preCICE.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Coupling {
    pub enabled: bool,
    /// rigid_body: the GUI writes the MBDyn model | custom: your own .mbd file
    pub structure: String,
    pub components: Vec<CoupledComp>,
    /// The body node (and coupling node of every rigid component), reference configuration, global axes.
    pub node: [f64; 3],
    pub mass: f64,
    /// Centre of mass relative to the node.
    pub cg: [f64; 3],
    /// Ixx, Iyy, Izz about the centre of mass.
    pub inertia: [f64; 3],
    pub dofs: [BodyDof; 6],
    pub gravity: bool,
    /// custom: the MBDyn input file, relative to the case folder
    pub mbd_file: String,
    /// custom: reference positions of the nodes in the external force element, one per line
    pub nodes_file: String,
    pub max_iterations: usize,
    pub tolerance: f64,
    pub relaxation: f64,
    /// Linux folder with DUST's mbdynAdapter.py and mbdynInterface.py (utils/adapter); empty = already on PYTHONPATH
    pub adapter_dir: String,
    /// Linux folder with MBDyn's Python module mbc_py_interface
    pub mbdyn_python: String,
    pub python: String,
    pub mbdyn: String,
    /// Your own preCICE configuration, relative to the case folder; empty = written by the program
    pub precice_file: String,
    /// Your own script that runs the coupled solver stage, relative to the case folder; empty = written by the program
    pub run_script: String,
}
impl Default for Coupling {
    fn default() -> Self {
        Coupling {
            enabled: false,
            structure: "rigid_body".into(),
            components: vec![],
            node: [0.0; 3],
            mass: 10.0,
            cg: [0.0; 3],
            inertia: [1.0, 1.0, 1.0],
            dofs: [BodyDof::default(); 6],
            gravity: false,
            mbd_file: "structure/model.mbd".into(),
            nodes_file: "refConfigNodes.in".into(),
            max_iterations: 60,
            tolerance: 1e-6,
            relaxation: 0.1,
            adapter_dir: String::new(),
            mbdyn_python: "/usr/local/mbdyn/libexec/mbpy".into(),
            python: "python3".into(),
            mbdyn: "mbdyn".into(),
            precice_file: String::new(),
            run_script: String::new(),
        }
    }
}
impl Coupling {
    /// The preCICE configuration the run uses, as DUST and the adapter are given it:
    /// a path from the case folder, or an absolute Linux path.
    pub fn precice_path(&self) -> String {
        let own = self.precice_file.trim().replace('\\', "/");
        if own.is_empty() {
            format!("./{}", crate::coupling::PRECICE_FILE)
        } else if own.starts_with('/') || own.starts_with('.') {
            own
        } else {
            format!("./{own}")
        }
    }
    /// The script the solver stage runs, relative to the case folder.
    pub fn script_path(&self) -> String {
        let own = self.run_script.trim().replace('\\', "/");
        if own.is_empty() { crate::coupling::RUN_SCRIPT.to_string() } else { own }
    }
    pub fn is_rigid_body(&self) -> bool {
        self.structure != "custom"
    }
    pub fn comp(&self, name: &str) -> Option<&CoupledComp> {
        self.components.iter().find(|c| c.name == name)
    }
    /// The MBDyn input the run uses, relative to the case folder.
    pub fn mbd_path(&self, project: &str) -> String {
        if self.is_rigid_body() {
            format!("structure/{project}.mbd")
        } else {
            self.mbd_file.clone()
        }
    }
    /// MBDyn's output prefix (it adds .mov, .out, ...), relative to the case folder.
    pub fn mbd_output(&self, project: &str) -> String {
        format!("structure/Output/{project}")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Project {
    pub name: String,
    pub pre_output: String,
    pub post_basename: String,
    /// The user's own lines for dust_pre.in and for the top level of dust_post.in.
    pub pre_extra: Vec<(String, String)>,
    pub post_extra: Vec<(String, String)>,
    pub components: Vec<Component>,
    pub references: Vec<Reference>,
    pub sim: Sim,
    pub sim_extra: Vec<(String, String)>,
    pub analyses: Vec<Analysis>,
    pub runner: RunnerSettings,
    pub refvals: RefValues,
    pub coupling: Coupling,
    pub study: crate::study::Study,
    /// Folder holding the case; not stored in the file.
    #[serde(skip)]
    pub path: Option<PathBuf>,
}
impl Default for Project {
    fn default() -> Self {
        Project {
            name: "case".into(),
            pre_output: "geo_input.h5".into(),
            post_basename: "./Postpro/case".into(),
            pre_extra: vec![],
            post_extra: vec![],
            components: vec![],
            references: vec![],
            sim: schema::solver_defaults(),
            sim_extra: vec![],
            analyses: vec![],
            runner: RunnerSettings::default(),
            refvals: RefValues::default(),
            coupling: Coupling::default(),
            study: crate::study::Study::default(),
            path: None,
        }
    }
}

impl Project {
    /// Whether a folder holds a saved project (under the current or the earlier file name).
    pub fn exists_in(folder: &Path) -> bool {
        folder.join(PROJECT_FILE).exists() || folder.join(OLD_PROJECT_FILE).exists()
    }
    pub fn reference(&self, tag: &str) -> Option<&Reference> {
        self.references.iter().find(|r| r.tag == tag)
    }
    pub fn ref_tags(&self) -> Vec<String> {
        std::iter::once("0".to_string()).chain(self.references.iter().map(|r| r.tag.clone())).collect()
    }
    pub fn basename(&self) -> String {
        self.sim.get("basename").and_then(Val::as_str).filter(|s| !s.is_empty()).unwrap_or("./Output/case").to_string()
    }
    pub fn real(&self, key: &str) -> Option<f64> {
        self.sim.get(key).and_then(Val::as_f64)
    }
    pub fn flag(&self, key: &str) -> bool {
        self.sim.get(key).and_then(Val::as_bool).unwrap_or(false)
    }
    pub fn vec3(&self, key: &str) -> Option<[f64; 3]> {
        let v = self.sim.get(key)?.as_vec()?;
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    }
    pub fn set(&mut self, key: &str, v: Val) {
        self.sim.insert(key.to_string(), v);
    }
    /// Velocity used for coefficients: u_ref if set, else |u_inf|.
    pub fn u_ref(&self) -> f64 {
        self.real("u_ref").filter(|v| *v > 0.0).unwrap_or_else(|| {
            let u = self.vec3("u_inf").unwrap_or([1.0, 0.0, 0.0]);
            (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt()
        })
    }
    /// Resolve a case-relative path against the project folder.
    pub fn abs(&self, rel: &str) -> PathBuf {
        let p = Path::new(rel);
        match &self.path {
            Some(root) if !p.is_absolute() => root.join(p),
            _ => p.to_path_buf(),
        }
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let root = self.path.clone().ok_or("The project has no folder yet.")?;
        std::fs::create_dir_all(&root).map_err(|e| format!("Cannot create {}: {e}", root.display()))?;
        let f = root.join(PROJECT_FILE);
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&f, text).map_err(|e| format!("Cannot write {}: {e}", f.display()))?;
        Ok(f)
    }

    pub fn load(folder: &Path) -> Result<Project, String> {
        let mut f = folder.join(PROJECT_FILE);
        if !f.exists() && folder.join(OLD_PROJECT_FILE).exists() {
            f = folder.join(OLD_PROJECT_FILE);
        }
        let text = std::fs::read_to_string(&f).map_err(|e| format!("Cannot read {}: {e}", f.display()))?;
        let mut p: Project = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
        // parameters added to the schema after the file was written
        for (k, v) in schema::solver_defaults() {
            p.sim.entry(k).or_insert(v);
        }
        p.path = Some(folder.to_path_buf());
        Ok(p)
    }
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

/// Orientation of a frame pitched nose-up by `alpha_deg` about the y axis
/// (x downstream, z up): the local x axis tilts towards -z.
pub fn pitch_orientation(alpha_deg: f64) -> [f64; 9] {
    let (s, c) = alpha_deg.to_radians().sin_cos();
    [c, 0.0, -s, 0.0, 1.0, 0.0, s, 0.0, c]
}

pub fn template_wing() -> Project {
    let mut p = Project { name: "wing".into(), post_basename: "./Postpro/wing".into(), ..Default::default() };
    p.components = vec![Component {
        name: "wing".into(),
        ref_tag: "Wing".into(),
        geo_file: "wing.in".into(),
        el_type: "p".into(),
        nelem_chord: 12,
        type_chord: "cosineLE".into(),
        mesh_symmetry: true,
        sections: vec![Section::default(), Section::default()],
        regions: vec![Region { span: 4.0, nelem_span: 16, type_span: "cosineOB".into(), ..Default::default() }],
        ..Default::default()
    }];
    p.references = vec![Reference { tag: "Wing".into(), orientation: pitch_orientation(5.0), ..Default::default() }];
    p.set("basename", Val::Str("./Output/wing".into()));
    p.set("tend", Val::Real(1.0));
    p.set("dt", Val::Real(0.01));
    p.set("dt_out", Val::Real(0.01));
    p.set("u_inf", Val::Vec(vec![30.0, 0.0, 0.0]));
    p.set("n_wake_panels", Val::Int(3));
    p.set("particles_box_min", Val::Vec(vec![-2.0, -15.0, -10.0]));
    p.set("particles_box_max", Val::Vec(vec![40.0, 15.0, 10.0]));
    p.set("output_start", Val::Bool(true));
    p.refvals = RefValues { s_ref: 8.0, c_ref: 1.0, b_ref: 8.0, ..Default::default() };
    p.analyses = vec![Analysis::of_kind("integral_loads", "loads"), Analysis::of_kind("viz", "viz")];
    p
}

pub fn template_rotor() -> Project {
    let mut p = Project { name: "rotor".into(), post_basename: "./Postpro/rotor".into(), ..Default::default() };
    let table = "./airfoils/naca0012.c81".to_string();
    p.components = vec![Component {
        name: "rotor".into(),
        ref_tag: "Hub".into(),
        geo_file: "blade.in".into(),
        el_type: "l".into(),
        starting_point: [0.0, 0.2, 0.0],
        sections: vec![
            Section { chord: 0.10, twist: 12.0, airfoil: "NACA0012".into(), airfoil_table: table.clone() },
            Section { chord: 0.08, twist: 4.0, airfoil: "NACA0012".into(), airfoil_table: table },
        ],
        regions: vec![Region { span: 0.8, nelem_span: 20, ..Default::default() }],
        ..Default::default()
    }];
    let mut hub = Reference { tag: "Hub".into(), multiple: true, ..Default::default() };
    hub.mult.n_blades = 2;
    hub.mult.rot_rate = 100.0;
    p.references = vec![hub];
    p.set("basename", Val::Str("./Output/rotor".into()));
    p.set("tend", Val::Real(0.6283));
    p.set("dt", Val::Real(0.001745));
    p.set("dt_out", Val::Real(0.001745));
    p.set("u_inf", Val::Vec(vec![0.0, 0.0, 0.0]));
    p.set("u_ref", Val::Real(100.0));
    p.set("n_wake_panels", Val::Int(1));
    p.set("n_wake_particles", Val::Int(500000));
    p.set("particles_box_min", Val::Vec(vec![-4.0, -4.0, -8.0]));
    p.set("particles_box_max", Val::Vec(vec![4.0, 4.0, 2.0]));
    p.set("output_start", Val::Bool(true));
    p.set("fmm", Val::Bool(true));
    p.set("box_length", Val::Real(4.0));
    p.set("n_box", Val::Vec(vec![2.0, 2.0, 3.0]));
    p.set("octree_origin", Val::Vec(vec![-4.0, -4.0, -9.0]));
    p.refvals = RefValues { s_ref: std::f64::consts::PI, c_ref: 0.09, b_ref: 2.0, ..Default::default() };
    p.analyses = vec![Analysis::of_kind("integral_loads", "loads"), Analysis::of_kind("viz", "viz")];
    p
}

/// A wing on pitch and heave springs, coupled to MBDyn: the classic
/// two-degree-of-freedom aeroelastic section, released from a small pitch angle.
pub fn template_aeroelastic() -> Project {
    let mut p = Project { name: "pitch_heave".into(), post_basename: "./Postpro/pitch_heave".into(), ..Default::default() };
    p.components = vec![Component {
        name: "wing".into(),
        ref_tag: "Body".into(),
        geo_file: "wing.in".into(),
        el_type: "v".into(),
        nelem_chord: 6,
        type_chord: "cosineLE".into(),
        mesh_symmetry: true,
        // leading edge at x = 0, so chordwise positions below read as fractions of the 1 m chord
        reference_chord_fraction: 0.0,
        sections: vec![Section::default(), Section::default()],
        regions: vec![Region { span: 3.0, nelem_span: 12, type_span: "cosineOB".into(), ..Default::default() }],
        ..Default::default()
    }];
    // DUST's own coupled examples keep the coupled component in a fixed, untilted frame
    p.references = vec![Reference { tag: "Body".into(), ..Default::default() }];
    p.set("basename", Val::Str("./Output/pitch_heave".into()));
    p.set("tend", Val::Real(2.0));
    p.set("dt", Val::Real(0.01));
    p.set("dt_out", Val::Real(0.01));
    p.set("u_inf", Val::Vec(vec![25.0, 0.0, 0.0]));
    p.set("n_wake_panels", Val::Int(2));
    p.set("particles_box_min", Val::Vec(vec![-2.0, -12.0, -8.0]));
    p.set("particles_box_max", Val::Vec(vec![60.0, 12.0, 8.0]));
    p.set("output_start", Val::Bool(true));
    p.refvals = RefValues { s_ref: 6.0, c_ref: 1.0, b_ref: 6.0, moment_point: [0.4, 0.0, 0.0], ..Default::default() };
    p.analyses = vec![Analysis::of_kind("integral_loads", "loads")];
    // Pivot (elastic axis) at 40 % chord, 0.15 m behind the aerodynamic centre, so lift
    // twists the wing nose up and the pitch spring has to win: with 6000 N m/rad the
    // divergence speed is roughly 45 m/s, well above the 25 m/s of the case. The
    // centre of mass sits ahead of the pivot, which keeps the section clear of flutter.
    let mut c = Coupling { enabled: true, node: [0.4, 0.0, 0.0], mass: 30.0, cg: [-0.05, 0.0, 0.0], inertia: [20.0, 4.0, 22.0], ..Default::default() };
    c.components = vec![CoupledComp { name: "wing".into(), ..Default::default() }];
    c.dofs[2] = BodyDof { free: true, stiffness: 12_000.0, damping: 20.0, initial: 0.0, initial_rate: 0.0 };
    c.dofs[4] = BodyDof { free: true, stiffness: 6_000.0, damping: 1.0, initial: 2.0, initial_rate: 0.0 };
    p.coupling = c;
    p
}

pub const TEMPLATES: &[(&str, &str, fn() -> Project)] = &[
    ("Rectangular wing", "Panel wing, 5° angle of attack, mirrored half model", template_wing),
    ("Hovering rotor", "Two lifting-line blades; needs a .c81 airfoil table", template_rotor),
    ("Pitch–heave wing (MBDyn)", "Wing on pitch and heave springs, coupled to MBDyn for dynamics and stability", template_aeroelastic),
    ("Empty project", "Start from nothing", Project::default),
];
