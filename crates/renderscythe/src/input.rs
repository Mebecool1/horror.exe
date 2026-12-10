//! Keyboard, mouse and gamepad state, plus rebindable inputs.

use glam::Vec2;
use std::collections::HashSet;
pub use gilrs::Button as PadButton;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;

/// Any single thing that can be bound to an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Binding {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(PadButton),
}

macro_rules! table {
    ($name:ident, $type:ident, [$($variant:ident),* $(,)?]) => {
        const $name: &[($type, &str)] = &[$(($type::$variant, stringify!($variant))),*];
    };
}

table!(KEYS, KeyCode, [
    KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
    KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Digit0, Digit1, Digit2,
    Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, ArrowUp, ArrowDown, ArrowLeft,
    ArrowRight, Space, Enter, Tab, Backspace, CapsLock, ShiftLeft, ShiftRight, ControlLeft,
    ControlRight, AltLeft, AltRight, Comma, Period, Slash, Semicolon, Quote, BracketLeft,
    BracketRight, Backslash, Minus, Equal, Backquote,
]);
table!(MICE, MouseButton, [Left, Right, Middle, Back, Forward]);
table!(PADS, PadButton, [
    South, East, North, West, C, Z, LeftTrigger, LeftTrigger2, RightTrigger, RightTrigger2,
    Select, Start, Mode, LeftThumb, RightThumb, DPadUp, DPadDown, DPadLeft, DPadRight,
]);

fn name_of<T: PartialEq + Copy>(table: &[(T, &'static str)], value: T) -> Option<&'static str> {
    table.iter().find(|(v, _)| *v == value).map(|&(_, n)| n)
}

fn value_of<T: Copy>(table: &[(T, &str)], name: &str) -> Option<T> {
    table.iter().find(|(_, n)| *n == name).map(|&(v, _)| v)
}

impl Binding {
    /// Stable text form for config files, e.g. `key:KeyW`. `None` if it cannot be bound.
    pub fn to_config(self) -> Option<String> {
        Some(match self {
            Binding::Key(k) => format!("key:{}", name_of(KEYS, k)?),
            Binding::Mouse(b) => format!("mouse:{}", name_of(MICE, b)?),
            Binding::Pad(b) => format!("pad:{}", name_of(PADS, b)?),
        })
    }

    pub fn from_config(text: &str) -> Option<Self> {
        let (kind, name) = text.split_once(':')?;
        match kind {
            "key" => value_of(KEYS, name).map(Binding::Key),
            "mouse" => value_of(MICE, name).map(Binding::Mouse),
            "pad" => value_of(PADS, name).map(Binding::Pad),
            _ => None,
        }
    }

    /// Short label for menus.
    pub fn label(self) -> String {
        match self {
            Binding::Key(k) => {
                let name = name_of(KEYS, k).unwrap_or("UNKNOWN");
                name.trim_start_matches("Key").trim_start_matches("Digit").to_uppercase()
            }
            Binding::Mouse(b) => format!("MOUSE {}", name_of(MICE, b).unwrap_or("OTHER")).to_uppercase(),
            Binding::Pad(b) => match b {
                PadButton::South => "A".into(),
                PadButton::East => "B".into(),
                PadButton::West => "X".into(),
                PadButton::North => "Y".into(),
                PadButton::LeftTrigger => "LB".into(),
                PadButton::LeftTrigger2 => "LT".into(),
                PadButton::RightTrigger => "RB".into(),
                PadButton::RightTrigger2 => "RT".into(),
                other => name_of(PADS, other).unwrap_or("UNKNOWN").to_uppercase(),
            },
        }
    }
}

/// "Pressed" is true for exactly one update.
#[derive(Default)]
pub struct Input {
    held: Vec<Binding>,
    pressed: HashSet<Binding>,
    order: Vec<Binding>,
    /// Mouse position in world units.
    pub mouse: Vec2,
    /// Gamepad sticks, each up to length 1, with y pointing down like the screen.
    pub left_stick: Vec2,
    pub right_stick: Vec2,
}

impl Input {
    pub fn held(&self, binding: Binding) -> bool {
        self.held.contains(&binding)
    }

    pub fn just_pressed(&self, binding: Binding) -> bool {
        self.pressed.contains(&binding)
    }

    /// The first thing pressed since the last update, for "press a key to bind".
    pub fn any_pressed(&self) -> Option<Binding> {
        self.order.first().copied()
    }

    pub fn down(&self, key: KeyCode) -> bool {
        self.held(Binding::Key(key))
    }

    pub fn pressed(&self, key: KeyCode) -> bool {
        self.just_pressed(Binding::Key(key))
    }

    /// Press or release an input. The window does this for real input, and tests can do it
    /// to drive a game without one.
    pub fn set(&mut self, binding: Binding, down: bool) {
        if !down {
            self.held.retain(|&b| b != binding);
        } else if !self.held(binding) {
            self.held.push(binding);
            self.pressed.insert(binding);
            self.order.push(binding);
        }
    }

    pub(crate) fn end_update(&mut self) {
        self.pressed.clear();
        self.order.clear();
    }

    /// Forget keyboard and mouse state, e.g. when the window loses focus.
    pub(crate) fn release_all(&mut self) {
        self.held.retain(|b| matches!(b, Binding::Pad(_)));
    }

    pub(crate) fn release_pad(&mut self) {
        self.held.retain(|b| !matches!(b, Binding::Pad(_)));
        self.left_stick = Vec2::ZERO;
        self.right_stick = Vec2::ZERO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_survive_a_round_trip() {
        for binding in [
            Binding::Key(KeyCode::ShiftLeft),
            Binding::Mouse(MouseButton::Left),
            Binding::Pad(PadButton::RightTrigger2),
        ] {
            assert_eq!(Binding::from_config(&binding.to_config().unwrap()), Some(binding));
        }
        assert_eq!(Binding::from_config("key:Nope"), None);
        assert_eq!(Binding::Key(KeyCode::KeyW).label(), "W");
    }

    #[test]
    fn pressed_lasts_one_update() {
        let mut input = Input::default();
        let a = Binding::Pad(PadButton::South);
        input.set(a, true);
        assert!(input.just_pressed(a) && input.held(a));
        input.end_update();
        assert!(!input.just_pressed(a) && input.held(a));
    }
}
