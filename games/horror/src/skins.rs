//! Colours and cube designs for players and the monster, what they cost in coins, and the
//! choices kept on this machine. Which ones you own is in `profile`.

use crate::PLAYER_COLORS;
use crate::custom::config_dir;
use crate::profile::Profile;
use renderscythe::{Color, Frame, Rect, Vec2, vec2};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub struct Skin {
    pub name: &'static str,
    pub color: Color,
    /// In coins. The first of each list is free.
    pub price: u32,
}

/// The first one takes the colour of your place in the game, as players always have.
pub const PLAYER_SKINS: [Skin; 8] = [
    Skin { name: "CLASSIC", color: [0.8, 0.8, 0.85], price: 0 },
    Skin { name: "MINT", color: [0.35, 0.85, 0.4], price: 30 },
    Skin { name: "BLUE", color: [0.35, 0.55, 0.95], price: 30 },
    Skin { name: "VIOLET", color: [0.72, 0.38, 0.9], price: 60 },
    Skin { name: "CYAN", color: [0.25, 0.85, 0.9], price: 60 },
    Skin { name: "ROSE", color: [0.95, 0.35, 0.55], price: 90 },
    Skin { name: "ORANGE", color: [1.0, 0.5, 0.18], price: 120 },
    Skin { name: "GOLD", color: [0.95, 0.8, 0.25], price: 200 },
];

pub const MONSTER_SKINS: [Skin; 6] = [
    Skin { name: "CRIMSON", color: [0.9, 0.08, 0.08], price: 0 },
    Skin { name: "VIOLET", color: [0.5, 0.2, 0.9], price: 40 },
    Skin { name: "TOXIC", color: [0.35, 0.9, 0.16], price: 60 },
    Skin { name: "AMBER", color: [1.0, 0.5, 0.08], price: 80 },
    Skin { name: "FROST", color: [0.25, 0.7, 1.0], price: 100 },
    Skin { name: "PINK", color: [1.0, 0.12, 0.48], price: 120 },
];

/// Mixing your own colour with the colour picker is bought once, for everyone.
pub const CUSTOM_PRICE: u32 = 500;

pub struct Texture {
    pub name: &'static str,
    pub price: u32,
    cells: [&'static str; 5],
}

pub const TEXTURES: [Texture; 16] = [
    Texture { name: "CLASSIC", price: 0, cells: [".....", ".....", ".....", ".....", "....."] },
    Texture { name: "DIAMOND", price: 40, cells: ["..#..", ".###.", "#####", ".###.", "..#.."] },
    Texture { name: "LIGHTNING", price: 60, cells: ["##...", "###..", ".###.", "..###", "...##"] },
    Texture { name: "CHECKER", price: 60, cells: ["#.#.#", ".#.#.", "#.#.#", ".#.#.", "#.#.#"] },
    Texture { name: "CROSS", price: 80, cells: ["..#..", "..#..", "#####", "..#..", "..#.."] },
    Texture { name: "CIRCUIT", price: 100, cells: ["##..#", "#.#.#", "#...#", "#.#.#", "#..##"] },
    Texture { name: "CHEVRON", price: 100, cells: ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"] },
    Texture { name: "SPOTS", price: 120, cells: ["#...#", ".....", "..#..", ".....", "#...#"] },
    Texture { name: "ARROW", price: 140, cells: ["..#..", ".###.", "#####", "..#..", "..#.."] },
    Texture { name: "WAVE", price: 160, cells: ["#....", ".##..", "...##", "..##.", "....#"] },
    Texture { name: "TARGET", price: 180, cells: ["#####", "#...#", "#.#.#", "#...#", "#####"] },
    Texture { name: "HEART", price: 220, cells: [".#.#.", "#####", ".###.", "..#..", "....."] },
    Texture { name: "X-MARK", price: 240, cells: ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"] },
    Texture { name: "STAR", price: 300, cells: ["..#..", ".###.", "#####", ".###.", "#...#"] },
    Texture { name: "PIXEL", price: 350, cells: ["##.##", "##.##", "..#..", "##.##", "##.##"] },
    Texture { name: "CROWN", price: 400, cells: ["#.#.#", "#####", "##.##", "#...#", "....."] },
];

/// One thing in the skin editor that has to be bought before it can be worn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unlock {
    PlayerColor(u8),
    MonsterColor(u8),
    /// Cube designs are shared: buy one and both your cube and the monster can wear it.
    Pattern(u8),
    CustomColor,
}

impl Unlock {
    /// `None` for something that does not exist.
    pub fn price(self) -> Option<u32> {
        match self {
            Unlock::PlayerColor(i) => PLAYER_SKINS.get(usize::from(i)).map(|s| s.price),
            Unlock::MonsterColor(i) => MONSTER_SKINS.get(usize::from(i)).map(|s| s.price),
            Unlock::Pattern(i) => TEXTURES.get(usize::from(i)).map(|t| t.price),
            Unlock::CustomColor => Some(CUSTOM_PRICE),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Unlock::PlayerColor(i) => PLAYER_SKINS.get(usize::from(i)).map_or("", |s| s.name),
            Unlock::MonsterColor(i) => MONSTER_SKINS.get(usize::from(i)).map_or("", |s| s.name),
            Unlock::Pattern(i) => TEXTURES.get(usize::from(i)).map_or("", |t| t.name),
            Unlock::CustomColor => "CUSTOM",
        }
    }
}

/// How one player looks, as it crosses the network. Only for drawing, so the host takes
/// whatever a friend sends and just keeps it in range.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub color: u8,
    pub pattern: u8,
    pub custom: bool,
    pub rgb: [u8; 3],
}

impl Look {
    pub fn clamped(self) -> Look {
        Look {
            color: self.color.min((PLAYER_SKINS.len() - 1) as u8),
            pattern: self.pattern.min((TEXTURES.len() - 1) as u8),
            ..self
        }
    }

    /// The first colour is the one of your place in the game, so friends can be told apart.
    pub fn color(&self, slot: usize) -> Color {
        if self.custom {
            rgb_to_color(self.rgb)
        } else if self.color == 0 {
            PLAYER_COLORS[slot.min(PLAYER_COLORS.len() - 1)]
        } else {
            PLAYER_SKINS[usize::from(self.color).min(PLAYER_SKINS.len() - 1)].color
        }
    }
}

pub fn draw_patterned_square(frame: &mut Frame, centre: Vec2, size: f32, color: Color, pattern: u8, hud: bool) {
    let origin = centre - Vec2::splat(size / 2.0);
    let draw_rect = |frame: &mut Frame, rect, color| {
        if hud {
            frame.hud_rect(rect, color);
        } else {
            frame.rect(rect, color);
        }
    };
    let border = (size / 12.0).max(1.0);
    let inner_origin = origin + Vec2::splat(border);
    let inner_size = size - border * 2.0;
    let texture = &TEXTURES[usize::from(pattern) % TEXTURES.len()];
    let brightness = color[0] * 0.299 + color[1] * 0.587 + color[2] * 0.114;
    let outline = [color[0] * 0.3, color[1] * 0.3, color[2] * 0.3];
    let shade = if brightness > 0.38 {
        [color[0] * 0.46, color[1] * 0.46, color[2] * 0.46]
    } else {
        [(color[0] + 0.22).min(1.0), (color[1] + 0.22).min(1.0), (color[2] + 0.22).min(1.0)]
    };
    draw_rect(frame, Rect { pos: origin, size: Vec2::splat(size) }, outline);
    draw_rect(frame, Rect { pos: inner_origin, size: Vec2::splat(inner_size) }, color);

    let pixel = inner_size / 5.0;
    for (y, row) in texture.cells.iter().enumerate() {
        for (x, cell) in row.bytes().enumerate() {
            if cell == b'#' {
                draw_rect(
                    frame,
                    Rect { pos: inner_origin + vec2(x as f32, y as f32) * pixel, size: Vec2::splat(pixel) },
                    shade,
                );
            }
        }
    }
}

/// What you wear and what the monster wears on your screen, kept on this machine.
pub struct SkinChoices {
    pub player: u8,
    pub player_pattern: u8,
    pub player_custom: bool,
    pub player_rgb: [u8; 3],
    pub monster: u8,
    pub monster_pattern: u8,
    pub monster_custom: bool,
    pub monster_rgb: [u8; 3],
    path: Option<PathBuf>,
}

impl Default for SkinChoices {
    fn default() -> Self {
        SkinChoices {
            player: 0,
            player_pattern: 0,
            player_custom: false,
            player_rgb: color_to_rgb(PLAYER_SKINS[0].color),
            monster: 0,
            monster_pattern: 0,
            monster_custom: false,
            monster_rgb: color_to_rgb(MONSTER_SKINS[0].color),
            path: None,
        }
    }
}

impl SkinChoices {
    /// What we tell the host and our friends about how we look.
    pub fn look(&self) -> Look {
        Look { color: self.player, pattern: self.player_pattern, custom: self.player_custom, rgb: self.player_rgb }
    }

    pub fn player_color(&self) -> Color {
        if self.player_custom {
            rgb_to_color(self.player_rgb)
        } else {
            PLAYER_SKINS[usize::from(self.player)].color
        }
    }

    pub fn monster_color(&self) -> Color {
        if self.monster_custom {
            rgb_to_color(self.monster_rgb)
        } else {
            MONSTER_SKINS[usize::from(self.monster)].color
        }
    }

    pub fn player_color_rgb(&self) -> [u8; 3] {
        if self.player_custom { self.player_rgb } else { color_to_rgb(PLAYER_SKINS[usize::from(self.player)].color) }
    }

    pub fn monster_color_rgb(&self) -> [u8; 3] {
        if self.monster_custom { self.monster_rgb } else { color_to_rgb(MONSTER_SKINS[usize::from(self.monster)].color) }
    }

    /// Takes off anything that is not yours, so a hand-edited file buys nothing.
    pub fn enforce(&mut self, profile: &Profile) {
        if !profile.owns(Unlock::PlayerColor(self.player)) {
            self.player = 0;
        }
        if !profile.owns(Unlock::MonsterColor(self.monster)) {
            self.monster = 0;
        }
        if !profile.owns(Unlock::Pattern(self.player_pattern)) {
            self.player_pattern = 0;
        }
        if !profile.owns(Unlock::Pattern(self.monster_pattern)) {
            self.monster_pattern = 0;
        }
        if !profile.owns(Unlock::CustomColor) {
            self.player_custom = false;
            self.monster_custom = false;
        }
    }

    /// `<config>/horror/skins.txt`, read if it is there.
    pub fn load() -> Self {
        let mut choices = SkinChoices {
            path: config_dir().map(|c| c.join("horror").join("skins.txt")),
            ..Self::default()
        };
        if let Some(text) = choices.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            for line in text.lines() {
                let Some((name, value)) = line.trim().split_once('=') else { continue };
                match name {
                    "player_rgb" => choices.player_rgb = parse_rgb(value).unwrap_or(choices.player_rgb),
                    "monster_rgb" => choices.monster_rgb = parse_rgb(value).unwrap_or(choices.monster_rgb),
                    _ => {
                        let Ok(index) = value.parse::<u8>() else { continue };
                        match name {
                            "player" if usize::from(index) < PLAYER_SKINS.len() => choices.player = index,
                            "player_pattern" if usize::from(index) < TEXTURES.len() => choices.player_pattern = index,
                            "monster" if usize::from(index) < MONSTER_SKINS.len() => choices.monster = index,
                            "monster_pattern" if usize::from(index) < TEXTURES.len() => choices.monster_pattern = index,
                            "player_custom" => choices.player_custom = index != 0,
                            "monster_custom" => choices.monster_custom = index != 0,
                            _ => {}
                        }
                    }
                }
            }
        }
        choices
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        let text = format!(
            "player={}\nplayer_pattern={}\nplayer_custom={}\nplayer_rgb={},{},{}\nmonster={}\nmonster_pattern={}\nmonster_custom={}\nmonster_rgb={},{},{}\n",
            self.player,
            self.player_pattern,
            u8::from(self.player_custom),
            self.player_rgb[0],
            self.player_rgb[1],
            self.player_rgb[2],
            self.monster,
            self.monster_pattern,
            u8::from(self.monster_custom),
            self.monster_rgb[0],
            self.monster_rgb[1],
            self.monster_rgb[2],
        );
        let result = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, text));
        if let Err(e) = result {
            eprintln!("could not save skins to {}: {e}", path.display());
        }
    }
}

pub fn rgb_to_color(rgb: [u8; 3]) -> Color {
    rgb.map(|channel| f32::from(channel) / 255.0)
}

fn color_to_rgb(color: Color) -> [u8; 3] {
    color.map(|channel| (channel * 255.0).round() as u8)
}

fn parse_rgb(value: &str) -> Option<[u8; 3]> {
    let mut channels = value.split(',');
    let red = channels.next()?.parse().ok()?;
    let green = channels.next()?.parse().ok()?;
    let blue = channels.next()?.parse().ok()?;
    if channels.next().is_some() {
        return None;
    }
    Some([red, green, blue])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_of_each_list_is_free_and_the_lists_fit_in_32_bits() {
        assert_eq!(PLAYER_SKINS[0].price, 0);
        assert_eq!(MONSTER_SKINS[0].price, 0);
        assert_eq!(TEXTURES[0].price, 0);
        assert!(PLAYER_SKINS.len() < 32 && MONSTER_SKINS.len() < 32 && TEXTURES.len() < 32);
        assert!(CUSTOM_PRICE > 0);
    }

    #[test]
    fn names_are_unique_and_drawable() {
        for names in [
            PLAYER_SKINS.iter().map(|s| s.name).collect::<Vec<_>>(),
            MONSTER_SKINS.iter().map(|s| s.name).collect::<Vec<_>>(),
            TEXTURES.iter().map(|t| t.name).collect::<Vec<_>>(),
        ] {
            let mut sorted = names.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), names.len());
            for name in names {
                assert!(name.chars().all(|c| c.is_ascii_uppercase() || c == '-'), "the font cannot draw {name}");
            }
        }
    }

    #[test]
    fn classic_keeps_the_colour_of_your_place_and_the_others_do_not() {
        for slot in 0..4 {
            assert_eq!(Look::default().color(slot), PLAYER_COLORS[slot]);
            let mint = Look { color: 1, ..Look::default() };
            assert_eq!(mint.color(slot), PLAYER_SKINS[1].color);
            let mixed = Look { custom: true, rgb: [255, 0, 0], ..Look::default() };
            assert_eq!(mixed.color(slot), [1.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn junk_from_a_friend_is_kept_in_range() {
        let look = Look { color: 250, pattern: 250, custom: false, rgb: [0; 3] }.clamped();
        assert_eq!(usize::from(look.color), PLAYER_SKINS.len() - 1);
        assert_eq!(usize::from(look.pattern), TEXTURES.len() - 1);
        assert_eq!(Look::default().color(99), PLAYER_COLORS[3]);
    }

    #[test]
    fn unlocks_have_prices_only_when_they_exist() {
        assert_eq!(Unlock::PlayerColor(1).price(), Some(PLAYER_SKINS[1].price));
        assert_eq!(Unlock::Pattern(2).price(), Some(TEXTURES[2].price));
        assert_eq!(Unlock::CustomColor.price(), Some(CUSTOM_PRICE));
        assert_eq!(Unlock::MonsterColor(99).price(), None);
    }

    #[test]
    fn enforcing_takes_off_what_is_not_yours() {
        let mut choices = SkinChoices { player: 3, player_pattern: 5, monster_custom: true, ..SkinChoices::default() };
        choices.enforce(&Profile::default());
        assert_eq!((choices.player, choices.player_pattern, choices.monster_custom), (0, 0, false));
    }
}
