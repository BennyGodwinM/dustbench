//! Pages that run the case and show what came out: Run, Post-processing, Results.

use crate::app::{App, ResTab};
use crate::dustio;
use crate::mesher::{dot, P3};
use crate::model::{Analysis, RunMode};
use crate::results::{self, DatTable, LoadSample};
use crate::runner::{self, Stage};
use crate::scenes::Scalar;
use crate::schema;
use crate::theme::{self, Status};
use crate::view3d::{self, fmt_sig};
use crate::widgets::{self, combo, combo_owned, form, real, row, vec3, PlotOpts, Series};
use eframe::egui::{self, Ui};

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn force_series(h: &[LoadSample], pick: impl Fn(&LoadSample) -> P3, names: [&str; 3]) -> Vec<Series> {
    (0..3).map(|k| Series::new(names[k], k, h.iter().map(|s| [s.time, pick(s)[k]]).collect())).collect()
}

impl App {
    fn scalar_controls(&mut self, ui: &mut Ui) {
        egui::ComboBox::from_id_salt("scalar").selected_text(self.scalar.label()).show_ui(ui, |ui| {
            for s in Scalar::ALL {
                ui.selectable_value(&mut self.scalar, s, s.label());
            }
        });
        ui.checkbox(&mut self.show_particles, "Wake particles");
        ui.checkbox(&mut self.show_wake_panels, "Wake panels");
    }

    // ------------------------------------------------------------------
    // Run
    // ------------------------------------------------------------------

    pub fn page_run(&mut self, ui: &mut Ui) {
        egui::Panel::top("run_controls").show(ui, |ui| self.run_controls(ui));
        egui::Panel::bottom("run_log").resizable(true).default_size(100.0).min_size(80.0).show(ui, |ui| self.run_log(ui));
        egui::Panel::right("run_live").default_size(500.0).min_size(280.0).show(ui, |ui| self.run_live(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let h = &self.history;
                if h.is_empty() {
                    let text = if self.running() { "Waiting for the first result file…" } else { "Load history appears here while the solver runs" };
                    widgets::empty_plot(ui, 200.0, text);
                    return;
                }
                // three plots share the height that is there, so convergence stays in view
                let each = ((ui.available_height() - 98.0) / 3.0).clamp(132.0, 260.0);
                widgets::plot(ui, "run_forces", &force_series(h, |s| s.total.f, ["Fx", "Fy", "Fz"]), PlotOpts { title: "Total force [N]", height: each, zero_line: true, ..Default::default() });
                widgets::plot(ui, "run_moments", &force_series(h, |s| s.total.m, ["Mx", "My", "Mz"]), PlotOpts { title: "Total moment [N m]", height: each, zero_line: true, ..Default::default() });
                let conv_title = "Convergence: change of the force between results, relative";
                let change: Vec<[f64; 2]> = results::relative_change(h)
                    .iter()
                    .zip(h)
                    .filter_map(|(c, s)| c.filter(|v| *v > 0.0).map(|v| [s.time, v.log10().max(-14.0)]))
                    .collect();
                if change.len() < 2 {
                    ui.strong(conv_title);
                    widgets::empty_plot(ui, each, "Needs at least three results");
                } else {
                    widgets::plot(ui, "run_conv", &[Series::new("|ΔF| / largest |F|", 0, change)], PlotOpts { title: conv_title, height: each, log_y: true, ..Default::default() });
                }
                ui.label(theme::muted("Forces are summed by the GUI from each result file, in the global frame. A flat force and a falling change mean a settled solution."));
            });
        });
    }

    fn run_controls(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        let idle = !self.running();
        ui.horizontal(|ui| {
            if ui.add_enabled(idle, egui::Button::new(egui::RichText::new("▶  Run all").strong())).on_hover_text("Preprocessor, solver, then post-processor").clicked() {
                self.request_run(vec![Stage::Pre, Stage::Solver, Stage::Post]);
            }
            ui.separator();
            for stage in [Stage::Pre, Stage::Solver, Stage::Post] {
                if ui.add_enabled(idle, egui::Button::new(stage.label())).on_hover_text(runner::describe(&self.p, stage)).clicked() {
                    self.request_run(vec![stage]);
                }
            }
            ui.separator();
            if ui.add_enabled(!idle, egui::Button::new("■  Stop")).clicked() {
                self.stop();
            }
            if let Some(job) = &self.job {
                ui.spinner();
                ui.label(format!("{} · {} elapsed", job.stage.label(), clock(job.started.elapsed().as_secs_f64())));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            } else if let Some((_, ok, text)) = &self.last_done {
                theme::status(ui, if *ok { Status::Good } else { Status::Bad }, text);
            }
        });
        if self.p.runner.mode == RunMode::Demo {
            theme::status(ui, Status::Warn, "Demo mode: the built-in stand-in writes synthetic numbers, not DUST results. Switch on the Project page.");
        }
        if let (Some(job), Some((it, n, t))) = (&self.job, self.step) {
            if job.stage == Stage::Solver {
                let frac = it as f64 / n.max(1) as f64;
                let elapsed = job.started.elapsed().as_secs_f64();
                let left = if it > 0 { format!(" · about {} left", clock(elapsed * (1.0 - frac) / frac.max(1e-9))) } else { String::new() };
                ui.add(egui::ProgressBar::new(frac as f32).text(format!("step {it} of {n} · simulation time {} s{left}", fmt_sig(t))));
            }
        }
        ui.add_space(4.0);
    }

    fn run_log(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong("Output");
            ui.label(theme::muted(widgets::plural(self.log.len(), "line", "lines")));
            if ui.small_button("Copy all").clicked() {
                ui.ctx().copy_text(self.log.join("\n"));
            }
        });
        let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
        egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show_rows(ui, row_h, self.log.len(), |ui, range| {
            for line in &self.log[range] {
                let text = egui::RichText::new(line).monospace();
                let text = if line.starts_with("[gui]") {
                    text.color(theme::th().muted)
                } else if line.trim_start().to_ascii_uppercase().starts_with("ERROR") {
                    text.color(theme::th().error).strong()
                } else {
                    text
                };
                ui.add(egui::Label::new(text).extend());
            }
        });
    }

    fn run_live(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Newest result");
            ui.checkbox(&mut self.follow, "Follow").on_hover_text("Read each new result with its wake and show it here. Turn off for very large cases.");
            self.scalar_controls(ui);
        });
        ui.horizontal_wrapped(|ui| self.live_view.toolbar(ui));
        let opts = self.frame_opts();
        if self.live_opts != Some(opts) {
            self.live_opts = Some(opts);
            if let Some(f) = &self.live_frame {
                let (scene, scale) = crate::scenes::frame(f, &self.geo, opts);
                self.live_view.set_scene(scene, false);
                self.live_scale = scale;
            }
        }
        let caption = self.live_frame.as_ref().map(|f| format!("result {} · t = {} s · {}", f.index, fmt_sig(f.time), widgets::plural(f.particles.len(), "wake particle", "wake particles")));
        let h = ui.available_height() - 22.0;
        ui.allocate_ui(egui::vec2(ui.available_width(), h.max(100.0)), |ui| {
            let r = self.live_view.ui(ui);
            match (&self.live_frame, &self.live_scale) {
                (Some(_), Some(s)) => view3d::colorbar(ui, r.rect, s.ramp, s.lo, s.hi, s.title),
                (None, _) => {
                    ui.painter().text(r.rect.center(), egui::Align2::CENTER_CENTER, "Shown while the solver runs", egui::FontId::proportional(13.0), theme::th().muted);
                }
                _ => {}
            }
        });
        ui.label(theme::muted(caption.unwrap_or_default()));
    }

    // ------------------------------------------------------------------
    // Post-processing
    // ------------------------------------------------------------------

    pub fn page_post(&mut self, ui: &mut Ui) {
        self.sel_an = self.sel_an.min(self.p.analyses.len().saturating_sub(1));
        egui::Panel::left("post_list").default_size(210.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.strong("Analyses");
            for (i, a) in self.p.analyses.iter().enumerate() {
                if ui.selectable_label(self.sel_an == i, format!("{}  ({})", a.name, a.kind)).clicked() {
                    self.sel_an = i;
                }
            }
            ui.add_space(6.0);
            let mut add = None;
            ui.menu_button("Add analysis", |ui| {
                for kind in schema::POST_TYPES {
                    if ui.button(*kind).on_hover_text(kind_hint(kind)).clicked() {
                        add = Some(*kind);
                        ui.close();
                    }
                }
            });
            if let Some(kind) = add {
                let base = kind.split('_').next().unwrap_or(kind);
                let name = (1..).map(|k| if k == 1 { base.to_string() } else { format!("{base}{k}") }).find(|n| !self.p.analyses.iter().any(|a| &a.name == n)).unwrap();
                self.p.analyses.push(Analysis::of_kind(kind, &name));
                self.sel_an = self.p.analyses.len() - 1;
            }
            if ui.add_enabled(!self.p.analyses.is_empty(), egui::Button::new("Delete")).clicked() {
                self.p.analyses.remove(self.sel_an);
                self.sel_an = self.sel_an.saturating_sub(1);
            }
            ui.add_space(10.0);
            ui.separator();
            let n = self.files.len();
            ui.label(theme::muted(format!("{} available", widgets::plural(n, "solver result", "solver results"))));
            if ui.add_enabled(!self.running() && n > 0, egui::Button::new("Run dust_post")).clicked() {
                self.request_run(vec![Stage::Post]);
            }
            if let Some((Stage::Post, ok, text)) = &self.last_done {
                theme::status(ui, if *ok { Status::Good } else { Status::Bad }, text);
            }
            if ui.button("Go to results").clicked() {
                self.page = crate::app::Page::Results;
                self.res_tab = ResTab::Files;
                self.refresh_post_files();
            }
        });
        egui::Panel::right("post_preview").default_size(400.0).min_size(240.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.strong("dust_post.in as it will be written");
            ui.separator();
            let n = self.files.last().map(|f| f.0);
            widgets::preview(ui, "post_preview_text", &dustio::write_post(&self.p, n));
        });
        egui::Panel::bottom("post_extra_panel").show(ui, |ui| {
            crate::page_model::extra_lines_titled(ui, "Extra lines for the whole file", "post_extra", "Lines for the top level of dust_post.in, for example a whole analysis block of a kind that has no form here.", &mut self.p.post_extra);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                form(ui, "post_base", |ui| {
                    row(ui, "Output name", "Files are written as <this>_<analysis name>…, relative to the project folder", |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.p.post_basename).desired_width(260.0));
                    });
                });
                ui.separator();
                let comps: Vec<String> = self.p.components.iter().map(|c| c.name.clone()).collect();
                let tags = self.p.ref_tags();
                let i = self.sel_an;
                match self.p.analyses.get_mut(i) {
                    Some(a) => {
                        analysis_editor(ui, a, &comps, &tags);
                        crate::page_model::extra_lines(ui, "an_extra", "Anything dust_post accepts that has no field here, written inside this analysis block as typed.", &mut a.extra);
                    }
                    None => {
                        ui.label("No analyses yet. Add one on the left: integral loads for forces and moments, viz for ParaView files.");
                    }
                }
            });
        });
    }

    // ------------------------------------------------------------------
    // Results
    // ------------------------------------------------------------------

    pub fn page_results(&mut self, ui: &mut Ui) {
        egui::Panel::top("res_tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.res_tab, ResTab::Loads, "Loads and coefficients");
                ui.selectable_value(&mut self.res_tab, ResTab::Flow, "Surface and wake (3D)");
                ui.selectable_value(&mut self.res_tab, ResTab::Dynamics, "Dynamics & stability");
                if ui.selectable_value(&mut self.res_tab, ResTab::Files, "Post-processor files").clicked() {
                    self.refresh_post_files();
                }
                ui.separator();
                if self.scanning {
                    ui.spinner();
                    ui.label(theme::muted("reading results…"));
                } else {
                    ui.label(theme::muted(widgets::plural(self.history.len(), "result", "results")));
                    if ui.small_button("Read again").on_hover_text("Re-read all result files from the output folder").clicked() {
                        self.rescan();
                    }
                }
            });
            ui.add_space(2.0);
        });
        match self.res_tab {
            ResTab::Loads => self.results_loads(ui),
            ResTab::Flow => self.results_flow(ui),
            ResTab::Dynamics => self.results_dynamics(ui),
            ResTab::Files => self.results_files(ui),
        }
    }

    fn load_names(&self) -> Vec<String> {
        let n = self.history.last().map(|s| s.comps.len()).unwrap_or(0);
        std::iter::once("Total".to_string()).chain((0..n).map(|i| self.geo.get(i).map(|g| g.name.clone()).unwrap_or(format!("Component {}", i + 1)))).collect()
    }

    fn results_loads(&mut self, ui: &mut Ui) {
        let names = self.load_names();
        self.sel_load = self.sel_load.min(names.len() - 1);
        let comp = self.sel_load.checked_sub(1);
        egui::Panel::left("loads_side").default_size(330.0).min_size(260.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                theme::section(ui, "What to show");
                form(ui, "loads_pick", |ui| {
                    row(ui, "Loads of", "", |ui| {
                        let mut name = names[self.sel_load].clone();
                        if combo_owned(ui, "load_comp", &mut name, &names) {
                            self.sel_load = names.iter().position(|n| *n == name).unwrap_or(0);
                        }
                    });
                    row(ui, "Average from t =", "Mean and scatter are taken from this time to the end, to leave out the start-up", |ui| {
                        widgets::real_unit(ui, &mut self.avg_from, "s");
                    });
                });
                theme::section(ui, "Reference values");
                let r = &mut self.p.refvals;
                form(ui, "loads_ref", |ui| {
                    row(ui, "Area S [m²]", "", |ui| {
                        real(ui, &mut r.s_ref);
                    });
                    row(ui, "Chord c [m]", "For the pitching moment", |ui| {
                        real(ui, &mut r.c_ref);
                    });
                    row(ui, "Span b [m]", "For rolling and yawing moments", |ui| {
                        real(ui, &mut r.b_ref);
                    });
                    row(ui, "Moment point [m]", "Moments are taken about this point (global frame)", |ui| {
                        vec3(ui, &mut r.moment_point);
                    });
                    row(ui, "Lift direction", "Lift is measured along this, made perpendicular to the free stream", |ui| {
                        vec3(ui, &mut r.lift_axis);
                    });
                });
                let (q, u) = (self.q_ref(), self.p.u_ref());
                ui.label(theme::muted(format!("Dynamic pressure {} Pa from ρ and U = {} m/s (Solver settings).", fmt_sig(q), fmt_sig(u))));

                theme::section(ui, "Averages");
                match results::statistics(&self.history, comp, self.avg_from) {
                    None => {
                        ui.label(theme::muted("No results at or after that time."));
                    }
                    Some((mean, std, n)) => {
                        let wind = results::wind_axes(self.p.vec3("u_inf").unwrap_or([0.0; 3]), self.p.refvals.lift_axis);
                        let (s, c, b) = (self.p.refvals.s_ref, self.p.refvals.c_ref, self.p.refvals.b_ref);
                        let f = [mean[0], mean[1], mean[2]];
                        egui::Grid::new("loads_stats").num_columns(3).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                            for h in ["", "Mean", "Scatter (std)"] {
                                ui.label(theme::muted(h));
                            }
                            ui.end_row();
                            for (k, name) in ["Fx [N]", "Fy [N]", "Fz [N]", "Mx [N m]", "My [N m]", "Mz [N m]"].into_iter().enumerate() {
                                ui.label(name);
                                ui.label(fmt_sig(mean[k]));
                                ui.label(fmt_sig(std[k]));
                                ui.end_row();
                            }
                        });
                        ui.add_space(4.0);
                        egui::Grid::new("loads_coeff").num_columns(2).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                            let mut line = |name: &str, v: f64| {
                                ui.label(name);
                                ui.label(fmt_sig(v));
                                ui.end_row();
                            };
                            match wind {
                                Some((d, side, l)) => {
                                    line("CL  lift", dot(f, l) / (q * s));
                                    line("CD  drag", dot(f, d) / (q * s));
                                    line("CY  side force", dot(f, side) / (q * s));
                                }
                                None => {
                                    line("CFx", f[0] / (q * s));
                                    line("CFy", f[1] / (q * s));
                                    line("CFz", f[2] / (q * s));
                                }
                            }
                            line("CMx  (÷ q S b)", mean[3] / (q * s * b));
                            line("CMy  (÷ q S c)", mean[4] / (q * s * c));
                            line("CMz  (÷ q S b)", mean[5] / (q * s * b));
                        });
                        ui.label(theme::muted(format!("Over {}. Element moments (dMom) are not included in M.", widgets::plural(n, "result", "results"))));
                        if wind.is_none() {
                            ui.label(theme::muted("No free stream: force coefficients are along the global axes."));
                        }
                    }
                }
                ui.add_space(8.0);
                if ui.add_enabled(!self.history.is_empty(), egui::Button::new("Export history as CSV…")).clicked() {
                    self.export_csv(&names);
                }
                if self.p.runner.mode == RunMode::Demo {
                    theme::status(ui, Status::Warn, "If these results came from demo mode, they are synthetic.");
                }
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let h = &self.history;
                if h.is_empty() {
                    widgets::empty_plot(ui, 220.0, "No results in the output folder yet. Run the solver on the Run page.");
                    return;
                }
                let load = |s: &LoadSample| comp.and_then(|i| s.comps.get(i).copied()).unwrap_or(if comp.is_none() { s.total } else { Default::default() });
                let mark = Some(self.avg_from);
                let title = &names[self.sel_load];
                ui.strong(format!("{title}: force [N]"));
                widgets::plot(ui, "res_forces", &force_series(h, |s| load(s).f, ["Fx", "Fy", "Fz"]), PlotOpts { height: 200.0, zero_line: true, mark_x: mark, ..Default::default() });
                ui.strong(format!("{title}: moment about the moment point [N m]"));
                widgets::plot(ui, "res_moments", &force_series(h, |s| load(s).m, ["Mx", "My", "Mz"]), PlotOpts { height: 180.0, zero_line: true, mark_x: mark, ..Default::default() });
                let (q, s_ref) = (self.q_ref(), self.p.refvals.s_ref);
                if let Some((d, _, l)) = results::wind_axes(self.p.vec3("u_inf").unwrap_or([0.0; 3]), self.p.refvals.lift_axis) {
                    ui.strong(format!("{title}: lift and drag coefficients"));
                    let series = [
                        Series::new("CL", 0, h.iter().map(|s| [s.time, dot(load(s).f, l) / (q * s_ref)]).collect()),
                        Series::new("CD", 1, h.iter().map(|s| [s.time, dot(load(s).f, d) / (q * s_ref)]).collect()),
                    ];
                    widgets::plot(ui, "res_coeff", &series, PlotOpts { height: 180.0, zero_line: true, mark_x: mark, ..Default::default() });
                }
                ui.label(theme::muted("The dashed vertical line marks where averaging starts."));
            });
        });
    }

    fn export_csv(&mut self, names: &[String]) {
        let Some(path) = rfd::FileDialog::new().set_title("Export load history").set_file_name("loads.csv").add_filter("CSV", &["csv"]).save_file() else { return };
        let mut text = String::from("result,time");
        for n in names {
            for k in ["Fx", "Fy", "Fz", "Mx", "My", "Mz"] {
                text.push_str(&format!(",{}_{k}", n.replace(',', " ")));
            }
        }
        text.push('\n');
        for s in &self.history {
            text.push_str(&format!("{},{}", s.index, s.time));
            for l in std::iter::once(&s.total).chain(s.comps.iter()) {
                for v in l.f.iter().chain(l.m.iter()) {
                    text.push_str(&format!(",{v:e}"));
                }
            }
            text.push('\n');
        }
        match std::fs::write(&path, text) {
            Ok(()) => self.say(Status::Good, format!("Exported {} to {}", widgets::plural(self.history.len(), "row", "rows"), path.display())),
            Err(e) => self.say(Status::Bad, format!("Could not write {}: {e}", path.display())),
        }
    }

    fn results_flow(&mut self, ui: &mut Ui) {
        if !self.running() && self.files.is_empty() {
            self.files = dustio::result_files(&self.p);
        }
        self.advance_playback(ui.ctx());
        self.sync_result_scene();
        egui::Panel::top("flow_controls").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let n = self.files.len();
                if n > 0 {
                    if ui.button(if self.playing { "⏸ Pause" } else { "▶ Play" }).clicked() {
                        self.playing = !self.playing;
                    }
                    ui.spacing_mut().slider_width = 260.0;
                    ui.add(egui::Slider::new(&mut self.frame_pos, 0..=n - 1).show_value(false));
                    let (idx, _) = self.files[self.frame_pos.min(n - 1)];
                    let t = self.frame.as_ref().map(|f| format!("t = {} s", fmt_sig(f.time))).unwrap_or_default();
                    ui.label(format!("result {idx} of {}  {t}", self.files[n - 1].0));
                    ui.separator();
                }
                self.scalar_controls(ui);
            });
            ui.horizontal_wrapped(|ui| self.res_view.toolbar(ui));
            ui.add_space(2.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let caption = match (&self.frame, &self.frame_error) {
                (_, Some(e)) => e.clone(),
                (Some(f), _) => format!("{} · {} · free stream {:?} m/s", widgets::plural(f.comps.len(), "component", "components"), widgets::plural(f.particles.len(), "wake particle", "wake particles"), f.u_inf),
                _ => String::new(),
            };
            let h = ui.available_height() - 22.0;
            ui.allocate_ui(egui::vec2(ui.available_width(), h.max(100.0)), |ui| {
                let r = self.res_view.ui(ui);
                match (&self.frame, &self.res_scale) {
                    (Some(_), Some(s)) => view3d::colorbar(ui, r.rect, s.ramp, s.lo, s.hi, s.title),
                    (None, _) => {
                        ui.painter().text(r.rect.center(), egui::Align2::CENTER_CENTER, "No results to show yet", egui::FontId::proportional(13.0), theme::th().muted);
                    }
                    _ => {}
                }
            });
            ui.label(theme::muted(caption));
        });
    }

    fn results_files(&mut self, ui: &mut Ui) {
        let mut select = None;
        egui::Panel::left("files_list").default_size(280.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.strong("Post-processor output");
                if ui.small_button("Refresh").clicked() {
                    self.refresh_post_files();
                }
            });
            let dir = self.p.abs(&self.p.post_basename).parent().map(|d| d.to_path_buf());
            if let Some(d) = &dir {
                if ui.button("Show folder in Explorer").clicked() {
                    widgets::open_folder(d);
                }
            }
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.post_files.is_empty() {
                    ui.label(theme::muted("Nothing yet. Define analyses and run dust_post on the Post-processing page."));
                }
                for f in &self.post_files {
                    let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                    if name.to_ascii_lowercase().ends_with(".dat") {
                        if ui.selectable_label(self.sel_dat.as_ref() == Some(f), &name).clicked() {
                            select = Some(f.clone());
                        }
                    } else {
                        ui.label(theme::muted(name)).on_hover_text("Open .vtu files in ParaView and .plt files in Tecplot");
                    }
                }
            });
        });
        if let Some(f) = select {
            self.dat = Some(results::read_dat(&f));
            self.dat_cols.clear();
            self.dat_row = usize::MAX;
            self.sel_dat = Some(f);
        }
        egui::CentralPanel::default().show(ui, |ui| match &self.dat {
            None => {
                ui.label("Choose a .dat file on the left to plot it. Visualisation files (.vtu) open in ParaView.");
            }
            Some(Err(e)) => theme::status(ui, Status::Bad, e),
            Some(Ok(t)) => dat_view(ui, t, &mut self.dat_cols, &mut self.dat_row),
        });
    }
}

fn kind_hint(kind: &str) -> &'static str {
    match kind {
        "viz" => "Surface and wake files for ParaView (.vtu) or Tecplot",
        "integral_loads" => "Total forces and moments over time, in a chosen frame",
        "sectional_loads" => "Loads per spanwise section (lifting surfaces)",
        "chordwise_loads" => "Pressure along the chord at chosen span stations",
        "probes" => "Velocity or pressure over time at fixed points",
        "flow_field" => "Velocity, pressure or vorticity on a box of points",
        _ => "",
    }
}

fn analysis_editor(ui: &mut Ui, a: &mut Analysis, comps: &[String], tags: &[String]) {
    ui.heading(format!("{}: {}", a.kind, a.name));
    ui.label(theme::muted(kind_hint(&a.kind)));
    let kind = a.kind.clone();
    let k = kind.as_str();
    form(ui, "an_form", |ui| {
        row(ui, "Name", "Part of the output file names", |ui| {
            ui.text_edit_singleline(&mut a.name);
        });
        row(ui, "First result", "", |ui| {
            widgets::count(ui, &mut a.start_res, 1, 99_999);
        });
        row(ui, "Last result", "0 means the last one available when dust_post runs", |ui| {
            ui.horizontal(|ui| {
                widgets::count(ui, &mut a.end_res, 0, 99_999);
                if a.end_res == 0 {
                    ui.label(theme::muted("last available"));
                }
            });
        });
        row(ui, "Every", "Use every n-th result", |ui| {
            widgets::count(ui, &mut a.step_res, 1, 9_999);
        });
        row(ui, "Format", "", |ui| {
            let options: &[&str] = if matches!(k, "viz" | "flow_field") { &["vtk", "tecplot"] } else { &["dat", "tecplot"] };
            combo(ui, "an_format", &mut a.format, options);
        });
        if matches!(k, "viz" | "integral_loads" | "sectional_loads" | "chordwise_loads" | "flow_field") {
            row(ui, "Average over the results", "One time-averaged output instead of one per result", |ui| {
                ui.checkbox(&mut a.average, "");
            });
        }
        if k == "integral_loads" {
            row(ui, "Express in frame", "Forces and moments are given in this reference frame, moments about its origin", |ui| {
                combo_owned(ui, "an_ref", &mut a.reference_tag, tags);
            });
        }
        if k == "viz" {
            row(ui, "Include the wake", "", |ui| {
                ui.checkbox(&mut a.wake, "");
            });
            row(ui, "Wake in separate files", "", |ui| {
                ui.checkbox(&mut a.separate_wake, "");
            });
        }
        if matches!(k, "sectional_loads" | "chordwise_loads") {
            row(ui, "Span axis point [m]", "A point on the axis the sections are stacked along", |ui| {
                vec3(ui, &mut a.axis_nod);
            });
            row(ui, "Span axis direction", "", |ui| {
                vec3(ui, &mut a.axis_dir);
            });
        }
        if k == "sectional_loads" {
            row(ui, "Lifting-line data", "Also write angle of attack, coefficients… of lifting-line components", |ui| {
                ui.checkbox(&mut a.lifting_line_data, "");
            });
            row(ui, "Vortex-lattice data", "", |ui| {
                ui.checkbox(&mut a.vortex_lattice_data, "");
            });
        }
        if k == "chordwise_loads" {
            row(ui, "Span stations [m]", "Comma-separated positions along the span axis", |ui| {
                let mut text = a.span_station.iter().map(|v| dustio::fnum(*v)).collect::<Vec<_>>().join(", ");
                if ui.text_edit_singleline(&mut text).changed() {
                    a.span_station = text.split([',', ' ']).filter_map(|s| s.trim().parse().ok()).collect();
                }
            });
        }
        if k == "flow_field" {
            row(ui, "Points per direction", "", |ui| {
                ui.horizontal(|ui| {
                    for n in a.n_xyz.iter_mut() {
                        ui.add(egui::DragValue::new(n).speed(0.1).range(1..=2000));
                    }
                });
            });
            row(ui, "Box minimum [m]", "", |ui| {
                vec3(ui, &mut a.min_xyz);
            });
            row(ui, "Box maximum [m]", "", |ui| {
                vec3(ui, &mut a.max_xyz);
            });
        }
    });

    if matches!(k, "viz" | "integral_loads" | "sectional_loads" | "chordwise_loads") {
        theme::section(ui, "Components");
        let mut all = a.components.is_empty();
        if ui.checkbox(&mut all, "All components").changed() {
            a.components = if all { vec![] } else { comps.to_vec() };
        }
        if !all {
            ui.horizontal_wrapped(|ui| {
                for c in comps {
                    let mut on = a.components.contains(c);
                    if ui.checkbox(&mut on, c).changed() {
                        if on {
                            a.components.push(c.clone());
                        } else {
                            a.components.retain(|x| x != c);
                        }
                    }
                }
            });
        }
    }
    let variables: &[&str] = match k {
        "viz" => schema::VIZ_VARIABLES,
        "probes" | "flow_field" => schema::FIELD_VARIABLES,
        _ => &[],
    };
    if !variables.is_empty() {
        theme::section(ui, "Variables");
        ui.horizontal_wrapped(|ui| {
            for v in variables {
                let mut on = a.variables.iter().any(|x| x.eq_ignore_ascii_case(v));
                if ui.checkbox(&mut on, *v).changed() {
                    if on {
                        a.variables.push(v.to_string());
                    } else {
                        a.variables.retain(|x| !x.eq_ignore_ascii_case(v));
                    }
                }
            }
        });
    }
    if k == "probes" {
        theme::section(ui, "Probe points [m]");
        let mut remove = None;
        for (i, pt) in a.points.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                vec3(ui, pt);
                if ui.small_button("✖").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            a.points.remove(i);
        }
        if ui.button("Add point").clicked() {
            a.points.push(a.points.last().copied().unwrap_or([0.0; 3]));
        }
    }
}

/// Column names from a dust_post header such as `t , Fx , Fy , Fz , ref_mat(9)`.
fn dat_columns(t: &DatTable, n: usize) -> Vec<String> {
    let mut names = vec![];
    if let Some(h) = t.header.iter().rev().find(|h| h.contains(',')) {
        for part in h.split(',') {
            let part = part.trim();
            match part.split_once('(').and_then(|(base, rest)| rest.trim_end_matches(')').parse::<usize>().ok().map(|k| (base, k))) {
                Some((base, k)) => names.extend((1..=k).map(|j| format!("{base}{j}"))),
                None => names.push(part.to_string()),
            }
        }
    }
    names.truncate(n);
    while names.len() < n {
        names.push(format!("column {}", names.len() + 1));
    }
    names
}

fn dat_view(ui: &mut Ui, t: &DatTable, cols: &mut Vec<bool>, row_sel: &mut usize) {
    for h in t.header.iter().take(3) {
        ui.label(theme::muted(h));
    }
    let n_cols = t.rows.iter().map(Vec::len).max().unwrap_or(0);
    if t.is_sectional() {
        *row_sel = (*row_sel).min(t.rows.len() - 1);
        ui.horizontal(|ui| {
            ui.label("Time step");
            ui.add(egui::Slider::new(row_sel, 0..=t.rows.len() - 1));
            ui.label(format!("t = {} s", fmt_sig(t.rows[*row_sel][0])));
        });
        let r = &t.rows[*row_sel];
        let points: Vec<[f64; 2]> = t.y_cen.iter().zip(r.iter().skip(1)).map(|(y, v)| [*y, *v]).collect();
        ui.strong("Distribution along the span");
        widgets::plot(ui, "dat_sec", &[Series::new("value", 0, points)], PlotOpts { height: 320.0, x_label: "span position [m]", zero_line: true, ..Default::default() });
        return;
    }
    let names = dat_columns(t, n_cols);
    if cols.len() != n_cols {
        // start with the first three data columns: one kind of quantity on one axis
        *cols = (0..n_cols).map(|i| (1..=3).contains(&i)).collect();
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Plot against the first column:");
        for i in 1..n_cols {
            ui.checkbox(&mut cols[i], &names[i]);
        }
    });
    let picked: Vec<usize> = (1..n_cols).filter(|i| cols[*i]).collect();
    if picked.len() > 8 {
        theme::status(ui, Status::Warn, "More than eight lines cannot be told apart by colour: only the first eight are drawn.");
    }
    let series: Vec<Series> = picked
        .iter()
        .take(8)
        .enumerate()
        .map(|(k, i)| Series::new(&names[*i], k, t.rows.iter().filter(|r| r.len() > *i).map(|r| [r[0], r[*i]]).collect()))
        .collect();
    if series.is_empty() {
        widgets::empty_plot(ui, 320.0, "Tick a column to plot it");
    } else {
        let h = (ui.available_height() - 30.0).clamp(220.0, 520.0);
        widgets::plot(ui, "dat_plot", &series, PlotOpts { height: h, x_label: names.first().map(String::as_str).unwrap_or(""), zero_line: true, ..Default::default() });
    }
    ui.label(theme::muted(format!("{}, {}. Tick only quantities that share a unit: everything is drawn on one axis.", widgets::plural(t.rows.len(), "row", "rows"), widgets::plural(n_cols, "column", "columns"))));
}
