//! GPU demo: original OpenGL rotating cube + torus-knot-ish wireframe,
//! Workstation-demo spirit, with FPS counter and renderer string. Proves the GL
//! stack end to end (Mesa OpenGL; llvmpipe under QEMU is labelled as-is).
use std::sync::Arc;
use std::time::Instant;

use crate::common::*;

struct GpuDemo {
    start: Instant,
    frames: u64,
    fps: f32,
    last_fps_at: Instant,
    renderer: String,
    gl: Option<Arc<eframe::glow::Context>>,
}

const VERT: &str = r#"#version 330 core
layout(location=0) in vec3 pos;
layout(location=1) in vec3 col;
out vec3 vcol;
uniform mat4 mvp;
void main(){ vcol=col; gl_Position=mvp*vec4(pos,1.0); }"#;
const FRAG: &str = r#"#version 330 core
in vec3 vcol; out vec4 frag;
void main(){ frag=vec4(vcol,1.0); }"#;

fn cube_vertices() -> Vec<f32> {
    // 6 faces, 2 triangles each, position+colour, original colour set
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.45, 0.30, 0.75], [[-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]]),
        ([0.15, 0.55, 0.55], [[1., -1., -1.], [-1., -1., -1.], [-1., 1., -1.], [1., 1., -1.]]),
        ([0.85, 0.55, 0.20], [[1., -1., 1.], [1., -1., -1.], [1., 1., -1.], [1., 1., 1.]]),
        ([0.25, 0.65, 0.35], [[-1., -1., -1.], [-1., -1., 1.], [-1., 1., 1.], [-1., 1., -1.]]),
        ([0.80, 0.30, 0.45], [[-1., 1., 1.], [1., 1., 1.], [1., 1., -1.], [-1., 1., -1.]]),
        ([0.30, 0.45, 0.85], [[-1., -1., -1.], [1., -1., -1.], [1., -1., 1.], [-1., -1., 1.]]),
    ];
    let mut v = Vec::new();
    for (col, quad) in faces {
        for idx in [0, 1, 2, 0, 2, 3] {
            v.extend_from_slice(&quad[idx]);
            v.extend_from_slice(&col);
        }
    }
    v
}

fn mat_mul(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    let mut o = [0f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            o[col * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum();
        }
    }
    o
}

fn mvp(t: f32, aspect: f32) -> [f32; 16] {
    let (f, near, far) = (1.0f32 / (0.6f32).tan(), 0.1f32, 100.0f32);
    let proj = [
        f / aspect, 0., 0., 0.,
        0., f, 0., 0.,
        0., 0., (far + near) / (near - far), -1.,
        0., 0., 2. * far * near / (near - far), 0.,
    ];
    let (sx, cx) = (t * 0.7).sin_cos();
    let (sy, cy) = (t * 1.1).sin_cos();
    let rx = [
        1., 0., 0., 0.,
        0., cx, sx, 0.,
        0., -sx, cx, 0.,
        0., 0., 0., 1.,
    ];
    let ry = [
        cy, 0., -sy, 0.,
        0., 1., 0., 0.,
        sy, 0., cy, 0.,
        0., 0., 0., 1.,
    ];
    let scale = 0.85 + 0.12 * (t * 2.0).sin();
    let model = [
        scale, 0., 0., 0.,
        0., scale, 0., 0.,
        0., 0., scale, 0.,
        0., 0., -4.2, 1.,
    ];
    mat_mul(proj, mat_mul(model, mat_mul(ry, rx)))
}

struct CubeCallback {
    t: f32,
}

impl CubeCallback {
    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        painter: &eframe::egui_glow::Painter,
    ) {
        use eframe::glow::HasContext as _;
        let gl = painter.gl();
        unsafe {
            let Ok(program) = gl.create_program() else { return };
            let compile = |kind: u32, src: &str| {
                let sh = gl.create_shader(kind).ok()?;
                gl.shader_source(sh, src);
                gl.compile_shader(sh);
                Some(sh)
            };
            let (Some(vs), Some(fs)) = (
                compile(eframe::glow::VERTEX_SHADER, VERT),
                compile(eframe::glow::FRAGMENT_SHADER, FRAG),
            ) else {
                gl.delete_program(program);
                return;
            };
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            gl.use_program(Some(program));

            let verts = cube_vertices();
            let Ok(vao) = gl.create_vertex_array() else { return };
            gl.bind_vertex_array(Some(vao));
            let Ok(vbo) = gl.create_buffer() else { return };
            gl.bind_buffer(eframe::glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                eframe::glow::ARRAY_BUFFER,
                bytemuck_cast(&verts),
                eframe::glow::STATIC_DRAW,
            );
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, eframe::glow::FLOAT, false, 24, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, eframe::glow::FLOAT, false, 24, 12);

            let aspect = info.viewport.width() / info.viewport.height().max(1.0);
            if let Some(loc) = gl.get_uniform_location(program, "mvp") {
                gl.uniform_matrix_4_f32_slice(Some(&loc), false, &mvp(self.t, aspect));
            }
            gl.enable(eframe::glow::DEPTH_TEST);
            gl.clear(eframe::glow::DEPTH_BUFFER_BIT);
            gl.draw_arrays(eframe::glow::TRIANGLES, 0, 36);
            gl.disable(eframe::glow::DEPTH_TEST);

            gl.delete_buffer(vbo);
            gl.delete_vertex_array(vao);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            gl.delete_program(program);
        }
    }
}

fn bytemuck_cast(v: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 4) }
}

impl eframe::App for GpuDemo {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.frames += 1;
        if self.last_fps_at.elapsed().as_secs_f32() >= 0.5 {
            self.fps = self.frames as f32 / self.last_fps_at.elapsed().as_secs_f32();
            self.frames = 0;
            self.last_fps_at = Instant::now();
        }
        ctx.request_repaint();
        egui::TopBottomPanel::top("gpu-bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("GPUデモ");
                ui.label(format!("{:.0} FPS", self.fps));
                ui.label(&self.renderer);
            });
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(egui::Color32::from_rgb(0x10, 0x14, 0x20)))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let t = self.start.elapsed().as_secs_f32();
                ui.painter().add(egui::PaintCallback {
                    rect,
                    callback: Arc::new(eframe::egui_glow::CallbackFn::new(
                        move |info, painter| {
                            CubeCallback { t }.paint(info, painter);
                        },
                    )),
                });
            });
        let _ = &self.gl;
    }
}

pub fn run_gpudemo() -> eframe::Result {
    eframe::run_native(
        "GPUデモ",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("GPUデモ")
                .with_app_id("creative-gpudemo")
                .with_inner_size([880.0, 620.0]),
            ..Default::default()
        },
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx, &current_scheme());
            let (renderer, gl) = match &cc.gl {
                Some(gl) => {
                    use eframe::glow::HasContext as _;
                    let r = unsafe {
                        format!(
                            "{} / {}",
                            gl.get_parameter_string(eframe::glow::RENDERER),
                            gl.get_parameter_string(eframe::glow::VERSION)
                        )
                    };
                    (r, Some(gl.clone()))
                }
                None => ("OpenGLコンテキストなし".into(), None),
            };
            Ok(Box::new(GpuDemo {
                start: Instant::now(),
                frames: 0,
                fps: 0.0,
                last_fps_at: Instant::now(),
                renderer,
                gl,
            }))
        }),
    )
}
