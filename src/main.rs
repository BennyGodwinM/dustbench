//! Dustbench: a Windows workbench for the DUST aerodynamic solver
//! (https://www.dust.polimi.it). Builds the input files, runs
//! dust_pre / dust / dust_post (alone, in sweeps, or coupled to MBDyn),
//! and shows what they produce.

// no console window behind the GUI in release builds
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod coupling;
mod demo;
mod dustio;
mod mesher;
mod model;
mod monitor;
mod page_coupling;
mod page_model;
mod page_run;
mod page_study;
mod results;
mod runner;
mod scenes;
mod schema;
mod study;
mod theme;
mod update;
mod view3d;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // dustbench <folder>                 open that project folder
    // dustbench --demo <folder>          create the wing template there in demo mode, and open it
    // dustbench --demo-coupled <folder>  the same with the MBDyn-coupled pitch-heave template
    // dustbench --demo-rotor <folder>    the same with the hovering-rotor template
    // dustbench --version
    // ... --then run | sweep             start a full run or the sweep at once
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("Dustbench {}", update::VERSION);
        return Ok(());
    }
    // ... --show <view>[,<view>...]   open on a view: page:<name> | results:<tab> | ribbon:<tab> | study:<n> | guide:<heading> | new | theme:light
    let mut take = |flag: &str| -> Option<String> {
        let i = args.iter().position(|a| a == flag)?;
        let value = if i + 1 < args.len() { Some(args.remove(i + 1)) } else { None };
        args.remove(i);
        value
    };
    let then = take("--then");
    let show = take("--show");
    // ... --shot <file.png>   save a picture of the window once it has settled, then close
    let shot = take("--shot");
    let open = match args.as_slice() {
        [flag, folder] if matches!(flag.as_str(), "--demo" | "--demo-coupled" | "--demo-rotor") => {
            let folder = std::path::PathBuf::from(folder);
            if !model::Project::exists_in(&folder) {
                let mut p = match flag.as_str() {
                    "--demo" => model::template_wing(),
                    "--demo-rotor" => model::template_rotor(),
                    _ => model::template_aeroelastic(),
                };
                p.runner.mode = model::RunMode::Demo;
                p.path = Some(folder.clone());
                if let Err(e) = p.save() {
                    eprintln!("{e}");
                }
            }
            Some(folder)
        }
        [folder] => Some(std::path::PathBuf::from(folder)),
        _ => None,
    }
    .filter(|p| p.is_dir());
    let mut viewport = egui::ViewportBuilder::default().with_title("Dustbench").with_inner_size([1480.0, 900.0]).with_min_inner_size([1000.0, 640.0]);
    if let Some((rgba, width, height)) = theme::decode_png(include_bytes!("../assets/icon-256.png")) {
        viewport = viewport.with_icon(egui::IconData { rgba, width, height });
    }
    if shot.is_some() {
        // a picture run should not take the keyboard from whatever is in use
        viewport = viewport.with_inner_size([1400.0, 860.0]).with_active(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native("Dustbench", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, open, then, show, shot)))))
}
