//! Walls, raycasts and visibility. Pure CPU code, shared by rendering and game logic.

use crate::Light;
use glam::Vec2;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub pos: Vec2,
    pub size: Vec2,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { pos: Vec2::new(x, y), size: Vec2::new(w, h) }
    }

    pub fn corners(&self) -> [Vec2; 4] {
        let (a, b) = (self.pos, self.pos + self.size);
        [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)]
    }

    pub fn overlaps(&self, other: &Rect) -> bool {
        self.pos.x < other.pos.x + other.size.x
            && other.pos.x < self.pos.x + self.size.x
            && self.pos.y < other.pos.y + other.size.y
            && other.pos.y < self.pos.y + self.size.y
    }
}

/// The solid things that block light, sight and movement.
#[derive(Default)]
pub struct World {
    pub walls: Vec<Rect>,
}

impl World {
    /// Distance along unit vector `dir` to the first wall, capped at `max`.
    pub fn raycast(&self, origin: Vec2, dir: Vec2, max: f32) -> f32 {
        let mut best = max;
        for wall in &self.walls {
            let c = wall.corners();
            for i in 0..4 {
                let (a, edge) = (c[i], c[(i + 1) % 4] - c[i]);
                let denom = dir.perp_dot(edge);
                if denom.abs() < 1e-6 {
                    continue;
                }
                let t = (a - origin).perp_dot(edge) / denom;
                let u = (a - origin).perp_dot(dir) / denom;
                if t >= 0.0 && t < best && (-1e-5..=1.00001).contains(&u) {
                    best = t;
                }
            }
        }
        best
    }

    pub fn line_of_sight(&self, from: Vec2, to: Vec2) -> bool {
        let distance = from.distance(to);
        distance < 1e-3 || self.raycast(from, (to - from) / distance, distance) >= distance - 1e-3
    }

    /// Is `point` inside the light's range and cone with nothing in the way?
    pub fn is_lit(&self, point: Vec2, light: &Light) -> bool {
        light.covers(point) && self.line_of_sight(light.pos, point)
    }

    /// Can a square of side `size` centred on `p` stand there?
    pub fn fits(&self, p: Vec2, size: f32) -> bool {
        let body = Rect { pos: p - Vec2::splat(size / 2.0), size: Vec2::splat(size) };
        !self.walls.iter().any(|w| w.overlaps(&body))
    }

    fn can_walk(&self, from: Vec2, to: Vec2, size: f32) -> bool {
        let body = Rect { pos: Vec2::splat(-size / 2.0), size: Vec2::splat(size) };
        body.corners().iter().all(|&o| self.line_of_sight(from + o, to + o))
    }

    /// The point to walk towards to get from `from` to `to` inside `bounds`, going
    /// around walls. Returns `None` if there is no way to get any closer.
    pub fn next_step(&self, from: Vec2, to: Vec2, size: f32, bounds: Rect) -> Option<Vec2> {
        if self.can_walk(from, to, size) {
            return Some(to);
        }
        // Breadth-first search over a grid.
        const CELL: f32 = 20.0;
        let cols = (bounds.size.x / CELL).ceil() as i32;
        let rows = (bounds.size.y / CELL).ceil() as i32;
        if cols <= 0 || rows <= 0 {
            return None;
        }
        let centre = |(x, y): (i32, i32)| bounds.pos + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * CELL;
        let index = |(x, y): (i32, i32)| (y * cols + x) as usize;
        let cell = ((from - bounds.pos) / CELL).floor();
        let start = ((cell.x as i32).clamp(0, cols - 1), (cell.y as i32).clamp(0, rows - 1));
        let mut parent = vec![None; (cols * rows) as usize];
        parent[index(start)] = Some(start);
        let mut queue = VecDeque::from([start]);
        let mut best = start;
        while let Some(here) = queue.pop_front() {
            if centre(here).distance_squared(to) < centre(best).distance_squared(to) {
                best = here;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (here.0 + dx, here.1 + dy);
                if next.0 < 0 || next.1 < 0 || next.0 >= cols || next.1 >= rows {
                    continue;
                }
                if parent[index(next)].is_none() && self.fits(centre(next), size) {
                    parent[index(next)] = Some(here);
                    queue.push_back(next);
                }
            }
        }
        // Walk the path backwards and head for the furthest point reachable in a straight line.
        let mut here = best;
        while here != start {
            if self.can_walk(from, centre(here), size) {
                return Some(centre(here));
            }
            here = parent[index(here)]?;
        }
        (from.distance(centre(start)) > 0.5).then(|| centre(start))
    }

    /// Outline of the area the light reaches, ordered by angle (excluding the origin).
    /// `bleed` lets light creep that far into walls so their edges are visible.
    pub(crate) fn visibility(&self, light: &Light, bleed: f32) -> Vec<Vec2> {
        let half = light.half_angle.min(PI);
        let heading = light.direction.to_angle();
        // Angles are relative to the heading, so cones never wrap around.
        let steps = 96;
        let mut angles: Vec<f32> =
            (0..=steps).map(|i| -half + 2.0 * half * i as f32 / steps as f32).collect();
        for corner in self.walls.iter().flat_map(Rect::corners) {
            let rel = ((corner - light.pos).to_angle() - heading + PI).rem_euclid(TAU) - PI;
            for a in [rel - 1e-4, rel, rel + 1e-4] {
                if a.abs() <= half {
                    angles.push(a);
                }
            }
        }
        angles.sort_by(f32::total_cmp);
        angles
            .into_iter()
            .map(|a| {
                let dir = Vec2::from_angle(heading + a);
                let hit = self.raycast(light.pos, dir, light.range);
                light.pos + dir * (hit + bleed).min(light.range)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;

    fn world() -> World {
        World { walls: vec![Rect::new(100.0, -20.0, 20.0, 40.0)] }
    }

    #[test]
    fn walls_block_rays_and_light() {
        let w = world();
        assert!((w.raycast(Vec2::ZERO, Vec2::X, 500.0) - 100.0).abs() < 1e-3);
        let light = Light::point(Vec2::ZERO, 500.0);
        assert!(w.is_lit(vec2(50.0, 0.0), &light));
        assert!(!w.is_lit(vec2(200.0, 0.0), &light));
        assert!(w.is_lit(vec2(0.0, 200.0), &light));
    }

    #[test]
    fn cone_ignores_what_is_behind() {
        let light = Light::cone(Vec2::ZERO, -Vec2::X, 1.0, 300.0);
        assert!(World::default().is_lit(vec2(-100.0, 0.0), &light));
        assert!(!World::default().is_lit(vec2(100.0, 0.0), &light));
    }

    #[test]
    fn visibility_stops_at_walls() {
        let light = Light::cone(Vec2::ZERO, Vec2::X, 0.1, 500.0);
        let outline = world().visibility(&light, 0.0);
        assert!(!outline.is_empty());
        assert!(outline.iter().all(|p| p.x <= 100.01));
    }
}
