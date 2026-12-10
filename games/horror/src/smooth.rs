//! In-between states, so movement looks smooth at any refresh rate.

use crate::sim::Snapshot;
use renderscythe::Vec2;

/// Anything that moved further than this in one go was teleported: do not slide it.
const TELEPORT: f32 = 60.0;

fn position(from: [f32; 2], to: [f32; 2], t: f32) -> [f32; 2] {
    let (a, b) = (Vec2::from(from), Vec2::from(to));
    if a.distance(b) > TELEPORT { to } else { a.lerp(b, t).into() }
}

pub fn aim(from: [f32; 2], to: [f32; 2], t: f32) -> [f32; 2] {
    let (a, b) = (Vec2::from(from), Vec2::from(to));
    if a == Vec2::ZERO || b == Vec2::ZERO {
        return to;
    }
    // Rotate the short way round.
    Vec2::from_angle(a.angle_to(b) * t).rotate(a).into()
}

/// `to`, with everything that moves placed `t` of the way from where it was in `from`.
pub fn between(from: &Snapshot, to: &Snapshot, t: f32) -> Snapshot {
    let mut result = to.clone();
    if from.level != to.level || from.custom != to.custom {
        return result;
    }
    for (new, old) in result.players.iter_mut().zip(&from.players) {
        if let (Some(new), Some(old)) = (new, old) {
            new.pos = position(old.pos, new.pos, t);
            new.aim = aim(old.aim, new.aim, t);
        }
    }
    for (new, old) in result.monsters.iter_mut().zip(&from.monsters) {
        new.pos = position(old.pos, new.pos, t);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    #[test]
    fn moves_part_way_but_never_slides_a_teleport() {
        let from = Sim::new().snapshot();
        let mut to = from.clone();
        let start = from.players[0].unwrap().pos;
        to.players[0].as_mut().unwrap().pos = [start[0] + 10.0, start[1]];
        to.monsters[0].pos = [0.0, 0.0];
        let middle = between(&from, &to, 0.5);
        assert_eq!(middle.players[0].unwrap().pos, [start[0] + 5.0, start[1]]);
        assert_eq!(middle.monsters[0].pos, [0.0, 0.0]);
        let turned = aim([1.0, 0.0], [0.0, 1.0], 0.5);
        assert!((turned[0] - turned[1]).abs() < 1e-5);
    }
}
