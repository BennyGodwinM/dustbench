//! 3D viewport: an orbit camera and a small OpenGL renderer drawn inside an
//! egui panel through a paint callback. Scenes are plain vertex lists
//! (triangles, lines, points) with per-vertex colour.

use crate::mesher::{Mesh, Xf, NO_VERT, P3};
use crate::theme;
use eframe::egui::{self, Color32};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3, Vec4};
use std::sync::{Arc, Mutex};

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vtx {
    pub pos: [f32; 3],
    pub col: [u8; 4],
}

#[derive(Clone, Default)]
pub struct Scene {
    pub tris: Vec<Vtx>,
    pub lines: Vec<Vtx>,
    pub points: Vec<Vtx>,
}

impl Scene {
    pub fn is_empty(&self) -> bool {
        self.tris.is_empty() && self.lines.is_empty() && self.points.is_empty()
    }

    /// Add a surface mesh. `face` gives the colour of element `e`; `edge`
    /// draws the element outlines.
    pub fn add_mesh(&mut self, m: &Mesh, xf: Option<&Xf>, face: impl Fn(usize) -> [u8; 3], edge: Option<[u8; 4]>) {
        let p = |i: u32| -> [f32; 3] {
            let q = m.points[i as usize];
            let q = xf.map(|x| x.apply(q)).unwrap_or(q);
            [q[0] as f32, q[1] as f32, q[2] as f32]
        };
        for (e, q) in m.quads.iter().enumerate() {
            let c = face(e);
            let col = [c[0], c[1], c[2], 255];
            let n = if q[3] == NO_VERT { 3 } else { 4 };
            let v: Vec<[f32; 3]> = q[..n].iter().map(|i| p(*i)).collect();
            for t in [[0, 1, 2], [0, 2, 3]].iter().take(n - 2) {
                for k in t {
                    self.tris.push(Vtx { pos: v[*k], col });
                }
            }
            if let Some(ec) = edge {
                for k in 0..n {
                    self.lines.push(Vtx { pos: v[k], col: ec });
                    self.lines.push(Vtx { pos: v[(k + 1) % n], col: ec });
                }
            }
        }
    }

    /// Element outlines only (wake sheets: see-through).
    pub fn add_edges(&mut self, m: &Mesh, col: [u8; 4]) {
        for q in &m.quads {
            let n = if q[3] == NO_VERT { 3 } else { 4 };
            for k in 0..n {
                self.add_line(m.points[q[k] as usize], m.points[q[(k + 1) % n] as usize], col);
            }
        }
    }

    pub fn add_points(&mut self, pts: &[P3], color: impl Fn(usize) -> [u8; 4]) {
        self.points.extend(
            pts.iter().enumerate().map(|(i, p)| Vtx { pos: [p[0] as f32, p[1] as f32, p[2] as f32], col: color(i) }),
        );
    }

    pub fn add_line(&mut self, a: P3, b: P3, col: [u8; 4]) {
        for p in [a, b] {
            self.lines.push(Vtx { pos: [p[0] as f32, p[1] as f32, p[2] as f32], col });
        }
    }

    /// Bounding box of surfaces (falls back to everything if there are none).
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let pick: Box<dyn Iterator<Item = &Vtx>> = if self.tris.is_empty() {
            Box::new(self.lines.iter().chain(self.points.iter()))
        } else {
            Box::new(self.tris.iter())
        };
        let mut it = pick.map(|v| Vec3::from(v.pos));
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { target: Vec3::ZERO, yaw: -2.2, pitch: 0.45, dist: 5.0 }
    }
}

const FOV: f32 = 0.6;
/// The camera stops just short of looking straight down or up, where "up" on screen has no meaning.
const PITCH_MAX: f32 = std::f32::consts::FRAC_PI_2 - 1e-4;

impl Camera {
    fn dir(&self) -> Vec3 {
        Vec3::new(self.pitch.cos() * self.yaw.cos(), self.pitch.cos() * self.yaw.sin(), self.pitch.sin())
    }
    pub fn eye(&self) -> Vec3 {
        self.target + self.dir() * self.dist
    }
    fn up(&self) -> Vec3 {
        // looking straight down or up the z axis needs another up vector
        if self.pitch.abs() > 1.55 {
            Vec3::new(-self.yaw.cos(), -self.yaw.sin(), 0.0) * self.pitch.signum()
        } else {
            Vec3::Z
        }
    }
    /// Right-handed look-at: camera looks down its -z axis.
    pub fn view(&self) -> Mat4 {
        let eye = self.eye();
        let f = (self.target - eye).normalize();
        let s = f.cross(self.up()).normalize();
        let u = s.cross(f);
        Mat4::from_cols(
            Vec4::new(s.x, u.x, -f.x, 0.0),
            Vec4::new(s.y, u.y, -f.y, 0.0),
            Vec4::new(s.z, u.z, -f.z, 0.0),
            Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
        )
    }
    /// OpenGL perspective (depth -1..1) times the view matrix.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let (near, far) = (self.dist * 0.02, self.dist * 60.0);
        let t = 1.0 / (FOV * 0.5).tan();
        let proj = Mat4::from_cols(
            Vec4::new(t / aspect.max(0.01), 0.0, 0.0, 0.0),
            Vec4::new(0.0, t, 0.0, 0.0),
            Vec4::new(0.0, 0.0, (far + near) / (near - far), -1.0),
            Vec4::new(0.0, 0.0, 2.0 * far * near / (near - far), 0.0),
        );
        proj * self.view()
    }
    pub fn fit(&mut self, lo: Vec3, hi: Vec3) {
        self.target = (lo + hi) * 0.5;
        let radius = ((hi - lo).length() * 0.5).max(1e-3);
        self.dist = radius / (FOV * 0.5).sin() * 1.05;
    }
    pub fn preset(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch;
    }
}

struct Gpu {
    program: glow::Program,
    vao: [glow::VertexArray; 3],
    vbo: [glow::Buffer; 3],
    count: [i32; 3],
    version: u64,
}

#[derive(Default)]
struct Shared {
    scene: Scene,
    version: u64,
    gpu: Option<Gpu>,
    error: Option<String>,
}

const VERT: &str = r#"#version 330 core
uniform mat4 u_mvp;
uniform float u_point_size;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_col;
out vec4 v_col;
out vec3 v_world;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    gl_PointSize = u_point_size;
    v_col = a_col;
    v_world = a_pos;
}"#;

const FRAG: &str = r#"#version 330 core
uniform int u_mode;      // 0 shaded surface, 1 lines, 2 round points
uniform vec3 u_light;
in vec4 v_col;
in vec3 v_world;
out vec4 o_col;
void main() {
    vec4 c = v_col;
    if (u_mode == 0) {
        vec3 n = normalize(cross(dFdx(v_world), dFdy(v_world)));
        c.rgb *= 0.55 + 0.45 * abs(dot(n, u_light));
    } else if (u_mode == 2) {
        vec2 p = gl_PointCoord * 2.0 - 1.0;
        if (dot(p, p) > 1.0) discard;
    }
    o_col = c;
}"#;

fn bytes(v: &[Vtx]) -> &[u8] {
    // Vtx is repr(C), 16 bytes, no padding
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

impl Gpu {
    unsafe fn new(gl: &glow::Context) -> Result<Gpu, String> {
        let program = gl.create_program()?;
        let mut shaders = vec![];
        for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, src);
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(format!("shader: {}", gl.get_shader_info_log(s)));
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(format!("link: {}", gl.get_program_info_log(program)));
        }
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        let mut vao = vec![];
        let mut vbo = vec![];
        for _ in 0..3 {
            let a = gl.create_vertex_array()?;
            let b = gl.create_buffer()?;
            gl.bind_vertex_array(Some(a));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 16, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 4, glow::UNSIGNED_BYTE, true, 16, 12);
            vao.push(a);
            vbo.push(b);
        }
        gl.bind_vertex_array(None);
        Ok(Gpu { program, vao: [vao[0], vao[1], vao[2]], vbo: [vbo[0], vbo[1], vbo[2]], count: [0; 3], version: 0 })
    }

    unsafe fn upload(&mut self, gl: &glow::Context, scene: &Scene, version: u64) {
        for (k, data) in [&scene.tris, &scene.lines, &scene.points].into_iter().enumerate() {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo[k]));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(data), glow::DYNAMIC_DRAW);
            self.count[k] = data.len() as i32;
        }
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        self.version = version;
    }

    unsafe fn draw(&self, gl: &glow::Context, mvp: Mat4, light: Vec3, point_px: f32, edges: bool) {
        gl.use_program(Some(self.program));
        let loc = |n: &str| gl.get_uniform_location(self.program, n);
        gl.uniform_matrix_4_f32_slice(loc("u_mvp").as_ref(), false, &mvp.to_cols_array());
        gl.uniform_3_f32(loc("u_light").as_ref(), light.x, light.y, light.z);
        gl.uniform_1_f32(loc("u_point_size").as_ref(), point_px);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LEQUAL);
        gl.depth_mask(true);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::BLEND);

        // push surfaces back a little so outlines drawn on them stay visible
        gl.enable(glow::POLYGON_OFFSET_FILL);
        gl.polygon_offset(1.0, 1.0);
        gl.uniform_1_i32(loc("u_mode").as_ref(), 0);
        gl.bind_vertex_array(Some(self.vao[0]));
        gl.draw_arrays(glow::TRIANGLES, 0, self.count[0]);
        gl.disable(glow::POLYGON_OFFSET_FILL);

        gl.enable(glow::BLEND);
        gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        if edges {
            gl.uniform_1_i32(loc("u_mode").as_ref(), 1);
            gl.bind_vertex_array(Some(self.vao[1]));
            gl.draw_arrays(glow::LINES, 0, self.count[1]);
        }
        gl.enable(glow::PROGRAM_POINT_SIZE);
        gl.uniform_1_i32(loc("u_mode").as_ref(), 2);
        gl.bind_vertex_array(Some(self.vao[2]));
        gl.draw_arrays(glow::POINTS, 0, self.count[2]);

        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.disable(glow::DEPTH_TEST);
    }
}

pub struct View3D {
    shared: Arc<Mutex<Shared>>,
    pub cam: Camera,
    pub point_px: f32,
    pub show_edges: bool,
    fitted: bool,
}

impl Default for View3D {
    fn default() -> Self {
        View3D { shared: Arc::default(), cam: Camera::default(), point_px: 3.0, show_edges: true, fitted: false }
    }
}

impl View3D {
    /// Replace what is drawn. The camera re-frames only the first time, or
    /// when `refit` is set, so live updates do not fight the user.
    pub fn set_scene(&mut self, scene: Scene, refit: bool) {
        let bounds = scene.bounds();
        {
            let mut s = self.shared.lock().unwrap();
            s.scene = scene;
            s.version += 1;
        }
        if let Some((lo, hi)) = bounds {
            if refit || !self.fitted {
                self.cam.fit(lo, hi);
                self.fitted = true;
            }
        }
    }

    pub fn fit(&mut self) {
        let b = self.shared.lock().unwrap().scene.bounds();
        if let Some((lo, hi)) = b {
            self.cam.fit(lo, hi);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.shared.lock().unwrap().scene.is_empty()
    }

    /// Camera buttons, shown above the viewport.
    pub fn toolbar(&mut self, ui: &mut egui::Ui) {
        if ui.button("Fit").on_hover_text("Frame the model (double-click the view does the same)").clicked() {
            self.fit();
        }
        for (name, yaw, pitch) in [
            ("Iso", -2.2, 0.45),
            ("Top", -std::f32::consts::FRAC_PI_2, PITCH_MAX),
            ("Front", std::f32::consts::PI, 0.0),
            ("Side", -std::f32::consts::FRAC_PI_2, 0.0),
        ] {
            if ui.button(name).clicked() {
                self.cam.preset(yaw, pitch);
            }
        }
        ui.checkbox(&mut self.show_edges, "Mesh lines");
    }

    /// Draw the viewport filling the available space.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let size = ui.available_size().max(egui::vec2(80.0, 80.0));
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        theme::gradient_rect(ui.painter(), rect, theme::th().view_top, theme::th().view_bottom);

        // --- camera interaction ---
        let world_per_px = 2.0 * self.cam.dist * (FOV * 0.5).tan() / rect.height().max(1.0);
        let pan = resp.dragged_by(egui::PointerButton::Secondary)
            || resp.dragged_by(egui::PointerButton::Middle)
            || (resp.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.shift));
        if pan {
            let d = resp.drag_delta();
            let view = self.cam.view();
            let right = Vec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x);
            let up = Vec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y);
            self.cam.target += (-right * d.x + up * d.y) * world_per_px;
        } else if resp.dragged_by(egui::PointerButton::Primary) {
            let d = resp.drag_delta();
            self.cam.yaw -= d.x * 0.008;
            self.cam.pitch = (self.cam.pitch + d.y * 0.008).clamp(-PITCH_MAX, PITCH_MAX);
        }
        if resp.hovered() {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll != 0.0 || zoom != 1.0 {
                self.cam.dist = (self.cam.dist * (-scroll * 0.0025).exp() / zoom).clamp(1e-4, 1e7);
            }
        }
        if resp.double_clicked() {
            self.fit();
        }

        // --- GL draw ---
        let shared = self.shared.clone();
        let mvp = self.cam.view_proj(rect.width() / rect.height().max(1.0));
        let light = self.cam.dir().normalize();
        let (point_px, edges) = (self.point_px, self.show_edges);
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let mut s = shared.lock().unwrap();
            if s.error.is_some() {
                return;
            }
            unsafe {
                if s.gpu.is_none() {
                    match Gpu::new(gl) {
                        Ok(g) => s.gpu = Some(g),
                        Err(e) => {
                            s.error = Some(e);
                            return;
                        }
                    }
                }
                let s = &mut *s;
                let gpu = s.gpu.as_mut().unwrap();
                if gpu.version != s.version {
                    gpu.upload(gl, &s.scene, s.version);
                }
                let vp = info.viewport_in_pixels();
                gl.viewport(vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
                gpu.draw(gl, mvp, light, point_px * info.pixels_per_point, edges);
            }
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(cb) });

        // --- overlays ---
        let p = ui.painter_at(rect);
        if let Some(e) = &self.shared.lock().unwrap().error {
            p.text(rect.center(), egui::Align2::CENTER_CENTER, format!("3D view unavailable: {e}"), egui::FontId::proportional(13.0), theme::th().warn);
        }
        self.triad(&p, rect);
        resp
    }

    fn triad(&self, p: &egui::Painter, rect: egui::Rect) {
        let view = self.cam.view();
        let c = rect.left_bottom() + egui::vec2(38.0, -38.0);
        let mut axes: Vec<(Vec3, &str, Color32)> = vec![
            (Vec3::X, "x", theme::SERIES[7]),
            (Vec3::Y, "y", theme::SERIES[5]),
            (Vec3::Z, "z", theme::SERIES[0]),
        ];
        // draw the axis pointing away from the viewer first
        axes.sort_by(|a, b| view.transform_vector3(a.0).z.total_cmp(&view.transform_vector3(b.0).z));
        for (axis, name, col) in axes {
            let v = view.transform_vector3(axis);
            let tip = c + egui::vec2(v.x, -v.y) * 26.0;
            p.line_segment([c, tip], egui::Stroke::new(2.0, col));
            p.text(tip + egui::vec2(v.x, -v.y) * 8.0, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(12.0), theme::th().text);
        }
    }
}

/// Scalar legend drawn in the top-right corner of `rect`.
pub fn colorbar(ui: &egui::Ui, rect: egui::Rect, ramp: theme::Ramp, lo: f64, hi: f64, title: &str) {
    let p = ui.painter_at(rect);
    let bar = egui::Rect::from_min_size(rect.right_top() + egui::vec2(-34.0, 34.0), egui::vec2(14.0, 160.0f32.min(rect.height() - 60.0)));
    if bar.height() < 40.0 {
        return;
    }
    let n = 32;
    for k in 0..n {
        let t0 = k as f32 / n as f32;
        let c = theme::ramp(ramp, 1.0 - (t0 as f64 + 0.5 / n as f64));
        let r = egui::Rect::from_min_max(
            egui::pos2(bar.left(), bar.top() + t0 * bar.height()),
            egui::pos2(bar.right(), bar.top() + (t0 + 1.0 / n as f32) * bar.height() + 0.5),
        );
        p.rect_filled(r, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
    }
    let font = egui::FontId::proportional(11.5);
    p.text(bar.right_top() + egui::vec2(0.0, -8.0), egui::Align2::RIGHT_BOTTOM, title, font.clone(), theme::th().text);
    for (t, v) in [(0.0, hi), (0.5, 0.5 * (lo + hi)), (1.0, lo)] {
        p.text(
            egui::pos2(bar.left() - 6.0, bar.top() + t * bar.height()),
            egui::Align2::RIGHT_CENTER,
            fmt_sig(v),
            font.clone(),
            theme::th().muted,
        );
    }
}

/// Compact number with about four significant digits.
pub fn fmt_sig(v: f64) -> String {
    let a = v.abs();
    if v == 0.0 {
        "0".into()
    } else if !(1e-3..1e5).contains(&a) {
        format!("{v:.2e}")
    } else if a >= 100.0 {
        format!("{v:.1}")
    } else if a >= 1.0 {
        format!("{v:.3}")
    } else {
        format!("{v:.4}")
    }
}
