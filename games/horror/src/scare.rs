//! The jumpscare: a pixel face that lunges at the screen and shakes.

use renderscythe::*;

pub const DURATION: f32 = 1.4;

/// `#` skin, `s` shadow, `o` eye socket, `r` pupil, `m` mouth, `t` tooth.
const FACE: [&str; 18] = [
    "....########....",
    "..############..",
    ".##############.",
    ".##############.",
    "################",
    "#oooo######oooo#",
    "oooooo####oooooo",
    "ooorro####orrooo",
    "oooooo####oooooo",
    "#oooo##ss##oooo#",
    "######s##s######",
    "##mmmmmmmmmmmm##",
    ".#mtmtmtmtmtmm#.",
    ".#mmmmmmmmmmmm#.",
    ".#mmmmmmmmmmmm#.",
    "..#mtmtmtmtmm#..",
    "..##mmmmmmmm##..",
    "....########....",
];

/// `time` is seconds since the monster caught you.
pub fn draw(frame: &mut Frame, screen: Vec2, time: f32) {
    frame.hud_rect(Rect { pos: Vec2::ZERO, size: screen }, [0.05, 0.0, 0.0]);
    // Lunge from small to bigger than the screen in a tenth of a second.
    let lunge = (time / 0.1).min(1.0);
    let cell = 12.0 + 24.0 * lunge + 4.0 * time;
    let shake = vec2((time * 97.0).sin(), (time * 131.0).cos()) * 18.0;
    let size = vec2(FACE[0].len() as f32, FACE.len() as f32) * cell;
    let origin = (screen - size) / 2.0 + shake;
    for (y, row) in FACE.iter().enumerate() {
        for (x, pixel) in row.chars().enumerate() {
            let color = match pixel {
                '#' => [0.82, 0.8, 0.72],
                's' => [0.42, 0.38, 0.34],
                'o' => [0.03, 0.0, 0.0],
                'r' => [0.95, 0.05, 0.02],
                'm' => [0.18, 0.0, 0.01],
                't' => [0.9, 0.86, 0.62],
                _ => continue,
            };
            let pos = origin + vec2(x as f32, y as f32) * cell;
            // Slight overlap hides seams between cells.
            frame.hud_rect(Rect { pos, size: Vec2::splat(cell + 1.0) }, color);
        }
    }
}
