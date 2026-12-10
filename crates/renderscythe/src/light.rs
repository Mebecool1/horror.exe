use glam::Vec2;
use std::f32::consts::PI;

/// A point or cone light.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub pos: Vec2,
    /// Unit vector.
    pub direction: Vec2,
    /// Half the cone angle in radians. `PI` means all round.
    pub half_angle: f32,
    pub range: f32,
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Light {
    pub fn point(pos: Vec2, range: f32) -> Self {
        Light { pos, direction: Vec2::X, half_angle: PI, range, color: [1.0; 3], intensity: 1.0 }
    }

    /// `angle` is the full width of the cone in radians.
    pub fn cone(pos: Vec2, direction: Vec2, angle: f32, range: f32) -> Self {
        Light {
            direction: direction.try_normalize().unwrap_or(Vec2::X),
            half_angle: (angle * 0.5).clamp(0.0, PI),
            ..Light::point(pos, range)
        }
    }

    pub(crate) fn covers(&self, point: Vec2) -> bool {
        let offset = point - self.pos;
        let distance = offset.length();
        self.intensity > 0.0
            && distance < self.range
            && (distance < 1e-3
                || self.half_angle >= PI
                || offset.dot(self.direction) / distance >= self.half_angle.cos())
    }
}

/// A cone light with a battery and flicker. Use `light()` each frame.
#[derive(Clone, Debug)]
pub struct Flashlight {
    pub pos: Vec2,
    pub direction: Vec2,
    pub on: bool,
    angle: f32,
    range: f32,
    color: [f32; 3],
    flicker: f32,
    capacity: f32,
    charge: f32,
    time: f32,
}

impl Default for Flashlight {
    fn default() -> Self {
        Flashlight {
            pos: Vec2::ZERO,
            direction: Vec2::X,
            on: true,
            angle: 45.0_f32.to_radians(),
            range: 420.0,
            color: [1.0, 0.93, 0.78],
            flicker: 0.0,
            capacity: f32::INFINITY,
            charge: f32::INFINITY,
            time: 0.0,
        }
    }
}

impl Flashlight {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn angle(mut self, radians: f32) -> Self {
        self.angle = radians;
        self
    }

    pub fn range(mut self, range: f32) -> Self {
        self.range = range;
        self
    }

    pub fn color(mut self, color: [f32; 3]) -> Self {
        self.color = color;
        self
    }

    /// 0.0 is steady, 1.0 can cut out completely.
    pub fn flicker(mut self, amount: f32) -> Self {
        self.flicker = amount.clamp(0.0, 1.0);
        self
    }

    /// Seconds of light. Without this the battery never runs out.
    pub fn battery(mut self, seconds: f32) -> Self {
        self.capacity = seconds.max(0.001);
        self.charge = self.capacity;
        self
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        if self.on {
            self.charge = (self.charge - dt).max(0.0);
        }
    }

    pub fn recharge(&mut self) {
        self.charge = self.capacity;
    }

    /// Add a fraction of a full battery, e.g. 0.35. Does nothing without a battery.
    pub fn add_charge(&mut self, fraction: f32) {
        if self.capacity.is_finite() {
            self.charge = (self.charge + fraction * self.capacity).clamp(0.0, self.capacity);
        }
    }

    /// Remaining battery from 0.0 to 1.0.
    pub fn charge(&self) -> f32 {
        if self.capacity.is_infinite() { 1.0 } else { self.charge / self.capacity }
    }

    pub fn light(&self) -> Light {
        // Value noise: a new pseudo-random level 18 times a second.
        let step = (self.time * 18.0) as u32;
        let noise = (step.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_535.0;
        // The beam fades over the last fifth of the battery.
        let fade = (self.charge() * 5.0).min(1.0);
        let intensity = if self.on { fade * (1.0 - self.flicker * noise * noise) } else { 0.0 };
        Light {
            color: self.color,
            intensity,
            ..Light::cone(self.pos, self.direction, self.angle, self.range)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_drains_to_darkness() {
        let mut torch = Flashlight::new().battery(10.0);
        assert_eq!(torch.light().intensity, 1.0);
        torch.update(20.0);
        assert_eq!(torch.light().intensity, 0.0);
        torch.recharge();
        assert_eq!(torch.charge(), 1.0);
    }
}
