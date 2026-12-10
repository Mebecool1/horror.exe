//! The story. One realm of the backrooms, ten levels, and a note to find on each.
//!
//! The HUD font only has A-Z, 0-9 and the hyphen, so everything here is written in capitals
//! with no other punctuation. Lines are kept short enough to fit the panel at scale 3.

/// A note lying on the floor of a built-in level. Walking over it shows its lines to everyone.
pub struct Note {
    pub level: u8,
    pub pos: (f32, f32),
    pub lines: &'static [&'static str],
}

/// How long a note or the intro stays on screen.
pub const NOTE_SECONDS: f32 = 9.0;

/// Shown once when a game starts on level 1.
pub const INTRO: &[&str] = &[
    "YOU WENT DOWN THE SLIDE",
    "IT NEVER LET YOU OUT AT THE BOTTOM",
    "THEN CAME A DOOR AND THIS DARK PLACE",
    "FIND THE KEYS - FIND THE DOOR",
];

/// Shown on the win screen, after the tenth door.
pub const ENDING: &[&str] = &["THE LAST DOOR OPENS", "ONTO A LIGHT YOU HAVE NEVER SEEN HERE"];

pub const NOTES: [Note; 10] = [
    Note { level: 1, pos: (60.0, 540.0), lines: &["THE SLIDE JUST KEPT GOING", "I STOPPED SCREAMING AFTER A WHILE"] },
    Note { level: 2, pos: (110.0, 600.0), lines: &["THERE WAS A DOOR", "I THOUGHT A DOOR MEANT OUT"] },
    Note { level: 3, pos: (700.0, 470.0), lines: &["IT HEARD ME RUNNING", "WALK - PLEASE WALK"] },
    Note { level: 4, pos: (800.0, 540.0), lines: &["EVERY ROOM LOOKS THE SAME", "BECAUSE IT IS THE SAME ROOM"] },
    Note {
        level: 5,
        pos: (1200.0, 300.0),
        lines: &["TURN THE LIGHT OFF WHEN YOU HEAR IT", "IT ONLY KNOWS WHERE YOU ARE", "IF YOU SHOW IT"],
    },
    Note {
        level: 6,
        pos: (520.0, 720.0),
        lines: &["I COULD HEAR IT BREATHING", "ON THE OTHER SIDE OF THE WALL", "I DID NOT GO FURTHER"],
    },
    Note { level: 7, pos: (1130.0, 280.0), lines: &["THERE ARE TWO OF THEM", "OR THERE IS ONE AND IT IS VERY FAST"] },
    Note {
        level: 8,
        pos: (1295.0, 1145.0),
        lines: &["THE DOORS ARE NOT EXITS", "THEY ARE A WAY OF MAKING YOU WALK MORE"],
    },
    Note { level: 9, pos: (2650.0, 120.0), lines: &["THEY ARE ALL AWAKE NOW", "WHATEVER I DID THEY KNOW"] },
    Note {
        level: 10,
        pos: (2590.0, 570.0),
        lines: &[
            "IF YOU ARE READING THIS",
            "YOU MADE IT FURTHER THAN I DID",
            "IT DOES NOT GET EASIER",
            "IT JUST GETS DIFFERENT",
        ],
    },
];

pub fn note(level: u8) -> Option<&'static Note> {
    NOTES.iter().find(|note| note.level == level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{LEVELS, Level};

    fn drawable(line: &str) -> bool {
        line.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-' || c == ' ')
    }

    #[test]
    fn every_level_has_one_note_the_font_can_draw() {
        for level in 1..=LEVELS {
            assert!(note(level).is_some(), "level {level} has no note");
        }
        let all = NOTES.iter().flat_map(|n| n.lines).chain(INTRO).chain(ENDING);
        for line in all {
            assert!(drawable(line), "cannot draw {line:?}");
            // Wider than this would run off a 960 wide screen at scale 3.
            assert!(line.len() <= 60, "too long: {line:?}");
        }
    }

    #[test]
    fn notes_lie_on_floor_a_player_can_walk_to() {
        for level in 1..=LEVELS {
            let map = Level::number(level).unwrap();
            let world = map.world();
            let reach = map.reach(&world);
            let at = note(level).unwrap().pos;
            assert!(reach.contains(&world, renderscythe::vec2(at.0, at.1)), "level {level} note is out of reach");
        }
    }
}
