//! Which input does what, and the file that remembers it.

use renderscythe::*;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Sprint,
    Flashlight,
    Shoot,
}

pub const ACTIONS: [Action; 7] = [
    Action::Up,
    Action::Down,
    Action::Left,
    Action::Right,
    Action::Sprint,
    Action::Flashlight,
    Action::Shoot,
];

/// Each action has one keyboard or mouse input and one gamepad button.
pub struct Binds {
    slots: [[Binding; 2]; 7],
    /// Where changes are saved. `None` keeps them in memory only.
    path: Option<PathBuf>,
}

impl Default for Binds {
    fn default() -> Self {
        use Binding::{Key, Mouse, Pad};
        Binds {
            slots: [
                [Key(KeyCode::KeyW), Pad(PadButton::DPadUp)],
                [Key(KeyCode::KeyS), Pad(PadButton::DPadDown)],
                [Key(KeyCode::KeyA), Pad(PadButton::DPadLeft)],
                [Key(KeyCode::KeyD), Pad(PadButton::DPadRight)],
                [Key(KeyCode::ShiftLeft), Pad(PadButton::LeftTrigger2)],
                [Key(KeyCode::KeyF), Pad(PadButton::North)],
                [Mouse(MouseButton::Left), Pad(PadButton::RightTrigger2)],
            ],
            path: None,
        }
    }
}

impl Binds {
    pub fn get(&self, action: Action) -> [Binding; 2] {
        self.slots[action as usize]
    }

    pub fn held(&self, input: &Input, action: Action) -> bool {
        self.get(action).iter().any(|&b| input.held(b))
    }

    pub fn pressed(&self, input: &Input, action: Action) -> bool {
        self.get(action).iter().any(|&b| input.just_pressed(b))
    }

    /// Bind an input. If another action was using it, the two swap.
    pub fn set(&mut self, action: Action, binding: Binding) {
        // Pause inputs are reserved.
        let reserved = [Binding::Key(KeyCode::Escape), Binding::Pad(PadButton::Start)];
        if reserved.contains(&binding) || binding.to_config().is_none() {
            return;
        }
        let slot = usize::from(matches!(binding, Binding::Pad(_)));
        let old = self.slots[action as usize][slot];
        for other in &mut self.slots {
            if other[slot] == binding {
                other[slot] = old;
            }
        }
        self.slots[action as usize][slot] = binding;
        self.save();
    }

    pub fn reset(&mut self) {
        self.slots = Binds::default().slots;
        self.save();
    }

    fn to_text(&self) -> String {
        ACTIONS
            .iter()
            .flat_map(|&a| self.get(a).map(|b| (a, b)))
            .filter_map(|(a, b)| Some(format!("{a:?}={}\n", b.to_config()?)))
            .collect()
    }

    /// Unknown or broken lines are ignored, leaving the default.
    fn apply_text(&mut self, text: &str) {
        for line in text.lines() {
            let Some((name, value)) = line.trim().split_once('=') else { continue };
            let action = ACTIONS.into_iter().find(|a| format!("{a:?}") == name);
            if let (Some(action), Some(binding)) = (action, Binding::from_config(value)) {
                let slot = usize::from(matches!(binding, Binding::Pad(_)));
                self.slots[action as usize][slot] = binding;
            }
        }
    }

    /// Read `~/.config/horror/binds.txt` (or under `$XDG_CONFIG_HOME`).
    pub fn load() -> Self {
        let mut binds = Binds {
            path: crate::custom::config_dir().map(|c| c.join("horror").join("binds.txt")),
            ..Binds::default()
        };
        if let Some(text) = binds.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            binds.apply_text(&text);
        }
        binds
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(path, self.to_text()));
        if let Err(e) = result {
            eprintln!("could not save key binds to {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebinding_swaps_conflicts_and_survives_saving() {
        let mut binds = Binds::default();
        binds.set(Action::Flashlight, Binding::Key(KeyCode::KeyW));
        assert_eq!(binds.get(Action::Flashlight)[0], Binding::Key(KeyCode::KeyW));
        assert_eq!(binds.get(Action::Up)[0], Binding::Key(KeyCode::KeyF));
        binds.set(Action::Up, Binding::Key(KeyCode::Escape));
        assert_eq!(binds.get(Action::Up)[0], Binding::Key(KeyCode::KeyF));

        let mut loaded = Binds::default();
        loaded.apply_text(&format!("{}junk\nUp=key:Nope\n", binds.to_text()));
        for action in ACTIONS {
            assert_eq!(loaded.get(action), binds.get(action));
        }
    }
}
