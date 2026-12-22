//! Look and feel: the two palettes (dark and light), fonts, icon glyphs, and
//! the small custom widgets of the window frame (ribbon buttons, panel titles,
//! section headers). The look follows the FlexLoads workbench: slate-blue
//! surfaces, a navy title strip, Segoe UI text and Segoe MDL2 icons.
//!
//! Chart colours: fixed categorical order, a one-hue sequential ramp and a
//! blue–neutral–red diverging ramp, each with its own steps per palette.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};

/// Icon glyphs from "Segoe MDL2 Assets", the icon font that ships with Windows 10 and 11.
pub mod icon {
    pub const NEW: &str = "\u{E7C3}";
    pub const OPEN: &str = "\u{E8E5}";
    pub const SAVE: &str = "\u{E74E}";
    pub const PLAY: &str = "\u{E768}";
    pub const STOP: &str = "\u{E71A}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const HELP: &str = "\u{E897}";
    pub const AIRPLANE: &str = "\u{E709}";
    pub const WING: &str = "\u{E81E}";
    pub const STRUCTURE: &str = "\u{E950}";
    pub const CHART: &str = "\u{E9D2}";
    pub const DIAGNOSTIC: &str = "\u{E9D9}";
    pub const TABLE: &str = "\u{E8FD}";
    pub const VIEW3D: &str = "\u{F158}";
    pub const ENVELOPE: &str = "\u{E9E9}";
    pub const FLUTTER: &str = "\u{E945}";
    pub const EXPORT: &str = "\u{EDE1}";
    pub const CONNECT: &str = "\u{E71B}";
    pub const CODE: &str = "\u{E943}";
    pub const LEARN: &str = "\u{E7BE}";
    pub const BOOK: &str = "\u{E82D}";
    pub const CHECKLIST: &str = "\u{E9D5}";
    pub const THEME: &str = "\u{E793}";
    pub const ROTATE: &str = "\u{E7AD}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const LAYERS: &str = "\u{E81E}";
    pub const TARGET: &str = "\u{E7B7}";
    pub const VALIDATE: &str = "\u{E73E}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const GLOBE: &str = "\u{E774}";
    pub const FRAMES: &str = "\u{E7AD}";
    pub const SWEEP: &str = "\u{E9E9}";
    pub const POST: &str = "\u{E9F9}";
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Behind the pages.
    pub window: Color32,
    /// Ribbon, side panels, dialogs.
    pub panel: Color32,
    pub panel_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub title_bar: Color32,
    pub title_text: Color32,
    pub hover: Color32,
    /// Background of plots and placeholders.
    pub plane: Color32,
    /// Background of the 3D views, top and bottom of the gradient.
    pub view_top: Color32,
    pub view_bottom: Color32,
    pub axis: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub error: Color32,
}

impl Theme {
    pub fn new(dark: bool) -> Theme {
        if dark {
            // OLED dark: true black behind the work area and the bars, near-black
            // panels and controls lifted just enough to read as surfaces, hairline
            // borders, and the blue accent carrying selection and focus.
            Theme {
                dark,
                window: Color32::from_rgb(0x00, 0x00, 0x00),
                panel: Color32::from_rgb(0x0a, 0x0b, 0x0d),
                panel_alt: Color32::from_rgb(0x15, 0x17, 0x1b),
                border: Color32::from_rgb(0x26, 0x2a, 0x31),
                text: Color32::from_rgb(0xe6, 0xe9, 0xee),
                muted: Color32::from_rgb(0x8d, 0x96, 0xa3),
                accent: Color32::from_rgb(0x4c, 0x9a, 0xff),
                accent_soft: Color32::from_rgb(0x10, 0x2a, 0x4d),
                title_bar: Color32::from_rgb(0x00, 0x00, 0x00),
                title_text: Color32::from_rgb(0xe6, 0xe9, 0xee),
                hover: Color32::from_rgb(0x1f, 0x23, 0x2a),
                plane: Color32::from_rgb(0x06, 0x07, 0x08),
                view_top: Color32::from_rgb(0x0e, 0x13, 0x1b),
                view_bottom: Color32::from_rgb(0x00, 0x00, 0x00),
                axis: Color32::from_rgb(0x4a, 0x52, 0x5e),
                ok: Color32::from_rgb(0x3d, 0xd6, 0x8c),
                warn: Color32::from_rgb(0xff, 0xb2, 0x3d),
                error: Color32::from_rgb(0xff, 0x6b, 0x5e),
            }
        } else {
            Theme {
                dark,
                window: Color32::from_rgb(0xff, 0xff, 0xff),
                panel: Color32::from_rgb(0xff, 0xff, 0xff),
                panel_alt: Color32::from_rgb(0xf5, 0xf7, 0xfa),
                border: Color32::from_rgb(0xd0, 0xd7, 0xe0),
                text: Color32::from_rgb(0x1f, 0x29, 0x33),
                muted: Color32::from_rgb(0x66, 0x73, 0x82),
                accent: Color32::from_rgb(0x1f, 0x5f, 0xb4),
                accent_soft: Color32::from_rgb(0xdc, 0xe9, 0xfa),
                title_bar: Color32::from_rgb(0x1c, 0x34, 0x57),
                title_text: Color32::from_rgb(0xf4, 0xf7, 0xfb),
                hover: Color32::from_rgb(0xe6, 0xee, 0xf8),
                plane: Color32::from_rgb(0xf7, 0xf9, 0xfc),
                view_top: Color32::from_rgb(0xdc, 0xe6, 0xf2),
                view_bottom: Color32::from_rgb(0xf6, 0xf8, 0xfb),
                axis: Color32::from_rgb(0x8a, 0x96, 0xa6),
                ok: Color32::from_rgb(0x18, 0x79, 0x4e),
                warn: Color32::from_rgb(0xb5, 0x5d, 0x08),
                error: Color32::from_rgb(0xb4, 0x23, 0x18),
            }
        }
    }
}

static DARK: AtomicBool = AtomicBool::new(true);
static HAS_ICONS: AtomicBool = AtomicBool::new(false);

/// The palette in use.
pub fn th() -> Theme {
    Theme::new(DARK.load(Ordering::Relaxed))
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// chart colours
// ---------------------------------------------------------------------------

/// Categorical series colours, always used in this order.
pub const SERIES: [Color32; 8] = [
    Color32::from_rgb(0x33, 0x8c, 0xed), // blue
    Color32::from_rgb(0xe7, 0x66, 0x24), // orange
    Color32::from_rgb(0x00, 0xa8, 0x88), // aqua
    Color32::from_rgb(0xd2, 0x8e, 0x05), // yellow
    Color32::from_rgb(0xe2, 0x4d, 0x8b), // magenta
    Color32::from_rgb(0x0a, 0xac, 0x23), // green
    Color32::from_rgb(0x98, 0x87, 0xef), // violet
    Color32::from_rgb(0xeb, 0x62, 0x63), // red
];
/// The same hues, stepped darker to hold their contrast on the light surface.
const SERIES_LIGHT: [Color32; 8] = [
    Color32::from_rgb(0x1f, 0x6f, 0xd0),
    Color32::from_rgb(0xc2, 0x50, 0x0f),
    Color32::from_rgb(0x00, 0x86, 0x6c),
    Color32::from_rgb(0xa0, 0x6a, 0x00),
    Color32::from_rgb(0xc4, 0x2f, 0x6e),
    Color32::from_rgb(0x07, 0x82, 0x1a),
    Color32::from_rgb(0x6b, 0x57, 0xd6),
    Color32::from_rgb(0xc9, 0x3c, 0x3d),
];

/// Colour for the k-th series; beyond eight they repeat (callers cap or facet).
pub fn series(k: usize) -> Color32 {
    if is_dark() {
        SERIES[k % SERIES.len()]
    } else {
        SERIES_LIGHT[k % SERIES_LIGHT.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ramp {
    /// Magnitude: one hue, from near the background (low) to far from it (high).
    Sequential,
    /// Signed quantity: blue (negative) – neutral grey – red (positive).
    Diverging,
}

const SEQ: [[u8; 3]; 7] = [[0x0e, 0x3d, 0x7e], [0x17, 0x57, 0xac], [0x23, 0x70, 0xcd], [0x33, 0x8c, 0xed], [0x6a, 0xab, 0xf1], [0x9d, 0xc8, 0xf7], [0xcc, 0xe3, 0xfd]];
const DIV: [[u8; 3]; 7] = [[0x33, 0x8c, 0xed], [0x2b, 0x6c, 0xb5], [0x2f, 0x4f, 0x76], [0x4a, 0x4a, 0x4a], [0x7d, 0x45, 0x45], [0xb4, 0x48, 0x49], [0xeb, 0x62, 0x63]];
const DIV_LIGHT: [[u8; 3]; 7] = [[0x1f, 0x5f, 0xb4], [0x5a, 0x8e, 0xd0], [0x9d, 0xbc, 0xe2], [0xd9, 0xdc, 0xe0], [0xe6, 0xa9, 0xa6], [0xd0, 0x66, 0x62], [0xb4, 0x23, 0x18]];

/// Map `t` in 0..=1 to a colour.
pub fn ramp(r: Ramp, t: f64) -> [u8; 3] {
    let dark = is_dark();
    let stops = match r {
        Ramp::Sequential => &SEQ,
        Ramp::Diverging if dark => &DIV,
        Ramp::Diverging => &DIV_LIGHT,
    };
    // on the light surface the sequential ramp runs the other way: light is "low"
    let t = if r == Ramp::Sequential && !dark { 1.0 - t.clamp(0.0, 1.0) } else { t.clamp(0.0, 1.0) };
    let x = t * (stops.len() - 1) as f64;
    let i = (x.floor() as usize).min(stops.len() - 2);
    let w = x - i as f64;
    std::array::from_fn(|k| (stops[i][k] as f64 + w * (stops[i + 1][k] as f64 - stops[i][k] as f64)).round() as u8)
}

// ---------------------------------------------------------------------------
// fonts and egui styling
// ---------------------------------------------------------------------------

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn has_icons() -> bool {
    HAS_ICONS.load(Ordering::Relaxed)
}

/// Install Segoe UI (text), Consolas (logs) and Segoe MDL2 Assets (icons) from
/// the Windows font folder, in front of egui's own fonts, which stay as the
/// fallback for symbols. Without the icon font, buttons show their captions only.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").map(|w| format!("{w}\\Fonts")).unwrap_or_else(|_| "C:\\Windows\\Fonts".into());
    let mut load = |file: &str, name: &str| -> bool {
        match std::fs::read(format!("{dir}\\{file}")) {
            Ok(bytes) => {
                fonts.font_data.insert(name.to_owned(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
                true
            }
            Err(_) => false,
        }
    };
    let has_text = load("segoeui.ttf", "segoe");
    let has_bold = load("seguisb.ttf", "segoe_semibold");
    let has_mono = load("consola.ttf", "consolas");
    let has_icons = load("segmdl2.ttf", "icons");
    if has_text {
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".to_owned());
    }
    if has_mono {
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "consolas".to_owned());
    }
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold = fallback.clone();
    if has_bold {
        bold.insert(0, "segoe_semibold".to_owned());
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    let mut icons = fallback;
    if has_icons {
        icons.insert(0, "icons".to_owned());
    }
    fonts.families.insert(FontFamily::Name("icons".into()), icons);
    ctx.set_fonts(fonts);
    HAS_ICONS.store(has_icons, Ordering::Relaxed);
}

/// Fonts (once) and the chosen palette.
pub fn apply(ctx: &egui::Context, dark: bool) {
    install_fonts(ctx);
    set_dark(ctx, dark);
}

/// Switch palette.
pub fn set_dark(ctx: &egui::Context, dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
    let t = th();
    let mut style = (*ctx.global_style()).clone();
    let v = &mut style.visuals;
    *v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    // panels nested inside a page take the page's colour; the frame's own panels set theirs
    v.panel_fill = t.window;
    v.window_fill = t.panel;
    v.extreme_bg_color = if dark { t.plane } else { Color32::WHITE };
    v.faint_bg_color = t.panel_alt;
    v.override_text_color = Some(t.text);
    v.selection.bg_fill = t.accent_soft;
    v.selection.stroke = Stroke::new(1.0, t.accent);
    v.hyperlink_color = t.accent;
    v.window_stroke = Stroke::new(1.0, t.border);
    v.window_corner_radius = CornerRadius::same(6);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.inactive.bg_fill = t.panel_alt;
    v.widgets.inactive.weak_bg_fill = t.panel_alt;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, t.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.hovered.bg_fill = t.hover;
    v.widgets.hovered.weak_bg_fill = t.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, t.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.active.bg_fill = t.accent_soft;
    v.widgets.active.weak_bg_fill = t.accent_soft;
    v.widgets.active.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.open.bg_fill = t.panel_alt;
    v.widgets.open.weak_bg_fill = t.panel_alt;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(3);
    }
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.spacing.interact_size.y = 22.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 10.0;
    style.interaction.tooltip_delay = 0.35;
    use egui::TextStyle::*;
    style.text_styles.insert(Body, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(Button, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(Small, FontId::new(11.5, FontFamily::Proportional));
    style.text_styles.insert(Heading, FontId::new(18.0, FontFamily::Name("bold".into())));
    style.text_styles.insert(Monospace, FontId::new(12.5, FontFamily::Monospace));
    ctx.set_global_style(style);
}

// ---------------------------------------------------------------------------
// shared widgets
// ---------------------------------------------------------------------------

pub fn muted(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).color(th().muted)
}

/// Section header inside a page: accent caption over a hairline.
pub fn section(ui: &mut Ui, title: &str) {
    let t = th();
    ui.add_space(6.0);
    let width = ui.available_width().min(900.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, bold(12.5), t.accent);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, t.border));
    ui.add_space(2.0);
}

/// A status line that never relies on colour alone: symbol + words.
pub fn status(ui: &mut Ui, kind: Status, text: &str) {
    let (sym, col) = status_mark(kind);
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(sym).color(col));
        ui.label(text);
    });
}

pub fn status_mark(kind: Status) -> (&'static str, Color32) {
    let t = th();
    match kind {
        Status::Good => ("✔", t.ok),
        Status::Warn => ("⚠", t.warn),
        Status::Bad => ("✖", t.error),
        Status::Info => ("ℹ", t.muted),
    }
}

/// Decodes an embedded PNG (the logo) to RGBA8, with its width and height.
pub fn decode_png(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        _ => return None,
    };
    Some((rgba, info.width, info.height))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Good,
    Warn,
    Bad,
    Info,
}

/// Large ribbon button: icon on top, caption (one or two lines) below.
pub fn ribbon_button(ui: &mut Ui, glyph: &str, label: &str, tip: &str, enabled: bool, primary: bool) -> bool {
    let t = th();
    let widest = label.split('\n').map(|l| ui.painter().layout_no_wrap(l.to_owned(), FontId::proportional(12.0), t.text).size().x).fold(0.0, f32::max);
    let width = (widest + 14.0).max(58.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 66.0), if enabled { Sense::click() } else { Sense::hover() });
    let name = label.replace('\n', " ");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &name));
    let p = ui.painter();
    if enabled && resp.hovered() {
        let fill = if resp.is_pointer_button_down_on() { t.accent_soft } else { t.hover };
        p.rect_filled(rect, CornerRadius::same(4), fill);
        p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, t.border), StrokeKind::Inside);
    }
    let (ic, tc) = if !enabled {
        (t.muted.gamma_multiply(0.55), t.muted.gamma_multiply(0.7))
    } else if primary {
        (t.ok, t.text)
    } else {
        (t.accent, t.text)
    };
    let lines = label.split('\n').count();
    if has_icons() {
        p.text(rect.center_top() + Vec2::new(0.0, 19.0), Align2::CENTER_CENTER, glyph, icon_font(24.0), ic);
    }
    let y0 = match (has_icons(), lines > 1) {
        (true, true) => 43.0,
        (true, false) => 49.0,
        (false, true) => 26.0,
        (false, false) => 33.0,
    };
    for (i, line) in label.split('\n').enumerate() {
        p.text(rect.center_top() + Vec2::new(0.0, y0 + 13.0 * i as f32), Align2::CENTER_CENTER, line, FontId::proportional(12.0), tc);
    }
    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
    enabled && resp.clicked()
}

/// A group of ribbon buttons with its caption underneath and a divider to its right.
pub fn ribbon_group(ui: &mut Ui, caption: &str, add: impl FnOnce(&mut Ui)) {
    let t = th();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            add(ui);
        });
        let w = ui.min_rect().width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 15.0), Sense::hover());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, caption, FontId::proportional(11.0), t.muted);
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 80.0), Sense::hover());
    ui.painter().line_segment([rect.center_top() + Vec2::new(0.0, 4.0), rect.center_bottom() - Vec2::new(0.0, 4.0)], Stroke::new(1.0, t.border));
}

/// Flat title bar of a side panel ("Workflow", ...).
pub fn panel_title(ui: &mut Ui, glyph: &str, title: &str) {
    let t = th();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect.expand2(Vec2::new(8.0, 0.0)), CornerRadius::ZERO, t.panel_alt);
    p.line_segment([rect.left_bottom() - Vec2::new(8.0, 0.0), rect.right_bottom() + Vec2::new(8.0, 0.0)], Stroke::new(1.0, t.border));
    let x = if has_icons() {
        p.text(rect.left_center() + Vec2::new(2.0, 0.0), Align2::LEFT_CENTER, glyph, icon_font(14.0), t.accent);
        24.0
    } else {
        2.0
    };
    p.text(rect.left_center() + Vec2::new(x, 0.0), Align2::LEFT_CENTER, title, bold(13.0), t.text);
}

/// One row of the workflow list: icon, caption, and a real selectable button
/// underneath so keyboards and screen readers can use it.
pub fn nav_row(ui: &mut Ui, glyph: &str, label: &str, selected: bool) -> Response {
    let t = th();
    let mut job = egui::text::LayoutJob::default();
    let colour = if selected { t.accent } else { t.text };
    if has_icons() {
        job.append(glyph, 0.0, egui::TextFormat { font_id: icon_font(14.0), color: if selected { t.accent } else { t.muted }, valign: egui::Align::Center, ..Default::default() });
        job.append(label, 10.0, egui::TextFormat { font_id: FontId::proportional(13.5), color: colour, valign: egui::Align::Center, ..Default::default() });
    } else {
        job.append(label, 0.0, egui::TextFormat { font_id: FontId::proportional(13.5), color: colour, ..Default::default() });
    }
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| ui.add(egui::Button::selectable(selected, job).min_size(Vec2::new(0.0, 26.0)))).inner
}

/// Vertical gradient, for the 3D view background.
pub fn gradient_rect(painter: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
