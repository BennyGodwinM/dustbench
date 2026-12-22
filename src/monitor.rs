//! Watches the solver's output folder on a background thread: every new
//! result file is read and turned into a load sample, so the GUI can draw
//! load histories and convergence while DUST is still running.

use crate::dustio;
use crate::model::Project;
use crate::results::{self, Frame, GeoComp, LoadSample};
use crate::runner::Wake;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

pub enum Msg {
    Geo(Arc<Vec<GeoComp>>),
    Sample(LoadSample),
    /// The newest result, read with its wake, for the live 3D view.
    Frame(Arc<Frame>),
    Note(String),
    /// One pass over the folder is complete (`once` monitors end here).
    Scanned(usize),
}

pub struct Monitor {
    rx: Receiver<Msg>,
    stop: Arc<AtomicBool>,
    /// Read the newest result with its wake and send it as `Msg::Frame`.
    pub live: Arc<AtomicBool>,
}

/// Geometry belonging to the results: the solver's own copy, else the preprocessor's.
pub fn geo_candidates(p: &Project) -> Vec<PathBuf> {
    let base = p.abs(&p.basename());
    let stem = base.file_name().unwrap_or_default().to_string_lossy().to_string();
    vec![base.with_file_name(format!("{stem}_geo.h5")), p.abs(&p.pre_output)]
}

impl Monitor {
    /// `once`: read what is there and stop. Otherwise keep watching until dropped.
    pub fn start(p: &Project, wake: Wake, once: bool, live: bool) -> Monitor {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let live = Arc::new(AtomicBool::new(live));
        let (project, stop2, live2) = (p.clone(), stop.clone(), live.clone());
        std::thread::spawn(move || {
            let p = project;
            let moment_point = p.refvals.moment_point;
            let mut geo: Arc<Vec<GeoComp>> = Arc::new(vec![]);
            let mut geo_stamp: Option<(PathBuf, SystemTime)> = None;
            let mut done = BTreeSet::new();
            let mut tries: HashMap<usize, u32> = HashMap::new();
            loop {
                if stop2.load(Ordering::Relaxed) {
                    return;
                }
                // (re)load the geometry when its file appears or changes
                for path in geo_candidates(&p) {
                    let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) else { continue };
                    let stamp = (path.clone(), modified);
                    if geo_stamp.as_ref() != Some(&stamp) {
                        if let Ok(g) = results::read_geo(&path) {
                            geo = Arc::new(g);
                            geo_stamp = Some(stamp);
                            if tx.send(Msg::Geo(geo.clone())).is_err() {
                                return;
                            }
                        }
                    }
                    break;
                }
                let files = dustio::result_files(&p);
                let newest = files.last().map(|f| f.0);
                let mut sent = false;
                for (idx, path) in &files {
                    if done.contains(idx) {
                        continue;
                    }
                    if stop2.load(Ordering::Relaxed) {
                        return;
                    }
                    let with_wake = live2.load(Ordering::Relaxed) && Some(*idx) == newest;
                    match results::read_frame(path, *idx, with_wake) {
                        Ok(frame) => {
                            done.insert(*idx);
                            sent = true;
                            if tx.send(Msg::Sample(results::loads(&frame, &geo, moment_point))).is_err() {
                                return;
                            }
                            if with_wake {
                                let _ = tx.send(Msg::Frame(Arc::new(frame)));
                            }
                        }
                        Err(e) => {
                            // a file still being written fails to read: try again next round
                            let n = tries.entry(*idx).or_insert(0);
                            *n += 1;
                            if *n > 40 || once {
                                done.insert(*idx);
                                let _ = tx.send(Msg::Note(format!("Result {idx} could not be read: {e}")));
                                sent = true;
                            }
                        }
                    }
                }
                if sent {
                    wake();
                }
                if once {
                    let _ = tx.send(Msg::Scanned(done.len()));
                    wake();
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        Monitor { rx, stop, live }
    }

    pub fn poll(&self) -> Vec<Msg> {
        self.rx.try_iter().collect()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
