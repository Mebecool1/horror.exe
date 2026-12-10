//! Feeds gamepad events into `Input`. Every connected pad drives the same player.

use crate::input::{Binding, Input};
use gilrs::{Axis, EventType, Gilrs};

const DEADZONE: f32 = 0.2;

pub(crate) struct Gamepads {
    gilrs: Option<Gilrs>,
    /// Raw left x, left y, right x, right y.
    axes: [f32; 4],
}

impl Gamepads {
    pub fn new() -> Self {
        let gilrs = Gilrs::new()
            .map_err(|e| eprintln!("renderscythe: no gamepad support ({e})"))
            .ok();
        Gamepads { gilrs, axes: [0.0; 4] }
    }

    pub fn poll(&mut self, input: &mut Input) {
        let Some(gilrs) = &mut self.gilrs else { return };
        while let Some(event) = gilrs.next_event() {
            match event.event {
                EventType::ButtonPressed(button, _) => input.set(Binding::Pad(button), true),
                EventType::ButtonReleased(button, _) => input.set(Binding::Pad(button), false),
                EventType::AxisChanged(axis, value, _) => match axis {
                    Axis::LeftStickX => self.axes[0] = value,
                    Axis::LeftStickY => self.axes[1] = value,
                    Axis::RightStickX => self.axes[2] = value,
                    Axis::RightStickY => self.axes[3] = value,
                    _ => {}
                },
                EventType::Disconnected => {
                    self.axes = [0.0; 4];
                    input.release_pad();
                }
                _ => {}
            }
        }
        let [lx, ly, rx, ry] = self.axes;
        // Screen y points down; stick y points up.
        let stick = |x: f32, y: f32| {
            let v = glam::Vec2::new(x, -y);
            if v.length() < DEADZONE { glam::Vec2::ZERO } else { v.clamp_length_max(1.0) }
        };
        input.left_stick = stick(lx, ly);
        input.right_stick = stick(rx, ry);
    }
}
