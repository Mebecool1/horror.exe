//! Every sound is synthesized, so there are no asset files.

use renderscythe::Sound;
use std::f32::consts::TAU;

pub struct Sounds {
    pub scream: Sound,
    pub step: Sound,
    pub step_muffled: Sound,
    pub drone: Sound,
    pub pickup: Sound,
    pub key: Sound,
    pub click: Sound,
    pub chase: Sound,
    pub gunshot: Sound,
    pub call: Sound,
    pub tv_static: Sound,
    /// The typing sounds for the ending: three soft, breathy pitches, taken in turn.
    pub blips: [Sound; 3],
}

impl Sounds {
    pub fn new() -> Self {
        // Harsh, wavering, dissonant tones over noise.
        let mut phase = [0.0_f32; 3];
        let scream = Sound::from_fn(1.4, |t, noise| {
            let wobble = 1.0 + 0.06 * (TAU * 23.0 * t).sin() - 0.12 * t;
            let mut tone = 0.0;
            for (p, hz) in phase.iter_mut().zip([620.0, 911.0, 1357.0]) {
                *p = (*p + hz * wobble / 44_100.0).fract();
                tone += *p * 2.0 - 1.0; // sawtooth
            }
            let envelope = (t * 200.0).min(1.0) * ((1.4 - t) * 4.0).min(1.0);
            ((tone * 0.5 + noise * 0.6) * 1.6).tanh() * envelope
        });
        let step = Sound::from_fn(0.16, |t, noise| {
            ((TAU * 70.0 * t).sin() * 0.8 + noise * 0.35) * (-t * 30.0).exp()
        });
        // Whole cycles in four seconds, so the loop has no click.
        let drone = Sound::from_fn(4.0, |t, _| {
            let swell = 0.65 + 0.35 * (TAU * 0.25 * t).sin();
            ((TAU * 55.0 * t).sin() + (TAU * 58.5 * t).sin() * 0.7 + (TAU * 82.25 * t).sin() * 0.3)
                * 0.4 * swell
        });
        let chime = |low: f32, high: f32| {
            Sound::from_fn(0.25, move |t, _| {
                let hz = if t < 0.08 { low } else { high };
                (TAU * hz * t).sin() * (-t * 10.0).exp()
            })
        };
        // Short square-wave beeps with a little breath in them, quiet like a whisper.
        let blip = |hz: f32| {
            Sound::from_fn(0.07, move |t, noise| {
                let square = (TAU * hz * t).sin().signum();
                (square * 0.35 + noise * 0.12) * (1.0 - t / 0.07).max(0.0) * (t * 600.0).min(1.0)
            })
        };
        Sounds {
            blips: [blip(420.0), blip(480.0), blip(540.0)],
            scream,
            // Hiss with crackles and a slow roll, like an untuned TV.
            tv_static: {
                let mut previous = 0.0;
                Sound::from_fn(4.0, move |t, noise| {
                    // Subtracting the last sample thins out the low end.
                    let hiss = noise - previous * 0.6;
                    previous = noise;
                    let roll = 0.75 + 0.25 * (TAU * 1.5 * t).sin();
                    let crackle = if noise > 0.9985 { 1.0 } else { 0.0 };
                    hiss * 0.45 * roll + crackle
                })
            },
            // A rising then falling howl: one of him calling the rest.
            call: Sound::from_fn(0.9, |t, noise| {
                let hz = 300.0 + 220.0 * (TAU * 0.55 * t).sin();
                let tone = (TAU * hz * t).sin() + (TAU * hz * 1.06 * t).sin();
                (tone * 0.4 + noise * 0.08) * (t * 12.0).min(1.0) * ((0.9 - t) * 3.0).min(1.0)
            }),
            // Eight driving bass notes with a shrill stab on the off-beats.
            chase: Sound::from_fn(1.6, |t, noise| {
                let note = (t / 0.2) as usize;
                let into = t % 0.2;
                let hz = [55.0, 55.0, 65.4, 55.0, 55.0, 55.0, 77.8, 73.4][note.min(7)];
                let saw = (hz * into).fract() * 2.0 - 1.0;
                let bass = (saw + (TAU * hz * 2.0 * into).sin() * 0.5) * (-into * 14.0).exp();
                let stab = if note % 4 == 2 {
                    ((TAU * 622.0 * into).sin() + (TAU * 659.0 * into).sin()) * 0.25
                        * (-into * 9.0).exp()
                } else {
                    0.0
                };
                let tick = if note % 2 == 1 { noise * (-into * 60.0).exp() * 0.3 } else { 0.0 };
                (bass * 0.7 + stab + tick) * (into * 300.0).min(1.0)
            }),
            gunshot: Sound::from_fn(0.5, |t, noise| {
                (noise * (-t * 18.0).exp() + (TAU * 55.0 * t).sin() * (-t * 9.0).exp()) * 0.9
            }),
            step_muffled: step.muffled(),
            step,
            drone,
            pickup: chime(440.0, 660.0),
            key: chime(880.0, 1320.0),
            click: Sound::from_fn(0.03, |t, noise| noise * (-t * 250.0).exp()),
        }
    }
}
