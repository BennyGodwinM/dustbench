//! The "Structure & coupling" page (MBDyn through preCICE) and the
//! "Dynamics & stability" results tab that reads MBDyn's node motion.

use crate::app::App;
use crate::coupling::{self, Fit, Motion};
use crate::model::{CoupledComp, RunMode, DOF_NAMES, DOF_SHORT};
use crate::theme::{self, Status};
use crate::view3d::fmt_sig;
use crate::widgets::{self, combo, form, real, real_unit, row, vec3, PlotOpts, Series};
use eframe::egui::{self, Ui};

pub struct CouplingUi {
    pub preview: usize,
    pub motion: Option<Result<Motion, String>>,
    pub node: usize,
    pub show: [bool; 6],
    pub signal: usize,
    pub from: f64,
    fit: Option<((usize, usize, u64, usize), Option<Fit>)>,
    freq: Option<(String, Vec<f64>)>,
}

impl Default for CouplingUi {
    fn default() -> Self {
        CouplingUi { preview: 0, motion: None, node: 0, show: [false; 6], signal: 4, from: 0.0, fit: None, freq: None }
    }
}

const SNIPPET: &str = "force: 9, external structural,\n  socket, create, yes, path, \"$MBSOCK\", no signal,\n  coupling, tight,\n  sorted, yes,\n  orientation, orientation vector,\n  accelerations, yes,\n  <number of nodes>, <node labels…>;";

impl App {
    /// Read MBDyn's node motion of the last coupled run.
    pub fn load_motion(&mut self) {
        let (mov, out) = coupling::motion_files(&self.p);
        let dt = self.p.real("dt").unwrap_or(0.01);
        // MBDyn starts one step before DUST (see the generated model)
        let motion = coupling::read_motion(&mov, &out, self.p.real("tstart").unwrap_or(0.0) - dt, dt);
        let c = &self.p.coupling;
        if c.is_rigid_body() {
            self.cpl.show = std::array::from_fn(|i| c.dofs[i].free);
            if !c.dofs[self.cpl.signal.min(5)].free {
                self.cpl.signal = (0..6).rev().find(|i| c.dofs[*i].free).unwrap_or(4);
            }
        } else if self.cpl.show == [false; 6] {
            self.cpl.show = [false, false, true, false, true, false];
        }
        self.cpl.from = self.p.real("tstart").unwrap_or(0.0);
        self.cpl.node = 0;
        self.cpl.fit = None;
        self.cpl.motion = Some(motion);
    }

    fn wind_off(&mut self) -> Vec<f64> {
        let key = serde_json::to_string(&self.p.coupling).unwrap_or_default();
        match &self.cpl.freq {
            Some((k, f)) if *k == key => f.clone(),
            _ => {
                let f = coupling::wind_off_frequencies(&self.p.coupling);
                self.cpl.freq = Some((key, f.clone()));
                f
            }
        }
    }

    // ------------------------------------------------------------------
    // Structure & coupling
    // ------------------------------------------------------------------

    pub fn page_coupling(&mut self, ui: &mut Ui) {
        egui::Panel::right("cpl_preview").default_size(470.0).min_size(260.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.strong("What the coupling writes");
            let files = coupling::files(&self.p);
            if files.is_empty() {
                ui.label(theme::muted("Switch the coupling on to see the files."));
                return;
            }
            self.cpl.preview = self.cpl.preview.min(files.len());
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.cpl.preview, files.len(), "DUST keywords");
                for (i, (name, _)) in files.iter().enumerate() {
                    ui.selectable_value(&mut self.cpl.preview, i, name.as_str());
                }
            });
            ui.separator();
            let text = match files.get(self.cpl.preview) {
                Some((_, text)) => text.clone(),
                None => {
                    let mut t = String::new();
                    for c in &self.p.components {
                        let lines = coupling::component_lines(&self.p, c);
                        if !lines.is_empty() {
                            t.push_str(&format!("! added to {}\n", c.geo_file));
                            lines.iter().for_each(|(k, v)| t.push_str(&format!("{k} = {v}\n")));
                            t.push('\n');
                        }
                    }
                    t.push_str("! added to dust.in\n");
                    coupling::solver_lines(&self.p).iter().for_each(|(k, v)| t.push_str(&format!("{k} = {v}\n")));
                    t
                }
            };
            widgets::preview(ui, "cpl_text", &text);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.coupling_form(ui));
        });
    }

    fn coupling_form(&mut self, ui: &mut Ui) {
        ui.heading("Structure and coupling");
        ui.label(theme::muted(
            "Couples DUST to the multibody solver MBDyn through preCICE: the air loads move the structure, and the motion changes the air loads. \
             The result is the dynamic response, and from it frequency, damping and stability (Results, Dynamics & stability).",
        ));
        ui.add_space(4.0);
        ui.checkbox(&mut self.p.coupling.enabled, "Couple this case to MBDyn");
        if !self.p.coupling.enabled {
            ui.label(theme::muted("Off: DUST runs on its own, with the motion prescribed on the Reference frames page."));
            return;
        }
        if self.p.runner.mode == RunMode::Demo {
            theme::status(ui, Status::Warn, "Demo mode: the body motion is made up by the GUI (springs plus a rough air load). It shows the workflow, not a DUST–MBDyn result.");
        }
        egui::CollapsingHeader::new("What a coupled run needs (inside WSL)").default_open(false).show(ui, |ui| {
            ui.label("• DUST built from source with the option -DWITH_PRECICE=ON. The downloadable DUST packages do not include the coupling.");
            ui.label("• preCICE version 2 and its Python package pyprecice.");
            ui.label("• MBDyn (develop branch) configured with --enable-python.");
            ui.label("• DUST's adapter scripts mbdynAdapter.py and mbdynInterface.py (folder utils/adapter in the DUST source).");
            ui.horizontal(|ui| {
                if ui.button("Set up in WSL…").on_hover_text("Opens the set-up script in its own window. It explains each step and asks before it downloads or installs.").clicked() {
                    match crate::update::open_deps_setup() {
                        Ok(()) => self.say(Status::Info, "The set-up script is open in its own window."),
                        Err(e) => self.say(Status::Bad, e),
                    }
                }
                ui.label(theme::muted("See also the guide: Coupled runs."));
            });
        });

        theme::section(ui, "Coupled components");
        ui.label(theme::muted("Ticked components are moved by the structure and pass their air loads to it."));
        let names: Vec<String> = self.p.components.iter().map(|c| c.name.clone()).collect();
        for name in &names {
            let mut on = self.p.coupling.comp(name).is_some();
            if ui.checkbox(&mut on, name.as_str()).changed() {
                if on {
                    self.p.coupling.components.push(CoupledComp { name: name.clone(), ..Default::default() });
                } else {
                    self.p.coupling.components.retain(|c| c.name != *name);
                }
            }
        }
        let gone: Vec<String> = self.p.coupling.components.iter().filter(|c| !names.contains(&c.name)).map(|c| c.name.clone()).collect();
        for name in gone {
            ui.horizontal(|ui| {
                theme::status(ui, Status::Warn, &format!("'{name}' is no longer a component."));
                if ui.small_button("Remove").clicked() {
                    self.p.coupling.components.retain(|c| c.name != name);
                }
            });
        }

        theme::section(ui, "Structure");
        let mut rigid = self.p.coupling.is_rigid_body();
        ui.radio_value(&mut rigid, true, "Rigid body on springs: the GUI writes the MBDyn model");
        ui.radio_value(&mut rigid, false, "My own MBDyn model (flexible wings, rotors, mechanisms)");
        self.p.coupling.structure = if rigid { "rigid_body" } else { "custom" }.into();
        ui.add_space(4.0);
        if rigid {
            self.rigid_body_form(ui);
        } else {
            self.custom_model_form(ui);
        }

        theme::section(ui, "Coupling iterations");
        let c = &mut self.p.coupling;
        form(ui, "cpl_iter", |ui| {
            row(ui, "Most iterations per step", "DUST and MBDyn repeat each time step until loads and motion agree, at most this often", |ui| {
                widgets::count(ui, &mut c.max_iterations, 1, 1000);
            });
            row(ui, "Agreement needed", "Relative change of position, rotation and velocities below which a step counts as converged", |ui| {
                real(ui, &mut c.tolerance);
            });
            row(ui, "First relaxation", "Share of the new loads taken in the first iteration (Aitken relaxation). Lower is more robust, slower", |ui| {
                ui.add(egui::DragValue::new(&mut c.relaxation).speed(0.005).range(0.001..=1.0));
            });
        });

        theme::section(ui, "Programs inside WSL");
        form(ui, "cpl_prog", |ui| {
            row(ui, "DUST adapter folder", "Linux folder holding mbdynAdapter.py and mbdynInterface.py. Empty: already on PYTHONPATH", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.adapter_dir).hint_text("on PYTHONPATH").desired_width(360.0));
            });
            row(ui, "MBDyn Python folder", "Linux folder holding MBDyn's Python module (mbc_py_interface)", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.mbdyn_python).desired_width(360.0));
            });
            row(ui, "Python", "", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.python).desired_width(180.0));
            });
            row(ui, "MBDyn", "", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.mbdyn).desired_width(180.0));
            });
        });
        theme::section(ui, "Own files");
        form(ui, "cpl_own", |ui| {
            row(ui, "preCICE configuration", "Your own file, relative to the case folder. Empty: the program writes precice-config.xml from the settings above. Your file is never overwritten", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.precice_file).hint_text("written by the program").desired_width(360.0));
            });
            row(ui, "Run script", "Your own script for the coupled solver stage, started with the Python above from the case folder. Empty: the program writes run_coupled.py. Your file is never overwritten", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.run_script).hint_text("written by the program").desired_width(360.0));
            });
        });
        ui.add_space(8.0);
        ui.label(theme::muted("The Run page starts DUST, MBDyn and the adapter together when the solver runs. MBDyn's output goes to structure/Output in the case folder."));
    }

    fn rigid_body_form(&mut self, ui: &mut Ui) {
        let c = &mut self.p.coupling;
        form(ui, "cpl_body", |ui| {
            row(ui, "Body node [m]", "Where the body is held and where it meets the air loads, in the starting position (global axes)", |ui| {
                vec3(ui, &mut c.node);
            });
            row(ui, "Mass [kg]", "", |ui| {
                real(ui, &mut c.mass);
            });
            row(ui, "Centre of mass from node [m]", "Offset of the centre of mass from the body node. An offset couples translation and rotation", |ui| {
                vec3(ui, &mut c.cg);
            });
            row(ui, "Inertia Ixx, Iyy, Izz [kg m²]", "About the centre of mass, global axes", |ui| {
                vec3(ui, &mut c.inertia);
            });
            row(ui, "Gravity", "9.81 m/s² along -z", |ui| {
                ui.checkbox(&mut c.gravity, "");
            });
        });
        ui.add_space(6.0);
        ui.label("Directions the body can move in. Locked directions are held rigidly.");
        egui::Grid::new("cpl_dofs").num_columns(6).striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
            for h in ["Direction", "Free", "Spring", "Damper", "Start", "Start rate"] {
                ui.label(theme::muted(h));
            }
            ui.end_row();
            for (i, d) in c.dofs.iter_mut().enumerate() {
                let rot = i >= 3;
                ui.label(DOF_NAMES[i]);
                ui.checkbox(&mut d.free, "");
                if d.free {
                    real_unit(ui, &mut d.stiffness, if rot { "N m/rad" } else { "N/m" });
                    real_unit(ui, &mut d.damping, if rot { "N m s/rad" } else { "N s/m" });
                    real_unit(ui, &mut d.initial, if rot { "deg" } else { "m" });
                    real_unit(ui, &mut d.initial_rate, if rot { "deg/s" } else { "m/s" });
                } else {
                    for _ in 0..4 {
                        ui.label(theme::muted("locked"));
                    }
                }
                ui.end_row();
            }
        });
        let freqs = self.wind_off();
        if freqs.is_empty() {
            ui.label(theme::muted("No sprung direction: the body has no natural frequency of its own."));
        } else {
            let list = freqs.iter().map(|f| format!("{} Hz", fmt_sig(*f))).collect::<Vec<_>>().join(", ");
            ui.label(format!("Natural frequencies without air loads: {list}"));
            let dt = self.p.real("dt").unwrap_or(0.0);
            if let Some(top) = freqs.last().filter(|f| dt > 0.0 && 1.0 / (**f * dt) < 20.0) {
                theme::status(ui, Status::Warn, &format!("The time step gives only {:.0} steps per cycle of the {} Hz motion. Use at least 20 (Solver settings).", 1.0 / (top * dt), fmt_sig(*top)));
            }
        }
    }

    fn custom_model_form(&mut self, ui: &mut Ui) {
        let c = &mut self.p.coupling;
        form(ui, "cpl_custom", |ui| {
            row(ui, "MBDyn input file", "Relative to the case folder", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.mbd_file).desired_width(320.0));
            });
            row(ui, "Node positions file", "One line 'x y z' per node of the external force element, in the order of that element (starting position)", |ui| {
                ui.add(egui::TextEdit::singleline(&mut c.nodes_file).desired_width(320.0));
            });
        });
        ui.add_space(4.0);
        ui.label("How each coupled component follows the nodes:");
        egui::Grid::new("cpl_kinds").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
            for (i, cc) in c.components.iter_mut().enumerate() {
                ui.label(cc.name.as_str());
                combo(ui, ("cpl_kind", i), &mut cc.kind, &["rigid", "rbf"]);
                if cc.kind == "rbf" {
                    ui.add(egui::TextEdit::singleline(&mut cc.node_file).hint_text("file with this component's nodes").desired_width(260.0));
                } else {
                    ui.label(theme::muted("moves as one piece with the node at the body-node position below"));
                }
                ui.end_row();
            }
        });
        form(ui, "cpl_custom_node", |ui| {
            row(ui, "Node of rigid components [m]", "coupling_node of every component coupled as 'rigid'", |ui| {
                vec3(ui, &mut c.node);
            });
        });
        ui.add_space(4.0);
        ui.label("Your MBDyn model needs this element, with the socket path exactly as shown (the run script sets MBSOCK):");
        widgets::command(ui, SNIPPET);
        ui.label(theme::muted("Use 'default orientation: orientation vector;' and text output so the Dynamics tab can read the .mov file. MBDyn should start one time step before DUST, with the same time step."));
    }

    // ------------------------------------------------------------------
    // Results: Dynamics & stability
    // ------------------------------------------------------------------

    pub fn results_dynamics(&mut self, ui: &mut Ui) {
        if !self.p.coupling.enabled {
            ui.add_space(12.0);
            ui.label("This tab shows the motion of a case coupled to MBDyn, and whether it is stable.");
            ui.label(theme::muted("Switch the coupling on, on the Structure & coupling page. For stability without structural motion (static stability), use the Sweeps & stability page."));
            return;
        }
        if self.cpl.motion.is_none() {
            self.load_motion();
        }
        let motion = match &self.cpl.motion {
            Some(Ok(m)) if m.steps() >= 2 => m.clone(),
            other => {
                ui.add_space(12.0);
                match other {
                    Some(Err(e)) => theme::status(ui, Status::Info, &format!("No motion to show yet. {e}")),
                    _ => theme::status(ui, Status::Info, "The motion file holds fewer than two steps."),
                }
                ui.label(theme::muted("Run the solver with the coupling on; MBDyn writes the motion of its nodes while it runs."));
                if ui.button("Read again").clicked() {
                    self.load_motion();
                }
                return;
            }
        };
        let n = motion.steps();
        self.cpl.node = self.cpl.node.min(motion.labels.len() - 1);
        let node = &motion.nodes[self.cpl.node][..n];
        let time = &motion.time[..n];
        // translations are shown as movement away from the starting position
        let reference: [f64; 3] = if self.p.coupling.is_rigid_body() { self.p.coupling.node } else { [node[0][0], node[0][1], node[0][2]] };
        let values = |k: usize| -> Vec<f64> {
            let mut v = coupling::signal(node, k);
            if k < 3 {
                v.iter_mut().for_each(|x| *x -= reference[k]);
            }
            v
        };

        // the fit, kept until its inputs change
        self.cpl.signal = self.cpl.signal.min(5);
        self.cpl.from = self.cpl.from.clamp(time[0], time[n - 1]);
        let key = (self.cpl.node, self.cpl.signal, self.cpl.from.to_bits(), n);
        if self.cpl.fit.as_ref().map(|f| f.0) != Some(key) {
            let first = time.iter().position(|t| *t >= self.cpl.from - 1e-12).unwrap_or(0);
            let y = values(self.cpl.signal);
            self.cpl.fit = Some((key, coupling::fit_modes(&time[first..], &y[first..])));
        }
        let fit = self.cpl.fit.as_ref().and_then(|f| f.1.clone());
        let unit = if self.cpl.signal < 3 { "m" } else { "deg" };

        egui::Panel::left("dyn_side").default_size(380.0).min_size(300.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.p.runner.mode == RunMode::Demo {
                    theme::status(ui, Status::Warn, "Demo mode: this motion is made up by the GUI, not computed by DUST and MBDyn.");
                }
                theme::section(ui, "What to show");
                if motion.labels.len() > 1 {
                    ui.horizontal(|ui| {
                        ui.label("Node");
                        egui::ComboBox::from_id_salt("dyn_node").selected_text(motion.labels[self.cpl.node].to_string()).show_ui(ui, |ui| {
                            for (i, l) in motion.labels.iter().enumerate() {
                                ui.selectable_value(&mut self.cpl.node, i, l.to_string());
                            }
                        });
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in DOF_SHORT.iter().enumerate() {
                        ui.checkbox(&mut self.cpl.show[i], *name);
                    }
                });
                if ui.button("Read again").on_hover_text("Re-read MBDyn's output files").clicked() {
                    self.cpl.motion = None;
                }

                theme::section(ui, "Stability of the motion");
                form(ui, "dyn_fit", |ui| {
                    row(ui, "Judge from", "The motion whose frequency and damping are measured", |ui| {
                        egui::ComboBox::from_id_salt("dyn_signal").selected_text(DOF_SHORT[self.cpl.signal]).show_ui(ui, |ui| {
                            for (i, name) in DOF_SHORT.iter().enumerate() {
                                ui.selectable_value(&mut self.cpl.signal, i, *name);
                            }
                        });
                    });
                    row(ui, "From t =", "Leave out the start-up of the flow if it disturbs the motion", |ui| {
                        real_unit(ui, &mut self.cpl.from, "s");
                    });
                });
                match &fit {
                    None => theme::status(ui, Status::Info, "This direction does not move enough to measure."),
                    Some(fit) => {
                        let (kind, text) = coupling::verdict(fit);
                        theme::status(ui, kind, &text);
                        ui.add_space(4.0);
                        egui::Grid::new("dyn_modes").num_columns(5).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                            for h in ["Frequency", "Damping ratio", "Growth rate", "Half / double", "Size"] {
                                ui.label(theme::muted(h));
                            }
                            ui.end_row();
                            for m in &fit.modes {
                                ui.label(if m.freq_hz > 0.0 { format!("{} Hz", fmt_sig(m.freq_hz)) } else { "no oscillation".into() });
                                ui.label(if m.freq_hz > 0.0 { format!("{:.2} %", 100.0 * m.zeta) } else { "–".into() });
                                ui.label(format!("{} 1/s", fmt_sig(m.sigma)));
                                ui.label(if m.sigma.abs() > 1e-9 { format!("{} s {}", fmt_sig(2f64.ln() / m.sigma.abs()), if m.sigma < 0.0 { "to half" } else { "to double" }) } else { "–".into() });
                                ui.label(format!("{} {unit}", fmt_sig(m.amplitude)));
                                ui.end_row();
                            }
                        });
                        ui.label(theme::muted(format!(
                            "Fitted as decaying or growing sine waves around {} {unit}. The fit leaves {:.1} % of the motion unexplained{}.",
                            fmt_sig(fit.offset),
                            100.0 * fit.residual,
                            if fit.residual > 0.15 { ": treat the numbers with caution" } else { "" }
                        )));
                        ui.label(theme::muted("Negative growth rate and positive damping ratio mean the motion dies out. Flutter shows as a damping ratio that falls through zero as speed rises: repeat the run at several speeds to find where."));
                    }
                }
                if self.p.coupling.is_rigid_body() {
                    let freqs = self.wind_off();
                    if !freqs.is_empty() {
                        theme::section(ui, "For comparison");
                        ui.label(format!("Natural frequencies without air loads: {}", freqs.iter().map(|f| format!("{} Hz", fmt_sig(*f))).collect::<Vec<_>>().join(", ")));
                    }
                }
                ui.add_space(6.0);
                ui.label(theme::muted(if motion.time_from_file { "Time is read from MBDyn's .out file." } else { "MBDyn's .out file lists no step times; time is assumed to start one step before DUST." }));
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let lines = |range: std::ops::Range<usize>| -> Vec<Series> {
                    range.filter(|k| self.cpl.show[*k]).map(|k| Series::new(DOF_SHORT[k], k, time.iter().zip(values(k)).map(|(t, v)| [*t, v]).collect())).collect()
                };
                let (tr, ro) = (lines(0..3), lines(3..6));
                let shown = usize::from(!tr.is_empty()) + usize::from(!ro.is_empty());
                if shown == 0 {
                    widgets::empty_plot(ui, 200.0, "Tick a direction on the left");
                    return;
                }
                let each = ((ui.available_height() - 70.0) / shown as f32).clamp(160.0, 420.0);
                let mark = Some(self.cpl.from).filter(|f| *f > time[0]);
                if !tr.is_empty() {
                    ui.strong("Movement of the node from its starting position [m]");
                    widgets::plot(ui, "dyn_tr", &tr, PlotOpts { height: each, zero_line: true, mark_x: mark, ..Default::default() });
                }
                if !ro.is_empty() {
                    ui.strong("Rotation of the node [deg]");
                    widgets::plot(ui, "dyn_ro", &ro, PlotOpts { height: each, zero_line: true, mark_x: mark, ..Default::default() });
                }
                ui.label(theme::muted("Rotations are MBDyn's rotation vector, shown in degrees: for one rotating direction it is the angle itself. The dashed line marks where the stability fit starts."));
            });
        });
    }
}
