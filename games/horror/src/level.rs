//! Level layouts: the ten built-in maps (three in code, seven in the `levels` folder), custom maps made in the editor (and their text
//! format), checks that a map can be won, and random key placement.

use renderscythe::*;

/// The body size of players and monsters, which every placement check is made against.
const BODY: f32 = crate::monster::SIZE;

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub size: Vec2,
    /// Solid walls, not counting the outer border or the door.
    pub walls: Vec<Rect>,
    pub start: Vec2,
    pub monsters: Vec<Vec2>,
    pub keys: Vec<Vec2>,
    pub batteries: Vec<Vec2>,
    /// Fills a gap in the right-hand border. Needs every key to pass.
    pub door: Option<Rect>,
    /// Keys are put somewhere new at the start of every run. `keys` then only says how many.
    pub random_keys: bool,
}

pub const BORDER: f32 = 20.0;
/// How many built-in levels there are. Clearing the last one wins the game.
pub const LEVELS: u8 = 10;

impl Level {
    pub fn one() -> Self {
        Level {
            size: vec2(1920.0, 1080.0),
            walls: vec![
                Rect::new(280.0, 140.0, 60.0, 60.0),
                Rect::new(480.0, 320.0, 140.0, 30.0),
                Rect::new(660.0, 100.0, 30.0, 140.0),
                Rect::new(20.0, 600.0, 400.0, 30.0),
                Rect::new(500.0, 600.0, 30.0, 300.0),
                Rect::new(250.0, 800.0, 100.0, 100.0),
                Rect::new(900.0, 20.0, 30.0, 380.0),
                Rect::new(800.0, 520.0, 300.0, 30.0),
                Rect::new(700.0, 760.0, 60.0, 180.0),
                Rect::new(1000.0, 850.0, 340.0, 30.0),
                Rect::new(1100.0, 180.0, 200.0, 60.0),
                Rect::new(1450.0, 20.0, 30.0, 300.0),
                Rect::new(1300.0, 450.0, 60.0, 220.0),
                Rect::new(1600.0, 350.0, 300.0, 30.0),
                Rect::new(1600.0, 700.0, 300.0, 30.0),
                Rect::new(1520.0, 860.0, 30.0, 200.0),
            ],
            start: vec2(140.0, 270.0),
            monsters: vec![vec2(1750.0, 950.0)],
            keys: vec![vec2(120.0, 950.0), vec2(1180.0, 100.0), vec2(1820.0, 980.0)],
            batteries: vec![
                vec2(80.0, 80.0),
                vec2(410.0, 70.0),
                vec2(120.0, 530.0),
                vec2(600.0, 980.0),
                vec2(1000.0, 460.0),
                vec2(1200.0, 960.0),
                vec2(1550.0, 80.0),
                vec2(1750.0, 440.0),
            ],
            door: Some(Rect::new(1900.0, 500.0, BORDER, 90.0)),
            random_keys: true,
        }
    }

    /// Staggered corridors, two of him.
    pub fn two() -> Self {
        Level {
            size: vec2(1920.0, 1080.0),
            walls: vec![
                Rect::new(400.0, 20.0, 30.0, 300.0),
                Rect::new(400.0, 460.0, 30.0, 360.0),
                Rect::new(800.0, 260.0, 30.0, 360.0),
                Rect::new(800.0, 760.0, 30.0, 300.0),
                Rect::new(1200.0, 20.0, 30.0, 360.0),
                Rect::new(1200.0, 520.0, 30.0, 360.0),
                Rect::new(1550.0, 200.0, 30.0, 300.0),
                Rect::new(1550.0, 640.0, 30.0, 300.0),
                Rect::new(150.0, 300.0, 150.0, 30.0),
                Rect::new(100.0, 700.0, 200.0, 30.0),
                Rect::new(550.0, 200.0, 150.0, 30.0),
                Rect::new(550.0, 820.0, 150.0, 30.0),
                Rect::new(950.0, 450.0, 140.0, 30.0),
                Rect::new(950.0, 850.0, 150.0, 30.0),
                Rect::new(1350.0, 250.0, 100.0, 30.0),
                Rect::new(1350.0, 750.0, 100.0, 30.0),
                Rect::new(1700.0, 350.0, 100.0, 30.0),
                Rect::new(1700.0, 700.0, 100.0, 30.0),
            ],
            start: vec2(100.0, 100.0),
            monsters: vec![vec2(1750.0, 950.0)],
            keys: vec![
                vec2(600.0, 1000.0),
                vec2(1000.0, 100.0),
                vec2(1750.0, 120.0),
            ],
            batteries: vec![
                vec2(250.0, 500.0),
                vec2(120.0, 950.0),
                vec2(620.0, 500.0),
                vec2(1000.0, 650.0),
                vec2(1400.0, 100.0),
                vec2(1400.0, 960.0),
                vec2(1800.0, 900.0),
            ],
            door: Some(Rect::new(1900.0, 500.0, BORDER, 90.0)),
            random_keys: true,
        }
    }

    /// A wide hall of broken walls, three of him.
    pub fn three() -> Self {
        // Bars that alternate between lying flat and standing up.
        let walls = (0..7)
            .flat_map(|i| (0..4).map(move |j| (i, j)))
            .map(|(i, j)| {
                let centre = vec2(250.0 + 300.0 * i as f32, 170.0 + 300.0 * j as f32);
                let size = if (i + j) % 2 == 0 {
                    vec2(160.0, 40.0)
                } else {
                    vec2(40.0, 160.0)
                };
                Rect {
                    pos: centre - size / 2.0,
                    size,
                }
            })
            .collect();
        Level {
            size: vec2(2400.0, 1350.0),
            walls,
            start: vec2(100.0, 100.0),
            monsters: vec![vec2(2200.0, 1200.0), vec2(2200.0, 200.0)],
            keys: vec![
                vec2(2300.0, 100.0),
                vec2(100.0, 1250.0),
                vec2(2300.0, 1250.0),
            ],
            batteries: vec![
                vec2(400.0, 320.0),
                vec2(1000.0, 320.0),
                vec2(1600.0, 320.0),
                vec2(400.0, 920.0),
                vec2(1000.0, 920.0),
                vec2(1600.0, 920.0),
                vec2(2200.0, 620.0),
                vec2(700.0, 620.0),
                vec2(1300.0, 1250.0),
            ],
            door: Some(Rect::new(2380.0, 630.0, BORDER, 90.0)),
            random_keys: true,
        }
    }

    pub fn number(n: u8) -> Option<Self> {
        match n {
            1 => Some(Self::one()),
            2 => Some(Self::two()),
            3 => Some(Self::three()),
            // The rest are in the same text format the editor saves.
            4 => Self::from_text(include_str!("../levels/level04.txt")),
            5 => Self::from_text(include_str!("../levels/level05.txt")),
            6 => Self::from_text(include_str!("../levels/level06.txt")),
            7 => Self::from_text(include_str!("../levels/level07.txt")),
            8 => Self::from_text(include_str!("../levels/level08.txt")),
            9 => Self::from_text(include_str!("../levels/level09.txt")),
            10 => Self::from_text(include_str!("../levels/level10.txt")),
            _ => None,
        }
    }

    /// Everything solid: the border, the inner walls and the door.
    pub fn world(&self) -> World {
        let (w, h, b) = (self.size.x, self.size.y, BORDER);
        let mut walls = vec![
            Rect::new(0.0, 0.0, w, b),
            Rect::new(0.0, h - b, w, b),
            Rect::new(0.0, b, b, h - 2.0 * b),
        ];
        match self.door {
            Some(door) => {
                let below = door.pos.y + door.size.y;
                walls.push(Rect::new(w - b, b, b, door.pos.y - b));
                walls.push(door);
                walls.push(Rect::new(w - b, below, b, h - b - below));
            }
            None => walls.push(Rect::new(w - b, b, b, h - 2.0 * b)),
        }
        walls.extend(&self.walls);
        World { walls }
    }
}

// ---------------------------------------------------------------------------------------
// Custom levels
// ---------------------------------------------------------------------------------------

/// Map sizes the editor offers, smallest first. Anything in between is fine in a file.
pub const SIZES: [Vec2; 4] =
    [vec2(960.0, 540.0), vec2(1440.0, 810.0), vec2(1920.0, 1080.0), vec2(2400.0, 1350.0)];
pub const MIN_SIZE: Vec2 = vec2(960.0, 540.0);
pub const MAX_SIZE: Vec2 = vec2(3200.0, 1800.0);
/// The most of each thing, so a broken file (or a friend's host) cannot make the game crawl.
pub const MAX_WALLS: usize = 400;
pub const MAX_KEYS: usize = 12;
pub const MAX_BATTERIES: usize = 40;
pub const MAX_MONSTERS: usize = 8;
pub const MIN_WALL: f32 = 10.0;
pub const DOOR_HEIGHT: f32 = 90.0;
/// A level file is a few kilobytes. Refuse anything silly.
const MAX_TEXT: usize = 256 * 1024;
/// The path-finding grid, and the size of one square of it.
const CELL: f32 = 20.0;

/// A small random number generator, so placements can be repeated from a seed.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B | 1);
        for _ in 0..4 {
            rng.next();
        }
        rng
    }

    /// From 0 to 1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = ((self.next() * (i + 1) as f32) as usize).min(i);
            items.swap(i, j);
        }
    }
}

/// How strictly to place keys, loosest last: how far from the start, from each other, from
/// the monsters and from the door, and how much room each key's own square needs. Small or
/// cramped maps fall back to the looser rows, so a key is always somewhere sensible.
const TIERS: [[f32; 5]; 5] = [
    [300.0, 350.0, 250.0, 100.0, 28.0],
    [200.0, 220.0, 180.0, 70.0, 28.0],
    [120.0, 120.0, 100.0, 50.0, 22.0],
    [60.0, 70.0, 50.0, 40.0, 18.0],
    [0.0, 40.0, 0.0, 30.0, 18.0],
];
/// Keys never sit on top of a battery.
const KEY_BATTERY_GAP: f32 = 30.0;

/// Which squares of the map a player can walk to from the start.
pub struct Reach {
    cols: i32,
    rows: i32,
    seen: Vec<bool>,
}

impl Reach {
    fn in_range(&self, (x, y): (i32, i32)) -> bool {
        x >= 0 && y >= 0 && x < self.cols && y < self.rows
    }

    fn index(&self, (x, y): (i32, i32)) -> usize {
        (y * self.cols + x) as usize
    }

    fn centre((x, y): (i32, i32)) -> Vec2 {
        vec2(x as f32 + 0.5, y as f32 + 0.5) * CELL
    }

    /// The middle of every square that can be walked to.
    pub fn cells(&self) -> impl Iterator<Item = Vec2> + '_ {
        (0..self.rows)
            .flat_map(|y| (0..self.cols).map(move |x| (x, y)))
            .filter(|&c| self.seen[self.index(c)])
            .map(Self::centre)
    }

    /// Can a body stand at `p` and also walk there from the start?
    pub fn contains(&self, world: &World, p: Vec2) -> bool {
        if !world.fits(p, BODY) {
            return false;
        }
        let (cx, cy) = ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32);
        (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (cx + dx, cy + dy))).any(|c| {
            self.in_range(c) && self.seen[self.index(c)] && Self::centre(c).distance(p) <= 16.0
        })
    }
}

/// Something that makes a map worse. A fatal one makes it impossible to play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Problem {
    pub fatal: bool,
    pub text: &'static str,
}

impl Level {
    /// What a new map in the editor starts as.
    pub fn blank() -> Self {
        let size = vec2(1920.0, 1080.0);
        Level {
            size,
            walls: Vec::new(),
            start: vec2(100.0, 540.0),
            monsters: vec![vec2(1700.0, 200.0)],
            keys: vec![vec2(900.0, 300.0), vec2(900.0, 800.0), vec2(1500.0, 600.0)],
            batteries: vec![vec2(500.0, 540.0)],
            door: Some(Self::door_at(size, 495.0)),
            random_keys: false,
        }
    }

    /// The door always sits in the right-hand border. `top` is where its upper edge is.
    fn door_at(size: Vec2, top: f32) -> Rect {
        let top = top.clamp(BORDER, (size.y - BORDER - DOOR_HEIGHT).max(BORDER));
        Rect::new(size.x - BORDER, top, BORDER, DOOR_HEIGHT)
    }

    /// Put the door's middle at height `y`.
    pub fn set_door(&mut self, y: f32) {
        self.door = Some(Self::door_at(self.size, y - DOOR_HEIGHT / 2.0));
    }

    /// Where a player appears: the others stand next to the first.
    pub fn spawn(&self, slot: usize) -> Vec2 {
        self.start + vec2((slot / 2) as f32, (slot % 2) as f32) * 30.0
    }

    /// Where to stand to touch the door.
    pub fn door_spot(&self) -> Option<Vec2> {
        self.door.map(|d| d.pos + vec2(-BODY, d.size.y / 2.0))
    }

    /// Change the size of the map. Whatever no longer fits is dropped.
    pub fn resize(&mut self, size: Vec2) {
        self.size = size;
        self.sanitize();
    }

    /// Make a map that came from anywhere safe: sizes in range, every wall inside the border,
    /// every item inside the walls, the door in the right place, and not too many of anything.
    pub fn sanitize(&mut self) {
        let finite = |v: Vec2| v.is_finite();
        if !finite(self.size) {
            self.size = Level::blank().size;
        }
        self.size = self.size.clamp(MIN_SIZE, MAX_SIZE).round();
        let inner = Rect {
            pos: Vec2::splat(BORDER),
            size: self.size - Vec2::splat(2.0 * BORDER),
        };
        let (low, high) = (inner.pos, inner.pos + inner.size);
        let inside = |p: Vec2| finite(p) && p.cmpge(low).all() && p.cmple(high).all();

        self.walls = std::mem::take(&mut self.walls)
            .into_iter()
            .filter(|w| finite(w.pos) && finite(w.size))
            .filter_map(|w| {
                let (a, b) = (w.pos.max(low), (w.pos + w.size).min(high));
                let size = b - a;
                (size.x >= MIN_WALL && size.y >= MIN_WALL).then_some(Rect { pos: a, size })
            })
            .take(MAX_WALLS)
            .collect();
        self.monsters.retain(|&p| inside(p));
        self.monsters.truncate(MAX_MONSTERS);
        self.keys.retain(|&p| inside(p));
        self.keys.truncate(MAX_KEYS);
        self.batteries.retain(|&p| inside(p));
        self.batteries.truncate(MAX_BATTERIES);
        self.start = if finite(self.start) {
            self.start.clamp(low + Vec2::splat(BODY), high - Vec2::splat(BODY))
        } else {
            vec2(100.0, self.size.y / 2.0)
        };
        if let Some(door) = self.door {
            self.door = Some(Self::door_at(self.size, if door.pos.y.is_finite() { door.pos.y } else { 0.0 }));
        }
    }

    /// The map as text, one thing per line. Safe to edit by hand.
    pub fn to_text(&self) -> String {
        let mut text = String::from("horror-level 1\n");
        let mut line = |s: String| {
            text.push_str(&s);
            text.push('\n');
        };
        line(format!("size {} {}", self.size.x, self.size.y));
        line(format!("random_keys {}", u8::from(self.random_keys)));
        line(format!("start {} {}", self.start.x, self.start.y));
        if let Some(door) = self.door {
            line(format!("door {}", door.pos.y));
        }
        for p in &self.monsters {
            line(format!("monster {} {}", p.x, p.y));
        }
        for p in &self.keys {
            line(format!("key {} {}", p.x, p.y));
        }
        for p in &self.batteries {
            line(format!("battery {} {}", p.x, p.y));
        }
        for w in &self.walls {
            line(format!("wall {} {} {} {}", w.pos.x, w.pos.y, w.size.x, w.size.y));
        }
        text
    }

    /// The other way. Lines it does not understand are skipped. `None` if this is not a map.
    pub fn from_text(text: &str) -> Option<Self> {
        if text.len() > MAX_TEXT {
            return None;
        }
        let mut lines = text.lines();
        if !lines.next()?.trim().starts_with("horror-level") {
            return None;
        }
        let blank = Level::blank();
        let mut level = Level {
            walls: Vec::new(),
            monsters: Vec::new(),
            keys: Vec::new(),
            batteries: Vec::new(),
            door: None,
            ..blank
        };
        for line in lines {
            let mut words = line.split_whitespace();
            let Some(name) = words.next() else { continue };
            let numbers: Vec<f32> =
                words.map_while(|w| w.parse::<f32>().ok().filter(|n| n.is_finite())).collect();
            let point = || (numbers.len() == 2).then(|| vec2(numbers[0], numbers[1]));
            match name {
                "size" => level.size = point().unwrap_or(level.size),
                "random_keys" => level.random_keys = numbers.first().is_some_and(|&n| n != 0.0),
                "start" => level.start = point().unwrap_or(level.start),
                "door" if numbers.len() == 1 => level.door = Some(Self::door_at(level.size, numbers[0])),
                "monster" => level.monsters.extend(point()),
                "key" => level.keys.extend(point()),
                "battery" => level.batteries.extend(point()),
                "wall" if numbers.len() == 4 => {
                    level.walls.push(Rect::new(numbers[0], numbers[1], numbers[2], numbers[3]));
                }
                _ => {}
            }
        }
        level.sanitize();
        Some(level)
    }

    /// Which squares can be walked to from the start.
    pub fn reach(&self, world: &World) -> Reach {
        let (cols, rows) = ((self.size.x / CELL).ceil() as i32, (self.size.y / CELL).ceil() as i32);
        let mut reach = Reach { cols, rows, seen: vec![false; (cols * rows).max(0) as usize] };
        let (sx, sy) = ((self.start.x / CELL).floor() as i32, (self.start.y / CELL).floor() as i32);
        let first = (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (sx + dx, sy + dy)))
            .find(|&c| reach.in_range(c) && world.fits(Reach::centre(c), BODY));
        let Some(first) = first else { return reach };
        let first_index = reach.index(first);
        reach.seen[first_index] = true;
        let mut queue = std::collections::VecDeque::from([first]);
        while let Some(here) = queue.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (here.0 + dx, here.1 + dy);
                if reach.in_range(next) && !reach.seen[reach.index(next)] && world.fits(Reach::centre(next), BODY) {
                    let next_index = reach.index(next);
                    reach.seen[next_index] = true;
                    queue.push_back(next);
                }
            }
        }
        reach
    }

    /// New places for `count` keys: inside the border, clear of the walls, not on top of each
    /// other or anything else, and somewhere a player can actually walk to. `None` if the map
    /// has no room for them.
    pub fn place_keys(&self, world: &World, reach: &Reach, count: usize, seed: u32) -> Option<Vec<Vec2>> {
        let mut rng = Rng::new(seed);
        let door = self.door_spot();
        for [from_start, between, from_monsters, from_door, clearance] in TIERS {
            let half = clearance / 2.0;
            let (low, high) = (Vec2::splat(BORDER + half), self.size - Vec2::splat(BORDER + half));
            let mut pool: Vec<Vec2> = reach
                .cells()
                .map(|c| c + vec2(rng.next() - 0.5, rng.next() - 0.5) * 16.0)
                .filter(|p| {
                    p.cmpge(low).all()
                        && p.cmple(high).all()
                        && world.fits(*p, clearance)
                        && p.distance(self.start) >= from_start
                        && self.monsters.iter().all(|m| p.distance(*m) >= from_monsters)
                        && self.batteries.iter().all(|b| p.distance(*b) >= KEY_BATTERY_GAP)
                        && door.is_none_or(|d| p.distance(d) >= from_door)
                })
                .collect();
            rng.shuffle(&mut pool);
            let mut picked: Vec<Vec2> = Vec::new();
            for p in pool {
                if picked.len() == count {
                    break;
                }
                if picked.iter().all(|k| k.distance(p) >= between) {
                    picked.push(p);
                }
            }
            if picked.len() == count {
                return Some(picked);
            }
        }
        None
    }

    /// Move every key somewhere new. If there is nowhere, they stay where they were.
    pub fn randomize_keys(&mut self, seed: u32) {
        let world = self.world();
        let reach = self.reach(&world);
        if let Some(keys) = self.place_keys(&world, &reach, self.keys.len(), seed) {
            self.keys = keys;
        }
    }

    /// Everything wrong with the map, worst first.
    pub fn problems(&self) -> Vec<Problem> {
        let mut found = Vec::new();
        let mut add = |fatal, text| found.push(Problem { fatal, text });
        let world = self.world();
        if !(0..crate::sim::MAX_PLAYERS).all(|slot| world.fits(self.spawn(slot), BODY)) {
            add(true, "START IS BLOCKED");
            return found;
        }
        let reach = self.reach(&world);
        match self.door_spot() {
            None => add(true, "THERE IS NO DOOR"),
            Some(spot) if !reach.contains(&world, spot) => add(true, "THE DOOR CANNOT BE REACHED"),
            Some(_) => {}
        }
        if self.random_keys {
            if self.place_keys(&world, &reach, self.keys.len(), 1).is_none() {
                add(true, "NOT ENOUGH ROOM FOR THE KEYS");
            }
        } else if self.keys.iter().any(|&k| !reach.contains(&world, k)) {
            add(true, "A KEY CANNOT BE REACHED");
        }
        if self.batteries.iter().any(|&b| !reach.contains(&world, b)) {
            add(false, "A BATTERY CANNOT BE REACHED");
        }
        if self.monsters.iter().any(|&m| !world.fits(m, BODY)) {
            add(false, "A MONSTER IS STUCK IN A WALL");
        }
        if self.monsters.iter().any(|m| m.distance(self.start) < 300.0) {
            add(false, "A MONSTER STARTS CLOSE TO YOU");
        }
        if self.monsters.is_empty() {
            add(false, "THERE ARE NO MONSTERS");
        }
        found.sort_by_key(|p| !p.fatal);
        found
    }

    /// The first thing that stops the map being played, if anything does.
    pub fn fatal_problem(&self) -> Option<&'static str> {
        self.problems().into_iter().find(|p| p.fatal).map(|p| p.text)
    }
}

impl Level {
    /// Where `count` more of him could start, for the harder difficulties: somewhere he can
    /// walk, far from where you start, from the keys and from each other. Fewer if the map
    /// has no room, and none at all if the map was made without him.
    pub fn extra_monster_spots(&self, world: &World, reach: &Reach, count: usize, seed: u32) -> Vec<Vec2> {
        let mut found: Vec<Vec2> = Vec::new();
        if self.monsters.is_empty() || count == 0 {
            return found;
        }
        let mut rng = Rng::new(seed);
        // How far from the start, and from everything else, loosest last.
        for (from_start, from_others) in [(700.0, 300.0), (500.0, 220.0), (300.0, 150.0), (200.0, 80.0)] {
            let mut pool: Vec<Vec2> = reach
                .cells()
                .filter(|p| {
                    world.fits(*p, BODY)
                        && p.distance(self.start) >= from_start
                        && self.keys.iter().all(|k| p.distance(*k) >= from_others)
                })
                .collect();
            rng.shuffle(&mut pool);
            for p in pool {
                if found.len() == count {
                    break;
                }
                let others = self.monsters.iter().chain(&found);
                if others.into_iter().all(|m| m.distance(p) >= from_others) {
                    found.push(p);
                }
            }
            if found.len() == count {
                break;
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The squares a key and a battery are drawn in.
    fn key_box(k: Vec2) -> Rect {
        Rect::new(k.x - 4.0, k.y - 9.0, 8.0, 19.0)
    }

    fn battery_box(b: Vec2) -> Rect {
        Rect::new(b.x - 5.0, b.y - 10.0, 10.0, 17.0)
    }

    /// Every rule for where a key may be.
    fn assert_keys_valid(level: &Level, what: &str) {
        let world = level.world();
        let reach = level.reach(&world);
        let (low, high) = (Vec2::splat(BORDER), level.size - Vec2::splat(BORDER));
        for (i, &k) in level.keys.iter().enumerate() {
            assert!(k.cmpge(low).all() && k.cmple(high).all(), "{what}: key {i} is out of bounds at {k:?}");
            assert!(world.fits(k, BODY), "{what}: key {i} at {k:?} is in a wall");
            assert!(
                world.walls.iter().all(|w| !w.overlaps(&key_box(k))),
                "{what}: key {i} at {k:?} is drawn over a wall"
            );
            assert!(reach.contains(&world, k), "{what}: key {i} at {k:?} cannot be reached");
            assert!(
                level.batteries.iter().all(|&b| !battery_box(b).overlaps(&key_box(k))),
                "{what}: key {i} is on a battery"
            );
            for (j, &other) in level.keys.iter().enumerate().skip(i + 1) {
                assert!(k.distance(other) >= 40.0, "{what}: keys {i} and {j} are on top of each other");
            }
        }
    }

    #[test]
    fn the_levels_make_sense_before_any_randomizing() {
        for n in 1..=3 {
            let level = Level::number(n).unwrap();
            assert!(level.random_keys);
            assert_eq!(level.problems(), [], "level {n}");
        }
    }

    #[test]
    fn preset_keys_are_random_every_time_but_never_out_of_bounds_or_overlapping() {
        for n in 1..=3 {
            let original = Level::number(n).unwrap();
            let mut first_keys = Vec::new();
            for seed in 0..60 {
                let mut level = original.clone();
                level.randomize_keys(seed * 7919 + 13);
                assert_eq!(level.keys.len(), 3, "level {n}");
                assert_keys_valid(&level, &format!("level {n} seed {seed}"));
                first_keys.push(level.keys[0]);
            }
            // They really move: nearly every run is different.
            first_keys.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
            first_keys.dedup();
            assert!(first_keys.len() > 50, "level {n}: only {} different places", first_keys.len());
        }
    }

    #[test]
    fn keys_are_never_placed_in_sealed_off_rooms() {
        let mut level = Level::blank();
        level.random_keys = true;
        // A closed box in the middle, big enough to hold plenty of keys.
        level.walls = vec![
            Rect::new(800.0, 400.0, 200.0, 20.0),
            Rect::new(800.0, 580.0, 200.0, 20.0),
            Rect::new(800.0, 400.0, 20.0, 200.0),
            Rect::new(980.0, 400.0, 20.0, 200.0),
        ];
        let sealed = Rect::new(800.0, 400.0, 200.0, 200.0);
        for seed in 0..200 {
            let mut l = level.clone();
            l.randomize_keys(seed);
            assert_keys_valid(&l, &format!("sealed seed {seed}"));
            assert!(l.keys.iter().all(|&k| !sealed.overlaps(&key_box(k))), "seed {seed}: a key is in the box");
        }
        // And a key put in the box by hand is called out, unless keys are random anyway.
        level.random_keys = false;
        level.keys[0] = vec2(900.0, 500.0);
        assert_eq!(level.fatal_problem(), Some("A KEY CANNOT BE REACHED"));
        level.random_keys = true;
        assert_eq!(level.fatal_problem(), None);
    }

    #[test]
    fn cramped_maps_still_get_valid_keys_and_impossible_ones_say_so() {
        let mut level = Level::blank();
        level.resize(vec2(960.0, 540.0));
        level.random_keys = true;
        level.walls = vec![Rect::new(200.0, 20.0, 30.0, 380.0), Rect::new(400.0, 140.0, 30.0, 380.0), Rect::new(600.0, 20.0, 30.0, 380.0)];
        level.keys = vec![vec2(300.0, 300.0); 6];
        level.monsters = vec![vec2(800.0, 300.0)];
        for seed in 0..40 {
            let mut l = level.clone();
            l.randomize_keys(seed);
            assert_keys_valid(&l, &format!("cramped seed {seed}"));
        }
        let world = level.world();
        let reach = level.reach(&world);
        assert!(level.place_keys(&world, &reach, 500, 1).is_none());
        let mut crowded = level.clone();
        crowded.keys = vec![vec2(300.0, 300.0); MAX_KEYS];
        crowded.walls = vec![Rect::new(150.0, 20.0, 790.0, 500.0)];
        crowded.start = vec2(60.0, 270.0);
        assert!(crowded.place_keys(&crowded.world(), &crowded.reach(&crowded.world()), 500, 1).is_none());
    }

    #[test]
    fn all_ten_built_in_levels_can_be_won() {
        for number in 1..=LEVELS {
            let level = Level::number(number).unwrap_or_else(|| panic!("level {number} is missing"));
            assert!(level.random_keys, "level {number}");
            assert_eq!(level.problems(), [], "level {number}");
            assert!(level.monsters.iter().all(|m| m.distance(level.start) > 700.0), "level {number}");
            assert!(level.monsters.len() <= MAX_MONSTERS, "level {number}");
            assert!(level.keys.len() <= MAX_KEYS, "level {number}");
        }
        assert!(Level::number(LEVELS + 1).is_none());
        assert!(Level::number(0).is_none());
    }

    #[test]
    fn levels_survive_being_written_down() {
        for level in [Level::one(), Level::two(), Level::three(), Level::blank()] {
            assert_eq!(Level::from_text(&level.to_text()).as_ref(), Some(&level));
        }
        let mut level = Level::blank();
        level.random_keys = true;
        assert!(Level::from_text(&level.to_text()).unwrap().random_keys);
    }

    #[test]
    fn broken_or_hostile_files_are_tamed() {
        assert_eq!(Level::from_text("hello"), None);
        assert_eq!(Level::from_text(""), None);
        let junk = "horror-level 1\nsize NaN 5\nwall 1 2\nwall inf 0 1 1\nwall 0 0 99999 99999\nwall 50 50 3 3\n\
                    key -50 -50\nkey 100 100\nmonster 1e30 5\nbogus line\ndoor nope\n";
        let level = Level::from_text(junk).unwrap();
        assert_eq!(level.size, Level::blank().size);
        let inner = Rect::new(BORDER, BORDER, level.size.x - 2.0 * BORDER, level.size.y - 2.0 * BORDER);
        assert_eq!(level.walls, [inner]);
        assert_eq!(level.keys, [vec2(100.0, 100.0)]);
        assert!(level.monsters.is_empty());
        assert_eq!(level.door, None);

        let huge = format!("horror-level 1\nsize 99999 99999\n{}", "wall 100 100 20 20\nkey 100 100\n".repeat(5000));
        let level = Level::from_text(&huge).unwrap();
        assert_eq!(level.size, MAX_SIZE);
        assert_eq!((level.walls.len(), level.keys.len()), (MAX_WALLS, MAX_KEYS));
        assert_eq!(Level::from_text(&"x".repeat(MAX_TEXT + 1)), None);
    }

    #[test]
    fn unwinnable_maps_are_caught() {
        assert_eq!(Level::blank().problems().iter().filter(|p| p.fatal).count(), 0);

        let mut no_door = Level::blank();
        no_door.door = None;
        assert_eq!(no_door.fatal_problem(), Some("THERE IS NO DOOR"));

        let mut walled_in = Level::blank();
        walled_in.walls.push(Rect::new(300.0, 20.0, 30.0, 1040.0));
        assert_eq!(walled_in.fatal_problem(), Some("THE DOOR CANNOT BE REACHED"));

        let mut buried = Level::blank();
        buried.walls.push(Rect::new(60.0, 500.0, 100.0, 100.0));
        assert_eq!(buried.fatal_problem(), Some("START IS BLOCKED"));

        // Only a warning: a battery or a monster out of reach does not stop you winning.
        let mut odd = Level::blank();
        odd.walls.push(Rect::new(480.0, 500.0, 40.0, 80.0));
        odd.batteries.push(vec2(500.0, 540.0));
        odd.monsters.clear();
        assert_eq!(odd.fatal_problem(), None);
        assert!(odd.problems().iter().any(|p| p.text.contains("BATTERY")));
        assert!(odd.problems().iter().any(|p| p.text.contains("NO MONSTERS")));
    }
}
