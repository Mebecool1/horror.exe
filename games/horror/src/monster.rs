//! The red guy. He only knows what he sees and hears, plus the map and what you came for.
//! He leads you in a chase, checks the keys you still need, and lies in wait.

use crate::difficulty::Tuning;
use renderscythe::*;

pub const SIZE: f32 = 18.0;

/// What one monster can perceive in one update.
pub struct Senses<'a> {
    pub world: &'a World,
    pub bounds: Rect,
    pub player: Vec2,
    /// The flashlight is on him, which freezes him.
    pub lit: bool,
    /// Keys still on the floor. He only learns one is gone by seeing its empty spot.
    pub keys: &'a [Vec2],
    pub door: Option<Vec2>,
}

struct Chase {
    /// Where he is heading.
    goal: Vec2,
    last_seen: Vec2,
    /// Which way you were moving when he last saw you.
    heading: Vec2,
    hidden: f32,
    /// Where you were when you first got out of sight (your first turn).
    first_turn: Option<Vec2>,
    /// He has reached the spot he was heading for (his first turn).
    rounded: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Plan {
    Wander(Vec2),
    /// Check on something you want, and maybe wait there.
    Stake(Vec2),
    /// Hurry to a noise or a call.
    Investigate(Vec2),
    /// Stand silently for this many seconds.
    Ambush(f32),
}

pub struct Monster {
    pub pos: Vec2,
    pub stun: f32,
    /// Time until his next audible footstep.
    pub step_timer: f32,
    chase: Option<Chase>,
    /// Which player he is paying attention to.
    pub target: Option<u8>,
    plan: Plan,
    /// Key spots he believes still hold a key.
    beliefs: Vec<Vec2>,
    goal_time: f32,
    previous_player: Option<Vec2>,
    velocity: Vec2,
    seed: u32,
    /// How fast he is and how far he sees, from the difficulty.
    tuning: Tuning,
}

impl Monster {
    pub fn new(pos: Vec2, seed: u32, key_spots: &[Vec2]) -> Self {
        Monster {
            pos,
            stun: 0.0,
            step_timer: 0.0,
            chase: None,
            target: None,
            plan: Plan::Wander(pos),
            beliefs: key_spots.to_vec(),
            goal_time: 0.0,
            previous_player: None,
            velocity: Vec2::ZERO,
            seed: seed | 1,
            tuning: Tuning::NORMAL,
        }
    }

    /// The same, on another difficulty.
    pub fn tuned(mut self, tuning: Tuning) -> Self {
        self.tuning = tuning;
        self
    }

    pub fn chasing(&self) -> bool {
        self.chase.is_some()
    }

    /// Pick who to watch: stick with a visible target, else the nearest one in view,
    /// else keep after the same one.
    pub fn choose_target(&mut self, world: &World, players: &[(u8, Vec2)]) -> Option<u8> {
        let range = if self.chase.is_some() { self.tuning.chase_range } else { self.tuning.sight_range };
        let pos = self.pos;
        let visible = |p: Vec2| pos.distance(p) < range && world.line_of_sight(pos, p);
        let current = players.iter().find(|(id, _)| Some(*id) == self.target);
        let closest = |a: &&(u8, Vec2), b: &&(u8, Vec2)| {
            a.1.distance_squared(pos).total_cmp(&b.1.distance_squared(pos))
        };
        let chosen = current
            .filter(|(_, p)| visible(*p))
            .or_else(|| players.iter().filter(|(_, p)| visible(*p)).min_by(closest))
            .or(current)
            .or_else(|| players.iter().min_by(closest))
            .map(|&(id, _)| id);
        if chosen != self.target {
            // Whoever he was after is gone, and the new one has not been seen.
            let seen = players.iter().any(|&(id, p)| Some(id) == chosen && visible(p));
            if current.is_none() && !seen {
                self.chase = None;
            }
            self.target = chosen;
            self.previous_player = None;
        }
        chosen
    }

    /// Something made a noise, or another one called out.
    pub fn alert(&mut self, at: Vec2) {
        if self.chase.is_none() {
            self.plan = Plan::Investigate(at);
            self.goal_time = 0.0;
        }
    }

    /// Returns true if he moved.
    pub fn update(&mut self, senses: &Senses, dt: f32) -> bool {
        self.stun = (self.stun - dt).max(0.0);
        let previous = self.previous_player.replace(senses.player).unwrap_or(senses.player);
        self.velocity = (senses.player - previous) / dt.max(1e-4);
        self.look(senses.world, senses.player, dt);
        if self.stun > 0.0 || senses.lit {
            return false;
        }
        self.notice_missing_keys(senses);

        let (goal, speed) = match (&self.chase, self.plan) {
            (Some(chase), _) => (chase.goal, self.tuning.chase_speed),
            (None, Plan::Wander(goal) | Plan::Stake(goal)) => (goal, self.tuning.wander_speed),
            (None, Plan::Investigate(goal)) => (goal, self.tuning.hurry_speed),
            (None, Plan::Ambush(left)) => {
                if left > dt {
                    self.plan = Plan::Ambush(left - dt);
                } else {
                    self.next_goal(senses);
                }
                return false;
            }
        };
        self.goal_time += dt;
        let before = self.pos;
        let arrived = self.pos.distance(goal) < 12.0
            || self.goal_time > 15.0
            || !self.step_towards(senses.world, senses.bounds, goal, speed * dt);
        if arrived {
            self.next_goal(senses);
        }
        self.pos != before
    }

    /// Start, refresh or give up a chase.
    fn look(&mut self, world: &World, player: Vec2, dt: f32) {
        let range = if self.chase.is_some() { self.tuning.chase_range } else { self.tuning.sight_range };
        let visible = self.pos.distance(player) < range && world.line_of_sight(self.pos, player);
        if visible && self.stun == 0.0 {
            if self.chase.is_none() {
                self.goal_time = 0.0;
            }
            self.chase = Some(Chase {
                goal: self.intercept(world, player),
                last_seen: player,
                heading: self.velocity.normalize_or_zero(),
                hidden: 0.0,
                first_turn: None,
                rounded: false,
            });
        } else if !visible && let Some(chase) = &mut self.chase {
            chase.hidden += dt;
            let first = *chase.first_turn.get_or_insert(player);
            // A second corner before he has rounded the first one.
            let turned_twice = !chase.rounded
                && first.distance(player) > 60.0
                && !world.line_of_sight(first, player);
            if turned_twice || chase.hidden > self.tuning.escape_time {
                self.lose_track();
            }
        }
    }

    /// Head for where you are going to be, not where you are.
    fn intercept(&self, world: &World, player: Vec2) -> Vec2 {
        let to_player = player - self.pos;
        let ahead = player + self.velocity * (to_player.length() / (self.tuning.chase_speed * 2.0)).min(0.8);
        let sensible = to_player.length() > 70.0
            && (ahead - self.pos).dot(to_player) > 0.0
            && world.fits(ahead, SIZE)
            && world.line_of_sight(player, ahead)
            && world.line_of_sight(self.pos, ahead);
        if sensible { ahead } else { player }
    }

    /// You got away, so he goes to wait by whatever you are likely to want next.
    fn lose_track(&mut self) {
        let Some(chase) = self.chase.take() else { return };
        self.goal_time = 0.0;
        let guess = chase.last_seen + chase.heading * 200.0;
        self.plan = match nearest(&self.beliefs, guess) {
            Some(spot) => Plan::Stake(spot),
            None => Plan::Investigate(chase.last_seen),
        };
    }

    fn notice_missing_keys(&mut self, senses: &Senses) {
        let pos = self.pos;
        let missing = self.beliefs.iter().copied().find(|&spot| {
            !senses.keys.contains(&spot)
                && pos.distance(spot) < self.tuning.sight_range
                && senses.world.line_of_sight(pos, spot)
        });
        if let Some(spot) = missing {
            // You have been here. Look around.
            self.beliefs.retain(|&b| b != spot);
            self.alert(spot);
        }
    }

    fn next_goal(&mut self, senses: &Senses) {
        self.goal_time = 0.0;
        if let Some(chase) = &mut self.chase {
            if !chase.rounded {
                // Guess that you kept going the same way.
                chase.rounded = true;
                let ahead = [160.0, 100.0, 50.0]
                    .map(|d| chase.goal + chase.heading * d)
                    .into_iter()
                    .find(|&p| senses.world.fits(p, SIZE));
                chase.goal = ahead.unwrap_or(chase.goal);
                return;
            }
            let random = self.random_point(senses.world, senses.bounds);
            let near = self.pos + (random - self.pos).clamp_length_max(150.0);
            let goal = if senses.world.fits(near, SIZE) { near } else { random };
            if let Some(chase) = &mut self.chase {
                chase.goal = goal;
            }
            return;
        }
        // Having reached something you want, he may wait there.
        if matches!(self.plan, Plan::Stake(_)) && self.random() < 0.6 {
            self.plan = Plan::Ambush(3.0 + 4.0 * self.random());
            return;
        }
        let spot = if self.random() < 0.5 {
            let pick = (self.random() * self.beliefs.len() as f32) as usize;
            // With every key gone, he knows you are heading for the door.
            self.beliefs.get(pick.min(self.beliefs.len().saturating_sub(1))).copied().or(senses.door)
        } else {
            None
        };
        self.plan = match spot {
            Some(spot) => Plan::Stake(spot),
            None => Plan::Wander(self.random_point(senses.world, senses.bounds)),
        };
    }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32
    }

    fn random_point(&mut self, world: &World, bounds: Rect) -> Vec2 {
        for _ in 0..32 {
            let p = bounds.pos + vec2(self.random(), self.random()) * bounds.size;
            if world.fits(p, SIZE) {
                return p;
            }
        }
        self.pos
    }

    /// Walk towards `goal` around walls. False if he cannot get any closer.
    pub fn step_towards(&mut self, world: &World, bounds: Rect, goal: Vec2, distance: f32) -> bool {
        let Some(target) = world.next_step(self.pos, goal, SIZE, bounds) else {
            return false;
        };
        let step = (target - self.pos).clamp_length_max(distance);
        for part in [vec2(step.x, 0.0), vec2(0.0, step.y)] {
            if world.fits(self.pos + part, SIZE) {
                self.pos += part;
            }
        }
        true
    }

    /// Does a shot from `from` along unit vector `direction` hit him?
    pub fn is_hit(&self, world: &World, from: Vec2, direction: Vec2) -> bool {
        let offset = self.pos - from;
        let along = offset.dot(direction);
        // A little forgiving: within 14 pixels of his centre.
        along > 0.0
            && offset.perp_dot(direction).abs() < 14.0
            && world.raycast(from, direction, along) >= along
    }
}

fn nearest(points: &[Vec2], to: Vec2) -> Option<Vec2> {
    points.iter().copied().min_by(|a, b| a.distance_squared(to).total_cmp(&b.distance_squared(to)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: Rect = Rect { pos: vec2(-400.0, -400.0), size: vec2(800.0, 800.0) };

    fn world() -> World {
        World {
            walls: vec![
                Rect::new(100.0, -200.0, 20.0, 400.0),
                Rect::new(150.0, 150.0, 150.0, 20.0),
            ],
        }
    }

    fn monster(pos: Vec2) -> Monster {
        Monster::new(pos, 7, &[])
    }

    fn senses<'a>(world: &'a World, player: Vec2, keys: &'a [Vec2]) -> Senses<'a> {
        Senses { world, bounds: BOUNDS, player, lit: false, keys, door: None }
    }

    #[test]
    fn only_close_sight_starts_a_chase() {
        let mut m = monster(Vec2::ZERO);
        m.look(&world(), vec2(200.0, 0.0), 0.1);
        assert!(!m.chasing());
        m.look(&World::default(), vec2(Tuning::NORMAL.sight_range + 10.0, 0.0), 0.1);
        assert!(!m.chasing());
        m.look(&World::default(), vec2(Tuning::NORMAL.sight_range - 10.0, 0.0), 0.1);
        assert!(m.chasing());
    }

    #[test]
    fn staying_hidden_escapes() {
        let mut m = monster(Vec2::ZERO);
        m.look(&world(), vec2(0.0, 50.0), 0.1);
        m.look(&world(), vec2(200.0, 0.0), Tuning::NORMAL.escape_time - 0.1);
        assert!(m.chasing());
        m.look(&world(), vec2(200.0, 0.0), 0.2);
        assert!(!m.chasing());
    }

    #[test]
    fn he_investigates_noises_and_empty_key_spots() {
        let open = World::default();
        let spot = vec2(100.0, 0.0);
        let far = vec2(0.0, 5000.0);
        let mut m = Monster::new(Vec2::ZERO, 7, &[spot]);
        m.alert(vec2(-50.0, 0.0));
        assert_eq!(m.plan, Plan::Investigate(vec2(-50.0, 0.0)));
        m.notice_missing_keys(&senses(&open, far, &[spot]));
        assert_eq!(m.beliefs, [spot]);
        m.notice_missing_keys(&senses(&open, far, &[]));
        assert!(m.beliefs.is_empty());
        assert_eq!(m.plan, Plan::Investigate(spot));
    }

    #[test]
    fn ambush_is_motionless() {
        let open = World::default();
        let mut m = monster(Vec2::ZERO);
        m.plan = Plan::Ambush(5.0);
        assert!(!m.update(&senses(&open, vec2(0.0, 5000.0), &[]), 1.0));
        assert_eq!(m.pos, Vec2::ZERO);
    }

    #[test]
    fn two_turns_before_his_one_escapes() {
        let mut monster = Monster::new(Vec2::ZERO, 7, &[]);
        monster.look(&world(), vec2(0.0, 50.0), 0.1);
        monster.look(&world(), vec2(200.0, 0.0), 0.1);
        assert!(monster.chasing());
        monster.look(&world(), vec2(200.0, 250.0), 0.1);
        assert!(!monster.chasing());
    }

    #[test]
    fn stun_holds_him_for_three_seconds() {
        let open = World::default();
        let mut m = monster(Vec2::ZERO);
        m.stun = Tuning::NORMAL.stun_time;
        let seen = senses(&open, vec2(0.0, 200.0), &[]);
        for _ in 0..29 {
            assert!(!m.update(&seen, 0.1));
        }
        for _ in 0..3 {
            m.update(&seen, 0.1);
        }
        assert!(m.pos != Vec2::ZERO);
    }

    #[test]
    fn he_goes_for_whoever_he_can_see() {
        let w = world();
        let mut m = monster(Vec2::ZERO);
        let hidden = (0, vec2(200.0, 0.0));
        let seen = (1, vec2(0.0, 250.0));
        assert_eq!(m.choose_target(&w, &[hidden, seen]), Some(1));
        // The one he was after leaves: he forgets the chase.
        m.look(&w, seen.1, 0.1);
        assert!(m.chasing());
        assert_eq!(m.choose_target(&w, &[hidden]), Some(0));
        assert!(!m.chasing());
        assert_eq!(m.choose_target(&w, &[]), None);
    }

    #[test]
    fn walls_stop_bullets() {
        let monster = Monster::new(vec2(200.0, 0.0), 7, &[]);
        assert!(monster.is_hit(&World::default(), Vec2::ZERO, Vec2::X));
        assert!(!monster.is_hit(&World::default(), Vec2::ZERO, Vec2::Y));
        assert!(!monster.is_hit(&world(), Vec2::ZERO, Vec2::X));
    }

    #[test]
    fn a_tuned_monster_spots_you_from_further_away() {
        let distance = (Tuning::NORMAL.sight_range + Tuning::NOOB.sight_range) / 2.0;
        let mut normal = monster(Vec2::ZERO);
        normal.look(&World::default(), vec2(distance, 0.0), 0.1);
        assert!(!normal.chasing());
        let mut noob = monster(Vec2::ZERO).tuned(Tuning::NOOB);
        noob.look(&World::default(), vec2(distance, 0.0), 0.1);
        assert!(noob.chasing());
        let mut easy = monster(Vec2::ZERO).tuned(Tuning::EASY);
        easy.look(&World::default(), vec2(Tuning::EASY.sight_range + 10.0, 0.0), 0.1);
        assert!(!easy.chasing());
    }

    #[test]
    fn a_tuned_monster_takes_longer_to_lose_you() {
        for tuning in [Tuning::EASY, Tuning::NORMAL, Tuning::HARD, Tuning::NOOB] {
            let mut m = monster(Vec2::ZERO).tuned(tuning);
            m.look(&world(), vec2(0.0, 50.0), 0.1);
            m.look(&world(), vec2(200.0, 0.0), tuning.escape_time - 0.1);
            assert!(m.chasing(), "gave up early at {}", tuning.escape_time);
            m.look(&world(), vec2(200.0, 0.0), 0.2);
            assert!(!m.chasing(), "never gave up at {}", tuning.escape_time);
        }
    }

    #[test]
    fn a_tuned_monster_chases_faster() {
        let open = World::default();
        let run = |tuning: Tuning| {
            let mut m = monster(Vec2::ZERO).tuned(tuning);
            m.look(&open, vec2(200.0, 0.0), 0.1);
            for _ in 0..10 {
                m.update(&senses(&open, vec2(300.0, 0.0), &[]), 0.1);
            }
            m.pos.x
        };
        assert!(run(Tuning::EASY) < run(Tuning::NORMAL));
        assert!(run(Tuning::NORMAL) < run(Tuning::HARD));
        assert!(run(Tuning::HARD) < run(Tuning::NOOB));
    }
}
