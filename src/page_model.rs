//! Pages that define the case: Project, Geometry & mesh, Reference frames,
//! Solver settings.

use crate::app::App;
use crate::dustio;
use crate::mesher::{self, Xf};
use crate::model::{Component, Dof, Reference, Region, RunMode, Section, IDENTITY, TEMPLATES};
use crate::runner::Stage;
use crate::schema::{self, Kind, Val};
use crate::theme::{self, Status};
use crate::view3d::fmt_sig;
use crate::widgets::{self, combo, combo_owned, form, real, real_unit, row, vec3};
use eframe::egui::{self, Ui};

const MESH_TYPES: &[&str] = &["parametric", "basic", "cgns", "pointwise", "revolution"];
const RELEASES: &str = "https://public.gitlab.polimi.it/DAER/dust/-/releases";

/// A file the user is asked to pick, handled after the page is drawn.
enum Pick {
    Airfoil(usize),
    Table(usize),
    Mesh,
}

impl App {
    // ------------------------------------------------------------------
    // Project
    // ------------------------------------------------------------------

    pub fn page_project(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.heading("Project");
            ui.label(theme::muted("A project is a folder: the GUI keeps its settings there and writes DUST's input files into it."));
            ui.add_space(6.0);
            let mut save_as = false;
            form(ui, "project_form", |ui| {
                row(ui, "Name", "", |ui| {
                    ui.text_edit_singleline(&mut self.p.name);
                });
                row(ui, "Folder", "", |ui| {
                    ui.horizontal(|ui| {
                        match &self.p.path {
                            Some(f) => {
                                ui.label(widgets::short_path(f, 70));
                                if ui.button("Show in Explorer").clicked() {
                                    widgets::open_folder(f);
                                }
                            }
                            None => {
                                ui.label(theme::muted("not saved yet"));
                            }
                        }
                        save_as = ui.button("Save to folder…").clicked();
                    });
                });
            });
            if save_as {
                self.save_as();
            }

            if !self.notes.is_empty() {
                theme::section(ui, "Notes from the import");
                for n in &self.notes {
                    theme::status(ui, Status::Warn, n);
                }
            }

            theme::section(ui, "Start from a template");
            let mut pick = None;
            ui.horizontal_wrapped(|ui| {
                for (name, hint, make) in TEMPLATES {
                    if ui.button(*name).on_hover_text(*hint).clicked() {
                        pick = Some((*make, *name));
                    }
                }
            });
            ui.label(theme::muted("A template replaces the current project in this window. Files already on disk are not touched."));
            if let Some((make, name)) = pick {
                self.new_from(make, name);
            }

            theme::section(ui, "How DUST is run");
            let r = &mut self.p.runner;
            ui.radio_value(&mut r.mode, RunMode::Wsl, "DUST inside WSL (Linux on Windows): the official DUST packages are for Ubuntu");
            ui.radio_value(&mut r.mode, RunMode::Native, "DUST executables built for Windows");
            ui.radio_value(&mut r.mode, RunMode::Demo, "Demo: built-in stand-in that writes synthetic data (to try the GUI without DUST)");
            if r.mode == RunMode::Demo {
                theme::status(ui, Status::Warn, "Demo results are made-up numbers in DUST's file layout. They are not aerodynamic results.");
            }
            ui.add_space(4.0);
            form(ui, "runner_form", |ui| {
                if r.mode == RunMode::Wsl {
                    row(ui, "WSL distribution", "Leave empty to use the default distribution (see: wsl -l -v)", |ui| {
                        ui.add(egui::TextEdit::singleline(&mut r.distro).hint_text("default").desired_width(180.0));
                    });
                }
                if r.mode != RunMode::Demo {
                    let hint = if r.mode == RunMode::Wsl { "Linux path, e.g. /usr/local/bin. Empty: found on PATH" } else { "Windows folder holding dust.exe. Empty: found on PATH" };
                    row(ui, "DUST folder", hint, |ui| {
                        ui.add(egui::TextEdit::singleline(&mut r.bin_dir).hint_text("on PATH").desired_width(320.0));
                    });
                    row(ui, "Threads", "OMP_NUM_THREADS. 0 lets DUST use all cores.", |ui| {
                        widgets::count(ui, &mut r.threads, 0, 512);
                    });
                }
            });
            if r.mode != RunMode::Demo {
                egui::CollapsingHeader::new("Own programs and environment").id_salt("runner_own").show(ui, |ui| {
                    ui.label(theme::muted("For a build of your own, a wrapper script, or a cluster environment. Leave everything empty to run DUST as installed."));
                    form(ui, "runner_own_form", |ui| {
                        let names = ["dust_pre", "dust", "dust_post"];
                        for (k, label) in ["Preprocessor", "Solver", "Post-processor"].into_iter().enumerate() {
                            row(ui, label, "A program name (looked up in the DUST folder or on PATH) or a full path. It is started with the input file as its only argument.", |ui| {
                                ui.add(egui::TextEdit::singleline(&mut r.programs[k]).hint_text(names[k]).desired_width(320.0));
                            });
                        }
                        if r.mode == RunMode::Wsl {
                            row(ui, "Before each run", "One shell line run inside WSL before the program, e.g.  source ~/dust-env.sh  or  module load dust", |ui| {
                                ui.add(egui::TextEdit::singleline(&mut r.setup).hint_text("nothing").desired_width(320.0));
                            });
                        }
                    });
                    ui.label("Environment variables, one NAME = value per line:");
                    let mut text: String = r.env.iter().map(|(k, v)| format!("{k} = {v}\n")).collect();
                    if ui.add(egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(420.0).font(egui::TextStyle::Monospace)).changed() {
                        r.env = key_values(&text);
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.checking, egui::Button::new("Test connection")).clicked() {
                    self.start_check();
                }
                if self.checking {
                    ui.spinner();
                    ui.label(theme::muted("WSL can take a few seconds to start"));
                }
            });
            for line in &self.check {
                theme::status(ui, line.status, &line.text);
            }

            if self.p.runner.mode == RunMode::Wsl {
                egui::CollapsingHeader::new("Set up DUST in WSL by hand (once)").default_open(self.check.iter().any(|c| c.status == Status::Bad)).show(ui, |ui| {
                    ui.label(theme::muted(
                        "One way of several. 'Install dependencies' under Updates does these steps for you, and any distribution or build of DUST works: \
                         name the distribution above, and your own program names or paths under 'Own programs and environment'.",
                    ));
                    ui.add_space(4.0);
                    ui.label("1. Install WSL with Ubuntu 22.04. In PowerShell opened as administrator:");
                    widgets::command(ui, "wsl --install -d Ubuntu-22.04");
                    ui.label(theme::muted("Restart Windows when asked, then start Ubuntu once from the Start menu and choose a user name and password."));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("2. Download the DUST package for Ubuntu 22.04 (\"jammy\" .deb) from the");
                        ui.hyperlink_to("DUST releases page", RELEASES);
                        ui.label("into your Downloads folder. Then, in the Ubuntu terminal:");
                    });
                    widgets::command(ui, "cd \"$(wslpath \"$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\\r')\")/Downloads\"");
                    widgets::command(ui, "sudo apt update && sudo apt install ./dust*.deb");
                    ui.label(theme::muted("If DUST ends up outside the usual program folders, enter its folder under 'DUST folder' above."));
                    ui.add_space(6.0);
                    ui.label("3. Come back here and click Test connection.");
                });
            }

            theme::section(ui, "Preprocessor file");
            form(ui, "pre_form", |ui| {
                row(ui, "Geometry file", "The file dust_pre writes and the solver reads (file_name in dust_pre.in, geometry_file in dust.in)", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.p.pre_output).desired_width(260.0));
                });
            });
            extra_lines(ui, "pre_extra", "Anything dust_pre accepts that has no field in the program, written to dust_pre.in as typed.", &mut self.p.pre_extra);

            self.updates_section(ui);

            theme::section(ui, "Checks");
            let problems = dustio::validate(&self.p);
            if problems.is_empty() {
                theme::status(ui, Status::Good, "Nothing missing that the GUI can see.");
            }
            for m in &problems {
                theme::status(ui, Status::Warn, m);
            }
            ui.label(theme::muted("These checks cover what the GUI knows about. DUST itself has the last word when it reads the files."));
        });
    }

    // ------------------------------------------------------------------
    // shared: the model preview
    // ------------------------------------------------------------------

    fn model_view(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            self.geo_view.toolbar(ui);
            if self.pre_geo.is_some() {
                ui.checkbox(&mut self.show_pre, "Mesh from dust_pre").on_hover_text("Show the mesh dust_pre wrote, instead of the GUI's own preview");
            }
        });
        let stats_h = 44.0 + 26.0 * (self.geo_stats.len().min(5) as f32 + 1.0) + 24.0 * self.geo_warn.len().min(3) as f32;
        let h = (ui.available_height() - stats_h).max(120.0);
        ui.allocate_ui(egui::vec2(ui.available_width(), h), |ui| {
            let empty = self.geo_stats.is_empty();
            let r = self.geo_view.ui(ui);
            if empty {
                ui.painter().text(r.rect.center(), egui::Align2::CENTER_CENTER, "Nothing to show yet", egui::FontId::proportional(13.0), theme::th().muted);
            }
        });
        ui.label(theme::muted("Drag: rotate · right-drag or Shift-drag: pan · wheel: zoom · double-click: fit"));
        egui::ScrollArea::vertical().id_salt("model_stats").show(ui, |ui| {
            egui::Grid::new("mesh_stats").num_columns(6).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                for h in ["Component", "Points", "Elements", "Area [m²]", "Edge min – max [m]", "Worst aspect"] {
                    ui.label(theme::muted(h));
                }
                ui.end_row();
                for (name, s) in &self.geo_stats {
                    ui.label(name);
                    ui.label(s.n_points.to_string());
                    ui.label(s.n_elems.to_string());
                    ui.label(fmt_sig(s.area));
                    ui.label(format!("{} – {}", fmt_sig(s.min_edge), fmt_sig(s.max_edge)));
                    ui.label(format!("{:.1}", s.max_aspect));
                    ui.end_row();
                }
            });
            for w in self.geo_warn.iter().take(6) {
                theme::status(ui, Status::Warn, w);
            }
        });
    }

    /// Copy a picked file into the project (DUST in WSL cannot follow Windows paths) and return its case-relative path.
    fn bring_file(&mut self, title: &str, sub: &str, exts: &[&str]) -> Option<String> {
        if !self.ensure_folder() {
            return None;
        }
        let root = self.p.path.clone()?;
        let mut dialog = rfd::FileDialog::new().set_title(title).set_directory(&root);
        if !exts.is_empty() {
            dialog = dialog.add_filter(title, exts).add_filter("All files", &["*"]);
        }
        let file = dialog.pick_file()?;
        if let Ok(rel) = file.strip_prefix(&root) {
            return Some(format!("./{}", rel.to_string_lossy().replace('\\', "/")));
        }
        let name = file.file_name()?.to_string_lossy().to_string();
        let dir = root.join(sub);
        let target = dir.join(&name);
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(&file, &target)) {
            self.say(Status::Bad, format!("Could not copy {name} into the project: {e}"));
            return None;
        }
        self.say(Status::Good, format!("Copied {name} into the project folder ({sub}/)."));
        Some(format!("./{sub}/{name}"))
    }

    // ------------------------------------------------------------------
    // Geometry & mesh
    // ------------------------------------------------------------------

    pub fn page_geometry(&mut self, ui: &mut Ui) {
        self.sel_comp = self.sel_comp.min(self.p.components.len().saturating_sub(1));
        self.sync_model_scene();
        egui::Panel::left("geo_list").default_size(200.0).show(ui, |ui| self.component_list(ui));
        egui::Panel::right("geo_view").default_size(500.0).min_size(320.0).show(ui, |ui| self.model_view(ui));
        let mut pick = None;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let tags = self.p.ref_tags();
                let i = self.sel_comp;
                match self.p.components.get_mut(i) {
                    Some(c) => pick = component_editor(ui, c, &tags),
                    None => {
                        ui.label("No components yet. Add one on the left.");
                    }
                }
            });
        });
        let i = self.sel_comp;
        match pick {
            Some(Pick::Airfoil(s)) => {
                if let Some(f) = self.bring_file("Airfoil coordinates", "airfoils", &["dat"]) {
                    self.p.components[i].sections[s].airfoil = f;
                }
            }
            Some(Pick::Table(s)) => {
                if let Some(f) = self.bring_file("Airfoil table", "airfoils", &["c81"]) {
                    self.p.components[i].sections[s].airfoil_table = f;
                }
            }
            Some(Pick::Mesh) => {
                if let Some(f) = self.bring_file("Mesh file", "meshes", &[]) {
                    self.p.components[i].mesh_file = f;
                }
            }
            None => {}
        }
    }

    fn component_list(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.strong("Components");
        for (i, c) in self.p.components.iter().enumerate() {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, theme::series(i));
                if ui.selectable_label(self.sel_comp == i, &c.name).clicked() {
                    self.sel_comp = i;
                }
            });
        }
        ui.add_space(6.0);
        let unique = |base: &str, taken: &dyn Fn(&str) -> bool| -> String {
            (1..).map(|k| if k == 1 { base.to_string() } else { format!("{base}{k}") }).find(|n| !taken(n)).unwrap()
        };
        let mut add: Option<Component> = None;
        ui.menu_button("Add component", |ui| {
            for (code, label) in schema::EL_TYPES {
                if ui.button(*label).clicked() {
                    add = Some(Component {
                        el_type: code.to_string(),
                        sections: vec![Section::default(), Section::default()],
                        regions: vec![Region::default()],
                        ..Default::default()
                    });
                    ui.close();
                }
            }
            if ui.button("From a mesh file (CGNS, …)").clicked() {
                add = Some(Component { mesh_file_type: "cgns".into(), ..Default::default() });
                ui.close();
            }
        });
        let has = !self.p.components.is_empty();
        if ui.add_enabled(has, egui::Button::new("Duplicate")).clicked() {
            add = Some(self.p.components[self.sel_comp].clone());
        }
        if let Some(mut c) = add {
            let comps = &self.p.components;
            let base = if c.name.is_empty() { "component".to_string() } else { c.name.clone() };
            c.name = unique(&base, &|n| comps.iter().any(|o| o.name == n));
            c.geo_file = unique(&c.name, &|n| comps.iter().any(|o| o.geo_file == format!("{n}.in"))) + ".in";
            if c.ref_tag.is_empty() || !self.p.ref_tags().contains(&c.ref_tag) {
                c.ref_tag = "0".into();
            }
            self.p.components.push(c);
            self.sel_comp = self.p.components.len() - 1;
        }
        if ui.add_enabled(has, egui::Button::new("Delete")).clicked() {
            self.p.components.remove(self.sel_comp);
            self.sel_comp = self.sel_comp.saturating_sub(1);
        }
        ui.add_space(10.0);
        ui.separator();
        ui.label(theme::muted("The preview is the GUI's own mesher. dust_pre builds the mesh DUST actually uses:"));
        if ui.add_enabled(!self.running(), egui::Button::new("Run dust_pre")).clicked() {
            self.request_run(vec![Stage::Pre]);
        }
        if let Some((Stage::Pre, ok, text)) = &self.last_done {
            theme::status(ui, if *ok { Status::Good } else { Status::Bad }, text);
        }
    }

    // ------------------------------------------------------------------
    // Reference frames
    // ------------------------------------------------------------------

    pub fn page_frames(&mut self, ui: &mut Ui) {
        self.sel_ref = self.sel_ref.min(self.p.references.len().saturating_sub(1));
        self.sync_model_scene();
        egui::Panel::left("ref_list").default_size(200.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.strong("Reference frames");
            ui.label(theme::muted("0  (fixed, global)"));
            for (i, r) in self.p.references.iter().enumerate() {
                let depth = chain_depth(&self.p.references, &r.tag);
                ui.horizontal(|ui| {
                    ui.add_space(12.0 * depth as f32);
                    if ui.selectable_label(self.sel_ref == i, &r.tag).clicked() {
                        self.sel_ref = i;
                    }
                });
            }
            ui.add_space(6.0);
            if ui.button("Add frame").clicked() {
                let tag = (1..).map(|k| format!("Frame{k}")).find(|t| self.p.reference(t).is_none()).unwrap();
                self.p.references.push(Reference { tag, ..Default::default() });
                self.sel_ref = self.p.references.len() - 1;
            }
            if ui.add_enabled(!self.p.references.is_empty(), egui::Button::new("Delete")).clicked() {
                self.p.references.remove(self.sel_ref);
                self.sel_ref = self.sel_ref.saturating_sub(1);
            }
            ui.add_space(10.0);
            ui.separator();
            ui.label(theme::muted("Components sit in a frame. Frames place them, tilt them (angle of attack) and move them (rotors, pitching wings)."));
        });
        egui::Panel::right("ref_view").default_size(560.0).min_size(320.0).show(ui, |ui| self.model_view(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let i = self.sel_ref;
                if i >= self.p.references.len() {
                    ui.label("Only the fixed global frame '0' exists. Add a frame on the left.");
                    return;
                }
                let old_tag = self.p.references[i].tag.clone();
                let mut parents: Vec<String> = self.p.ref_tags();
                parents.retain(|t| *t != old_tag);
                reference_editor(ui, &mut self.p.references[i], &parents, &mut self.rot_axis, &mut self.rot_deg);
                extra_lines(ui, "ref_extra", "Anything DUST accepts that has no field here, written into this frame's entry in References.in as typed.", &mut self.p.references[i].extra);
                // a renamed frame keeps its components and children
                let new_tag = self.p.references[i].tag.clone();
                if new_tag != old_tag && !new_tag.is_empty() && new_tag != "0" && self.p.references.iter().filter(|r| r.tag == new_tag).count() == 1 {
                    for c in self.p.components.iter_mut().filter(|c| c.ref_tag == old_tag) {
                        c.ref_tag = new_tag.clone();
                    }
                    for r in self.p.references.iter_mut().filter(|r| r.parent == old_tag) {
                        r.parent = new_tag.clone();
                    }
                    for a in self.p.analyses.iter_mut().filter(|a| a.reference_tag == old_tag) {
                        a.reference_tag = new_tag.clone();
                    }
                }
            });
        });
    }

    // ------------------------------------------------------------------
    // Solver settings
    // ------------------------------------------------------------------

    pub fn page_solver(&mut self, ui: &mut Ui) {
        egui::Panel::right("solver_preview").default_size(430.0).min_size(260.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.strong("dust.in as it will be written");
            let (steps, outs) = (dustio::n_steps(&self.p), dustio::expected_results(&self.p));
            ui.label(theme::muted(format!("{steps} time steps, {outs} result files")));
            ui.separator();
            widgets::preview(ui, "dust_in_preview", &dustio::write_solver(&self.p));
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.heading("Solver settings");
                ui.label(theme::muted("Hover a name for what it does. Only values that differ from DUST's defaults are written to dust.in."));
                for (gi, g) in schema::groups().iter().enumerate() {
                    let shown: Vec<&schema::P> = g.params.iter().filter(|p| schema::active(p, &self.p.sim)).collect();
                    if shown.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(egui::RichText::new(g.title).strong()).default_open(gi < 4).show(ui, |ui| {
                        form(ui, ("solver_group", gi), |ui| {
                            for p in shown {
                                let help = if p.help.is_empty() { p.key.to_string() } else { format!("{}\n\ndust.in keyword: {}", p.help, p.key) };
                                row(ui, p.label, &help, |ui| param_field(ui, p, &mut self.p.sim));
                            }
                        });
                    });
                }
                extra_lines(ui, "sim_extra", "Anything DUST accepts that has no field here, written to dust.in as typed: one 'keyword = value' per line. A keyword set both here and above is written twice; DUST reads the first.", &mut self.p.sim_extra);
            });
        });
    }
}

/// A collapsible box for the user's own input lines. While it has the keyboard the
/// text stays exactly as typed; it is tidied into 'keyword = value' lines afterwards.
pub(crate) fn extra_lines(ui: &mut Ui, id: &str, note: &str, items: &mut Vec<(String, String)>) {
    extra_lines_titled(ui, "Extra lines", id, note, items);
}

pub(crate) fn extra_lines_titled(ui: &mut Ui, title: &str, id: &str, note: &str, items: &mut Vec<(String, String)>) {
    egui::CollapsingHeader::new(title).id_salt(id).default_open(!items.is_empty()).show(ui, |ui| {
        ui.label(theme::muted(note));
        let key = ui.make_persistent_id((id, "buffer"));
        let shown: String = items.iter().map(|(k, v)| if v.is_empty() { format!("{k}\n") } else { format!("{k} = {v}\n") }).collect();
        let mut text = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or(shown);
        let r = ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_rows(3).desired_width(f32::INFINITY));
        if r.changed() {
            *items = key_values(&text);
        }
        if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(key));
        }
    });
}

pub(crate) fn key_values(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() {
                return None;
            }
            match l.split_once('=') {
                Some((k, v)) => Some((k.trim().to_string(), v.trim().to_string())),
                None => Some((l.to_string(), String::new())),
            }
        })
        .collect()
}

fn chain_depth(refs: &[Reference], tag: &str) -> usize {
    let mut depth = 0;
    let mut cur = tag.to_string();
    while let Some(r) = refs.iter().find(|r| r.tag == cur) {
        if r.parent == "0" || depth > refs.len() {
            break;
        }
        depth += 1;
        cur = r.parent.clone();
    }
    depth
}

/// One solver parameter, drawn by its kind.
fn param_field(ui: &mut Ui, p: &schema::P, sim: &mut schema::Sim) {
    ui.horizontal(|ui| {
        let optional = p.default.is_none() && p.gui_default.is_none();
        let Some(mut val) = sim.get(p.key).cloned().or_else(|| p.start_value()) else {
            if ui.small_button("Set").on_hover_text("Not written to dust.in. Click to give it a value.").clicked() {
                sim.insert(
                    p.key.to_string(),
                    match p.kind {
                        Kind::Real => Val::Real(0.0),
                        Kind::Int => Val::Int(0),
                        Kind::Bool => Val::Bool(false),
                        Kind::Vec3 | Kind::IVec3 => Val::Vec(vec![0.0; 3]),
                        Kind::Str | Kind::Choice => Val::Str(p.choices.first().copied().unwrap_or("").to_string()),
                    },
                );
            }
            ui.label(theme::muted("not set"));
            return;
        };
        let before = val.clone();
        match (&mut val, p.kind) {
            (Val::Bool(b), _) => {
                ui.checkbox(b, "");
            }
            (Val::Str(s), Kind::Choice) => {
                combo(ui, ("param", p.key), s, p.choices);
            }
            (Val::Str(s), _) => {
                ui.add(egui::TextEdit::singleline(s).desired_width(240.0));
            }
            (Val::Vec(v), kind) => {
                for x in v.iter_mut() {
                    if kind == Kind::IVec3 {
                        let mut n = x.round() as i64;
                        ui.add(egui::DragValue::new(&mut n).speed(0.1));
                        *x = n as f64;
                    } else {
                        real(ui, x);
                    }
                }
            }
            (Val::Int(n), Kind::Int) => {
                let speed = (n.abs() as f64 * 0.01).max(0.1);
                ui.add(egui::DragValue::new(n).speed(speed));
            }
            (v, _) => {
                let mut x = v.as_f64().unwrap_or(0.0);
                real(ui, &mut x);
                *v = if p.kind == Kind::Int { Val::Int(x.round() as i64) } else { Val::Real(x) };
            }
        }
        if val != before || !sim.contains_key(p.key) {
            sim.insert(p.key.to_string(), val.clone());
        }
        if optional && ui.small_button("✖").on_hover_text("Unset: leave it out of dust.in").clicked() {
            sim.remove(p.key);
        } else if let Some(d) = &p.default {
            if *d != val && ui.small_button("↺").on_hover_text(format!("Back to DUST's default ({})", dustio::fval(d, p.kind))).clicked() {
                sim.insert(p.key.to_string(), d.clone());
            }
        }
    });
}

fn component_editor(ui: &mut Ui, c: &mut Component, tags: &[String]) -> Option<Pick> {
    let mut pick = None;
    ui.heading(format!("Component: {}", c.name));
    form(ui, "comp_form", |ui| {
        row(ui, "Name", "", |ui| {
            ui.text_edit_singleline(&mut c.name);
        });
        row(ui, "Reference frame", "The frame this component sits in. Frames are defined on the next page.", |ui| {
            combo_owned(ui, "comp_ref", &mut c.ref_tag, tags);
        });
        row(ui, "Geometry file", "Name of the component's input file inside the project folder", |ui| {
            ui.text_edit_singleline(&mut c.geo_file);
        });
        row(ui, "Mesh source", "'parametric' builds the surface from sections here. The others read a mesh file.", |ui| {
            combo(ui, "comp_mesh_type", &mut c.mesh_file_type, MESH_TYPES);
        });
        row(ui, "Element type", "How DUST models the surface", |ui| {
            let label = schema::EL_TYPES.iter().find(|(k, _)| *k == c.el_type).map(|(_, l)| *l).unwrap_or("?");
            egui::ComboBox::from_id_salt("comp_el").selected_text(label).show_ui(ui, |ui| {
                for (code, label) in schema::EL_TYPES {
                    ui.selectable_value(&mut c.el_type, code.to_string(), *label);
                }
            });
        });
    });

    if !c.is_parametric() {
        theme::section(ui, "Mesh file");
        form(ui, "comp_file_form", |ui| {
            row(ui, "File", "For 'basic', the common part of <name>ee.dat and <name>rr.dat", |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut c.mesh_file).desired_width(300.0));
                    if ui.button("Browse…").clicked() {
                        pick = Some(Pick::Mesh);
                    }
                });
            });
            row(ui, "Scale", "Multiplies all coordinates", |ui| {
                real(ui, &mut c.scaling_factor);
            });
            row(ui, "Offset [m]", "Added to all coordinates", |ui| {
                vec3(ui, &mut c.offset);
            });
        });
        theme::status(ui, Status::Info, "Mesh files are read by dust_pre. Run it to see this component in the 3D view.");
    } else {
        theme::section(ui, "Chordwise mesh");
        form(ui, "comp_chord_form", |ui| {
            row(ui, "Elements along the chord", "Panels have this many on each of the upper and lower side", |ui| {
                widgets::count(ui, &mut c.nelem_chord, 1, 400);
            });
            row(ui, "Chordwise spacing", "cosineLE clusters elements at the leading edge", |ui| {
                combo(ui, "comp_type_chord", &mut c.type_chord, schema::TYPE_CHORD);
            });
            row(ui, "Start point [m]", "Where the first section's reference point is, in the component's frame", |ui| {
                vec3(ui, &mut c.starting_point);
            });
            row(ui, "Reference chord fraction", "Point of the chord that lies on the span line and that twist turns about (0 = leading edge)", |ui| {
                ui.add(egui::DragValue::new(&mut c.reference_chord_fraction).speed(0.005).range(0.0..=1.0));
            });
            row(ui, "Interpolate twist linearly", "Otherwise sections are placed first and joined by straight lines", |ui| {
                ui.checkbox(&mut c.twist_linear_interpolation, "");
            });
            if c.el_type == "v" {
                row(ui, "Use airfoil tables", "Correct the vortex lattice with .c81 tables", |ui| {
                    ui.checkbox(&mut c.airfoil_table_correction, "");
                });
            }
        });

        let tables = c.uses_tables();
        theme::section(ui, "Sections and spans");
        ui.label(theme::muted("Sections are airfoil stations. A span joins each section to the next. x: chordwise, y: spanwise, z: up."));
        // the two tables scroll sideways when the panel is narrower than they are
        egui::ScrollArea::horizontal().id_salt("sections_scroll").show(ui, |ui| {
            egui::Grid::new("sections").num_columns(6).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
                for h in ["", "Chord [m]", "Twist [°]", "Airfoil", if tables { "Table (.c81)" } else { "" }] {
                    ui.label(theme::muted(h));
                }
                ui.end_row();
                for (i, s) in c.sections.iter_mut().enumerate() {
                    ui.label(format!("Section {}", i + 1));
                    real(ui, &mut s.chord);
                    real(ui, &mut s.twist).on_hover_text("Positive: nose up");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut s.airfoil).desired_width(110.0)).on_hover_text("NACA0012, NACA23012, or a coordinate file (.dat)");
                        if ui.small_button("…").on_hover_text("Choose a coordinate file").clicked() {
                            pick = Some(Pick::Airfoil(i));
                        }
                    });
                    if tables {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut s.airfoil_table).desired_width(170.0));
                            if ui.small_button("…").on_hover_text("Choose a .c81 table").clicked() {
                                pick = Some(Pick::Table(i));
                            }
                        });
                    }
                    ui.end_row();
                }
            });
        });
        ui.add_space(4.0);
        egui::ScrollArea::horizontal().id_salt("regions_scroll").show(ui, |ui| {
            egui::Grid::new("regions").num_columns(6).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
                for h in ["", "Span [m]", "Sweep [°]", "Dihedral [°]", "Elements", "Spacing"] {
                    ui.label(theme::muted(h));
                }
                ui.end_row();
                for (i, r) in c.regions.iter_mut().enumerate() {
                    ui.label(format!("Span {}–{}", i + 1, i + 2));
                    real(ui, &mut r.span);
                    real(ui, &mut r.sweep);
                    real(ui, &mut r.dihed);
                    widgets::count(ui, &mut r.nelem_span, 1, 2000);
                    combo(ui, ("type_span", i), &mut r.type_span, schema::TYPE_SPAN);
                    ui.end_row();
                }
            });
        });
        ui.horizontal(|ui| {
            if ui.button("Add section").clicked() {
                c.sections.push(c.sections.last().cloned().unwrap_or_default());
                c.regions.push(c.regions.last().cloned().unwrap_or_default());
            }
            if ui.add_enabled(c.sections.len() > 2, egui::Button::new("Remove last")).clicked() {
                c.sections.pop();
                c.regions.truncate(c.sections.len() - 1);
            }
        });

        theme::section(ui, "Symmetry");
        form(ui, "comp_sym_form", |ui| {
            row(ui, "Add the mirrored half", "mesh_symmetry: model one half, DUST adds the other (a full wing from a half)", |ui| {
                ui.checkbox(&mut c.mesh_symmetry, "");
            });
            if c.mesh_symmetry {
                row(ui, "Symmetry plane point", "", |ui| {
                    vec3(ui, &mut c.symmetry_point);
                });
                row(ui, "Symmetry plane normal", "", |ui| {
                    vec3(ui, &mut c.symmetry_normal);
                });
            }
            row(ui, "Mirror instead", "mesh_mirror: replace the component by its mirror image (a left wing from a right one)", |ui| {
                ui.checkbox(&mut c.mesh_mirror, "");
            });
            if c.mesh_mirror {
                row(ui, "Mirror plane point", "", |ui| {
                    vec3(ui, &mut c.mirror_point);
                });
                row(ui, "Mirror plane normal", "", |ui| {
                    vec3(ui, &mut c.mirror_normal);
                });
            }
        });
    }

    extra_lines(ui, "comp_extra", "Anything DUST accepts that has no field here, written to this component's file as typed. Blocks work too, for example a hinge: 'hinge = {', its lines, then '}'.", &mut c.extra);
    pick
}

fn reference_editor(ui: &mut Ui, r: &mut Reference, parents: &[String], rot_axis: &mut usize, rot_deg: &mut f64) {
    ui.heading(format!("Frame: {}", r.tag));
    form(ui, "ref_form", |ui| {
        row(ui, "Tag", "Name components use to refer to this frame", |ui| {
            ui.text_edit_singleline(&mut r.tag);
        });
        row(ui, "Parent frame", "This frame is placed, and moves, relative to its parent", |ui| {
            combo_owned(ui, "ref_parent", &mut r.parent, parents);
        });
        row(ui, "Origin [m]", "In the parent frame", |ui| {
            vec3(ui, &mut r.origin);
        });
    });

    theme::section(ui, "Orientation");
    ui.label(theme::muted("The frame's own x, y and z axes, written in the parent frame."));
    form(ui, "ref_orient", |ui| {
        for (k, name) in ["x axis", "y axis", "z axis"].into_iter().enumerate() {
            row(ui, name, "", |ui| {
                let mut v = [r.orientation[3 * k], r.orientation[3 * k + 1], r.orientation[3 * k + 2]];
                if vec3(ui, &mut v) {
                    r.orientation[3 * k..3 * k + 3].copy_from_slice(&v);
                }
            });
        }
    });
    let x = Xf::from_orientation(&r.orientation, [0.0; 3]);
    let col = |j: usize| [x.r[0][j], x.r[1][j], x.r[2][j]];
    let err = (0..3).flat_map(|a| (0..3).map(move |b| (a, b))).map(|(a, b)| (mesher::dot(col(a), col(b)) - f64::from(a == b)).abs()).fold(0.0, f64::max);
    if err > 1e-6 {
        theme::status(ui, Status::Warn, "These axes are not unit length and at right angles. Use the rotation helper, or reset.");
    }
    ui.horizontal(|ui| {
        ui.label("Rotate about own");
        for (k, name) in ["x", "y", "z"].into_iter().enumerate() {
            ui.selectable_value(rot_axis, k, name);
        }
        ui.label("by");
        real_unit(ui, rot_deg, "°");
        if ui.button("Apply").clicked() {
            let mut axis = [0.0; 3];
            axis[*rot_axis] = 1.0;
            r.orientation = mesher::orientation_of(&x.then(&Xf::axis_angle(axis, rot_deg.to_radians())));
        }
        if ui.button("Reset").clicked() {
            r.orientation = IDENTITY;
        }
    });
    ui.label(theme::muted("With x downstream and z up, a positive rotation about y is nose-up: that is how an angle of attack is set."));

    theme::section(ui, "Motion");
    ui.checkbox(&mut r.multiple, "Rotor: repeat the attached components as blades and spin them");
    if r.multiple {
        let m = &mut r.mult;
        form(ui, "ref_mult", |ui| {
            row(ui, "Blades", "", |ui| {
                widgets::count(ui, &mut m.n_blades, 1, 64);
            });
            row(ui, "Rotation axis", "In this frame", |ui| {
                vec3(ui, &mut m.rot_axis);
            });
            row(ui, "Rotation rate", "", |ui| {
                ui.horizontal(|ui| {
                    real_unit(ui, &mut m.rot_rate, "rad/s");
                    ui.label(theme::muted(format!("= {:.1} rpm", m.rot_rate * 30.0 / std::f64::consts::PI)));
                });
            });
            row(ui, "First blade azimuth", "psi_0", |ui| {
                real_unit(ui, &mut m.psi_0, "°");
            });
            row(ui, "Hub offset [m]", "Distance from the axis to the blade root", |ui| {
                real(ui, &mut m.hub_offset);
            });
        });
        ui.label(theme::muted("Blade hinges (flap, lag, pitch):"));
        let mut remove = None;
        egui::Grid::new("ref_dofs").num_columns(6).spacing([10.0, 6.0]).show(ui, |ui| {
            if !m.dofs.is_empty() {
                for h in ["Hinge", "Offset [m]", "Collective [°]", "Cyclic amplitude [°]", "Cyclic phase [°]", ""] {
                    ui.label(theme::muted(h));
                }
                ui.end_row();
            }
            for (i, d) in m.dofs.iter_mut().enumerate() {
                combo(ui, ("dof", i), &mut d.hinge_type, &["Flap", "Lag", "Pitch"]);
                vec3(ui, &mut d.hinge_offset);
                real(ui, &mut d.collective);
                real(ui, &mut d.cyclic_ampl);
                real(ui, &mut d.cyclic_phas);
                if ui.small_button("✖").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            m.dofs.remove(i);
        }
        if ui.button("Add hinge").clicked() {
            m.dofs.push(Dof::default());
        }
        theme::status(ui, Status::Info, "The 3D preview places blades by azimuth only; hinge angles are applied by DUST, not in the preview.");
    }

    ui.checkbox(&mut r.moving, "Prescribed motion: move the origin and/or rotate about an axis");
    if r.moving {
        let input = ["position", "velocity"];
        let source = ["simple_function", "from_file"];
        let funcs = ["constant", "sine"];
        ui.label(egui::RichText::new("Origin (\"pole\")").strong());
        let p = &mut r.pole;
        form(ui, "ref_pole", |ui| {
            row(ui, "Given as", "", |ui| {
                combo(ui, "pole_in", &mut p.input, &input);
            });
            row(ui, "Defined by", "", |ui| {
                combo(ui, "pole_src", &mut p.input_type, &source);
            });
            if p.input_type == "from_file" {
                row(ui, "File", "Time history file, relative to the project folder", |ui| {
                    ui.text_edit_singleline(&mut p.file);
                });
            } else {
                row(ui, "Function (x, y, z)", "0: constant, 1: sine", |ui| {
                    ui.horizontal(|ui| {
                        for (k, f) in p.function.iter_mut().enumerate() {
                            let mut name = funcs[(*f).clamp(0, 1) as usize].to_string();
                            if combo(ui, ("pole_f", k), &mut name, &funcs) {
                                *f = i64::from(name == "sine");
                            }
                        }
                    });
                });
                row(ui, "Amplitude", "Multiplies the vector below", |ui| {
                    real(ui, &mut p.amplitude);
                });
                row(ui, "Vector", "", |ui| {
                    vec3(ui, &mut p.vector);
                });
                row(ui, "Angular frequency [rad/s]", "", |ui| {
                    vec3(ui, &mut p.omega);
                });
                row(ui, "Phase [rad]", "", |ui| {
                    vec3(ui, &mut p.phase);
                });
                row(ui, "Offset", "", |ui| {
                    vec3(ui, &mut p.offset);
                });
                if p.input == "velocity" {
                    row(ui, "Start position [m]", "", |ui| {
                        vec3(ui, &mut p.position_0);
                    });
                }
            }
        });
        ui.label(egui::RichText::new("Rotation").strong());
        let q = &mut r.rotation;
        form(ui, "ref_rot", |ui| {
            row(ui, "Given as", "position: angle, velocity: angular rate", |ui| {
                combo(ui, "rot_in", &mut q.input, &input);
            });
            row(ui, "Defined by", "", |ui| {
                combo(ui, "rot_src", &mut q.input_type, &source);
            });
            row(ui, "Axis", "In the parent frame", |ui| {
                vec3(ui, &mut q.axis);
            });
            if q.input_type == "from_file" {
                row(ui, "File", "Time history file, relative to the project folder", |ui| {
                    ui.text_edit_singleline(&mut q.file);
                });
            } else {
                row(ui, "Function", "", |ui| {
                    let mut name = funcs[q.function.clamp(0, 1) as usize].to_string();
                    if combo(ui, "rot_f", &mut name, &funcs) {
                        q.function = i64::from(name == "sine");
                    }
                });
                row(ui, "Amplitude", "rad, or rad/s when given as velocity", |ui| {
                    real(ui, &mut q.amplitude);
                });
                row(ui, "Angular frequency [rad/s]", "", |ui| {
                    real(ui, &mut q.omega);
                });
                row(ui, "Phase [rad]", "", |ui| {
                    real(ui, &mut q.phase);
                });
                row(ui, "Offset", "", |ui| {
                    real(ui, &mut q.offset);
                });
                if q.input == "velocity" {
                    row(ui, "Start angle [rad]", "psi_0", |ui| {
                        real(ui, &mut q.psi_0);
                    });
                }
            }
        });
        theme::status(ui, Status::Info, "Prescribed motion is not animated in the preview: it shows the frame at its starting position.");
    }
}
