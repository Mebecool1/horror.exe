//! Safe wrappers over the parts of `glow` that RenderScythe needs.
//! All `unsafe` GL calls live here. `glow` types never leak out.
//!
//! Every object holds an `Rc` to the context, so it is `!Send` and frees itself on drop.

use glow::HasContext;
use std::ffi::{CStr, c_void};
use std::rc::Rc;

#[derive(Clone)]
pub struct Gl(Rc<glow::Context>);

#[derive(Clone, Copy)]
pub enum Blend {
    Off,
    Additive,
}

impl Gl {
    /// # Safety
    /// A GL 3.3+ context must be current on this thread, `loader` must return that
    /// context's function pointers, and the context must stay alive and current for
    /// as long as this `Gl` or any object made from it exists.
    pub unsafe fn load(loader: impl FnMut(&CStr) -> *const c_void) -> Self {
        Gl(Rc::new(unsafe { glow::Context::from_loader_function_cstr(loader) }))
    }

    /// Bind the window's own framebuffer as the render target.
    pub fn bind_screen(&self) {
        unsafe { self.0.bind_framebuffer(glow::FRAMEBUFFER, None) }
    }

    pub fn viewport(&self, x: i32, y: i32, w: i32, h: i32) {
        unsafe { self.0.viewport(x, y, w.max(0), h.max(0)) }
    }

    pub fn clear(&self, [r, g, b]: [f32; 3]) {
        unsafe {
            self.0.clear_color(r, g, b, 1.0);
            self.0.clear(glow::COLOR_BUFFER_BIT);
        }
    }

    pub fn blend(&self, mode: Blend) {
        unsafe {
            match mode {
                Blend::Off => self.0.disable(glow::BLEND),
                Blend::Additive => {
                    self.0.enable(glow::BLEND);
                    self.0.blend_func(glow::ONE, glow::ONE);
                }
            }
        }
    }
}

pub struct Program {
    gl: Gl,
    id: glow::Program,
}

impl Program {
    pub fn new(gl: &Gl, vertex: &str, fragment: &str) -> Result<Self, String> {
        let c = &gl.0;
        unsafe {
            let program = Program { gl: gl.clone(), id: c.create_program()? };
            let mut shaders = Vec::new();
            let mut error = None;
            for (kind, src) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
                let shader = c.create_shader(kind)?;
                shaders.push(shader);
                c.shader_source(shader, src);
                c.compile_shader(shader);
                if !c.get_shader_compile_status(shader) {
                    error = Some(c.get_shader_info_log(shader));
                    break;
                }
                c.attach_shader(program.id, shader);
            }
            if error.is_none() {
                c.link_program(program.id);
                if !c.get_program_link_status(program.id) {
                    error = Some(c.get_program_info_log(program.id));
                }
            }
            for shader in shaders {
                c.delete_shader(shader);
            }
            match error {
                Some(e) => Err(e),
                None => Ok(program),
            }
        }
    }

    fn uniform(&self, name: &str) -> Option<glow::UniformLocation> {
        unsafe {
            self.gl.0.use_program(Some(self.id));
            self.gl.0.get_uniform_location(self.id, name)
        }
    }

    pub fn set_f32(&self, name: &str, v: f32) {
        let loc = self.uniform(name);
        unsafe { self.gl.0.uniform_1_f32(loc.as_ref(), v) }
    }

    pub fn set_vec2(&self, name: &str, [x, y]: [f32; 2]) {
        let loc = self.uniform(name);
        unsafe { self.gl.0.uniform_2_f32(loc.as_ref(), x, y) }
    }

    pub fn set_vec3(&self, name: &str, [x, y, z]: [f32; 3]) {
        let loc = self.uniform(name);
        unsafe { self.gl.0.uniform_3_f32(loc.as_ref(), x, y, z) }
    }

    /// Bind `texture` to `unit` and point the sampler `name` at it.
    pub fn set_texture(&self, name: &str, unit: u8, texture: &Target) {
        assert!(unit < 16, "texture unit out of range");
        let loc = self.uniform(name);
        unsafe {
            self.gl.0.active_texture(glow::TEXTURE0 + u32::from(unit));
            self.gl.0.bind_texture(glow::TEXTURE_2D, Some(texture.texture));
            self.gl.0.uniform_1_i32(loc.as_ref(), i32::from(unit));
        }
    }

    pub fn draw(&self, mesh: &Mesh, primitive: Primitive) {
        assert!(Rc::ptr_eq(&self.gl.0, &mesh.gl.0), "mesh belongs to another context");
        if mesh.count == 0 {
            return;
        }
        let mode = match primitive {
            Primitive::Triangles => glow::TRIANGLES,
            Primitive::TriangleFan => glow::TRIANGLE_FAN,
        };
        unsafe {
            self.gl.0.use_program(Some(self.id));
            self.gl.0.bind_vertex_array(Some(mesh.vao));
            self.gl.0.draw_arrays(mode, 0, mesh.count);
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        unsafe { self.gl.0.delete_program(self.id) }
    }
}

#[derive(Clone, Copy)]
pub enum Primitive {
    Triangles,
    TriangleFan,
}

/// A vertex array plus its buffer of tightly packed `f32` attributes.
pub struct Mesh {
    gl: Gl,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    stride: usize,
    count: i32,
}

impl Mesh {
    /// `layout` gives the component count of each attribute, e.g. `&[2, 3]` for position + colour.
    pub fn new(gl: &Gl, layout: &[u8]) -> Result<Self, String> {
        assert!(!layout.is_empty() && layout.len() <= 16, "need 1..=16 attributes");
        assert!(layout.iter().all(|n| (1..=4).contains(n)), "attributes have 1..=4 components");
        let c = &gl.0;
        let stride: usize = layout.iter().map(|&n| usize::from(n)).sum();
        unsafe {
            let vao = c.create_vertex_array()?;
            let vbo = match c.create_buffer() {
                Ok(vbo) => vbo,
                Err(e) => {
                    c.delete_vertex_array(vao);
                    return Err(e);
                }
            };
            c.bind_vertex_array(Some(vao));
            c.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let mut offset = 0;
            for (i, &n) in layout.iter().enumerate() {
                c.enable_vertex_attrib_array(i as u32);
                c.vertex_attrib_pointer_f32(i as u32, n.into(), glow::FLOAT, false, (stride * 4) as i32, offset);
                offset += i32::from(n) * 4;
            }
            Ok(Mesh { gl: gl.clone(), vao, vbo, stride, count: 0 })
        }
    }

    /// Replace the vertex data. Panics if it is not a whole number of vertices.
    pub fn upload(&mut self, data: &[f32]) {
        assert_eq!(data.len() % self.stride, 0, "partial vertex");
        let count = i32::try_from(data.len() / self.stride).expect("too many vertices");
        let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_ne_bytes()).collect();
        unsafe {
            self.gl.0.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            self.gl.0.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STREAM_DRAW);
        }
        self.count = count;
    }
}

impl Drop for Mesh {
    fn drop(&mut self) {
        unsafe {
            self.gl.0.delete_vertex_array(self.vao);
            self.gl.0.delete_buffer(self.vbo);
        }
    }
}

/// An off-screen RGBA8 render target that can be sampled as a texture.
pub struct Target {
    gl: Gl,
    framebuffer: glow::Framebuffer,
    texture: glow::Texture,
    size: (i32, i32),
}

impl Target {
    pub fn new(gl: &Gl, width: u32, height: u32) -> Result<Self, String> {
        let c = &gl.0;
        unsafe {
            let max = c.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as u32;
            if width == 0 || height == 0 || width > max || height > max {
                return Err(format!("bad target size {width}x{height} (max {max})"));
            }
            let size = (width as i32, height as i32);
            let texture = c.create_texture()?;
            let framebuffer = match c.create_framebuffer() {
                Ok(f) => f,
                Err(e) => {
                    c.delete_texture(texture);
                    return Err(e);
                }
            };
            let target = Target { gl: gl.clone(), framebuffer, texture, size };
            c.bind_texture(glow::TEXTURE_2D, Some(texture));
            c.tex_image_2d(
                glow::TEXTURE_2D, 0, glow::RGBA8 as i32, size.0, size.1, 0,
                glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None),
            );
            for (param, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                c.tex_parameter_i32(glow::TEXTURE_2D, param, value as i32);
            }
            c.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            c.framebuffer_texture_2d(
                glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0,
            );
            let status = c.check_framebuffer_status(glow::FRAMEBUFFER);
            c.bind_framebuffer(glow::FRAMEBUFFER, None);
            if status != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!("incomplete framebuffer: {status:#x}"));
            }
            Ok(target)
        }
    }

    /// Bind as the render target and set the viewport to cover it.
    pub fn bind(&self) {
        unsafe { self.gl.0.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer)) }
        self.gl.viewport(0, 0, self.size.0, self.size.1);
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        unsafe {
            self.gl.0.delete_framebuffer(self.framebuffer);
            self.gl.0.delete_texture(self.texture);
        }
    }
}
