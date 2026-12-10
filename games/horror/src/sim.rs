//! The game rules for one to four players. No drawing, sound or networking here.

use crate::difficulty::{Difficulty, Tuning};
use crate::level::{LEVELS, Level, MAX_MONSTERS};
use crate::lore;
use crate::monster::{Monster, Senses};
use crate::scare;
use crate::skins::Look;
use renderscythe::*;
use serde::{Deserialize, Serialize};

pub const MAX_PLAYERS: usize = 4;
const WALK: f32 = 140.0;
const SPRINT: f32 = 220.0;
/// How far the stick must be pushed before sprint counts.
const SPRINT_PUSH: f32 = 0.8;
pub const GUN_COOLDOWN: f32 = 30.0;
pub const PLAYER: f32 = crate::monster::SIZE;

/// What a player is holding down. Presses are counters so that none are lost on the way.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
pub struct PlayerInput {
    pub movement: [f32; 2],
    /// Direction of the flashlight and gun. Zero keeps the last one.
    pub aim: [f32; 2],
    pub sprint: bool,
    pub flashlight: u32,
    pub shots: u32,
    /// How they look. Only for drawing, so the host takes anything and keeps it in range.
    pub look: Look,
}

/// What a friend tells the host about themselves each tick. A friend moves their own player and
/// reports where it ended up, so the host never sees keys or stick directions, only the result.
/// There is no anti-cheat on purpose: it is a co-op horror game, and trust keeps it simple.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
pub struct Report {
    /// Which life of the level this position belongs to (see `Snapshot::epoch`). The host
    /// ignores positions from an older one, since it has moved the friend since then.
    pub epoch: u32,
    pub pos: [f32; 2],
    /// A footstep taken this tick, so the host can play it for others and wake the monsters.
    pub step: Option<Footstep>,
    pub aim: [f32; 2],
    pub flashlight: u32,
    pub shots: u32,
    pub look: Look,
}

/// Things that happened, for sound and effects.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// `by` is a player, or `None` for one of him.
    Step {
        pos: [f32; 2],
        by: Option<u8>,
        volume: f32,
    },
    Shot {
        by: u8,
    },
    Click {
        by: u8,
    },
    Key,
    /// Somebody found the note on this level. Everyone gets to read it.
    Note {
        level: u8,
    },
    Pickup {
        by: u8,
    },
    Caught {
        who: u8,
    },
    Call {
        pos: [f32; 2],
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct PlayerView {
    pub pos: [f32; 2],
    pub aim: [f32; 2],
    pub alive: bool,
    /// Flashlight brightness.
    pub light: f32,
    /// Whether the flashlight is switched on, whatever its battery says.
    pub on: bool,
    pub charge: f32,
    pub stamina: f32,
    pub exhausted: bool,
    /// Seconds before stamina starts coming back.
    pub rest: f32,
    pub cooldown: f32,
    pub flash: bool,
    pub look: Look,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct MonsterView {
    pub pos: [f32; 2],
    pub stunned: bool,
    /// The player he is chasing.
    pub chasing: Option<u8>,
}

/// Everything needed to draw one moment. The level layout is known from its number.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Snapshot {
    pub level: u8,
    /// Changes whenever the host puts everyone somewhere new (a level starts, or a restart). A
    /// friend who sees a new number takes the host's position for them, then reports from there.
    pub epoch: u32,
    /// Zero for the built-in levels. Otherwise says which custom map this is, so a friend
    /// knows whether it already has the layout.
    pub custom: u32,
    pub won: bool,
    pub players: [Option<PlayerView>; MAX_PLAYERS],
    pub monsters: Vec<MonsterView>,
    /// Whether each of the level's batteries is lying there.
    pub batteries: Vec<bool>,
    /// The keys still on the floor.
    pub keys: Vec<[f32; 2]>,
    /// The note lying on the floor, if this level has one and nobody has read it yet.
    pub note: Option<[f32; 2]>,
    /// How many the level started with. Where they are changes every run.
    pub key_total: u8,
    /// The host's difficulty, as `Difficulty::index`.
    pub difficulty: u8,
}

/// A step taken on the way, which makes a sound.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Footstep {
    pub volume: f32,
    pub sprinting: bool,
}

/// How a body walks and tires. The host runs this for its own player, and a friend runs the same
/// code for themselves and reports the result.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub pos: Vec2,
    pub stamina: f32,
    /// Set when stamina hits zero, until it recovers a bit.
    pub exhausted: bool,
    pub rest: f32,
    pub step_timer: f32,
}

impl Motion {
    pub fn advance(&mut self, world: &World, input: &PlayerInput, dt: f32) -> Option<Footstep> {
        let direction = clean(input.movement);
        let sprinting = input.sprint && direction.length() > SPRINT_PUSH && !self.exhausted;
        if sprinting {
            self.stamina = (self.stamina - 35.0 * dt).max(0.0);
            self.exhausted = self.stamina == 0.0;
            self.rest = 0.6;
        } else {
            self.rest = (self.rest - dt).max(0.0);
            if self.rest == 0.0 {
                self.stamina = (self.stamina + 22.0 * dt).min(100.0);
            }
            self.exhausted &= self.stamina < 30.0;
        }
        let speed = if sprinting { SPRINT } else { WALK };
        let before = self.pos;
        self.pos = slide(world, self.pos, direction * speed * dt);

        self.step_timer = (self.step_timer - dt).max(0.0);
        if self.pos != before && self.step_timer == 0.0 {
            // Gentler pushes mean slower, softer steps.
            let push = direction.length();
            self.step_timer = if sprinting { 0.26 } else { 0.4 / push.max(0.5) };
            let volume = if sprinting { 0.3 } else { 0.18 * push };
            return Some(Footstep { volume, sprinting });
        }
        None
    }
}

/// A friend's latest report, waiting for the next tick.
#[derive(Default, Clone, Copy)]
struct Remote {
    pos: Option<Vec2>,
    step: Option<Footstep>,
}

pub struct Player {
    pub pos: Vec2,
    pub torch: Flashlight,
    pub alive: bool,
    stamina: f32,
    /// Set when stamina hits zero, until it recovers a bit.
    exhausted: bool,
    rest: f32,
    /// Seconds until the gun can fire again.
    pub cooldown: f32,
    muzzle_flash: f32,
    step_timer: f32,
    input: PlayerInput,
    seen_flashlight: u32,
    seen_shots: u32,
    /// Set for friends, who move themselves. The host's own player is moved by `input`.
    remote: Option<Remote>,
}

impl Player {
    fn motion(&self) -> Motion {
        Motion {
            pos: self.pos,
            stamina: self.stamina,
            exhausted: self.exhausted,
            rest: self.rest,
            step_timer: self.step_timer,
        }
    }

    fn set_motion(&mut self, motion: Motion) {
        self.pos = motion.pos;
        self.stamina = motion.stamina;
        self.exhausted = motion.exhausted;
        self.rest = motion.rest;
        self.step_timer = motion.step_timer;
    }

    fn new(pos: Vec2, tuning: &Tuning) -> Self {
        let mut torch = Flashlight::new()
            .flicker(0.15)
            .battery(tuning.torch_seconds);
        torch.pos = pos;
        Player {
            pos,
            torch,
            alive: true,
            stamina: 100.0,
            exhausted: false,
            rest: 0.0,
            cooldown: 0.0,
            muzzle_flash: 0.0,
            step_timer: 0.0,
            input: PlayerInput::default(),
            seen_flashlight: 0,
            seen_shots: 0,
            remote: None,
        }
    }
}

struct Battery {
    pos: Vec2,
    /// Seconds until it may come back. `None` while it is lying there.
    respawn: Option<f32>,
}

pub struct Sim {
    pub number: u8,
    /// The built-in level that coming back from being caught, or a restart, starts on. It is
    /// the furthest level reached, and goes back to 1 when the game is beaten.
    pub checkpoint: u8,
    /// Counts up each time everyone is placed on a level. Never zero.
    epoch: u32,
    /// A map from the editor, played instead of the built-in levels.
    pub custom: Option<Level>,
    /// Names the custom map to friends. Zero when there is none.
    pub custom_id: u32,
    pub level: Level,
    pub difficulty: Difficulty,
    pub world: World,
    pub players: [Option<Player>; MAX_PLAYERS],
    pub monsters: Vec<Monster>,
    batteries: Vec<Battery>,
    /// Keys still on the floor.
    pub keys: Vec<Vec2>,
    /// The level's note, until somebody walks over it. Your own maps have none.
    note: Option<Vec2>,
    pub won: bool,
    /// Counts down after everyone has been caught.
    wipe: f32,
    pub events: Vec<Event>,
}

fn spawn_point(level: &Level, slot: usize) -> Vec2 {
    level.spawn(slot)
}

/// One axis at a time, so bodies slide along walls.
fn slide(world: &World, mut pos: Vec2, step: Vec2) -> Vec2 {
    for part in [vec2(step.x, 0.0), vec2(0.0, step.y)] {
        if world.fits(pos + part, PLAYER) {
            pos += part;
        }
    }
    pos
}

/// Input comes off the network, so never trust it to be a sensible number.
fn clean(v: [f32; 2]) -> Vec2 {
    let v = Vec2::from(v);
    if v.is_finite() {
        v.clamp_length_max(1.0)
    } else {
        Vec2::ZERO
    }
}

impl Sim {
    pub fn new() -> Self {
        Self::build(None)
    }

    /// One of your own maps, which ends when you get out of it.
    pub fn custom(level: Level) -> Self {
        Self::build(Some(level))
    }

    fn build(custom: Option<Level>) -> Self {
        let custom_id = if custom.is_some() {
            std::time::UNIX_EPOCH
                .elapsed()
                .map_or(1, |d| d.subsec_nanos() | 1)
        } else {
            0
        };
        let mut sim = Sim {
            number: 1,
            checkpoint: 1,
            epoch: 0,
            level: custom.clone().unwrap_or_else(Level::one),
            custom,
            custom_id,
            difficulty: Difficulty::Normal,
            world: World::default(),
            players: [None, None, None, None],
            monsters: Vec::new(),
            batteries: Vec::new(),
            keys: Vec::new(),
            note: None,
            won: false,
            wipe: 0.0,
            events: Vec::new(),
        };
        sim.players[0] = Some(Player::new(sim.level.start, &sim.tuning()));
        sim.enter(1);
        sim
    }

    /// The same game on another difficulty, started again from level one.
    pub fn with_difficulty(mut self, difficulty: Difficulty) -> Self {
        self.difficulty = difficulty;
        self.restart();
        self
    }

    /// Start from the checkpoint a game was left at. Your own maps have none.
    pub fn with_checkpoint(mut self, level: u8) -> Self {
        if self.custom.is_none() {
            self.checkpoint = level.clamp(1, LEVELS);
            self.restart();
        }
        self
    }

    /// Start again from another built-in level, as a host picking where to begin. Your own
    /// maps have only the one.
    pub fn start_at(&mut self, level: u8) {
        if self.custom.is_none() {
            self.checkpoint = level.clamp(1, LEVELS);
            self.restart();
        }
    }

    /// The numbers for his speed, the batteries and the rest.
    pub fn tuning(&self) -> Tuning {
        self.difficulty.tuning()
    }

    pub fn add_player(&mut self, slot: u8) {
        let slot = usize::from(slot);
        if slot < MAX_PLAYERS {
            self.players[slot] = Some(Player::new(spawn_point(&self.level, slot), &self.tuning()));
        }
    }

    /// A friend, who moves themselves and tells us where they are (`set_report`).
    pub fn add_remote(&mut self, slot: u8) {
        self.add_player(slot);
        if let Some(Some(player)) = self.players.get_mut(usize::from(slot)) {
            player.remote = Some(Remote::default());
        }
    }

    /// Take a friend's word for where they are, and what they are doing.
    pub fn set_report(&mut self, slot: u8, report: Report) {
        let epoch = self.epoch;
        let Some(Some(player)) = self.players.get_mut(usize::from(slot)) else {
            return;
        };
        let Some(remote) = &mut player.remote else {
            return;
        };
        player.input.aim = report.aim;
        player.input.flashlight = report.flashlight;
        player.input.shots = report.shots;
        player.input.look = report.look;
        // We have moved them since they wrote this, so where they say they are is out of date.
        if report.epoch != epoch {
            return;
        }
        let pos = Vec2::from(report.pos);
        // It comes off the network, so never let a nonsense number into the world.
        if pos.is_finite() && pos.abs().max_element() < 1e6 {
            remote.pos = Some(pos);
        }
        if report.step.is_some() {
            remote.step = report.step;
        }
    }

    pub fn remove_player(&mut self, slot: u8) {
        if let Some(player) = self.players.get_mut(usize::from(slot)) {
            *player = None;
        }
    }

    pub fn set_input(&mut self, slot: u8, input: PlayerInput) {
        if let Some(Some(player)) = self.players.get_mut(usize::from(slot)) {
            player.input = input;
        }
    }

    /// Back to the checkpoint with everyone fresh. That is level one until a later one is
    /// reached.
    pub fn restart(&mut self) {
        let tuning = self.tuning();
        for (slot, player) in self.players.iter_mut().enumerate() {
            if let Some(old) = player {
                let mut new = Player::new(spawn_point(&self.level, slot), &tuning);
                new.input = old.input;
                new.seen_flashlight = old.seen_flashlight;
                new.seen_shots = old.seen_shots;
                new.remote = old.remote.map(|_| Remote::default());
                *old = new;
            }
        }
        self.won = false;
        self.wipe = 0.0;
        self.enter(self.checkpoint);
    }

    /// Dev only: jump to the next level. Past the last level this wins the game.
    #[cfg(feature = "dev")]
    pub fn skip_level(&mut self) {
        if !self.won {
            self.enter(self.number + 1);
        }
    }

    /// Load a level and bring everyone back. Stamina and battery carry over.
    fn enter(&mut self, number: u8) {
        let found = match &self.custom {
            Some(level) => (number == 1).then(|| level.clone()),
            None => Level::number(number),
        };
        let Some(mut level) = found else {
            self.won = true;
            // The game is beaten, so the next one starts from the beginning.
            if self.custom.is_none() {
                self.checkpoint = 1;
            }
            return;
        };
        // Every built-in level is a checkpoint, the moment you get there.
        if self.custom.is_none() {
            self.checkpoint = number;
        }
        // A different seed every game, so his wandering varies and the keys move.
        let seed = std::time::UNIX_EPOCH
            .elapsed()
            .map_or(1, |d| d.subsec_nanos());
        if level.random_keys {
            level.randomize_keys(seed.wrapping_add(u32::from(number) * 104_729));
        }
        self.number = number;
        self.epoch = self.epoch.wrapping_add(1).max(1);
        self.world = level.world();
        // The harder difficulties have more of him, wherever he can walk.
        let tuning = self.tuning();
        let room = MAX_MONSTERS.saturating_sub(level.monsters.len());
        let extras = {
            let reach = level.reach(&self.world);
            level.extra_monster_spots(
                &self.world,
                &reach,
                tuning.extra_monsters.min(room),
                seed ^ 0x5bd1_e995,
            )
        };
        level.monsters.extend(extras);
        for (slot, player) in self.players.iter_mut().enumerate() {
            if let Some(player) = player {
                player.pos = spawn_point(&level, slot);
                player.torch.pos = player.pos;
                player.alive = true;
                // Anything a friend said before this is about the old place.
                if let Some(remote) = &mut player.remote {
                    *remote = Remote::default();
                }
            }
        }
        self.monsters = (0u32..)
            .zip(&level.monsters)
            .map(|(i, &pos)| {
                Monster::new(pos, seed.wrapping_add(i * 7919), &level.keys).tuned(tuning)
            })
            .collect();
        self.batteries = level
            .batteries
            .iter()
            .map(|&pos| Battery { pos, respawn: None })
            .collect();
        self.keys = level.keys.clone();
        self.note = match &self.custom {
            None => lore::note(number).map(|note| vec2(note.pos.0, note.pos.1)),
            Some(_) => None,
        };
        self.level = level;
    }

    fn living(&self) -> impl Iterator<Item = (u8, &Player)> {
        (0u8..)
            .zip(&self.players)
            .filter_map(|(i, p)| p.as_ref().filter(|p| p.alive).map(|p| (i, p)))
    }

    pub fn tick(&mut self, dt: f32) {
        if self.won {
            return;
        }
        if self.wipe > 0.0 {
            self.wipe -= dt;
            if self.wipe <= 0.0 {
                self.restart();
            }
            return;
        }
        for slot in 0..MAX_PLAYERS {
            self.update_player(slot as u8, dt);
        }
        self.update_keys_and_door();
        if self.won {
            return;
        }
        self.update_note();
        self.update_batteries(dt);
        self.update_monsters(dt);
        if self.living().next().is_none() && self.players.iter().any(Option::is_some) {
            self.wipe = scare::DURATION;
        }
    }

    fn update_player(&mut self, slot: u8, dt: f32) {
        let Some(player) = &mut self.players[usize::from(slot)] else {
            return;
        };
        let input = player.input;
        let toggled = input.flashlight != player.seen_flashlight;
        let fired = input.shots != player.seen_shots;
        player.seen_flashlight = input.flashlight;
        player.seen_shots = input.shots;
        player.cooldown = (player.cooldown - dt).max(0.0);
        player.muzzle_flash = (player.muzzle_flash - dt).max(0.0);
        if !player.alive {
            return;
        }

        let footstep = match &mut player.remote {
            Some(remote) => {
                if let Some(pos) = remote.pos.take() {
                    player.pos = pos;
                }
                remote.step.take().map(|step| Footstep {
                    volume: if step.volume.is_finite() { step.volume.clamp(0.0, 1.0) } else { 0.0 },
                    ..step
                })
            }
            None => {
                let mut motion = player.motion();
                let footstep = motion.advance(&self.world, &input, dt);
                player.set_motion(motion);
                footstep
            }
        };

        let mut noise = false;
        if let Some(step) = footstep {
            self.events.push(Event::Step {
                pos: player.pos.into(),
                by: Some(slot),
                volume: step.volume,
            });
            // Walking is quiet. Sprinting is not.
            noise = step.sprinting;
        }

        player.torch.pos = player.pos;
        if let Some(aim) = clean(input.aim).try_normalize() {
            player.torch.direction = aim;
        }
        if toggled {
            player.torch.on = !player.torch.on;
            self.events.push(Event::Click { by: slot });
        }
        player.torch.update(dt);

        let pos = player.pos;
        if noise {
            self.make_noise(pos, self.tuning().sprint_noise);
        }
        if fired {
            self.shoot(slot);
        }
    }

    /// Everyone of him within `range` of a noise comes to look.
    fn make_noise(&mut self, at: Vec2, range: f32) {
        for monster in &mut self.monsters {
            if monster.pos.distance(at) < range {
                monster.alert(at);
            }
        }
    }

    pub fn shoot(&mut self, slot: u8) {
        let Some(player) = &mut self.players[usize::from(slot)] else {
            return;
        };
        if player.cooldown > 0.0 {
            self.events.push(Event::Click { by: slot });
            return;
        }
        player.cooldown = GUN_COOLDOWN;
        player.muzzle_flash = 0.08;
        let (pos, aim) = (player.pos, player.torch.direction);
        let tuning = self.difficulty.tuning();
        self.events.push(Event::Shot { by: slot });
        self.make_noise(pos, tuning.shot_noise);
        // The bullet stops at the nearest one in the way.
        let world = &self.world;
        if let Some(hit) = self
            .monsters
            .iter_mut()
            .filter(|m| m.is_hit(world, pos, aim))
            .min_by(|a, b| {
                a.pos
                    .distance_squared(pos)
                    .total_cmp(&b.pos.distance_squared(pos))
            })
        {
            hit.stun = tuning.stun_time;
        }
    }

    fn update_keys_and_door(&mut self) {
        let positions: Vec<Vec2> = self.living().map(|(_, p)| p.pos).collect();
        let before = self.keys.len();
        self.keys
            .retain(|key| positions.iter().all(|p| key.distance(*p) >= PLAYER));
        if self.keys.len() < before {
            self.events.push(Event::Key);
        }
        // Anyone touching the unlocked door takes the whole team through.
        let reach = PLAYER + 10.0;
        let at_door = self.keys.is_empty()
            && self.level.door.is_some_and(|door| {
                positions.iter().any(|p| {
                    door.overlaps(&Rect::new(
                        p.x - reach / 2.0,
                        p.y - reach / 2.0,
                        reach,
                        reach,
                    ))
                })
            });
        if at_door {
            self.enter(self.number + 1);
        }
    }

    /// Walking over the note reads it, for everyone.
    fn update_note(&mut self) {
        let Some(at) = self.note else { return };
        let found = self.living().any(|(_, p)| p.pos.distance(at) < PLAYER * 1.5);
        if found {
            self.note = None;
            self.events.push(Event::Note { level: self.number });
        }
    }

    fn update_batteries(&mut self, dt: f32) {
        let tuning = self.tuning();
        let beams: Vec<Light> = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.alive)
            .map(|p| p.torch.light())
            .collect();
        for battery in &mut self.batteries {
            match battery.respawn {
                // Left on the floor if you are already full.
                None => {
                    for (slot, player) in (0u8..).zip(&mut self.players) {
                        let Some(player) = player else { continue };
                        if player.alive
                            && battery.pos.distance(player.pos) < PLAYER
                            && player.torch.charge() < 1.0
                        {
                            player.torch.add_charge(tuning.pickup_charge);
                            self.events.push(Event::Pickup { by: slot });
                            battery.respawn = Some(tuning.battery_respawn);
                            break;
                        }
                    }
                }
                Some(left) => {
                    let left = (left - dt).max(0.0);
                    // Never appears in a beam or right next to someone.
                    let hidden = !beams.iter().any(|b| self.world.is_lit(battery.pos, b))
                        && self
                            .players
                            .iter()
                            .flatten()
                            .all(|p| battery.pos.distance(p.pos) > 80.0);
                    battery.respawn = (left > 0.0 || !hidden).then_some(left);
                }
            }
        }
    }

    fn update_monsters(&mut self, dt: f32) {
        let tuning = self.tuning();
        let door = self
            .level
            .door
            .map(|d| d.pos + vec2(-PLAYER, d.size.y / 2.0));
        let bounds = Rect {
            pos: Vec2::ZERO,
            size: self.level.size,
        };
        let mut spotter = None;
        for i in 0..self.monsters.len() {
            let living: Vec<(u8, Vec2, Light)> = self
                .living()
                .map(|(s, p)| (s, p.pos, p.torch.light()))
                .collect();
            let monster = &mut self.monsters[i];
            let positions: Vec<(u8, Vec2)> = living.iter().map(|&(s, p, _)| (s, p)).collect();
            let Some(target) = monster.choose_target(&self.world, &positions) else {
                continue;
            };
            // Any one of you can hold him with a flashlight.
            let lit = living
                .iter()
                .any(|(_, _, beam)| self.world.is_lit(monster.pos, beam));
            let Some(&(_, player, _)) = living.iter().find(|(s, ..)| *s == target) else {
                continue;
            };
            let senses = Senses {
                world: &self.world,
                bounds,
                player,
                lit,
                keys: &self.keys,
                door,
            };
            let was_chasing = monster.chasing();
            let moved = monster.update(&senses, dt);
            if monster.chasing() && !was_chasing {
                spotter = Some((i, player));
            }
            monster.step_timer -= dt;
            if moved && monster.step_timer <= 0.0 {
                monster.step_timer = if monster.chasing() { 0.3 } else { 0.55 };
                self.events.push(Event::Step {
                    pos: monster.pos.into(),
                    by: None,
                    volume: 1.0,
                });
            }
            // He only attacks while nobody is looking and he is not stunned.
            if !lit && monster.stun == 0.0 {
                let at = monster.pos;
                for (slot, player) in (0u8..).zip(&mut self.players) {
                    let Some(player) = player else { continue };
                    if player.alive && at.distance(player.pos) <= PLAYER * tuning.reach {
                        player.alive = false;
                        self.events.push(Event::Caught { who: slot });
                    }
                }
            }
        }
        if let Some((i, at)) = spotter {
            self.call_others(i, at);
        }
    }

    /// The one who spots someone calls out, and the others go to cut them off.
    fn call_others(&mut self, spotter: usize, player: Vec2) {
        let call_range = self.tuning().call_range;
        let from = self.monsters[spotter].pos;
        let cut_off = self
            .keys
            .iter()
            .copied()
            .min_by(|a, b| {
                a.distance_squared(player)
                    .total_cmp(&b.distance_squared(player))
            })
            .unwrap_or(player);
        let mut heard = false;
        for (i, other) in self.monsters.iter_mut().enumerate() {
            if i != spotter && !other.chasing() && other.pos.distance(from) < call_range {
                // The first goes straight there, the next one goes around.
                other.alert(if heard { cut_off } else { player });
                heard = true;
            }
        }
        if heard {
            self.events.push(Event::Call { pos: from.into() });
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            level: self.number,
            epoch: self.epoch,
            custom: self.custom_id,
            won: self.won,
            players: std::array::from_fn(|i| {
                self.players[i].as_ref().map(|p| PlayerView {
                    pos: p.pos.into(),
                    aim: p.torch.direction.into(),
                    alive: p.alive,
                    light: p.torch.light().intensity,
                    on: p.torch.on,
                    charge: p.torch.charge(),
                    stamina: p.stamina,
                    exhausted: p.exhausted,
                    rest: p.rest,
                    cooldown: p.cooldown,
                    flash: p.muzzle_flash > 0.0,
                    look: p.input.look.clamped(),
                })
            }),
            monsters: self
                .monsters
                .iter()
                .map(|m| MonsterView {
                    pos: m.pos.into(),
                    stunned: m.stun > 0.0,
                    chasing: if m.chasing() { m.target } else { None },
                })
                .collect(),
            batteries: self.batteries.iter().map(|b| b.respawn.is_none()).collect(),
            keys: self.keys.iter().map(|&k| k.into()).collect(),
            note: self.note.map(Into::into),
            key_total: self.level.keys.len() as u8,
            difficulty: self.difficulty.index(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::LEVELS;

    fn player(sim: &mut Sim, slot: usize) -> &mut Player {
        sim.players[slot].as_mut().unwrap()
    }

    fn place(sim: &mut Sim, slot: usize, pos: Vec2) {
        player(sim, slot).pos = pos;
        player(sim, slot).torch.pos = pos;
    }

    fn lone(pos: Vec2) -> Vec<Monster> {
        vec![Monster::new(pos, 1, &[])]
    }

    #[test]
    fn batteries_recharge_and_return_only_when_unseen() {
        let mut sim = Sim::new();
        let spot = sim.batteries[0].pos;
        player(&mut sim, 0).torch.update(30.0);
        place(&mut sim, 0, spot);
        sim.update_batteries(0.1);
        assert!(player(&mut sim, 0).torch.charge() > 0.8);
        assert!(sim.batteries[0].respawn.is_some());

        // Staring at the spot holds it back.
        place(&mut sim, 0, spot + vec2(150.0, 0.0));
        player(&mut sim, 0).torch.direction = -Vec2::X;
        sim.update_batteries(sim.tuning().battery_respawn + 1.0);
        assert!(sim.batteries[0].respawn.is_some());

        player(&mut sim, 0).torch.direction = Vec2::X;
        sim.update_batteries(0.1);
        assert!(sim.batteries[0].respawn.is_none());
    }

    #[test]
    fn a_touch_catches_you_unless_someone_has_a_light_on_him() {
        let mut sim = Sim::new();
        sim.add_player(1);
        let victim = vec2(140.0, 270.0);
        place(&mut sim, 1, vec2(60.0, 270.0));
        sim.monsters = lone(victim + vec2(20.0, 0.0));
        player(&mut sim, 0).torch.on = false;
        // The friend's beam, pointing right, holds him.
        sim.update_monsters(0.016);
        assert!(player(&mut sim, 0).alive);
        player(&mut sim, 1).torch.on = false;
        sim.update_monsters(0.016);
        assert!(!player(&mut sim, 0).alive);
        assert!(sim.events.contains(&Event::Caught { who: 0 }));
    }

    #[test]
    fn only_losing_everyone_restarts() {
        let mut sim = Sim::new();
        sim.add_player(1);
        sim.enter(2);
        player(&mut sim, 0).alive = false;
        sim.tick(0.016);
        assert_eq!((sim.wipe, sim.number), (0.0, 2));
        player(&mut sim, 1).alive = false;
        sim.tick(0.016);
        assert!(sim.wipe > 0.0);
        sim.tick(scare::DURATION);
        assert_eq!(sim.number, 2, "back on the level you were caught on, not level one");
        assert!(sim.players.iter().flatten().all(|p| p.alive));
    }

    #[test]
    fn every_built_in_level_is_a_checkpoint_and_beating_the_game_clears_them() {
        let mut sim = Sim::new();
        assert_eq!(sim.checkpoint, 1);
        sim.enter(5);
        assert_eq!(sim.checkpoint, 5);
        // Caught: back to 5 every time, never further.
        for _ in 0..3 {
            player(&mut sim, 0).alive = false;
            sim.tick(0.016);
            sim.tick(scare::DURATION);
            assert_eq!((sim.number, sim.checkpoint), (5, 5));
        }
        sim.enter(LEVELS);
        assert_eq!(sim.checkpoint, LEVELS);
        sim.enter(LEVELS + 1);
        assert!(sim.won);
        assert_eq!(sim.checkpoint, 1, "beating the game resets it");
        sim.restart();
        assert_eq!((sim.number, sim.won), (1, false), "playing again starts at the beginning");
    }

    #[test]
    fn a_game_can_start_from_a_saved_checkpoint_and_clamps_junk() {
        let sim = Sim::new().with_checkpoint(7);
        assert_eq!((sim.number, sim.checkpoint), (7, 7));
        let sim = Sim::new().with_checkpoint(0);
        assert_eq!(sim.number, 1);
        let sim = Sim::new().with_checkpoint(200);
        assert_eq!(sim.number, LEVELS);
        let sim = Sim::new().with_difficulty(Difficulty::Hard).with_checkpoint(3);
        assert_eq!((sim.number, sim.difficulty), (3, Difficulty::Hard));
    }

    #[test]
    fn your_own_maps_have_no_checkpoints() {
        let sim = Sim::custom(Level::one()).with_checkpoint(5);
        assert_eq!((sim.number, sim.checkpoint), (1, 1));
    }

    #[test]
    fn a_friend_is_placed_where_they_say_and_junk_is_ignored() {
        let mut sim = Sim::new();
        sim.add_remote(1);
        sim.monsters.clear();
        let epoch = sim.snapshot().epoch;
        let at = vec2(300.0, 300.0);
        let report = Report { epoch, pos: at.into(), shots: 0, ..Report::default() };
        sim.set_report(1, report);
        sim.update_player(1, 0.016);
        assert_eq!(player(&mut sim, 1).pos, at);

        // Nonsense, and reports about an old epoch, leave them where they are.
        for bad in [
            Report { epoch, pos: [f32::NAN, 0.0], ..report },
            Report { epoch, pos: [1e30, 0.0], ..report },
            Report { epoch: epoch + 1, pos: [5.0, 5.0], ..report },
        ] {
            sim.set_report(1, bad);
            sim.update_player(1, 0.016);
            assert_eq!(player(&mut sim, 1).pos, at);
        }

        // Their footsteps are heard by the others and the monsters.
        let step = Footstep { volume: f32::NAN, sprinting: false };
        sim.set_report(1, Report { step: Some(step), ..report });
        sim.update_player(1, 0.016);
        assert!(matches!(sim.events.last(), Some(Event::Step { by: Some(1), volume, .. }) if *volume == 0.0));
    }

    #[test]
    fn gun_stuns_then_needs_thirty_seconds() {
        let mut sim = Sim::new();
        sim.monsters = lone(player(&mut sim, 0).pos + vec2(80.0, 0.0));
        sim.set_input(
            0,
            PlayerInput {
                shots: 1,
                ..PlayerInput::default()
            },
        );
        sim.update_player(0, 0.016);
        assert_eq!(sim.monsters[0].stun, sim.tuning().stun_time);
        assert_eq!(player(&mut sim, 0).cooldown, GUN_COOLDOWN);
        sim.monsters[0].stun = 0.0;
        sim.shoot(0);
        assert_eq!(sim.monsters[0].stun, 0.0);
    }

    #[test]
    fn nonsense_input_is_harmless() {
        let mut sim = Sim::new();
        let start = player(&mut sim, 0).pos;
        let junk = PlayerInput {
            movement: [f32::NAN, 1e30],
            aim: [f32::INFINITY, 0.0],
            ..Default::default()
        };
        sim.set_input(0, junk);
        sim.set_input(200, junk);
        sim.add_player(200);
        sim.remove_player(200);
        sim.update_player(0, 0.1);
        assert_eq!(player(&mut sim, 0).pos, start);
        assert!(player(&mut sim, 0).torch.direction.is_finite());
    }

    #[test]
    fn a_note_is_read_once_by_whoever_finds_it_and_the_tenth_door_wins() {
        let mut sim = Sim::new();
        sim.monsters.clear();
        let at = sim.note.expect("level 1 has a note");
        assert_eq!(sim.snapshot().note, Some(at.into()));
        place(&mut sim, 0, at);
        sim.tick(0.016);
        assert!(sim.events.contains(&Event::Note { level: 1 }));
        assert!(sim.snapshot().note.is_none());
        sim.events.clear();
        sim.tick(0.016);
        assert!(!sim.events.iter().any(|e| matches!(e, Event::Note { .. })));

        // Every built-in level has its own, but your own maps have none.
        sim.enter(10);
        assert!(!sim.won && sim.note.is_some());
        assert!(Sim::custom(Level::blank()).note.is_none());
        sim.enter(11);
        assert!(sim.won);
    }

    #[test]
    fn ten_levels_and_the_dead_return_on_the_next() {
        let mut sim = Sim::new();
        sim.add_player(3);
        for number in 1..=LEVELS {
            assert_eq!(sim.number, number);
            let built = Level::number(number).unwrap();
            assert_eq!(sim.monsters.len(), built.monsters.len());
            player(&mut sim, 3).alive = false;
            let door = sim.level.door.unwrap();
            let at_door = vec2(
                door.pos.x - PLAYER / 2.0 - 1.0,
                door.pos.y + door.size.y / 2.0,
            );
            let keys = sim.keys.clone();
            assert_eq!(keys.len(), built.keys.len());
            for key in keys {
                place(&mut sim, 0, at_door);
                sim.update_keys_and_door();
                assert_eq!(sim.number, number, "door opened early");
                place(&mut sim, 0, key);
                sim.update_keys_and_door();
            }
            assert!(!sim.won);
            place(&mut sim, 0, at_door);
            sim.update_keys_and_door();
            if number < LEVELS {
                assert!(player(&mut sim, 3).alive);
            }
        }
        assert!(sim.won);
    }

    /// Every key is somewhere you can really walk to, however they were shuffled. Uses a
    /// monster as the walker, which does not know where the keys are.
    #[test]
    fn randomized_keys_on_every_level_can_be_walked_to() {
        let mut sim = Sim::new();
        for number in 1..=3 {
            for _ in 0..3 {
                sim.enter(number);
                let bounds = Rect {
                    pos: Vec2::ZERO,
                    size: sim.level.size,
                };
                assert_eq!(sim.keys.len(), 3);
                for &key in &sim.keys {
                    assert!(
                        sim.world.fits(key, PLAYER),
                        "level {number}: {key:?} is in a wall"
                    );
                    let mut walker = Monster::new(sim.level.start, 1, &[]);
                    for _ in 0..3000 {
                        walker.step_towards(&sim.world, bounds, key, 2.0);
                        if walker.pos.distance(key) < 2.0 {
                            break;
                        }
                    }
                    let gap = walker.pos.distance(key);
                    assert!(
                        gap <= PLAYER,
                        "level {number}: key {key:?} stopped {gap} away"
                    );
                }
            }
        }
    }

    #[test]
    fn keys_are_somewhere_new_every_run() {
        let mut sim = Sim::new();
        let mut seen = Vec::new();
        for _ in 0..6 {
            seen.push(sim.keys.clone());
            sim.restart();
        }
        seen.dedup();
        assert_eq!(seen.len(), 6, "a restart put the keys back");
    }

    #[test]
    fn a_custom_map_is_played_once_and_won_by_leaving() {
        let mut level = Level::blank();
        level.random_keys = true;
        let mut sim = Sim::custom(level.clone());
        assert_eq!((sim.number, sim.keys.len(), sim.monsters.len()), (1, 3, 1));
        let id = sim.custom_id;
        assert_ne!(id, 0);
        let snapshot = sim.snapshot();
        assert_eq!((snapshot.custom, snapshot.key_total), (id, 3));
        // Random keys moved from the editor's marks, and a restart keeps the map but not the keys.
        assert_ne!(sim.keys, level.keys);
        let first = sim.keys.clone();
        sim.restart();
        assert_eq!((sim.custom_id, sim.number, sim.keys.len()), (id, 1, 3));
        assert_ne!(sim.keys, first);

        let door = sim.level.door.unwrap();
        let at_door = vec2(
            door.pos.x - PLAYER / 2.0 - 1.0,
            door.pos.y + door.size.y / 2.0,
        );
        for key in sim.keys.clone() {
            place(&mut sim, 0, key);
            sim.update_keys_and_door();
        }
        assert!(!sim.won);
        place(&mut sim, 0, at_door);
        sim.update_keys_and_door();
        assert!(sim.won, "there is no second custom level");
    }

    #[test]
    fn fixed_keys_stay_where_the_editor_put_them() {
        let level = Level::blank();
        let mut sim = Sim::custom(level.clone());
        for _ in 0..3 {
            assert_eq!(sim.keys, level.keys);
            sim.restart();
        }
        assert_eq!(Sim::new().snapshot().custom, 0);
    }

    /// Proves every item and spawn is reachable, using a monster as a test walker.
    /// (He walks to each spot directly, without his AI.)
    #[test]
    fn everything_on_every_level_is_reachable() {
        for number in 1..=3 {
            let level = Level::number(number).unwrap();
            let world = level.world();
            let bounds = Rect {
                pos: Vec2::ZERO,
                size: level.size,
            };
            let door = level.door.unwrap();
            let mut targets = [&level.keys[..], &level.batteries, &level.monsters].concat();
            targets.push(vec2(door.pos.x - PLAYER, door.pos.y + door.size.y / 2.0));
            targets.extend((0..MAX_PLAYERS).map(|slot| spawn_point(&level, slot)));
            for target in targets {
                assert!(
                    world.fits(target, PLAYER),
                    "level {number}: {target:?} is in a wall"
                );
                let mut walker = Monster::new(level.start, 1, &[]);
                for _ in 0..3000 {
                    walker.step_towards(&world, bounds, target, 2.0);
                }
                let gap = walker.pos.distance(target);
                assert!(
                    gap <= PLAYER * 1.5,
                    "level {number}: {target:?} stopped {gap} away"
                );
            }
            for &spawn in &level.monsters {
                assert!(
                    spawn.distance(level.start) > 700.0,
                    "level {number}: spawn too close"
                );
            }
        }
    }

    fn on(difficulty: Difficulty) -> Sim {
        Sim::new().with_difficulty(difficulty)
    }

    #[test]
    fn harder_difficulties_have_more_of_him_and_noob_the_most() {
        let counts = Difficulty::ALL.map(|d| on(d).monsters.len());
        // Noob, Easy, Normal, Hard on level one.
        assert_eq!(counts, [3, 1, 1, 2]);
        for number in 2..=3 {
            let mut normal = on(Difficulty::Normal);
            let mut noob = on(Difficulty::Noob);
            normal.enter(number);
            noob.enter(number);
            assert!(noob.monsters.len() > normal.monsters.len());
            assert!(noob.monsters.len() <= MAX_MONSTERS);
        }
    }

    #[test]
    fn extra_monsters_start_somewhere_he_can_walk_and_away_from_you() {
        for _ in 0..5 {
            let sim = on(Difficulty::Noob);
            for monster in &sim.monsters {
                assert!(
                    sim.world.fits(monster.pos, PLAYER),
                    "{:?} is in a wall",
                    monster.pos
                );
                assert!(
                    monster.pos.distance(sim.level.start) > 100.0,
                    "{:?} is on top of you",
                    monster.pos
                );
            }
        }
    }

    #[test]
    fn a_map_with_no_monsters_stays_empty_on_every_difficulty() {
        let mut level = Level::blank();
        level.monsters.clear();
        for d in Difficulty::ALL {
            let sim = Sim::custom(level.clone()).with_difficulty(d);
            assert!(sim.monsters.is_empty(), "{d:?}");
        }
    }

    #[test]
    fn the_gun_holds_him_for_less_time_on_harder_difficulties() {
        let mut holds = Vec::new();
        for d in Difficulty::ALL {
            let mut sim = on(d);
            let pos = vec2(300.0, 270.0);
            place(&mut sim, 0, pos);
            player(&mut sim, 0).torch.direction = Vec2::X;
            sim.monsters = lone(pos + vec2(60.0, 0.0));
            sim.shoot(0);
            holds.push((d, sim.monsters[0].stun));
        }
        let stun = |d| holds.iter().find(|(x, _)| *x == d).unwrap().1;
        assert_eq!(stun(Difficulty::Normal), 3.0);
        assert!(stun(Difficulty::Easy) > stun(Difficulty::Normal));
        assert!(stun(Difficulty::Normal) > stun(Difficulty::Hard));
        assert!(stun(Difficulty::Hard) > stun(Difficulty::Noob));
    }

    #[test]
    fn the_flashlight_dies_sooner_on_harder_difficulties() {
        let left: Vec<f32> = [
            Difficulty::Easy,
            Difficulty::Normal,
            Difficulty::Hard,
            Difficulty::Noob,
        ]
        .map(|d| {
            let mut sim = on(d);
            player(&mut sim, 0).torch.on = true;
            player(&mut sim, 0).torch.update(20.0);
            player(&mut sim, 0).torch.charge()
        })
        .to_vec();
        assert!(left.windows(2).all(|w| w[0] > w[1]), "{left:?}");
    }

    #[test]
    fn noise_carries_further_on_harder_difficulties() {
        let heard = |d: Difficulty| {
            let mut sim = on(d);
            let pos = vec2(300.0, 270.0);
            place(&mut sim, 0, pos);
            sim.monsters = lone(pos + vec2(1000.0, 0.0));
            sim.shoot(0);
            sim.monsters[0].chasing()
                || sim.monsters[0].stun > 0.0
                || sim.tuning().shot_noise > 1000.0
        };
        assert!(!heard(Difficulty::Normal));
        assert!(heard(Difficulty::Noob));
    }

    #[test]
    fn the_snapshot_carries_the_difficulty_and_clamped_looks() {
        for d in Difficulty::ALL {
            assert_eq!(on(d).snapshot().difficulty, d.index());
        }
        let mut sim = Sim::new();
        sim.add_player(1);
        let nice = Look { color: 3, pattern: 4, custom: true, rgb: [1, 2, 3] };
        sim.set_input(0, PlayerInput { look: nice, ..PlayerInput::default() });
        sim.set_input(
            1,
            PlayerInput { look: Look { color: 250, pattern: 250, ..Look::default() }, ..PlayerInput::default() },
        );
        let view = sim.snapshot();
        assert_eq!(view.players[0].unwrap().look, nice);
        let junk = view.players[1].unwrap().look;
        assert_eq!(usize::from(junk.color), crate::skins::PLAYER_SKINS.len() - 1, "junk from a friend is kept in range");
        assert_eq!(usize::from(junk.pattern), crate::skins::TEXTURES.len() - 1);
    }

    #[test]
    fn restarting_keeps_the_difficulty() {
        let mut sim = on(Difficulty::Hard);
        sim.restart();
        assert_eq!(sim.difficulty, Difficulty::Hard);
        assert_eq!(sim.monsters.len(), 2);
        assert_eq!(player(&mut sim, 0).torch.charge(), 1.0);
    }
}
