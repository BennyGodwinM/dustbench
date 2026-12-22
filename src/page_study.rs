//! The "Sweeps & stability" page (batched runs, polars, static stability),
//! the in-app guide, and the updates panel of the Project page.

use crate::app::App;
use crate::dustio;
use crate::model::{Project, RunMode};
use crate::runner::{self, Stage};
use crate::study::{self, Derived, Line, Point, Range, Row};
use crate::theme::{self, Status};
use crate::update::{self, State};
use crate::view3d::fmt_sig;
use crate::widgets::{self, form, real_unit, row, PlotOpts, Series};
use eframe::egui::{self, Ui};

pub const GUIDE: &str = include_str!("../docs/USER_GUIDE.md");
/// Wall time one demo sweep run is stretched to.
const DEMO_PACE_MS: u64 = 1_200;

pub struct StudyRun {
    pub points: Vec<Point>,
    pub at: usize,
    pub case: Option<Project>,
    pub failed: Vec<String>,
    pub stopping: bool,
}

#[derive(Default)]
pub struct StudyUi {
    pub rows: Vec<Row>,
    pub run: Option<StudyRun>,
    pub tab: usize,
    pub sel: usize,
    pub guide_jump: Option<usize>,
}

fn describe(pt: &Point) -> String {
    format!("α = {}°, β = {}°, U = {} m/s", fmt_sig(pt.alpha), fmt_sig(pt.beta), fmt_sig(pt.speed))
}

fn range_rows(ui: &mut Ui, id: &str, r: &mut Range, unit: &str) {
    ui.checkbox(&mut r.on, "Run this sweep");
    if !r.on {
        return;
    }
    form(ui, id, |ui| {
        row(ui, "From", "", |ui| {
            real_unit(ui, &mut r.from, unit);
        });
        row(ui, "To", "", |ui| {
            real_unit(ui, &mut r.to, unit);
        });
        row(ui, "Runs", "Evenly spaced, both ends included", |ui| {
            widgets::count(ui, &mut r.n, 2, 61);
        });
    });
}

fn xy(rows: &[&Row], x: impl Fn(&Row) -> f64, y: impl Fn(&Row) -> f64) -> Vec<[f64; 2]> {
    rows.iter().map(|r| [x(r), y(r)]).filter(|p| p[0].is_finite() && p[1].is_finite()).collect()
}

/// The fitted straight line over its range, for drawing on top of the points (x in degrees).
fn fit_series(name: &str, line: Option<Line>, range: Option<(f64, f64)>) -> Option<Series> {
    let (l, (a, b)) = (line?, range?);
    let at = |deg: f64| [deg, l.intercept + l.slope * deg.to_radians()];
    let mut s = Series::new(name, 0, vec![at(a), at(b)]);
    s.color = theme::th().muted;
    Some(s)
}

impl App {
    // ------------------------------------------------------------------
    // running a sweep
    // ------------------------------------------------------------------

    pub fn start_study(&mut self) {
        if self.running() || !self.save() {
            return;
        }
        let points = study::points(&self.p);
        if points.is_empty() {
            self.say(Status::Warn, "Switch on at least one sweep.");
            return;
        }
        self.log.clear();
        let problems = dustio::validate(&self.p);
        if !problems.is_empty() {
            self.log.push(format!("[gui] {} possible problems (see the Project page):", problems.len()));
            self.log.extend(problems.iter().map(|m| format!("[gui]   {m}")));
        }
        self.log.push(format!("[gui] Sweep of {}, each in its own folder under '{}'.", widgets::plural(points.len(), "run", "runs"), study::DIR));
        self.st.rows.clear();
        self.st.run = Some(StudyRun { points, at: 0, case: None, failed: vec![], stopping: false });
        self.last_done = None;
        self.launch_study_point();
    }

    fn launch_study_point(&mut self) {
        loop {
            let Some(run) = &mut self.st.run else { return };
            if run.stopping || run.at >= run.points.len() {
                break;
            }
            let pt = run.points[run.at];
            let case = study::case_for(&self.p, &pt);
            let prepared = dustio::write_case(&case).and_then(|_| {
                for (_, f) in dustio::result_files(&case) {
                    std::fs::remove_file(&f).map_err(|e| format!("Cannot delete {}: {e}", f.display()))?;
                }
                Ok(())
            });
            let started = prepared.and_then(|_| runner::start_paced(&case, Stage::Pre, self.wake.clone(), DEMO_PACE_MS));
            match started {
                Ok(job) => {
                    self.log.push(format!("[gui] Run {} of {}: {}", run.at + 1, run.points.len(), describe(&pt)));
                    run.case = Some(case);
                    self.step = None;
                    self.job = Some(job);
                    self.status = (Status::Info, format!("Sweep: run {} of {} ({})", run.at + 1, run.points.len(), describe(&pt)));
                    return;
                }
                Err(e) => {
                    self.log.push(format!("[gui] {}: {e}", describe(&pt)));
                    run.failed.push(format!("{}: {e}", describe(&pt)));
                    run.at += 1;
                }
            }
        }
        // done, or stopped
        let Some(run) = self.st.run.take() else { return };
        let done = self.st.rows.len();
        let _ = study::save(&self.p, &self.st.rows);
        let text = if run.stopping {
            format!("Sweep stopped after {done} of {}.", widgets::plural(run.points.len(), "run", "runs"))
        } else if run.failed.is_empty() {
            format!("Sweep finished: {}.", widgets::plural(done, "run", "runs"))
        } else {
            format!("Sweep finished: {}, {} failed (see the log on the Run page).", widgets::plural(done, "run", "runs"), run.failed.len())
        };
        let ok = !run.stopping && run.failed.is_empty();
        self.log.push(format!("[gui] {text}"));
        self.say(if ok { Status::Good } else { Status::Warn }, text);
    }

    /// A stage of the current sweep run ended.
    pub fn study_finished(&mut self, stage: Stage, ok: bool, summary: String) {
        self.job = None;
        let Some(run) = &mut self.st.run else { return };
        let pt = run.points[run.at.min(run.points.len() - 1)];
        let case = run.case.clone();
        if ok && stage == Stage::Pre && !run.stopping {
            if let Some(case) = &case {
                match runner::start_paced(case, Stage::Solver, self.wake.clone(), DEMO_PACE_MS) {
                    Ok(job) => {
                        self.job = Some(job);
                        return;
                    }
                    Err(e) => run.failed.push(format!("{}: {e}", describe(&pt))),
                }
            }
        } else if ok && stage == Stage::Solver {
            match case.as_ref().ok_or("no case".to_string()).and_then(|c| study::evaluate(c, &self.p, &pt)) {
                Ok(r) => {
                    self.log.push(format!("[gui]   CL = {:.4}, CD = {:.5}, Cm = {:.4} (mean of {})", r.cl, r.cd, r.cm, widgets::plural(r.averaged, "result", "results")));
                    self.st.rows.push(r);
                    let _ = study::save(&self.p, &self.st.rows);
                }
                Err(e) => {
                    self.log.push(format!("[gui]   {e}"));
                    run.failed.push(format!("{}: {e}", describe(&pt)));
                }
            }
        } else if !run.stopping {
            self.log.push(format!("[gui]   {summary}"));
            run.failed.push(format!("{}: {summary}", describe(&pt)));
        }
        run.at += 1;
        self.launch_study_point();
    }

    // ------------------------------------------------------------------
    // Sweeps & stability
    // ------------------------------------------------------------------

    pub fn page_study(&mut self, ui: &mut Ui) {
        egui::Panel::left("study_side").default_size(360.0).min_size(300.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.study_form(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.study_results(ui));
    }

    fn study_form(&mut self, ui: &mut Ui) {
        ui.heading("Sweeps and static stability");
        ui.label(theme::muted(
            "Runs the case at a series of angles of attack, sideslip angles or speeds, and collects the coefficients: lift curve, drag polar, pitching moment and the static-stability derivatives.",
        ));
        let s = &mut self.p.study;
        theme::section(ui, "Angle of attack α");
        range_rows(ui, "st_alpha", &mut s.alpha, "°");
        theme::section(ui, "Sideslip β");
        range_rows(ui, "st_beta", &mut s.beta, "°");
        theme::section(ui, "Speed");
        range_rows(ui, "st_speed", &mut s.speed, "m/s");
        theme::section(ui, "Held values and run length");
        form(ui, "st_fixed", |ui| {
            row(ui, "α of the β and speed sweeps", "", |ui| {
                real_unit(ui, &mut s.alpha0, "°");
            });
            row(ui, "β of the α and speed sweeps", "", |ui| {
                real_unit(ui, &mut s.beta0, "°");
            });
            row(ui, "End time of each run", "0 uses the end time from Solver settings. Long enough for the loads to settle", |ui| {
                real_unit(ui, &mut s.t_end, "s");
            });
            row(ui, "Averaged part", "Share of each run, counted from its end, that the coefficients are averaged over", |ui| {
                let mut pct = 100.0 * s.avg_fraction;
                if ui.add(egui::DragValue::new(&mut pct).speed(0.5).range(1.0..=100.0).suffix(" %")).changed() {
                    s.avg_fraction = pct / 100.0;
                }
            });
            row(ui, "Fit lines from α", "Range the lift-curve slope and stability lines are fitted over. Equal values: the whole sweep", |ui| {
                ui.horizontal(|ui| {
                    real_unit(ui, &mut s.fit_from, "°");
                    ui.label("to");
                    real_unit(ui, &mut s.fit_to, "°");
                });
            });
        });
        theme::section(ui, "Axes of the model");
        form(ui, "st_axes", |ui| {
            row(ui, "Wind at zero angles", "The direction the air moves when α and β are zero. DUST's usual choice is +x.", |ui| {
                widgets::vec3(ui, &mut s.wind_axis);
            });
            row(ui, "Up", "The direction lift points at zero angle of attack. DUST's usual choice is +z. It is squared up against the wind direction.", |ui| {
                widgets::vec3(ui, &mut s.up_axis);
            });
        });
        let ax = study::axes(s);
        let v = |a: [f64; 3]| format!("({}, {}, {})", fmt_sig(a[0]), fmt_sig(a[1]), fmt_sig(a[2]));
        if study::norm_ok(s) {
            ui.label(theme::muted(format!("Downstream {}, right {}, up {}.", v(ax.x), v(ax.y), v(ax.z))));
        } else {
            theme::status(ui, Status::Warn, "These two directions do not make a frame (one is zero, or they are parallel). x downstream, z up is used instead.");
        }
        ui.label(theme::muted(
            "The free stream is turned, the model stays put: U (cos α cos β · downstream − sin β · right + sin α cos β · up). \
             Positive α raises the nose against the wind, positive β brings the wind from the right. \
             Any tilt set on the Reference frames page adds to α. Speed is the size of the free stream from Solver settings unless swept.",
        ));

        ui.add_space(8.0);
        let n = study::points(&self.p).len();
        let per_run = dustio::n_steps(&study::case_for(&self.p, &Point { alpha: 0.0, beta: 0.0, speed: 1.0 }));
        let sweeping = self.st.run.is_some();
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.running() && n > 0, egui::Button::new(egui::RichText::new(format!("▶  Run sweep ({})", widgets::plural(n, "run", "runs"))).strong())).clicked() {
                self.start_study();
            }
            if ui.add_enabled(sweeping, egui::Button::new("■  Stop")).clicked() {
                self.stop();
            }
        });
        ui.label(theme::muted(format!("{} of {per_run} time steps each. Results of an earlier sweep are replaced.", widgets::plural(n, "run", "runs"))));
        if let Some(run) = &self.st.run {
            let frac = (run.at as f32 + self.step.map(|(it, n, _)| it as f32 / n.max(1) as f32).unwrap_or(0.0)) / run.points.len().max(1) as f32;
            ui.add(egui::ProgressBar::new(frac).text(format!("run {} of {}", (run.at + 1).min(run.points.len()), run.points.len())));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
        if self.p.runner.mode == RunMode::Demo {
            theme::status(ui, Status::Warn, "Demo mode: sweep results are synthetic numbers, not DUST results.");
        }
        ui.label(theme::muted("Coefficients use the reference area, chord, span and moment point from Results, Loads and coefficients. The moment point stands for the centre of mass."));
    }

    fn study_results(&mut self, ui: &mut Ui) {
        let rows = self.st.rows.clone();
        if rows.is_empty() {
            ui.add_space(12.0);
            ui.label(if self.st.run.is_some() { "Results appear here as each run finishes." } else { "No sweep results yet. Set up a sweep on the left and run it." });
            return;
        }
        let d = study::derive(&rows, &self.p);
        let (a, b, v) = (study::alpha_rows(&rows, &self.p), study::beta_rows(&rows, &self.p), study::speed_rows(&rows, &self.p));
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Summary", "Lift and moment", "Drag", "Sideslip", "Speed", "Span loading", "Table"].iter().enumerate() {
                ui.selectable_value(&mut self.st.tab, i, *name);
            }
            ui.separator();
            if ui.button("Export CSV…").clicked() {
                if let Some(f) = rfd::FileDialog::new().set_file_name("sweep.csv").add_filter("CSV", &["csv"]).save_file() {
                    match std::fs::write(&f, study::csv(&rows)) {
                        Ok(()) => self.say(Status::Good, format!("Wrote {}", f.display())),
                        Err(e) => self.say(Status::Bad, format!("Cannot write {}: {e}", f.display())),
                    }
                }
            }
        });
        if rows.iter().any(|r| r.demo) {
            theme::status(ui, Status::Warn, "These numbers come from the built-in demo solver: synthetic, not aerodynamic results.");
        }
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let h = ((ui.available_height() - 80.0) / 2.0).clamp(180.0, 340.0);
            match self.st.tab {
                0 => self.study_summary(ui, &d, a.len(), b.len()),
                1 => {
                    if a.len() < 2 {
                        ui.label("Needs an angle-of-attack sweep.");
                        return;
                    }
                    ui.strong("Lift coefficient CL");
                    let mut s = vec![Series::new("CL", 0, xy(&a, |r| r.alpha, |r| r.cl))];
                    s.extend(fit_series("straight-line fit", d.cl_alpha, d.fit_range));
                    widgets::plot(ui, "st_cl", &s, PlotOpts { height: h, x_label: "angle of attack α [°]", zero_line: true, ..Default::default() });
                    ui.strong("Pitching-moment coefficient Cm (nose up positive)");
                    let mut s = vec![Series::new("Cm", 1, xy(&a, |r| r.alpha, |r| r.cm))];
                    s.extend(fit_series("straight-line fit", d.cm_alpha, d.fit_range));
                    widgets::plot(ui, "st_cm", &s, PlotOpts { height: h, x_label: "angle of attack α [°]", zero_line: true, ..Default::default() });
                    ui.label(theme::muted("A Cm line that falls as α rises is a stable aircraft: more incidence gives a nose-down moment."));
                }
                2 => {
                    if a.len() < 2 {
                        ui.label("Needs an angle-of-attack sweep.");
                        return;
                    }
                    ui.strong("Drag polar: CL against CD");
                    widgets::plot(ui, "st_polar", &[Series::new("polar", 0, xy(&a, |r| r.cd, |r| r.cl))], PlotOpts { height: h, x_label: "drag coefficient CD", zero_line: true, ..Default::default() });
                    ui.strong("Lift-to-drag ratio L/D");
                    widgets::plot(ui, "st_ld", &[Series::new("L/D", 2, xy(&a, |r| r.alpha, |r| r.cl / r.cd))], PlotOpts { height: h, x_label: "angle of attack α [°]", zero_line: true, ..Default::default() });
                    ui.label(theme::muted("DUST is a potential-flow method: the drag here is induced drag, plus profile drag only for lifting-line components with airfoil tables."));
                }
                3 => {
                    if !self.p.study.beta.on || b.len() < 2 {
                        ui.label("Needs a sideslip sweep.");
                        return;
                    }
                    ui.strong("Yawing moment Cn (nose right positive) and rolling moment Cl (right wing down positive)");
                    let s = [Series::new("Cn", 0, xy(&b, |r| r.beta, |r| r.cn)), Series::new("Cl roll", 1, xy(&b, |r| r.beta, |r| r.croll))];
                    widgets::plot(ui, "st_lat", &s, PlotOpts { height: h, x_label: "sideslip β [°] (flow from the right positive)", zero_line: true, ..Default::default() });
                    ui.strong("Side-force coefficient CY");
                    widgets::plot(ui, "st_cy", &[Series::new("CY", 2, xy(&b, |r| r.beta, |r| r.cy))], PlotOpts { height: h, x_label: "sideslip β [°]", zero_line: true, ..Default::default() });
                }
                4 => {
                    if !self.p.study.speed.on || v.len() < 2 {
                        ui.label("Needs a speed sweep.");
                        return;
                    }
                    ui.strong("Coefficients against speed");
                    let s = [Series::new("CL", 0, xy(&v, |r| r.speed, |r| r.cl)), Series::new("Cm", 1, xy(&v, |r| r.speed, |r| r.cm)), Series::new("CD", 2, xy(&v, |r| r.speed, |r| r.cd))];
                    widgets::plot(ui, "st_speed", &s, PlotOpts { height: h * 1.4, x_label: "speed [m/s]", zero_line: true, ..Default::default() });
                    ui.label(theme::muted("For a rigid model in incompressible potential flow the coefficients should not change with speed. A change points at rotors, prescribed motion or a run that has not settled."));
                }
                5 => {
                    self.st.sel = self.st.sel.min(rows.len() - 1);
                    let name = |r: &Row| format!("α = {}°, β = {}°, U = {} m/s", fmt_sig(r.alpha), fmt_sig(r.beta), fmt_sig(r.speed));
                    ui.horizontal(|ui| {
                        ui.label("Run");
                        egui::ComboBox::from_id_salt("st_span_sel").selected_text(name(&rows[self.st.sel])).width(280.0).show_ui(ui, |ui| {
                            for (i, r) in rows.iter().enumerate() {
                                ui.selectable_value(&mut self.st.sel, i, name(r));
                            }
                        });
                    });
                    let r = &rows[self.st.sel];
                    ui.strong("Lift per unit span, divided by q · c_ref (the local cl · c / c_ref)");
                    if r.span.is_empty() {
                        widgets::empty_plot(ui, h, "No spanwise data for this run");
                    } else {
                        widgets::plot(ui, "st_span", &[Series::new("loading", 0, r.span.clone())], PlotOpts { height: h * 1.4, x_label: "span position y [m]", zero_line: true, ..Default::default() });
                    }
                    ui.label(theme::muted("Element forces are collected in 32 strips along y. An elliptic shape gives the least induced drag for a given span."));
                }
                _ => {
                    egui::Grid::new("st_table").num_columns(11).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                        for hd in ["α [°]", "β [°]", "U [m/s]", "CL", "CD", "L/D", "Cm", "CY", "Cl roll", "Cn", "CL scatter"] {
                            ui.label(theme::muted(hd));
                        }
                        ui.end_row();
                        for r in &rows {
                            for val in [r.alpha, r.beta, r.speed] {
                                ui.label(fmt_sig(val));
                            }
                            ui.label(format!("{:.4}", r.cl));
                            ui.label(format!("{:.5}", r.cd));
                            ui.label(if r.cd.abs() > 1e-9 { format!("{:.2}", r.cl / r.cd) } else { "–".into() });
                            for val in [r.cm, r.cy, r.croll, r.cn] {
                                ui.label(format!("{val:.4}"));
                            }
                            ui.label(format!("{:.1e}", r.cl_scatter));
                            ui.end_row();
                        }
                    });
                    ui.label(theme::muted("CL scatter is the standard deviation of CL over the averaged results: large values mean the run had not settled."));
                }
            }
        });
    }

    fn study_summary(&mut self, ui: &mut Ui, d: &Derived, n_alpha: usize, n_beta: usize) {
        let rv = self.p.refvals.clone();
        let per_deg = |l: &Line| format!("{:.4} per rad  ({:.5} per °),  R² = {:.4}", l.slope, l.slope.to_radians(), l.r2);
        theme::section(ui, "Pitch (longitudinal) static stability");
        match (&d.cl_alpha, &d.cm_alpha, d.static_margin, d.x_np) {
            (Some(cl), Some(cm), Some(margin), Some(x_np)) => {
                if cl.slope <= 0.0 {
                    theme::status(ui, Status::Warn, "Lift does not rise with angle of attack in the fitted range: check the sweep range and the lift direction.");
                } else if cm.slope < 0.0 {
                    theme::status(ui, Status::Good, &format!("Statically stable in pitch. Static margin {:.1} % of the reference chord: the neutral point is {} m behind the moment point.", 100.0 * margin, fmt_sig(margin * rv.c_ref)));
                } else {
                    theme::status(ui, Status::Bad, &format!("Statically unstable in pitch about this moment point: the neutral point is {} m ahead of it. The centre of mass has to sit ahead of the neutral point.", fmt_sig(-margin * rv.c_ref)));
                }
                form(ui, "st_sum_lon", |ui| {
                    row(ui, "Lift-curve slope CLα", "", |ui| {
                        ui.label(per_deg(cl));
                    });
                    row(ui, "Zero-lift angle", "", |ui| {
                        ui.label(d.alpha_zero_lift.map(|a| format!("{a:.3}°")).unwrap_or_default());
                    });
                    row(ui, "Pitch stiffness Cmα", "Negative is stable", |ui| {
                        ui.label(per_deg(cm));
                    });
                    row(ui, "Cm at zero lift", "Positive is needed to trim a stable aircraft at positive lift without a tail load change", |ui| {
                        ui.label(d.cm0.map(|c| format!("{c:.4}")).unwrap_or_default());
                    });
                    row(ui, "Static margin −dCm/dCL", "", |ui| {
                        ui.label(format!("{:.2} % of c_ref", 100.0 * margin));
                    });
                    row(ui, "Neutral point", "Moment point at which Cm no longer changes with α", |ui| {
                        let at = crate::mesher::dot(rv.moment_point, study::axes(&self.p.study).x);
                        ui.label(format!("{} m along the downstream axis  (moment point at {} m)", fmt_sig(x_np), fmt_sig(at)));
                    });
                });
                if let Some((lo, hi)) = d.fit_range {
                    ui.label(theme::muted(format!("Fitted over α = {}° to {}°, {}. R² well below 1 means the range is not straight: narrow it on the left.", fmt_sig(lo), fmt_sig(hi), widgets::plural(cl.n, "run", "runs"))));
                }
            }
            _ => {
                ui.label(theme::muted(if n_alpha < 2 { "Needs an angle-of-attack sweep of at least two runs." } else { "The fit range holds fewer than two runs." }));
            }
        }

        theme::section(ui, "Performance");
        form(ui, "st_sum_perf", |ui| {
            if let (Some(cd0), Some(k)) = (d.cd0, d.k) {
                row(ui, "Drag polar", "Least-squares fit of CD = CD0 + k CL²", |ui| {
                    ui.label(format!("CD = {cd0:.5} + {k:.5} CL²,  R² = {:.4}", d.polar_r2.unwrap_or(0.0)));
                });
            }
            if let Some(e) = d.oswald {
                row(ui, "Span efficiency e", "From k = 1 / (π AR e), AR = b² / S", |ui| {
                    ui.label(format!("{e:.3}  (aspect ratio {:.2})", rv.b_ref * rv.b_ref / rv.s_ref.max(1e-12)));
                });
            }
            if let Some((ld, alpha)) = d.best_ld {
                row(ui, "Best L/D among the runs", "", |ui| {
                    ui.label(format!("{ld:.2} at α = {}°", fmt_sig(alpha)));
                });
            }
            row(ui, "Highest CL", "", |ui| {
                ui.label(match d.cl_max {
                    Some((cl, alpha)) => format!("{cl:.4} at α = {}°", fmt_sig(alpha)),
                    None => "not reached: CL still rises at the end of the sweep".into(),
                });
            });
        });
        ui.label(theme::muted("Panels and vortex lattices do not stall. A highest CL only means something for lifting-line components with airfoil tables."));

        theme::section(ui, "Sideslip (lateral-directional) static stability");
        match (&d.cn_beta, &d.croll_beta, &d.cy_beta) {
            (Some(cn), Some(cr), Some(cy)) => {
                if cn.slope > 0.0 {
                    theme::status(ui, Status::Good, "Directionally stable: sideslip gives a yawing moment that turns the nose into the flow (Cnβ > 0).");
                } else {
                    theme::status(ui, Status::Bad, "Directionally unstable: sideslip gives a yawing moment that turns the nose further away (Cnβ ≤ 0). A fin, or more of it, is needed.");
                }
                if cr.slope < 0.0 {
                    theme::status(ui, Status::Good, "Stable dihedral effect: sideslip rolls the aircraft away from it (Clβ < 0).");
                } else {
                    theme::status(ui, Status::Warn, "No stabilising dihedral effect: sideslip does not roll the aircraft away from it (Clβ ≥ 0).");
                }
                form(ui, "st_sum_lat", |ui| {
                    row(ui, "Weathercock stability Cnβ", "Positive is stable", |ui| {
                        ui.label(per_deg(cn));
                    });
                    row(ui, "Dihedral effect Clβ", "Negative is stable", |ui| {
                        ui.label(per_deg(cr));
                    });
                    row(ui, "Side force CYβ", "", |ui| {
                        ui.label(per_deg(cy));
                    });
                });
            }
            _ => {
                ui.label(theme::muted(if n_beta < 2 { "Needs a sideslip sweep." } else { "Switch the sideslip sweep on to fit these." }));
            }
        }
        ui.add_space(6.0);
        ui.label(theme::muted("Static stability says which way the moments push after a small disturbance. Whether the motion then dies out is dynamic stability: see Structure & coupling and the Dynamics tab."));
    }

    // ------------------------------------------------------------------
    // Guide
    // ------------------------------------------------------------------

    pub fn page_guide(&mut self, ui: &mut Ui) {
        let lines: Vec<&str> = GUIDE.lines().collect();
        egui::Panel::left("guide_toc").default_size(250.0).min_size(180.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                if let Some(url) = update::guide_url() {
                    ui.hyperlink_to("Open the guide in the browser", url).on_hover_text("The same guide on the project's website, easier to print and search");
                    ui.add_space(4.0);
                }
                ui.strong("Contents");
                let mut fenced = false;
                for (i, l) in lines.iter().enumerate() {
                    if l.starts_with("```") {
                        fenced = !fenced;
                    }
                    if fenced {
                        continue;
                    }
                    if let Some(t) = l.strip_prefix("## ") {
                        if ui.link(t).clicked() {
                            self.st.guide_jump = Some(i);
                        }
                    } else if let Some(t) = l.strip_prefix("### ") {
                        if ui.link(theme::muted(format!("   {t}"))).clicked() {
                            self.st.guide_jump = Some(i);
                        }
                    }
                }
            });
        });
        let jump = self.st.guide_jump.take();
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(860.0);
                render_markdown(ui, &lines, jump);
            });
        });
    }

    // ------------------------------------------------------------------
    // Project page: updates and dependencies
    // ------------------------------------------------------------------

    pub fn updates_section(&mut self, ui: &mut Ui) {
        theme::section(ui, "Program and updates");
        ui.horizontal(|ui| {
            ui.label(format!("Dustbench {}", update::VERSION));
            if ui.add_enabled(!self.upd.busy(), egui::Button::new("Check for updates")).clicked() {
                self.upd.check(self.wake.clone(), false);
            }
            if self.upd.busy() {
                ui.spinner();
            }
        });
        let mut start_download = false;
        match self.upd.state.clone() {
            State::Idle => {}
            State::Checking => {
                ui.label(theme::muted("Asking GitHub for the latest release…"));
            }
            State::UpToDate(v) => theme::status(ui, Status::Good, &format!("Up to date. The latest release is {v}.")),
            State::Failed(e) => theme::status(ui, Status::Warn, &e),
            State::Available(r) => {
                theme::status(ui, Status::Info, &format!("Version {} is available (this is {}).", r.version, update::VERSION));
                if !r.notes.trim().is_empty() {
                    egui::CollapsingHeader::new("What is new").show(ui, |ui| {
                        ui.label(r.notes.as_str());
                    });
                }
                ui.horizontal(|ui| {
                    if let Some((name, _)) = &r.installer {
                        start_download = ui.button("Download installer").on_hover_text(format!("Saves {name} to your Downloads folder")).clicked();
                    }
                    ui.hyperlink_to("Open the release page", r.page.as_str());
                });
            }
            State::Downloading(r) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("Downloading the installer of {}…", r.version));
                });
            }
            State::Downloaded(file) => {
                theme::status(ui, Status::Good, &format!("Saved {}", file.display()));
                ui.horizontal(|ui| {
                    if ui.button("Run the installer").on_hover_text("Close Dustbench when the installer asks").clicked() {
                        if let Err(e) = update::run_installer(&file) {
                            self.say(Status::Bad, e);
                        }
                    }
                    if ui.button("Show in Explorer").clicked() {
                        if let Some(d) = file.parent() {
                            widgets::open_folder(d);
                        }
                    }
                });
            }
        }
        if start_download {
            self.upd.download(self.wake.clone());
        }
        if ui.checkbox(&mut self.settings.check_updates_at_start, "Check for updates when Dustbench starts").on_hover_text("One request to GitHub for the latest release. Nothing about you or your projects is sent.").changed() {
            self.settings.save();
        }
        match update::slug() {
            Some(s) => ui.label(theme::muted(format!("Updates come from the releases of github.com/{s}."))),
            None => ui.label(theme::muted("This build has no update source set.")),
        };
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Set up DUST, MBDyn and preCICE in WSL…").on_hover_text("Opens the set-up script in its own window. It explains each step and asks before it downloads or installs anything.").clicked() {
                match update::open_deps_setup() {
                    Ok(()) => self.say(Status::Info, "The set-up script is open in its own window."),
                    Err(e) => self.say(Status::Bad, e),
                }
            }
        });
    }
}

fn plain(s: &str) -> String {
    s.replace("**", "").replace('`', "")
}

/// Enough Markdown for the guide: headings, paragraphs, bullets, fenced code, tables, quotes.
fn render_markdown(ui: &mut Ui, lines: &[&str], jump: Option<usize>) {
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        let here = jump == Some(i);
        if l.starts_with("```") {
            let end = (i + 1..lines.len()).find(|k| lines[*k].starts_with("```")).unwrap_or(lines.len());
            let code = lines[i + 1..end].join("\n");
            egui::Frame::new().fill(theme::th().plane).corner_radius(4.0).inner_margin(8.0).show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(code).monospace()).selectable(true).extend());
            });
            i = end + 1;
            continue;
        }
        if l.trim_start().starts_with('|') {
            let end = (i..lines.len()).find(|k| !lines[*k].trim_start().starts_with('|')).unwrap_or(lines.len());
            let rows: Vec<Vec<String>> = lines[i..end]
                .iter()
                .filter(|r| !r.chars().all(|c| "|-: ".contains(c)))
                .map(|r| r.trim().trim_matches('|').split('|').map(|c| plain(c.trim())).collect())
                .collect();
            // A grid cell has no width of its own to wrap in, so each column is given one:
            // its longest text, or its share of the page when the table is too wide for that.
            let n_cols = rows.iter().map(Vec::len).max().unwrap_or(0);
            let chars: Vec<f32> = (0..n_cols).map(|c| rows.iter().filter_map(|r| r.get(c)).map(|s| s.chars().count()).max().unwrap_or(1).clamp(4, 80) as f32).collect();
            let room = (ui.available_width().min(900.0) - 18.0 * n_cols as f32).max(200.0);
            let natural = |c: usize| chars[c] * 7.6 + 4.0;
            let squeeze = (room / (0..n_cols).map(natural).sum::<f32>().max(1.0)).min(1.0);
            egui::Grid::new(("guide_table", i)).striped(true).spacing([18.0, 5.0]).show(ui, |ui| {
                for (k, r) in rows.iter().enumerate() {
                    for (c, cell) in r.iter().enumerate() {
                        ui.scope(|ui| {
                            ui.set_max_width((natural(c) * squeeze).max(60.0));
                            let text = egui::RichText::new(cell.as_str());
                            ui.add(egui::Label::new(if k == 0 { text.strong() } else { text }).wrap());
                        });
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            i = end;
            continue;
        }
        let response = if let Some(t) = l.strip_prefix("# ") {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(plain(t)).size(24.0).strong())
        } else if let Some(t) = l.strip_prefix("## ") {
            ui.add_space(16.0);
            let r = ui.label(egui::RichText::new(plain(t)).size(19.0).strong());
            ui.separator();
            r
        } else if let Some(t) = l.strip_prefix("### ") {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(plain(t)).size(15.5).strong())
        } else if let Some(t) = l.trim_start().strip_prefix("- ") {
            let indent = (l.len() - l.trim_start().len()) as f32 * 6.0;
            ui.horizontal_top(|ui| {
                ui.add_space(8.0 + indent);
                ui.label("•");
                ui.add(egui::Label::new(plain(t)).wrap());
            })
            .response
        } else if let Some(t) = l.strip_prefix("> ") {
            ui.label(theme::muted(plain(t)))
        } else if l.trim().is_empty() {
            ui.add_space(5.0);
            i += 1;
            continue;
        } else {
            // a paragraph runs to the next blank or special line
            let end = (i + 1..lines.len())
                .find(|k| {
                    let n = lines[*k];
                    n.trim().is_empty() || n.starts_with('#') || n.starts_with("```") || n.trim_start().starts_with("- ") || n.trim_start().starts_with('|') || n.starts_with("> ")
                })
                .unwrap_or(lines.len());
            let text = plain(&lines[i..end].join(" "));
            i = end - 1;
            ui.add(egui::Label::new(text).wrap())
        };
        if here {
            response.scroll_to_me(Some(egui::Align::TOP));
        }
        i += 1;
    }
}
