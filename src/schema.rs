//! Parameter table for `dust.in`.
//!
//! Keys, types and defaults come from the option definitions in the DUST
//! source (`src/general/mod_sim_param.f90`, master branch). The same table
//! drives the solver form, the text written to `dust.in`, and the importer.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Real,
    Int,
    Bool,
    Str,
    Vec3,
    IVec3,
    Choice,
}

/// A value of any solver parameter. Untagged so the project JSON stays readable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Val {
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(String),
    Vec(Vec<f64>),
}

impl Val {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Val::Real(v) => Some(*v),
            Val::Int(v) => Some(*v as f64),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Val::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_vec(&self) -> Option<&[f64]> {
        match self {
            Val::Vec(v) => Some(v),
            _ => None,
        }
    }
}

pub struct P {
    pub key: &'static str,
    pub kind: Kind,
    /// DUST's own default; `None` means DUST has none.
    pub default: Option<Val>,
    pub label: &'static str,
    pub help: &'static str,
    pub choices: &'static [&'static str],
    /// Written even when equal to the default.
    pub always: bool,
    /// Only relevant (and written) when this boolean switch has this value.
    pub when: Option<(&'static str, bool)>,
    /// Value the GUI starts with when DUST has no default.
    pub gui_default: Option<Val>,
}

impl P {
    fn new(key: &'static str, kind: Kind, default: Option<Val>, label: &'static str) -> Self {
        P { key, kind, default, label, help: "", choices: &[], always: false, when: None, gui_default: None }
    }
    fn help(mut self, h: &'static str) -> Self {
        self.help = h;
        self
    }
    fn always(mut self) -> Self {
        self.always = true;
        self
    }
    fn when(mut self, k: &'static str) -> Self {
        self.when = Some((k, true));
        self
    }
    fn gui(mut self, v: Val) -> Self {
        self.gui_default = Some(v);
        self
    }
    pub fn start_value(&self) -> Option<Val> {
        self.gui_default.clone().or_else(|| self.default.clone())
    }
}

fn r(key: &'static str, d: f64, label: &'static str) -> P {
    P::new(key, Kind::Real, Some(Val::Real(d)), label)
}
fn rn(key: &'static str, gui: f64, label: &'static str) -> P {
    P::new(key, Kind::Real, None, label).gui(Val::Real(gui))
}
fn i(key: &'static str, d: i64, label: &'static str) -> P {
    P::new(key, Kind::Int, Some(Val::Int(d)), label)
}
fn inone(key: &'static str, gui: i64, label: &'static str) -> P {
    P::new(key, Kind::Int, None, label).gui(Val::Int(gui))
}
fn b(key: &'static str, d: bool, label: &'static str) -> P {
    P::new(key, Kind::Bool, Some(Val::Bool(d)), label)
}
fn v(key: &'static str, d: [f64; 3], label: &'static str) -> P {
    P::new(key, Kind::Vec3, Some(Val::Vec(d.to_vec())), label)
}
fn vn(key: &'static str, gui: [f64; 3], label: &'static str) -> P {
    P::new(key, Kind::Vec3, None, label).gui(Val::Vec(gui.to_vec()))
}
fn s(key: &'static str, d: Option<&str>, label: &'static str) -> P {
    P::new(key, Kind::Str, d.map(|x| Val::Str(x.into())), label)
}

pub struct Group {
    pub title: &'static str,
    pub params: Vec<P>,
}

pub fn groups() -> &'static [Group] {
    static G: OnceLock<Vec<Group>> = OnceLock::new();
    G.get_or_init(build)
}

pub fn find(key: &str) -> Option<&'static P> {
    groups().iter().flat_map(|g| g.params.iter()).find(|p| p.key.eq_ignore_ascii_case(key))
}

fn build() -> Vec<Group> {
    vec![
        Group {
            title: "Time",
            params: vec![
                rn("tstart", 0.0, "Start time [s]").always(),
                rn("tend", 1.0, "End time [s]").always(),
                rn("dt", 0.01, "Time step [s]").always(),
                rn("dt_out", 0.01, "Output interval [s]")
                    .help("A result file is written every dt_out seconds.")
                    .always(),
                b("output_start", false, "Write result at first step").always(),
                i("ndt_update_wake", 1, "Time steps between wake updates"),
            ],
        },
        Group {
            title: "Free stream",
            params: vec![
                v("u_inf", [1.0, 0.0, 0.0], "Velocity u_inf [m/s]").always(),
                P::new("u_ref", Kind::Real, None, "Reference velocity [m/s]")
                    .help("Used for non-dimensional quantities. DUST uses |u_inf| if unset; set it for hover."),
                r("P_inf", 101325.0, "Pressure [Pa]").always(),
                r("rho_inf", 1.225, "Density [kg/m3]").always(),
                r("a_inf", 340.0, "Speed of sound [m/s]").always(),
                r("mu_inf", 0.000018, "Dynamic viscosity [Pa s]").always(),
            ],
        },
        Group {
            title: "Files",
            params: vec![
                s("basename", Some("./"), "Results basename")
                    .help("Result files are written as <basename>_res_NNNN.h5")
                    .always()
                    .gui(Val::Str("./Output/case".into())),
                s("geometry_file", None, "Geometry file").always().gui(Val::Str("geo_input.h5".into())),
                s("reference_file", Some("no_set"), "Reference frames file")
                    .always()
                    .gui(Val::Str("References.in".into())),
                b("output_detailed_geo", false, "Store geometry in every result")
                    .help("Writes node positions into each result file. The live 3D view uses them to show moving bodies exactly; costs disk space.")
                    .gui(Val::Bool(true)),
                i("debug_level", 1, "Log verbosity"),
                b("restart_from_file", false, "Restart from a result file"),
                s("restart_file", None, "Restart file").when("restart_from_file"),
                b("reset_time", false, "Reset time on restart").when("restart_from_file"),
            ],
        },
        Group {
            title: "Wake",
            params: vec![
                i("n_wake_panels", 1, "Wake panel rows")
                    .help("Panel rows kept behind each trailing edge before they become particles.")
                    .always(),
                i("n_wake_particles", 10000, "Max. wake particles").always(),
                v("particles_box_min", [-10.0, -10.0, -10.0], "Particle box min [m]")
                    .help("Particles leaving this box are deleted.")
                    .always(),
                v("particles_box_max", [10.0, 10.0, 10.0], "Particle box max [m]").always(),
                r("implicit_panel_scale", 0.3, "Implicit panel scale"),
                r("implicit_panel_min_vel", 1.0e-8, "Min. velocity at trailing edge"),
                b("rigid_wake", false, "Rigid wake"),
                vn("rigid_wake_vel", [1.0, 0.0, 0.0], "Rigid wake velocity").when("rigid_wake"),
                b("join_te", false, "Join close trailing edges"),
                r("join_te_factor", 1.0, "Join distance factor").when("join_te"),
                b("refine_wake", false, "Refine wake with sub-particles"),
                i("k_refine", 1, "Refinement factor").when("refine_wake"),
                r("tol_refine", 0.2, "Refinement tolerance").when("refine_wake"),
                b("autoscale_te", false, "Autoscale first wake panel"),
            ],
        },
        Group {
            title: "Particle model",
            params: vec![
                b("vortstretch", true, "Vortex stretching").always(),
                b("vortstretch_from_elems", false, "Stretching from body elements"),
                b("diffusion", true, "Vorticity diffusion").always(),
                b("divergence_filtering", true, "Divergence filtering"),
                r("filter_time_scale", 40.0, "Filter time scale").when("divergence_filtering"),
                b("turbulent_viscosity", false, "Turbulent viscosity"),
                b("penetration_avoidance", false, "Penetration avoidance"),
                r("penetration_avoidance_check_radius", 5.0, "Check radius").when("penetration_avoidance"),
                r("penetration_avoidance_element_radius", 1.5, "Element impact radius")
                    .when("penetration_avoidance"),
                b("viscosity_effects", false, "Viscosity effects"),
                b("particles_redistribution", false, "Particle redistribution"),
                inone("octree_level_solid", 4, "Octree level for solids").when("particles_redistribution"),
                r("particles_redistribution_ratio", 3.0, "Redistribution ratio")
                    .when("particles_redistribution"),
            ],
        },
        Group {
            title: "Fast multipole",
            params: vec![
                b("fmm", true, "Use fast multipole method")
                    .help("Needs the octree settings below. Turn off for small cases.")
                    .always(),
                b("fmm_panels", false, "FMM for panels too").when("fmm"),
                rn("box_length", 10.0, "Octree box length [m]").when("fmm"),
                P::new("n_box", Kind::IVec3, None, "Boxes per direction")
                    .gui(Val::Vec(vec![2.0, 2.0, 2.0]))
                    .when("fmm"),
                vn("octree_origin", [-10.0, -10.0, -10.0], "Octree origin [m]").when("fmm"),
                inone("n_octree_levels", 6, "Octree levels").when("fmm"),
                inone("min_octree_part", 5, "Min. particles per leaf").when("fmm"),
                inone("multipole_degree", 2, "Multipole degree").when("fmm"),
                b("dyn_layers", false, "Dynamic layers").when("fmm"),
                inone("nmax_octree_levels", 8, "Max. octree levels").when("dyn_layers"),
                rn("leaves_time_ratio", 2.0, "Leaves time ratio").when("dyn_layers"),
            ],
        },
        Group {
            title: "Singularity radii",
            params: vec![
                r("far_field_ratio_doublet", 10.0, "Far-field ratio, doublets"),
                r("far_field_ratio_source", 10.0, "Far-field ratio, sources"),
                r("doublet_threshold", 1.0e-6, "In-plane doublet threshold"),
                r("rankine_rad", 0.1, "Rankine core radius"),
                r("vortex_rad", 0.1, "Particle core radius"),
                r("k_vortex_rad", 1.0, "Particle core coefficient"),
                r("cutoff_rad", 0.001, "Cut-off radius"),
            ],
        },
        Group {
            title: "Lifting line",
            params: vec![
                {
                    let mut p = P::new("ll_solver", Kind::Choice, Some(Val::Str("GammaMethod".into())), "LL solver");
                    p.choices = &["GammaMethod", "AlphaMethod"];
                    p
                },
                i("ll_max_iter", 100, "Max. iterations"),
                r("ll_tol", 1.0e-6, "Tolerance"),
                r("ll_damp", 25.0, "Damping"),
                b("ll_reynolds_corrections", false, "Reynolds corrections"),
                r("ll_reynolds_corrections_nfact", 0.2, "Reynolds exponent").when("ll_reynolds_corrections"),
                b("ll_stall_regularisation", true, "Stall regularisation"),
                i("ll_stall_regularisation_nelems", 1, "Regularised elements").when("ll_stall_regularisation"),
                i("ll_stall_regularisation_niters", 1, "Steps between regularisations")
                    .when("ll_stall_regularisation"),
                r("ll_stall_regularisation_alpha_stall", 15.0, "Stall angle [deg]")
                    .when("ll_stall_regularisation"),
                r("ll_artificial_viscosity", 0.0, "Artificial viscosity"),
                b("ll_artificial_viscosity_adaptive", false, "Adaptive artificial viscosity"),
                rn("ll_artificial_viscosity_adaptive_alpha", 15.0, "Adaptive: reference AoA [deg]")
                    .when("ll_artificial_viscosity_adaptive"),
                rn("ll_artificial_viscosity_adaptive_dalpha", 3.0, "Adaptive: AoA band [deg]")
                    .when("ll_artificial_viscosity_adaptive"),
                b("ll_loads_avl", false, "AVL-style inviscid loads"),
            ],
        },
        Group {
            title: "Vortex lattice / Kutta",
            params: vec![
                r("vl_relax", 0.3, "VL relaxation factor"),
                i("vl_maxiter", 100, "VL max. iterations"),
                r("vl_tol", 1.0e-2, "VL tolerance"),
                i("vl_start_step", 0, "VL correction start step"),
                b("vl_dynstall", false, "VL dynamic stall"),
                b("aitken_relaxation", true, "Aitken acceleration"),
                b("vl_average", false, "Average last VL iterations"),
                i("vl_average_iter", 10, "Iterations to average").when("vl_average"),
                b("kutta_correction", false, "Unsteady Kutta correction"),
                r("kutta_beta", 0.01, "Kutta perturbation").when("kutta_correction"),
                r("kutta_tol", 1.0e-4, "Kutta tolerance").when("kutta_correction"),
                i("kutta_maxiter", 100, "Kutta max. iterations").when("kutta_correction"),
                i("kutta_start_step", 1, "Kutta start step").when("kutta_correction"),
                i("kutta_update_jacobian", 1, "Jacobian update interval").when("kutta_correction"),
            ],
        },
        Group {
            title: "Gust / hover aid",
            params: vec![
                b("gust", false, "Gust"),
                s("gust_type", Some("ACM"), "Gust model").when("gust"),
                vn("gust_origin", [0.0, 0.0, 0.0], "Gust origin").when("gust"),
                vn("gust_front_direction", [1.0, 0.0, 0.0], "Front direction").when("gust"),
                rn("gust_front_speed", 1.0, "Front speed [m/s]").when("gust"),
                rn("gust_u_des", 1.0, "Design gust velocity [m/s]").when("gust"),
                v("gust_perturbation_direction", [0.0, 0.0, 1.0], "Perturbation direction").when("gust"),
                rn("gust_gradient", 1.0, "Gust gradient [m]").when("gust"),
                r("gust_start_time", 0.0, "Gust start time [s]").when("gust"),
                b("HCAS", false, "Hover convergence augmentation")
                    .help("Adds a temporary velocity to push the starting vortex away in hover."),
                rn("HCAS_time", 1.0, "HCAS duration [s]").when("HCAS"),
                vn("HCAS_velocity", [0.0, 0.0, -5.0], "HCAS velocity [m/s]").when("HCAS"),
            ],
        },
    ]
}

pub type Sim = BTreeMap<String, Val>;

/// Starting values for a new project.
pub fn solver_defaults() -> Sim {
    let mut m = Sim::new();
    for g in groups() {
        for p in &g.params {
            if let Some(v) = p.start_value() {
                m.insert(p.key.to_string(), v);
            }
        }
    }
    m.insert("fmm".into(), Val::Bool(false));
    m.insert("n_wake_panels".into(), Val::Int(5));
    m.insert("n_wake_particles".into(), Val::Int(200000));
    m
}

/// Is this parameter relevant given the switches it depends on?
pub fn active(p: &P, sim: &Sim) -> bool {
    match p.when {
        None => true,
        Some((k, want)) => {
            if let Some(parent) = find(k) {
                if !active(parent, sim) {
                    return false;
                }
            }
            sim.get(k).and_then(Val::as_bool) == Some(want)
        }
    }
}

pub const TYPE_CHORD: &[&str] = &["uniform", "cosine", "cosineLE", "cosineTE"];
pub const TYPE_SPAN: &[&str] = &["uniform", "cosine", "cosineIB", "cosineOB", "equalarea"];
pub const EL_TYPES: &[(&str, &str)] = &[
    ("p", "Surface panels (thick body)"),
    ("v", "Vortex lattice (thin surface)"),
    ("l", "Lifting line (needs .c81 tables)"),
];
pub const POST_TYPES: &[&str] =
    &["viz", "integral_loads", "sectional_loads", "chordwise_loads", "probes", "flow_field"];
pub const VIZ_VARIABLES: &[&str] = &[
    "Vorticity", "Vorticity_vector", "Pressure", "Cp", "Velocity", "Surface_velocity", "Force", "Moment",
    "Turbulent_viscosity",
];
pub const FIELD_VARIABLES: &[&str] = &["Velocity", "Pressure", "Vorticity", "Cp"];
