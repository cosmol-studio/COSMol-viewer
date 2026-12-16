use eframe::{egui_glow, glow, glow::HasContext as _};
use glam::Mat4;

use super::canvas::Shader;
use crate::scene::Silhouettes;

/// Core GL entry point missing from glow's public API; loaded from the owning context.
#[derive(Clone, Copy)]
pub(super) struct SampleMask(unsafe extern "system" fn(u32, u32));

impl SampleMask {
    /// `address` must be the current context's glSampleMaski entry point or null.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) unsafe fn from_address(address: *const std::ffi::c_void) -> Option<Self> {
        if address.is_null() {
            None
        } else {
            Some(Self(unsafe {
                std::mem::transmute::<*const std::ffi::c_void, unsafe extern "system" fn(u32, u32)>(
                    address,
                )
            }))
        }
    }
}

struct Framebuffer {
    handle: glow::Framebuffer,
    color: glow::Texture,
    depth: glow::Texture,
    styles: Option<glow::Texture>,
    size: [i32; 2],
    samples: i32,
    resolved_color: Option<TextureTarget>,
    minimum_depth: Option<DepthPyramid>,
}

struct TextureTarget {
    handle: glow::Framebuffer,
    texture: glow::Texture,
    size: [i32; 2],
}

fn depth_culling_supported(gl: &glow::Context) -> bool {
    let version = gl.version();
    (version.major, version.minor) >= if version.is_embedded { (3, 0) } else { (3, 3) }
}

fn depth_shader_header(gl: &glow::Context, multisample: bool) -> &'static str {
    if gl.version().is_embedded {
        if multisample {
            "#version 310 es\n"
        } else {
            "#version 300 es\n"
        }
    } else {
        "#version 330\n"
    }
}

struct DepthPyramid {
    levels: Vec<TextureTarget>,
}

#[allow(unsafe_op_in_unsafe_fn)]
impl DepthPyramid {
    unsafe fn new(gl: &glow::Context, mut size: [i32; 2]) -> Result<Self, String> {
        let mut levels = Vec::new();
        loop {
            size = size.map(|value| (value + 1) / 2);
            match TextureTarget::new(gl, size, glow::R32UI) {
                Ok(target) => levels.push(target),
                Err(error) => {
                    for level in levels {
                        level.delete(gl);
                    }
                    return Err(error);
                }
            }
            if size == [1, 1] {
                break;
            }
        }
        Ok(Self { levels })
    }

    fn level(&self, radius: i32) -> (usize, i32) {
        let mut stride = 2;
        let mut level = 0;
        while stride < radius.saturating_add(1) && level + 1 < self.levels.len() {
            stride *= 2;
            level += 1;
        }
        (level, stride)
    }

    unsafe fn delete(self, gl: &glow::Context) {
        for target in self.levels {
            target.delete(gl);
        }
    }
}

struct DepthReducer {
    first: glow::Program,
    reduce: glow::Program,
    source: Option<glow::UniformLocation>,
    samples: Option<glow::UniformLocation>,
    minimum: Option<glow::UniformLocation>,
    multisample: bool,
}

#[allow(unsafe_op_in_unsafe_fn)]
impl DepthReducer {
    unsafe fn new(gl: &glow::Context, multisample: bool) -> Self {
        let version = egui_glow::ShaderVersion::get(gl);
        let header = depth_shader_header(gl, multisample);
        let define = if multisample {
            "#define USE_MULTISAMPLE_SILHOUETTES\n"
        } else {
            ""
        };
        let first = Shader::compile_program(
            gl,
            version,
            "minimum silhouette depth",
            &format!("{header}{}", include_str!("bg_vertex.glsl")),
            &format!("{header}{define}{}", include_str!("depth_minimum.glsl")),
        );
        let header = depth_shader_header(gl, false);
        let reduce = Shader::compile_program(
            gl,
            version,
            "reduce silhouette depth",
            &format!("{header}{}", include_str!("bg_vertex.glsl")),
            &format!("{header}{}", include_str!("depth_reduce.glsl")),
        );
        Self {
            first,
            reduce,
            source: gl.get_uniform_location(first, "u_depth"),
            samples: gl.get_uniform_location(first, "u_samples"),
            minimum: gl.get_uniform_location(reduce, "u_minimum"),
            multisample,
        }
    }

    unsafe fn build<'a>(
        &self,
        gl: &glow::Context,
        target: &'a Framebuffer,
        vao: glow::VertexArray,
        radius: i32,
    ) -> (&'a TextureTarget, i32) {
        let pyramid = target.minimum_depth.as_ref().unwrap();
        let (last_level, _) = pyramid.level(radius);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::BLEND);
        gl.color_mask(true, true, true, true);
        gl.bind_vertex_array(Some(vao));
        gl.active_texture(glow::TEXTURE0);
        gl.use_program(Some(self.first));
        gl.uniform_1_i32(self.source.as_ref(), 0);
        gl.uniform_1_i32(self.samples.as_ref(), target.samples);
        gl.bind_texture(target.texture_target(), Some(target.depth));
        let first = &pyramid.levels[0];
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(first.handle));
        gl.viewport(0, 0, first.size[0], first.size[1]);
        gl.draw_arrays(glow::TRIANGLES, 0, 6);
        gl.bind_texture(target.texture_target(), None);
        if last_level > 0 {
            gl.use_program(Some(self.reduce));
            gl.uniform_1_i32(self.minimum.as_ref(), 0);
            for index in 1..=last_level {
                let output = &pyramid.levels[index];
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(output.handle));
                gl.viewport(0, 0, output.size[0], output.size[1]);
                gl.bind_texture(glow::TEXTURE_2D, Some(pyramid.levels[index - 1].texture));
                gl.draw_arrays(glow::TRIANGLES, 0, 6);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.handle));
        gl.viewport(0, 0, target.size[0], target.size[1]);
        (&pyramid.levels[last_level], (last_level + 1) as i32)
    }

    unsafe fn delete(self, gl: &glow::Context) {
        gl.delete_program(self.first);
        gl.delete_program(self.reduce);
    }
}

#[allow(unsafe_op_in_unsafe_fn)]
impl TextureTarget {
    unsafe fn new(gl: &glow::Context, size: [i32; 2], format: u32) -> Result<Self, String> {
        let handle = gl.create_framebuffer()?;
        let texture = gl
            .create_texture()
            .inspect_err(|_| gl.delete_framebuffer(handle))?;
        let target = Self {
            handle,
            texture,
            size,
        };
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(handle));
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            format as i32,
            size[0],
            size[1],
            0,
            if format == glow::R32UI {
                glow::RED_INTEGER
            } else {
                glow::RGBA
            },
            if format == glow::R32UI {
                glow::UNSIGNED_INT
            } else {
                glow::UNSIGNED_BYTE
            },
            glow::PixelUnpackData::Slice(None),
        );
        for parameter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, glow::NEAREST as i32);
        }
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            target.delete(gl);
            return Err(format!(
                "silhouette resolve framebuffer is incomplete: 0x{status:x}"
            ));
        }
        Ok(target)
    }

    unsafe fn delete(self, gl: &glow::Context) {
        gl.delete_framebuffer(self.handle);
        gl.delete_texture(self.texture);
    }
}

#[allow(unsafe_op_in_unsafe_fn)]
impl Framebuffer {
    unsafe fn new(
        gl: &glow::Context,
        size: [i32; 2],
        scoped: bool,
        samples: i32,
    ) -> Result<Self, String> {
        let handle = gl.create_framebuffer()?;
        let color = gl
            .create_texture()
            .inspect_err(|_| gl.delete_framebuffer(handle))?;
        let depth = gl.create_texture().inspect_err(|_| {
            gl.delete_texture(color);
            gl.delete_framebuffer(handle);
        })?;
        let styles = if scoped {
            Some(gl.create_texture().inspect_err(|_| {
                gl.delete_texture(depth);
                gl.delete_texture(color);
                gl.delete_framebuffer(handle);
            })?)
        } else {
            None
        };
        let mut target = Self {
            handle,
            color,
            depth,
            styles,
            size,
            samples,
            resolved_color: None,
            minimum_depth: None,
        };
        gl.active_texture(glow::TEXTURE0);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(handle));
        for (texture, internal_format, format, kind, attachment) in [
            Some((
                color,
                glow::RGBA8,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::COLOR_ATTACHMENT0,
            )),
            Some((
                depth,
                glow::DEPTH_COMPONENT24,
                glow::DEPTH_COMPONENT,
                glow::UNSIGNED_INT,
                glow::DEPTH_ATTACHMENT,
            )),
            styles.map(|texture| {
                (
                    texture,
                    glow::R32UI,
                    glow::RED_INTEGER,
                    glow::UNSIGNED_INT,
                    glow::COLOR_ATTACHMENT1,
                )
            }),
        ]
        .into_iter()
        .flatten()
        {
            let texture_target = target.texture_target();
            gl.bind_texture(texture_target, Some(texture));
            if samples > 1 {
                if gl.version().is_embedded {
                    gl.tex_storage_2d_multisample(
                        texture_target,
                        samples,
                        internal_format,
                        size[0],
                        size[1],
                        true,
                    );
                } else {
                    gl.tex_image_2d_multisample(
                        texture_target,
                        samples,
                        internal_format as i32,
                        size[0],
                        size[1],
                        true,
                    );
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let actual =
                        gl.get_tex_level_parameter_i32(texture_target, 0, glow::TEXTURE_SAMPLES);
                    if actual != samples {
                        gl.bind_texture(texture_target, None);
                        target.delete(gl);
                        return Err(format!(
                            "Silhouette attachment requested MSAA {samples}, allocated {actual} samples"
                        ));
                    }
                }
            } else {
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    internal_format as i32,
                    size[0],
                    size[1],
                    0,
                    format,
                    kind,
                    glow::PixelUnpackData::Slice(None),
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::NEAREST as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MAG_FILTER,
                    glow::NEAREST as i32,
                );
            }
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                attachment,
                texture_target,
                Some(texture),
                0,
            );
        }
        gl.bind_texture(target.texture_target(), None);

        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            target.delete(gl);
            return Err(format!(
                "silhouette framebuffer is incomplete: 0x{status:x}"
            ));
        }
        if samples > 1 {
            match TextureTarget::new(gl, size, glow::RGBA8) {
                Ok(resolved) => target.resolved_color = Some(resolved),
                Err(error) => {
                    target.delete(gl);
                    return Err(error);
                }
            }
        }
        if depth_culling_supported(gl) {
            match DepthPyramid::new(gl, size) {
                Ok(pyramid) => target.minimum_depth = Some(pyramid),
                Err(error) => {
                    target.delete(gl);
                    return Err(error);
                }
            }
        }
        Ok(target)
    }

    fn texture_target(&self) -> u32 {
        if self.samples > 1 {
            glow::TEXTURE_2D_MULTISAMPLE
        } else {
            glow::TEXTURE_2D
        }
    }

    unsafe fn delete(self, gl: &glow::Context) {
        gl.delete_framebuffer(self.handle);
        gl.delete_texture(self.color);
        gl.delete_texture(self.depth);
        if let Some(styles) = self.styles {
            gl.delete_texture(styles);
        }
        if let Some(resolved) = self.resolved_color {
            resolved.delete(gl);
        }
        if let Some(pyramid) = self.minimum_depth {
            pyramid.delete(gl);
        }
    }
}

struct StylePalette {
    texture: glow::Texture,
    styles: Vec<Silhouettes>,
    columns: i32,
    max_width: f32,
    min_depth_jump: f32,
}

impl StylePalette {
    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn new(gl: &glow::Context, styles: &[Silhouettes]) -> Result<Self, String> {
        // Each style occupies two RGBA texels: color/width, then depth threshold.
        let max_size = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as usize;
        let columns = styles.len().min(max_size / 2);
        let rows = styles.len().div_ceil(columns);
        if rows > max_size {
            return Err("Too many silhouette styles for the renderer".into());
        }
        let mut pixels = vec![[0.0; 4]; rows * columns * 2];
        for (style, pixel) in styles.iter().zip(pixels.chunks_exact_mut(2)) {
            pixel[0] = style.color.extend(style.width).to_array();
            pixel[1][0] = style.depth_jump;
        }
        let texture = gl.create_texture()?;
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA32F as i32,
            (columns * 2) as i32,
            rows as i32,
            0,
            glow::RGBA,
            glow::FLOAT,
            glow::PixelUnpackData::Slice(Some(bytemuck::cast_slice(&pixels))),
        );
        for parameter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, glow::NEAREST as i32);
        }
        gl.bind_texture(glow::TEXTURE_2D, None);
        Ok(Self {
            texture,
            styles: styles.to_vec(),
            columns: columns as i32,
            max_width: styles.iter().map(|style| style.width).fold(0.0, f32::max),
            min_depth_jump: styles
                .iter()
                .filter(|style| style.width > 0.0)
                .map(|style| style.depth_jump)
                .fold(1.0, f32::min),
        })
    }
}

struct ScreenUniforms {
    minimum_depth: Option<glow::UniformLocation>,
    cull_radius: Option<glow::UniformLocation>,
    cull_shift: Option<glow::UniformLocation>,
    sample_index: Option<glow::UniformLocation>,
    texture: Option<glow::UniformLocation>,
    outline: Option<glow::UniformLocation>,
    origin: Option<glow::UniformLocation>,
    style_tags: Option<glow::UniformLocation>,
    styles: Option<glow::UniformLocation>,
    style_columns: Option<glow::UniformLocation>,
    scene_depth: Option<glow::UniformLocation>,
    min_depth_jump: Option<glow::UniformLocation>,
    color: Option<glow::UniformLocation>,
    depth_jump: Option<glow::UniformLocation>,
    width: Option<glow::UniformLocation>,
    width_scale: Option<glow::UniformLocation>,
    sample_spacing: Option<glow::UniformLocation>,
    projection_depth: Option<glow::UniformLocation>,
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn multisample_program(gl: &glow::Context, scoped: bool) -> Result<glow::Program, String> {
    let version = gl.version();
    let header = if version.is_embedded {
        if (version.major, version.minor) < (3, 1) {
            return Err("Multisample silhouettes require OpenGL ES 3.1".into());
        }
        "#version 310 es\n"
    } else if depth_culling_supported(gl) {
        "#version 330\n"
    } else {
        "#version 150\n"
    };
    let defines = if scoped {
        "#define USE_MULTISAMPLE_SILHOUETTES\n#define USE_SCOPED_SILHOUETTES\n"
    } else {
        "#define USE_MULTISAMPLE_SILHOUETTES\n"
    };
    Ok(Shader::compile_program(
        gl,
        egui_glow::ShaderVersion::get(gl),
        "multisample silhouettes",
        &format!("{header}{}", include_str!("bg_vertex.glsl")),
        &format!(
            "{header}{defines}{}{}",
            if depth_culling_supported(gl) {
                "#define USE_DEPTH_CULLING\n"
            } else {
                ""
            },
            include_str!("silhouette.glsl")
        ),
    ))
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn culled_program(gl: &glow::Context, scoped: bool) -> glow::Program {
    let header = depth_shader_header(gl, false);
    let define = if scoped {
        "#define USE_SCOPED_SILHOUETTES\n"
    } else {
        ""
    };
    Shader::compile_program(
        gl,
        egui_glow::ShaderVersion::get(gl),
        "culled silhouettes",
        &format!("{header}{}", include_str!("bg_vertex.glsl")),
        &format!(
            "{header}{define}#define USE_DEPTH_CULLING\n{}",
            include_str!("silhouette.glsl")
        ),
    )
}

impl ScreenUniforms {
    unsafe fn new(gl: &glow::Context, program: glow::Program) -> Self {
        unsafe {
            Self {
                minimum_depth: gl.get_uniform_location(program, "u_minimum_depth"),
                cull_radius: gl.get_uniform_location(program, "u_cull_radius"),
                cull_shift: gl.get_uniform_location(program, "u_cull_shift"),
                sample_index: gl.get_uniform_location(program, "u_sample_index"),
                texture: gl.get_uniform_location(program, "u_texture"),
                outline: gl.get_uniform_location(program, "u_outline"),
                origin: gl.get_uniform_location(program, "u_origin"),
                style_tags: gl.get_uniform_location(program, "u_style_tags"),
                styles: gl.get_uniform_location(program, "u_styles"),
                style_columns: gl.get_uniform_location(program, "u_style_columns"),
                scene_depth: gl.get_uniform_location(program, "u_scene_depth"),
                min_depth_jump: gl.get_uniform_location(program, "u_min_depth_jump"),
                color: gl.get_uniform_location(program, "u_color"),
                depth_jump: gl.get_uniform_location(program, "u_depth_jump"),
                width: gl.get_uniform_location(program, "u_width"),
                width_scale: gl.get_uniform_location(program, "u_width_scale"),
                sample_spacing: gl.get_uniform_location(program, "u_sample_spacing"),
                projection_depth: gl.get_uniform_location(program, "u_projection_depth"),
            }
        }
    }
}

pub(super) struct SilhouettePass {
    depth_reducer: Option<DepthReducer>,
    culled_program: Option<(glow::Program, ScreenUniforms)>,
    sample_mask: Option<SampleMask>,
    program: glow::Program,
    scoped_program: Option<glow::Program>,
    uniforms: ScreenUniforms,
    scoped_uniforms: Option<ScreenUniforms>,
    multisample_program: Option<(glow::Program, ScreenUniforms)>,
    scoped_multisample_program: Option<(glow::Program, ScreenUniforms)>,
    palette: Option<StylePalette>,
    target: Option<Framebuffer>,
}

pub(super) struct Destination {
    pub(super) framebuffer: Option<glow::Framebuffer>,
    pub(super) viewport: [i32; 4],
    pub(super) scissor_enabled: bool,
}

#[allow(unsafe_op_in_unsafe_fn)]
impl Destination {
    pub(super) unsafe fn restore(&self, gl: &glow::Context) {
        gl.bind_framebuffer(glow::FRAMEBUFFER, self.framebuffer);
        let [x, y, width, height] = self.viewport;
        gl.viewport(x, y, width, height);
        if self.scissor_enabled {
            gl.enable(glow::SCISSOR_TEST);
        } else {
            gl.disable(glow::SCISSOR_TEST);
        }
    }
}

#[allow(unsafe_op_in_unsafe_fn)]
impl SilhouettePass {
    pub(super) unsafe fn new(gl: &glow::Context, sample_mask: Option<SampleMask>) -> Self {
        let program = Shader::compile_program(
            gl,
            egui_glow::ShaderVersion::get(gl),
            "scene silhouettes",
            include_str!("bg_vertex.glsl"),
            include_str!("silhouette.glsl"),
        );
        Self {
            depth_reducer: None,
            culled_program: None,
            sample_mask,
            program,
            uniforms: ScreenUniforms::new(gl, program),
            scoped_program: None,
            scoped_uniforms: None,
            multisample_program: None,
            scoped_multisample_program: None,
            palette: None,
            target: None,
        }
    }

    pub(super) unsafe fn begin(
        &mut self,
        gl: &glow::Context,
        destination: &Destination,
        styles: &[Silhouettes],
    ) -> Result<bool, String> {
        let [_, _, width, height] = destination.viewport;
        if width <= 0 || height <= 0 {
            return Ok(false);
        }

        destination.restore(gl);
        // The destination's actual sample count applies equally to every intermediate attachment.
        #[cfg(not(target_arch = "wasm32"))]
        let samples = gl.get_parameter_i32(glow::SAMPLES).max(1);
        #[cfg(target_arch = "wasm32")]
        let samples = 1;

        if depth_culling_supported(gl) {
            if self
                .depth_reducer
                .as_ref()
                .is_none_or(|reducer| reducer.multisample != (samples > 1))
            {
                let reducer = DepthReducer::new(gl, samples > 1);
                if let Some(previous) = self.depth_reducer.replace(reducer) {
                    previous.delete(gl);
                }
            }
            if samples == 1 && self.culled_program.is_none() {
                let program = culled_program(gl, false);
                self.culled_program = Some((program, ScreenUniforms::new(gl, program)));
            }
        }

        let scoped = !styles.is_empty();
        if samples > 1 {
            if self.sample_mask.is_none() {
                return Err(
                    "OpenGL glSampleMaski is unavailable for multisample silhouettes".into(),
                );
            }
            if samples > 32 {
                return Err("Silhouette sample masks support up to 32 MSAA samples".into());
            }
            let slot = if scoped {
                &mut self.scoped_multisample_program
            } else {
                &mut self.multisample_program
            };
            if slot.is_none() {
                let program = multisample_program(gl, scoped)?;
                *slot = Some((program, ScreenUniforms::new(gl, program)));
            }
        }
        if scoped
            && self
                .palette
                .as_ref()
                .is_none_or(|palette| palette.styles != styles)
        {
            let palette = StylePalette::new(gl, styles)?;
            if let Some(previous) = self.palette.replace(palette) {
                gl.delete_texture(previous.texture);
            }
            if self.scoped_program.is_none() {
                let program = if depth_culling_supported(gl) {
                    culled_program(gl, true)
                } else {
                    Shader::compile_program(
                        gl,
                        egui_glow::ShaderVersion::get(gl),
                        "scoped silhouettes",
                        include_str!("bg_vertex.glsl"),
                        concat!(
                            "#define USE_SCOPED_SILHOUETTES\n",
                            include_str!("silhouette.glsl")
                        ),
                    )
                };
                self.scoped_uniforms = Some(ScreenUniforms::new(gl, program));
                self.scoped_program = Some(program);
            }
        }
        if !scoped && let Some(palette) = self.palette.take() {
            gl.delete_texture(palette.texture);
        }

        let size = [width, height];
        if self.target.as_ref().is_none_or(|target| {
            target.size != size || target.styles.is_some() != scoped || target.samples != samples
        }) {
            let new_target = match Framebuffer::new(gl, size, scoped, samples) {
                Ok(target) => target,
                Err(error) => {
                    destination.restore(gl);
                    return Err(error);
                }
            };
            self.release_target(gl);
            self.target = Some(new_target);
        }
        gl.bind_framebuffer(
            glow::FRAMEBUFFER,
            Some(self.target.as_ref().unwrap().handle),
        );
        gl.viewport(0, 0, width, height);
        // Egui's clip rectangle is in destination pixels. Apply it when compositing.
        gl.disable(glow::SCISSOR_TEST);
        if scoped {
            gl.color_mask(true, true, true, true);
            gl.draw_buffers(&[glow::COLOR_ATTACHMENT0, glow::COLOR_ATTACHMENT1]);
            gl.clear_buffer_u32_slice(glow::COLOR, 1, &[0; 4]);
            self.use_color_only(gl);
        }
        Ok(true)
    }

    pub(super) unsafe fn write_style_tags(&self, gl: &glow::Context, depth_only: bool) -> bool {
        if self
            .target
            .as_ref()
            .is_some_and(|target| target.styles.is_some())
        {
            let color = if depth_only {
                glow::NONE
            } else {
                glow::COLOR_ATTACHMENT0
            };
            gl.draw_buffers(&[color, glow::COLOR_ATTACHMENT1]);
            true
        } else {
            false
        }
    }

    pub(super) unsafe fn use_color_only(&self, gl: &glow::Context) {
        if self
            .target
            .as_ref()
            .is_some_and(|target| target.styles.is_some())
        {
            gl.draw_buffers(&[glow::COLOR_ATTACHMENT0]);
        }
    }

    pub(super) unsafe fn draw_edges(
        &self,
        gl: &glow::Context,
        vao: glow::VertexArray,
        settings: Option<Silhouettes>,
        projection: Mat4,
        scene_depth: f32,
        pixels_per_point: f32,
    ) {
        let target = self.target.as_ref().unwrap();
        let texture_target = target.texture_target();
        let max_width = self
            .palette
            .as_ref()
            .map_or_else(|| settings.unwrap().width, |palette| palette.max_width);
        let cull_radius = ((max_width * pixels_per_point).ceil() as i32).saturating_add(1);
        let minimum = self
            .depth_reducer
            .as_ref()
            .map(|reducer| reducer.build(gl, target, vao, cull_radius));
        if let Some((minimum, _)) = minimum {
            gl.active_texture(glow::TEXTURE4);
            gl.bind_texture(glow::TEXTURE_2D, Some(minimum.texture));
            gl.active_texture(glow::TEXTURE0);
        }
        gl.disable(glow::DEPTH_TEST);
        gl.enable(glow::BLEND);
        gl.blend_func_separate(
            glow::SRC_ALPHA,
            glow::ONE_MINUS_SRC_ALPHA,
            glow::ONE,
            glow::ONE_MINUS_SRC_ALPHA,
        );
        self.use_color_only(gl);
        // A texture cannot be sampled while attached to the framebuffer being drawn to.
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            texture_target,
            None,
            0,
        );
        let (program, uniforms);
        if let (Some(tags), Some(palette)) = (target.styles, &self.palette) {
            (program, uniforms) = if target.samples > 1 {
                let (program, uniforms) = self.scoped_multisample_program.as_ref().unwrap();
                (*program, uniforms)
            } else {
                (
                    self.scoped_program.unwrap(),
                    self.scoped_uniforms.as_ref().unwrap(),
                )
            };
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT1,
                texture_target,
                None,
                0,
            );
            self.bind_screen_pass(
                gl,
                program,
                uniforms,
                vao,
                target.depth,
                texture_target,
                [0, 0],
                true,
            );
            // Unit 1 can still be in use by Multishadow during the opaque pass.
            for (unit, location, texture) in [
                (2, &uniforms.style_tags, tags),
                (3, &uniforms.styles, palette.texture),
            ] {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(
                    if unit == 2 {
                        texture_target
                    } else {
                        glow::TEXTURE_2D
                    },
                    Some(texture),
                );
                gl.uniform_1_i32(location.as_ref(), unit as i32);
            }
            gl.uniform_1_i32(uniforms.style_columns.as_ref(), palette.columns);
            gl.uniform_1_f32(uniforms.scene_depth.as_ref(), scene_depth);
            gl.uniform_1_f32(uniforms.min_depth_jump.as_ref(), palette.min_depth_jump);
        } else {
            (program, uniforms) = if target.samples > 1 {
                let (program, uniforms) = self.multisample_program.as_ref().unwrap();
                (*program, uniforms)
            } else {
                self.culled_program
                    .as_ref()
                    .map_or((self.program, &self.uniforms), |(program, uniforms)| {
                        (*program, uniforms)
                    })
            };
            let settings = settings.unwrap();
            self.bind_screen_pass(
                gl,
                program,
                uniforms,
                vao,
                target.depth,
                texture_target,
                [0, 0],
                true,
            );
            gl.uniform_3_f32_slice(uniforms.color.as_ref(), settings.color.as_ref());
            gl.uniform_1_f32(
                uniforms.depth_jump.as_ref(),
                settings.depth_jump * scene_depth,
            );
        }
        let pixel_width = max_width * pixels_per_point;
        gl.uniform_1_i32(uniforms.cull_radius.as_ref(), cull_radius);
        gl.uniform_1_i32(
            uniforms.cull_shift.as_ref(),
            minimum.map_or(0, |(_, shift)| shift),
        );
        // Spread the samples farther apart once the radius exceeds the sampling budget.
        let sample_spacing = (pixel_width / Silhouettes::MAX_WIDTH).max(1.0);
        gl.uniform_1_f32(
            uniforms.width.as_ref(),
            (pixel_width / sample_spacing).min(Silhouettes::MAX_WIDTH),
        );
        gl.uniform_1_f32(
            uniforms.width_scale.as_ref(),
            pixels_per_point / sample_spacing,
        );
        gl.uniform_1_f32(uniforms.sample_spacing.as_ref(), sample_spacing);
        gl.uniform_3_f32(
            uniforms.projection_depth.as_ref(),
            projection.z_axis.z,
            projection.w_axis.z,
            projection.w_axis.w,
        );
        if target.samples > 1 {
            // glSampleMaski is core in OpenGL 3.2 / ES 3.1, but glow does not expose it.
            // Separate masked draws avoid requiring GL 4 / ARB_sample_shading.
            let sample_mask = self.sample_mask.unwrap();
            let enabled = gl.is_enabled(glow::SAMPLE_MASK);
            let previous = gl.get_parameter_indexed_i32(glow::SAMPLE_MASK_VALUE, 0) as u32;
            gl.enable(glow::SAMPLE_MASK);
            for sample in 0..target.samples {
                (sample_mask.0)(0, 1u32 << sample);
                gl.uniform_1_i32(uniforms.sample_index.as_ref(), sample);
                gl.draw_arrays(glow::TRIANGLES, 0, 6);
            }
            (sample_mask.0)(0, previous);
            if !enabled {
                gl.disable(glow::SAMPLE_MASK);
            }
        } else {
            gl.draw_arrays(glow::TRIANGLES, 0, 6);
        }
        gl.disable(glow::BLEND);
        if minimum.is_some() {
            gl.active_texture(glow::TEXTURE4);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.active_texture(glow::TEXTURE0);
        }
        if let Some(tags) = target.styles {
            for unit in [2, 3] {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(
                    if unit == 2 {
                        texture_target
                    } else {
                        glow::TEXTURE_2D
                    },
                    None,
                );
            }
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT1,
                texture_target,
                Some(tags),
                0,
            );
            gl.active_texture(glow::TEXTURE0);
        }
        gl.bind_texture(texture_target, None);
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            texture_target,
            Some(target.depth),
            0,
        );
        gl.enable(glow::DEPTH_TEST);
    }

    pub(super) unsafe fn finish(
        &self,
        gl: &glow::Context,
        vao: glow::VertexArray,
        destination: Destination,
    ) {
        let target = self.target.as_ref().unwrap();
        let color = if let Some(resolved) = &target.resolved_color {
            // Resolve only the finished color. Depth and integer tags stay sample-exact
            // through both opaque and transparent contour passes.
            let [width, height] = target.size;
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(target.handle));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(resolved.handle));
            gl.blit_framebuffer(
                0,
                0,
                width,
                height,
                0,
                0,
                width,
                height,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            resolved.texture
        } else {
            target.color
        };
        destination.restore(gl);
        let [x, y, _, _] = destination.viewport;
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::BLEND);
        // Drawing the color texture also works for a multisampled destination on WebGL2.
        self.bind_screen_pass(
            gl,
            self.program,
            &self.uniforms,
            vao,
            color,
            glow::TEXTURE_2D,
            [x, y],
            false,
        );
        gl.draw_arrays(glow::TRIANGLES, 0, 6);
        gl.bind_texture(glow::TEXTURE_2D, None);
    }

    unsafe fn bind_screen_pass(
        &self,
        gl: &glow::Context,
        program: glow::Program,
        uniforms: &ScreenUniforms,
        vao: glow::VertexArray,
        texture: glow::Texture,
        texture_target: u32,
        [x, y]: [i32; 2],
        outline: bool,
    ) {
        gl.use_program(Some(program));
        gl.bind_vertex_array(Some(vao));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(texture_target, Some(texture));
        gl.uniform_1_i32(uniforms.texture.as_ref(), 0);
        gl.uniform_1_i32(uniforms.minimum_depth.as_ref(), 4);
        gl.uniform_1_i32(uniforms.outline.as_ref(), i32::from(outline));
        gl.uniform_2_i32(uniforms.origin.as_ref(), x, y);
    }

    unsafe fn release_target(&mut self, gl: &glow::Context) {
        if let Some(target) = self.target.take() {
            target.delete(gl);
        }
    }

    pub(super) unsafe fn release(&mut self, gl: &glow::Context) {
        self.release_target(gl);
        if let Some(palette) = self.palette.take() {
            gl.delete_texture(palette.texture);
        }
    }

    pub(super) unsafe fn destroy(mut self, gl: &glow::Context) {
        self.release(gl);
        gl.delete_program(self.program);
        if let Some(program) = self.scoped_program {
            gl.delete_program(program);
        }
        for (program, _) in [self.multisample_program, self.scoped_multisample_program]
            .into_iter()
            .flatten()
        {
            gl.delete_program(program);
        }
        if let Some((program, _)) = self.culled_program {
            gl.delete_program(program);
        }
        if let Some(reducer) = self.depth_reducer {
            reducer.delete(gl);
        }
    }
}
