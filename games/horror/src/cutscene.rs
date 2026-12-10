//! The ending. After the tenth door the screen goes dark, and we see the kid from behind, a
//! shadow against a glowing yellow door, from a camera that drifts to the right while the kid
//! whispers "here we go again...". The caption types out with a blip for each letter.
//!
//! The renderer only draws flat rectangles, so the 3D is done by hand: for each pixel of a tiny
//! 160 by 90 picture we shoot a ray at a handful of boxes and a floor, shade what it hits,
//! squash the colours down to a few levels with ordered dithering, and then draw each pixel as a
//! six by six block (merged along the row, so it is only a few thousand rectangles).

use renderscythe::{Frame, Rect};

type V3 = [f32; 3];

const W: usize = 160;
const H: usize = 90;
/// Screen pixels per picture pixel: 160 * 6 by 90 * 6 is the 960 by 540 screen.
const PIXEL: f32 = 6.0;
const SCREEN: [f32; 2] = [960.0, 540.0];
/// How many brightness steps each colour has. Fewer looks more like pixel art.
const LEVELS: f32 = 6.0;
const FOV: f32 = 0.96;

pub const TEXT: &str = "HERE WE GO AGAIN...";
/// When the kid starts to speak, and when everything is over, in seconds.
const SPEECH_START: f32 = 2.6;
const TOTAL: f32 = 9.8;
const FADE_IN: f32 = 1.4;
const FADE_OUT: f32 = 1.4;

const YELLOW: V3 = [1.0, 0.8, 0.25];
const DOOR_C: V3 = [0.0, 3.2, 13.2];
const CHILD_BASE: V3 = [0.014, 0.014, 0.02];

const BAYER: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let length = dot(a, a).sqrt().max(1e-6);
    mul(a, 1.0 / length)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Child,
    Door,
    Knob,
    Frame,
}

/// An axis-aligned box. The kid stands at the origin facing +z, the door is ahead at z = 14.
struct Bx {
    lo: V3,
    hi: V3,
    kind: Kind,
}

const fn bx(lo: V3, hi: V3, kind: Kind) -> Bx {
    Bx { lo, hi, kind }
}

static BOXES: &[Bx] = &[
    // The kid: legs, body, arms and a big round-ish head.
    bx([-0.55, 0.0, -0.25], [-0.10, 1.2, 0.25], Kind::Child),
    bx([0.10, 0.0, -0.25], [0.55, 1.2, 0.25], Kind::Child),
    bx([-0.70, 1.2, -0.35], [0.70, 2.5, 0.35], Kind::Child),
    bx([-1.05, 1.3, -0.20], [-0.72, 2.4, 0.20], Kind::Child),
    bx([0.72, 1.3, -0.20], [1.05, 2.4, 0.20], Kind::Child),
    bx([-0.60, 2.5, -0.55], [0.60, 3.6, 0.55], Kind::Child),
    // The door and its frame.
    bx([-2.0, 0.0, 13.8], [2.0, 6.4, 14.2], Kind::Door),
    bx([1.2, 3.0, 13.55], [1.45, 3.25, 13.8], Kind::Knob),
    bx([-2.4, 0.0, 13.6], [-2.0, 6.8, 14.4], Kind::Frame),
    bx([2.0, 0.0, 13.6], [2.4, 6.8, 14.4], Kind::Frame),
    bx([-2.4, 6.4, 13.6], [2.4, 6.8, 14.4], Kind::Frame),
];

/// Where the camera is and what it looks at, `t` seconds in. It drifts right as the kid speaks.
fn camera(t: f32) -> (V3, V3) {
    let m = smooth((t - (SPEECH_START - 0.4)) / 5.2);
    let eye = [lerp(-1.4, 4.6, m), lerp(4.6, 3.7, m), lerp(-11.5, -9.8, m)];
    let at = [lerp(0.2, 0.9, m), 2.3, 6.0];
    (eye, at)
}

fn hit_box(o: V3, d: V3, b: &Bx) -> Option<(f32, usize, f32)> {
    let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
    let (mut axis, mut sign) = (0, 1.0);
    for a in 0..3 {
        let inv = 1.0 / d[a];
        let (mut t0, mut t1) = ((b.lo[a] - o[a]) * inv, (b.hi[a] - o[a]) * inv);
        // Going in through the low face means the face points the other way.
        let mut s = -1.0;
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
            s = 1.0;
        }
        if t0 > near {
            near = t0;
            axis = a;
            sign = s;
        }
        far = far.min(t1);
        if near > far {
            return None;
        }
    }
    (near > 0.0).then_some((near, axis, sign))
}

#[derive(Clone, Copy)]
enum Hit {
    Sky,
    Floor,
    Box(&'static Bx, usize, f32),
}

/// Is `(u, v)` on the door's face on the outline of one of its four panels?
fn panel_edge(u: f32, v: f32) -> bool {
    let au = u.abs();
    let in_x = (0.2..=1.75).contains(&au);
    let edge_x = (au - 0.2).abs() < 0.07 || (au - 1.75).abs() < 0.07;
    [(0.6, 2.8), (3.5, 5.9)].into_iter().any(|(low, high)| {
        let in_y = (low..=high).contains(&v);
        let edge_y = (v - low).abs() < 0.07 || (v - high).abs() < 0.07;
        (in_x && edge_y) || (in_y && edge_x)
    })
}

/// The colour (before dithering) seen along a ray. `pulse` makes the door breathe and `glow`
/// is how strong its halo is.
fn trace(o: V3, d: V3, pulse: f32, glow: f32) -> V3 {
    let mut d = d;
    for a in d.iter_mut() {
        if a.abs() < 1e-6 {
            *a = 1e-6;
        }
    }
    let (mut best, mut what) = (f32::INFINITY, Hit::Sky);
    for b in BOXES {
        if let Some((t, axis, sign)) = hit_box(o, d, b)
            && t < best
        {
            best = t;
            what = Hit::Box(b, axis, sign);
        }
    }
    if d[1] < 0.0 {
        let t = -o[1] / d[1];
        if t > 0.0 && t < best {
            best = t;
            what = Hit::Floor;
        }
    }

    let mut color = match what {
        Hit::Sky => [0.012, 0.012, 0.02],
        Hit::Floor => {
            let p = add(o, mul(d, best));
            let cell = ((p[0] / 2.0).floor() + (p[2] / 2.0).floor()) as i32;
            let tile = if cell & 1 == 0 { 0.075 } else { 0.055 };
            let line = (p[0] / 2.0).rem_euclid(1.0) < 0.035 || (p[2] / 2.0).rem_euclid(1.0) < 0.035;
            let base = if line { [0.14, 0.14, 0.18] } else { [tile, tile, tile * 1.35] };
            // The door throws a wedge of light down the floor towards us.
            let dz = DOOR_C[2] - p[2];
            let mut light = 0.0;
            if dz > 0.0 {
                let cone = (1.0 - p[0].abs() / (3.0 + dz * 0.45)).max(0.0);
                light = 1.6 / (1.0 + dz * dz / 50.0) * cone.powf(1.4);
            }
            // And the kid blocks some of it, so a long shadow falls towards the camera.
            if p[2] < 0.3 && p[2] > -9.0 && p[0].abs() < 0.9 + (0.3 - p[2]) * 0.04 {
                light *= 0.12;
            }
            mul(add(base, mul(YELLOW, light * 0.5)), (-best / 40.0).exp())
        }
        Hit::Box(b, axis, sign) => {
            let p = add(o, mul(d, best));
            match b.kind {
                Kind::Child => {
                    let mut n = [0.0; 3];
                    n[axis] = sign;
                    let lit = dot(n, norm(sub(DOOR_C, p))).max(0.0);
                    // Only the edges catch the light: a dark shape with a thin glowing outline.
                    let mut edge = f32::INFINITY;
                    for a in (0..3).filter(|&a| a != axis) {
                        edge = edge.min((p[a] - b.lo[a]).min(b.hi[a] - p[a]));
                    }
                    let rim = if edge < 0.09 { 0.2 + 0.3 * pulse } else { 0.0 };
                    add(CHILD_BASE, mul(YELLOW, lit * 0.5 + rim))
                }
                Kind::Door => {
                    let mut color = mul([1.0, 0.82, 0.22], pulse);
                    if axis == 2 && (p[0].abs() < 0.05 || panel_edge(p[0], p[1])) {
                        color = mul(color, 0.62);
                    }
                    if axis != 2 {
                        color = mul(color, 0.5);
                    }
                    color
                }
                Kind::Knob => [1.0, 0.96, 0.7],
                Kind::Frame => [0.2, 0.14, 0.04],
            }
        }
    };

    // A halo of light hugging the door, in front of everything but the kid.
    let to_door = sub(DOOR_C, o);
    let along = dot(to_door, d);
    if along > 0.0 {
        let perp2 = dot(to_door, to_door) - along * along;
        // Tight on purpose: it only lights the air right around the door, not the room.
        let mut halo = glow * (-perp2 / 1.8).exp();
        if best < along && matches!(what, Hit::Box(b, ..) if b.kind == Kind::Child) {
            halo *= 0.2;
        }
        color = add(color, mul(YELLOW, halo * 0.5));
    }
    color
}

/// Squash a colour to a few steps, using the pixel's place to choose which way to round.
fn quantize(color: V3, x: usize, y: usize) -> [u8; 3] {
    let bias = BAYER[y % 4][x % 4] / 16.0;
    let mut out = [0u8; 3];
    for (step, value) in out.iter_mut().zip(color) {
        let v = value.clamp(0.0, 1.0).powf(0.7);
        *step = (v * LEVELS + bias).floor().min(LEVELS) as u8;
    }
    out
}

pub struct Cutscene {
    t: f32,
    /// How many letters of the caption are showing.
    shown: usize,
    /// When each letter appears.
    times: Vec<f32>,
    pixels: Vec<[u8; 3]>,
}

impl Cutscene {
    pub fn new() -> Self {
        let mut at = SPEECH_START;
        let times = TEXT
            .chars()
            .map(|c| {
                let now = at;
                // Pauses on the dots, like somebody trailing off.
                at += match c {
                    '.' => 0.34,
                    ' ' => 0.12,
                    _ => 0.085,
                };
                now
            })
            .collect();
        let mut scene = Cutscene { t: 0.0, shown: 0, times, pixels: vec![[0; 3]; W * H] };
        scene.render();
        scene
    }

    /// Move on by `dt` seconds. Returns the place in the caption of every letter that has just
    /// appeared (spaces are silent), so the caller can play a blip for each.
    pub fn advance(&mut self, dt: f32) -> Vec<usize> {
        self.t += dt;
        let now = self.times.iter().take_while(|&&at| at <= self.t).count();
        let fresh = (self.shown..now).filter(|&i| TEXT.chars().nth(i) != Some(' ')).collect();
        self.shown = now;
        self.render();
        fresh
    }

    pub fn finished(&self) -> bool {
        self.t >= TOTAL
    }

    fn fade(&self) -> f32 {
        (self.t / FADE_IN).min((TOTAL - self.t) / FADE_OUT).clamp(0.0, 1.0)
    }

    fn render(&mut self) {
        let (eye, at) = camera(self.t);
        let forward = norm(sub(at, eye));
        let right = norm(cross([0.0, 1.0, 0.0], forward));
        let up = cross(forward, right);
        let half = (FOV / 2.0).tan();
        let aspect = W as f32 / H as f32;
        let pulse = 0.93 + 0.07 * (self.t * 5.0).sin();
        // The halo swells towards the end, as if the door were swallowing the room.
        let glow = 0.45 + 0.6 * ((self.t - (TOTAL - 4.5)) / 4.5).clamp(0.0, 1.0);
        let fade = self.fade();
        for y in 0..H {
            for x in 0..W {
                let u = ((x as f32 + 0.5) / W as f32 * 2.0 - 1.0) * half * aspect;
                let v = (1.0 - (y as f32 + 0.5) / H as f32 * 2.0) * half;
                let d = norm(add(forward, add(mul(right, u), mul(up, v))));
                let color = mul(trace(eye, d, pulse, glow), fade);
                self.pixels[y * W + x] = quantize(color, x, y);
            }
        }
    }

    pub fn draw(&self, frame: &mut Frame) {
        let black = [0.0; 3];
        frame.hud_rect(Rect::new(0.0, 0.0, SCREEN[0], SCREEN[1]), black);
        for y in 0..H {
            let mut x = 0;
            while x < W {
                let c = self.pixels[y * W + x];
                let mut end = x + 1;
                while end < W && self.pixels[y * W + end] == c {
                    end += 1;
                }
                if c != [0, 0, 0] {
                    let color = [f32::from(c[0]) / LEVELS, f32::from(c[1]) / LEVELS, f32::from(c[2]) / LEVELS];
                    let rect = Rect::new(x as f32 * PIXEL, y as f32 * PIXEL, (end - x) as f32 * PIXEL, PIXEL);
                    frame.hud_rect(rect, color);
                }
                x = end;
            }
        }
        // Black bars, like a film.
        frame.hud_rect(Rect::new(0.0, 0.0, SCREEN[0], 45.0), black);
        frame.hud_rect(Rect::new(0.0, SCREEN[1] - 45.0, SCREEN[0], 45.0), black);

        let fade = self.fade();
        if self.t >= SPEECH_START - 0.2 && self.t < TOTAL - FADE_OUT - 0.2 {
            // A white-edged box, with the caption typed out inside it.
            frame.hud_rect(Rect::new(130.0, 410.0, 700.0, 96.0), [0.92, 0.92, 0.92]);
            frame.hud_rect(Rect::new(136.0, 416.0, 688.0, 84.0), black);
            if self.shown > 0 {
                let scale = 4.0;
                let letters: String = TEXT.chars().take(self.shown).collect();
                let width = (self.shown as f32 * 4.0 - 1.0) * scale;
                // Centred text would shuffle sideways as letters appear, so line it up on the left.
                frame.hud_text(&letters, renderscythe::vec2(170.0 + width / 2.0, 458.0), scale, [0.88, 0.88, 0.9]);
            }
        }
        if self.t < 5.0 {
            let dim = 0.4 * fade;
            frame.hud_text("ESC - SKIP", renderscythe::vec2(890.0, 520.0), 2.0, [dim, dim, dim + 0.02]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caption_types_out_one_blip_per_letter_and_it_can_be_drawn() {
        assert!(TEXT.chars().all(|c| c.is_ascii_uppercase() || c == ' ' || c == '.'));
        let mut scene = Cutscene::new();
        let mut blips = Vec::new();
        while !scene.finished() {
            blips.extend(scene.advance(1.0 / 60.0));
        }
        let letters = TEXT.chars().filter(|&c| c != ' ').count();
        assert_eq!(blips.len(), letters);
        assert!(blips.windows(2).all(|w| w[0] < w[1]), "letters come out in order");
        assert_eq!(scene.shown, TEXT.chars().count());
    }

    #[test]
    fn the_camera_moves_right_while_the_kid_speaks() {
        let (start, _) = camera(SPEECH_START);
        let (later, _) = camera(SPEECH_START + 3.0);
        assert!(later[0] > start[0] + 1.0, "{start:?} {later:?}");
        // Always behind the kid, who is at z = 0, and the door is ahead of both.
        assert!(start[2] < -5.0 && later[2] < -5.0);
        assert!(DOOR_C[2] > 5.0);
    }

    #[test]
    fn the_door_glows_yellow_and_the_kid_is_a_dark_shape() {
        for t in [0.5, SPEECH_START + 1.0, TOTAL - 3.0] {
            let (eye, _) = camera(t);
            let door = trace(eye, norm(sub(DOOR_C, eye)), 1.0, 0.45);
            assert!(door[0] > 0.7 && door[0] > door[1] && door[1] > door[2], "door at {t}: {door:?}");
            let kid = trace(eye, norm(sub([0.0, 1.8, 0.0], eye)), 1.0, 0.45);
            assert!(kid.iter().all(|&c| c < 0.3), "kid at {t}: {kid:?}");
        }
    }

    #[test]
    fn it_fades_in_from_black_and_out_to_black() {
        let mut scene = Cutscene::new();
        assert!(scene.pixels.iter().all(|&p| p == [0, 0, 0]), "starts black");
        for _ in 0..(6.0 * 60.0) as usize {
            scene.advance(1.0 / 60.0);
        }
        assert!(scene.pixels.iter().any(|&p| p != [0, 0, 0]));
        // Drawing a frame must not panic.
        scene.draw(&mut Frame::default());
        while !scene.finished() {
            scene.advance(1.0 / 60.0);
        }
        assert!(scene.pixels.iter().all(|&p| p == [0, 0, 0]), "ends black");
    }
}
