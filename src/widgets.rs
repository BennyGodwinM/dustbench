//! Small building blocks shared by the pages: number fields, labelled rows,
//! line plots and copyable command boxes.

use crate::theme;
use eframe::egui::{self, Color32, Ui};
use egui_plot::{AxisHints, GridInput, GridMark, HLine, Line, Plot, PlotPoints, VLine};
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
    /// Heading put on the legend's row; empty when the caller draws its own.
    pub title: &'a str,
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
        PlotOpts { title: "", height: 190.0, x_label: "time [s]", y_label: "", log_y: false, mark_x: None, zero_line: false }
    }
}

/// "1 component", "3 components".
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The largest of 1, 2, 5 × a power of ten that is not above `x`.
fn nice_step(x: f64) -> f64 {
    let unit = 10f64.powf(x.log10().floor());
    let m = x / unit;
    unit * if m >= 5.0 { 5.0 } else if m >= 2.0 { 2.0 } else { 1.0 }
}

/// y grid lines for a linear axis: at least three inside the visible range.
fn linear_marks(input: GridInput) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    let range = hi - lo;
    if !range.is_finite() || range <= 0.0 {
        return Vec::new();
    }
    let step = nice_step(range / 3.0);
    let (first, last) = ((lo / step).ceil() as i64, (hi / step).floor() as i64);
    (first..=last).map(|i| GridMark { value: i as f64 * step, step_size: step }).collect()
}

/// The smallest of 1, 2, 5 × a power of ten that is not below `x`.
fn nice_step_up(x: f64) -> f64 {
    let unit = 10f64.powf(x.log10().floor());
    let m = x / unit;
    unit * if m <= 1.0 { 1.0 } else if m <= 2.0 { 2.0 } else if m <= 5.0 { 5.0 } else { 10.0 }
}

/// Closest two grid lines may come before the plot stops drawing them [points].
const GRID_MIN: f32 = 8.0;
/// Room one x label needs [points].
const X_LABEL_ROOM: f64 = 50.0;

/// x grid lines: round values as close together as their labels allow, so a
/// sweep from -4 to 10 degrees is labelled at its points and not only at 0 and 10.
fn x_marks(input: GridInput) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    let per_point = input.base_step_size / GRID_MIN as f64;
    if !(hi - lo).is_finite() || hi <= lo || !per_point.is_finite() || per_point <= 0.0 {
        return Vec::new();
    }
    let step = nice_step_up(per_point * X_LABEL_ROOM);
    let (first, last) = ((lo / step).ceil() as i64, (hi / step).floor() as i64);
    (first..=last).map(|i| GridMark { value: i as f64 * step, step_size: step }).collect()
}

/// The same for an axis whose values are log10: round numbers (1, 2, 5 per
/// decade) rather than round exponents, so that a short range still has labels.
fn log_marks(input: GridInput) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    let range = hi - lo;
    if !range.is_finite() || range <= 0.0 {
        return Vec::new();
    }
    if !(0.6..3.0).contains(&range) {
        // many decades: whole exponents; hardly any: evenly spaced
        return linear_marks(input);
    }
    let mantissas: &[f64] = if range >= 1.3 { &[1.0, 2.0, 5.0] } else { &[1.0, 1.5, 2.0, 3.0, 5.0, 7.0] };
    let mut marks = Vec::new();
    for decade in lo.floor() as i64..=hi.ceil() as i64 {
        for m in mantissas {
            let value = decade as f64 + m.log10();
            if value >= lo && value <= hi {
                marks.push(GridMark { value, step_size: range / 3.0 });
            }
        }
    }
    marks
}

fn linear_label(mark: GridMark) -> String {
    let decimals = (-mark.step_size.log10().floor()).clamp(0.0, 12.0) as usize;
    let text = format!("{:.decimals$}", mark.value);
    // no "-0"
    if text.starts_with('-') && text.chars().all(|c| matches!(c, '-' | '0' | '.')) {
        text[1..].to_string()
    } else {
        text
    }
}

fn log_label(mark: GridMark) -> String {
    let mut exp = (mark.value + 1e-9).floor();
    let mut m = 10f64.powf(mark.value - exp);
    if m > 9.95 {
        (m, exp) = (1.0, exp + 1.0);
    }
    if (m - m.round()).abs() < 0.01 {
        format!("{:.0}e{}", m, exp as i64)
    } else {
        format!("{m:.1}e{}", exp as i64)
    }
}

/// Title and legend above a plot. A legend only for two or more series.
fn plot_header(ui: &mut Ui, title: &str, series: &[Series]) {
    let legend = series.len() >= 2;
    if title.is_empty() && !legend {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        if !title.is_empty() {
            ui.strong(title);
        }
        if !legend {
            return;
        }
        for s in series {
            // circle and name are one block, so they wrap together
            let name = ui.painter().layout_no_wrap(s.name.clone(), egui::FontId::proportional(13.0), theme::th().text);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(name.size().x + 14.0, name.size().y), egui::Sense::hover());
            ui.painter().circle_filled(egui::pos2(rect.left() + 4.0, rect.center().y), 4.0, s.color);
            ui.painter().galley(egui::pos2(rect.left() + 14.0, rect.top()), name, theme::th().text);
        }
    });
}

/// Line chart: one y axis, 2 px lines, legend above for two or more series,
/// hover shows the nearest value.
pub fn plot(ui: &mut Ui, id: &str, series: &[Series], o: PlotOpts<'_>) {
    plot_header(ui, o.title, series);
    let log_y = o.log_y;
    // every label the grid spacer asks for is drawn at full strength
    let y_axis = AxisHints::new_y()
        .label(o.y_label.to_string())
        .min_thickness(52.0)
        .label_spacing(8.0..=10.0)
        .formatter(move |mark, _| if log_y { log_label(mark) } else { linear_label(mark) });
    let x_axis = AxisHints::new_x().label(o.x_label.to_string()).label_spacing(8.0..=10.0).formatter(|mark, _| linear_label(mark));
    let plot = Plot::new(id)
        .height(o.height)
        .custom_x_axes(vec![x_axis])
        .custom_y_axes(vec![y_axis])
        .grid_spacing(GRID_MIN..=300.0)
        .x_grid_spacer(x_marks)
        .y_grid_spacer(move |input| if log_y { log_marks(input) } else { linear_marks(input) })
        .allow_scroll(false)
        .set_margin_fraction(egui::vec2(0.03, 0.12));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// An axis `width` points wide showing `lo..hi`.
    fn marks(lo: f64, hi: f64, width: f64) -> Vec<f64> {
        x_marks(GridInput { bounds: (lo, hi), base_step_size: (hi - lo) / width * GRID_MIN as f64 }).iter().map(|m| m.value).collect()
    }

    #[test]
    fn x_marks_are_round_and_leave_room_for_their_labels() {
        // a sweep of angle of attack on a wide plot: every whole degree
        assert_eq!(marks(-4.4, 10.4, 1090.0), (-4..=10).map(f64::from).collect::<Vec<_>>());
        // the same sweep on a narrow plot: every five degrees
        assert_eq!(marks(-4.4, 10.4, 300.0), vec![0.0, 5.0, 10.0]);
        // one second of history: tenths
        let tenths = marks(-0.03, 1.03, 580.0);
        assert_eq!(tenths.len(), 11);
        assert!((tenths[3] - 0.3).abs() < 1e-12);
        // whatever the range, neighbours are at least a label apart
        for (lo, hi, width) in [(0.0, 1e-6, 400.0), (-3e5, 7e5, 900.0), (29.0, 61.0, 250.0)] {
            let m = marks(lo, hi, width);
            assert!(m.len() >= 2, "{lo}..{hi}: {m:?}");
            assert!((m[1] - m[0]) / (hi - lo) * width >= X_LABEL_ROOM - 1e-9);
        }
        assert!(marks(1.0, 1.0, 500.0).is_empty());
    }
}
