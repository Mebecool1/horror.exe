//! Title, join, lobby, pause and controls screens. Keyboard or gamepad.

use crate::binds::{ACTIONS, Binds};
use crate::editor::{Action as EditorAction, Editor};
use crate::level::Level;
use crate::net::{self, CODE_LENGTH};
use crate::profile::Purchase;
use crate::skins::{MONSTER_SKINS, PLAYER_SKINS, SkinChoices, TEXTURES, Unlock, draw_patterned_square, rgb_to_color};
use crate::{Horror, SCREEN, Session};
use renderscythe::*;

/// Rows after the actions on the controls screen: reset and back.
const RESET: usize = ACTIONS.len();
const BACK: usize = RESET + 1;
const RED: Color = [0.8, 0.1, 0.1];
const TEXT: Color = [0.82, 0.79, 0.74];
const DIM: Color = [0.48, 0.47, 0.48];
const HIGHLIGHT: Color = [1.0, 0.78, 0.38];
const GREEN: Color = [0.35, 0.85, 0.4];

fn menu_text(frame: &mut Frame, text: &str, centre: Vec2, scale: f32, color: Color) {
    frame.hud_text(text, centre + vec2(1.0, 2.0), scale, [0.008, 0.01, 0.015]);
    frame.hud_text(text, centre, scale, color);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Title,
    Join,
    Lobby,
    /// Joined or joining, waiting for the host to start.
    Waiting,
    Pause,
    Controls { from_title: bool },
    /// Your own levels, and a way to make a new one.
    Levels,
    /// What to do with one saved level, by its number.
    LevelOptions(u32),
    Editor,
    /// Colours and cube designs for you and the monster. Spend coins on new ones.
    SkinEditor,
    /// Mix your own colour, once the picker is bought.
    ColorPicker { monster: bool },
}

/// What can be done with a saved level, in the order they are listed.
const LEVEL_OPTIONS: [&str; 5] = ["PLAY SOLO", "HOST GAME", "EDIT", "DELETE", "BACK"];
/// How many levels the list shows at once.
const VISIBLE_ROWS: usize = 9;

#[derive(Clone, Copy)]
pub struct Menu {
    pub screen: Screen,
    pub(crate) selected: usize,
    /// Waiting for the input to bind to the selected action.
    waiting: bool,
    /// The selected item asks for a second press to go ahead (deleting a level).
    armed: bool,
    /// On the skin editor: which colour or design each row is showing, owned or not.
    view: [u8; 4],
}

impl Menu {
    pub fn new(screen: Screen) -> Self {
        Menu { screen, selected: 0, waiting: false, armed: false, view: [0; 4] }
    }

    /// The skin editor, showing what is being worn.
    fn skin_editor(skins: &SkinChoices, selected: usize) -> Self {
        let color = |custom: bool, index: u8, count: usize| if custom { count as u8 } else { index };
        Menu {
            selected,
            view: [
                color(skins.player_custom, skins.player, PLAYER_SKINS.len()),
                skins.player_pattern,
                color(skins.monster_custom, skins.monster, MONSTER_SKINS.len()),
                skins.monster_pattern,
            ],
            ..Menu::new(Screen::SkinEditor)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Item {
    Solo,
    /// Only when a checkpoint is saved: throw it away and play from level one.
    NewGame,
    Host,
    Join,
    Editor,
    Difficulty,
    Skins,
    Controls,
    Fullscreen,
    Quit,
    Resume,
    Restart,
    Leave,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::Solo => "PLAY SOLO",
            Item::NewGame => "NEW GAME",
            Item::Host => "HOST GAME",
            Item::Join => "JOIN GAME",
            Item::Editor => "LEVEL EDITOR",
            Item::Difficulty => "DIFFICULTY",
            Item::Skins => "SKIN EDITOR",
            Item::Controls => "CONTROLS",
            Item::Fullscreen => "FULLSCREEN",
            Item::Quit => "QUIT",
            Item::Resume => "RESUME",
            Item::Restart => "RESTART LEVEL",
            Item::Leave => "LEAVE",
        }
    }
}

/// The join code in four lines.
fn draw_code(frame: &mut Frame, code: &str, top: f32, scale: f32) {
    let characters: Vec<char> = code.chars().collect();
    for (i, line) in characters.chunks(CODE_LENGTH / 4).enumerate() {
        let line: String = line.iter().collect();
        menu_text(frame, &line, vec2(SCREEN.x / 2.0, top + i as f32 * scale * 8.0), scale, [0.9, 0.9, 0.95]);
    }
}

impl Horror {
    pub(crate) fn items(&self, screen: Screen) -> Vec<Item> {
        match screen {
            Screen::Title => {
                let mut items = vec![Item::Solo];
                // With a checkpoint saved, Solo carries on from it, so starting over is its own item.
                if self.profile.checkpoint > 1 {
                    items.push(Item::NewGame);
                }
                items.extend([
                    Item::Host,
                    Item::Join,
                    Item::Editor,
                    Item::Difficulty,
                    Item::Skins,
                    Item::Controls,
                    Item::Fullscreen,
                    Item::Quit,
                ]);
                items
            }
            Screen::Pause if matches!(self.session, Session::Joined { .. }) => {
                vec![Item::Resume, Item::Controls, Item::Fullscreen, Item::Leave, Item::Quit]
            }
            Screen::Pause => {
                vec![Item::Resume, Item::Controls, Item::Fullscreen, Item::Restart, Item::Leave, Item::Quit]
            }
            _ => Vec::new(),
        }
    }

    fn host_code(&self) -> Option<&str> {
        match &self.session {
            Session::Host { code, .. } if !code.is_empty() => Some(code),
            _ => None,
        }
    }

    pub fn copy_code(&mut self) {
        let Some(code) = self.host_code().map(str::to_owned) else { return };
        // The clipboard object is kept so that the text stays available on Linux.
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let copied = self.clipboard.as_mut().is_some_and(|c| c.set_text(code).is_ok());
        self.message = if copied { "CODE COPIED" } else { "COULD NOT COPY" }.into();
    }

    fn paste(&mut self) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        match self.clipboard.as_mut().and_then(|c| c.get_text().ok()) {
            Some(text) => {
                self.entry = text
                    .chars()
                    .filter(char::is_ascii_alphanumeric)
                    .take(CODE_LENGTH)
                    .collect::<String>()
                    .to_ascii_uppercase();
                self.message.clear();
            }
            None => self.message = "NOTHING TO PASTE".into(),
        }
    }

    pub fn update_menu(&mut self, input: &Input) {
        let Some(mut menu) = self.menu else { return };
        let key = |k| input.pressed(k);
        let pad = |b| input.just_pressed(Binding::Pad(b));
        let cancel = key(KeyCode::Escape) || pad(PadButton::Start);

        if menu.waiting {
            if cancel {
                menu.waiting = false;
            } else if let Some(binding) = input.any_pressed() {
                self.binds.set(ACTIONS[menu.selected], binding);
                menu.waiting = false;
            }
            self.menu = Some(menu);
            return;
        }
        let back = cancel || pad(PadButton::East);
        let enter = key(KeyCode::Enter) || pad(PadButton::South);

        match menu.screen {
            Screen::Join => {
                let control = input.down(KeyCode::ControlLeft) || input.down(KeyCode::ControlRight);
                if back {
                    self.leave();
                } else if (control && key(KeyCode::KeyV)) || pad(PadButton::West) {
                    self.paste();
                } else if enter {
                    match net::decode(&self.entry) {
                        Some(id) => self.join(id, false),
                        None => self.message = "THAT CODE IS NOT VALID".into(),
                    }
                } else if key(KeyCode::Backspace) {
                    self.entry.pop();
                } else if !control && let Some(binding @ Binding::Key(_)) = input.any_pressed() {
                    // Single letters and digits only.
                    let label = binding.label();
                    if label.len() == 1 && self.entry.len() < CODE_LENGTH {
                        self.entry.push_str(&label);
                    }
                }
                return;
            }
            Screen::Lobby => {
                if back {
                    self.leave();
                } else if key(KeyCode::KeyC) || pad(PadButton::West) {
                    self.copy_code();
                } else if (enter || pad(PadButton::Start)) && self.host_code().is_some() {
                    self.start_hosted_game();
                } else {
                    // A host can start from any built-in level they have reached.
                    let sideways = i8::from(key(KeyCode::ArrowRight) || key(KeyCode::KeyD) || pad(PadButton::DPadRight))
                        - i8::from(key(KeyCode::ArrowLeft) || key(KeyCode::KeyA) || pad(PadButton::DPadLeft));
                    let reached = self.profile.best;
                    if sideways != 0
                        && let Session::Host { sim, started: false, .. } = &mut self.session
                        && sim.custom.is_none()
                    {
                        let now = i16::from(sim.checkpoint.min(reached));
                        let next = (now - 1 + i16::from(sideways)).rem_euclid(i16::from(reached)) + 1;
                        sim.start_at(next as u8);
                    }
                }
                return;
            }
            Screen::Waiting => {
                if back {
                    self.leave();
                }
                return;
            }
            Screen::Levels => {
                self.update_levels(input);
                return;
            }
            Screen::LevelOptions(id) => {
                self.update_level_options(input, id);
                return;
            }
            Screen::Editor => {
                self.update_editor(input);
                return;
            }
            Screen::SkinEditor => {
                self.update_skin_editor(input);
                return;
            }
            Screen::ColorPicker { monster } => {
                self.update_color_picker(input, monster);
                return;
            }
            _ => {}
        }

        let items = self.items(menu.screen);
        let rows = match menu.screen {
            Screen::Controls { .. } => BACK + 1,
            _ => items.len(),
        };
        let before = menu.selected;
        if key(KeyCode::ArrowUp) || key(KeyCode::KeyW) || pad(PadButton::DPadUp) {
            menu.selected = (menu.selected + rows - 1) % rows;
        }
        if key(KeyCode::ArrowDown) || key(KeyCode::KeyS) || pad(PadButton::DPadDown) {
            menu.selected = (menu.selected + 1) % rows;
        }
        if menu.selected != before {
            menu.armed = false;
        }
        let confirm = enter || key(KeyCode::Space);
        self.menu = Some(menu);

        // Left and right change the difficulty without leaving the title screen.
        let sideways = i8::from(key(KeyCode::ArrowRight) || key(KeyCode::KeyD) || pad(PadButton::DPadRight))
            - i8::from(key(KeyCode::ArrowLeft) || key(KeyCode::KeyA) || pad(PadButton::DPadLeft));
        if sideways != 0 && items.get(menu.selected) == Some(&Item::Difficulty) {
            let now = self.profile.difficulty;
            self.profile.set_difficulty(if sideways > 0 { now.next() } else { now.previous() });
        }

        if let Screen::Controls { from_title } = menu.screen {
            if back || (confirm && menu.selected == BACK) {
                let screen = if from_title { Screen::Title } else { Screen::Pause };
                self.menu = Some(Menu::new(screen));
            } else if confirm && menu.selected == RESET {
                self.binds.reset();
            } else if confirm {
                self.menu = Some(Menu { waiting: true, ..menu });
            }
            return;
        }

        if menu.screen == Screen::Pause {
            if back {
                self.menu = None;
                return;
            }
            if key(KeyCode::KeyC) {
                self.copy_code();
            }
        }
        let chosen = if key(KeyCode::KeyQ) && menu.screen == Screen::Pause {
            Some(Item::Quit)
        } else if key(KeyCode::KeyR) && items.contains(&Item::Restart) {
            Some(Item::Restart)
        } else {
            confirm.then(|| items.get(menu.selected).copied()).flatten()
        };
        match chosen {
            Some(Item::Solo) => self.play_solo(),
            // Throwing a checkpoint away asks twice.
            Some(Item::NewGame) if menu.armed => {
                self.profile.set_checkpoint(1);
                self.play_solo();
            }
            Some(Item::NewGame) => self.menu = Some(Menu { armed: true, ..menu }),
            Some(Item::Host) => self.host(false),
            Some(Item::Join) => {
                self.message.clear();
                self.menu = Some(Menu::new(Screen::Join));
            }
            Some(Item::Editor) => self.open_levels(0),
            Some(Item::Difficulty) => self.profile.set_difficulty(self.profile.difficulty.next()),
            Some(Item::Skins) => {
                self.message.clear();
                self.menu = Some(Menu::skin_editor(&self.skins, 0));
            }
            Some(Item::Controls) => {
                let from_title = menu.screen == Screen::Title;
                self.menu = Some(Menu::new(Screen::Controls { from_title }));
            }
            Some(Item::Fullscreen) => self.fullscreen = !self.fullscreen,
            Some(Item::Quit) => self.quitting = true,
            Some(Item::Resume) => self.menu = None,
            Some(Item::Restart) => self.restart(),
            Some(Item::Leave) => self.leave(),
            None => {}
        }
    }

    pub fn draw_menu(&self, frame: &mut Frame, menu: &Menu) {
        // Covers the world, so a menu cannot be used to study the map.
        draw_backdrop(frame, menu.screen);
        let x = SCREEN.x / 2.0;
        let line = |frame: &mut Frame, text: &str, y: f32, scale: f32, color: Color| {
            menu_text(frame, text, vec2(x, y), scale, color);
        };
        let color = |i: usize| if i == menu.selected { HIGHLIGHT } else { [0.55, 0.53, 0.5] };
        match menu.screen {
            Screen::Title | Screen::Pause => {
                let title_screen = menu.screen == Screen::Title;
                let items = self.items(menu.screen);
                let step = if title_screen && items.len() > 9 { 32.0 } else if title_screen { 34.0 } else { 36.0 };
                let panel_top = if title_screen { 128.0 } else { 120.0 };
                draw_panel(frame, 300.0, panel_top, 360.0, items.len() as f32 * step + 18.0);
                if title_screen {
                    line(frame, "UNDEFINED", 58.0, 12.0, [0.88, 0.17, 0.16]);
                    frame.hud_rect(Rect::new(340.0, 96.0, 280.0, 4.0), [0.08, 0.025, 0.025]);
                    frame.hud_rect(Rect::new(340.0, 96.0, 280.0, 1.0), [0.72, 0.17, 0.13]);
                    line(frame, "SURVIVE THE DARK", 110.0, 3.0, TEXT);
                } else {
                    line(frame, "PAUSED", 75.0, 10.0, [0.88, 0.17, 0.16]);
                }
                for (i, item) in items.iter().enumerate() {
                    let y = panel_top + 9.0 + i as f32 * step;
                    draw_menu_item(frame, y, i == menu.selected);
                    let label = match item {
                        Item::Leave if self.testing => "BACK TO EDITOR".to_string(),
                        Item::Solo if self.profile.checkpoint > 1 => format!("CONTINUE - LEVEL {}", self.profile.checkpoint),
                        Item::NewGame if menu.armed => "NEW GAME - ARE YOU SURE".to_string(),
                        Item::Fullscreen if self.fullscreen => "FULLSCREEN - ON".to_string(),
                        Item::Fullscreen => "FULLSCREEN - OFF".to_string(),
                        Item::Difficulty => format!("DIFFICULTY - {}", self.profile.difficulty.name()),
                        other => other.label().to_string(),
                    };
                    // Long names are drawn smaller, so they stay inside the button.
                    let scale = if label.len() * 16 > 300 { 3.0 } else { 4.0 };
                    line(frame, &label, y + 15.0, scale, color(i));
                }
                if title_screen {
                    let coins = format!("COINS {}", self.profile.coins);
                    menu_text(frame, &coins, vec2(SCREEN.x - 110.0, 24.0), 3.0, HIGHLIGHT);
                    #[cfg(feature = "dev")]
                    menu_text(frame, "DEV BUILD - F1 SKIP LEVEL - F2 COINS - F3 UNLOCK ALL", vec2(x, 20.0), 2.0, GREEN);
                    let hint = if items.get(menu.selected) == Some(&Item::Difficulty) {
                        format!("{} - LEFT OR RIGHT TO CHANGE", self.profile.difficulty.blurb())
                    } else {
                        "ARROWS SELECT - ENTER CONFIRM - F11 FULLSCREEN".to_string()
                    };
                    line(frame, &hint, 480.0, 3.0, DIM);
                }
                if menu.screen == Screen::Pause && let Some(code) = self.host_code() {
                    line(frame, "JOIN CODE - C TO COPY", 392.0, 3.0, DIM);
                    draw_code(frame, code, 418.0, 3.0);
                }
                line(frame, &self.message, 510.0, 3.0, TEXT);
            }
            Screen::Join => {
                draw_panel(frame, 170.0, 35.0, 620.0, 470.0);
                line(frame, "JOIN GAME", 70.0, 9.0, RED);
                line(frame, "PASTE WITH CTRL-V OR TYPE THE CODE", 150.0, 3.0, TEXT);
                draw_code(frame, &self.entry, 200.0, 5.0);
                let count = format!("{} OF {CODE_LENGTH}", self.entry.len());
                line(frame, &count, 390.0, 3.0, DIM);
                line(frame, "ENTER - JOIN     ESC - BACK", 430.0, 4.0, TEXT);
                line(frame, &self.message, 490.0, 3.0, HIGHLIGHT);
            }
            Screen::Lobby => {
                draw_panel(frame, 170.0, 35.0, 620.0, 470.0);
                line(frame, "YOUR GAME", 60.0, 9.0, RED);
                let Some(code) = self.host_code() else {
                    line(frame, "CONNECTING - PLEASE WAIT", 260.0, 4.0, TEXT);
                    line(frame, "ESC - CANCEL", 430.0, 4.0, DIM);
                    return;
                };
                line(frame, "SEND THIS CODE TO YOUR FRIENDS", 130.0, 3.0, TEXT);
                draw_code(frame, code, 180.0, 6.0);
                let players = format!("PLAYERS {} OF 4", self.players_connected());
                line(frame, &players, 390.0, 5.0, HIGHLIGHT);
                if let Session::Host { sim, .. } = &self.session
                    && sim.custom.is_none()
                    && self.profile.best > 1
                {
                    let start = format!("START AT LEVEL {} OF {}", sim.checkpoint, self.profile.best);
                    line(frame, &start, 330.0, 4.0, GREEN);
                    line(frame, "LEFT RIGHT - CHOOSE THE LEVEL", 358.0, 2.0, DIM);
                }
                line(frame, "ENTER - START     C - COPY     ESC - CANCEL", 450.0, 3.0, TEXT);
                line(frame, &self.message, 495.0, 3.0, DIM);
            }
            Screen::Waiting => {
                draw_panel(frame, 170.0, 155.0, 620.0, 230.0);
                let text = if self.players_connected() == 0 {
                    "CONNECTING"
                } else {
                    "WAITING FOR HOST TO START"
                };
                line(frame, text, 240.0, 5.0, TEXT);
                line(frame, "ESC - CANCEL", 340.0, 4.0, DIM);
            }
            Screen::Controls { .. } => {
                draw_panel(frame, 110.0, 25.0, 740.0, 490.0);
                draw_controls(frame, menu, &self.binds);
            }
            Screen::Levels => {
                draw_panel(frame, 130.0, 12.0, 700.0, 516.0);
                line(frame, "YOUR LEVELS", 40.0, 8.0, RED);
                let total = self.levels.len() + 2;
                let first = (menu.selected + 1).saturating_sub(VISIBLE_ROWS).min(total.saturating_sub(VISIBLE_ROWS));
                for row in first..total.min(first + VISIBLE_ROWS) {
                    let label = if row == 0 {
                        "NEW LEVEL".to_string()
                    } else if let Some((id, level)) = self.levels.get(row - 1) {
                        let random = if level.random_keys { " - RANDOM KEYS" } else { "" };
                        format!("CUSTOM {id} - {} WALLS - {} KEYS{random}", level.walls.len(), level.keys.len())
                    } else {
                        "BACK".to_string()
                    };
                    let y = 110.0 + (row - first) as f32 * 34.0;
                    if row == menu.selected {
                        frame.hud_rect(Rect::new(170.0, y - 15.0, 620.0, 30.0), [0.085, 0.055, 0.048]);
                        frame.hud_rect(Rect::new(170.0, y - 15.0, 3.0, 30.0), HIGHLIGHT);
                    }
                    line(frame, &label, y, 3.0, color(row));
                }
                if self.levels.is_empty() {
                    line(frame, "MAKE A LEVEL AND IT IS KEPT FOR NEXT TIME", 440.0, 3.0, DIM);
                }
                line(frame, "ENTER - SELECT     ESC - BACK", 480.0, 3.0, TEXT);
                line(frame, &self.message, 510.0, 3.0, HIGHLIGHT);
            }
            Screen::LevelOptions(id) => {
                draw_panel(frame, 230.0, 30.0, 500.0, 440.0);
                line(frame, &format!("CUSTOM {id}"), 60.0, 9.0, RED);
                if let Some((_, level)) = self.levels.iter().find(|(i, _)| *i == id) {
                    let info = format!("{} WALLS - {} KEYS - {} MONSTERS", level.walls.len(), level.keys.len(), level.monsters.len());
                    line(frame, &info, 125.0, 3.0, DIM);
                }
                for (i, label) in LEVEL_OPTIONS.into_iter().enumerate() {
                    let label = if i == 3 && menu.armed { "DELETE - ARE YOU SURE" } else { label };
                    line(frame, label, 190.0 + i as f32 * 44.0, 5.0, color(i));
                }
                line(frame, &self.message, 440.0, 3.0, HIGHLIGHT);
            }
            Screen::Editor => {
                if let Some(editor) = &self.editor {
                    editor.draw(frame);
                }
            }
            Screen::SkinEditor => draw_skin_editor(frame, menu, &self.skins, &self.profile, &self.message),
            Screen::ColorPicker { monster } => draw_color_picker(frame, menu, &self.skins, monster),
        }
    }

    fn update_skin_editor(&mut self, input: &Input) {
        let Some(mut menu) = self.menu else { return };
        let pad = |b| input.just_pressed(Binding::Pad(b));
        let back = input.pressed(KeyCode::Escape) || pad(PadButton::Start) || pad(PadButton::East);
        let confirm = input.pressed(KeyCode::Enter) || input.pressed(KeyCode::Space) || pad(PadButton::South);
        if Self::move_selection(&mut menu, SKIN_ROWS + 1, input) {
            self.message.clear();
        }
        let row = menu.selected;
        if back || (confirm && row == SKIN_ROWS) {
            let title = self.items(Screen::Title).iter().position(|i| *i == Item::Skins).unwrap_or(0);
            self.menu = Some(Menu { selected: title, ..Menu::new(Screen::Title) });
            return;
        }
        // Left and right look through the colours or designs. What is yours is worn at once,
        // and what is not shows its price.
        let sideways = i8::from(input.pressed(KeyCode::ArrowRight) || input.pressed(KeyCode::KeyD) || pad(PadButton::DPadRight))
            - i8::from(input.pressed(KeyCode::ArrowLeft) || input.pressed(KeyCode::KeyA) || pad(PadButton::DPadLeft));
        if sideways != 0 && row < SKIN_ROWS {
            let count = skin_count(row) as isize;
            let index = (isize::from(menu.view[row]) + isize::from(sideways)).rem_euclid(count) as u8;
            menu.view[row] = index;
            let unlock = skin_unlock(row, index);
            if self.profile.owns(unlock) {
                self.message.clear();
                self.wear_skin(row, index);
            } else {
                self.message = format!("{} - {} COINS - ENTER TO BUY", unlock.name(), unlock.price().unwrap_or(0));
            }
        }
        self.menu = Some(menu);
        if confirm && row < SKIN_ROWS {
            let index = menu.view[row];
            let unlock = skin_unlock(row, index);
            let name = unlock.name();
            self.message = match self.profile.buy(unlock) {
                Purchase::Bought => {
                    self.wear_skin(row, index);
                    format!("BOUGHT {name}")
                }
                Purchase::AlreadyOwned => {
                    self.wear_skin(row, index);
                    format!("WEARING {name}")
                }
                Purchase::NeedMore(more) => format!("YOU NEED {more} MORE COINS"),
            };
            // Your own colour is mixed on its own screen.
            if unlock == Unlock::CustomColor && self.profile.owns(unlock) {
                self.menu = Some(Menu { screen: Screen::ColorPicker { monster: row == 2 }, selected: 0, ..menu });
            }
        }
    }

    /// Wear one colour or design that is already yours. Row 0 and 2 are colours, with one
    /// extra place at the end of the list for your own mixed colour.
    fn wear_skin(&mut self, row: usize, index: u8) {
        let skins = &mut self.skins;
        match row {
            0 if usize::from(index) < PLAYER_SKINS.len() => {
                skins.player = index;
                skins.player_custom = false;
            }
            0 => {
                if !skins.player_custom {
                    skins.player_rgb = skins.player_color_rgb();
                }
                skins.player_custom = true;
            }
            1 => skins.player_pattern = index,
            2 if usize::from(index) < MONSTER_SKINS.len() => {
                skins.monster = index;
                skins.monster_custom = false;
            }
            2 => {
                if !skins.monster_custom {
                    skins.monster_rgb = skins.monster_color_rgb();
                }
                skins.monster_custom = true;
            }
            _ => skins.monster_pattern = index,
        }
        skins.save();
    }

    fn update_color_picker(&mut self, input: &Input, monster: bool) {
        let Some(mut menu) = self.menu else { return };
        let pad = |b| input.just_pressed(Binding::Pad(b));
        let back = input.pressed(KeyCode::Escape) || pad(PadButton::Start) || pad(PadButton::East);
        let confirm = input.pressed(KeyCode::Enter) || input.pressed(KeyCode::Space) || pad(PadButton::South);
        Self::move_selection(&mut menu, 4, input);
        if back || (confirm && menu.selected == 3) {
            let selected = if monster { 2 } else { 0 };
            self.menu = Some(Menu { screen: Screen::SkinEditor, selected, waiting: false, armed: false, view: menu.view });
            return;
        }
        let sideways = i8::from(input.pressed(KeyCode::ArrowRight) || input.pressed(KeyCode::KeyD) || pad(PadButton::DPadRight))
            - i8::from(input.pressed(KeyCode::ArrowLeft) || input.pressed(KeyCode::KeyA) || pad(PadButton::DPadLeft));
        if sideways != 0 && menu.selected < 3 {
            let channels = if monster { &mut self.skins.monster_rgb } else { &mut self.skins.player_rgb };
            let value = &mut channels[menu.selected];
            *value = if sideways > 0 { value.saturating_add(5) } else { value.saturating_sub(5) };
            if monster {
                self.skins.monster_custom = true;
            } else {
                self.skins.player_custom = true;
            }
            self.skins.save();
        }
        self.menu = Some(menu);
    }

    /// Show the saved levels, with `selected` highlighted.
    pub fn open_levels(&mut self, selected: usize) {
        self.levels = self.store.list();
        self.message.clear();
        self.menu = Some(Menu { selected, ..Menu::new(Screen::Levels) });
    }

    /// Moves the highlight with up and down. Returns true if it moved.
    fn move_selection(menu: &mut Menu, rows: usize, input: &Input) -> bool {
        let pad = |b| input.just_pressed(Binding::Pad(b));
        let before = menu.selected;
        if input.pressed(KeyCode::ArrowUp) || input.pressed(KeyCode::KeyW) || pad(PadButton::DPadUp) {
            menu.selected = (menu.selected + rows - 1) % rows;
        }
        if input.pressed(KeyCode::ArrowDown) || input.pressed(KeyCode::KeyS) || pad(PadButton::DPadDown) {
            menu.selected = (menu.selected + 1) % rows;
        }
        let moved = menu.selected != before;
        if moved {
            menu.armed = false;
        }
        moved
    }

    fn update_levels(&mut self, input: &Input) {
        let Some(mut menu) = self.menu else { return };
        let pad = |b| input.just_pressed(Binding::Pad(b));
        let back = input.pressed(KeyCode::Escape) || pad(PadButton::Start) || pad(PadButton::East);
        let confirm = input.pressed(KeyCode::Enter) || input.pressed(KeyCode::Space) || pad(PadButton::South);
        let rows = self.levels.len() + 2;
        Self::move_selection(&mut menu, rows, input);
        self.menu = Some(menu);
        if back || (confirm && menu.selected == rows - 1) {
            self.menu = Some(Menu::new(Screen::Title));
        } else if confirm && menu.selected == 0 {
            let id = self.store.next_id();
            self.editor = Some(Editor::new(id, Level::blank()));
            self.menu = Some(Menu::new(Screen::Editor));
        } else if confirm && let Some(&(id, _)) = self.levels.get(menu.selected - 1) {
            self.message.clear();
            self.menu = Some(Menu::new(Screen::LevelOptions(id)));
        }
    }

    fn update_level_options(&mut self, input: &Input, id: u32) {
        let Some(mut menu) = self.menu else { return };
        let pad = |b| input.just_pressed(Binding::Pad(b));
        let back = input.pressed(KeyCode::Escape) || pad(PadButton::Start) || pad(PadButton::East);
        let confirm = input.pressed(KeyCode::Enter) || input.pressed(KeyCode::Space) || pad(PadButton::South);
        let position = self.levels.iter().position(|(i, _)| *i == id);
        let Some(level) = position.map(|i| self.levels[i].1.clone()) else {
            self.open_levels(0);
            return;
        };
        if Self::move_selection(&mut menu, LEVEL_OPTIONS.len(), input) {
            self.message.clear();
        }
        self.menu = Some(menu);
        let list_row = position.map_or(0, |i| i + 1);
        if back || (confirm && menu.selected == 4) {
            self.open_levels(list_row);
            return;
        }
        if !confirm {
            return;
        }
        match menu.selected {
            // Playing is refused for a map that cannot be won, and says why.
            0 | 1 => match level.fatal_problem() {
                Some(why) => self.message = format!("CANNOT PLAY - {why}"),
                None => self.play_custom(level, menu.selected == 0),
            },
            2 => {
                self.editor = Some(Editor::new(id, level));
                self.menu = Some(Menu::new(Screen::Editor));
            }
            _ if menu.armed => {
                self.store.delete(id);
                self.open_levels(list_row.saturating_sub(1));
            }
            _ => {
                self.message = "PRESS ENTER AGAIN TO DELETE FOR GOOD".into();
                self.menu = Some(Menu { armed: true, ..menu });
            }
        }
    }

    fn update_editor(&mut self, input: &Input) {
        let action = match &mut self.editor {
            Some(editor) => editor.update(input, &self.store),
            None => EditorAction::Close,
        };
        match action {
            EditorAction::None => {}
            EditorAction::Test => {
                if let Some(editor) = &self.editor {
                    let level = editor.level.clone();
                    self.test_level(level);
                }
            }
            EditorAction::Close => {
                let id = self.editor.take().map(|e| e.id);
                self.levels = self.store.list();
                let row = id.and_then(|id| self.levels.iter().position(|(i, _)| *i == id));
                self.open_levels(row.map_or(0, |i| i + 1));
            }
        }
    }
}

fn draw_backdrop(frame: &mut Frame, screen: Screen) {
    match screen {
        Screen::Title | Screen::Pause => draw_cityscape(frame),
        Screen::SkinEditor => draw_skin_backdrop(frame),
        Screen::Levels | Screen::LevelOptions(_) => draw_controls_backdrop(frame),
        Screen::Editor => {
            frame.hud_rect(Rect { pos: Vec2::ZERO, size: SCREEN }, [0.02, 0.02, 0.03]);
            return;
        }
        Screen::ColorPicker { .. } => draw_color_backdrop(frame),
        Screen::Controls { .. } => draw_controls_backdrop(frame),
        Screen::Lobby => draw_lobby_backdrop(frame),
        Screen::Join => draw_join_backdrop(frame),
        Screen::Waiting => draw_waiting_backdrop(frame),
    }
    draw_stars(frame);
}

fn draw_skin_backdrop(frame: &mut Frame) {
    frame.hud_rect(Rect::new(0.0, 0.0, SCREEN.x, SCREEN.y), [0.018, 0.022, 0.036]);
    frame.hud_rect(Rect::new(0.0, 305.0, SCREEN.x, 235.0), [0.028, 0.035, 0.048]);
    for x in (0..=SCREEN.x as usize).step_by(32) {
        frame.hud_rect(Rect::new(x as f32, 305.0, 1.0, 235.0), [0.045, 0.052, 0.065]);
    }
    for y in (320..=SCREEN.y as usize).step_by(28) {
        frame.hud_rect(Rect::new(0.0, y as f32, SCREEN.x, 1.0), [0.045, 0.052, 0.065]);
    }

    let sway = (frame.time * 0.8).sin() * 14.0;
    draw_patterned_square(frame, vec2(116.0, 210.0 + sway), 70.0, [0.25, 0.55, 0.95], 1, true);
    draw_patterned_square(frame, vec2(844.0, 255.0 - sway), 62.0, [0.85, 0.12, 0.11], 4, true);
    draw_patterned_square(
        frame,
        vec2(232.0, 405.0 - sway * 0.5),
        34.0,
        [0.32, 0.8, 0.62],
        9,
        true,
    );
    draw_patterned_square(
        frame,
        vec2(748.0, 390.0 + sway * 0.5),
        38.0,
        [0.95, 0.62, 0.2],
        11,
        true,
    );
    let scan_y = 320.0 + (frame.time * 30.0).rem_euclid(210.0);
    frame.hud_rect(Rect::new(0.0, scan_y, SCREEN.x, 2.0), [0.12, 0.11, 0.13]);
}

fn draw_color_backdrop(frame: &mut Frame) {
    frame.hud_rect(Rect::new(0.0, 0.0, SCREEN.x, SCREEN.y), [0.012, 0.02, 0.035]);
    let colors = [
        [0.8, 0.09, 0.1],
        [0.8, 0.36, 0.08],
        [0.72, 0.7, 0.1],
        [0.14, 0.62, 0.22],
        [0.08, 0.58, 0.72],
        [0.2, 0.31, 0.82],
        [0.52, 0.2, 0.76],
        [0.8, 0.12, 0.48],
    ];
    for (i, color) in colors.into_iter().enumerate() {
        let x = 8.0 + i as f32 * 14.0;
        let pulse = 0.45 + 0.25 * (frame.time * 1.7 + i as f32 * 0.65).sin();
        let tint = [color[0] * pulse, color[1] * pulse, color[2] * pulse];
        frame.hud_rect(Rect::new(x, 170.0, 7.0, 200.0), tint);
        frame.hud_rect(Rect::new(SCREEN.x - x - 7.0, 170.0, 7.0, 200.0), tint);
    }
    for i in 0..12 {
        let x = (frame.time * 38.0 + i as f32 * 83.0).rem_euclid(SCREEN.x);
        let y = 110.0 + (i % 3) as f32 * 140.0;
        frame.hud_rect(Rect::new(x, y, 4.0, 4.0), colors[i % colors.len()]);
        frame.hud_rect(Rect::new(x + 5.0, y + 4.0, 3.0, 3.0), colors[(i + 3) % colors.len()]);
    }
    frame.hud_rect(Rect::new(0.0, 485.0, SCREEN.x, 55.0), [0.022, 0.027, 0.04]);
    for i in 0..24 {
        let color = colors[i % colors.len()];
        frame.hud_rect(Rect::new(72.0 + i as f32 * 34.0, 510.0, 22.0, 8.0), color);
    }
}

fn draw_controls_backdrop(frame: &mut Frame) {
    frame.hud_rect(Rect::new(0.0, 0.0, SCREEN.x, SCREEN.y), [0.016, 0.024, 0.035]);
    for x in (0..SCREEN.x as usize).step_by(40) {
        frame.hud_rect(Rect::new(x as f32, 0.0, 1.0, SCREEN.y), [0.032, 0.045, 0.055]);
    }
    for y in (0..SCREEN.y as usize).step_by(40) {
        frame.hud_rect(Rect::new(0.0, y as f32, SCREEN.x, 1.0), [0.032, 0.045, 0.055]);
    }

    let pulse = 0.5 + 0.5 * (frame.time * 2.5).sin();
    let key_fill = [0.06 + pulse * 0.04, 0.07 + pulse * 0.035, 0.08 + pulse * 0.03];
    for (x, y, width, height) in [
        (34.0, 214.0, 42.0, 42.0),
        (78.0, 170.0, 42.0, 42.0),
        (78.0, 214.0, 42.0, 42.0),
        (78.0, 258.0, 42.0, 42.0),
        (122.0, 214.0, 42.0, 42.0),
    ] {
        frame.hud_rect(Rect::new(x, y, width, height), [0.025, 0.035, 0.045]);
        frame.hud_rect(Rect::new(x + 3.0, y + 3.0, width - 6.0, height - 6.0), key_fill);
    }
    for (i, color) in [[0.78, 0.12, 0.1], [0.15, 0.65, 0.9], [0.8, 0.72, 0.16], [0.25, 0.78, 0.35]]
        .into_iter()
        .enumerate()
    {
        let blink = if (frame.time * 2.0 + i as f32).sin() > 0.1 { 1.0 } else { 0.35 };
        frame.hud_rect(
            Rect::new(786.0 + i as f32 * 34.0, 208.0, 18.0, 18.0),
            [color[0] * blink, color[1] * blink, color[2] * blink],
        );
    }
    frame.hud_rect(Rect::new(804.0, 190.0, 18.0, 54.0), [0.04, 0.05, 0.06]);
    frame.hud_rect(Rect::new(786.0, 208.0, 54.0, 18.0), [0.04, 0.05, 0.06]);
}

fn draw_lobby_backdrop(frame: &mut Frame) {
    frame.hud_rect(Rect::new(0.0, 0.0, SCREEN.x, SCREEN.y), [0.018, 0.025, 0.038]);
    frame.hud_rect(Rect::new(0.0, 330.0, SCREEN.x, 210.0), [0.028, 0.034, 0.045]);
    for (x, height) in [(0.0, 132.0), (100.0, 180.0), (222.0, 115.0), (700.0, 168.0), (824.0, 128.0)] {
        frame.hud_rect(Rect::new(x, 330.0 - height, 92.0, height), [0.035, 0.046, 0.057]);
        let blink = 0.3 + 0.4 * (frame.time * 2.0 + x * 0.02).sin().abs();
        frame.hud_rect(Rect::new(x + 16.0, 330.0 - height + 18.0, 9.0, 14.0), [blink, blink * 0.62, 0.2]);
    }

    let beacon = 0.45 + 0.45 * (frame.time * 3.0).sin().abs();
    frame.hud_rect(Rect::new(468.0, 54.0, 24.0, 54.0), [0.3, 0.09, 0.08]);
    frame.hud_rect(Rect::new(459.0, 58.0, 42.0, 8.0), [beacon, 0.22, 0.09]);
    frame.hud_rect(Rect::new(479.0, 108.0, 3.0, 30.0), [0.25, 0.28, 0.3]);
    for i in 0..4 {
        let spread = 38.0 + i as f32 * 28.0;
        let length = 28.0 + (frame.time * 2.5 + i as f32).sin().abs() * 34.0;
        frame.hud_rect(Rect::new(480.0 - spread, 63.0 + i as f32 * 4.0, 2.0, length), [0.18, 0.08, 0.07]);
        frame.hud_rect(Rect::new(480.0 + spread, 63.0 + i as f32 * 4.0, 2.0, length), [0.18, 0.08, 0.07]);
    }
    let packet = (frame.time * 90.0).rem_euclid(420.0);
    frame.hud_rect(Rect::new(270.0 + packet, 130.0, 8.0, 5.0), [0.78, 0.19, 0.12]);
    frame.hud_rect(Rect::new(682.0 - packet, 146.0, 8.0, 5.0), [0.78, 0.19, 0.12]);
}

fn draw_join_backdrop(frame: &mut Frame) {
    frame.hud_rect(Rect::new(0.0, 0.0, SCREEN.x, SCREEN.y), [0.014, 0.02, 0.035]);
    for x in [72.0, 848.0] {
        frame.hud_rect(Rect::new(x, 80.0, 40.0, 378.0), [0.05, 0.035, 0.052]);
        frame.hud_rect(Rect::new(x + 5.0, 86.0, 30.0, 366.0), [0.09, 0.035, 0.06]);
        frame.hud_rect(Rect::new(x + 11.0, 96.0, 18.0, 346.0), [0.16, 0.055, 0.075]);
        let scan = 96.0 + (frame.time * 58.0).rem_euclid(335.0);
        frame.hud_rect(Rect::new(x + 8.0, scan, 24.0, 4.0), [0.85, 0.17, 0.15]);
    }
    let drift = (frame.time * 34.0).rem_euclid(960.0);
    for i in 0..8 {
        let x = (drift + i as f32 * 137.0).rem_euclid(960.0);
        let y = 120.0 + (i % 4) as f32 * 90.0;
        frame.hud_rect(Rect::new(x, y, 6.0, 6.0), [0.56, 0.18, 0.16]);
        frame.hud_rect(Rect::new(x + 8.0, y + 5.0, 4.0, 4.0), [0.22, 0.38, 0.45]);
    }
}

fn draw_waiting_backdrop(frame: &mut Frame) {
    frame.hud_rect(Rect::new(0.0, 0.0, SCREEN.x, SCREEN.y), [0.016, 0.022, 0.033]);
    for x in [42.0, 872.0] {
        frame.hud_rect(Rect::new(x, 108.0, 46.0, 352.0), [0.035, 0.04, 0.05]);
        frame.hud_rect(Rect::new(x + 8.0, 120.0, 30.0, 330.0), [0.055, 0.045, 0.045]);
        frame.hud_rect(Rect::new(x + 13.0, 214.0, 20.0, 30.0), [0.12, 0.09, 0.08]);
        frame.hud_rect(Rect::new(x + 33.0, 271.0, 4.0, 4.0), [0.8, 0.5, 0.18]);
    }
    let phase = (frame.time * 1.5).sin();
    let light = 0.28 + phase.abs() * 0.42;
    frame.hud_rect(Rect::new(470.0, 68.0, 20.0, 20.0), [light, light * 0.48, 0.12]);
    frame.hud_rect(Rect::new(478.0, 88.0, 4.0, 48.0), [0.17, 0.18, 0.18]);
    let sweep = 120.0 + (frame.time * 24.0).rem_euclid(300.0);
    frame.hud_rect(Rect::new(0.0, sweep, SCREEN.x, 2.0), [0.11, 0.07, 0.055]);
}

fn draw_stars(frame: &mut Frame) {
    const STARS: [(f32, f32, f32, f32); 30] = [
        (28.0, 25.0, 2.0, 0.2), (92.0, 84.0, 2.0, 1.8), (151.0, 37.0, 3.0, 2.5),
        (207.0, 126.0, 2.0, 4.1), (270.0, 65.0, 2.0, 0.8), (329.0, 24.0, 2.0, 3.2),
        (384.0, 105.0, 3.0, 5.1), (447.0, 50.0, 2.0, 1.2), (505.0, 138.0, 2.0, 2.8),
        (566.0, 78.0, 2.0, 5.7), (622.0, 32.0, 3.0, 0.4), (681.0, 116.0, 2.0, 3.7),
        (741.0, 55.0, 2.0, 1.5), (803.0, 130.0, 2.0, 4.8), (859.0, 27.0, 2.0, 2.1),
        (927.0, 91.0, 3.0, 5.4), (54.0, 151.0, 2.0, 2.7), (119.0, 113.0, 2.0, 0.6),
        (184.0, 72.0, 2.0, 4.4), (244.0, 18.0, 2.0, 1.1), (301.0, 119.0, 3.0, 3.5),
        (361.0, 46.0, 2.0, 5.9), (420.0, 145.0, 2.0, 2.3), (478.0, 93.0, 2.0, 0.1),
        (535.0, 34.0, 2.0, 4.6), (592.0, 123.0, 3.0, 1.7), (650.0, 67.0, 2.0, 3.0),
        (713.0, 144.0, 2.0, 5.2), (775.0, 102.0, 2.0, 0.9), (892.0, 61.0, 2.0, 3.9),
    ];
    for (x, y, size, phase) in STARS {
        let wave = 0.5 + 0.5 * (frame.time * 2.2 + phase).sin();
        let brightness = 0.16 + wave * 0.42;
        frame.hud_rect(
            Rect::new(x, y, size, size),
            [brightness * 0.78, brightness * 0.9, brightness],
        );
        if size > 2.0 && wave > 0.72 {
            frame.hud_rect(
                Rect::new(x + 1.0, y - 2.0, 1.0, size + 4.0),
                [brightness * 0.55, brightness * 0.7, brightness * 0.82],
            );
        }
    }
}

fn draw_cityscape(frame: &mut Frame) {
    frame.hud_rect(Rect::new(0.0, 0.0, SCREEN.x, SCREEN.y), [0.018, 0.025, 0.036]);
    frame.hud_rect(Rect::new(0.0, 180.0, SCREEN.x, 170.0), [0.035, 0.043, 0.052]);
    frame.hud_rect(Rect::new(0.0, 350.0, SCREEN.x, 120.0), [0.065, 0.059, 0.055]);
    let buildings = [
        (0.0, 128.0, 235.0), (132.0, 105.0, 300.0), (250.0, 118.0, 205.0),
        (375.0, 105.0, 270.0), (492.0, 130.0, 220.0), (632.0, 105.0, 310.0),
        (748.0, 112.0, 245.0), (873.0, 87.0, 290.0),
    ];
    for (x, width, height) in buildings {
        let top = 470.0 - height;
        let facade = if (x as usize / 100) % 2 == 0 {
            [0.035, 0.048, 0.058]
        } else {
            [0.045, 0.050, 0.057]
        };
        frame.hud_rect(Rect::new(x, top, width, height), facade);
        frame.hud_rect(Rect::new(x, top, width, 3.0), [0.12, 0.065, 0.055]);
        for row in 0..((height - 24.0) / 30.0) as usize {
            for col in 0..((width - 18.0) / 22.0) as usize {
                let wx = x + 10.0 + col as f32 * 22.0;
                let wy = top + 14.0 + row as f32 * 30.0;
                if (row * 3 + col * 5 + x as usize) % 4 == 0 {
                    let phase = frame.time * 1.8 + x * 0.03 + row as f32 * 0.8 + col as f32 * 1.3;
                    let wave = 0.5 + 0.5 * phase.sin();
                    let glow = ((wave - 0.56) / 0.34).clamp(0.0, 1.0);
                    let glow = glow * glow * (3.0 - 2.0 * glow);
                    frame.hud_rect(
                        Rect::new(wx, wy, 8.0, 12.0),
                        [0.035 + glow * 0.29, 0.042 + glow * 0.19, 0.045 + glow * 0.10],
                    );
                } else {
                    frame.hud_rect(Rect::new(wx, wy, 8.0, 12.0), [0.065, 0.075, 0.079]);
                }
            }
        }
    }

    frame.hud_rect(Rect::new(0.0, 470.0, SCREEN.x, 70.0), [0.018, 0.021, 0.027]);
    frame.hud_rect(Rect::new(0.0, 474.0, SCREEN.x, 2.0), [0.29, 0.12, 0.075]);
    for x in [90.0, 280.0, 510.0, 730.0, 900.0] {
        frame.hud_rect(Rect::new(x, 492.0, 2.0, 30.0), [0.25, 0.20, 0.13]);
        frame.hud_rect(Rect::new(x - 6.0, 490.0, 14.0, 3.0), [0.88, 0.52, 0.20]);
        frame.hud_rect(Rect::new(x - 8.0, 485.0, 18.0, 8.0), [0.30, 0.21, 0.12]);
    }

    let car_x = (frame.time * 48.0).rem_euclid(SCREEN.x + 64.0) - 32.0;
    frame.hud_rect(Rect::new(car_x, 508.0, 28.0, 8.0), [0.43, 0.10, 0.07]);
    frame.hud_rect(Rect::new(car_x + 5.0, 504.0, 15.0, 5.0), [0.32, 0.35, 0.36]);
    frame.hud_rect(Rect::new(car_x + 23.0, 510.0, 5.0, 2.0), [0.95, 0.65, 0.28]);
    frame.hud_rect(Rect::new(car_x - 2.0, 510.0, 3.0, 2.0), [0.8, 0.09, 0.06]);
}

fn draw_panel(frame: &mut Frame, x: f32, y: f32, width: f32, height: f32) {
    frame.hud_rect(Rect::new(x, y, width, height), [0.025, 0.028, 0.035]);
    frame.hud_rect(Rect::new(x, y, width, 2.0), [0.30, 0.075, 0.075]);
    frame.hud_rect(Rect::new(x, y + height - 2.0, width, 2.0), [0.12, 0.09, 0.09]);
    frame.hud_rect(Rect::new(x, y, 2.0, height), [0.12, 0.09, 0.09]);
    frame.hud_rect(Rect::new(x + width - 2.0, y, 2.0, height), [0.12, 0.09, 0.09]);
    frame.hud_rect(Rect::new(x + 8.0, y + 7.0, 20.0, 1.0), [0.39, 0.11, 0.09]);
    frame.hud_rect(Rect::new(x + width - 28.0, y + height - 8.0, 20.0, 1.0), [0.25, 0.10, 0.08]);
}

fn draw_menu_item(frame: &mut Frame, y: f32, selected: bool) {
    frame.hud_rect(Rect::new(322.0, y + 2.0, 316.0, 30.0), [0.012, 0.014, 0.018]);
    let pulse = 0.5 + 0.5 * (frame.time * 2.0).sin();
    let fill = if selected {
        [0.085 + pulse * 0.035, 0.045 + pulse * 0.025, 0.04 + pulse * 0.018]
    } else {
        [0.035, 0.038, 0.044]
    };
    frame.hud_rect(Rect::new(322.0, y, 316.0, 30.0), fill);
    frame.hud_rect(Rect::new(326.0, y + 2.0, 308.0, 1.0), [0.16, 0.12, 0.10]);
    if selected {
        frame.hud_rect(Rect::new(322.0, y, 3.0, 30.0), [0.75 + pulse * 0.25, 0.48 + pulse * 0.25, 0.18]);
        frame.hud_rect(Rect::new(635.0, y, 3.0, 30.0), [0.55, 0.16, 0.11]);
    }
}

/// Rows on the skin editor before BACK: player colour and design, monster colour and design.
const SKIN_ROWS: usize = 4;

/// How many things row `row` looks through. The colour rows have one extra, for your own.
fn skin_count(row: usize) -> usize {
    match row {
        0 => PLAYER_SKINS.len() + 1,
        2 => MONSTER_SKINS.len() + 1,
        _ => TEXTURES.len(),
    }
}

/// What has to be owned to wear the `index`th thing on row `row`.
fn skin_unlock(row: usize, index: u8) -> Unlock {
    match row {
        0 if usize::from(index) < PLAYER_SKINS.len() => Unlock::PlayerColor(index),
        2 if usize::from(index) < MONSTER_SKINS.len() => Unlock::MonsterColor(index),
        0 | 2 => Unlock::CustomColor,
        _ => Unlock::Pattern(index),
    }
}

/// Whether the `index`th thing on row `row` is what is being worn now.
fn skin_worn(skins: &SkinChoices, row: usize, index: u8) -> bool {
    match row {
        0 if usize::from(index) < PLAYER_SKINS.len() => !skins.player_custom && skins.player == index,
        0 => skins.player_custom,
        1 => skins.player_pattern == index,
        2 if usize::from(index) < MONSTER_SKINS.len() => !skins.monster_custom && skins.monster == index,
        2 => skins.monster_custom,
        _ => skins.monster_pattern == index,
    }
}

fn draw_skin_editor(frame: &mut Frame, menu: &Menu, skins: &SkinChoices, profile: &crate::profile::Profile, message: &str) {
    let x = SCREEN.x / 2.0;
    draw_panel(frame, 170.0, 40.0, 620.0, 465.0);
    menu_text(frame, "SKIN EDITOR", vec2(x, 76.0), 8.0, RED);
    menu_text(frame, "COLORS AND CUBE DESIGNS", vec2(x, 108.0), 2.0, TEXT);
    menu_text(frame, &format!("COINS {}", profile.coins), vec2(x, 126.0), 3.0, HIGHLIGHT);
    let labels = ["PLAYER COLOR", "PLAYER DESIGN", "MONSTER COLOR", "MONSTER DESIGN"];
    for (row, label) in labels.into_iter().enumerate() {
        let index = menu.view[row];
        let unlock = skin_unlock(row, index);
        let owned = profile.owns(unlock);
        let monster = row >= 2;
        let (worn_color, worn_pattern) = if monster {
            (skins.monster_color(), skins.monster_pattern)
        } else {
            (skins.player_color(), skins.player_pattern)
        };
        // The square shows the thing itself, in what you wear for the other half.
        let (color, pattern) = match row {
            0 if usize::from(index) < PLAYER_SKINS.len() => (PLAYER_SKINS[usize::from(index)].color, worn_pattern),
            2 if usize::from(index) < MONSTER_SKINS.len() => (MONSTER_SKINS[usize::from(index)].color, worn_pattern),
            0 | 2 => (rgb_to_color(if monster { skins.monster_rgb } else { skins.player_rgb }), worn_pattern),
            _ => (worn_color, index),
        };
        let (status, status_color) = if skin_worn(skins, row, index) && owned {
            ("WEARING".to_string(), GREEN)
        } else if owned {
            ("OWNED".to_string(), TEXT)
        } else {
            let price = unlock.price().unwrap_or(0);
            let shade = if profile.coins >= price { HIGHLIGHT } else { DIM };
            (format!("{price} COINS"), shade)
        };
        let y = 160.0 + row as f32 * 66.0;
        let selected = menu.selected == row;
        let fill = if selected { [0.10, 0.065, 0.055] } else { [0.04, 0.045, 0.052] };
        frame.hud_rect(Rect::new(230.0, y - 22.0, 500.0, 48.0), fill);
        frame.hud_rect(
            Rect::new(230.0, y - 22.0, if selected { 3.0 } else { 1.0 }, 48.0),
            if selected { HIGHLIGHT } else { [0.16, 0.13, 0.11] },
        );
        menu_text(frame, label, vec2(335.0, y - 8.0), 2.0, DIM);
        menu_text(frame, unlock.name(), vec2(335.0, y + 10.0), 3.0, if selected { HIGHLIGHT } else { TEXT });
        draw_patterned_square(frame, vec2(480.0, y + 1.0), 26.0, color, pattern, true);
        menu_text(frame, &status, vec2(625.0, y + 1.0), 3.0, status_color);
    }

    let back_color = if menu.selected == SKIN_ROWS { HIGHLIGHT } else { TEXT };
    menu_text(frame, "BACK", vec2(x, 430.0), 4.0, back_color);
    menu_text(frame, message, vec2(x, 460.0), 3.0, HIGHLIGHT);
    menu_text(frame, "LEFT RIGHT LOOK - ENTER BUY OR WEAR - ESC BACK", vec2(x, 485.0), 2.0, DIM);
}

fn draw_color_picker(frame: &mut Frame, menu: &Menu, skins: &SkinChoices, monster: bool) {
    let x = SCREEN.x / 2.0;
    let color = if monster { skins.monster_color() } else { skins.player_color() };
    let rgb = if monster { skins.monster_rgb } else { skins.player_rgb };
    let texture = if monster { skins.monster_pattern } else { skins.player_pattern };
    draw_panel(frame, 180.0, 80.0, 600.0, 380.0);
    menu_text(
        frame,
        if monster { "MONSTER COLOR" } else { "PLAYER COLOR" },
        vec2(x, 125.0),
        7.0,
        RED,
    );
    let channels = [
        ("RED", [0.95, 0.2, 0.18]),
        ("GREEN", [0.25, 0.9, 0.3]),
        ("BLUE", [0.25, 0.5, 1.0]),
    ];
    for (i, (name, tint)) in channels.into_iter().enumerate() {
        let y = 205.0 + i as f32 * 56.0;
        if menu.selected == i {
            frame.hud_rect(Rect::new(280.0, y - 17.0, 375.0, 36.0), [0.085, 0.055, 0.048]);
            frame.hud_rect(Rect::new(280.0, y - 17.0, 3.0, 36.0), HIGHLIGHT);
        }
        menu_text(frame, name, vec2(330.0, y), 3.0, if menu.selected == i { HIGHLIGHT } else { TEXT });
        frame.hud_rect(Rect::new(375.0, y - 5.0, 205.0, 10.0), [0.11, 0.12, 0.14]);
        frame.hud_rect(
            Rect::new(377.0, y - 3.0, 201.0 * f32::from(rgb[i]) / 255.0, 6.0),
            tint,
        );
        menu_text(frame, &format!("{:03}", rgb[i]), vec2(620.0, y), 3.0, TEXT);
    }
    draw_patterned_square(frame, vec2(705.0, 266.0), 48.0, color, texture, true);
    let back_color = if menu.selected == 3 { HIGHLIGHT } else { TEXT };
    menu_text(frame, "BACK", vec2(x, 420.0), 4.0, back_color);
    menu_text(frame, "UP/DOWN CHANNEL - LEFT/RIGHT ADJUST - ENTER BACK", vec2(x, 480.0), 2.0, DIM);
}

fn draw_controls(frame: &mut Frame, menu: &Menu, binds: &Binds) {
    let x = SCREEN.x / 2.0;
    let color = |i: usize| if i == menu.selected { HIGHLIGHT } else { [0.55, 0.53, 0.5] };
    menu_text(frame, "CONTROLS", vec2(x, 50.0), 8.0, RED);
    menu_text(frame, "KEYBOARD", vec2(500.0, 105.0), 3.0, DIM);
    menu_text(frame, "GAMEPAD", vec2(730.0, 105.0), 3.0, DIM);
    for (i, action) in ACTIONS.into_iter().enumerate() {
        let y = 140.0 + i as f32 * 36.0;
        menu_text(frame, &format!("{action:?}"), vec2(230.0, y), 4.0, color(i));
        let [keyboard, pad] = binds.get(action);
        menu_text(frame, &keyboard.label(), vec2(500.0, y), 4.0, color(i));
        menu_text(frame, &pad.label(), vec2(730.0, y), 4.0, color(i));
    }
    menu_text(frame, "RESET DEFAULTS", vec2(x, 405.0), 4.0, color(RESET));
    menu_text(frame, "BACK", vec2(x, 441.0), 4.0, color(BACK));
    let hint = if menu.waiting {
        "PRESS A KEY OR BUTTON - ESC OR START CANCELS"
    } else {
        "ENTER OR A TO CHANGE - ESC OR B TO GO BACK"
    };
    menu_text(frame, hint, vec2(x, 505.0), 3.0, TEXT);
}
