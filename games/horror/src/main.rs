//! The game as one player sees it: controls, sessions, sound and drawing.
//! The rules are in `sim`, and multiplayer is in `net`.

mod binds;
mod custom;
mod cutscene;
mod difficulty;
mod editor;
mod level;
mod lore;
mod menu;
mod monster;
mod net;
mod predict;
mod profile;
mod scare;
mod sim;
mod skins;
mod smooth;
mod sounds;

use binds::{Action, Binds};
use custom::Store;
use cutscene::Cutscene;
use difficulty::Difficulty;
use editor::Editor;
use iroh::EndpointAddr;
use level::{LEVELS, Level};
use menu::{Menu, Screen};
use net::{Client, ClientEvent, Control, Host, HostEvent, Update};
use predict::Predictor;
use profile::Profile;
use renderscythe::*;
use sim::{Event, GUN_COOLDOWN, PLAYER, PlayerInput, PlayerView, Report, Sim, Snapshot};
use skins::{SkinChoices, draw_patterned_square};
use sounds::Sounds;
use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;
use tokio::sync::mpsc::Sender;

const SCREEN: Vec2 = vec2(960.0, 540.0);
/// Reach of the faint light around each player.
const GLOW_RANGE: f32 = 60.0;
const KEY_COLOR: Color = [0.45, 0.85, 0.95];
const PLAYER_COLORS: [Color; 4] = [
    [0.8, 0.8, 0.85],
    [0.35, 0.85, 0.4],
    [0.35, 0.55, 0.95],
    [0.95, 0.8, 0.25],
];
#[cfg(test)]
const DT_HINT: f32 = 1.0 / 60.0;

/// If more of a friend's controls than this are waiting, the oldest are skipped to catch up.
const MAX_BACKLOG: usize = 4;
/// Controls kept for a friend before the game starts, so a stalled game cannot fill memory.
const MAX_WAITING: usize = 64;

struct Friend {
    updates: Sender<Update>,
    /// Events not yet delivered.
    unsent: Vec<Event>,
    /// Their controls that have arrived but not been used yet, oldest first. One is used per
    /// tick, which is how they stepped through them on their own screen.
    waiting: VecDeque<Control>,
    /// The number of the last of their controls we used.
    ack: u32,
    /// They have been sent the layout of the custom map being played.
    layout_sent: bool,
}

impl Friend {
    fn new(updates: Sender<Update>) -> Self {
        Friend {
            updates,
            unsent: Vec::new(),
            waiting: VecDeque::new(),
            ack: 0,
            layout_sent: false,
        }
    }

    /// The friend's report for this tick, or `None` to carry on with the last one.
    fn next_report(&mut self) -> Option<Report> {
        // After a lag spike a burst arrives at once. Do not fall behind for good.
        let skip = self.waiting.len().saturating_sub(MAX_BACKLOG);
        self.waiting.drain(..skip);
        let control = self.waiting.pop_front()?;
        self.ack = control.seq;
        Some(control.report)
    }
}

enum Session {
    /// In the menus, not playing.
    Idle,
    Solo(Box<Sim>),
    Host {
        net: Host,
        sim: Box<Sim>,
        /// Empty until we are reachable.
        code: String,
        /// The address for connecting from this machine, used by tests.
        local: Option<EndpointAddr>,
        started: bool,
        friends: BTreeMap<u8, Friend>,
    },
    Joined {
        net: Client,
        /// Zero until the host has answered.
        players: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Track {
    Static,
    Chase,
}

struct Horror {
    session: Session,
    menu: Option<Menu>,
    quitting: bool,
    fullscreen: bool,
    audio: Audio,
    sounds: Sounds,
    audio_paused: bool,
    music: Option<Track>,
    binds: Binds,
    clipboard: Option<arboard::Clipboard>,
    /// Join code being typed.
    entry: String,
    message: String,
    /// The latest state of the world, from our own simulation or the host's.
    view: Option<Snapshot>,
    you: u8,
    /// Layout of the level in `view`.
    level: Level,
    level_number: u8,
    /// Which custom map `level` is, or zero for a built-in one.
    level_custom: u32,
    /// The latest custom map a host has sent us, with its number.
    layout: Option<(u32, Level)>,
    world: World,
    /// Where custom maps are kept.
    store: Store,
    /// The saved custom maps, as listed on the level screen.
    levels: Vec<(u32, Level)>,
    editor: Option<Editor>,
    /// Playing a map from the editor, so leaving goes back there.
    testing: bool,
    /// Your coins, what you have bought and your difficulty, kept between runs.
    profile: Profile,
    /// The colours and designs you and the monster wear on this screen.
    skins: SkinChoices,
    /// The win has been paid for, so a screen held open does not pay twice.
    paid: bool,
    /// What the win paid, to show on the win screen.
    reward: u32,
    /// Counts down while the jumpscare plays.
    scare: f32,
    /// What we send: button presses are counted.
    controls: PlayerInput,
    /// Aim with the right stick until the mouse moves again.
    stick_aim: bool,
    last_mouse: Vec2,
    /// The state and aim one update ago, for drawing between updates.
    previous: Option<Snapshot>,
    previous_aim: [f32; 2],
    /// What a friend's screen currently shows, easing towards the host's latest.
    shown: Option<Snapshot>,
    last_draw: Instant,
    /// A friend's own player, run ahead of the host so it responds at once.
    predictor: Predictor,
    /// The ending, playing after the tenth door.
    cutscene: Option<Cutscene>,
    /// It has already played for this win.
    cutscene_played: bool,
    /// A note or the intro being read, and the seconds it has left on screen.
    story: Option<(&'static [&'static str], f32)>,
    /// The intro has been shown in this game.
    intro_seen: bool,
    /// Set when an update has just arrived: its epoch, and how many of our controls it includes.
    fresh_ack: Option<(u32, u32)>,
}

impl Horror {
    fn new() -> Self {
        let level = Level::one();
        Horror {
            session: Session::Idle,
            menu: Some(Menu::new(Screen::Title)),
            quitting: false,
            fullscreen: false,
            audio: Audio::silent(),
            sounds: Sounds::new(),
            audio_paused: false,
            music: None,
            binds: Binds::default(),
            clipboard: None,
            entry: String::new(),
            message: String::new(),
            view: None,
            you: 0,
            world: level.world(),
            level,
            level_number: 1,
            level_custom: 0,
            layout: None,
            store: Store::default(),
            levels: Vec::new(),
            editor: None,
            testing: false,
            profile: Profile::default(),
            skins: SkinChoices::default(),
            paid: false,
            reward: 0,
            scare: 0.0,
            controls: PlayerInput::default(),
            stick_aim: false,
            last_mouse: Vec2::ZERO,
            previous: None,
            previous_aim: [0.0; 2],
            shown: None,
            last_draw: Instant::now(),
            predictor: Predictor::default(),
            cutscene: None,
            cutscene_played: false,
            story: None,
            intro_seen: false,
            fresh_ack: None,
        }
    }

    /// Switch sound on and start the background drone.
    fn with_audio(mut self) -> Self {
        self.audio = Audio::new();
        self.audio.play_looping(&self.sounds.drone, 0.12);
        self
    }

    fn begin(&mut self, session: Session, menu: Option<Menu>) {
        self.session = session;
        self.menu = menu;
        self.testing = false;
        self.paid = false;
        self.reward = 0;
        self.message.clear();
        self.view = None;
        self.previous = None;
        self.shown = None;
        self.you = 0;
        self.scare = 0.0;
        self.controls = PlayerInput::default();
        self.predictor = Predictor::default();
        self.story = None;
        self.intro_seen = false;
        self.cutscene = None;
        self.cutscene_played = false;
        self.fresh_ack = None;
    }

    /// A new world on the difficulty chosen on the title screen.
    fn new_sim(&self, custom: Option<Level>) -> Sim {
        let sim = custom.map_or_else(Sim::new, Sim::custom);
        // Built-in levels carry on from the checkpoint. Your own maps have none.
        sim.with_difficulty(self.profile.difficulty).with_checkpoint(self.profile.checkpoint)
    }

    fn play_solo(&mut self) {
        let sim = self.new_sim(None);
        self.begin(Session::Solo(Box::new(sim)), None);
    }

    /// One of your own maps, alone or hosted for friends.
    fn play_custom(&mut self, level: Level, solo: bool) {
        let sim = self.new_sim(Some(level));
        if solo {
            self.begin(Session::Solo(Box::new(sim)), None);
        } else {
            self.host_with(sim, false);
        }
    }

    /// Play the map being edited. Leaving goes back to the editor.
    fn test_level(&mut self, level: Level) {
        let sim = self.new_sim(Some(level));
        self.begin(Session::Solo(Box::new(sim)), None);
        self.testing = true;
    }

    fn host(&mut self, local: bool) {
        let sim = self.new_sim(None);
        self.host_with(sim, local);
    }

    fn host_with(&mut self, sim: Sim, local: bool) {
        let session = Session::Host {
            net: Host::start(local),
            sim: Box::new(sim),
            code: String::new(),
            local: None,
            started: false,
            friends: BTreeMap::new(),
        };
        self.begin(session, Some(Menu::new(Screen::Lobby)));
    }

    fn join(&mut self, host: impl Into<EndpointAddr>, local: bool) {
        let session = Session::Joined {
            net: Client::connect(host, local),
            players: 0,
        };
        self.begin(session, Some(Menu::new(Screen::Waiting)));
    }

    /// Back to the title screen, closing any connections.
    fn leave(&mut self) {
        let screen = if self.testing && self.editor.is_some() {
            Screen::Editor
        } else {
            Screen::Title
        };
        self.begin(Session::Idle, Some(Menu::new(screen)));
    }

    fn start_hosted_game(&mut self) {
        if let Session::Host { started, sim, .. } = &mut self.session {
            *started = true;
            sim.restart();
            self.menu = None;
            self.message.clear();
        }
    }

    /// Only whoever runs the world can restart it.
    fn restart(&mut self) {
        if let Session::Solo(sim) | Session::Host { sim, .. } = &mut self.session {
            sim.restart();
            self.scare = 0.0;
            self.menu = None;
        }
    }

    fn players_connected(&self) -> usize {
        match &self.session {
            Session::Idle => 0,
            Session::Solo(_) => 1,
            Session::Host { friends, .. } => friends.len() + 1,
            Session::Joined { players, .. } => usize::from(*players),
        }
    }

    /// Menus freeze the world only when nobody else is in it.
    fn frozen(&self) -> bool {
        self.menu.is_some()
            && match &self.session {
                Session::Solo(_) => true,
                Session::Host { friends, .. } => friends.is_empty(),
                _ => false,
            }
    }

    fn me(&self) -> Option<PlayerView> {
        self.view
            .as_ref()?
            .players
            .get(usize::from(self.you))
            .copied()
            .flatten()
    }

    /// Whose view the screen follows: yours, or a living friend's once you are caught.
    fn watched(&self) -> Option<PlayerView> {
        let me = self.me()?;
        if me.alive {
            return Some(me);
        }
        let living = self
            .view
            .as_ref()?
            .players
            .iter()
            .flatten()
            .find(|p| p.alive)
            .copied();
        Some(living.unwrap_or(me))
    }

    fn camera(&self) -> Vec2 {
        let focus = self.watched().map_or(self.level.start, |p| p.pos.into());
        (focus - SCREEN / 2.0).clamp(Vec2::ZERO, (self.level.size - SCREEN).max(Vec2::ZERO))
    }

    /// Turn keys, mouse and sticks into what our player is doing.
    fn read_controls(&mut self, input: &Input) {
        self.controls.look = self.skins.look();
        if input.mouse != self.last_mouse {
            self.last_mouse = input.mouse;
            self.stick_aim = false;
        }
        if input.right_stick != Vec2::ZERO {
            self.stick_aim = true;
        }
        if self.menu.is_some() {
            self.controls.movement = [0.0; 2];
            self.controls.sprint = false;
            return;
        }
        let binds = &self.binds;
        let axis =
            |neg, pos| f32::from(binds.held(input, pos) as i8 - binds.held(input, neg) as i8);
        let keys = vec2(
            axis(Action::Left, Action::Right),
            axis(Action::Up, Action::Down),
        )
        .normalize_or_zero();
        // The stick allows slow walking.
        self.controls.movement = (keys + input.left_stick).clamp_length_max(1.0).into();
        self.controls.sprint = binds.held(input, Action::Sprint);
        if binds.pressed(input, Action::Flashlight) {
            self.controls.flashlight = self.controls.flashlight.wrapping_add(1);
        }
        if binds.pressed(input, Action::Shoot) {
            self.controls.shots = self.controls.shots.wrapping_add(1);
        }
        // The mouse is in screen space, so shift it into the world.
        let aim = if self.stick_aim {
            input.right_stick
        } else {
            let from = self.me().map_or(self.level.start, |p| p.pos.into());
            input.mouse + self.camera() - from
        };
        if let Some(aim) = aim.try_normalize() {
            self.controls.aim = aim.into();
        }
    }

    /// Advance whatever kind of game this is, and return what happened.
    fn run_session(&mut self, dt: f32) -> Vec<Event> {
        let frozen = self.frozen();
        let controls = self.controls;
        let mut events = Vec::new();
        let mut lost = None;
        match &mut self.session {
            Session::Idle => {}
            Session::Solo(sim) => {
                if !frozen {
                    sim.set_input(0, controls);
                    sim.tick(dt);
                    events = std::mem::take(&mut sim.events);
                }
                self.view = Some(sim.snapshot());
            }
            Session::Host {
                net,
                sim,
                code,
                local,
                started,
                friends,
            } => {
                while let Ok(event) = net.events.try_recv() {
                    match event {
                        HostEvent::Ready {
                            code: ready,
                            local: address,
                        } => {
                            *code = ready;
                            *local = Some(address);
                        }
                        HostEvent::Joined(slot, updates) => {
                            sim.add_remote(slot);
                            friends.insert(slot, Friend::new(updates));
                        }
                        HostEvent::Input(slot, control) => {
                            if let Some(friend) = friends.get_mut(&slot) {
                                friend.waiting.push_back(control);
                                if friend.waiting.len() > MAX_WAITING {
                                    friend.waiting.pop_front();
                                }
                            }
                        }
                        HostEvent::Left(slot) => {
                            sim.remove_player(slot);
                            friends.remove(&slot);
                        }
                        HostEvent::Failed(why) => {
                            eprintln!("could not host: {why}");
                            lost = Some("COULD NOT HOST - CHECK YOUR CONNECTION");
                        }
                    }
                }
                if *started && !(frozen && friends.is_empty()) {
                    for (&slot, friend) in friends.iter_mut() {
                        if let Some(report) = friend.next_report() {
                            sim.set_report(slot, report);
                        }
                    }
                    sim.set_input(0, controls);
                    sim.tick(dt);
                    events = std::mem::take(&mut sim.events);
                }
                let snapshot = started.then(|| sim.snapshot());
                let players = friends.len() as u8 + 1;
                for (&slot, friend) in friends.iter_mut() {
                    friend.unsent.extend_from_slice(&events);
                    // A stalled connection must not grow this forever.
                    let excess = friend.unsent.len().saturating_sub(128);
                    friend.unsent.drain(..excess);
                    // A custom map's layout goes once, along with the first snapshot.
                    let layout = (snapshot.is_some() && !friend.layout_sent)
                        .then(|| {
                            sim.custom
                                .as_ref()
                                .map(|level| (sim.custom_id, level.to_text()))
                        })
                        .flatten();
                    // Every update. If the line is busy, try again with newer state.
                    if let Ok(permit) = friend.updates.try_reserve() {
                        friend.layout_sent |= snapshot.is_some();
                        permit.send(Update {
                            you: slot,
                            players,
                            ack: friend.ack,
                            snapshot: snapshot.clone(),
                            events: std::mem::take(&mut friend.unsent),
                            layout,
                        });
                    }
                }
                self.view = snapshot;
            }
            Session::Joined { net, players } => {
                // Our controls go out from `predict`, once per tick.
                while let Ok(event) = net.events.try_recv() {
                    match event {
                        ClientEvent::Update(update) => {
                            let update = *update;
                            let you = update.you;
                            self.you = you;
                            *players = update.players;
                            if let Some((id, text)) = update.layout
                                && let Some(level) = Level::from_text(&text)
                            {
                                self.layout = Some((id, level));
                            }
                            // We already played our own steps, clicks and shots when we made them.
                            events.extend(update.events.into_iter().filter(|e| !predicted(e, you)));
                            self.fresh_ack = update
                                .snapshot
                                .as_ref()
                                .map(|snapshot| (snapshot.epoch, update.ack));
                            self.view = update.snapshot;
                        }
                        ClientEvent::Lost(why) => lost = Some(why),
                    }
                }
                let waiting = self.menu.is_some_and(|m| m.screen == Screen::Waiting);
                if waiting && self.view.is_some() {
                    self.menu = None;
                }
            }
        }
        // Solo progress is the only kind that is kept. Reaching a built-in level is a
        // checkpoint, and beating the game clears it. A coop game, hosted from wherever the
        // host chose, neither reads nor changes any of it once it has begun.
        if let Session::Solo(sim) = &self.session
            && sim.custom.is_none()
        {
            let (reached, won) = (sim.checkpoint, sim.won);
            if won {
                self.profile.finish_game();
            } else {
                self.profile.set_checkpoint(reached);
            }
        }
        if let Some(why) = lost {
            self.leave();
            self.message = why.into();
            events.clear();
        }
        events
    }

    /// A friend moves their own player and reports the position to the host. Returns the sounds
    /// that made.
    fn predict(&mut self, dt: f32) -> Vec<Event> {
        let Session::Joined { net, .. } = &self.session else {
            return Vec::new();
        };
        let you = self.you;
        let running = self.view.as_ref().is_some_and(|view| !view.won);
        if let Some((epoch, ack)) = self.fresh_ack.take() {
            let me = self
                .view
                .as_ref()
                .and_then(|v| v.players.get(usize::from(you)).copied().flatten());
            self.predictor.reconcile(you, me.as_ref(), epoch, ack, dt);
        }
        let (control, events) = self
            .predictor
            .tick(&self.world, you, self.controls, dt, running);
        net.send(control);
        if running
            && let Some(view) = &mut self.view
            && let Some(Some(me)) = view.players.get_mut(usize::from(you))
        {
            self.predictor.overlay(me);
        }
        events
    }

    /// Louder when close, panned left or right, dull through walls.
    fn play_at(&mut self, pos: Vec2, near_volume: f32, step: bool) {
        let ear: Vec2 = self.watched().map_or(self.level.start, |p| p.pos.into());
        let offset = pos - ear;
        let near = (1.0 - offset.length() / 1400.0).max(0.0);
        let sound = match (step, self.world.line_of_sight(ear, pos)) {
            (true, true) => &self.sounds.step,
            (true, false) => &self.sounds.step_muffled,
            (false, _) => &self.sounds.call,
        };
        self.audio
            .play(sound, near * near * near_volume, offset.x / 350.0);
    }

    fn handle_events(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Step {
                    pos,
                    by: None,
                    volume,
                } => self.play_at(pos.into(), volume, true),
                Event::Step {
                    by: Some(by),
                    volume,
                    ..
                } if by == self.you => {
                    self.audio.play(&self.sounds.step, volume, 0.0);
                }
                Event::Step { pos, volume, .. } => self.play_at(pos.into(), volume, true),
                Event::Call { pos } => self.play_at(pos.into(), 0.6, false),
                Event::Shot { .. } => self.audio.play(&self.sounds.gunshot, 0.7, 0.0),
                Event::Click { by } if by == self.you => {
                    self.audio.play(&self.sounds.click, 0.6, 0.0);
                }
                Event::Pickup { by } if by == self.you => {
                    self.audio.play(&self.sounds.pickup, 0.4, 0.0);
                }
                Event::Note { level } => {
                    self.audio.play(&self.sounds.pickup, 0.4, 0.0);
                    if let Some(note) = lore::note(level) {
                        self.story = Some((note.lines, lore::NOTE_SECONDS));
                    }
                }
                Event::Click { .. } | Event::Pickup { .. } => {}
                Event::Key => self.audio.play(&self.sounds.key, 0.5, 0.0),
                Event::Caught { who } if who == self.you => {
                    self.scare = scare::DURATION;
                    self.audio.play(&self.sounds.scream, 0.8, 0.0);
                }
                // A friend screaming somewhere.
                Event::Caught { .. } => self.audio.play(&self.sounds.scream, 0.2, 0.0),
            }
        }
    }

    /// Keep the level layout in step with the snapshot.
    fn follow_level(&mut self) {
        let Some((number, custom)) = self.view.as_ref().map(|v| (v.level, v.custom)) else {
            return;
        };
        if custom != 0 {
            if self.level_custom == custom {
                return;
            }
            // We run it, or the host sent it along with the first snapshot.
            let level = match &self.session {
                Session::Solo(sim) | Session::Host { sim, .. } => sim.custom.clone(),
                _ => self
                    .layout
                    .as_ref()
                    .filter(|(id, _)| *id == custom)
                    .map(|(_, l)| l.clone()),
            };
            if let Some(level) = level {
                self.install(level, 1, custom);
            }
        } else if (number != self.level_number || self.level_custom != 0)
            && let Some(level) = Level::number(number)
        {
            self.install(level, number, 0);
        }
    }

    /// Escaping all ten levels pays coins, by the host's difficulty. Your own maps do not
    /// pay, or one empty room would be a coin machine.
    fn pay_for_win(&mut self) {
        let Some(view) = &self.view else { return };
        if !view.won {
            self.paid = false;
            self.reward = 0;
        } else if !self.paid {
            self.paid = true;
            if view.custom == 0 {
                self.reward = Difficulty::from_index(view.difficulty).coins();
                self.profile.earn(self.reward);
            }
        }
    }

    #[cfg(feature = "dev")]
    fn dev_keys(&mut self, input: &Input) {
        let (Session::Solo(sim) | Session::Host { sim, .. }) = &mut self.session else {
            return;
        };
        if input.pressed(KeyCode::F1) {
            sim.skip_level();
        }
        if input.pressed(KeyCode::F2) {
            self.profile.earn(1000);
        } // coins for testing the shop
        if input.pressed(KeyCode::F3) {
            self.profile.unlock_all();
        } // every colour and design, for testing the editor
    }

    fn install(&mut self, level: Level, number: u8, custom: u32) {
        self.world = level.world();
        self.level = level;
        self.level_number = number;
        self.level_custom = custom;
    }

    fn set_music(&mut self, track: Option<Track>) {
        if track == self.music {
            return;
        }
        self.music = track;
        match track {
            Some(Track::Static) => self.audio.play_music(&self.sounds.tv_static, 0.06),
            Some(Track::Chase) => self.audio.play_music(&self.sounds.chase, 0.35),
            None => self.audio.stop_music(),
        }
    }

    /// TV static unless he is after you (or whoever you are watching), silent for the jumpscare.
    fn update_music(&mut self) {
        let chased = self.view.as_ref().is_some_and(|view| {
            let alive = |id: u8| {
                view.players
                    .get(usize::from(id))
                    .copied()
                    .flatten()
                    .is_some_and(|p| p.alive)
            };
            let mine = self.me().is_some_and(|p| p.alive);
            !view.won
                && view
                    .monsters
                    .iter()
                    .filter_map(|m| m.chasing)
                    .any(|id| if mine { id == self.you } else { alive(id) })
        });
        // Silence for the jumpscare and for the ending.
        self.set_music(match (self.scare > 0.0 || self.cutscene.is_some(), chased) {
            (true, _) => None,
            (false, true) => Some(Track::Chase),
            (false, false) => Some(Track::Static),
        });
    }

    /// The state to draw this frame, which may be between two updates.
    fn smoothed(&mut self, blend: f32) -> Option<Snapshot> {
        let elapsed = self.last_draw.elapsed().as_secs_f32();
        self.last_draw = Instant::now();
        let latest = self.view.as_ref()?;
        if matches!(self.session, Session::Joined { .. }) {
            // Updates arrive unevenly over a network, so ease towards the newest one.
            let amount = 1.0 - (-elapsed * 30.0).exp();
            let next = match &self.shown {
                Some(shown) => smooth::between(shown, latest, amount),
                None => latest.clone(),
            };
            self.shown = Some(next.clone());
            // Our own player is drawn where we predict, not where the host last said.
            let mut drawn = next;
            if let Some(pos) = self.predictor.render_pos(blend)
                && let Some(Some(me)) = drawn.players.get_mut(usize::from(self.you))
            {
                me.pos = pos.into();
            }
            Some(drawn)
        } else {
            Some(match &self.previous {
                Some(previous) => smooth::between(previous, latest, blend),
                None => latest.clone(),
            })
        }
    }

    fn step(&mut self, input: &Input, dt: f32) {
        self.previous = self.view.clone();
        self.previous_aim = self.controls.aim;
        if input.pressed(KeyCode::F11) {
            self.fullscreen = !self.fullscreen;
        }
        let start = input.just_pressed(Binding::Pad(PadButton::Start));
        if self.menu.is_some() {
            self.update_menu(input);
        } else if self.cutscene.is_some() {
            // Any of these skips the ending.
            let skip = input.pressed(KeyCode::Escape)
                || input.pressed(KeyCode::Enter)
                || input.pressed(KeyCode::Space);
            if start || skip {
                self.cutscene = None;
            }
        } else if self.view.as_ref().is_some_and(|v| v.won) {
            if start || input.pressed(KeyCode::KeyR) {
                self.restart();
            } else if input.pressed(KeyCode::Escape) {
                self.leave();
            }
        } else if start || input.pressed(KeyCode::Escape) {
            self.message.clear();
            self.menu = Some(Menu::new(Screen::Pause));
        }
        self.read_controls(input);
        #[cfg(feature = "dev")]
        self.dev_keys(input);
        let frozen = self.frozen();
        if frozen != self.audio_paused {
            self.audio_paused = frozen;
            self.audio.set_paused(frozen);
        }
        if !frozen {
            self.scare = (self.scare - dt).max(0.0);
            if let Some((_, left)) = &mut self.story {
                *left -= dt;
            }
            if self.story.is_some_and(|(_, left)| left <= 0.0) {
                self.story = None;
            }
        }
        let mut events = self.run_session(dt);
        self.follow_level();
        // The story starts the first time you are playing level 1 in a game.
        let at_start = self.view.as_ref().is_some_and(|v| v.level == 1 && v.custom == 0 && !v.won);
        if !self.intro_seen && self.menu.is_none() && at_start {
            self.intro_seen = true;
            self.story = Some((lore::INTRO, lore::NOTE_SECONDS));
        }
        self.pay_for_win();
        // Beating the tenth door plays the ending once, before the win screen. Your own maps skip it.
        let won = self.view.as_ref().is_some_and(|v| v.won && v.custom == 0);
        if !won {
            self.cutscene = None;
            self.cutscene_played = false;
        } else if !self.cutscene_played && self.menu.is_none() {
            self.cutscene_played = true;
            self.cutscene = Some(Cutscene::new());
        }
        if let Some(scene) = &mut self.cutscene {
            for letter in scene.advance(dt) {
                self.audio.play(&self.sounds.blips[letter % 3], 0.3, 0.0);
            }
            if scene.finished() {
                self.cutscene = None;
            }
        }
        events.extend(self.predict(dt));
        self.handle_events(events);
        self.update_music();
    }

    /// Items only glint once your own faint glow reaches them.
    fn glint(&self, frame: &mut Frame, from: Vec2, pos: Vec2) {
        if pos.distance(from) < GLOW_RANGE && self.world.line_of_sight(from, pos) {
            let mut glint = Light::point(pos, 24.0);
            glint.intensity = 0.45;
            frame.light(glint);
        }
    }

    fn draw_world(&self, frame: &mut Frame, view: &Snapshot) {
        let Some(watched) = self.watched() else {
            return;
        };
        let eye: Vec2 = watched.pos.into();
        frame.camera = self.camera();
        frame.ambient = [0.02, 0.02, 0.035];
        frame.rect(
            Rect {
                pos: Vec2::ZERO,
                size: self.level.size,
            },
            [0.55, 0.5, 0.46],
        );
        for wall in &self.world.walls {
            frame.rect(*wall, [0.8, 0.72, 0.64]);
        }
        if let Some(door) = self.level.door {
            let color = if view.keys.is_empty() {
                [0.2, 0.8, 0.3]
            } else {
                [0.55, 0.22, 0.08]
            };
            frame.rect(door, color);
        }
        if let Some(note) = view.note {
            let at: Vec2 = note.into();
            frame.rect(Rect::new(at.x - 7.0, at.y - 9.0, 14.0, 18.0), [0.85, 0.82, 0.7]);
            for line in 0..3 {
                frame.rect(Rect::new(at.x - 4.5, at.y - 6.0 + line as f32 * 5.0, 9.0, 1.5), [0.35, 0.3, 0.25]);
            }
            self.glint(frame, eye, at);
        }
        for &key in &view.keys {
            for part in key_shape(key.into(), 1.0) {
                frame.rect(part, KEY_COLOR);
            }
            self.glint(frame, eye, key.into());
        }
        for (&pos, _) in self
            .level
            .batteries
            .iter()
            .zip(&view.batteries)
            .filter(|(_, there)| **there)
        {
            frame.rect(
                Rect::new(pos.x - 5.0, pos.y - 7.0, 10.0, 15.0),
                [0.9, 0.75, 0.2],
            );
            frame.rect(
                Rect::new(pos.x - 2.0, pos.y - 10.0, 4.0, 3.0),
                [0.8, 0.8, 0.8],
            );
            self.glint(frame, eye, pos);
        }
        for monster in &view.monsters {
            // Turns purple while stunned.
            let color = if monster.stunned {
                [0.5, 0.2, 0.9]
            } else {
                self.skins.monster_color()
            };
            draw_patterned_square(frame, monster.pos.into(), PLAYER, color, self.skins.monster_pattern, false);
        }
        for (slot, player) in view.players.iter().enumerate() {
            let Some(player) = player.filter(|p| p.alive) else {
                continue;
            };
            let pos: Vec2 = player.pos.into();
            draw_patterned_square(frame, pos, PLAYER, player.look.color(slot), player.look.pattern, false);
            if player.flash {
                let mut flash = Light::point(pos, 260.0);
                flash.color = [1.0, 0.8, 0.45];
                frame.light(flash);
            }
            // A faint glow so everyone can find themselves.
            let mut glow = Light::point(pos, GLOW_RANGE);
            glow.intensity = 0.35;
            frame.light(glow);
            // Your own beam follows your aim at once, without waiting for the host.
            let own = slot == usize::from(self.you) && self.controls.aim != [0.0; 2];
            let mut torch = Flashlight::new();
            torch.pos = pos;
            torch.direction = Vec2::from(if own { self.controls.aim } else { player.aim });
            let mut beam = torch.light();
            beam.intensity = player.light;
            frame.light(beam);
        }
    }

    fn draw_hud(&self, frame: &mut Frame, view: &Snapshot) {
        let Some(me) = self.me() else { return };
        // Bars, top to bottom: stamina (green), battery (yellow), gun (blue, white when ready).
        let stamina = if me.exhausted {
            [0.35, 0.4, 0.35]
        } else {
            [0.3, 0.75, 0.35]
        };
        let bars = [
            (me.stamina / 100.0, stamina),
            (me.charge, [0.9, 0.75, 0.2]),
            (
                1.0 - me.cooldown / GUN_COOLDOWN,
                if me.cooldown == 0.0 {
                    [0.9, 0.95, 1.0]
                } else {
                    [0.25, 0.4, 0.7]
                },
            ),
        ];
        for (i, (fill, color)) in bars.into_iter().enumerate() {
            let y = 28.0 + i as f32 * 16.0;
            frame.hud_rect(Rect::new(28.0, y, 164.0, 12.0), [0.12, 0.12, 0.13]);
            frame.hud_rect(
                Rect::new(30.0, y + 2.0, 160.0 * fill.clamp(0.0, 1.0), 8.0),
                color,
            );
        }
        // One square per player in their colour, dark once caught.
        if view.players.iter().flatten().count() > 1 {
            for (slot, player) in view.players.iter().enumerate() {
                let Some(player) = player else { continue };
                let own = player.look.color(slot);
                let color = if player.alive { own } else { [0.2, 0.05, 0.05] };
                let x = 30.0 + slot as f32 * 20.0;
                draw_patterned_square(frame, vec2(x + 7.0, 89.0), 14.0, color, player.look.pattern, true);
                if slot == usize::from(self.you) {
                    frame.hud_rect(Rect::new(x, 100.0, 14.0, 3.0), color);
                }
            }
        }
        let label = if view.custom != 0 {
            "CUSTOM LEVEL".to_string()
        } else {
            format!("LEVEL {} OF {}", view.level, LEVELS)
        };
        frame.hud_text(&label, vec2(SCREEN.x / 2.0, 36.0), 4.0, [0.6, 0.58, 0.55]);
        let difficulty = Difficulty::from_index(view.difficulty).name();
        frame.hud_text(
            difficulty,
            vec2(SCREEN.x / 2.0, 62.0),
            2.0,
            [0.4, 0.4, 0.42],
        );
        if let Some((lines, _)) = self.story {
            let height = lines.len() as f32 * 26.0 + 20.0;
            let top = SCREEN.y - 40.0 - height;
            frame.hud_rect(Rect::new(SCREEN.x / 2.0 - 320.0, top, 640.0, height), [0.04, 0.04, 0.05]);
            for (i, line) in lines.iter().enumerate() {
                let y = top + 22.0 + i as f32 * 26.0;
                frame.hud_text(line, vec2(SCREEN.x / 2.0, y), 3.0, [0.78, 0.74, 0.66]);
            }
        }
        if !me.alive {
            let text = "YOU DIED - SPECTATING";
            frame.hud_text(text, vec2(SCREEN.x / 2.0, 500.0), 4.0, [0.8, 0.15, 0.1]);
        }
        // Key slots, top right: bright once collected.
        let total = usize::from(view.key_total);
        let found = total.saturating_sub(view.keys.len());
        for i in 0..total {
            let x = SCREEN.x - 40.0 - (total - 1 - i) as f32 * 34.0;
            let color = if i < found {
                KEY_COLOR
            } else {
                [0.16, 0.18, 0.2]
            };
            for part in key_shape(vec2(x, 40.0), 1.6) {
                frame.hud_rect(part, color);
            }
        }
    }

    fn draw(&self, frame: &mut Frame) {
        if let Some(menu) = &self.menu {
            self.draw_menu(frame, menu);
            return;
        }
        if self.scare > 0.0 {
            scare::draw(frame, SCREEN, scare::DURATION - self.scare);
            return;
        }
        if let Some(scene) = &self.cutscene {
            scene.draw(frame);
            return;
        }
        let Some(view) = &self.view else { return };
        if view.won {
            let x = SCREEN.x / 2.0;
            frame.hud_text("YOU ESCAPED", vec2(x, 190.0), 12.0, [0.3, 0.85, 0.4]);
            if self.reward > 0 {
                let earned = format!("+{} COINS", self.reward);
                frame.hud_text(&earned, vec2(x, 270.0), 6.0, [1.0, 0.85, 0.3]);
                let total = format!("YOU HAVE {}", self.profile.coins);
                frame.hud_text(&total, vec2(x, 312.0), 3.0, [0.7, 0.68, 0.65]);
            } else {
                frame.hud_text(
                    "OWN MAPS DO NOT PAY COINS",
                    vec2(x, 280.0),
                    3.0,
                    [0.4, 0.4, 0.42],
                );
            }
            let hint = if matches!(self.session, Session::Joined { .. }) {
                "WAITING FOR HOST - ESC TO LEAVE"
            } else if self.testing {
                "R OR START - PLAY AGAIN     ESC - EDITOR"
            } else {
                "R OR START - PLAY AGAIN     ESC - TITLE"
            };
            frame.hud_text(hint, vec2(x, 380.0), 4.0, [0.7, 0.68, 0.65]);
            if view.custom == 0 {
                // Only a solo game keeps checkpoints.
                if matches!(self.session, Session::Solo(_)) {
                    frame.hud_text("CHECKPOINT RESET - THE NEXT GAME STARTS AT LEVEL 1", vec2(x, 346.0), 2.0, [0.4, 0.4, 0.42]);
                }
                for (i, line) in lore::ENDING.iter().enumerate() {
                    frame.hud_text(line, vec2(x, 450.0 + i as f32 * 26.0), 3.0, [0.5, 0.5, 0.52]);
                }
            }
            return;
        }
        self.draw_world(frame, view);
        self.draw_hud(frame, view);
    }
}

/// Sounds from our own actions, which a friend plays at once instead of waiting to hear them
/// back from the host.
fn predicted(event: &Event, you: u8) -> bool {
    matches!(
        event,
        Event::Step { by: Some(by), .. } | Event::Click { by } | Event::Shot { by } if *by == you
    )
}
/// A key built from rectangles: a bow, a shaft and two teeth.
fn key_shape(centre: Vec2, scale: f32) -> [Rect; 4] {
    let part = |x: f32, y: f32, w: f32, h: f32| Rect {
        pos: centre + vec2(x, y) * scale,
        size: vec2(w, h) * scale,
    };
    [
        part(-4.0, -9.0, 8.0, 8.0),
        part(-1.5, -1.0, 3.0, 11.0),
        part(1.5, 4.0, 3.0, 2.0),
        part(1.5, 8.0, 3.0, 2.0),
    ]
}

impl Game for Horror {
    fn update(&mut self, input: &Input, dt: f32) {
        self.step(input, dt);
    }

    fn render(&mut self, frame: &mut Frame) {
        // Draw an in-between state, then put the real one back.
        let smoothed = self.smoothed(frame.blend);
        let real = std::mem::replace(&mut self.view, smoothed);
        let aim = self.controls.aim;
        self.controls.aim = smooth::aim(self.previous_aim, aim, frame.blend);
        self.draw(frame);
        self.controls.aim = aim;
        self.view = real;
    }

    fn world(&self) -> &World {
        &self.world
    }

    fn fullscreen(&self) -> bool {
        self.fullscreen
    }

    fn quit(&self) -> bool {
        self.quitting
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut game = Horror::new().with_audio();
    game.binds = Binds::load();
    game.store = Store::open();
    game.profile = Profile::open();
    game.skins = SkinChoices::load();
    // Only what you have bought can be worn, whatever the file says.
    game.skins.enforce(&game.profile);
    run(
        Config {
            title: "horror".into(),
            ..Config::default()
        },
        game,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Run both games like the window would, until `done`.
    fn pump(a: &mut Horror, b: &mut Horror, what: &str, done: impl Fn(&Horror, &Horror) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done(a, b) {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            a.step(&Input::default(), DT_HINT);
            b.step(&Input::default(), DT_HINT);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Two whole games talking over loopback: host, join, start, play, leave.
    #[test]
    fn host_and_friend_share_a_world() {
        let mut host = Horror::new();
        let mut friend = Horror::new();
        host.host(true);
        pump(&mut host, &mut friend, "the code", |h, _| {
            h.host_code_ready()
        });
        let Session::Host {
            local: Some(address),
            ..
        } = &host.session
        else {
            panic!()
        };
        friend.join(address.clone(), true);
        pump(&mut host, &mut friend, "joining", |h, f| {
            h.players_connected() == 2 && f.players_connected() == 2
        });
        assert!(friend.view.is_none(), "still in the lobby");

        host.start_hosted_game();
        pump(&mut host, &mut friend, "the start", |_, f| {
            f.view.is_some() && f.menu.is_none()
        });
        assert_eq!(friend.you, 1);

        // The friend walks right, and both of them see it.
        let before = friend.me().unwrap().pos[0];
        let Session::Joined { net, .. } = &friend.session else {
            panic!()
        };
        let epoch = friend.view.as_ref().unwrap().epoch;
        net.send(Control {
            seq: 1,
            report: Report {
                epoch,
                pos: [before + 10.0, friend.me().unwrap().pos[1]],
                ..Report::default()
            },
        });
        let end = Instant::now() + Duration::from_secs(20);
        while host.view.as_ref().unwrap().players[1].unwrap().pos[0] < before + 5.0 {
            assert!(Instant::now() < end, "the friend never moved");
            host.step(&Input::default(), DT_HINT);
            std::thread::sleep(Duration::from_millis(5));
        }

        friend.leave();
        pump(&mut host, &mut friend, "leaving", |h, _| {
            h.players_connected() == 1
        });
        assert!(host.view.as_ref().unwrap().players[1].is_none());
    }

    /// A friend gets the host's custom map over the real connection, and plays on it.
    #[test]
    fn a_friend_gets_the_hosts_custom_level() {
        let mut level = Level::blank();
        level.walls.push(Rect::new(400.0, 300.0, 30.0, 300.0));
        level.random_keys = true;
        level.sanitize();
        let mut host = Horror::new();
        let mut friend = Horror::new();
        host.host_with(Sim::custom(level.clone()), true);
        pump(&mut host, &mut friend, "the code", |h, _| {
            h.host_code_ready()
        });
        let Session::Host {
            local: Some(address),
            ..
        } = &host.session
        else {
            panic!()
        };
        friend.join(address.clone(), true);
        pump(&mut host, &mut friend, "joining", |h, f| {
            h.players_connected() == 2 && f.players_connected() == 2
        });
        host.start_hosted_game();
        pump(&mut host, &mut friend, "the map", |_, f| {
            f.view.is_some() && f.level_custom != 0
        });

        let theirs = friend.view.as_ref().unwrap();
        assert_eq!(friend.level_custom, theirs.custom);
        assert_eq!(friend.level.walls, level.walls);
        assert_eq!(friend.world.walls, level.world().walls);
        assert_eq!(theirs.key_total, 3);
        assert_eq!(
            theirs.keys,
            host.view.as_ref().unwrap().keys,
            "same keys, wherever they landed"
        );
        assert!(
            theirs
                .keys
                .iter()
                .all(|&k| friend.world.fits(k.into(), PLAYER))
        );
    }

    fn press(game: &mut Horror, key: KeyCode) {
        let mut input = Input::default();
        input.set(Binding::Key(key), true);
        game.step(&input, DT_HINT);
    }

    /// From the title screen to a custom level and back, through the menus.
    #[test]
    fn the_menus_lead_to_the_editor_and_saved_levels_can_be_played_and_deleted() {
        let dir = std::env::temp_dir().join(format!("horror-menus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut game = Horror::new();
        game.store = Store::at(&dir);

        for _ in 0..3 {
            press(&mut game, KeyCode::ArrowDown);
        }
        press(&mut game, KeyCode::Enter);
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Levels));
        press(&mut game, KeyCode::Enter);
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Editor));
        // Nothing is written until something is changed. Then it is written at once.
        assert!(game.store.list().is_empty());
        press(&mut game, KeyCode::KeyR);
        assert_eq!(game.store.list().len(), 1);
        assert!(game.store.list()[0].1.random_keys);
        press(&mut game, KeyCode::Escape);
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Levels));
        assert_eq!(game.levels.len(), 1);

        // A restart of the whole game still finds it.
        let mut again = Horror::new();
        again.store = Store::at(&dir);
        again.open_levels(0);
        assert_eq!(again.levels.len(), 1);

        // The saved level is under the NEW LEVEL row. Play it.
        let Some(Screen::LevelOptions(id)) = ({
            press(&mut game, KeyCode::Enter);
            game.menu.map(|m| m.screen)
        }) else {
            panic!("expected the level's options")
        };
        press(&mut game, KeyCode::Enter);
        assert!(matches!(game.session, Session::Solo(_)) && game.menu.is_none());
        game.step(&Input::default(), DT_HINT);
        let view = game.view.as_ref().unwrap();
        assert_eq!((view.key_total, view.keys.len()), (3, 3));
        assert_ne!(game.level_custom, 0);
        assert_eq!(game.level_number, 1);
        assert_eq!(game.level.size, Level::blank().size);
        game.leave();
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Title));

        // Delete takes two presses.
        game.open_levels(1);
        press(&mut game, KeyCode::Enter);
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::LevelOptions(id)));
        for _ in 0..3 {
            press(&mut game, KeyCode::ArrowDown);
        }
        press(&mut game, KeyCode::Enter);
        assert_eq!(game.store.list().len(), 1, "one press only asks");
        press(&mut game, KeyCode::Enter);
        assert!(game.store.list().is_empty());
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Levels));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn testing_from_the_editor_returns_to_the_editor() {
        let mut game = Horror::new();
        game.editor = Some(Editor::new(1, Level::blank()));
        game.test_level(Level::blank());
        assert!(game.testing && matches!(game.session, Session::Solo(_)));
        game.leave();
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Editor));
        game.play_custom(Level::blank(), true);
        game.leave();
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Title));
    }

    #[test]
    fn menus_freeze_only_a_game_you_are_alone_in() {
        let mut game = Horror::new();
        game.play_solo();
        assert!(!game.frozen());
        game.menu = Some(Menu::new(Screen::Pause));
        assert!(game.frozen());
    }

    /// Finish the game the quick way, and look at what it paid.
    fn win(game: &mut Horror) {
        let Session::Solo(sim) = &mut game.session else {
            panic!("not solo")
        };
        sim.won = true;
        game.step(&Input::default(), DT_HINT);
        game.step(&Input::default(), DT_HINT);
    }

    #[test]
    fn winning_pays_by_difficulty_once_and_the_hardest_pays_least() {
        let mut paid = Vec::new();
        for d in Difficulty::ALL {
            let mut game = Horror::new();
            game.profile.set_difficulty(d);
            game.play_solo();
            game.step(&Input::default(), DT_HINT);
            assert_eq!(game.profile.coins, 0, "nothing before you win");
            win(&mut game);
            assert_eq!(game.profile.coins, d.coins(), "{d:?}");
            assert_eq!(game.reward, d.coins());
            // Standing on the win screen does not pay again.
            for _ in 0..20 {
                game.step(&Input::default(), DT_HINT);
            }
            assert_eq!(game.profile.coins, d.coins());
            paid.push(game.profile.coins);
        }
        assert_eq!(paid, [5, 20, 40, 80]);
        assert!(
            paid[0] < paid[1],
            "noob pays least despite being the hardest"
        );
    }

    #[test]
    fn playing_again_pays_again_and_own_maps_pay_nothing() {
        let mut game = Horror::new();
        game.play_solo();
        win(&mut game);
        assert_eq!(game.profile.coins, 40, "normal is the default");
        let Session::Solo(sim) = &mut game.session else {
            panic!()
        };
        sim.restart();
        game.step(&Input::default(), DT_HINT);
        game.step(&Input::default(), DT_HINT);
        assert!(!game.paid && game.reward == 0);
        win(&mut game);
        assert_eq!(game.profile.coins, 80);

        let mut level = Level::blank();
        level.random_keys = true;
        game.play_custom(level, true);
        game.step(&Input::default(), DT_HINT);
        let Session::Solo(sim) = &mut game.session else {
            panic!()
        };
        sim.won = true;
        for _ in 0..5 {
            game.step(&Input::default(), DT_HINT);
        }
        assert_eq!(
            game.profile.coins, 80,
            "an empty room is not a coin machine"
        );
    }

    #[test]
    fn the_difficulty_is_chosen_in_the_menu_kept_and_used() {
        let dir = std::env::temp_dir().join(format!("horror-difficulty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("profile.txt");
        let mut game = Horror::new();
        game.profile = Profile::from_path(Some(path.clone()));
        assert_eq!(game.profile.difficulty, Difficulty::Normal);
        for _ in 0..4 {
            press(&mut game, KeyCode::ArrowDown);
        }
        assert_eq!(
            game.items(Screen::Title)[game.menu.unwrap().selected],
            menu::Item::Difficulty
        );
        press(&mut game, KeyCode::Enter);
        assert_eq!(game.profile.difficulty, Difficulty::Hard);
        press(&mut game, KeyCode::Enter);
        assert_eq!(
            game.profile.difficulty,
            Difficulty::Noob,
            "after hard comes the secret one"
        );
        press(&mut game, KeyCode::ArrowRight);
        assert_eq!(game.profile.difficulty, Difficulty::Easy);
        press(&mut game, KeyCode::ArrowLeft);
        assert_eq!(game.profile.difficulty, Difficulty::Noob);

        // Kept across a restart of the whole game, and used by the next game.
        let mut again = Horror::new();
        again.profile = Profile::from_path(Some(path));
        assert_eq!(again.profile.difficulty, Difficulty::Noob);
        again.play_solo();
        let Session::Solo(sim) = &again.session else {
            panic!()
        };
        assert_eq!(sim.difficulty, Difficulty::Noob);
        assert_eq!(sim.monsters.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_skin_editor_sells_for_coins_and_remembers() {
        let mut game = Horror::new();
        game.profile.earn(40);
        for _ in 0..5 {
            press(&mut game, KeyCode::ArrowDown);
        }
        press(&mut game, KeyCode::Enter);
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::SkinEditor));
        // Looking at a colour that is not yours shows it but does not put it on.
        press(&mut game, KeyCode::ArrowRight);
        assert!(!game.profile.owns(skins::Unlock::PlayerColor(1)));
        assert_eq!(game.skins.player, 0);
        assert_eq!(game.profile.coins, 40);
        // Enter buys it and wears it.
        press(&mut game, KeyCode::Enter);
        assert!(game.profile.owns(skins::Unlock::PlayerColor(1)) && game.skins.player == 1, "{}", game.message);
        let price = skins::PLAYER_SKINS[1].price;
        assert_eq!(game.profile.coins, 40 - price);
        // Too poor for the next one: nothing changes, and it says how much more.
        press(&mut game, KeyCode::ArrowRight);
        press(&mut game, KeyCode::Enter);
        let next = skins::PLAYER_SKINS[2].price;
        assert!(!game.profile.owns(skins::Unlock::PlayerColor(2)) && game.skins.player == 1);
        assert_eq!(game.profile.coins, 40 - price);
        assert!(game.message.contains(&(next - (40 - price)).to_string()), "{}", game.message);
        // What is yours is worn as soon as you look at it, and is never charged twice.
        press(&mut game, KeyCode::ArrowLeft);
        press(&mut game, KeyCode::ArrowLeft);
        assert_eq!(game.skins.player, 0);
        press(&mut game, KeyCode::ArrowRight);
        assert_eq!((game.skins.player, game.profile.coins), (1, 40 - price));
        // The colour picker is a place at the end of the list, and costs the most.
        for _ in 1..skins::PLAYER_SKINS.len() {
            press(&mut game, KeyCode::ArrowRight);
        }
        assert!(!game.skins.player_custom);
        press(&mut game, KeyCode::Enter);
        assert!(!game.profile.owns(skins::Unlock::CustomColor));
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::SkinEditor));
        // Back leads to the title screen, on the skin editor row.
        press(&mut game, KeyCode::Escape);
        let menu = game.menu.unwrap();
        assert_eq!(menu.screen, Screen::Title);
        assert_eq!(game.items(Screen::Title)[menu.selected], menu::Item::Skins);

        // How you look is what the game tells everyone.
        game.skins.player = 1;
        game.skins.player_pattern = 0;
        game.play_solo();
        game.step(&Input::default(), DT_HINT);
        assert_eq!(game.view.as_ref().unwrap().players[0].unwrap().look, game.skins.look());
    }

    #[test]
    fn a_rich_player_can_buy_the_colour_picker_and_mix_a_colour() {
        let mut game = Horror::new();
        game.profile.earn(skins::CUSTOM_PRICE + 10);
        game.menu = Some(Menu::new(Screen::SkinEditor));
        // Look at the last place of the player colours, which is the picker.
        press(&mut game, KeyCode::ArrowLeft);
        press(&mut game, KeyCode::Enter);
        assert!(game.profile.owns(skins::Unlock::CustomColor), "{}", game.message);
        assert_eq!(game.profile.coins, 10);
        assert!(game.skins.player_custom);
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::ColorPicker { monster: false }));
        let before = game.skins.player_rgb[0];
        press(&mut game, KeyCode::ArrowRight);
        assert_eq!(game.skins.player_rgb[0], before.saturating_add(5));
        press(&mut game, KeyCode::Escape);
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::SkinEditor));
        assert!(game.skins.look().custom);
    }

    /// The host's difficulty and the friend's look cross the real connection.
    #[test]
    fn difficulty_and_looks_reach_the_other_player() {
        let mut host = Horror::new();
        let mut friend = Horror::new();
        host.skins.player = 5;
        host.skins.player_pattern = 3;
        friend.skins.player = 3;
        friend.skins.player_pattern = 2;
        friend.skins.player_custom = true;
        friend.skins.player_rgb = [10, 20, 30];
        host.profile.set_difficulty(Difficulty::Noob);
        host.host(true);
        pump(&mut host, &mut friend, "the code", |h, _| {
            h.host_code_ready()
        });
        let Session::Host {
            local: Some(address),
            ..
        } = &host.session
        else {
            panic!()
        };
        friend.join(address.clone(), true);
        pump(&mut host, &mut friend, "joining", |h, f| {
            h.players_connected() == 2 && f.players_connected() == 2
        });
        host.start_hosted_game();
        let (hers, his) = (host.skins.look(), friend.skins.look());
        pump(&mut host, &mut friend, "their looks", |h, f| {
            let seen = |g: &Horror| {
                g.view
                    .as_ref()
                    .map(|v| (v.players[0].map(|p| p.look), v.players[1].map(|p| p.look)))
            };
            seen(h) == Some((Some(hers), Some(his))) && seen(f) == Some((Some(hers), Some(his)))
        });
        let theirs = friend.view.as_ref().unwrap();
        assert_eq!(Difficulty::from_index(theirs.difficulty), Difficulty::Noob);
        assert_eq!(theirs.monsters.len(), 3, "he really is there three times");
    }

    #[test]
    fn a_saved_checkpoint_is_carried_on_and_new_game_starts_over() {
        let mut game = Horror::new();
        assert!(!game.items(Screen::Title).contains(&menu::Item::NewGame));
        game.profile.set_checkpoint(4);
        assert!(game.items(Screen::Title).contains(&menu::Item::NewGame));
        game.play_solo();
        game.step(&Input::default(), DT_HINT);
        assert_eq!(game.view.as_ref().unwrap().level, 4);

        // New game on the title screen asks twice, then throws the checkpoint away.
        game.leave();
        press(&mut game, KeyCode::ArrowDown);
        press(&mut game, KeyCode::Enter);
        assert_eq!(game.profile.checkpoint, 4, "one press only asks");
        assert_eq!(game.menu.map(|m| m.screen), Some(Screen::Title));
        press(&mut game, KeyCode::Enter);
        game.step(&Input::default(), DT_HINT);
        assert_eq!(game.profile.checkpoint, 1);
        assert_eq!(game.view.as_ref().unwrap().level, 1);
        assert!(!game.items(Screen::Title).contains(&menu::Item::NewGame));
    }

    #[test]
    fn a_host_can_start_a_coop_game_from_any_level_up_to_their_solo_best() {
        let mut game = Horror::new();
        game.profile.set_checkpoint(4);
        game.host(true);
        let level = |g: &Horror| match &g.session {
            Session::Host { sim, .. } => sim.number,
            _ => panic!(),
        };
        assert_eq!(level(&game), 4, "it starts at the checkpoint unless you say otherwise");
        game.menu = Some(Menu::new(Screen::Lobby));
        press(&mut game, KeyCode::ArrowLeft);
        assert_eq!(level(&game), 3);
        press(&mut game, KeyCode::ArrowLeft);
        press(&mut game, KeyCode::ArrowLeft);
        assert_eq!(level(&game), 1);
        press(&mut game, KeyCode::ArrowLeft);
        assert_eq!(level(&game), 4, "it wraps, and never goes past the solo best");
        press(&mut game, KeyCode::ArrowRight);
        assert_eq!(level(&game), 1);
        press(&mut game, KeyCode::ArrowRight);
        press(&mut game, KeyCode::ArrowRight);
        assert_eq!(level(&game), 3);

        // However far a coop game gets, solo keeps its own checkpoint and best.
        if let Session::Host { sim, .. } = &mut game.session {
            sim.start_at(7);
        }
        game.step(&Input::default(), DT_HINT);
        assert_eq!((game.profile.checkpoint, game.profile.best), (4, 4));
    }

    #[test]
    fn the_solo_best_survives_beating_the_game_so_coop_can_start_anywhere() {
        let mut game = Horror::new();
        game.profile.set_checkpoint(4);
        game.profile.finish_game();
        assert_eq!((game.profile.checkpoint, game.profile.best), (1, LEVELS));
        // Solo starts over from level 1 but the best stays.
        game.play_solo();
        game.step(&Input::default(), DT_HINT);
        assert_eq!(game.view.as_ref().unwrap().level, 1);
        assert_eq!(game.profile.best, LEVELS);
        // Coop can start on any level, from the one where the solo game is.
        game.leave();
        game.host(true);
        let level = |g: &Horror| match &g.session {
            Session::Host { sim, .. } => sim.number,
            _ => panic!(),
        };
        assert_eq!(level(&game), 1);
        game.menu = Some(Menu::new(Screen::Lobby));
        press(&mut game, KeyCode::ArrowLeft);
        assert_eq!(level(&game), LEVELS);
    }

    impl Horror {
        fn host_code_ready(&self) -> bool {
            matches!(&self.session, Session::Host { code, .. } if code.len() == net::CODE_LENGTH)
        }
    }
}
