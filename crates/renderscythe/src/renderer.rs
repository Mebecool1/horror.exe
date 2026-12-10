//! Three passes: scene colour, light accumulation, then composite with grain and vignette.

use crate::{Light, Rect, World};
use glam::Vec2;
use scythe_gl::{Blend, Gl, Mesh, Primitive, Program, Target};

pub type Color = [f32; 3];

/// Everything a game wants drawn this frame.
pub struct Frame {
    /// Light that is everywhere. Black by default.
    pub ambient: Color,
    /// World position of the screen's top-left corner. HUD drawing ignores it.
    pub camera: Vec2,
    /// How far we are from the last update to the next, 0 to 1. Draw moving things
    /// this far between their previous and current positions.
    pub blend: f32,
    /// Elapsed time in seconds, for animated game and menu visuals.
    pub time: f32,
    quads: Vec<f32>,
    hud: Vec<f32>,
    lights: Vec<Light>,
}

impl Default for Frame {
    fn default() -> Self {
        Frame { ambient: [0.0; 3], camera: Vec2::ZERO, time: 0.0, blend: 1.0, quads: Vec::new(), hud: Vec::new(), lights: Vec::new() }
    }
}

impl Frame {
    pub fn rect(&mut self, rect: Rect, color: Color) {
        push_rect(&mut self.quads, rect, color);
    }

    /// Drawn on top of everything, unaffected by darkness. For bars and menus.
    pub fn hud_rect(&mut self, rect: Rect, color: Color) {
        push_rect(&mut self.hud, rect, color);
    }

    /// Centred HUD text. `scale` is the size of one font pixel.
    pub fn hud_text(&mut self, text: &str, centre: Vec2, scale: f32, color: Color) {
        let width = (text.chars().count() as f32 * 4.0 - 1.0) * scale;
        let origin = centre - Vec2::new(width, 5.0 * scale) / 2.0;
        for (i, c) in text.chars().enumerate() {
            let bits = crate::text::glyph(c);
            for row in 0..5 {
                for column in 0..3 {
                    if bits >> ((4 - row) * 3 + (2 - column)) & 1 == 1 {
                        let offset = Vec2::new((i * 4 + column) as f32, row as f32) * scale;
                        self.hud_rect(Rect { pos: origin + offset, size: Vec2::splat(scale) }, color);
                    }
                }
            }
        }
    }

    pub fn light(&mut self, light: Light) {
        if light.intensity > 0.0 && light.range > 0.0 {
            self.lights.push(light);
        }
    }
}

fn push_rect(vertices: &mut Vec<f32>, rect: Rect, color: Color) {
    let c = rect.corners();
    for i in [0, 1, 2, 0, 2, 3] {
        vertices.extend([c[i].x, c[i].y]);
        vertices.extend(color);
    }
}

// World coordinates (y down) to clip space (y up).
const TO_CLIP: &str = "vec4((p.x - u_camera.x) / u_size.x * 2.0 - 1.0, 1.0 - (p.y - u_camera.y) / u_size.y * 2.0, 0.0, 1.0)";

const SCENE_FS: &str = "#version 330 core
in vec3 v_color;
out vec4 o;
void main() { o = vec4(v_color, 1.0); }";

const LIGHT_FS: &str = "#version 330 core
in vec2 v_world;
out vec4 o;
uniform vec2 u_pos, u_dir;
uniform vec3 u_color;
uniform float u_range, u_cos, u_cone, u_intensity;
void main() {
    vec2 d = v_world - u_pos;
    float dist = length(d);
    float falloff = clamp(1.0 - dist / u_range, 0.0, 1.0);
    float edge = 1.0;
    if (u_cone > 0.5) {
        float c = dot(d / max(dist, 0.001), u_dir);
        edge = smoothstep(u_cos, mix(u_cos, 1.0, 0.35) + 0.0001, c);
    }
    o = vec4(u_color * u_intensity * edge * pow(falloff, 0.8), 1.0);
}";

const FULLSCREEN_VS: &str = "#version 330 core
layout(location = 0) in vec2 p;
out vec2 v_uv;
void main() { v_uv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }";

const COMPOSITE_FS: &str = "#version 330 core
in vec2 v_uv;
out vec4 o;
uniform sampler2D u_scene, u_light;
uniform float u_time;
void main() {
    vec3 color = texture(u_scene, v_uv).rgb * texture(u_light, v_uv).rgb;
    float vignette = smoothstep(0.85, 0.25, length(v_uv - 0.5));
    float grain = fract(sin(dot(gl_FragCoord.xy + fract(u_time) * 100.0, vec2(12.9898, 78.233))) * 43758.5453);
    o = vec4(color * mix(0.35, 1.0, vignette) + (grain - 0.5) * 0.04, 1.0);
}";

pub(crate) struct Renderer {
    gl: Gl,
    size: Vec2,
    scene_program: Program,
    light_program: Program,
    composite_program: Program,
    quads: Mesh,
    fan: Mesh,
    fullscreen: Mesh,
    scene: Target,
    lightmap: Target,
}

impl Renderer {
    pub fn new(gl: Gl, width: u32, height: u32) -> Result<Self, String> {
        let scene_vs = format!(
            "#version 330 core
layout(location = 0) in vec2 p;
layout(location = 1) in vec3 color;
uniform vec2 u_size, u_camera;
out vec3 v_color;
void main() {{ v_color = color; gl_Position = {TO_CLIP}; }}"
        );
        let light_vs = format!(
            "#version 330 core
layout(location = 0) in vec2 p;
uniform vec2 u_size, u_camera;
out vec2 v_world;
void main() {{ v_world = p; gl_Position = {TO_CLIP}; }}"
        );
        let mut fullscreen = Mesh::new(&gl, &[2])?;
        fullscreen.upload(&[-1.0, -1.0, 3.0, -1.0, -1.0, 3.0]);
        Ok(Renderer {
            size: Vec2::new(width as f32, height as f32),
            scene_program: Program::new(&gl, &scene_vs, SCENE_FS)?,
            light_program: Program::new(&gl, &light_vs, LIGHT_FS)?,
            composite_program: Program::new(&gl, FULLSCREEN_VS, COMPOSITE_FS)?,
            quads: Mesh::new(&gl, &[2, 3])?,
            fan: Mesh::new(&gl, &[2])?,
            fullscreen,
            scene: Target::new(&gl, width, height)?,
            lightmap: Target::new(&gl, width, height)?,
            gl,
        })
    }

    /// `viewport` is the letterboxed area of the window: x, y, width, height.
    pub fn render(&mut self, frame: &Frame, world: &World, viewport: [i32; 4], time: f32) {
        let size = self.size.to_array();

        self.scene.bind();
        self.gl.blend(Blend::Off);
        self.gl.clear([0.0; 3]);
        self.scene_program.set_vec2("u_size", size);
        self.scene_program.set_vec2("u_camera", frame.camera.to_array());
        self.quads.upload(&frame.quads);
        self.scene_program.draw(&self.quads, Primitive::Triangles);

        self.lightmap.bind();
        self.gl.clear(frame.ambient);
        self.gl.blend(Blend::Additive);
        let p = &self.light_program;
        p.set_vec2("u_size", size);
        p.set_vec2("u_camera", frame.camera.to_array());
        for light in &frame.lights {
            let mut vertices = vec![light.pos.x, light.pos.y];
            for point in world.visibility(light, 8.0) {
                vertices.extend([point.x, point.y]);
            }
            self.fan.upload(&vertices);
            p.set_vec2("u_pos", light.pos.to_array());
            p.set_vec2("u_dir", light.direction.to_array());
            p.set_vec3("u_color", light.color);
            p.set_f32("u_range", light.range);
            p.set_f32("u_cos", light.half_angle.cos());
            p.set_f32("u_cone", if light.half_angle < std::f32::consts::PI { 1.0 } else { 0.0 });
            p.set_f32("u_intensity", light.intensity);
            p.draw(&self.fan, Primitive::TriangleFan);
        }

        self.gl.bind_screen();
        self.gl.blend(Blend::Off);
        self.gl.clear([0.0; 3]);
        let [x, y, w, h] = viewport;
        self.gl.viewport(x, y, w, h);
        let c = &self.composite_program;
        c.set_texture("u_scene", 0, &self.scene);
        c.set_texture("u_light", 1, &self.lightmap);
        c.set_f32("u_time", time);
        c.draw(&self.fullscreen, Primitive::Triangles);

        self.scene_program.set_vec2("u_camera", [0.0; 2]);
        self.quads.upload(&frame.hud);
        self.scene_program.draw(&self.quads, Primitive::Triangles);
    }
}
