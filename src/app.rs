//! Application state, the window frame (top bar, navigation, status line),
//! project actions and everything that talks to background work.

use crate::dustio;
use crate::mesher::MeshStats;
use crate::model::{Project, RunMode, TEMPLATES};
use crate::monitor::{Monitor, Msg};
use crate::results::{self, DatTable, Frame, GeoComp, LoadSample};
use crate::runner::{self, CheckLine, Event, Job, Stage, Wake};
use crate::scenes::{self, Scalar};
use crate::theme::{self, icon, Status};
use crate::view3d::View3D;
use crate::widgets;
use eframe::egui;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Project,
    Geometry,
    Frames,
    Solver,
    Coupling,
    Run,
    Post,
    Results,
    Study,
    Guide,
}

/// The workflow list on the left: group caption, then page, icon, name, hint.
const PAGES: [(&str, Page, &str, &str, &str); 10] = [
    ("Set-up", Page::Project, icon::FOLDER, "Project", "Folder, templates, how DUST is run, updates"),
    ("", Page::Geometry, icon::WING, "Geometry & mesh", "Components, sections, mesh preview"),
    ("", Page::Frames, icon::FRAMES, "Reference frames", "Position, attitude and motion"),
    ("", Page::Solver, icon::SETTINGS, "Solver settings", "Time, free stream, wake, models"),
    ("", Page::Coupling, icon::CONNECT, "Structure & coupling", "MBDyn through preCICE: dynamics"),
    ("Solve", Page::Run, icon::PLAY, "Run", "Start, watch, stop"),
    ("", Page::Post, icon::POST, "Post-processing", "dust_post analyses"),
    ("Review", Page::Results, icon::CHART, "Results", "Loads, flow field, dynamics, files"),
    ("", Page::Study, icon::SWEEP, "Sweeps & stability", "Polars and static stability from batched runs"),
    ("Help", Page::Guide, icon::BOOK, "Guide", "How to use the program, and the theory behind it"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RibbonTab {
    Home,
    Model,
    Analysis,
    Results,
    View,
    Learn,
}

const RIBBON_TABS: [(RibbonTab, &str); 6] =
    [(RibbonTab::Home, "Home"), (RibbonTab::Model, "Model"), (RibbonTab::Analysis, "Analysis"), (RibbonTab::Results, "Results"), (RibbonTab::View, "View"), (RibbonTab::Learn, "Learn")];

const ALL_STAGES: &[Stage] = &[Stage::Pre, Stage::Solver, Stage::Post];

/// What a ribbon button or shortcut asks for. Collected while the frame is
/// drawn and carried out afterwards, so drawing never changes what it draws.
#[derive(Clone, Copy)]
enum Act {
    NewDialog,
    Open,
    Save,
    WriteInputs,
    Run(&'static [Stage]),
    Stop,
    Go(Page),
    Results(ResTab),
    Study(usize),
    RunSweep,
    Guide(&'static str),
    OnlineGuide,
    ToggleTheme,
    Dependencies,
    CheckUpdates,
    Folder,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResTab {
    Loads,
    Flow,
    Dynamics,
    Files,
}

pub struct App {
    pub p: Project,
    saved: String,
    last_json: String,
    last_edit: Instant,
    pub page: Page,
    pub status: (Status, String),
    pub wake: Wake,

    // model pages
    pub sel_comp: usize,
    pub sel_ref: usize,
    pub sel_an: usize,
    pub geo_view: View3D,
    geo_key: String,
    pub geo_stats: Vec<(String, MeshStats)>,
    pub geo_warn: Vec<String>,
    pub pre_geo: Option<Vec<GeoComp>>,
    pub show_pre: bool,
    pub rot_axis: usize,
    pub rot_deg: f64,
    pub notes: Vec<String>,

    // running
    pub job: Option<Job>,
    pub queue: VecDeque<Stage>,
    pub log: Vec<String>,
    pub step: Option<(usize, usize, f64)>,
    pub last_done: Option<(Stage, bool, String)>,
    pub confirm: Option<Vec<Stage>>,
    monitor: Option<Monitor>,
    pub scanning: bool,
    pub geo: Arc<Vec<GeoComp>>,
    pub history: Vec<LoadSample>,
    pub live_view: View3D,
    pub live_frame: Option<Arc<Frame>>,
    pub live_scale: Option<scenes::ColorScale>,
    pub live_opts: Option<scenes::FrameOpts>,
    pub follow: bool,

    // results
    pub res_tab: ResTab,
    pub files: Vec<(usize, PathBuf)>,
    pub frame_pos: usize,
    pub frame: Option<Arc<Frame>>,
    frame_key: Option<(usize, bool)>,
    pub frame_error: Option<String>,
    pub scalar: Scalar,
    pub show_particles: bool,
    pub show_wake_panels: bool,
    pub res_view: View3D,
    res_key: Option<(usize, scenes::FrameOpts)>,
    pub res_scale: Option<scenes::ColorScale>,
    pub playing: bool,
    last_play: Instant,
    pub avg_from: f64,
    pub sel_load: usize,
    moment_key: [f64; 3],
    pub post_files: Vec<PathBuf>,
    pub sel_dat: Option<PathBuf>,
    pub dat: Option<Result<DatTable, String>>,
    pub dat_cols: Vec<bool>,
    pub dat_row: usize,

    // setup
    check_rx: Option<Receiver<CheckLine>>,
    pub check: Vec<CheckLine>,
    pub checking: bool,

    // coupling, sweeps, updates
    pub cpl: crate::page_coupling::CouplingUi,
    pub st: crate::page_study::StudyUi,
    pub upd: crate::update::Updater,
    pub settings: crate::update::Settings,
    pub ribbon_tab: RibbonTab,
    show_new: bool,
    /// the mark at the left of the ribbon tabs; None if it could not be decoded
    logo: Option<egui::TextureHandle>,
    /// `--shot <file>`: save a picture of the window once it has settled, then close
    shot: Option<Shot>,
}

struct Shot {
    file: PathBuf,
    /// frames still to draw before the picture is asked for
    wait: u32,
    asked: bool,
    done: Arc<std::sync::atomic::AtomicBool>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>, then: Option<String>, show: Option<String>, shot: Option<String>) -> Self {
        let settings = crate::update::Settings::load();
        theme::apply(&cc.egui_ctx, settings.dark);
        let ctx = cc.egui_ctx.clone();
        let wake: Wake = Arc::new(move || ctx.request_repaint());
        let p = TEMPLATES[0].2();
        let json = serde_json::to_string(&p).unwrap_or_default();
        let mut app = App {
            p,
            saved: String::new(),
            last_json: json,
            last_edit: Instant::now(),
            page: Page::Project,
            status: (Status::Info, "New project from the wing template. Choose a folder to save it.".into()),
            wake,
            sel_comp: 0,
            sel_ref: 0,
            sel_an: 0,
            geo_view: View3D::default(),
            geo_key: String::new(),
            geo_stats: vec![],
            geo_warn: vec![],
            pre_geo: None,
            show_pre: false,
            rot_axis: 1,
            rot_deg: 5.0,
            notes: vec![],
            job: None,
            queue: VecDeque::new(),
            log: vec![],
            step: None,
            last_done: None,
            confirm: None,
            monitor: None,
            scanning: false,
            geo: Arc::new(vec![]),
            history: vec![],
            live_view: View3D::default(),
            live_frame: None,
            live_scale: None,
            live_opts: None,
            follow: true,
            res_tab: ResTab::Loads,
            files: vec![],
            frame_pos: 0,
            frame: None,
            frame_key: None,
            frame_error: None,
            scalar: Scalar::Cp,
            show_particles: true,
            show_wake_panels: true,
            res_view: View3D::default(),
            res_key: None,
            res_scale: None,
            playing: false,
            last_play: Instant::now(),
            avg_from: 0.0,
            sel_load: 0,
            moment_key: [0.0; 3],
            post_files: vec![],
            sel_dat: None,
            dat: None,
            dat_cols: vec![],
            dat_row: 0,
            check_rx: None,
            check: vec![],
            checking: false,
            cpl: Default::default(),
            st: Default::default(),
            upd: Default::default(),
            settings,
            ribbon_tab: RibbonTab::Home,
            show_new: false,
            logo: theme::decode_png(include_bytes!("../assets/mark-40.png")).map(|(rgba, w, h)| {
                let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                // mipmaps: it is drawn far smaller than it is stored
                let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
                cc.egui_ctx.load_texture("logo", image, options)
            }),
            shot: shot.map(|file| Shot { file: PathBuf::from(file), wait: 40, asked: false, done: Default::default() }),
        };
        if let Some(folder) = open {
            app.open_folder(&folder);
        }
        // `--then run` / `--then sweep`: start straight away, for scripted checks
        match then.as_deref() {
            Some("run") => {
                app.page = Page::Run;
                app.request_run(vec![Stage::Pre, Stage::Solver, Stage::Post]);
            }
            Some("sweep") => {
                app.page = Page::Study;
                app.start_study();
            }
            _ => {}
        }
        for spec in show.as_deref().unwrap_or("").split(',').filter(|s| !s.trim().is_empty()) {
            app.show_view(spec.trim(), &cc.egui_ctx);
        }
        if app.shot.is_none() && app.settings.check_updates_at_start && crate::update::slug().is_some() {
            app.upd.check(app.wake.clone(), true);
        }
        app
    }

    pub fn say(&mut self, kind: Status, text: impl Into<String>) {
        self.status = (kind, text.into());
    }

    pub fn dirty(&self) -> bool {
        self.last_json != self.saved
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    pub fn frame_opts(&self) -> scenes::FrameOpts {
        scenes::FrameOpts { scalar: self.scalar, particles: self.show_particles, wake_panels: self.show_wake_panels, q_ref: self.q_ref() }
    }

    /// Dynamic pressure used for coefficients.
    pub fn q_ref(&self) -> f64 {
        0.5 * self.p.real("rho_inf").unwrap_or(1.225) * self.p.u_ref().powi(2)
    }

    // ------------------------------------------------------------------
    // project actions
    // ------------------------------------------------------------------

    fn reset_session(&mut self) {
        self.job = None;
        self.queue.clear();
        self.monitor = None;
        self.log.clear();
        self.step = None;
        self.last_done = None;
        self.history.clear();
        self.geo = Arc::new(vec![]);
        self.live_frame = None;
        self.frame = None;
        self.frame_key = None;
        self.res_key = None;
        self.files.clear();
        self.frame_pos = 0;
        self.pre_geo = None;
        self.show_pre = false;
        self.geo_key.clear();
        self.sel_comp = 0;
        self.sel_ref = 0;
        self.sel_an = 0;
        self.sel_dat = None;
        self.dat = None;
        self.post_files.clear();
        self.notes.clear();
        self.check.clear();
        self.geo_view = View3D::default();
        self.live_view = View3D::default();
        self.res_view = View3D::default();
        self.avg_from = 0.5 * (self.p.real("tstart").unwrap_or(0.0) + self.p.real("tend").unwrap_or(0.0));
        self.moment_key = self.p.refvals.moment_point;
        self.cpl = Default::default();
        self.st = Default::default();
        self.st.rows = crate::study::load(&self.p);
    }

    fn adopt(&mut self, p: Project, saved: bool) {
        self.p = p;
        self.last_json = serde_json::to_string(&self.p).unwrap_or_default();
        self.saved = if saved { self.last_json.clone() } else { String::new() };
        self.reset_session();
        if self.p.path.is_some() {
            self.pre_geo = results::read_geo(&self.p.abs(&self.p.pre_output)).ok();
            self.rescan();
            self.refresh_post_files();
        }
    }

    pub fn new_from(&mut self, make: fn() -> Project, name: &str) {
        self.adopt(make(), false);
        self.say(Status::Info, format!("New project: {name}. Choose a folder to save it."));
    }

    pub fn open_folder(&mut self, folder: &Path) {
        if Project::exists_in(folder) {
            match Project::load(folder) {
                Ok(p) => {
                    self.adopt(p, true);
                    self.say(Status::Good, format!("Opened {}", crate::widgets::short_path(folder.as_ref(), 70)));
                }
                Err(e) => self.say(Status::Bad, e),
            }
        } else if folder.join("dust_pre.in").exists() || folder.join("dust.in").exists() {
            let (p, notes) = dustio::import_case(folder);
            let n = p.components.len();
            self.adopt(p, false);
            self.notes = notes;
            self.say(
                Status::Warn,
                format!("Imported a DUST case with {}. Check the notes on the Project page before writing input files.", widgets::plural(n, "component", "components")),
            );
            self.page = Page::Project;
        } else {
            self.say(Status::Warn, "No project or DUST case in that folder. To put the current project there, use 'Save to folder…' on the Project page.");
        }
    }

    /// Put the current project into a (different) folder.
    pub fn save_as(&mut self) {
        let Some(f) = rfd::FileDialog::new().set_title("Save project to folder").pick_folder() else { return };
        if Project::exists_in(&f) && Some(&f) != self.p.path.as_ref() {
            self.say(Status::Bad, "That folder already holds a project. Pick another folder, or open it instead.");
            return;
        }
        let mut p = self.p.clone();
        p.path = Some(f);
        self.adopt(p, false);
        self.save();
    }

    pub fn pick_folder(&mut self) -> bool {
        match rfd::FileDialog::new().set_title("Project folder").pick_folder() {
            Some(f) => {
                self.open_folder(&f);
                true
            }
            None => false,
        }
    }

    /// Make sure the project has a folder, asking for one if needed.
    pub fn ensure_folder(&mut self) -> bool {
        if self.p.path.is_some() {
            return true;
        }
        match rfd::FileDialog::new().set_title("Choose a folder for this project").pick_folder() {
            Some(f) => {
                if Project::exists_in(&f) {
                    self.say(Status::Bad, "That folder already holds a project. Pick an empty folder, or use Open.");
                    return false;
                }
                self.p.path = Some(f);
                true
            }
            None => false,
        }
    }

    pub fn save(&mut self) -> bool {
        if !self.ensure_folder() {
            return false;
        }
        match self.p.save() {
            Ok(f) => {
                self.last_json = serde_json::to_string(&self.p).unwrap_or_default();
                self.saved = self.last_json.clone();
                self.say(Status::Good, format!("Saved {}", f.display()));
                true
            }
            Err(e) => {
                self.say(Status::Bad, e);
                false
            }
        }
    }

    pub fn write_inputs(&mut self) -> bool {
        if !self.save() {
            return false;
        }
        match dustio::write_case(&self.p) {
            Ok(files) => {
                self.say(Status::Good, format!("Wrote {} to the project folder.", widgets::plural(files.len(), "input file", "input files")));
                true
            }
            Err(e) => {
                self.say(Status::Bad, e);
                false
            }
        }
    }

    // ------------------------------------------------------------------
    // running
    // ------------------------------------------------------------------

    /// Run these stages one after another.
    pub fn request_run(&mut self, stages: Vec<Stage>) {
        if self.running() {
            return;
        }
        if !self.write_inputs() {
            return;
        }
        if stages.contains(&Stage::Solver) && !dustio::result_files(&self.p).is_empty() {
            self.confirm = Some(stages);
            return;
        }
        self.begin(stages);
    }

    pub fn begin(&mut self, stages: Vec<Stage>) {
        let problems = dustio::validate(&self.p);
        self.log.clear();
        if !problems.is_empty() {
            self.log.push(format!("[gui] {} possible problems (see the Project page):", problems.len()));
            self.log.extend(problems.iter().map(|m| format!("[gui]   {m}")));
        }
        self.queue = stages.into();
        self.last_done = None;
        self.launch_next();
    }

    pub fn delete_results(&mut self) -> Result<usize, String> {
        let files = dustio::result_files(&self.p);
        for (_, f) in &files {
            std::fs::remove_file(f).map_err(|e| format!("Cannot delete {}: {e}", f.display()))?;
        }
        Ok(files.len())
    }

    fn launch_next(&mut self) {
        let Some(stage) = self.queue.pop_front() else { return };
        if stage == Stage::Solver {
            self.history.clear();
            self.live_frame = None;
            self.frame = None;
            self.frame_key = None;
            self.files.clear();
            self.step = None;
            self.monitor = Some(Monitor::start(&self.p, self.wake.clone(), false, self.follow));
            self.scanning = false;
        }
        if stage == Stage::Post {
            // dust_post.in names the last result, which is only known now
            if let Err(e) = dustio::write_case(&self.p) {
                self.say(Status::Bad, e);
                self.queue.clear();
                return;
            }
        }
        self.log.push(format!("[gui] {}: {}", stage.label(), runner::describe(&self.p, stage)));
        match runner::start(&self.p, stage, self.wake.clone()) {
            Ok(job) => {
                self.job = Some(job);
                self.say(Status::Info, format!("{} running…", stage.label()));
            }
            Err(e) => {
                self.log.push(format!("[gui] {e}"));
                self.last_done = Some((stage, false, e.clone()));
                self.say(Status::Bad, e);
                self.queue.clear();
                self.monitor = None;
            }
        }
    }

    pub fn stop(&mut self) {
        self.queue.clear();
        if let Some(run) = &mut self.st.run {
            run.stopping = true;
        }
        if let Some(job) = &mut self.job {
            job.stop();
            self.status = (Status::Info, "Stopping…".into());
        }
    }

    /// Read every result already on disk (load history for the plots).
    pub fn rescan(&mut self) {
        if self.p.path.is_none() {
            return;
        }
        self.history.clear();
        self.files = dustio::result_files(&self.p);
        self.moment_key = self.p.refvals.moment_point;
        self.monitor = Some(Monitor::start(&self.p, self.wake.clone(), true, false));
        self.scanning = true;
    }

    pub fn refresh_post_files(&mut self) {
        self.post_files.clear();
        let base = self.p.abs(&self.p.post_basename);
        if let Some(dir) = base.parent() {
            let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| f.is_file()).collect();
            files.sort();
            self.post_files = files;
        }
        if self.sel_dat.as_ref().is_some_and(|f| !self.post_files.contains(f)) {
            self.sel_dat = None;
            self.dat = None;
        }
    }

    fn finished(&mut self, stage: Stage, ok: bool, summary: String) {
        if self.st.run.is_some() {
            self.study_finished(stage, ok, summary);
            return;
        }
        if stage == Stage::Solver {
            self.cpl.motion = None; // read MBDyn's output afresh
        }
        self.job = None;
        self.log.push(format!("[gui] {summary}"));
        self.last_done = Some((stage, ok, summary.clone()));
        self.say(if ok { Status::Good } else { Status::Bad }, summary);
        match stage {
            Stage::Pre => self.pre_geo = results::read_geo(&self.p.abs(&self.p.pre_output)).ok(),
            Stage::Solver => {
                // pick up the last files, including ones written as the solver ended
                self.files = dustio::result_files(&self.p);
                self.monitor = Some(Monitor::start(&self.p, self.wake.clone(), true, self.follow));
                self.scanning = true;
                self.frame_pos = self.files.len().saturating_sub(1);
            }
            Stage::Post => self.refresh_post_files(),
        }
        if ok {
            self.launch_next();
        } else {
            self.queue.clear();
        }
    }

    fn add_sample(&mut self, s: LoadSample) {
        match self.history.binary_search_by_key(&s.index, |h| h.index) {
            Ok(i) => self.history[i] = s,
            Err(i) => self.history.insert(i, s),
        }
    }

    /// Everything that happens between frames: drain channels, auto-save.
    fn tick(&mut self, ctx: &egui::Context) {
        if let Some(job) = &mut self.job {
            let stage = job.stage;
            let mut done = None;
            for ev in job.poll() {
                match ev {
                    Event::Line(l) => {
                        if stage == Stage::Solver {
                            if let Some(s) = runner::parse_step(&l) {
                                self.step = Some(s);
                            }
                        }
                        self.log.push(l);
                    }
                    Event::Done { ok, summary } => done = Some((ok, summary)),
                }
            }
            if self.log.len() > 20_000 {
                self.log.drain(..5_000);
            }
            if let Some((ok, summary)) = done {
                self.finished(stage, ok, summary);
            }
        }

        let msgs = self.monitor.as_ref().map(|m| m.poll()).unwrap_or_default();
        for m in msgs {
            match m {
                Msg::Geo(g) => {
                    self.geo = g;
                    self.res_key = None;
                }
                Msg::Sample(s) => self.add_sample(s),
                Msg::Frame(f) => {
                    // the Run page rebuilds its scene when it sees no options recorded
                    self.live_frame = Some(f);
                    self.live_opts = None;
                }
                Msg::Note(n) => self.log.push(format!("[gui] {n}")),
                Msg::Scanned(_) => {
                    self.scanning = false;
                    self.files = dustio::result_files(&self.p);
                    if !self.running() {
                        self.monitor = None;
                    }
                }
            }
        }
        if self.running() {
            self.files = dustio::result_files(&self.p);
        }
        if let Some(m) = &self.monitor {
            m.live.store(self.follow, std::sync::atomic::Ordering::Relaxed);
        }

        self.upd.poll();
        if let Some(rx) = &self.check_rx {
            self.check.extend(rx.try_iter());
            if self.checking && matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)) {
                self.checking = false;
            }
        }

        // a changed moment point changes every moment: read the loads again
        if self.moment_key != self.p.refvals.moment_point && !self.running() && !self.scanning && !ctx.egui_is_using_pointer() {
            self.rescan();
        }

        // auto-save a little after the last change
        let json = serde_json::to_string(&self.p).unwrap_or_default();
        if json != self.last_json {
            self.last_json = json;
            self.last_edit = Instant::now();
        }
        if self.dirty() && self.p.path.is_some() {
            if self.last_edit.elapsed() > Duration::from_millis(1200) && !ctx.egui_is_using_pointer() {
                if self.p.save().is_ok() {
                    self.saved = self.last_json.clone();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(400));
            }
        }
    }

    // ------------------------------------------------------------------
    // shared scene upkeep
    // ------------------------------------------------------------------

    /// Rebuild the model preview when geometry or frames changed.
    pub fn sync_model_scene(&mut self) {
        let pre = if self.show_pre { self.pre_geo.as_deref() } else { None };
        let key = format!(
            "{}|{}|{}|{}",
            serde_json::to_string(&self.p.components).unwrap_or_default(),
            serde_json::to_string(&self.p.references).unwrap_or_default(),
            self.sel_comp,
            pre.map(|g| g.len() as i64).unwrap_or(-1),
        );
        if key == self.geo_key {
            return;
        }
        let first = self.geo_key.is_empty();
        self.geo_key = key;
        let m = scenes::model(&self.p, Some(self.sel_comp), pre);
        self.geo_stats = m.stats;
        self.geo_warn = m.warnings;
        self.geo_view.set_scene(m.scene, first);
    }

    /// Load the result frame under the slider and rebuild its scene when needed.
    pub fn sync_result_scene(&mut self) {
        if self.files.is_empty() {
            self.frame = None;
            self.frame_key = None;
            return;
        }
        self.frame_pos = self.frame_pos.min(self.files.len() - 1);
        let (idx, path) = self.files[self.frame_pos].clone();
        let want_wake = self.show_particles || self.show_wake_panels;
        if self.frame_key != Some((idx, want_wake)) {
            self.frame_key = Some((idx, want_wake));
            match results::read_frame(&path, idx, want_wake) {
                Ok(f) => {
                    self.frame = Some(Arc::new(f));
                    self.frame_error = None;
                }
                Err(e) => {
                    self.frame = None;
                    self.frame_error = Some(e);
                }
            }
            self.res_key = None;
        }
        let opts = self.frame_opts();
        if self.res_key != Some((idx, opts)) {
            self.res_key = Some((idx, opts));
            if let Some(f) = &self.frame {
                let (scene, scale) = scenes::frame(f, &self.geo, opts);
                self.res_view.set_scene(scene, false);
                self.res_scale = scale;
            }
        }
    }

    pub fn advance_playback(&mut self, ctx: &egui::Context) {
        if !self.playing || self.files.len() < 2 {
            return;
        }
        if self.last_play.elapsed() >= Duration::from_millis(80) {
            self.last_play = Instant::now();
            self.frame_pos = (self.frame_pos + 1) % self.files.len();
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    pub fn start_check(&mut self) {
        self.check.clear();
        self.checking = true;
        self.check_rx = Some(runner::check(self.p.runner.clone(), self.wake.clone()));
    }

    // ------------------------------------------------------------------
    // window frame
    // ------------------------------------------------------------------

    /// The ribbon: a strip of tabs on the title colour, and under it the
    /// selected tab's buttons in captioned groups.
    fn ribbon(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        use egui::{Align2, CornerRadius, FontId, Sense, Vec2};
        let t = theme::th();
        egui::Panel::top("ribbon_tabs").exact_size(30.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(t.title_bar)).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(8.0);
                let mark_size = self.logo.as_ref().map(|logo| logo.resolution_vec2() * (20.0 / logo.resolution_vec2().y));
                let slot = mark_size.map_or(26.0, |s| s.x + 8.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(slot, 30.0), Sense::hover());
                if let (Some(logo), Some(size)) = (&self.logo, mark_size) {
                    let at = egui::Rect::from_center_size(r.center(), size);
                    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                    ui.painter().image(logo.id(), at, uv, egui::Color32::WHITE);
                } else if theme::has_icons() {
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon::AIRPLANE, theme::icon_font(16.0), t.title_text);
                }
                let top = CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
                for (tab, name) in RIBBON_TABS {
                    let w = ui.painter().layout_no_wrap(name.to_owned(), FontId::proportional(13.5), t.text).size().x + 26.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                    let active = self.ribbon_tab == tab;
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, name));
                    if active {
                        ui.painter().rect_filled(rect.with_min_y(rect.min.y + 3.0), top, t.panel);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect.with_min_y(rect.min.y + 3.0), top, t.title_text.gamma_multiply(0.14));
                    }
                    ui.painter().text(rect.center() + Vec2::new(0.0, 1.0), Align2::CENTER_CENTER, name, FontId::proportional(13.5), if active { t.accent } else { t.title_text });
                    if resp.clicked() {
                        self.ribbon_tab = tab;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(12.0);
                    let faint = t.title_text.gamma_multiply(0.85);
                    let mark = if self.dirty() { " *" } else { "" };
                    // the layout runs right to left, so the folder is added first
                    let mut title = "Dustbench".to_owned();
                    if let Some(path) = &self.p.path {
                        let place = egui::RichText::new(widgets::short_path(path, 48)).color(t.title_text.gamma_multiply(0.55)).size(12.5);
                        if ui.add(egui::Label::new(place).sense(Sense::click())).on_hover_text("Open the project folder").clicked() {
                            acts.push(Act::Folder);
                        }
                        ui.add_space(14.0);
                        title = format!("Dustbench  –  {}{mark}", self.p.name);
                    }
                    ui.label(egui::RichText::new(title).color(faint).size(12.5))
                        .on_hover_text(if self.dirty() { "Unsaved changes (saved automatically in a moment)" } else { "A workbench for the DUST aerodynamic solver" });
                });
            });
        });

        let frame = egui::Frame::new().fill(t.panel).inner_margin(egui::Margin { left: 8, right: 8, top: 3, bottom: 2 });
        egui::Panel::top("ribbon_body").exact_size(90.0).resizable(false).show_separator_line(false).frame(frame).show(ui, |ui| {
            let running = self.running();
            let idle = !running;
            let has_results = !self.files.is_empty();
            let has_sweep = !self.st.rows.is_empty();
            let coupled = self.p.coupling.enabled;
            let dark = theme::is_dark();
            let tab = self.ribbon_tab;
            let acts = std::cell::RefCell::new(acts);
            egui::ScrollArea::horizontal().id_salt("ribbon_scroll").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let b = |ui: &mut egui::Ui, glyph: &str, label: &str, tip: &str, enabled: bool, act: Act| {
                        if theme::ribbon_button(ui, glyph, label, tip, enabled, false) {
                            acts.borrow_mut().push(act);
                        }
                    };
                    let run = |ui: &mut egui::Ui| {
                        if theme::ribbon_button(ui, icon::PLAY, "Run\nAll", "Preprocessor, solver and post-processor, one after another (F5)", idle, true) {
                            acts.borrow_mut().push(Act::Run(ALL_STAGES));
                        }
                    };
                    match tab {
                        RibbonTab::Home => {
                            theme::ribbon_group(ui, "Project", |ui| {
                                b(ui, icon::NEW, "New", "Start from a template", idle, Act::NewDialog);
                                b(ui, icon::OPEN, "Open", "Open a project folder, or import an existing DUST case (Ctrl+O)", idle, Act::Open);
                                b(ui, icon::SAVE, "Save", "Save the project (Ctrl+S). It is also saved automatically.", true, Act::Save);
                                b(ui, icon::EXPORT, "Write\nInputs", "Write dust_pre.in, dust.in, dust_post.in, References.in and the geometry files", idle, Act::WriteInputs);
                            });
                            theme::ribbon_group(ui, "Solve", |ui| {
                                run(ui);
                                b(ui, icon::STOP, "Stop", "Stop the running program", running, Act::Stop);
                            });
                            theme::ribbon_group(ui, "Review", |ui| {
                                b(ui, icon::CHART, "Loads", "Forces, moments and coefficients of the last run", has_results, Act::Results(ResTab::Loads));
                                b(ui, icon::VIEW3D, "Flow", "Surface pressure and wake in 3D, with playback", has_results, Act::Results(ResTab::Flow));
                                b(ui, icon::FLUTTER, "Dynamics", "Motion of the coupled body: frequency, damping, stability", coupled, Act::Results(ResTab::Dynamics));
                                b(ui, icon::SWEEP, "Polars", "Lift curve, drag polar and static stability from a sweep", true, Act::Study(0));
                            });
                            theme::ribbon_group(ui, "Get started", |ui| {
                                b(ui, icon::BOOK, "Guide", "User guide and theory (F1)", true, Act::Guide(""));
                                b(ui, icon::DOWNLOAD, "Set Up\nDUST", "Install WSL, DUST and, for coupled runs, preCICE and MBDyn. Every step asks first.", true, Act::Dependencies);
                            });
                        }
                        RibbonTab::Model => {
                            theme::ribbon_group(ui, "Case", |ui| {
                                b(ui, icon::FOLDER, "Project", "Folder, how DUST is run, checks", true, Act::Go(Page::Project));
                                b(ui, icon::WING, "Geometry", "Components, sections and the mesh preview", true, Act::Go(Page::Geometry));
                                b(ui, icon::FRAMES, "Reference\nFrames", "Position, attitude and motion of each frame", true, Act::Go(Page::Frames));
                                b(ui, icon::SETTINGS, "Solver\nSettings", "Time, free stream, wake and models", true, Act::Go(Page::Solver));
                            });
                            theme::ribbon_group(ui, "Structure", |ui| {
                                b(ui, icon::CONNECT, "Coupling", "Couple the case to MBDyn through preCICE", true, Act::Go(Page::Coupling));
                            });
                            theme::ribbon_group(ui, "Post-processing", |ui| {
                                b(ui, icon::POST, "Analyses", "What dust_post computes: loads, sections, probes, flow fields", true, Act::Go(Page::Post));
                            });
                            theme::ribbon_group(ui, "Data", |ui| {
                                b(ui, icon::VALIDATE, "Check\nModel", "List what the program can see is missing or inconsistent", true, Act::Go(Page::Project));
                                b(ui, icon::EXPORT, "Write\nInputs", "Write the DUST input files without running", idle, Act::WriteInputs);
                            });
                        }
                        RibbonTab::Analysis => {
                            theme::ribbon_group(ui, "Run", |ui| {
                                run(ui);
                                b(ui, icon::LAYERS, "Pre-\nprocessor", "dust_pre: build the geometry file", idle, Act::Run(&[Stage::Pre]));
                                b(ui, icon::AIRPLANE, "Solver", "dust: the time-marching solution", idle, Act::Run(&[Stage::Solver]));
                                b(ui, icon::POST, "Post-\nprocessor", "dust_post: the analyses", idle, Act::Run(&[Stage::Post]));
                                b(ui, icon::STOP, "Stop", "Stop the running program", running, Act::Stop);
                            });
                            theme::ribbon_group(ui, "Monitor", |ui| {
                                b(ui, icon::DIAGNOSTIC, "Live\nView", "Log, progress, load history, convergence and the flow while it runs", true, Act::Go(Page::Run));
                            });
                            theme::ribbon_group(ui, "Sweeps", |ui| {
                                b(ui, icon::SWEEP, "Sweep\nSet-up", "Ranges of angle of attack, sideslip and speed", true, Act::Go(Page::Study));
                                b(ui, icon::PLAY, "Run\nSweep", "Run every point of the sweep, one after another", idle, Act::RunSweep);
                            });
                        }
                        RibbonTab::Results => {
                            theme::ribbon_group(ui, "Last run", |ui| {
                                b(ui, icon::CHART, "Loads", "Forces, moments and coefficients", true, Act::Results(ResTab::Loads));
                                b(ui, icon::VIEW3D, "Surface\n& Wake", "The flow in 3D, with playback", true, Act::Results(ResTab::Flow));
                                b(ui, icon::FLUTTER, "Dynamics", "Body motion, frequency, damping and stability", coupled, Act::Results(ResTab::Dynamics));
                                b(ui, icon::TABLE, "Post\nFiles", "Tables written by the post-processor, plotted", true, Act::Results(ResTab::Files));
                            });
                            theme::ribbon_group(ui, "Polars and static stability", |ui| {
                                b(ui, icon::CHECKLIST, "Summary", "Slopes, neutral point, static margin and verdicts", has_sweep, Act::Study(0));
                                b(ui, icon::CHART, "Lift &\nMoment", "CL and Cm against angle of attack", has_sweep, Act::Study(1));
                                b(ui, icon::ENVELOPE, "Drag\nPolar", "CD against CL, and lift over drag", has_sweep, Act::Study(2));
                                b(ui, icon::ROTATE, "Sideslip", "Side force, yawing and rolling moment against sideslip", has_sweep, Act::Study(3));
                                b(ui, icon::TARGET, "Speed", "Coefficients against speed", has_sweep, Act::Study(4));
                                b(ui, icon::WING, "Span\nLoading", "Lift along the span", has_sweep, Act::Study(5));
                                b(ui, icon::TABLE, "Table", "Every point of the sweep", has_sweep, Act::Study(6));
                            });
                            theme::ribbon_group(ui, "Files", |ui| {
                                b(ui, icon::FOLDER, "Open\nFolder", "Show the project folder in Explorer", self.p.path.is_some(), Act::Folder);
                            });
                        }
                        RibbonTab::View => {
                            theme::ribbon_group(ui, "Appearance", |ui| {
                                b(ui, icon::THEME, if dark { "Light\nTheme" } else { "Dark\nTheme" }, "Switch between the dark and the light palette", true, Act::ToggleTheme);
                            });
                            theme::ribbon_group(ui, "Go to", |ui| {
                                b(ui, icon::WING, "Mesh\nPreview", "The model in 3D", true, Act::Go(Page::Geometry));
                                b(ui, icon::DIAGNOSTIC, "Live\nView", "The run page", true, Act::Go(Page::Run));
                                b(ui, icon::VIEW3D, "Results\nin 3D", "Surface and wake of the last run", true, Act::Results(ResTab::Flow));
                            });
                        }
                        RibbonTab::Learn => {
                            theme::ribbon_group(ui, "User guide", |ui| {
                                b(ui, icon::BOOK, "Guide", "From the beginning (F1)", true, Act::Guide(""));
                                b(ui, icon::LEARN, "First\nRun", "A first case, step by step", true, Act::Guide("first run"));
                                b(ui, icon::CHECKLIST, "Workflows", "Single run, sweep, coupled run", true, Act::Guide("workflows"));
                                b(ui, icon::CODE, "Theory", "Panels, wake, loads, stability, coupling", true, Act::Guide("theory"));
                                b(ui, icon::HELP, "Trouble-\nshooting", "When something does not work", true, Act::Guide("troubleshooting"));
                                b(ui, icon::GLOBE, "Online", "The same guide on the project's website", crate::update::guide_url().is_some(), Act::OnlineGuide);
                            });
                            theme::ribbon_group(ui, "Program", |ui| {
                                b(ui, icon::DOWNLOAD, "Check for\nUpdates", "Look for a newer release on GitHub", !self.upd.busy(), Act::CheckUpdates);
                                b(ui, icon::DOWNLOAD, "Set Up\nDUST", "Install WSL, DUST, preCICE and MBDyn. Every step asks first.", true, Act::Dependencies);
                            });
                        }
                    }
                });
            });
        });
        egui::Panel::top("ribbon_edge").exact_size(1.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(t.border)).show(ui, |_| {});
    }

    /// The workflow list: every page in working order.
    fn workflow(&mut self, ui: &mut egui::Ui) {
        theme::panel_title(ui, icon::LAYERS, "Workflow");
        ui.add_space(2.0);
        for (group, page, glyph, title, hint) in PAGES {
            if !group.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(group.to_uppercase()).color(theme::th().muted).size(10.5));
            }
            if theme::nav_row(ui, glyph, title, self.page == page).on_hover_text(hint).clicked() {
                self.page = page;
            }
        }
        ui.add_space(10.0);
        ui.separator();
        let problems = dustio::validate(&self.p);
        if problems.is_empty() {
            theme::status(ui, Status::Good, "Inputs look complete");
        } else {
            let r = ui.horizontal(|ui| theme::status(ui, Status::Warn, &format!("{} to check", problems.len()))).response;
            r.on_hover_text(problems.join("\n"));
        }
        if let Some(job) = &self.job {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{} running", job.stage.label()));
            });
            if let Some((it, n, _)) = self.step {
                ui.add(egui::ProgressBar::new(it as f32 / n.max(1) as f32).desired_width(ui.available_width()).text(format!("step {it} / {n}")));
            }
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        use egui::{Color32, RichText};
        let t = theme::th();
        // the bar is dark in both palettes, so its marks use fixed bright colours
        let (amber, green, red) = (Color32::from_rgb(0xff, 0xc1, 0x4d), Color32::from_rgb(0x3d, 0xd6, 0x8c), Color32::from_rgb(0xff, 0x8a, 0x80));
        let frame = egui::Frame::new().fill(t.title_bar).inner_margin(egui::Margin::symmetric(10, 3));
        egui::Panel::bottom("status").exact_size(26.0).resizable(false).show_separator_line(false).frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let c = t.title_text;
                if self.running() {
                    ui.add(egui::Spinner::new().size(14.0).color(c));
                }
                let (kind, text) = self.status.clone();
                let (mark, colour) = match kind {
                    Status::Good => ("✔", green),
                    Status::Warn => ("⚠", amber),
                    Status::Bad => ("✖", red),
                    Status::Info => ("ℹ", c.gamma_multiply(0.7)),
                };
                ui.label(RichText::new(mark).color(colour).size(12.5));
                // the right-hand items are laid out first; the message takes what is left
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let bar = |ui: &mut egui::Ui| {
                        ui.label(RichText::new("|").color(c.gamma_multiply(0.4)));
                    };
                    let (mode, hint, colour) = match self.p.runner.mode {
                        RunMode::Wsl => ("DUST in WSL", "How DUST is run. Change on the Project page.", c.gamma_multiply(0.8)),
                        RunMode::Native => ("Native DUST", "How DUST is run. Change on the Project page.", c.gamma_multiply(0.8)),
                        RunMode::Demo => ("DEMO: synthetic data, not DUST results", "The demo writes made-up numbers so the program can be tried without DUST. Change on the Project page.", amber),
                    };
                    if ui.add(egui::Label::new(RichText::new(mode).color(colour).size(12.0)).sense(egui::Sense::click())).on_hover_text(hint).clicked() {
                        acts.push(Act::Go(Page::Project));
                    }
                    bar(ui);
                    ui.label(RichText::new("SI units").color(c.gamma_multiply(0.8)).size(12.0));
                    if let crate::update::State::Available(r) = &self.upd.state {
                        bar(ui);
                        let text = RichText::new(format!("Update {} available", r.version)).color(amber).size(12.0);
                        if ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_text("See Program and updates on the Project page").clicked() {
                            acts.push(Act::Go(Page::Project));
                        }
                    }
                    if !self.files.is_empty() {
                        bar(ui);
                        ui.label(RichText::new(widgets::plural(self.files.len(), "result file", "result files")).color(c.gamma_multiply(0.8)).size(12.0));
                    }
                    if let (true, Some((it, n, _))) = (self.running(), self.step) {
                        bar(ui);
                        ui.add(egui::ProgressBar::new(it as f32 / n.max(1) as f32).desired_width(180.0).desired_height(10.0));
                        ui.label(RichText::new(format!("step {it} / {n}")).color(c.gamma_multiply(0.8)).size(12.0));
                    }
                    ui.add_space(8.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&text).color(c).size(12.5)).truncate()).on_hover_text(&text);
                    });
                });
            });
        });
    }

    fn shortcuts(&mut self, ctx: &egui::Context, acts: &mut Vec<Act>) {
        use egui::{Key, Modifiers};
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::F5) {
                acts.push(Act::Run(ALL_STAGES));
            }
            if i.consume_key(Modifiers::NONE, Key::F1) {
                acts.push(Act::Guide(""));
            }
            if i.consume_key(Modifiers::CTRL, Key::S) {
                acts.push(Act::Save);
            }
            if i.consume_key(Modifiers::CTRL, Key::O) {
                acts.push(Act::Open);
            }
        });
    }

    fn perform(&mut self, act: Act, ctx: &egui::Context) {
        let busy = self.running();
        match act {
            Act::NewDialog if !busy => self.show_new = true,
            Act::Open if !busy => {
                self.pick_folder();
            }
            Act::Save => {
                self.save();
            }
            Act::WriteInputs if !busy => {
                self.write_inputs();
            }
            Act::Run(stages) if !busy => {
                self.page = Page::Run;
                self.request_run(stages.to_vec());
            }
            Act::Stop => self.stop(),
            Act::Go(page) => self.page = page,
            Act::Results(tab) => {
                self.page = Page::Results;
                self.res_tab = tab;
            }
            Act::Study(tab) => {
                self.page = Page::Study;
                self.st.tab = tab;
            }
            Act::RunSweep if !busy => {
                self.page = Page::Study;
                self.start_study();
            }
            Act::Guide(words) => self.show_view(&format!("guide:{words}"), ctx),
            Act::OnlineGuide => {
                if let Some(url) = crate::update::guide_url() {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
            }
            Act::ToggleTheme => {
                self.settings.dark = !self.settings.dark;
                self.settings.save();
                theme::set_dark(ctx, self.settings.dark);
                // colours are baked into the 3D scenes: build them again
                self.geo_key.clear();
                self.res_key = None;
                self.live_opts = None;
            }
            Act::Dependencies => match crate::update::open_deps_setup() {
                Ok(()) => self.say(Status::Info, "The set-up opened in its own window. It asks before each download."),
                Err(e) => self.say(Status::Bad, e),
            },
            Act::CheckUpdates => {
                self.upd.check(self.wake.clone(), false);
                self.page = Page::Project;
            }
            Act::Folder => {
                if let Some(path) = &self.p.path {
                    widgets::open_folder(path);
                }
            }
            // asked for while a program runs: ignored, the buttons are greyed out then
            Act::NewDialog | Act::Open | Act::WriteInputs | Act::Run(_) | Act::RunSweep => {}
        }
    }

    fn new_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_new {
            return;
        }
        let t = theme::th();
        let mut open = true;
        let mut chosen: Option<(fn() -> Project, &str)> = None;
        egui::Window::new("New project").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label("Start from a template. Every value can be changed afterwards. Files already on disk are not touched.");
            ui.add_space(6.0);
            for (name, hint, make) in TEMPLATES {
                egui::Frame::new().fill(t.panel_alt).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(5.0).inner_margin(10.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if theme::has_icons() {
                            ui.label(egui::RichText::new(icon::AIRPLANE).font(theme::icon_font(24.0)).color(t.accent));
                        }
                        ui.vertical(|ui| {
                            ui.set_width(380.0);
                            ui.label(egui::RichText::new(*name).font(theme::bold(14.0)));
                            ui.label(egui::RichText::new(*hint).color(t.muted).size(12.5));
                        });
                        if ui.button("Create").clicked() {
                            chosen = Some((*make, *name));
                        }
                    });
                });
                ui.add_space(4.0);
            }
        });
        self.show_new = open;
        if let Some((make, name)) = chosen {
            self.show_new = false;
            self.new_from(make, name);
            self.page = Page::Project;
        }
    }


    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(stages) = self.confirm.clone() else { return };
        let n = dustio::result_files(&self.p).len();
        let mut choice = None;
        egui::Window::new("Replace existing results?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!("This case already has {} from an earlier run.", widgets::plural(n, "result file", "result files")));
                ui.label("Starting the solver deletes them first, so old and new results cannot mix. This cannot be undone.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("Delete {} and run", widgets::plural(n, "old result", "old results"))).clicked() {
                        choice = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(false);
                    }
                });
            });
        match choice {
            Some(true) => {
                self.confirm = None;
                match self.delete_results() {
                    Ok(_) => self.begin(stages),
                    Err(e) => self.say(Status::Bad, e),
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }
}

impl App {
    /// `--show <view>[,<view>...]`: open on a view, for shortcuts that go straight
    /// to one place and for scripted checks. Views: `page:<name>`, `results:<tab>`,
    /// `ribbon:<tab>`, `study:<tab number>`, `guide:<words in a heading>`,
    /// `dynamics`, `new` (the New-project dialog), `theme:light|dark` (this run only).
    pub fn show_view(&mut self, spec: &str, ctx: &egui::Context) {
        let (what, arg) = spec.split_once(':').unwrap_or((spec, ""));
        let arg_l = arg.to_lowercase();
        match what {
            "page" => {
                if let Some(page) = PAGES.iter().find(|p| p.3.to_lowercase().starts_with(&arg_l) || format!("{:?}", p.1).to_lowercase() == arg_l) {
                    self.page = page.1;
                }
            }
            "results" => {
                self.page = Page::Results;
                self.res_tab = match arg_l.as_str() {
                    "flow" => ResTab::Flow,
                    "dynamics" => ResTab::Dynamics,
                    "files" => ResTab::Files,
                    _ => ResTab::Loads,
                };
                if self.res_tab == ResTab::Files {
                    self.refresh_post_files();
                }
            }
            "ribbon" => {
                if let Some(tab) = RIBBON_TABS.iter().find(|t| t.1.to_lowercase() == arg_l) {
                    self.ribbon_tab = tab.0;
                }
            }
            "dynamics" => {
                self.page = Page::Results;
                self.res_tab = ResTab::Dynamics;
            }
            "study" => {
                self.page = Page::Study;
                self.st.tab = arg.parse().unwrap_or(0);
            }
            "guide" => {
                self.page = Page::Guide;
                self.st.guide_jump = crate::page_study::GUIDE.lines().position(|l| l.starts_with('#') && l.to_lowercase().contains(&arg_l));
            }
            "new" => self.show_new = true,
            "theme" => theme::set_dark(ctx, arg_l != "light"),
            _ => {}
        }
    }

    /// The `--shot` picture: wait until nothing is running and the layout has
    /// settled, ask the window for its pixels, save them, close.
    fn shot_step(&mut self, ctx: &egui::Context) {
        let busy = self.running() || self.st.run.is_some();
        let Some(s) = &mut self.shot else { return };
        ctx.request_repaint();
        if s.done.load(std::sync::atomic::Ordering::Relaxed) {
            self.shot = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if busy {
            s.wait = 40;
        } else if s.wait > 0 {
            s.wait -= 1;
        } else if !s.asked {
            s.asked = true;
            let (file, done) = (s.file.clone(), s.done.clone());
            ctx.request_screenshot(move |image| {
                if let Err(e) = save_png(&file, &image) {
                    eprintln!("could not save {}: {e}", file.display());
                }
                done.store(true, std::sync::atomic::Ordering::Relaxed);
            });
        }
    }
}

fn save_png(file: &std::path::Path, image: &egui::ColorImage) -> Result<(), String> {
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let out = std::io::BufWriter::new(std::fs::File::create(file).map_err(|e| e.to_string())?);
    let mut enc = png::Encoder::new(out, image.size()[0] as u32, image.size()[1] as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = image.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&rgb).map_err(|e| e.to_string())
}

impl eframe::App for App {
    /// Runs before every frame, and also while the window is minimised or
    /// hidden, when nothing is drawn. The hand-over from one stage to the next
    /// and from one sweep run to the next happens here and not in `ui`, so a
    /// run carries on to its end with the window out of sight.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    /// A `--shot` run takes no notice of the mouse, so a pointer that happens to
    /// rest over the window leaves no hover marks in the picture.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.shot.is_some() {
            raw_input.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. }));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.shot_step(&ctx);
        let mut acts = Vec::new();
        self.shortcuts(&ctx, &mut acts);
        self.ribbon(ui, &mut acts);
        self.status_bar(ui, &mut acts);
        let t = theme::th();
        let side = egui::Frame::new().fill(t.panel).inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 6 });
        egui::Panel::left("workflow").exact_size(214.0).resizable(false).frame(side).show(ui, |ui| self.workflow(ui));
        egui::CentralPanel::default().show(ui, |ui| match self.page {
            Page::Project => self.page_project(ui),
            Page::Geometry => self.page_geometry(ui),
            Page::Frames => self.page_frames(ui),
            Page::Solver => self.page_solver(ui),
            Page::Coupling => self.page_coupling(ui),
            Page::Run => self.page_run(ui),
            Page::Post => self.page_post(ui),
            Page::Results => self.page_results(ui),
            Page::Study => self.page_study(ui),
            Page::Guide => self.page_guide(ui),
        });
        self.new_dialog(&ctx);
        self.dialogs(&ctx);
        for act in acts {
            self.perform(act, &ctx);
        }
    }
}
