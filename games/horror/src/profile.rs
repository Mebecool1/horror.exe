//! What you keep between runs: your coins, the skin colours and designs you have bought, and
//! the difficulty you chose. One small text file next to the key binds, written as soon as anything changes.

use crate::custom::config_dir;
use crate::difficulty::Difficulty;
use crate::level::LEVELS;
use crate::skins::{MONSTER_SKINS, PLAYER_SKINS, TEXTURES, Unlock};
use std::path::PathBuf;

/// More than anyone will ever earn, so the number can never overflow or fill the screen.
pub const MAX_COINS: u32 = 9_999_999;

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub coins: u32,
    pub difficulty: Difficulty,
    /// The built-in level a game starts on: the furthest one reached since the game was last
    /// beaten. Beating the last level sends it back to 1.
    pub checkpoint: u8,
    /// The furthest built-in level ever reached playing solo. Never goes back, not even when
    /// the game is beaten and started again. It is how far a host may start a coop game.
    pub best: u8,
    /// One bit per colour that is yours. The first of each list always is.
    player_colors: u32,
    monster_colors: u32,
    /// One bit per cube design, for you and the monster both.
    patterns: u32,
    /// The colour picker has been bought.
    custom_color: bool,
    /// Where it is kept. With none, nothing is saved (tests use this).
    path: Option<PathBuf>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            coins: 0,
            difficulty: Difficulty::Normal,
            checkpoint: 1,
            best: 1,
            player_colors: 1,
            monster_colors: 1,
            patterns: 1,
            custom_color: false,
            path: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Purchase {
    Bought,
    AlreadyOwned,
    /// This many more coins are needed.
    NeedMore(u32),
}

impl Profile {
    /// `<config>/horror/profile.txt`, read if it is there.
    pub fn open() -> Self {
        Self::from_path(config_dir().map(|c| c.join("horror").join("profile.txt")))
    }

    pub fn from_path(path: Option<PathBuf>) -> Self {
        let mut profile = Profile { path, ..Profile::default() };
        if let Some(text) = profile.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            profile.parse(&text);
        }
        profile.best = profile.best.max(profile.checkpoint);
        profile
    }

    /// Lines it does not understand are skipped, so a damaged file loses only what is damaged.
    fn parse(&mut self, text: &str) {
        let bits = |numbers: &[&str], count: usize| {
            numbers
                .iter()
                .filter_map(|n| n.parse::<u8>().ok())
                .filter(|&n| usize::from(n) < count)
                .fold(0u32, |all, n| all | 1 << n)
        };
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(name) = words.next() else { continue };
            let rest: Vec<&str> = words.collect();
            match (name, rest.as_slice()) {
                ("coins", [n]) => self.coins = n.parse::<u32>().unwrap_or(0).min(MAX_COINS),
                ("checkpoint", [n]) => self.checkpoint = n.parse::<u8>().unwrap_or(1).clamp(1, LEVELS),
                ("best", [n]) => self.best = n.parse::<u8>().unwrap_or(1).clamp(1, LEVELS),
                ("difficulty", [d]) => self.difficulty = Difficulty::from_name(d).unwrap_or_default(),
                ("player_colors", numbers) => self.player_colors |= bits(numbers, PLAYER_SKINS.len()),
                ("monster_colors", numbers) => self.monster_colors |= bits(numbers, MONSTER_SKINS.len()),
                ("patterns", numbers) => self.patterns |= bits(numbers, TEXTURES.len()),
                ("custom_color", [n]) => self.custom_color = *n == "1",
                _ => {}
            }
        }
    }

    pub fn to_text(&self) -> String {
        let list = |bits: u32, count: usize| {
            (0..count).filter(|i| bits & (1 << i) != 0).map(|i| i.to_string()).collect::<Vec<_>>().join(" ")
        };
        format!(
            "coins {}\ndifficulty {}\ncheckpoint {}\nbest {}\nplayer_colors {}\nmonster_colors {}\npatterns {}\ncustom_color {}\n",
            self.coins,
            self.difficulty.name().to_lowercase(),
            self.checkpoint,
            self.best,
            list(self.player_colors, PLAYER_SKINS.len()),
            list(self.monster_colors, MONSTER_SKINS.len()),
            list(self.patterns, TEXTURES.len()),
            u8::from(self.custom_color),
        )
    }

    /// Written to a side file first, so a crash half way never loses your coins.
    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        let side = path.with_extension("tmp");
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&side, self.to_text()))
            .and_then(|()| std::fs::rename(&side, path));
        if let Err(e) = result {
            eprintln!("could not save {}: {e}", path.display());
        }
    }

    pub fn owns(&self, unlock: Unlock) -> bool {
        let (bits, index, count) = match unlock {
            Unlock::PlayerColor(i) => (self.player_colors, i, PLAYER_SKINS.len()),
            Unlock::MonsterColor(i) => (self.monster_colors, i, MONSTER_SKINS.len()),
            Unlock::Pattern(i) => (self.patterns, i, TEXTURES.len()),
            Unlock::CustomColor => return self.custom_color,
        };
        usize::from(index) < count && bits & (1 << index) != 0
    }

    /// Remember the level reached. Saved only when it changes.
    pub fn set_checkpoint(&mut self, level: u8) {
        let level = level.clamp(1, LEVELS);
        if level != self.checkpoint || level > self.best {
            self.checkpoint = level;
            self.best = self.best.max(level);
            self.save();
        }
    }

    /// The game was beaten: the next one starts from the beginning, but the whole game has
    /// been reached, so a host may start a coop game anywhere.
    pub fn finish_game(&mut self) {
        if self.checkpoint != 1 || self.best != LEVELS {
            self.checkpoint = 1;
            self.best = LEVELS;
            self.save();
        }
    }

    pub fn earn(&mut self, coins: u32) {
        self.coins = self.coins.saturating_add(coins).min(MAX_COINS);
        self.save();
    }

    /// Pay for something. It is yours for good afterwards.
    pub fn buy(&mut self, unlock: Unlock) -> Purchase {
        if self.owns(unlock) {
            return Purchase::AlreadyOwned;
        }
        let Some(price) = unlock.price() else { return Purchase::AlreadyOwned };
        if self.coins < price {
            return Purchase::NeedMore(price - self.coins);
        }
        self.coins -= price;
        match unlock {
            Unlock::PlayerColor(i) => self.player_colors |= 1 << i,
            Unlock::MonsterColor(i) => self.monster_colors |= 1 << i,
            Unlock::Pattern(i) => self.patterns |= 1 << i,
            Unlock::CustomColor => self.custom_color = true,
        }
        self.save();
        Purchase::Bought
    }

    /// Everything is yours. For the dev build, to test the editor.
    #[cfg(feature = "dev")]
    pub fn unlock_all(&mut self) {
        self.player_colors = (1 << PLAYER_SKINS.len()) - 1;
        self.monster_colors = (1 << MONSTER_SKINS.len()) - 1;
        self.patterns = (1 << TEXTURES.len()) - 1;
        self.custom_color = true;
        self.save();
    }

    pub fn set_difficulty(&mut self, difficulty: Difficulty) {
        self.difficulty = difficulty;
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("horror-profile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("profile.txt")
    }

    #[test]
    fn a_new_player_starts_with_nothing_on_normal_with_only_the_free_things() {
        let p = Profile::default();
        assert_eq!((p.coins, p.difficulty), (0, Difficulty::Normal));
        assert!(p.owns(Unlock::PlayerColor(0)) && !p.owns(Unlock::PlayerColor(1)));
        assert!(p.owns(Unlock::MonsterColor(0)) && !p.owns(Unlock::MonsterColor(1)));
        assert!(p.owns(Unlock::Pattern(0)) && !p.owns(Unlock::Pattern(1)));
        assert!(!p.owns(Unlock::CustomColor));
    }

    #[test]
    fn buying_needs_the_coins_and_only_happens_once() {
        let price = Unlock::Pattern(2).price().unwrap();
        let mut p = Profile { coins: price - 1, ..Profile::default() };
        assert_eq!(p.buy(Unlock::Pattern(2)), Purchase::NeedMore(1));
        assert_eq!(p.coins, price - 1, "a failed purchase costs nothing");
        p.earn(1);
        assert_eq!(p.buy(Unlock::Pattern(2)), Purchase::Bought);
        assert_eq!(p.coins, 0);
        assert_eq!(p.buy(Unlock::Pattern(2)), Purchase::AlreadyOwned);
        assert_eq!(p.coins, 0, "never charged twice");
        assert!(p.owns(Unlock::Pattern(2)) && !p.owns(Unlock::Pattern(3)));
        assert_eq!(p.buy(Unlock::Pattern(200)), Purchase::AlreadyOwned, "there is no such design");
        assert!(!p.owns(Unlock::MonsterColor(99)));
    }

    #[test]
    fn the_colour_picker_is_bought_once() {
        let mut p = Profile { coins: 600, ..Profile::default() };
        assert_eq!(p.buy(Unlock::CustomColor), Purchase::Bought);
        assert!(p.owns(Unlock::CustomColor));
        assert_eq!(p.coins, 600 - crate::skins::CUSTOM_PRICE);
        assert_eq!(p.buy(Unlock::CustomColor), Purchase::AlreadyOwned);
    }

    #[test]
    fn coins_cannot_overflow() {
        let mut p = Profile { coins: MAX_COINS - 1, ..Profile::default() };
        p.earn(u32::MAX);
        assert_eq!(p.coins, MAX_COINS);
    }

    #[test]
    fn everything_survives_a_restart() {
        let path = temp("restart");
        let mut p = Profile::from_path(Some(path.clone()));
        assert_eq!(p, Profile { path: Some(path.clone()), ..Profile::default() });
        p.earn(2000);
        assert_eq!(p.buy(Unlock::PlayerColor(1)), Purchase::Bought);
        assert_eq!(p.buy(Unlock::MonsterColor(2)), Purchase::Bought);
        assert_eq!(p.buy(Unlock::Pattern(4)), Purchase::Bought);
        assert_eq!(p.buy(Unlock::CustomColor), Purchase::Bought);
        p.set_difficulty(Difficulty::Noob);
        p.set_checkpoint(4);

        // What a fresh run of the game finds.
        let again = Profile::from_path(Some(path.clone()));
        assert_eq!(again, p);
        assert_eq!(again.difficulty, Difficulty::Noob);
        assert_eq!((again.checkpoint, again.best), (4, 4));
        assert!(again.owns(Unlock::PlayerColor(1)) && !again.owns(Unlock::PlayerColor(2)));
        assert!(again.owns(Unlock::MonsterColor(2)) && again.owns(Unlock::Pattern(4)));
        assert!(again.owns(Unlock::CustomColor));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_damaged_or_edited_file_cannot_give_you_what_it_should_not() {
        let path = temp("damaged");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "coins lots\ndifficulty nightmare\nplayer_colors 1 99 x\nnonsense\n\n").unwrap();
        let p = Profile::from_path(Some(path.clone()));
        assert_eq!(p.coins, 0);
        assert_eq!(p.difficulty, Difficulty::Normal);
        assert!(p.owns(Unlock::PlayerColor(1)) && !p.owns(Unlock::PlayerColor(2)));

        std::fs::write(&path, "coins 99999999999\npatterns 4\n").unwrap();
        let p = Profile::from_path(Some(path.clone()));
        assert_eq!(p.coins, 0, "an overflowing number is junk, a valid one is kept");
        assert!(p.owns(Unlock::Pattern(4)));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_checkpoint_stays_on_a_real_level() {
        let mut p = Profile::default();
        assert_eq!(p.checkpoint, 1);
        p.set_checkpoint(0);
        assert_eq!(p.checkpoint, 1);
        p.set_checkpoint(200);
        assert_eq!(p.checkpoint, LEVELS);
        let path = temp("checkpoint");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "checkpoint 99\n").unwrap();
        let loaded = Profile::from_path(Some(path.clone()));
        assert_eq!((loaded.checkpoint, loaded.best), (LEVELS, LEVELS));
        std::fs::write(&path, "checkpoint nonsense\n").unwrap();
        assert_eq!(Profile::from_path(Some(path.clone())).checkpoint, 1);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_best_level_never_goes_back_even_when_the_game_is_beaten() {
        let mut p = Profile::default();
        p.set_checkpoint(5);
        assert_eq!((p.checkpoint, p.best), (5, 5));
        // Starting over, or being sent back, does not lose the best.
        p.set_checkpoint(1);
        assert_eq!((p.checkpoint, p.best), (1, 5));
        p.set_checkpoint(3);
        assert_eq!((p.checkpoint, p.best), (3, 5));
        p.set_checkpoint(7);
        assert_eq!((p.checkpoint, p.best), (7, 7));
        // Beating the game: back to the start, the whole game reached.
        p.finish_game();
        assert_eq!((p.checkpoint, p.best), (1, LEVELS));
        p.set_checkpoint(2);
        assert_eq!(p.best, LEVELS);
    }

    #[test]
    fn an_old_file_with_a_checkpoint_and_no_best_still_has_a_best() {
        let path = temp("oldbest");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "checkpoint 6\n").unwrap();
        let p = Profile::from_path(Some(path.clone()));
        assert_eq!((p.checkpoint, p.best), (6, 6));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn with_no_file_nothing_is_written() {
        let mut p = Profile::default();
        p.earn(10);
        p.save();
        assert_eq!(p.coins, 10);
    }
}
