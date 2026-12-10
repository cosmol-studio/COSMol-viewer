//! Optional scene-only supersampling and SMAA. The default path never allocates these targets.
use super::{canvas::Shader, silhouette::Destination};
use crate::{PostAntialiasing, RenderOptions};
use eframe::{
    egui_glow,
    glow::{self, HasContext as _},
};

fn header(gl: &glow::Context) -> &'static str {
    if gl.version().is_embedded {
        "#version 300 es\nprecision highp float;\nprecision highp int;\n"
    } else {
        "#version 150\n"
    }
}

struct ColorTarget {
    framebuffer: glow::Framebuffer,
    texture: glow::Texture,
    size: [i32; 2],
}

#[allow(unsafe_op_in_unsafe_fn)]
impl ColorTarget {
    unsafe fn new(gl: &glow::Context, size: [i32; 2]) -> Result<Self, String> {
        let framebuffer = gl.create_framebuffer()?;
        let texture = gl
            .create_texture()
            .inspect_err(|_| gl.delete_framebuffer(framebuffer))?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            size[0],
            size[1],
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        texture_parameters(gl);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        let target = Self {
            framebuffer,
            texture,
            size,
        };
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            target.delete(gl);
            return Err("could not allocate quality color framebuffer".into());
        }
        Ok(target)
    }
    unsafe fn bind(&self, gl: &glow::Context) {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
        gl.viewport(0, 0, self.size[0], self.size[1]);
    }
    unsafe fn delete(self, gl: &glow::Context) {
        gl.delete_texture(self.texture);
        gl.delete_framebuffer(self.framebuffer);
    }
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn texture_parameters(gl: &glow::Context) {
    for p in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, p, glow::LINEAR as i32);
    }
    for p in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, p, glow::CLAMP_TO_EDGE as i32);
    }
}

struct InputTarget {
    color: ColorTarget,
    multisample_framebuffer: Option<glow::Framebuffer>,
    color_buffer: Option<glow::Renderbuffer>,
    depth_buffer: Option<glow::Renderbuffer>,
    samples: i32,
}

#[allow(unsafe_op_in_unsafe_fn)]
impl InputTarget {
    unsafe fn new(gl: &glow::Context, size: [i32; 2], samples: i32) -> Result<Self, String> {
        let color = ColorTarget::new(gl, size)?;
        let mut target = Self {
            color,
            multisample_framebuffer: None,
            color_buffer: None,
            depth_buffer: None,
            samples,
        };
        let result = (|| -> Result<(), String> {
            if samples > 1 {
                let fbo = gl.create_framebuffer()?;
                target.multisample_framebuffer = Some(fbo);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                let color = gl.create_renderbuffer()?;
                target.color_buffer = Some(color);
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(color));
                gl.renderbuffer_storage_multisample(
                    glow::RENDERBUFFER,
                    samples,
                    glow::RGBA8,
                    size[0],
                    size[1],
                );
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::RENDERBUFFER,
                    Some(color),
                );
            }
            let depth = gl.create_renderbuffer()?;
            target.depth_buffer = Some(depth);
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            if samples > 1 {
                gl.renderbuffer_storage_multisample(
                    glow::RENDERBUFFER,
                    samples,
                    glow::DEPTH_COMPONENT24,
                    size[0],
                    size[1],
                );
            } else {
                gl.renderbuffer_storage(
                    glow::RENDERBUFFER,
                    glow::DEPTH_COMPONENT24,
                    size[0],
                    size[1],
                );
            }
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(depth),
            );
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("could not allocate quality depth/MSAA framebuffer".into());
            }
            Ok(())
        })();
        if let Err(error) = result {
            target.delete(gl);
            return Err(error);
        }
        Ok(target)
    }
    fn destination(&self) -> Destination {
        Destination {
            framebuffer: Some(
                self.multisample_framebuffer
                    .unwrap_or(self.color.framebuffer),
            ),
            viewport: [0, 0, self.color.size[0], self.color.size[1]],
            scissor_enabled: false,
        }
    }
    unsafe fn resolve(&self, gl: &glow::Context) {
        if let Some(framebuffer) = self.multisample_framebuffer {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(framebuffer));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.color.framebuffer));
            let [w, h] = self.color.size;
            gl.blit_framebuffer(
                0,
                0,
                w,
                h,
                0,
                0,
                w,
                h,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
        }
    }
    unsafe fn delete(self, gl: &glow::Context) {
        for buffer in [self.color_buffer, self.depth_buffer].into_iter().flatten() {
            gl.delete_renderbuffer(buffer);
        }
        if let Some(framebuffer) = self.multisample_framebuffer {
            gl.delete_framebuffer(framebuffer);
        }
        self.color.delete(gl);
    }
}

struct Program {
    handle: glow::Program,
    metrics: Option<glow::UniformLocation>,
    output_size: Option<glow::UniformLocation>,
    origin: Option<glow::UniformLocation>,
}
#[allow(unsafe_op_in_unsafe_fn)]
impl Program {
    unsafe fn new(gl: &glow::Context, vertex: &str, fragment: &str) -> Self {
        let handle = Shader::compile_program(
            gl,
            egui_glow::ShaderVersion::get(gl),
            "viewer postprocessing",
            vertex,
            fragment,
        );
        gl.use_program(Some(handle));
        for (name, unit) in [
            ("u_color", 0),
            ("u_edges", 1),
            ("u_area", 2),
            ("u_search", 3),
        ] {
            gl.uniform_1_i32(gl.get_uniform_location(handle, name).as_ref(), unit);
        }
        Self {
            handle,
            metrics: gl.get_uniform_location(handle, "u_metrics"),
            output_size: gl.get_uniform_location(handle, "u_output_size"),
            origin: gl.get_uniform_location(handle, "u_origin"),
        }
    }
    unsafe fn bind(&self, gl: &glow::Context, size: [i32; 2], origin: [i32; 2]) {
        gl.use_program(Some(self.handle));
        gl.uniform_4_f32(
            self.metrics.as_ref(),
            1.0 / size[0] as f32,
            1.0 / size[1] as f32,
            size[0] as f32,
            size[1] as f32,
        );
        gl.uniform_2_f32(self.output_size.as_ref(), size[0] as f32, size[1] as f32);
        gl.uniform_2_i32(self.origin.as_ref(), origin[0], origin[1]);
    }
}

struct Smaa {
    programs: [Program; 3],
    area: glow::Texture,
    search: glow::Texture,
    edges: ColorTarget,
    weights: ColorTarget,
}

#[allow(unsafe_op_in_unsafe_fn)]
impl Smaa {
    unsafe fn new(gl: &glow::Context, size: [i32; 2]) -> Result<Self, String> {
        let edges = ColorTarget::new(gl, size)?;
        let weights = match ColorTarget::new(gl, size) {
            Ok(t) => t,
            Err(e) => {
                edges.delete(gl);
                return Err(e);
            }
        };
        let area = match lookup(
            gl,
            [160, 560],
            glow::RG8,
            glow::RG,
            include_bytes!("smaa/area.bin"),
        ) {
            Ok(t) => t,
            Err(e) => {
                edges.delete(gl);
                weights.delete(gl);
                return Err(e);
            }
        };
        let search = match lookup(
            gl,
            [64, 16],
            glow::R8,
            glow::RED,
            include_bytes!("smaa/search.bin"),
        ) {
            Ok(t) => t,
            Err(e) => {
                edges.delete(gl);
                weights.delete(gl);
                gl.delete_texture(area);
                return Err(e);
            }
        };
        let programs = std::array::from_fn(|pass| {
            let common = format!(
                "{}#define SMAA_GLSL_3 1\n#define SMAA_PRESET_HIGH 1\n#define PASS {pass}\nuniform vec4 u_metrics;\n#define SMAA_RT_METRICS u_metrics\n",
                header(gl)
            );
            let reference = include_str!("smaa/SMAA.hlsl");
            let vertex = format!(
                "{common}#define SMAA_INCLUDE_PS 0\n{reference}\n{}",
                include_str!("smaa_vertex.glsl")
            );
            let fragment = format!(
                "{common}#define SMAA_INCLUDE_VS 0\n{reference}\n{}",
                include_str!("smaa_fragment.glsl")
            );
            Program::new(gl, &vertex, &fragment)
        });
        Ok(Self {
            programs,
            area,
            search,
            edges,
            weights,
        })
    }
    unsafe fn draw(&self, gl: &glow::Context, color: glow::Texture, destination: &Destination) {
        let size = self.edges.size;
        for (unit, texture) in [
            (0, color),
            (1, self.edges.texture),
            (2, self.area),
            (3, self.search),
        ] {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        }
        // Do not sample the edge texture while it is attached to the draw framebuffer.
        gl.active_texture(glow::TEXTURE1);
        gl.bind_texture(glow::TEXTURE_2D, None);
        self.edges.bind(gl);
        self.programs[0].bind(gl, size, [0, 0]);
        gl.clear_color(0., 0., 0., 0.);
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        self.weights.bind(gl);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.edges.texture));
        self.programs[1].bind(gl, size, [0, 0]);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        destination.restore(gl);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.weights.texture));
        self.programs[2].bind(gl, size, [0, 0]);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
    unsafe fn delete(self, gl: &glow::Context) {
        for program in self.programs {
            gl.delete_program(program.handle);
        }
        for texture in [self.area, self.search] {
            gl.delete_texture(texture);
        }
        self.edges.delete(gl);
        self.weights.delete(gl);
    }
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn lookup(
    gl: &glow::Context,
    size: [i32; 2],
    format: u32,
    channels: u32,
    bytes: &[u8],
) -> Result<glow::Texture, String> {
    let texture = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        format as i32,
        size[0],
        size[1],
        0,
        channels,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(Some(bytes)),
    );
    texture_parameters(gl);
    Ok(texture)
}

pub(super) struct Postprocess {
    downsample: Program,
    input: Option<InputTarget>,
    scaled: Option<ColorTarget>,
    smaa: Option<Smaa>,
}

#[allow(unsafe_op_in_unsafe_fn)]
impl Postprocess {
    pub(super) unsafe fn new(gl: &glow::Context) -> Self {
        let vertex = format!("{}{}", header(gl), include_str!("postprocess_vertex.glsl"));
        let fragment = format!("{}{}", header(gl), include_str!("downsample.glsl"));
        Self {
            downsample: Program::new(gl, &vertex, &fragment),
            input: None,
            scaled: None,
            smaa: None,
        }
    }
    pub(super) unsafe fn prepare(
        &mut self,
        gl: &glow::Context,
        size: [i32; 2],
        options: RenderOptions,
        samples: i32,
    ) -> Result<Destination, String> {
        let maximum = gl
            .get_parameter_i32(glow::MAX_TEXTURE_SIZE)
            .min(gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE));
        let internal = options.dimensions(size, maximum)?;
        if self
            .input
            .as_ref()
            .is_none_or(|t| t.color.size != internal || t.samples != samples)
        {
            let new = InputTarget::new(gl, internal, samples)?;
            if let Some(old) = self.input.replace(new) {
                old.delete(gl);
            }
        }
        if options.post_antialiasing == PostAntialiasing::Smaa {
            if self.scaled.as_ref().is_none_or(|t| t.size != size) {
                let new = ColorTarget::new(gl, size)?;
                if let Some(old) = self.scaled.replace(new) {
                    old.delete(gl);
                }
            }
            if self.smaa.as_ref().is_none_or(|s| s.edges.size != size) {
                let new = Smaa::new(gl, size)?;
                if let Some(old) = self.smaa.replace(new) {
                    old.delete(gl);
                }
            }
        } else {
            if let Some(old) = self.smaa.take() {
                old.delete(gl);
            }
            if let Some(old) = self.scaled.take() {
                old.delete(gl);
            }
        }
        Ok(self.input.as_ref().unwrap().destination())
    }
    pub(super) unsafe fn finish(
        &self,
        gl: &glow::Context,
        vao: glow::VertexArray,
        destination: &Destination,
    ) {
        let input = self.input.as_ref().unwrap();
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.color_mask(true, true, true, true);
        input.resolve(gl);
        gl.bind_vertex_array(Some(vao));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(input.color.texture));
        let [x, y, w, h] = destination.viewport;
        if let (Some(scaled), Some(smaa)) = (&self.scaled, &self.smaa) {
            scaled.bind(gl);
            self.downsample.bind(gl, [w, h], [0, 0]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            smaa.draw(gl, scaled.texture, destination);
        } else {
            destination.restore(gl);
            self.downsample.bind(gl, [w, h], [x, y]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        for unit in 0..4 {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
        gl.active_texture(glow::TEXTURE0);
        gl.bind_vertex_array(None);
        gl.use_program(None);
    }
    pub(super) unsafe fn delete(self, gl: &glow::Context) {
        gl.delete_program(self.downsample.handle);
        if let Some(t) = self.input {
            t.delete(gl);
        }
        if let Some(t) = self.scaled {
            t.delete(gl);
        }
        if let Some(t) = self.smaa {
            t.delete(gl);
        }
    }
}
