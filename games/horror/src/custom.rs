//! Custom levels on disk: one text file per level in the config folder, so they are still
//! there after a restart.

use crate::level::Level;
use std::path::{Path, PathBuf};

/// `~/.config` (or `$XDG_CONFIG_HOME`), or `%APPDATA%` on Windows.
pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
}

/// Where the levels are kept. With no folder, nothing is saved or found (tests use this).
#[derive(Clone, Debug, Default)]
pub struct Store {
    dir: Option<PathBuf>,
}

impl Store {
    /// `<config>/horror/levels`.
    pub fn open() -> Self {
        Store { dir: config_dir().map(|c| c.join("horror").join("levels")) }
    }

    #[cfg(test)]
    pub fn at(dir: impl AsRef<Path>) -> Self {
        Store { dir: Some(dir.as_ref().to_path_buf()) }
    }

    /// False when there is nowhere to keep levels, so the editor can say so.
    pub fn can_save(&self) -> bool {
        self.dir.is_some()
    }

    fn file(dir: &Path, id: u32) -> PathBuf {
        dir.join(format!("level-{id}.txt"))
    }

    /// Every readable level, oldest first. Broken files are skipped, never deleted.
    pub fn list(&self) -> Vec<(u32, Level)> {
        let Some(dir) = &self.dir else { return Vec::new() };
        let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut levels: Vec<(u32, Level)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let id: u32 = name.strip_prefix("level-")?.strip_suffix(".txt")?.parse().ok()?;
                let level = Level::from_text(&std::fs::read_to_string(entry.path()).ok()?)?;
                Some((id, level))
            })
            .collect();
        levels.sort_by_key(|(id, _)| *id);
        levels
    }

    /// A number no saved level is using, counting on from the highest.
    pub fn next_id(&self) -> u32 {
        let Some(dir) = &self.dir else { return 1 };
        let highest = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                name.strip_prefix("level-")?.strip_suffix(".txt")?.parse::<u32>().ok()
            })
            .max();
        highest.map_or(1, |h| h.saturating_add(1))
    }

    /// Written to a side file first, so a crash half way never leaves a broken level.
    pub fn save(&self, id: u32, level: &Level) -> bool {
        let Some(dir) = &self.dir else { return false };
        let target = Self::file(dir, id);
        let side = target.with_extension("tmp");
        let result = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&side, level.to_text()))
            .and_then(|()| std::fs::rename(&side, &target));
        if let Err(e) = &result {
            eprintln!("could not save level to {}: {e}", target.display());
        }
        result.is_ok()
    }

    pub fn delete(&self, id: u32) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_file(Self::file(dir, id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("horror-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn levels_survive_a_restart() {
        let dir = temp("store");
        let store = Store::at(&dir);
        assert!(store.list().is_empty());
        assert_eq!(store.next_id(), 1);

        let mut level = Level::blank();
        level.random_keys = true;
        level.walls.push(renderscythe::Rect::new(400.0, 300.0, 30.0, 200.0));
        assert!(store.save(1, &level));
        assert!(store.save(3, &Level::blank()));
        // A broken file and a stray one are ignored.
        std::fs::write(dir.join("level-2.txt"), "not a level").unwrap();
        std::fs::write(dir.join("notes.txt"), "hello").unwrap();

        // A new Store is what a fresh run of the game has.
        let again = Store::at(&dir);
        let found = again.list();
        assert_eq!(found.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(found[0].1, level);
        assert_eq!(again.next_id(), 4);

        // Saving again replaces, and deleting removes.
        level.walls.clear();
        assert!(again.save(1, &level));
        assert!(again.list()[0].1.walls.is_empty());
        again.delete(1);
        assert_eq!(again.list().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_folder_means_nothing_is_kept() {
        let store = Store::default();
        assert!(!store.save(1, &Level::blank()));
        assert!(store.list().is_empty());
    }
}
