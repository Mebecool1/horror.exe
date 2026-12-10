//! Sound effects with volume and stereo panning. Silent if there is no audio device.

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::num::NonZero;

const RATE: u32 = 44_100;

/// A short mono sound held in memory.
#[derive(Clone)]
pub struct Sound(Vec<f32>);

impl Sound {
    /// Synthesize a sound. `sample` receives the time in seconds and white noise in -1..1.
    pub fn from_fn(seconds: f32, mut sample: impl FnMut(f32, f32) -> f32) -> Self {
        let mut seed: u32 = 0x9E37_79B9;
        let count = (seconds * RATE as f32) as usize;
        Sound(
            (0..count)
                .map(|i| {
                    // xorshift noise
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    sample(i as f32 / RATE as f32, noise).clamp(-1.0, 1.0)
                })
                .collect(),
        )
    }

    /// A duller copy, for sounds heard through a wall.
    pub fn muffled(&self) -> Self {
        let mut previous = 0.0;
        Sound(self.0.iter().map(|&s| {
            previous += (s - previous) * 0.06;
            previous
        }).collect())
    }

    /// `pan` runs from -1.0 (left) to 1.0 (right).
    fn stereo(&self, volume: f32, pan: f32) -> SamplesBuffer {
        let pan = pan.clamp(-1.0, 1.0);
        let (left, right) = (volume * (1.0 - pan).min(1.0), volume * (1.0 + pan).min(1.0));
        let data: Vec<f32> = self.0.iter().flat_map(|&s| [s * left, s * right]).collect();
        SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(RATE).unwrap(), data)
    }
}

pub struct Audio {
    sink: Option<MixerDeviceSink>,
    /// One per sound still playing, so they can all be paused.
    players: Vec<Player>,
    paused: bool,
    music: Option<Player>,
}

impl Audio {
    /// Open the default output device. Falls back to silence, with a warning.
    pub fn new() -> Self {
        let sink = match DeviceSinkBuilder::open_default_sink() {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                Some(sink)
            }
            Err(e) => {
                eprintln!("renderscythe: no audio ({e})");
                None
            }
        };
        Audio { sink, ..Audio::silent() }
    }

    /// Plays nothing. Useful for tests.
    pub fn silent() -> Self {
        Audio { sink: None, players: Vec::new(), paused: false, music: None }
    }

    fn start(&mut self, source: impl Source + Send + 'static) {
        let Some(sink) = &self.sink else { return };
        self.players.retain(|p| !p.empty());
        let player = Player::connect_new(sink.mixer());
        if self.paused {
            player.pause();
        }
        player.append(source);
        self.players.push(player);
    }

    pub fn play(&mut self, sound: &Sound, volume: f32, pan: f32) {
        if self.sink.is_some() && volume > 0.0 {
            self.start(sound.stereo(volume, pan));
        }
    }

    /// Repeat for as long as this `Audio` lives.
    pub fn play_looping(&mut self, sound: &Sound, volume: f32) {
        if self.sink.is_some() {
            self.start(sound.stereo(volume, 0.0).repeat_infinite());
        }
    }

    /// Loop a track until `stop_music`. Replaces any track already playing.
    pub fn play_music(&mut self, sound: &Sound, volume: f32) {
        let Some(sink) = &self.sink else { return };
        let player = Player::connect_new(sink.mixer());
        if self.paused {
            player.pause();
        }
        player.append(sound.stereo(volume, 0.0).repeat_infinite());
        self.music = Some(player);
    }

    pub fn stop_music(&mut self) {
        // Dropping the player stops it.
        self.music = None;
    }

    /// Freeze or resume everything, including loops.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        for player in self.players.iter().chain(&self.music) {
            if paused {
                player.pause();
            } else {
                player.play();
            }
        }
    }
}

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}
