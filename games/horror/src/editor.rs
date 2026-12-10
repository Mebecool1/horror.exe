//! The level editor. The whole map is drawn to fit the screen and edited with the mouse:
//! pick a tool, click or drag on the map, right click to rub something out.
//! Every change is saved at once, so closing the game never loses work.

use crate::custom::Store;
use crate::level::{
    BORDER, Level, MAX_BATTERIES, MAX_KEYS, MAX_MONSTERS, MAX_WALLS, MIN_WALL, Problem, SIZES,
};
use crate::sim::PLAYER;
use crate::{KEY_COLOR, SCREEN, key_shape};
use renderscythe::*;

/// The part of the screen the map is drawn in. Above it are the buttons, below it the status.
const VIEW: Rect = Rect { pos: vec2(10.0, 52.0), size: vec2(940.0, 440.0) };
/// Things snap to this, in map units.
const SNAP: f32 = 10.0;
/// How close a click must be to rub out a key, battery or monster.
const GRAB: f32 = 14.0;
/// The thickness a wall gets when you click, or drag a thin line.
const DEFAULT_WALL: f32 = 30.0;
const UNDO_DEPTH: usize = 100;

const TEXT: Color = [0.7, 0.68, 0.65];
const DIM: Color = [0.4, 0.4, 0.42];
const HIGHLIGHT: Color = [1.0, 0.85, 0.3];
const RED: Color = [0.9, 0.25, 0.2];
const GREEN: Color = [0.35, 0.85, 0.4];
const WALL_COLOR: Color = [0.8, 0.72, 0.64];
const DOOR_COLOR: Color = [0.55, 0.22, 0.08];
/// Keys that will be put somewhere new every run.
const RANDOM_KEY_COLOR: Color = [0.95, 0.6, 0.2];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tool {
    Wall,
    Key,
    Battery,
    Monster,
    Start,
    Door,
    Erase,
}

const TOOLS: [(Tool, &str, KeyCode); 7] = [
    (Tool::Wall, "WALL", KeyCode::Digit1),
    (Tool::Key, "KEY", KeyCode::Digit2),
    (Tool::Battery, "BATTERY", KeyCode::Digit3),
    (Tool::Monster, "MONSTER", KeyCode::Digit4),
    (Tool::Start, "START", KeyCode::Digit5),
    (Tool::Door, "DOOR", KeyCode::Digit6),
    (Tool::Erase, "ERASE", KeyCode::Digit7),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Tool(Tool),
    Undo,
    Test,
    Done,
    RandomKeys,
    Size,
    Clear,
}

/// What the game should do after an update.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    None,
    /// Play the map from the start.
    Test,
    /// Leave the editor.
    Close,
}

pub struct Editor {
    pub id: u32,
    pub level: Level,
    tool: Tool,
    /// Where a wall drag began, in map units.
    drag: Option<Vec2>,
    undo: Vec<Level>,
    problems: Vec<Problem>,
    notice: String,
    mouse: Vec2,
    can_save: bool,
}

/// A wall between two corners. Anything thinner than a wall can be gets the usual thickness.
fn wall_between(a: Vec2, b: Vec2) -> Rect {
    let (low, high) = (a.min(b), a.max(b));
    let mut rect = Rect { pos: low, size: high - low };
    for axis in 0..2 {
        if rect.size[axis] < MIN_WALL {
            rect.size[axis] = DEFAULT_WALL;
            rect.pos[axis] -= DEFAULT_WALL / 2.0;
        }
    }
    rect
}

impl Editor {
    pub fn new(id: u32, level: Level) -> Self {
        let problems = level.problems();
        Editor {
            id,
            level,
            tool: Tool::Wall,
            drag: None,
            undo: Vec::new(),
            problems,
            notice: String::new(),
            mouse: Vec2::ZERO,
            can_save: true,
        }
    }

    // -- where the map is on the screen ------------------------------------------------

    fn scale(&self) -> f32 {
        (VIEW.size.x / self.level.size.x).min(VIEW.size.y / self.level.size.y)
    }

    fn origin(&self) -> Vec2 {
        vec2(VIEW.pos.x + (VIEW.size.x - self.level.size.x * self.scale()) / 2.0, VIEW.pos.y)
    }

    fn to_screen(&self, p: Vec2) -> Vec2 {
        self.origin() + p * self.scale()
    }

    fn to_map(&self, p: Vec2) -> Vec2 {
        (p - self.origin()) / self.scale()
    }

    fn screen_rect(&self, r: Rect) -> Rect {
        Rect { pos: self.to_screen(r.pos), size: r.size * self.scale() }
    }

    fn snapped(&self, screen: Vec2) -> Vec2 {
        ((self.to_map(screen) / SNAP).round() * SNAP).clamp(Vec2::ZERO, self.level.size)
    }

    fn over_map(&self, screen: Vec2) -> bool {
        let p = self.to_map(screen);
        p.cmpge(Vec2::ZERO).all() && p.cmple(self.level.size).all()
    }

    // -- buttons -----------------------------------------------------------------------

    fn buttons(&self) -> Vec<(Rect, Button, String)> {
        let mut buttons = Vec::new();
        let mut x = 10.0;
        for (tool, label, _) in TOOLS {
            buttons.push((Rect::new(x, 4.0, 88.0, 20.0), Button::Tool(tool), label.to_string()));
            x += 92.0;
        }
        for (button, label) in [(Button::Undo, "UNDO"), (Button::Test, "TEST"), (Button::Done, "DONE")] {
            buttons.push((Rect::new(x, 4.0, 60.0, 20.0), button, label.to_string()));
            x += 64.0;
        }
        let random = if self.level.random_keys { "RANDOM KEYS - ON" } else { "RANDOM KEYS - OFF" };
        let size = format!("SIZE {} X {}", self.level.size.x as i32, self.level.size.y as i32);
        buttons.push((Rect::new(10.0, 28.0, 230.0, 20.0), Button::RandomKeys, random.to_string()));
        buttons.push((Rect::new(244.0, 28.0, 190.0, 20.0), Button::Size, size));
        buttons.push((Rect::new(438.0, 28.0, 70.0, 20.0), Button::Clear, "CLEAR".to_string()));
        buttons
    }

    fn button_at(&self, p: Vec2) -> Option<Button> {
        self.buttons().into_iter().find(|(rect, ..)| {
            p.cmpge(rect.pos).all() && p.cmple(rect.pos + rect.size).all()
        }).map(|(_, button, _)| button)
    }

    // -- changing the map --------------------------------------------------------------

    fn push_undo(&mut self) {
        self.undo.push(self.level.clone());
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
    }

    /// After any change: check the map again and write it to disk.
    fn commit(&mut self, store: &Store) {
        self.problems = self.level.problems();
        self.can_save = store.can_save();
        if self.can_save && !store.save(self.id, &self.level) {
            self.notice = "COULD NOT SAVE THE LEVEL".into();
        }
    }

    fn undo(&mut self, store: &Store) {
        match self.undo.pop() {
            Some(previous) => {
                self.level = previous;
                self.notice.clear();
                self.commit(store);
            }
            None => self.notice = "NOTHING TO UNDO".into(),
        }
    }

    /// Run `change` as one undoable step.
    fn edit(&mut self, store: &Store, change: impl FnOnce(&mut Level)) {
        self.push_undo();
        self.notice.clear();
        change(&mut self.level);
        self.commit(store);
    }

    fn place(&mut self, at: Vec2, store: &Store) {
        let world = self.level.world();
        let clear = world.fits(at, PLAYER);
        let (low, high) = (Vec2::splat(BORDER), self.level.size - Vec2::splat(BORDER));
        let inside = at.cmpge(low).all() && at.cmple(high).all();
        if !inside {
            self.notice = "THAT IS OUTSIDE THE WALLS".into();
            return;
        }
        match self.tool {
            Tool::Key => {
                if self.level.keys.len() >= MAX_KEYS {
                    self.notice = "THAT IS ENOUGH KEYS".into();
                } else if !clear && !self.level.random_keys {
                    self.notice = "THAT SPOT IS IN A WALL".into();
                } else {
                    self.edit(store, |l| l.keys.push(at));
                }
            }
            Tool::Battery => {
                if self.level.batteries.len() >= MAX_BATTERIES {
                    self.notice = "THAT IS ENOUGH BATTERIES".into();
                } else if !clear {
                    self.notice = "THAT SPOT IS IN A WALL".into();
                } else {
                    self.edit(store, |l| l.batteries.push(at));
                }
            }
            Tool::Monster => {
                if self.level.monsters.len() >= MAX_MONSTERS {
                    self.notice = "THAT IS ENOUGH MONSTERS".into();
                } else if !clear {
                    self.notice = "THAT SPOT IS IN A WALL".into();
                } else {
                    self.edit(store, |l| l.monsters.push(at));
                }
            }
            Tool::Start => {
                let mut moved = self.level.clone();
                moved.start = at;
                if (0..crate::sim::MAX_PLAYERS).all(|slot| world.fits(moved.spawn(slot), PLAYER)) {
                    self.edit(store, |l| l.start = at);
                } else {
                    self.notice = "FOUR PLAYERS DO NOT FIT THERE".into();
                }
            }
            Tool::Door => self.edit(store, |l| l.set_door(at.y)),
            Tool::Erase => self.erase(at, store),
            Tool::Wall => {}
        }
    }

    fn add_wall(&mut self, from: Vec2, to: Vec2, store: &Store) {
        if self.level.walls.len() >= MAX_WALLS {
            self.notice = "THAT IS ENOUGH WALLS".into();
            return;
        }
        let wall = wall_between(from, to);
        self.edit(store, |l| {
            l.walls.push(wall);
            // Keeps it inside the border.
            l.sanitize();
        });
    }

    /// Rub out whatever is at `at`: a key, battery or monster if one is close, else a wall.
    fn erase(&mut self, at: Vec2, store: &Store) {
        let near = |p: &Vec2| p.distance(at) <= GRAB;
        if let Some(i) = self.level.keys.iter().position(near) {
            self.edit(store, |l| { l.keys.remove(i); });
        } else if let Some(i) = self.level.batteries.iter().position(near) {
            self.edit(store, |l| { l.batteries.remove(i); });
        } else if let Some(i) = self.level.monsters.iter().position(near) {
            self.edit(store, |l| { l.monsters.remove(i); });
        } else if let Some(i) = self.level.walls.iter().rposition(|w| {
            at.cmpge(w.pos).all() && at.cmple(w.pos + w.size).all()
        }) {
            self.edit(store, |l| { l.walls.remove(i); });
        }
    }

    fn test(&mut self) -> Action {
        match self.level.fatal_problem() {
            Some(why) => {
                self.notice = format!("FIX THIS FIRST - {why}");
                Action::None
            }
            None => Action::Test,
        }
    }

    fn press(&mut self, button: Button, store: &Store) -> Action {
        match button {
            Button::Tool(tool) => {
                self.tool = tool;
                self.drag = None;
            }
            Button::Undo => self.undo(store),
            Button::Test => return self.test(),
            Button::Done => return Action::Close,
            Button::RandomKeys => self.edit(store, |l| l.random_keys = !l.random_keys),
            Button::Size => {
                let next = SIZES
                    .iter()
                    .position(|s| *s == self.level.size)
                    .map_or(0, |i| (i + 1) % SIZES.len());
                let before = self.level.walls.len()
                    + self.level.keys.len()
                    + self.level.batteries.len()
                    + self.level.monsters.len();
                self.edit(store, |l| l.resize(SIZES[next]));
                let after = self.level.walls.len()
                    + self.level.keys.len()
                    + self.level.batteries.len()
                    + self.level.monsters.len();
                if after < before {
                    self.notice = "SOME THINGS DID NOT FIT AND WERE REMOVED".into();
                }
            }
            Button::Clear => self.edit(store, |l| {
                l.walls.clear();
                l.keys.clear();
                l.batteries.clear();
                l.monsters.clear();
            }),
        }
        Action::None
    }

    // -- input -------------------------------------------------------------------------

    pub fn update(&mut self, input: &Input, store: &Store) -> Action {
        let left = Binding::Mouse(MouseButton::Left);
        let (pressed, down) = (input.just_pressed(left), input.held(left));
        let control = input.down(KeyCode::ControlLeft) || input.down(KeyCode::ControlRight);
        self.mouse = input.mouse;
        self.can_save = store.can_save();

        if input.pressed(KeyCode::Escape) {
            return Action::Close;
        }
        if control && input.pressed(KeyCode::KeyZ) {
            self.undo(store);
        }
        if !control {
            for (tool, _, key) in TOOLS {
                if input.pressed(key) {
                    self.press(Button::Tool(tool), store);
                }
            }
            if input.pressed(KeyCode::KeyR) {
                self.press(Button::RandomKeys, store);
            }
            if input.pressed(KeyCode::KeyT) {
                return self.test();
            }
        }

        if pressed && let Some(button) = self.button_at(input.mouse) {
            return self.press(button, store);
        }
        let on_map = self.over_map(input.mouse);
        if on_map && input.just_pressed(Binding::Mouse(MouseButton::Right)) {
            let at = self.to_map(input.mouse);
            self.erase(at, store);
        }
        let here = self.snapped(input.mouse);
        if self.tool == Tool::Wall {
            if pressed && on_map {
                self.drag = Some(here);
            }
            if let Some(from) = self.drag
                && !down
            {
                self.drag = None;
                self.add_wall(from, here, store);
            }
        } else if pressed && on_map {
            // Erase works on the exact spot, the rest on the grid.
            let at = if self.tool == Tool::Erase { self.to_map(input.mouse) } else { here };
            self.place(at, store);
        }
        Action::None
    }

    // -- drawing -----------------------------------------------------------------------

    pub fn draw(&self, frame: &mut Frame) {
        let scale = self.scale();
        self.draw_buttons(frame);

        frame.hud_rect(self.screen_rect(Rect { pos: Vec2::ZERO, size: self.level.size }), [0.3, 0.27, 0.24]);
        // A faint grid every hundred units.
        let grid = [0.34, 0.31, 0.28];
        for i in 1..(self.level.size.x / 100.0) as i32 {
            let top = self.to_screen(vec2(i as f32 * 100.0, 0.0));
            frame.hud_rect(Rect { pos: top, size: vec2(1.0, self.level.size.y * scale) }, grid);
        }
        for i in 1..(self.level.size.y / 100.0) as i32 {
            let left = self.to_screen(vec2(0.0, i as f32 * 100.0));
            frame.hud_rect(Rect { pos: left, size: vec2(self.level.size.x * scale, 1.0) }, grid);
        }
        let world = self.level.world();
        for wall in &world.walls {
            frame.hud_rect(self.screen_rect(*wall), WALL_COLOR);
        }
        if let Some(door) = self.level.door {
            frame.hud_rect(self.screen_rect(door), DOOR_COLOR);
        }

        let dot = |frame: &mut Frame, p: Vec2, w: f32, h: f32, color: Color| {
            let c = self.to_screen(p);
            frame.hud_rect(Rect { pos: c - vec2(w, h) / 2.0, size: vec2(w, h) }, color);
        };
        for &p in &self.level.batteries {
            dot(frame, p, 6.0, 9.0, [0.9, 0.75, 0.2]);
        }
        let key_color = if self.level.random_keys { RANDOM_KEY_COLOR } else { KEY_COLOR };
        for &p in &self.level.keys {
            for part in key_shape(self.to_screen(p), 1.0) {
                frame.hud_rect(part, key_color);
            }
        }
        for &p in &self.level.monsters {
            dot(frame, p, 9.0, 9.0, [0.9, 0.08, 0.08]);
        }
        for slot in (0..crate::sim::MAX_PLAYERS).rev() {
            let (size, color) = if slot == 0 { (10.0, [0.9, 0.9, 0.95]) } else { (6.0, [0.4, 0.4, 0.45]) };
            dot(frame, self.level.spawn(slot), size, size, color);
        }

        // What the tool is about to do.
        if self.over_map(self.mouse) {
            let here = self.snapped(self.mouse);
            if let (Tool::Wall, Some(from)) = (self.tool, self.drag) {
                frame.hud_rect(self.screen_rect(wall_between(from, here)), HIGHLIGHT);
            } else if self.tool != Tool::Erase {
                dot(frame, here, 5.0, 5.0, HIGHLIGHT);
            }
        }
        self.draw_status(frame);
    }

    fn draw_buttons(&self, frame: &mut Frame) {
        for (rect, button, label) in self.buttons() {
            let active = match button {
                Button::Tool(tool) => tool == self.tool,
                Button::RandomKeys => self.level.random_keys,
                _ => false,
            };
            frame.hud_rect(rect, if active { [0.3, 0.25, 0.08] } else { [0.12, 0.12, 0.14] });
            let color = if active { HIGHLIGHT } else { TEXT };
            frame.hud_text(&label, rect.pos + rect.size / 2.0, 2.0, color);
        }
    }

    fn draw_status(&self, frame: &mut Frame) {
        let x = SCREEN.x / 2.0;
        let (text, color) = if !self.notice.is_empty() {
            (self.notice.clone(), HIGHLIGHT)
        } else if !self.can_save {
            ("THERE IS NOWHERE TO SAVE - THIS LEVEL WILL BE LOST".into(), RED)
        } else if let Some(problem) = self.problems.first() {
            let more = self.problems.len() - 1;
            let tail = if more > 0 { format!(" - AND {more} MORE") } else { String::new() };
            let text = format!("{}{tail}", problem.text);
            (text, if problem.fatal { RED } else { HIGHLIGHT })
        } else if self.level.random_keys {
            ("LEVEL OK - THE KEYS MOVE EVERY RUN".into(), GREEN)
        } else {
            ("LEVEL OK".into(), GREEN)
        };
        frame.hud_text(&text, vec2(x, 503.0), 2.0, color);
        let hints = "1-7 TOOLS   R RANDOM KEYS   T TEST   CTRL-Z UNDO   RIGHT CLICK ERASES   ESC DONE";
        frame.hud_text(hints, vec2(x, 524.0), 2.0, DIM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(input: &mut Input, at: Vec2, button: MouseButton) {
        input.mouse = at;
        input.set(Binding::Mouse(button), true);
    }

    /// One update with the button pressed, then one released.
    fn tap(editor: &mut Editor, store: &Store, at: Vec2, button: MouseButton) -> Action {
        let mut input = Input::default();
        click(&mut input, at, button);
        let action = editor.update(&input, store);
        let mut input = Input::default();
        input.mouse = at;
        editor.update(&input, store);
        action
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("horror-editor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn walls_are_dragged_items_are_clicked_and_everything_is_saved() {
        let dir = temp("edit");
        let store = Store::at(&dir);
        let mut editor = Editor::new(5, Level::blank());
        let walls = editor.level.walls.len();

        // Drag a wall: press at one corner, then release elsewhere.
        let from = editor.to_screen(vec2(400.0, 200.0));
        let to = editor.to_screen(vec2(430.0, 600.0));
        let mut input = Input::default();
        click(&mut input, from, MouseButton::Left);
        editor.update(&input, &store);
        let mut input = Input::default();
        input.mouse = to;
        editor.update(&input, &store);
        assert_eq!(editor.level.walls.len(), walls + 1);
        let wall = *editor.level.walls.last().unwrap();
        assert_eq!((wall.pos, wall.size), (vec2(400.0, 200.0), vec2(30.0, 400.0)));

        // The tool buttons work, and clicking places a key.
        let keys = editor.level.keys.len();
        let key_button = editor.buttons().into_iter().find(|b| b.1 == Button::Tool(Tool::Key)).unwrap();
        tap(&mut editor, &store, key_button.0.pos + vec2(5.0, 5.0), MouseButton::Left);
        assert_eq!(editor.tool, Tool::Key);
        let at = editor.to_screen(vec2(700.0, 700.0));
        tap(&mut editor, &store, at, MouseButton::Left);
        assert_eq!(editor.level.keys.len(), keys + 1);
        // Not inside a wall.
        let at = editor.to_screen(vec2(415.0, 400.0));
        tap(&mut editor, &store, at, MouseButton::Left);
        assert_eq!(editor.level.keys.len(), keys + 1);

        // Right click rubs out, and undo brings it back.
        let at = editor.to_screen(vec2(415.0, 400.0));
        tap(&mut editor, &store, at, MouseButton::Right);
        assert_eq!(editor.level.walls.len(), walls);
        let mut ctrl_z = Input::default();
        ctrl_z.set(Binding::Key(KeyCode::ControlLeft), true);
        ctrl_z.set(Binding::Key(KeyCode::KeyZ), true);
        editor.update(&ctrl_z, &store);
        assert_eq!(editor.level.walls.len(), walls + 1);

        // Random keys can be switched on by button or key.
        let mut r = Input::default();
        r.set(Binding::Key(KeyCode::KeyR), true);
        editor.update(&r, &store);
        assert!(editor.level.random_keys);

        // It was all written down as it happened.
        let saved = Store::at(&dir).list();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].1, editor.level);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_map_that_cannot_be_won_cannot_be_tested() {
        let store = Store::default();
        let mut editor = Editor::new(1, Level::blank());
        assert_eq!(editor.test(), Action::Test);
        // Wall off the door.
        let door = editor.level.door.unwrap();
        editor.level.walls.push(Rect::new(door.pos.x - 60.0, door.pos.y - 100.0, 60.0, 300.0));
        editor.commit(&store);
        assert_eq!(editor.test(), Action::None);
        assert!(editor.notice.contains("DOOR"));
    }

    #[test]
    fn changing_size_drops_what_no_longer_fits() {
        let store = Store::default();
        let mut editor = Editor::new(1, Level::blank());
        editor.level.keys.push(vec2(1800.0, 900.0));
        editor.press(Button::Size, &store);
        assert_eq!(editor.level.size, SIZES[3]);
        editor.press(Button::Size, &store);
        assert_eq!(editor.level.size, SIZES[0]);
        assert!(editor.notice.contains("REMOVED"));
        assert!(editor.level.keys.iter().all(|k| k.x < 960.0));
        assert!(editor.level.door.unwrap().pos.x == 940.0);
    }
}
