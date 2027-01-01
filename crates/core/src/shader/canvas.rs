use glam::Mat3;
use glam::Mat4;
use glam::Vec4;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;

use eframe::{
    egui::{self, Vec2, mutex::Mutex},
    egui_glow, glow,
};
use glam::{EulerRot, Quat, Vec3};

use crate::Scene;
use crate::scene::{
    Animation, AutoRotate, DepthCue, DepthCueRange, Lighting, Multishadow, Silhouettes,
};
use crate::shapes::Sphere;
use crate::shapes::SphereInstance;
use crate::shapes::Stick;
use crate::shapes::StickInstance;
use crate::utils::{InstanceGroups, MeshData};
use crate::utils::{Interpolatable, Logger};

use super::multishadow::MultishadowPass;
use super::postprocess::Postprocess;
use super::silhouette::{Destination, SampleMask, SilhouettePass};

const OPAQUE_ALPHA_THRESHOLD: f32 = 0.99;
const SILHOUETTE_ATTRIBUTE: u32 = 10;

#[derive(Clone, Copy)]
enum SceneRenderPass {
    Opaque = 0,
    TransparentDepth = 1,
    TransparentColor = 2,
}

impl SceneRenderPass {
    fn draws_transparent(self) -> bool {
        !matches!(self, Self::Opaque)
    }
}

#[derive(Clone, Copy, Default)]
struct AlphaCoverage {
    opaque: bool,
    transparent: bool,
}

impl AlphaCoverage {
    fn include(&mut self, alpha: f32) {
        if alpha < OPAQUE_ALPHA_THRESHOLD {
            self.transparent = true;
        } else {
            self.opaque = true;
        }
    }

    fn is_drawn_in(self, pass: SceneRenderPass) -> bool {
        if pass.draws_transparent() {
            self.transparent
        } else {
            self.opaque
        }
    }
}

#[derive(Clone, Copy, Default)]
struct SceneAlphaCoverage {
    meshes: AlphaCoverage,
    spheres: AlphaCoverage,
    sticks: AlphaCoverage,
}

impl SceneAlphaCoverage {
    fn has_opaque(self) -> bool {
        self.meshes.opaque || self.spheres.opaque || self.sticks.opaque
    }
    fn has_transparent(self) -> bool {
        self.meshes.transparent || self.spheres.transparent || self.sticks.transparent
    }
}

pub(super) struct SceneUniforms {
    model: Option<glow::UniformLocation>,
    view: Option<glow::UniformLocation>,
    projection: Option<glow::UniformLocation>,
    normal_matrix: Option<glow::UniformLocation>,
    light_pos: Option<glow::UniformLocation>,
    view_pos: Option<glow::UniformLocation>,
    light_color: Option<glow::UniformLocation>,
    light_intensity: Option<glow::UniformLocation>,
    ambient_light_color: Option<glow::UniformLocation>,
    ambient_light_intensity: Option<glow::UniformLocation>,
    diffuse_light_intensity: Option<glow::UniformLocation>,
    specular_light_intensity: Option<glow::UniformLocation>,
    render_pass: Option<glow::UniformLocation>,
    depth_cue_enabled: Option<glow::UniformLocation>,
    depth_cue_color: Option<glow::UniformLocation>,
    depth_cue_range: Option<glow::UniformLocation>,
}

impl SceneUniforms {
    #[allow(unsafe_op_in_unsafe_fn)]
    pub(super) unsafe fn new(gl: &glow::Context, program: glow::Program) -> Self {
        use glow::HasContext as _;

        Self {
            model: gl.get_uniform_location(program, "u_model"),
            view: gl.get_uniform_location(program, "u_view"),
            projection: gl.get_uniform_location(program, "u_projection"),
            normal_matrix: gl.get_uniform_location(program, "u_normal_matrix"),
            light_pos: gl.get_uniform_location(program, "u_light_pos"),
            view_pos: gl.get_uniform_location(program, "u_view_pos"),
            light_color: gl.get_uniform_location(program, "u_light_color"),
            light_intensity: gl.get_uniform_location(program, "u_light_intensity"),
            ambient_light_color: gl.get_uniform_location(program, "u_ambient_light_color"),
            ambient_light_intensity: gl.get_uniform_location(program, "u_ambient_light_intensity"),
            diffuse_light_intensity: gl.get_uniform_location(program, "u_diffuse_light_intensity"),
            specular_light_intensity: gl
                .get_uniform_location(program, "u_specular_light_intensity"),
            render_pass: gl.get_uniform_location(program, "u_render_pass"),
            depth_cue_enabled: gl.get_uniform_location(program, "u_depth_cue_enabled"),
            depth_cue_color: gl.get_uniform_location(program, "u_depth_cue_color"),
            depth_cue_range: gl.get_uniform_location(program, "u_depth_cue_range"),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum GeometryKind {
    Mesh,
    Sphere,
    Stick,
}

impl GeometryKind {
    pub(super) fn vertex_source(self) -> &'static str {
        match self {
            Self::Mesh => include_str!("vertex.glsl"),
            Self::Sphere => include_str!("vertex_sphere.glsl"),
            Self::Stick => include_str!("vertex_stick.glsl"),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct GeometryDraw {
    pub(super) kind: GeometryKind,
    vao: glow::VertexArray,
    indices: i32,
    pub(super) instances: Option<(i32, glow::Buffer)>,
    coverage: AlphaCoverage,
}

impl GeometryDraw {
    pub(super) fn opaque(&self) -> bool {
        self.coverage.opaque
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    pub(super) unsafe fn draw(&self, gl: &glow::Context) {
        use glow::HasContext as _;

        gl.bind_vertex_array(Some(self.vao));
        if let Some((instances, _)) = self.instances {
            gl.draw_elements_instanced(
                glow::TRIANGLES,
                self.indices,
                glow::UNSIGNED_INT,
                0,
                instances,
            );
        } else {
            gl.draw_elements(glow::TRIANGLES, self.indices, glow::UNSIGNED_INT, 0);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct SceneBounds {
    min: Vec3,
    max: Vec3,
}

impl SceneBounds {
    fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    fn include_point(&mut self, point: Vec3) {
        self.min = self.min.min(point);
        self.max = self.max.max(point);
    }

    fn include_sphere(&mut self, center: Vec3, radius: f32) {
        let radius = Vec3::splat(radius.max(0.0));
        self.include_point(center - radius);
        self.include_point(center + radius);
    }

    fn is_empty(self) -> bool {
        !self.min.is_finite() || !self.max.is_finite()
    }

    // ChimeraX View._near_far_bounds / _clamp_near_far. The bounding box
    // already includes scene scale and primitive radii. Model only translates.
    fn silhouette_clip(self, model: Mat4, view: Mat4) -> [f32; 2] {
        let radius = 1.01 * 0.5 * (self.max - self.min).length();
        if !radius.is_finite() || radius <= 0.0 {
            return [0.1, 2000.0];
        }
        let center = (self.min + self.max) * 0.5;
        let distance = -(view * model * center.extend(1.0)).z;
        let near = (distance - radius).max(0.001 * (2.0 * radius));
        let far = distance + radius;
        if far <= near {
            return [near, 2.0 * near];
        }
        [near, far]
    }

    fn eye_depth_range(self, model: Mat4, view: Mat4) -> Option<[f32; 2]> {
        if self.is_empty() {
            return None;
        }

        let mut near_depth = f32::INFINITY;
        let mut far_depth = f32::NEG_INFINITY;
        for x in [self.min.x, self.max.x] {
            for y in [self.min.y, self.max.y] {
                for z in [self.min.z, self.max.z] {
                    let eye = view * model * Vec3::new(x, y, z).extend(1.0);
                    let depth = -eye.z;
                    near_depth = near_depth.min(depth);
                    far_depth = far_depth.max(depth);
                }
            }
        }

        if !near_depth.is_finite() || !far_depth.is_finite() || far_depth <= near_depth {
            return None;
        }
        Some([near_depth, far_depth])
    }

    fn depth_range(self, model: Mat4, view: Mat4, depth_cue: DepthCue, scale: f32) -> [f32; 2] {
        match depth_cue.range {
            DepthCueRange::SceneFraction { start, end } => {
                let Some([near_depth, far_depth]) = self.eye_depth_range(model, view) else {
                    return [0.0, 1.0];
                };
                [
                    near_depth + (far_depth - near_depth) * start,
                    near_depth + (far_depth - near_depth) * end,
                ]
            }
            DepthCueRange::RelativeToPoint { point, start, end } => {
                let eye = view * model * (Vec3::from(point) * scale).extend(1.0);
                let depth = -eye.z;
                [depth + start * scale, depth + end * scale]
            }
        }
    }
}

/// Average repaint frequency over half-second windows using egui's monotonic time.
#[derive(Default)]
struct FrameRate {
    started_at: Option<f64>,
    last_tick: Option<f64>,
    last_activity: Option<f64>,
    frames: u32,
    fps: Option<f64>,
}

impl FrameRate {
    /// Returns the remaining idle deadline, never extending it for diagnostic paints.
    fn tick(&mut self, now: f64, activity: bool) -> Option<std::time::Duration> {
        if activity && !self.last_tick.is_some_and(|last| now <= last) {
            self.last_tick = Some(now);
            if self.last_activity.is_none_or(|last| now - last >= 1.0) {
                self.started_at = Some(now);
                self.frames = 0;
                self.fps = None;
            } else if let Some(start) = self.started_at {
                self.frames += 1;
                let elapsed = now - start;
                if elapsed >= 0.5 {
                    self.fps = Some(self.frames as f64 / elapsed);
                    self.frames = 0;
                    self.started_at = Some(now);
                }
            }
            self.last_activity = Some(now);
        }
        let last = self.last_activity?;
        let remaining = 1.0 - (now - last);
        if remaining <= 0.0 {
            self.fps = Some(0.0);
            self.last_activity = None;
            self.started_at = None;
            self.frames = 0;
            return None;
        }
        Some(std::time::Duration::from_secs_f64(remaining))
    }
}

pub struct Canvas<L: Logger> {
    shader: Arc<Mutex<Shader>>,
    camera_state: CameraState,
    requested_ortho_height: Option<f32>,
    animation: Option<Animation>,
    auto_rotate: AutoRotate,
    interpolate_enabled: bool,
    animation_start_time: Option<f64>,
    auto_rotate_last_time: Option<f64>,
    last_frame_id: Option<usize>,
    logger: L,
    camera_parameter_logging: bool,
    last_logged_camera_state: CameraState,
    last_camera_log_time: Option<f64>,
    show_fps: bool,
    show_camera_parameters: bool,
    frame_rate: FrameRate,
    diagnostic_activity: bool,
    last_overlay_rect: Option<egui::Rect>,
    diagnostics: super::diagnostics::Overlay,
}

impl<L: Logger> Canvas<L> {
    pub fn set_render_options(&mut self, options: crate::RenderOptions) -> Result<(), String> {
        options.validate()?;
        self.shader.lock().render_options = options;
        self.diagnostic_activity = true;
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) unsafe fn set_sample_mask(&self, address: *const std::ffi::c_void) {
        unsafe {
            self.shader.lock().set_sample_mask(address);
        }
    }
    pub fn new(gl: Arc<eframe::glow::Context>, scene: &Scene, logger: L) -> Option<Self> {
        let camera_state = scene.camera_state.unwrap_or(CameraState::default());
        Some(Self {
            shader: Arc::new(Mutex::new(Shader::new(&gl, scene)?)),
            camera_state,
            animation: None,
            auto_rotate: scene.auto_rotate,
            interpolate_enabled: false,
            animation_start_time: None,
            auto_rotate_last_time: None,
            last_frame_id: None,
            logger,
            camera_parameter_logging: false,
            requested_ortho_height: camera_state.ortho_height,
            last_logged_camera_state: camera_state,
            last_camera_log_time: None,
            show_fps: false,
            show_camera_parameters: false,
            frame_rate: FrameRate::default(),
            diagnostic_activity: true,
            last_overlay_rect: None,
            diagnostics: Default::default(),
        })
    }

    pub fn new_play(
        gl: Arc<eframe::glow::Context>,
        animation: Animation,
        logger: L,
    ) -> Option<Self> {
        if animation.frames.is_empty() {
            unreachable!("Animation must have at least one frame");
        }
        let init_frame = &animation.frames[0];
        let camera_state = init_frame.camera_state.unwrap_or(CameraState::default());
        Some(Self {
            shader: Arc::new(Mutex::new(Shader::new(&gl, init_frame)?)),
            camera_state,
            interpolate_enabled: animation.interpolate,
            auto_rotate: init_frame.auto_rotate,
            animation: Some(animation),
            animation_start_time: None,
            auto_rotate_last_time: None,
            last_frame_id: None,
            logger,
            camera_parameter_logging: false,
            requested_ortho_height: camera_state.ortho_height,
            last_logged_camera_state: camera_state,
            last_camera_log_time: None,
            show_fps: false,
            show_camera_parameters: false,
            frame_rate: FrameRate::default(),
            diagnostic_activity: true,
            last_overlay_rect: None,
            diagnostics: Default::default(),
        })
    }

    pub fn camera_parameter_logging(&mut self, enabled: bool) {
        self.diagnostic_activity = true;
        self.camera_parameter_logging = enabled;
        self.last_logged_camera_state = self.camera_state;
        self.last_camera_log_time = None;
    }

    pub fn show_fps(&mut self, enabled: bool) {
        self.diagnostic_activity = true;
        if self.show_fps != enabled {
            self.frame_rate = FrameRate::default();
        }
        self.show_fps = enabled;
    }

    pub fn show_camera_parameters(&mut self, enabled: bool) {
        self.diagnostic_activity = true;
        self.show_camera_parameters = enabled;
    }

    pub fn custom_painting(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2 {
                x: ui.available_width(),
                y: ui.available_height(),
            },
            egui::Sense::drag(),
        );

        let mut animation_playing = false;
        let static_scene = match self.animation.as_ref() {
            Some(animation) => animation.static_scene.as_ref(),
            None => None,
        };

        if let Some(animation) = self.animation.as_ref() {
            if animation.frames.is_empty() {
                self.logger.error("Animation contains no frames");
                return;
            }

            let now = ui.input(|i| i.time);
            if let None = self.animation_start_time {
                self.animation_start_time = Some(ui.input(|i| i.time));
            }

            let frame_count = animation.frames.len();
            let frame_duration = animation.interval as f64 / 1000.0; // 秒
            let total_duration = frame_duration * frame_count as f64;

            let elapsed = now - self.animation_start_time.unwrap();

            let mut is_finished = false;
            if animation.loops != -1 {
                let max_loops = animation.loops as usize;
                let max_time = total_duration * max_loops as f64;
                if elapsed >= max_time {
                    is_finished = true;
                }
            }
            if !is_finished {
                animation_playing = true;
                ui.ctx().request_repaint();
            }

            let anim_time = if animation.loops == -1 {
                elapsed % total_duration
            } else {
                elapsed % total_duration
            };

            let frame_index = (anim_time / frame_duration).floor() as usize;
            let frame_a_index = frame_index.min(frame_count - 1);
            let frame_b_index = if frame_a_index + 1 < frame_count {
                frame_a_index + 1
            } else {
                frame_a_index
            };

            let t = ((anim_time % frame_duration) / frame_duration) as f32;
            let frame_to_render: Option<Cow<Scene>> = if is_finished {
                Some(Cow::Borrowed(&animation.frames[frame_count - 1]))
            } else {
                if self.interpolate_enabled {
                    Some(Cow::Owned(animation.frames[frame_a_index].interpolate(
                        &animation.frames[frame_b_index],
                        t,
                        self.logger,
                    )))
                } else {
                    if Some(frame_a_index) != self.last_frame_id {
                        self.last_frame_id = Some(frame_a_index);
                        Some(Cow::Borrowed(&animation.frames[frame_a_index]))
                    } else {
                        self.last_frame_id = Some(frame_a_index);
                        None
                    }
                }
            };
            if let Some(frame) = frame_to_render {
                Self::sync_projection(
                    &mut self.camera_state,
                    &mut self.requested_ortho_height,
                    &frame,
                );
                self.auto_rotate = frame.auto_rotate;
                self.shader.lock().update_scene(Some(&frame), static_scene);
            }
        }
        let zoom_disabled = self.shader.lock().zoom_disabled();
        let scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);

        if !zoom_disabled && scroll_delta != 0.0 {
            let zoom_factor = 1.0 + scroll_delta * 0.001;

            if let Some(height) = &mut self.camera_state.ortho_height {
                *height = (*height * zoom_factor).clamp(0.0001, 1.0e7);
            } else {
                self.camera_state.distance =
                    (self.camera_state.distance * zoom_factor).clamp(0.1, 500.0);
            }
        }

        if response.dragged() {
            self.camera_state.rotate(response.drag_motion());
        }

        if self.auto_rotate.enabled {
            ui.ctx().request_repaint();
            let now = ui.input(|i| i.time);
            if response.dragged() {
                self.auto_rotate_last_time = Some(now);
            } else if let Some(last_time) = self.auto_rotate_last_time {
                let dt = (now - last_time) as f32;
                if dt > 0.0 {
                    self.camera_state
                        .rotate_horizontally_by_degrees(self.auto_rotate.speed * dt);
                }
                self.auto_rotate_last_time = Some(now);
            } else {
                self.auto_rotate_last_time = Some(now);
            }
        } else {
            self.auto_rotate_last_time = None;
        }

        self.log_camera_parameters_if_changed(ui);

        // Clone locals so we can move them into the paint callback:
        let shader = self.shader.clone();

        let aspect_ratio = rect.width() / rect.height();
        let camera_state = self.camera_state;

        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let viewport = info.viewport_in_pixels();
            let destination = Destination {
                framebuffer: painter.intermediate_fbo(),
                viewport: [
                    viewport.left_px,
                    viewport.from_bottom_px,
                    viewport.width_px,
                    viewport.height_px,
                ],
                scissor_enabled: true,
            };
            shader.lock().paint(
                painter.gl(),
                aspect_ratio,
                &camera_state,
                info.pixels_per_point,
                true,
                destination,
            );
        });

        let callback = egui::PaintCallback {
            rect,
            callback: Arc::new(cb),
        };
        ui.painter().add(callback);
        self.paint_overlay(ui, rect, animation_playing || self.auto_rotate.enabled);
    }

    fn paint_overlay(&mut self, ui: &egui::Ui, rect: egui::Rect, playing: bool) {
        if !self.show_fps && !self.show_camera_parameters {
            return;
        }
        let mut text = String::new();
        if self.show_fps {
            let activity = playing
                | std::mem::take(&mut self.diagnostic_activity)
                | (self.last_overlay_rect != Some(rect))
                | ui.input(|input| {
                    input
                        .events
                        .iter()
                        .any(|event| !matches!(event, egui::Event::Screenshot { .. }))
                });
            self.last_overlay_rect = Some(rect);
            // Screenshots and this idle wake only observe the readout; they do
            // not count as activity or keep renewing the idle deadline.
            if let Some(delay) = self.frame_rate.tick(ui.input(|input| input.time), activity) {
                ui.ctx().request_repaint_after(delay);
            }
            text = match self.frame_rate.fps {
                Some(fps) => format!("FPS: {fps:.1}"),
                None => "FPS: --".into(),
            };
        }
        if self.show_camera_parameters {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(
                &self
                    .camera_state
                    .format_orbit_parameters()
                    .replace(", distance=", "\ndistance=")
                    .replace(", target=", "\ntarget="),
            );
        }
        self.diagnostics.paint(ui, rect, text);
    }

    /// Replace displayed content and stop animation without recreating GL resources.
    pub fn render_scene(&mut self, scene: &Scene) {
        self.animation = None;
        self.interpolate_enabled = false;
        self.animation_start_time = None;
        self.auto_rotate_last_time = None;
        self.last_frame_id = None;
        self.camera_state = scene.camera_state.unwrap_or(CameraState::default());
        self.update_scene(scene);
    }

    /// Start a previously validated nonempty animation on the same renderer.
    pub fn play_animation(&mut self, animation: Animation) {
        self.render_scene(&animation.frames[0]);
        self.interpolate_enabled = animation.interpolate;
        self.animation = Some(animation);
    }

    // Repeated geometry updates must not undo interactive zoom.
    fn sync_projection(camera: &mut CameraState, previous: &mut Option<f32>, scene: &Scene) {
        let requested = scene.camera_state.and_then(|c| c.ortho_height);
        if requested != *previous {
            camera.ortho_height = requested;
            *previous = requested;
        }
    }

    pub fn update_scene(&mut self, scene: &Scene) {
        Self::sync_projection(
            &mut self.camera_state,
            &mut self.requested_ortho_height,
            scene,
        );
        self.diagnostic_activity = true;
        self.auto_rotate = scene.auto_rotate;
        self.shader.lock().update_scene(Some(scene), None);
    }

    pub fn transparent_background(&self) -> bool {
        self.shader.lock().transparent_background()
    }

    pub(crate) fn release_render_effects(&mut self, gl: &glow::Context) {
        self.shader.lock().release_render_effects(gl);
    }

    fn log_camera_parameters_if_changed(&mut self, ui: &egui::Ui) {
        if !self.camera_parameter_logging {
            return;
        }

        if !self
            .camera_state
            .is_visibly_different_from(&self.last_logged_camera_state)
        {
            return;
        }

        let now = ui.input(|i| i.time);
        if self
            .last_camera_log_time
            .is_some_and(|last| now - last < 0.2)
        {
            return;
        }

        self.logger.log(self.camera_state.format_orbit_parameters());
        self.last_logged_camera_state = self.camera_state;
        self.last_camera_log_time = Some(now);
    }
}

struct ScopedSilhouettes {
    styles: Vec<Silhouettes>,
    tags: [Vec<u32>; 3],
}

pub(super) struct Shader {
    sample_mask: Option<SampleMask>,
    program: Option<glow::Program>,
    program_bg: glow::Program,
    background_color_uniform: Option<glow::UniformLocation>,
    vao_bg: glow::VertexArray,
    program_sphere: Option<glow::Program>,
    program_stick: Option<glow::Program>,
    mesh_uniforms: Option<SceneUniforms>,
    sphere_uniforms: Option<SceneUniforms>,
    stick_uniforms: Option<SceneUniforms>,
    vao_mesh: Option<glow::VertexArray>,
    vao_sphere: Option<glow::VertexArray>,
    vao_stick: Option<glow::VertexArray>,
    camera_lighting: Lighting,
    vertex3d: Vec<Vertex3d>,
    indices: Vec<u32>,
    sphere_index_count: usize,
    stick_index_count: usize,
    background_color: Vec4,
    zoom_disabled: bool,
    depth_cue: DepthCue,
    scene_scale: f32,
    depth_cue_color: Vec3,
    silhouettes: Option<Silhouettes>,
    scoped_silhouettes: Option<ScopedSilhouettes>,
    silhouette_tags: [Option<glow::Buffer>; 3],
    silhouette_pass: Option<SilhouettePass>,
    pub(super) render_options: crate::RenderOptions,
    postprocess: Option<Postprocess>,
    multishadow: Option<Multishadow>,
    multishadow_pass: MultishadowPass,
    multishadow_dirty: bool,
    geometry_dirty: bool,
    scene_bounds: SceneBounds,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    sphere_vbo: glow::Buffer,
    sphere_ebo: glow::Buffer,
    stick_vbo: glow::Buffer,
    stick_ebo: glow::Buffer,
    sphere_instance_buffer: glow::Buffer,
    stick_instance_buffer: glow::Buffer,
    instance_groups: Option<InstanceGroups>,
    alpha_coverage: SceneAlphaCoverage,
    u_model: Mat4,
    u_normal_matrix: Mat3,
}

#[expect(unsafe_code)] // we need unsafe code to use glow
impl Shader {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) unsafe fn set_sample_mask(&mut self, address: *const std::ffi::c_void) {
        self.sample_mask = unsafe { SampleMask::from_address(address) };
    }
    #[allow(unsafe_op_in_unsafe_fn)]
    pub(super) unsafe fn compile_program(
        gl: &glow::Context,
        shader_version: egui_glow::ShaderVersion,
        label: &str,
        vertex_shader: &str,
        fragment_shader: &str,
    ) -> glow::Program {
        use glow::HasContext as _;

        let program = gl.create_program().expect("Cannot create program");
        let shaders = [
            (glow::VERTEX_SHADER, vertex_shader),
            (glow::FRAGMENT_SHADER, fragment_shader),
        ]
        .iter()
        .map(|(shader_type, shader_source)| {
            let shader = gl
                .create_shader(*shader_type)
                .expect("Cannot create shader");
            let source = if shader_source.starts_with("#version ") {
                (*shader_source).to_owned()
            } else {
                format!(
                    "{}\n{}",
                    shader_version.version_declaration(),
                    shader_source
                )
            };
            gl.shader_source(shader, &source);
            gl.compile_shader(shader);
            assert!(
                gl.get_shader_compile_status(shader),
                "Failed to compile {label} {shader_type}: {}",
                gl.get_shader_info_log(shader)
            );

            gl.attach_shader(program, shader);
            shader
        })
        .collect::<Vec<_>>();

        // The color and depth variants must address the same VAOs, even when
        // the depth program's linker eliminates unused attributes.
        for (index, name) in [
            "a_position",
            "a_normal",
            "a_color",
            "a_material",
            "i_position",
            "i_start",
            "i_end",
            "i_radius",
            "i_color",
            "i_material",
            "a_silhouette_style",
        ]
        .into_iter()
        .enumerate()
        {
            gl.bind_attrib_location(program, index as u32, name);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !shader_version.is_embedded() {
            gl.bind_frag_data_location(program, 0, "FragColor");
            gl.bind_frag_data_location(program, 1, "SilhouetteStyle");
        }
        gl.link_program(program);
        assert!(
            gl.get_program_link_status(program),
            "{}",
            gl.get_program_info_log(program)
        );

        for shader in shaders {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }

        program
    }

    pub(super) fn new(gl: &glow::Context, scene: &Scene) -> Option<Self> {
        use glow::HasContext as _;

        let shader_version = egui_glow::ShaderVersion::get(gl);
        let background_color = scene_background_color(scene);
        let default_color = Vec4::new(1.0, 1.0, 1.0, 1.0);

        unsafe {
            if !shader_version.is_new_shader_interface() {
                println!(
                    "Custom 3D painting hasn't been ported to {:?}",
                    shader_version
                );
                return None;
            }

            let (vertex_shader_bg, fragment_shader_bg) = (
                include_str!("./bg_vertex.glsl"),
                include_str!("./bg_fragment.glsl"),
            );

            let program_bg = Self::compile_program(
                gl,
                shader_version,
                "custom_3d_glow_bg",
                vertex_shader_bg,
                fragment_shader_bg,
            );
            let vao_bg = gl
                .create_vertex_array()
                .expect("Cannot create background vertex array");

            // =========================
            // 4.1 Generate sphere mesh template
            // =========================
            // let template_sphere = Sphere::get_or_generate_sphere_mesh_template(2);
            let template_sphere = Sphere::get_or_generate_icosphere_mesh_template(3);

            let vertex3d_sphere: Vec<Vertex3d> = template_sphere
                .vertices
                .iter()
                .enumerate()
                .map(|(i, pos)| Vertex3d {
                    position: *pos,
                    normal: template_sphere.normals[i],
                    color: default_color.into(),
                    material: [0.65, 0.0],
                })
                .collect();

            let indices_sphere: Vec<u32> = template_sphere.indices.clone();

            // =========================
            // 4.2 Generate stick mesh template
            // =========================
            let template_stick = Stick::get_or_generate_cylinder_mesh_template(2);
            let vertex3d_stick: Vec<Vertex3d> = template_stick
                .vertices
                .iter()
                .enumerate()
                .map(|(i, pos)| Vertex3d {
                    position: *pos,
                    normal: template_stick.normals[i],
                    color: default_color.into(),
                    material: [0.65, 0.0],
                })
                .collect();

            let indices_stick: Vec<u32> = template_stick.indices.clone();

            // =========================
            // 5. Create buffers
            // =========================
            let vbo = gl.create_buffer().expect("Cannot create vertex buffer");
            let ebo = gl.create_buffer().expect("Cannot create element buffer");

            let sphere_vbo = gl
                .create_buffer()
                .expect("Cannot create sphere vertex buffer");
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(sphere_vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&vertex3d_sphere),
                glow::STATIC_DRAW,
            );

            let sphere_ebo = gl
                .create_buffer()
                .expect("Cannot create sphere element buffer");
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(sphere_ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                bytemuck::cast_slice(&indices_sphere),
                glow::STATIC_DRAW,
            );

            let stick_instance_buffer = gl
                .create_buffer()
                .expect("Cannot create stick instance buffer");

            let stick_vbo = gl
                .create_buffer()
                .expect("Cannot create stick vertex buffer");
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(stick_vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&vertex3d_stick),
                glow::STATIC_DRAW,
            );

            let stick_ebo = gl
                .create_buffer()
                .expect("Cannot create stick element buffer");
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(stick_ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                bytemuck::cast_slice(&indices_stick),
                glow::STATIC_DRAW,
            );

            let sphere_instance_buffer = gl
                .create_buffer()
                .expect("Cannot create sphere instance buffer");

            // =========================
            // 8. Create shader instance struct
            // =========================
            let mut shader_instance = Self {
                sample_mask: None,
                program: None,
                program_bg,
                background_color_uniform: gl.get_uniform_location(program_bg, "background_color"),
                vao_bg,
                program_sphere: None,
                program_stick: None,
                mesh_uniforms: None,
                sphere_uniforms: None,
                stick_uniforms: None,
                vertex3d: vec![],
                indices: vec![],
                camera_lighting: Lighting::default(),
                vao_mesh: None,
                vao_sphere: None,
                vao_stick: None,
                sphere_instance_buffer,
                stick_instance_buffer,
                sphere_index_count: indices_sphere.len(),
                stick_index_count: indices_stick.len(),
                background_color,
                zoom_disabled: scene.zoom_disabled,
                depth_cue: scene.depth_cue,
                scene_scale: scene.scale,
                depth_cue_color: scene.depth_cue.color.unwrap_or(scene.background_color),
                silhouettes: scene
                    .silhouettes
                    .filter(|settings| settings.validate().is_ok()),
                scoped_silhouettes: None,
                silhouette_tags: [None; 3],
                silhouette_pass: None,
                multishadow: None,
                multishadow_pass: MultishadowPass::default(),
                render_options: crate::RenderOptions::default(),
                postprocess: None,
                multishadow_dirty: false,
                geometry_dirty: false,
                scene_bounds: SceneBounds::empty(),
                vbo,
                ebo,
                sphere_vbo,
                sphere_ebo,
                stick_vbo,
                stick_ebo,
                instance_groups: None,
                alpha_coverage: SceneAlphaCoverage::default(),
                u_model: scene.model_matrix(),
                u_normal_matrix: scene.normal_matrix(),
            };

            // =========================
            // 9. Update scene data
            // =========================
            shader_instance.update_scene(Some(scene), None);

            Some(shader_instance)
        }
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn ensure_mesh_pipeline(&mut self, gl: &glow::Context) {
        use glow::HasContext as _;

        if self.program.is_some() {
            return;
        }

        let shader_version = egui_glow::ShaderVersion::get(gl);
        let program = Self::compile_program(
            gl,
            shader_version,
            "custom_3d_glow",
            GeometryKind::Mesh.vertex_source(),
            include_str!("./fragment.glsl"),
        );

        let vao = gl
            .create_vertex_array()
            .expect("Cannot create mesh vertex array");
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));

        let pos_loc = gl.get_attrib_location(program, "a_position").unwrap();
        let normal_loc = gl.get_attrib_location(program, "a_normal").unwrap();
        let color_loc = gl.get_attrib_location(program, "a_color").unwrap();
        let material_loc = gl.get_attrib_location(program, "a_material").unwrap();
        let stride_vertex_3d = std::mem::size_of::<Vertex3d>() as i32;

        gl.enable_vertex_attrib_array(pos_loc);
        gl.vertex_attrib_pointer_f32(pos_loc, 3, glow::FLOAT, false, stride_vertex_3d, 0);
        gl.enable_vertex_attrib_array(normal_loc);
        gl.vertex_attrib_pointer_f32(normal_loc, 3, glow::FLOAT, false, stride_vertex_3d, 3 * 4);
        gl.enable_vertex_attrib_array(color_loc);
        gl.vertex_attrib_pointer_f32(color_loc, 4, glow::FLOAT, false, stride_vertex_3d, 6 * 4);
        gl.enable_vertex_attrib_array(material_loc);
        gl.vertex_attrib_pointer_f32(
            material_loc,
            2,
            glow::FLOAT,
            false,
            stride_vertex_3d,
            10 * 4,
        );
        gl.bind_vertex_array(None);

        self.mesh_uniforms = Some(SceneUniforms::new(gl, program));
        self.program = Some(program);
        self.vao_mesh = Some(vao);
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn ensure_sphere_pipeline(&mut self, gl: &glow::Context) {
        use glow::HasContext as _;

        if self.program_sphere.is_some() {
            return;
        }

        let shader_version = egui_glow::ShaderVersion::get(gl);
        let program = Self::compile_program(
            gl,
            shader_version,
            "custom_3d_glow_sphere",
            GeometryKind::Sphere.vertex_source(),
            include_str!("./fragment.glsl"),
        );

        let vao = gl
            .create_vertex_array()
            .expect("Cannot create sphere vertex array");
        gl.bind_vertex_array(Some(vao));

        let pos_loc = gl.get_attrib_location(program, "a_position").unwrap();
        let normal_loc = gl.get_attrib_location(program, "a_normal").unwrap();
        let i_pos_loc = gl.get_attrib_location(program, "i_position").unwrap();
        let i_radius_loc = gl.get_attrib_location(program, "i_radius").unwrap();
        let i_color_loc = gl.get_attrib_location(program, "i_color").unwrap();
        let i_material_loc = gl.get_attrib_location(program, "i_material").unwrap();
        let stride_vertex_3d = std::mem::size_of::<Vertex3d>() as i32;

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sphere_vbo));
        gl.enable_vertex_attrib_array(pos_loc);
        gl.vertex_attrib_pointer_f32(pos_loc, 3, glow::FLOAT, false, stride_vertex_3d, 0);
        gl.enable_vertex_attrib_array(normal_loc);
        gl.vertex_attrib_pointer_f32(normal_loc, 3, glow::FLOAT, false, stride_vertex_3d, 3 * 4);

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sphere_instance_buffer));
        let stride_instance = std::mem::size_of::<SphereInstance>() as i32;
        gl.enable_vertex_attrib_array(i_pos_loc);
        gl.vertex_attrib_pointer_f32(i_pos_loc, 3, glow::FLOAT, false, stride_instance, 0);
        gl.vertex_attrib_divisor(i_pos_loc, 1);
        gl.enable_vertex_attrib_array(i_radius_loc);
        gl.vertex_attrib_pointer_f32(i_radius_loc, 1, glow::FLOAT, false, stride_instance, 3 * 4);
        gl.vertex_attrib_divisor(i_radius_loc, 1);
        gl.enable_vertex_attrib_array(i_color_loc);
        gl.vertex_attrib_pointer_f32(i_color_loc, 4, glow::FLOAT, false, stride_instance, 4 * 4);
        gl.vertex_attrib_divisor(i_color_loc, 1);
        gl.enable_vertex_attrib_array(i_material_loc);
        gl.vertex_attrib_pointer_f32(
            i_material_loc,
            2,
            glow::FLOAT,
            false,
            stride_instance,
            8 * 4,
        );
        gl.vertex_attrib_divisor(i_material_loc, 1);

        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.sphere_ebo));
        gl.bind_vertex_array(None);

        self.sphere_uniforms = Some(SceneUniforms::new(gl, program));
        self.program_sphere = Some(program);
        self.vao_sphere = Some(vao);
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn ensure_stick_pipeline(&mut self, gl: &glow::Context) {
        use glow::HasContext as _;

        if self.program_stick.is_some() {
            return;
        }

        let shader_version = egui_glow::ShaderVersion::get(gl);
        let program = Self::compile_program(
            gl,
            shader_version,
            "custom_3d_glow_stick",
            GeometryKind::Stick.vertex_source(),
            include_str!("./fragment.glsl"),
        );

        let vao = gl
            .create_vertex_array()
            .expect("Cannot create stick vertex array");
        gl.bind_vertex_array(Some(vao));

        let pos_a_position = gl.get_attrib_location(program, "a_position").unwrap();
        let normal_a_position = gl.get_attrib_location(program, "a_normal").unwrap();
        let instance_i_start = gl.get_attrib_location(program, "i_start").unwrap();
        let instance_i_end = gl.get_attrib_location(program, "i_end").unwrap();
        let instance_i_radius = gl.get_attrib_location(program, "i_radius").unwrap();
        let instance_i_color = gl.get_attrib_location(program, "i_color").unwrap();
        let instance_i_material = gl.get_attrib_location(program, "i_material").unwrap();
        let stride_vertex_3d = std::mem::size_of::<Vertex3d>() as i32;

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.stick_vbo));
        gl.enable_vertex_attrib_array(pos_a_position);
        gl.vertex_attrib_pointer_f32(pos_a_position, 3, glow::FLOAT, false, stride_vertex_3d, 0);
        gl.vertex_attrib_divisor(pos_a_position, 0);
        gl.enable_vertex_attrib_array(normal_a_position);
        gl.vertex_attrib_pointer_f32(
            normal_a_position,
            3,
            glow::FLOAT,
            false,
            stride_vertex_3d,
            3 * 4,
        );
        gl.vertex_attrib_divisor(normal_a_position, 0);

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.stick_instance_buffer));
        let stride_instance = std::mem::size_of::<StickInstance>() as i32;
        gl.enable_vertex_attrib_array(instance_i_start);
        gl.vertex_attrib_pointer_f32(instance_i_start, 3, glow::FLOAT, false, stride_instance, 0);
        gl.vertex_attrib_divisor(instance_i_start, 1);
        gl.enable_vertex_attrib_array(instance_i_end);
        gl.vertex_attrib_pointer_f32(
            instance_i_end,
            3,
            glow::FLOAT,
            false,
            stride_instance,
            3 * 4,
        );
        gl.vertex_attrib_divisor(instance_i_end, 1);
        gl.enable_vertex_attrib_array(instance_i_radius);
        gl.vertex_attrib_pointer_f32(
            instance_i_radius,
            1,
            glow::FLOAT,
            false,
            stride_instance,
            6 * 4,
        );
        gl.vertex_attrib_divisor(instance_i_radius, 1);
        gl.enable_vertex_attrib_array(instance_i_color);
        gl.vertex_attrib_pointer_f32(
            instance_i_color,
            4,
            glow::FLOAT,
            false,
            stride_instance,
            7 * 4,
        );
        gl.vertex_attrib_divisor(instance_i_color, 1);
        gl.enable_vertex_attrib_array(instance_i_material);
        gl.vertex_attrib_pointer_f32(
            instance_i_material,
            2,
            glow::FLOAT,
            false,
            stride_instance,
            11 * 4,
        );
        gl.vertex_attrib_divisor(instance_i_material, 1);

        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.stick_ebo));
        gl.bind_vertex_array(None);

        self.stick_uniforms = Some(SceneUniforms::new(gl, program));
        self.program_stick = Some(program);
        self.vao_stick = Some(vao);
    }

    fn update_scene(&mut self, scene_opt: Option<&Scene>, _static_scene_opt: Option<&Scene>) {
        let scene = if let Some(scene_data) = scene_opt {
            scene_data
        } else {
            return;
        };

        self.background_color = scene_background_color(scene);
        self.zoom_disabled = scene.zoom_disabled;
        self.depth_cue = scene.depth_cue;
        self.scene_scale = scene.scale;
        self.depth_cue_color = scene.depth_cue.color.unwrap_or(scene.background_color);
        self.silhouettes = scene
            .silhouettes
            .filter(|settings| settings.validate().is_ok());
        self.multishadow = scene
            .multishadow
            .filter(|settings| settings.validate().is_ok());
        self.multishadow_dirty = true;
        self.geometry_dirty = true;
        self.u_model = scene.model_matrix();
        self.u_normal_matrix = scene.normal_matrix();
        self.vertex3d.clear();
        self.indices.clear();
        self.alpha_coverage = SceneAlphaCoverage::default();
        self.scene_bounds = SceneBounds::empty();

        let instance_groups = self.collect_geometry(scene);

        for vertex in &self.vertex3d {
            self.alpha_coverage.meshes.include(vertex.color[3]);
            self.scene_bounds.include_point(vertex.position);
        }

        for sphere in &instance_groups.spheres {
            self.alpha_coverage.spheres.include(sphere.color[3]);
            self.scene_bounds
                .include_sphere(Vec3::from(sphere.position), sphere.radius);
        }
        for stick in &instance_groups.sticks {
            self.alpha_coverage.sticks.include(stick.color[3]);
            let radius = Vec3::splat(stick.radius.max(0.0));
            let start = Vec3::from(stick.start);
            let end = Vec3::from(stick.end);
            self.scene_bounds.include_point(start - radius);
            self.scene_bounds.include_point(start + radius);
            self.scene_bounds.include_point(end - radius);
            self.scene_bounds.include_point(end + radius);
        }
        self.instance_groups = Some(instance_groups);

        // A scene without explicit lights owns the default lighting, even
        // when the renderer was previously used for a flat-lit scene.
        self.camera_lighting = scene.camera_lights.clone().unwrap_or_default();
    }

    fn collect_geometry(&mut self, scene: &Scene) -> InstanceGroups {
        let shapes = scene.named_shapes.values().chain(&scene.unnamed_shapes);
        let mut effective_styles = shapes.clone().map(|shape| {
            shape
                .silhouette_settings()
                .or(self.silhouettes)
                .filter(|settings| settings.width > 0.0)
        });
        let first = effective_styles.next().unwrap_or(None);
        // Equal effective styles need neither per-vertex tags nor a style texture.
        // Include unstyled occluders and explicit width-zero overrides in the comparison.
        let uniform = effective_styles.all(|settings| settings == first);
        if uniform {
            self.silhouettes = first;
            self.scoped_silhouettes = None;
            use rayon::prelude::*;
            // Keep the existing parallel batch order, borrowing Display geometry.
            let (named, unnamed): (Vec<_>, Vec<_>) = rayon::join(
                || {
                    scene
                        .named_shapes
                        .par_iter()
                        .map(|(_, shape)| shape.render_mesh(scene.scale))
                        .collect()
                },
                || {
                    scene
                        .unnamed_shapes
                        .par_iter()
                        .map(|shape| shape.render_mesh(scene.scale))
                        .collect()
                },
            );
            self.vertex3d.reserve(
                named
                    .iter()
                    .chain(&unnamed)
                    .map(|(mesh, _)| mesh.vertices.len())
                    .sum(),
            );
            self.indices.reserve(
                named
                    .iter()
                    .chain(&unnamed)
                    .map(|(mesh, _)| mesh.indices.len())
                    .sum(),
            );
            for (mesh, scale) in named.into_iter().chain(unnamed) {
                self.append_mesh(&mesh, scale);
            }
            return scene.get_instances_grouped();
        }

        // Tag zero is the scene default. Only explicitly styled shapes need their own entry.
        let mut scopes = ScopedSilhouettes {
            styles: vec![self.silhouettes.unwrap_or(Silhouettes {
                width: 0.0,
                ..Silhouettes::default()
            })],
            tags: std::array::from_fn(|_| Vec::new()),
        };
        let mut groups = InstanceGroups::default();
        for shape in shapes {
            let tag = if let Some(settings) = shape.silhouette_settings() {
                scopes.styles.push(settings);
                (scopes.styles.len() - 1) as u32
            } else {
                0
            };
            let (mesh, scale) = shape.render_mesh(scene.scale);
            self.append_mesh(&mesh, scale);
            shape.append_instances(scene.scale, &mut groups);
            // Tags use the same batching order as the uploaded render geometry.
            for (tags, len) in scopes.tags.iter_mut().zip([
                self.vertex3d.len(),
                groups.spheres.len(),
                groups.sticks.len(),
            ]) {
                tags.resize(len, tag);
            }
        }
        self.scoped_silhouettes = Some(scopes);
        groups
    }

    fn append_mesh(&mut self, mesh: &MeshData, scale: f32) {
        let offset = self.vertex3d.len() as u32;
        self.vertex3d
            .extend(mesh.vertices.iter().enumerate().map(|(i, pos)| {
                Vertex3d {
                    position: *pos * scale,
                    normal: mesh.normals[i],
                    color: mesh
                        .colors
                        .as_ref()
                        .map(|colors| colors[i].into())
                        .unwrap_or([1.0; 4]),
                    material: mesh
                        .material_params
                        .as_ref()
                        .and_then(|params| params.get(i).copied())
                        .unwrap_or([0.65, 0.0]),
                }
            }));
        self.indices
            .extend(mesh.indices.iter().map(|&index| index + offset));
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn prepare_scene_geometry(&mut self, gl: &glow::Context) {
        use glow::HasContext as _;

        if !self.geometry_dirty {
            return;
        }
        self.geometry_dirty = false;

        if !self.indices.is_empty() {
            self.ensure_mesh_pipeline(gl);
            gl.bind_vertex_array(self.vao_mesh);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&self.vertex3d),
                glow::DYNAMIC_DRAW,
            );
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                bytemuck::cast_slice(&self.indices),
                glow::DYNAMIC_DRAW,
            );
        }

        let has_spheres = self
            .instance_groups
            .as_ref()
            .is_some_and(|groups| !groups.spheres.is_empty());
        if has_spheres {
            self.ensure_sphere_pipeline(gl);
            let spheres = &self.instance_groups.as_ref().unwrap().spheres;
            gl.bind_vertex_array(self.vao_sphere);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sphere_instance_buffer));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(spheres),
                glow::DYNAMIC_DRAW,
            );
        }

        let has_sticks = self
            .instance_groups
            .as_ref()
            .is_some_and(|groups| !groups.sticks.is_empty());
        if has_sticks {
            self.ensure_stick_pipeline(gl);
            let sticks = &self.instance_groups.as_ref().unwrap().sticks;
            gl.bind_vertex_array(self.vao_stick);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.stick_instance_buffer));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(sticks),
                glow::DYNAMIC_DRAW,
            );
        }

        gl.vertex_attrib_4_u32(SILHOUETTE_ATTRIBUTE, 0, 0, 0, 1);
        for (index, vao) in [self.vao_mesh, self.vao_sphere, self.vao_stick]
            .into_iter()
            .enumerate()
        {
            let Some(vao) = vao else { continue };
            let buffer = &mut self.silhouette_tags[index];
            if let Some(scopes) = &self.scoped_silhouettes {
                let buffer = buffer.get_or_insert_with(|| {
                    gl.create_buffer().expect("Cannot create silhouette tags")
                });
                gl.bind_vertex_array(Some(vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(*buffer));
                gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    bytemuck::cast_slice(&scopes.tags[index]),
                    glow::DYNAMIC_DRAW,
                );
                gl.enable_vertex_attrib_array(SILHOUETTE_ATTRIBUTE);
                gl.vertex_attrib_pointer_i32(
                    SILHOUETTE_ATTRIBUTE,
                    1,
                    glow::UNSIGNED_INT,
                    size_of::<u32>() as i32,
                    0,
                );
                gl.vertex_attrib_divisor(SILHOUETTE_ATTRIBUTE, u32::from(index != 0));
            } else if let Some(buffer) = buffer.take() {
                gl.bind_vertex_array(Some(vao));
                gl.disable_vertex_attrib_array(SILHOUETTE_ATTRIBUTE);
                gl.delete_buffer(buffer);
            }
        }
        gl.bind_vertex_array(None);
    }

    fn geometry_draws(&self) -> [Option<GeometryDraw>; 3] {
        let spheres = self
            .instance_groups
            .as_ref()
            .map_or(0, |groups| groups.spheres.len());
        let sticks = self
            .instance_groups
            .as_ref()
            .map_or(0, |groups| groups.sticks.len());
        [
            self.vao_mesh
                .filter(|_| !self.indices.is_empty())
                .map(|vao| GeometryDraw {
                    kind: GeometryKind::Mesh,
                    vao,
                    indices: self.indices.len() as i32,
                    instances: None,
                    coverage: self.alpha_coverage.meshes,
                }),
            self.vao_sphere
                .filter(|_| spheres != 0)
                .map(|vao| GeometryDraw {
                    kind: GeometryKind::Sphere,
                    vao,
                    indices: self.sphere_index_count as i32,
                    instances: Some((spheres as i32, self.sphere_instance_buffer)),
                    coverage: self.alpha_coverage.spheres,
                }),
            self.vao_stick
                .filter(|_| sticks != 0)
                .map(|vao| GeometryDraw {
                    kind: GeometryKind::Stick,
                    vao,
                    indices: self.stick_index_count as i32,
                    instances: Some((sticks as i32, self.stick_instance_buffer)),
                    coverage: self.alpha_coverage.sticks,
                }),
        ]
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn set_scene_uniforms(
        &self,
        gl: &glow::Context,
        program: glow::Program,
        uniforms: &SceneUniforms,
        u_view: Mat4,
        u_projection: Mat4,
        u_view_pos: Vec3,
        light_dir_world: Vec3,
        light_color: Vec3,
        light_intensity: f32,
        ambient_light_color: Vec3,
        ambient_light_intensity: f32,
        diffuse_light_intensity: f32,
        specular_light_intensity: f32,
        depth_cue_range: [f32; 2],
        pass: SceneRenderPass,
    ) {
        use glow::HasContext as _;

        gl.use_program(Some(program));
        gl.uniform_matrix_4_f32_slice(uniforms.model.as_ref(), false, self.u_model.as_ref());
        gl.uniform_matrix_4_f32_slice(uniforms.view.as_ref(), false, u_view.as_ref());
        gl.uniform_matrix_4_f32_slice(uniforms.projection.as_ref(), false, u_projection.as_ref());
        gl.uniform_matrix_3_f32_slice(
            uniforms.normal_matrix.as_ref(),
            false,
            self.u_normal_matrix.as_ref(),
        );
        gl.uniform_3_f32_slice(uniforms.light_pos.as_ref(), light_dir_world.as_ref());
        // Homogeneous eye: point for perspective, parallel direction for orthographic.
        let eye = if u_projection.w_axis.w == 1.0 {
            u_view.row(2).truncate().extend(0.0)
        } else {
            u_view_pos.extend(1.0)
        };
        gl.uniform_4_f32_slice(uniforms.view_pos.as_ref(), eye.as_ref());
        gl.uniform_3_f32_slice(uniforms.light_color.as_ref(), light_color.as_ref());
        gl.uniform_1_f32(uniforms.light_intensity.as_ref(), light_intensity);
        gl.uniform_3_f32_slice(
            uniforms.ambient_light_color.as_ref(),
            ambient_light_color.as_ref(),
        );
        gl.uniform_1_f32(
            uniforms.ambient_light_intensity.as_ref(),
            ambient_light_intensity,
        );
        gl.uniform_1_f32(
            uniforms.diffuse_light_intensity.as_ref(),
            diffuse_light_intensity,
        );
        gl.uniform_1_f32(
            uniforms.specular_light_intensity.as_ref(),
            specular_light_intensity,
        );
        gl.uniform_1_i32(uniforms.render_pass.as_ref(), pass as i32);
        gl.uniform_1_i32(
            uniforms.depth_cue_enabled.as_ref(),
            i32::from(
                self.depth_cue.enabled
                    && depth_cue_range.iter().all(|v| v.is_finite())
                    && depth_cue_range[0] < depth_cue_range[1],
            ),
        );
        gl.uniform_3_f32_slice(
            uniforms.depth_cue_color.as_ref(),
            self.depth_cue_color.as_ref(),
        );
        gl.uniform_2_f32_slice(uniforms.depth_cue_range.as_ref(), &depth_cue_range);
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn draw_scene_pass(
        &self,
        gl: &glow::Context,
        u_view: Mat4,
        u_projection: Mat4,
        u_view_pos: Vec3,
        light_dir_world: Vec3,
        light_color: Vec3,
        light_intensity: f32,
        ambient_light_color: Vec3,
        ambient_light_intensity: f32,
        diffuse_light_intensity: f32,
        specular_light_intensity: f32,
        depth_cue_range: [f32; 2],
        pass: SceneRenderPass,
    ) {
        let programs = [
            (self.program, self.mesh_uniforms.as_ref()),
            (self.program_sphere, self.sphere_uniforms.as_ref()),
            (self.program_stick, self.stick_uniforms.as_ref()),
        ];
        for draw in self.geometry_draws().into_iter().flatten() {
            if !draw.coverage.is_drawn_in(pass) {
                continue;
            }
            let shadow_program = if matches!(pass, SceneRenderPass::TransparentDepth) {
                None
            } else {
                self.multishadow_pass.lighting_program(draw.kind)
            };
            let (program, uniforms) = shadow_program.unwrap_or_else(|| {
                let (program, uniforms) = programs[draw.kind as usize];
                (program.unwrap(), uniforms.unwrap())
            });
            self.set_scene_uniforms(
                gl,
                program,
                uniforms,
                u_view,
                u_projection,
                u_view_pos,
                light_dir_world,
                light_color,
                light_intensity,
                ambient_light_color,
                ambient_light_intensity,
                diffuse_light_intensity,
                specular_light_intensity,
                depth_cue_range,
                pass,
            );
            if shadow_program.is_some() {
                self.multishadow_pass.set_uniforms(gl, draw.kind);
            }
            draw.draw(gl);
        }
    }

    pub(super) fn paint(
        &mut self,
        gl: &glow::Context,
        aspect_ratio: f32,
        camera_state: &CameraState,
        pixels_per_point: f32,
        multisample: bool,
        destination: Destination,
    ) {
        use glow::HasContext as _;
        if self.render_options == crate::RenderOptions::default() {
            if let Some(pass) = self.postprocess.take() {
                unsafe {
                    pass.delete(gl);
                }
            }
            self.paint_scene(
                gl,
                aspect_ratio,
                camera_state,
                pixels_per_point,
                multisample,
                destination,
            );
            return;
        }
        let [_, _, width, height] = destination.viewport;
        if width <= 0 || height <= 0 {
            return;
        }
        unsafe {
            destination.restore(gl);
            let samples = gl.get_parameter_i32(glow::SAMPLES).max(1);
            let mut scissor = [0; 4];
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);
            let mut pass = self
                .postprocess
                .take()
                .unwrap_or_else(|| Postprocess::new(gl));
            match pass.prepare(gl, [width, height], self.render_options, samples) {
                Ok(target) => {
                    target.restore(gl);
                    self.paint_scene(
                        gl,
                        aspect_ratio,
                        camera_state,
                        pixels_per_point * self.render_options.render_scale,
                        multisample,
                        target,
                    );
                    gl.scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
                    pass.finish(gl, self.vao_bg, &destination);
                }
                Err(error) => crate::RustLogger.error(format!("Viewer render options: {error}")),
            }
            destination.restore(gl);
            self.postprocess = Some(pass);
        }
    }

    fn paint_scene(
        &mut self,
        gl: &glow::Context,
        aspect_ratio: f32,
        camera_state: &CameraState,
        pixels_per_point: f32,
        multisample: bool,
        destination: Destination,
    ) {
        let (u_view, mut u_projection, u_view_pos) = camera_state.matrices(aspect_ratio);

        use glow::HasContext as _;

        let directional = self
            .camera_lighting
            .directionals
            .as_ref()
            .cloned()
            .unwrap_or_else(Lighting::default_directional);
        let light_dir_cam_space = directional.direction;
        let light_color_cam_space = directional.color;
        let light_intensity = directional.intensity;
        let diffuse_light_intensity = directional.diffuse;
        let specular_light_intensity = directional.specular;
        let ambient_light_color = self.camera_lighting.ambient.color;
        let ambient_light_intensity = self.camera_lighting.ambient.intensity;
        let rot = Mat3::from_mat4(u_view);
        let light_dir_world = rot.transpose() * light_dir_cam_space;
        let depth_cue_range =
            self.scene_bounds
                .depth_range(self.u_model, u_view, self.depth_cue, self.scene_scale);

        unsafe {
            self.prepare_scene_geometry(gl);
            if std::mem::take(&mut self.multishadow_dirty) {
                if let Some(settings) = self.multishadow.filter(|_| !self.scene_bounds.is_empty()) {
                    let draws = self.geometry_draws();
                    let center = (self.scene_bounds.min + self.scene_bounds.max) * 0.5;
                    let radius = (self.scene_bounds.max - center).length();
                    if radius > 0.0 && radius.is_finite() {
                        if let Err(error) = self.multishadow_pass.rebuild(
                            gl,
                            &destination,
                            settings,
                            center,
                            radius,
                            &draws,
                        ) {
                            crate::RustLogger.warn(error);
                        }
                    } else {
                        self.multishadow_pass.release_atlas(gl);
                    }
                } else {
                    self.multishadow_pass.release_atlas(gl);
                }
            }

            let styles = self
                .scoped_silhouettes
                .as_ref()
                .map_or(&[][..], |scope| scope.styles.as_slice());
            let silhouette =
                if self.silhouettes.is_some() || styles.iter().any(|style| style.width > 0.0) {
                    let pass = self
                        .silhouette_pass
                        .get_or_insert_with(|| SilhouettePass::new(gl, self.sample_mask));
                    match pass.begin(gl, &destination, styles) {
                        Ok(true) => {
                            let clip = self.scene_bounds.silhouette_clip(self.u_model, u_view);
                            u_projection = camera_state.fitted_projection(aspect_ratio, clip);
                            Some(clip[1] - clip[0])
                        }
                        Ok(false) => return,
                        Err(error) => {
                            crate::RustLogger.warn(error);
                            None
                        }
                    }
                } else {
                    if let Some(pass) = &mut self.silhouette_pass {
                        pass.release(gl);
                    }
                    None
                };

            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            gl.disable(glow::BLEND);
            gl.enable(glow::CULL_FACE);
            gl.cull_face(glow::BACK);
            gl.front_face(glow::CCW);

            gl.enable(glow::DEPTH_TEST);
            #[cfg(not(target_arch = "wasm32"))]
            if multisample {
                gl.enable(glow::MULTISAMPLE);
            } else {
                gl.disable(glow::MULTISAMPLE);
            }

            if self.transparent_background() {
                gl.clear_color(0.0, 0.0, 0.0, 0.0);
            }
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            // === 绘制背景 ===
            gl.disable(glow::DEPTH_TEST); // ✅ 背景不需要深度
            gl.use_program(Some(self.program_bg));
            gl.bind_vertex_array(Some(self.vao_bg));
            gl.uniform_4_f32_slice(
                self.background_color_uniform.as_ref(),
                self.background_color.as_ref(),
            );
            gl.draw_arrays(glow::TRIANGLES, 0, 6);
            gl.bind_vertex_array(None);

            // === 绘制场景 ===
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            self.multishadow_pass.bind(gl);
            let silhouette_pass = silhouette.map(|_| self.silhouette_pass.as_ref().unwrap());
            if let Some(pass) = silhouette_pass {
                pass.write_style_tags(gl, false);
            }

            self.draw_scene_pass(
                gl,
                u_view,
                u_projection,
                u_view_pos,
                light_dir_world,
                light_color_cam_space,
                light_intensity,
                ambient_light_color,
                ambient_light_intensity,
                diffuse_light_intensity,
                specular_light_intensity,
                depth_cue_range,
                SceneRenderPass::Opaque,
            );

            if self.alpha_coverage.has_transparent() {
                if let Some(depth_span) = silhouette.filter(|_| self.alpha_coverage.has_opaque()) {
                    // Leave opaque edges visible through the transparent layer.
                    silhouette_pass.unwrap().draw_edges(
                        gl,
                        self.vao_bg,
                        self.silhouettes,
                        u_projection,
                        depth_span,
                        pixels_per_point,
                    );
                }
                // ChimeraX-style single-layer transparency: first record only
                // the nearest transparent depth, then shade that exact layer.
                let write_tags =
                    silhouette_pass.is_some_and(|pass| pass.write_style_tags(gl, true));
                gl.color_mask(write_tags, write_tags, write_tags, write_tags);
                gl.disable(glow::BLEND);
                gl.depth_func(glow::LESS);
                self.draw_scene_pass(
                    gl,
                    u_view,
                    u_projection,
                    u_view_pos,
                    light_dir_world,
                    light_color_cam_space,
                    light_intensity,
                    ambient_light_color,
                    ambient_light_intensity,
                    diffuse_light_intensity,
                    specular_light_intensity,
                    depth_cue_range,
                    SceneRenderPass::TransparentDepth,
                );

                gl.color_mask(true, true, true, true);
                if let Some(pass) = silhouette_pass {
                    pass.use_color_only(gl);
                }
                gl.depth_func(glow::LEQUAL);
                gl.enable(glow::BLEND);
                gl.blend_func_separate(
                    glow::SRC_ALPHA,
                    glow::ONE_MINUS_SRC_ALPHA,
                    glow::ONE,
                    glow::ONE_MINUS_SRC_ALPHA,
                );
                self.draw_scene_pass(
                    gl,
                    u_view,
                    u_projection,
                    u_view_pos,
                    light_dir_world,
                    light_color_cam_space,
                    light_intensity,
                    ambient_light_color,
                    ambient_light_intensity,
                    diffuse_light_intensity,
                    specular_light_intensity,
                    depth_cue_range,
                    SceneRenderPass::TransparentColor,
                );

                gl.disable(glow::BLEND);
                gl.depth_func(glow::LESS);
            }

            self.multishadow_pass.unbind(gl);

            if let Some(depth_span) = silhouette {
                let pass = silhouette_pass.unwrap();
                pass.draw_edges(
                    gl,
                    self.vao_bg,
                    self.silhouettes,
                    u_projection,
                    depth_span,
                    pixels_per_point,
                );
                pass.finish(gl, self.vao_bg, destination);
            }

            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    pub(super) fn set_background_color(&mut self, background_color: Vec4) {
        self.background_color = background_color;
    }

    pub(super) fn release_render_effects(&mut self, gl: &glow::Context) {
        use glow::HasContext as _;

        unsafe {
            std::mem::take(&mut self.multishadow_pass).destroy(gl);
            if let Some(pass) = self.silhouette_pass.take() {
                pass.destroy(gl);
            }
            if let Some(pass) = self.postprocess.take() {
                pass.delete(gl);
            }
            for buffer in self.silhouette_tags.iter_mut().filter_map(Option::take) {
                gl.delete_buffer(buffer);
            }
        }
    }

    pub(super) fn transparent_background(&self) -> bool {
        self.background_color.w <= 0.0
    }

    pub(super) fn zoom_disabled(&self) -> bool {
        self.zoom_disabled
    }
}

fn scene_background_color(scene: &Scene) -> Vec4 {
    if scene.transparent_background {
        Vec4::ZERO
    } else {
        scene.background_color.extend(1.0)
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct CameraState {
    pub target: Vec3,
    pub distance: f32,
    pub rotation: Quat,
    pub fov: f32,
    #[serde(default)]
    pub ortho_height: Option<f32>,
}

impl CameraState {
    pub fn new(distance: f32) -> Self {
        Self {
            target: Vec3::ZERO,
            distance,
            rotation: Quat::IDENTITY, // no rotation
            fov: 15.0,
            ortho_height: None,
        }
    }

    pub fn from_orbit_angles(
        azimuth: f32,
        elevation: f32,
        roll: f32,
        distance: f32,
        target: [f32; 3],
        fov: f32,
    ) -> Self {
        let rotation = Quat::from_rotation_y(azimuth.to_radians())
            * Quat::from_rotation_x(elevation.to_radians())
            * Quat::from_rotation_z(roll.to_radians());

        Self {
            target: Vec3::from(target),
            distance,
            rotation: rotation.normalize(),
            fov,
            ortho_height: None,
        }
    }

    // The shader converts depth back to eye units, so comparing against
    // depth_jump * (far - near) is equivalent to ChimeraX's near/far correction.
    fn fitted_projection(&self, aspect: f32, [near, far]: [f32; 2]) -> Mat4 {
        use glam::camera::rh::proj::opengl;
        if let Some(height) = self.ortho_height {
            let h = height * 0.5;
            let w = h * aspect;
            opengl::orthographic(-w, w, -h, h, near, far)
        } else {
            opengl::perspective(self.fov.to_radians(), aspect, near, far)
        }
    }

    pub fn matrices(&self, aspect: f32) -> (Mat4, Mat4, Vec3) {
        // Camera looks down -Z in local space
        let local_forward = Vec3::new(0.0, 0.0, -1.0);

        // Rotate the forward vector into world space
        let dir = self.rotation * local_forward;

        // Compute camera position
        let view_pos = self.target - dir * self.distance;

        // Up vector also comes from quaternion
        let up = self.rotation * Vec3::Y;

        let view = glam::camera::rh::view::look_at_mat4(view_pos, view_pos + dir, up);
        // Use the full GL depth range for orthographic views. Preserve legacy perspective Z.
        let projection = if let Some(height) = self.ortho_height {
            let h = height * 0.5;
            let w = h * aspect;
            glam::camera::rh::proj::opengl::orthographic(-w, w, -h, h, 0.1, 2000.0)
        } else {
            glam::camera::rh::proj::directx::perspective(self.fov.to_radians(), aspect, 0.1, 2000.0)
        };

        (view, projection, view_pos)
    }

    pub fn rotate(&mut self, drag: Vec2) {
        // 灵敏度，可按需调整
        let sensitivity = 0.005;

        // 把屏幕拖动转换为两个角度
        let angle_x = -drag.x * sensitivity; // 水平：左右拖动
        let angle_y = -drag.y * sensitivity; // 垂直：上下拖动

        // 计算相机在世界空间的局部轴（world-space）
        // camera_right_world = rotation * X
        // camera_up_world    = rotation * Y
        let camera_right = self.rotation * Vec3::X;
        let camera_up = self.rotation * Vec3::Y;

        // 以相机的本地轴作为旋转轴，构造增量四元数（注意顺序）
        // 先绕相机的 up（左右拖动），再绕相机的 right（上下拖动）
        let q_yaw = Quat::from_axis_angle(camera_up, angle_x);
        let q_pitch = Quat::from_axis_angle(camera_right, angle_y);

        // 把“这次拖动产生的旋转” 先作用于现有旋转：）
        self.rotation = (q_yaw * q_pitch) * self.rotation;

        self.rotation = self.rotation.normalize();
    }

    pub fn rotate_by_degrees(&mut self, azimuth_delta: f32, elevation_delta: f32, roll_delta: f32) {
        let delta = Quat::from_rotation_y(azimuth_delta.to_radians())
            * Quat::from_rotation_x(elevation_delta.to_radians())
            * Quat::from_rotation_z(roll_delta.to_radians());

        self.rotation = (delta * self.rotation).normalize();
    }

    pub fn rotate_horizontally_by_degrees(&mut self, degrees: f32) {
        let camera_up = self.rotation * Vec3::Y;
        let delta = Quat::from_axis_angle(camera_up, degrees.to_radians());
        self.rotation = (delta * self.rotation).normalize();
    }

    pub fn orbit_angles_degrees(&self) -> (f32, f32, f32) {
        let (azimuth, elevation, roll) = self.rotation.to_euler(EulerRot::YXZ);
        (
            normalize_degrees(azimuth.to_degrees()),
            normalize_degrees(elevation.to_degrees()),
            normalize_degrees(roll.to_degrees()),
        )
    }

    pub fn format_orbit_parameters(&self) -> String {
        let (azimuth, elevation, roll) = self.orbit_angles_degrees();
        let mut parameters = format!(
            "camera: azimuth={:.3}, elevation={:.3}, roll={:.3}, distance={:.3}, target=[{:.3}, {:.3}, {:.3}], fov={:.3}",
            azimuth,
            elevation,
            roll,
            self.distance,
            self.target.x,
            self.target.y,
            self.target.z,
            self.fov
        );
        if let Some(height) = self.ortho_height {
            parameters.push_str(&format!(", orthographic=True, ortho_height={height}"));
        }
        parameters
    }

    fn is_visibly_different_from(&self, other: &Self) -> bool {
        self.ortho_height != other.ortho_height
            || (self.target - other.target).length_squared() > 1.0e-8
            || (self.distance - other.distance).abs() > 1.0e-4
            || (self.fov - other.fov).abs() > 1.0e-4
            || self.rotation.dot(other.rotation).abs() < 0.999_999
    }
}

fn normalize_degrees(degrees: f32) -> f32 {
    let normalized = (degrees + 180.0).rem_euclid(360.0) - 180.0;
    if normalized == -180.0 {
        180.0
    } else {
        normalized
    }
}

impl Default for CameraState {
    fn default() -> Self {
        Self::new(35.0)
    }
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable, Debug, Serialize, Deserialize)]
pub struct Vertex3d {
    pub position: Vec3,
    pub normal: Vec3,
    pub color: [f32; 4],
    pub material: [f32; 2],
}

pub struct Light {
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
}

#[cfg(test)]
mod tests {
    use super::{AlphaCoverage, CameraState, FrameRate, SceneBounds, SceneRenderPass};
    use crate::scene::{DepthCue, DepthCueRange, Lighting};
    use glam::{Mat4, Vec3};

    #[test]
    fn repaint_fps_averages_existing_frames_and_ignores_duplicate_passes() {
        let mut rate = FrameRate::default();
        rate.tick(10.0, true);
        assert!(rate.fps.is_none());
        for frame in 1..=30 {
            let now = 10.0 + frame as f64 / 60.0;
            rate.tick(now, true);
            rate.tick(now, true); // A second layout pass is not another rendered frame.
        }
        assert!((rate.fps.unwrap() - 60.0).abs() < 1e-6);
        assert_eq!(rate.tick(11.5, false), None);
        assert_eq!(rate.fps, Some(0.0));
    }

    #[test]
    fn idle_fps_refresh_does_not_count_frames_or_rearm_itself() {
        let mut rate = FrameRate::default();
        assert_eq!(
            rate.tick(0.0, true),
            Some(std::time::Duration::from_secs(1))
        );
        assert_eq!(
            rate.tick(0.5, false),
            Some(std::time::Duration::from_millis(500))
        );
        assert_eq!(rate.frames, 0);
        assert_eq!(rate.last_activity, Some(0.0));
        assert_eq!(rate.tick(1.0, false), None);
        assert_eq!(rate.fps, Some(0.0));
        assert_eq!(rate.tick(2.0, false), None);
        assert_eq!(rate.tick(3.0, false), None);
        assert_eq!(rate.frames, 0);
        assert_eq!(rate.fps, Some(0.0));
        // A scene update at the old deadline is genuine activity, not an idle frame.
        assert_eq!(
            rate.tick(3.0, true),
            Some(std::time::Duration::from_secs(1))
        );
        assert_eq!(rate.fps, None);
    }

    #[test]
    fn new_activity_defers_an_old_idle_timer_and_resumes_fps_statistics() {
        let mut rate = FrameRate::default();
        rate.tick(0.0, true);
        rate.tick(0.75, true);
        assert_eq!(
            rate.tick(1.0, false),
            Some(std::time::Duration::from_millis(750))
        );
        assert_ne!(rate.fps, Some(0.0));
        assert_eq!(rate.tick(1.75, false), None);
        assert_eq!(rate.fps, Some(0.0));
        rate.tick(2.0, true);
        for frame in 1..=30 {
            rate.tick(2.0 + frame as f64 / 60.0, true);
        }
        assert!((rate.fps.unwrap() - 60.0).abs() < 1e-6);
    }

    #[test]
    fn alpha_coverage_uses_chimerax_threshold() {
        let mut coverage = AlphaCoverage::default();
        coverage.include(0.5);
        coverage.include(0.989);

        assert!(!coverage.is_drawn_in(SceneRenderPass::Opaque));
        assert!(coverage.is_drawn_in(SceneRenderPass::TransparentDepth));
        assert!(coverage.is_drawn_in(SceneRenderPass::TransparentColor));

        coverage.include(0.99);
        coverage.include(1.0);

        assert!(coverage.is_drawn_in(SceneRenderPass::Opaque));
        assert!(coverage.is_drawn_in(SceneRenderPass::TransparentDepth));
    }

    #[test]
    fn silhouette_clip_span_is_rotation_invariant_for_flat_molecules() {
        let bounds = SceneBounds {
            min: Vec3::new(-6., -4., -0.3),
            max: Vec3::new(6., 4., 0.3),
        };
        let expected = 1.01 * Vec3::new(12., 8., 0.6).length();
        for angle in [0., 1., 15., 45., 90., 180.] {
            let camera = CameraState::from_orbit_angles(angle, 0., 0., 35., [0.; 3], 15.);
            let (view, _, _) = camera.matrices(1.);
            let [near, far] = bounds.silhouette_clip(Mat4::IDENTITY, view);
            assert!((far - near - expected).abs() < 1e-5);
        }
        let [near, far] = bounds.silhouette_clip(Mat4::IDENTITY, Mat4::IDENTITY);
        assert!((near - expected * 0.001).abs() < 1e-6 && far > near);
    }

    #[test]
    fn scene_bounds_depth_range_uses_chimerax_fraction_model() {
        let mut bounds = SceneBounds::empty();
        bounds.include_point(Vec3::new(-1.0, -1.0, -10.0));
        bounds.include_point(Vec3::new(1.0, 1.0, -2.0));

        let range = bounds.depth_range(
            Mat4::IDENTITY,
            Mat4::IDENTITY,
            DepthCue {
                enabled: true,
                range: DepthCueRange::SceneFraction {
                    start: 0.5,
                    end: 1.0,
                },
                color: None,
            },
            1.0,
        );

        assert_eq!(range, [6.0, 10.0]);
    }

    #[test]
    fn point_depth_range_tracks_view_and_scale_without_scene_bounds() {
        let point = Vec3::new(12.5, 23.8, 35.6);
        let cue = DepthCue {
            enabled: true,
            range: DepthCueRange::RelativeToPoint {
                point: point.to_array(),
                start: 5.,
                end: 20.,
            },
            color: None,
        };
        let mut large_bounds = SceneBounds::empty();
        large_bounds.include_point(Vec3::splat(-1000.));
        large_bounds.include_point(Vec3::splat(1000.));
        for scale in [0.5, 1., 2.] {
            for center in [point, Vec3::new(2., -3., 4.)] {
                let model = Mat4::from_translation(-center * scale);
                for eye in [Vec3::new(0., 0., 8.), Vec3::new(20., 10., 30.)] {
                    let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(1., 2., 0.), Vec3::Y);
                    let range = SceneBounds::empty().depth_range(model, view, cue, scale);
                    assert_eq!(range, large_bounds.depth_range(model, view, cue, scale));
                    let point_depth = -(view * model * (point * scale).extend(1.)).z;
                    assert!((range[0] - point_depth - 5. * scale).abs() < 1e-4);
                    let forward = view.inverse().transform_vector3(Vec3::NEG_Z);
                    for offset in [0.0_f32, 5., 10., 15., 20.] {
                        let fragment = point + forward * offset;
                        let depth = -(view * model * (fragment * scale).extend(1.)).z;
                        let fade = ((depth - range[0]) / (range[1] - range[0])).clamp(0., 1.);
                        let expected = ((offset - 5.) / 15.).clamp(0., 1.);
                        assert!((fade - expected).abs() < 1e-5);
                    }
                }
            }
        }
    }

    #[test]
    fn camera_orbit_angles_round_trip_to_same_rotation() {
        let camera =
            CameraState::from_orbit_angles(135.0, -25.0, 12.0, 32.0, [1.0, 2.0, 3.0], 18.0);
        let (azimuth, elevation, roll) = camera.orbit_angles_degrees();
        let reconstructed = CameraState::from_orbit_angles(
            azimuth,
            elevation,
            roll,
            camera.distance,
            camera.target.to_array(),
            camera.fov,
        );

        assert!(camera.rotation.dot(reconstructed.rotation).abs() > 0.999_99);
    }

    #[test]
    fn camera_matrices_preserve_right_handed_view_space() {
        for camera in [
            CameraState::default(),
            CameraState::from_orbit_angles(135.0, -25.0, 12.0, 32.0, [1.0, 2.0, 3.0], 18.0),
        ] {
            let (view, _, eye) = camera.matrices(1.6);
            assert!(view.transform_point3(eye).abs_diff_eq(Vec3::ZERO, 1e-4));
            assert!(
                view.transform_point3(camera.target)
                    .abs_diff_eq(Vec3::new(0.0, 0.0, -camera.distance), 1e-4)
            );
            assert!(
                view.transform_vector3(camera.rotation * Vec3::Y)
                    .abs_diff_eq(Vec3::Y, 1e-4)
            );
        }
    }

    #[test]
    fn orthographic_projection_preserves_scale_and_linear_depth() {
        let mut camera = CameraState::default();
        camera.ortho_height = Some(10.);
        let (_, p, _) = camera.matrices(1.6);
        let point = |z| p.project_point3(Vec3::new(8., 5., z));
        let a = point(-10.);
        let b = point(-20.);
        assert!(a.truncate().abs_diff_eq(glam::Vec2::ONE, 1e-6));
        assert_eq!(a.truncate(), b.truncate());
        assert!((b.z - a.z - (point(-30.).z - b.z)).abs() < 1e-6);
        assert!(b.z > a.z);
    }

    #[test]
    fn camera_projection_preserves_zero_to_one_depth_and_aspect() {
        let camera = CameraState::default();
        let aspect = 1.6;
        let (_, projection, _) = camera.matrices(aspect);
        let near = projection.project_point3(Vec3::new(0.0, 0.0, -0.1));
        let far = projection.project_point3(Vec3::new(0.0, 0.0, -2000.0));
        assert!(near.abs_diff_eq(Vec3::ZERO, 1e-5));
        assert!(far.abs_diff_eq(Vec3::Z, 1e-5));

        let half_height = (camera.fov.to_radians() * 0.5).tan();
        let top_right =
            projection.project_point3(Vec3::new(aspect * half_height, half_height, -1.0));
        assert!((top_right.x - 1.0).abs() < 1e-5);
        assert!((top_right.y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn default_lighting_matches_previous_shader_constants() {
        let lighting = Lighting::default();
        let directional = lighting.directionals.as_ref().unwrap();

        assert_eq!(lighting.ambient.intensity, 0.55);
        assert_eq!(lighting.ambient.color.to_array(), [1.0, 0.97, 0.97]);
        assert_eq!(directional.diffuse, 0.65);
        assert_eq!(directional.specular, 1.0);
        assert_eq!(directional.intensity, 1.0);
        assert_eq!(directional.color.to_array(), [1.0, 0.97, 0.97]);
    }
}
