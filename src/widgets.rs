//! Small building blocks shared by the pages: number fields, labelled rows,
//! line plots and copyable command boxes.

use crate::theme;
use eframe::egui::{self, Color32, Ui};
use egui_plot::{Corner, HLine, Legend, Line, Plot, PlotPoints, VLine};
use std::path::Path;

/// Number field: drag to change, click to type. Step follows the value's size.
pub fn real(ui: &mut Ui, v: &mut f64) -> egui::Response {
    let speed = (v.abs() * 0.01).max(1e-4);
    ui.add(egui::DragValue::new(v).speed(speed).min_decimals(0).max_decimals(9))
}

pub fn real_unit(ui: &mut Ui, v: &mut f64, unit: &str) -> egui::Response {
    let speed = (v.abs() * 0.01).max(1e-4);
    ui.add(egui::DragValue::new(v).speed(speed).min_decimals(0).max_decimals(9).suffix(format!(" {unit}")))
}

pub fn count(ui: &mut Ui, v: &mut usize, min: usize, max: usize) -> egui::Response {
    ui.add(egui::DragValue::new(v).speed(0.1).range(min..=max))
}

pub fn vec3(ui: &mut Ui, v: &mut [f64; 3]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        for x in v.iter_mut() {
            changed |= real(ui, x).changed();
        }
    });
    changed
}

/// Drop-down over fixed text options. Returns true when the value changed.
pub fn combo(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, current: &mut String, options: &[&str]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(current.clone()).show_ui(ui, |ui| {
        for o in options {
            if ui.selectable_label(current.as_str() == *o, *o).clicked() && current.as_str() != *o {
                *current = o.to_string();
                changed = true;
            }
        }
    });
    changed
}

/// Drop-down over owned options (frame tags, component names).
pub fn combo_owned(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, current: &mut String, options: &[String]) -> bool {
    let refs: Vec<&str> = options.iter().map(String::as_str).collect();
    combo(ui, id, current, &refs)
}

/// One row of a two-column form grid: label (with hover help), then the field.
pub fn row(ui: &mut Ui, label: &str, help: &str, field: impl FnOnce(&mut Ui)) {
    let l = ui.label(label);
    if !help.is_empty() {
        l.on_hover_text(help);
    }
    field(ui);
    ui.end_row();
}

pub fn form(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, rows: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing([14.0, 7.0]).min_col_width(150.0).show(ui, rows);
}

/// A command the user is meant to run elsewhere: monospace, with a copy button.
pub fn command(ui: &mut Ui, text: &str) {
    egui::Frame::new().fill(theme::th().plane).corner_radius(4.0).inner_margin(8.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.small_button("Copy").clicked() {
                ui.ctx().copy_text(text.to_string());
            }
            ui.add(egui::Label::new(egui::RichText::new(text).monospace()).selectable(true));
        });
    });
}

/// Read-only monospace text that fills the available space (input-file previews).
pub fn preview(ui: &mut Ui, id: &str, text: &str) {
    egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
        ui.add(egui::Label::new(egui::RichText::new(text).monospace()).selectable(true).extend());
    });
}

pub fn open_folder(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

pub struct Series {
    pub name: String,
    pub color: Color32,
    pub points: Vec<[f64; 2]>,
}

impl Series {
    pub fn new(name: &str, k: usize, points: Vec<[f64; 2]>) -> Self {
        Series { name: name.to_string(), color: theme::series(k), points }
    }
}

pub struct PlotOpts<'a> {
    pub height: f32,
    pub x_label: &'a str,
    pub y_label: &'a str,
    /// Values are log10 already; label the axis as powers of ten.
    pub log_y: bool,
    pub mark_x: Option<f64>,
    pub zero_line: bool,
}

impl Default for PlotOpts<'_> {
    fn default() -> Self {
        PlotOpts { height: 190.0, x_label: "time [s]", y_label: "", log_y: false, mark_x: None, zero_line: false }
    }
}

/// Line chart: one y axis, 2 px lines, legend only for two or more series,
/// hover shows the nearest value.
pub fn plot(ui: &mut Ui, id: &str, series: &[Series], o: PlotOpts<'_>) {
    let mut plot = Plot::new(id)
        .height(o.height)
        .x_axis_label(o.x_label)
        .y_axis_label(o.y_label)
        .y_axis_min_width(52.0)
        .allow_scroll(false)
        .set_margin_fraction(egui::vec2(0.03, 0.12));
    if series.len() >= 2 {
        plot = plot.legend(Legend::default().position(Corner::RightTop));
    }
    if o.log_y {
        plot = plot.y_axis_formatter(|mark, _| {
            if (mark.value - mark.value.round()).abs() < 1e-6 {
                format!("1e{}", mark.value.round() as i64)
            } else {
                String::new()
            }
        });
    }
    plot.show(ui, |plot_ui| {
        if o.zero_line {
            plot_ui.hline(HLine::new("", 0.0).color(theme::th().axis).width(1.0));
        }
        if let Some(x) = o.mark_x {
            plot_ui.vline(VLine::new("", x).color(theme::th().text).width(1.5).style(egui_plot::LineStyle::dashed_dense()));
        }
        for s in series {
            plot_ui.line(Line::new(s.name.clone(), PlotPoints::new(s.points.clone())).color(s.color).width(2.0));
        }
    });
}

pub fn empty_plot(ui: &mut Ui, height: f32, text: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    ui.painter().rect_filled(rect, 4.0, theme::th().plane);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), theme::th().muted);
}

/// Shorten a path for display, keeping its end.
pub fn short_path(path: &Path, max: usize) -> String {
    let s = path.display().to_string();
    let n = s.chars().count();
    if n <= max {
        s
    } else {
        format!("…{}", s.chars().skip(n - max + 1).collect::<String>())
    }
}
