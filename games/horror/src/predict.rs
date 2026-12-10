//! A friend's own player. The friend moves itself and tells the host where it is.
//!
//! Every tick we walk our own player with the same rules the host uses for its own (`Motion`),
//! draw the result straight away, and report the position to the host (`Report`). The host takes
//! our word for it, so nothing about keys or stick directions ever crosses the network.
//!
//! The one time the host decides where we are is when it places everyone (a level starts, or a
//! restart). Its snapshots carry an `epoch` that changes then; when we see a new one we take the
//! host's position for us and report from there. The host ignores reports from an older epoch.
//!
//! The flashlight and gun still belong to the host, since they involve the battery and the
//! monsters. Their button presses are numbered counters, and we show their result at once the same
//! way as before: start from what the host says, then redo the presses it has not heard yet.
//!
//! The host stays in charge of everything else: monsters, pickups, who gets caught, the battery.

use crate::net::Control;
use crate::sim::{Event, GUN_COOLDOWN, Motion, PlayerInput, PlayerView, Report};
use renderscythe::{Vec2, World};
use std::collections::VecDeque;

/// How long a muzzle flash lasts, as on the host.
const MUZZLE_FLASH: f32 = 0.08;
/// Controls kept for replaying. Two seconds' worth is already a terrible connection.
const MAX_HISTORY: usize = 120;

/// The flashlight and gun as we predict them.
#[derive(Clone, Copy)]
struct Gear {
    on: bool,
    cooldown: f32,
    flash: f32,
    /// Button counters we have already acted on, as the host does.
    seen_flashlight: u32,
    seen_shots: u32,
}

impl Gear {
    /// One tick of the buttons. Mirrors what the host does in `Sim::update_player`.
    fn apply(&mut self, you: u8, input: &PlayerInput, dt: f32, events: &mut Vec<Event>) {
        let toggled = input.flashlight != self.seen_flashlight;
        let fired = input.shots != self.seen_shots;
        self.seen_flashlight = input.flashlight;
        self.seen_shots = input.shots;
        self.cooldown = (self.cooldown - dt).max(0.0);
        self.flash = (self.flash - dt).max(0.0);
        if toggled {
            self.on = !self.on;
            events.push(Event::Click { by: you });
        }
        if fired {
            if self.cooldown > 0.0 {
                events.push(Event::Click { by: you });
            } else {
                self.cooldown = GUN_COOLDOWN;
                self.flash = MUZZLE_FLASH;
                events.push(Event::Shot { by: you });
            }
        }
    }
}

#[derive(Default)]
pub struct Predictor {
    /// The number of the last controls we made.
    last: u32,
    /// Controls the host has not confirmed yet, oldest first.
    history: VecDeque<(u32, PlayerInput)>,
    /// The newest controls the host has confirmed. Its snapshots already include these.
    confirmed: PlayerInput,
    /// The epoch we last took our position from. Zero until the first snapshot.
    epoch: u32,
    /// Our body. We are the authority on where it is. `None` until the host has placed us.
    motion: Option<Motion>,
    /// False while we are caught.
    alive: bool,
    gear: Option<Gear>,
    /// Where we were drawn a tick ago, for drawing between ticks.
    previous: Vec2,
    /// What the host last said about the things we do not predict.
    host_light: f32,
    host_on: bool,
    charge: f32,
}

impl Predictor {
    /// Take a snapshot from the host, which includes our button presses up to number `ack`.
    pub fn reconcile(&mut self, you: u8, me: Option<&PlayerView>, epoch: u32, ack: u32, dt: f32) {
        while let Some(&(number, input)) = self.history.front() {
            if number > ack {
                break;
            }
            self.confirmed = input;
            self.history.pop_front();
        }
        let Some(me) = me.filter(|me| me.alive) else {
            self.alive = false;
            self.gear = None;
            return;
        };
        self.alive = true;
        self.host_light = me.light;
        self.host_on = me.on;
        self.charge = me.charge;

        if epoch != self.epoch || self.motion.is_none() {
            // The host has put us somewhere. Stamina carries over, as it does on the host.
            let old = self.motion;
            let pos: Vec2 = me.pos.into();
            self.motion = Some(Motion {
                pos,
                stamina: old.map_or(me.stamina, |m| m.stamina),
                exhausted: old.map_or(me.exhausted, |m| m.exhausted),
                rest: old.map_or(me.rest, |m| m.rest),
                step_timer: old.map_or(0.0, |m| m.step_timer),
            });
            self.previous = pos;
            self.epoch = epoch;
        }

        // Start from the host's word on the buttons, then redo what it has not heard yet.
        let mut gear = Gear {
            on: me.on,
            cooldown: me.cooldown,
            flash: if me.flash { MUZZLE_FLASH } else { 0.0 },
            seen_flashlight: self.confirmed.flashlight,
            seen_shots: self.confirmed.shots,
        };
        let mut unheard = Vec::new();
        for (_, input) in &self.history {
            gear.apply(you, input, dt, &mut unheard);
            // We played these sounds when we first made them.
            unheard.clear();
        }
        self.gear = Some(gear);
    }

    /// Call once per tick with what the player is doing. Walks our own player, and returns what
    /// to send to the host and the sounds to play right now.
    pub fn tick(
        &mut self,
        world: &World,
        you: u8,
        input: PlayerInput,
        dt: f32,
        running: bool,
    ) -> (Control, Vec<Event>) {
        self.last = self.last.wrapping_add(1).max(1);
        self.history.push_back((self.last, input));
        if self.history.len() > MAX_HISTORY {
            self.history.pop_front();
        }
        let mut events = Vec::new();
        let mut step = None;
        if running && self.alive && let Some(motion) = &mut self.motion {
            self.previous = motion.pos;
            if let Some(footstep) = motion.advance(world, &input, dt) {
                events.push(Event::Step { pos: motion.pos.into(), by: Some(you), volume: footstep.volume });
                step = Some(footstep);
            }
            if let Some(gear) = &mut self.gear {
                gear.apply(you, &input, dt, &mut events);
            }
        }
        let report = Report {
            epoch: self.epoch,
            pos: self.motion.map_or([0.0; 2], |m| m.pos.into()),
            step,
            aim: input.aim,
            flashlight: input.flashlight,
            shots: input.shots,
            look: input.look,
        };
        (Control { seq: self.last, report }, events)
    }

    /// Where to draw us, `blend` of the way from the last tick to this one.
    pub fn render_pos(&self, blend: f32) -> Option<Vec2> {
        let motion = self.motion.filter(|_| self.alive)?;
        Some(self.previous.lerp(motion.pos, blend))
    }

    /// Put our version of ourselves over the host's.
    pub fn overlay(&self, view: &mut PlayerView) {
        let (Some(motion), Some(gear)) = (self.motion, self.gear) else {
            return;
        };
        view.pos = motion.pos.into();
        view.stamina = motion.stamina;
        view.exhausted = motion.exhausted;
        view.rest = motion.rest;
        view.on = gear.on;
        view.cooldown = gear.cooldown;
        view.flash = gear.flash > 0.0;
        view.light = if !gear.on {
            0.0
        } else if self.host_on {
            self.host_light
        } else {
            // Just switched on: show the beam now, without the flicker the host adds.
            (self.charge * 5.0).min(1.0)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    const DT: f32 = 1.0 / 60.0;
    const LAG: usize = 6;

    fn walls(sim: &Sim) -> World {
        World { walls: sim.world.walls.clone() }
    }

    fn view(sim: &Sim, slot: usize) -> PlayerView {
        sim.snapshot().players[slot].unwrap()
    }

    /// The controls on each tick: right, then sprint down, then stop.
    fn script(tick: usize) -> PlayerInput {
        match tick {
            0..30 => PlayerInput { movement: [1.0, 0.0], ..Default::default() },
            30..70 => PlayerInput { movement: [0.0, 1.0], sprint: true, ..Default::default() },
            _ => PlayerInput::default(),
        }
    }

    #[test]
    fn we_move_at_once_and_the_host_takes_our_word_for_where_we_are() {
        let mut sim = Sim::new();
        sim.add_remote(1);
        sim.monsters.clear();
        let world = walls(&sim);
        let mut ours = Predictor::default();
        let mut snapshot = view(&sim, 1);
        let mut epoch = sim.snapshot().epoch;
        let mut ack = 0;
        let start = snapshot.pos;
        let mut in_flight: std::collections::VecDeque<Control> = Default::default();
        let mut moved_ahead = false;
        for tick in 0..120 {
            ours.reconcile(1, Some(&snapshot), epoch, ack, DT);
            let (control, _) = ours.tick(&world, 1, script(tick), DT, true);
            assert_eq!(control.seq as usize, tick + 1);
            // What we send is a place, never a direction: the host never sees `script`.
            in_flight.push_back(control);

            // The host gets our reports `LAG` ticks late.
            if in_flight.len() > LAG {
                let heard = in_flight.pop_front().unwrap();
                sim.set_report(1, heard.report);
                ack = heard.seq;
            }
            sim.tick(DT);
            snapshot = view(&sim, 1);
            epoch = sim.snapshot().epoch;

            moved_ahead |= ours.motion.unwrap().pos.x - snapshot.pos[0] > 5.0;
        }
        assert!(moved_ahead, "we should have been drawn ahead of the host while walking");
        assert!(snapshot.pos[0] > start[0] + 50.0, "the host never moved us");

        // Once the host has heard everything, it has exactly our position.
        while let Some(heard) = in_flight.pop_front() {
            sim.set_report(1, heard.report);
        }
        sim.tick(DT);
        let host: Vec2 = view(&sim, 1).pos.into();
        assert!((ours.motion.unwrap().pos - host).length() < 1e-3);
    }

    #[test]
    fn a_new_level_places_us_and_reports_from_before_it_are_ignored() {
        let mut sim = Sim::new();
        sim.add_remote(1);
        sim.monsters.clear();
        let world = walls(&sim);
        let mut ours = Predictor::default();
        let first = sim.snapshot();
        ours.reconcile(1, first.players[1].as_ref(), first.epoch, 0, DT);
        let walk = PlayerInput { movement: [1.0, 0.0], ..Default::default() };
        let (control, _) = ours.tick(&world, 1, walk, DT, true);

        // The host moves everyone before it hears that report.
        sim.restart();
        let spawn = view(&sim, 1).pos;
        sim.set_report(1, control.report);
        sim.tick(DT);
        assert_eq!(view(&sim, 1).pos, spawn, "an old position must not drag us back");

        // We notice the new epoch and take the host's position.
        let now = sim.snapshot();
        assert_ne!(now.epoch, first.epoch);
        ours.reconcile(1, now.players[1].as_ref(), now.epoch, 0, DT);
        assert_eq!(ours.render_pos(1.0).unwrap(), Vec2::from(spawn));

        // And our next report is believed.
        let (control, _) = ours.tick(&world, 1, walk, DT, true);
        sim.set_report(1, control.report);
        sim.tick(DT);
        assert_eq!(Vec2::from(view(&sim, 1).pos), ours.motion.unwrap().pos);
    }

    #[test]
    fn caught_means_nothing_is_drawn_from_prediction() {
        let mut sim = Sim::new();
        sim.monsters.clear();
        let mut ours = Predictor::default();
        let mut host = view(&sim, 0);
        let epoch = sim.snapshot().epoch;
        ours.reconcile(0, Some(&host), epoch, 0, DT);
        assert!(ours.render_pos(1.0).is_some());
        host.alive = false;
        ours.reconcile(0, Some(&host), epoch, 0, DT);
        assert!(ours.render_pos(1.0).is_none());
    }

    #[test]
    fn flashlight_and_gun_answer_at_once_and_are_not_done_twice_after_the_host_agrees() {
        let mut sim = Sim::new();
        sim.monsters.clear();
        let world = walls(&sim);
        let mut ours = Predictor::default();
        let host = view(&sim, 0);
        let epoch = sim.snapshot().epoch;
        ours.reconcile(0, Some(&host), epoch, 0, DT);

        let toggle = PlayerInput { flashlight: 1, ..Default::default() };
        let (_, events) = ours.tick(&world, 0, toggle, DT, true);
        assert_eq!(events, [Event::Click { by: 0 }]);
        let mut shown = host;
        ours.overlay(&mut shown);
        assert!(!shown.on && shown.light == 0.0);

        // The host has not heard yet, and says the light is still on. We stay off.
        ours.reconcile(0, Some(&host), epoch, 0, DT);
        let mut shown = host;
        ours.overlay(&mut shown);
        assert!(!shown.on && shown.light == 0.0);

        // Once the host has used our controls and agrees, the light stays off with no extra click.
        let mut agreed = host;
        agreed.on = false;
        agreed.light = 0.0;
        ours.reconcile(0, Some(&agreed), epoch, 1, DT);
        let (_, events) = ours.tick(&world, 0, toggle, DT, true);
        assert!(events.is_empty());
        let mut shown = agreed;
        ours.overlay(&mut shown);
        assert!(!shown.on);

        // First shot fires, the second is a click on the cooldown.
        let one = PlayerInput { shots: 1, ..toggle };
        let (_, events) = ours.tick(&world, 0, one, DT, true);
        assert_eq!(events, [Event::Shot { by: 0 }]);
        let two = PlayerInput { shots: 2, ..toggle };
        let (_, events) = ours.tick(&world, 0, two, DT, true);
        assert_eq!(events, [Event::Click { by: 0 }]);
    }
}
