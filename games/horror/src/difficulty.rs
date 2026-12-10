//! How hard the game is. A difficulty is a set of numbers that the host's simulation uses
//! for him, the batteries and the noise you make. Everything a friend predicts for themselves
//! (walking, stamina, the gun's cooldown) is the same on every difficulty.
//!
//! Normal is the game as it was before there were difficulties.
//!
//! Noob is the hardest, and the menu does not say so.

/// What the menu offers, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Difficulty {
    Noob,
    Easy,
    #[default]
    Normal,
    Hard,
}

/// The numbers a difficulty changes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tuning {
    /// His speed when wandering, when hurrying to a noise, and when chasing. You walk at 140
    /// and sprint at 220, so a chase faster than 140 only ends if you sprint or hide.
    pub wander_speed: f32,
    pub hurry_speed: f32,
    pub chase_speed: f32,
    /// How far he can spot you, and how far he can keep track of you once chasing.
    pub sight_range: f32,
    pub chase_range: f32,
    /// Stay out of sight this long to shake him off.
    pub escape_time: f32,
    /// How long a gunshot holds him.
    pub stun_time: f32,
    /// How close he must get to catch you, in body widths.
    pub reach: f32,
    /// How far sprinting and a gunshot carry, and how far he can call the others.
    pub sprint_noise: f32,
    pub shot_noise: f32,
    pub call_range: f32,
    /// How long a full flashlight battery lasts.
    pub torch_seconds: f32,
    /// How much of a battery a pickup gives back, and how long before it returns.
    pub pickup_charge: f32,
    pub battery_respawn: f32,
    /// More of him than the map was made with, if it has any of him at all.
    pub extra_monsters: usize,
}

impl Tuning {
    pub const EASY: Tuning = Tuning {
        wander_speed: 55.0,
        hurry_speed: 95.0,
        chase_speed: 130.0,
        sight_range: 250.0,
        chase_range: 380.0,
        escape_time: 2.0,
        stun_time: 4.0,
        reach: 1.25,
        sprint_noise: 300.0,
        shot_noise: 750.0,
        call_range: 650.0,
        torch_seconds: 80.0,
        pickup_charge: 0.45,
        battery_respawn: 10.0,
        extra_monsters: 0,
    };

    /// How the game was made. Do not change these without meaning to change the game.
    pub const NORMAL: Tuning = Tuning {
        wander_speed: 65.0,
        hurry_speed: 110.0,
        chase_speed: 150.0,
        sight_range: 300.0,
        chase_range: 450.0,
        escape_time: 3.0,
        stun_time: 3.0,
        reach: 1.4,
        sprint_noise: 380.0,
        shot_noise: 900.0,
        call_range: 800.0,
        torch_seconds: 60.0,
        pickup_charge: 0.35,
        battery_respawn: 15.0,
        extra_monsters: 0,
    };

    pub const HARD: Tuning = Tuning {
        wander_speed: 75.0,
        hurry_speed: 125.0,
        chase_speed: 165.0,
        sight_range: 360.0,
        chase_range: 540.0,
        escape_time: 4.0,
        stun_time: 2.0,
        reach: 1.5,
        sprint_noise: 450.0,
        shot_noise: 1000.0,
        call_range: 950.0,
        torch_seconds: 45.0,
        pickup_charge: 0.30,
        battery_respawn: 22.0,
        extra_monsters: 1,
    };

    /// Harder than Hard in every number, and two more of him.
    pub const NOOB: Tuning = Tuning {
        wander_speed: 85.0,
        hurry_speed: 140.0,
        chase_speed: 185.0,
        sight_range: 430.0,
        chase_range: 650.0,
        escape_time: 5.5,
        stun_time: 1.5,
        reach: 1.6,
        sprint_noise: 540.0,
        shot_noise: 1150.0,
        call_range: 1150.0,
        torch_seconds: 35.0,
        pickup_charge: 0.25,
        battery_respawn: 30.0,
        extra_monsters: 2,
    };
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [Difficulty::Noob, Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Noob => "NOOB",
            Difficulty::Easy => "EASY",
            Difficulty::Normal => "NORMAL",
            Difficulty::Hard => "HARD",
        }
    }

    /// What the menu says about it. Noob's is not the whole truth.
    pub fn blurb(self) -> &'static str {
        match self {
            Difficulty::Noob => "FOR NEW PLAYERS",
            Difficulty::Easy => "A LITTLE MORE FORGIVING",
            Difficulty::Normal => "THE GAME AS IT WAS MADE",
            Difficulty::Hard => "HE HUNTS HARDER",
        }
    }

    /// What you get for escaping all ten levels. The hardest pays the least.
    pub fn coins(self) -> u32 {
        match self {
            Difficulty::Noob => 5,
            Difficulty::Easy => 20,
            Difficulty::Normal => 40,
            Difficulty::Hard => 80,
        }
    }

    pub fn tuning(self) -> Tuning {
        match self {
            Difficulty::Noob => Tuning::NOOB,
            Difficulty::Easy => Tuning::EASY,
            Difficulty::Normal => Tuning::NORMAL,
            Difficulty::Hard => Tuning::HARD,
        }
    }

    /// The place in the menu, which is also what goes over the network.
    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|d| *d == self).unwrap_or(2) as u8
    }

    /// Anything unknown is Normal.
    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(name.trim()))
    }

    pub fn next(self) -> Self {
        Self::from_index((self.index() + 1) % Self::ALL.len() as u8)
    }

    pub fn previous(self) -> Self {
        Self::from_index((self.index() + Self::ALL.len() as u8 - 1) % Self::ALL.len() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_is_the_game_as_it_was() {
        let normal = Difficulty::default();
        assert_eq!(normal, Difficulty::Normal);
        let t = normal.tuning();
        assert_eq!((t.wander_speed, t.hurry_speed, t.chase_speed), (65.0, 110.0, 150.0));
        assert_eq!((t.sight_range, t.chase_range, t.escape_time, t.stun_time), (300.0, 450.0, 3.0, 3.0));
        assert_eq!((t.sprint_noise, t.shot_noise, t.call_range, t.reach), (380.0, 900.0, 800.0, 1.4));
        assert_eq!((t.torch_seconds, t.pickup_charge, t.battery_respawn, t.extra_monsters), (60.0, 0.35, 15.0, 0));
    }

    /// Every number moves the same way each step: Easy, Normal, Hard, then Noob.
    #[test]
    fn each_step_is_harder_and_noob_is_the_hardest() {
        let order = [Tuning::EASY, Tuning::NORMAL, Tuning::HARD, Tuning::NOOB];
        for pair in order.windows(2) {
            let (easier, harder) = (pair[0], pair[1]);
            // Bigger is harder.
            for (name, a, b) in [
                ("wander", easier.wander_speed, harder.wander_speed),
                ("hurry", easier.hurry_speed, harder.hurry_speed),
                ("chase", easier.chase_speed, harder.chase_speed),
                ("sight", easier.sight_range, harder.sight_range),
                ("chase range", easier.chase_range, harder.chase_range),
                ("escape time", easier.escape_time, harder.escape_time),
                ("reach", easier.reach, harder.reach),
                ("sprint noise", easier.sprint_noise, harder.sprint_noise),
                ("shot noise", easier.shot_noise, harder.shot_noise),
                ("call range", easier.call_range, harder.call_range),
                ("battery respawn", easier.battery_respawn, harder.battery_respawn),
            ] {
                assert!(b > a, "{name} does not get harder: {a} then {b}");
            }
            // Smaller is harder.
            for (name, a, b) in [
                ("stun", easier.stun_time, harder.stun_time),
                ("torch", easier.torch_seconds, harder.torch_seconds),
                ("pickup", easier.pickup_charge, harder.pickup_charge),
            ] {
                assert!(b < a, "{name} does not get harder: {a} then {b}");
            }
            assert!(harder.extra_monsters >= easier.extra_monsters);
        }
        assert!(Tuning::NOOB.extra_monsters > Tuning::HARD.extra_monsters);
        // Easy can be outwalked. The others cannot, except by sprinting or hiding.
        assert!(Tuning::EASY.chase_speed < 140.0 && Tuning::NORMAL.chase_speed > 140.0);
    }

    #[test]
    fn the_hardest_pays_the_least() {
        let [noob, easy, normal, hard] = Difficulty::ALL.map(Difficulty::coins);
        assert!(noob < easy && easy < normal && normal < hard, "{noob} {easy} {normal} {hard}");
        assert_eq!(Difficulty::Noob.tuning(), Tuning::NOOB);
    }

    #[test]
    fn menu_order_and_names() {
        assert_eq!(Difficulty::ALL.map(Difficulty::name), ["NOOB", "EASY", "NORMAL", "HARD"]);
        for d in Difficulty::ALL {
            assert_eq!(Difficulty::from_index(d.index()), d);
            assert_eq!(Difficulty::from_name(&d.name().to_lowercase()), Some(d));
            assert_eq!(d.next().previous(), d);
        }
        assert_eq!(Difficulty::Hard.next(), Difficulty::Noob);
        assert_eq!(Difficulty::Noob.previous(), Difficulty::Hard);
        assert_eq!(Difficulty::from_index(200), Difficulty::Normal);
        assert_eq!(Difficulty::from_name("nightmare"), None);
        // The menu never gives the secret away.
        for d in Difficulty::ALL {
            let words = d.blurb().to_lowercase();
            assert!(!words.contains("hardest") && !words.contains("secret"), "{words}");
        }
    }
}
