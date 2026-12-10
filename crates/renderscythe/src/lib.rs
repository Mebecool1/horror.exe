//! RenderScythe: a small 2D engine for horror games. Everything is dark until lit.
//!
//! World units are pixels of a fixed virtual screen, origin top-left, y down.

mod app;
mod audio;
mod gamepad;
mod input;
mod light;
mod renderer;
mod text;
mod world;

pub use app::{Config, Game, run};
pub use audio::{Audio, Sound};
pub use glam::{Vec2, vec2};
pub use input::{Binding, Input, KeyCode, MouseButton, PadButton};
pub use light::{Flashlight, Light};
pub use renderer::{Color, Frame};
pub use world::{Rect, World};
