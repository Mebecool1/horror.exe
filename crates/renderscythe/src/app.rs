//! Window, GL context and the fixed-timestep loop.

use crate::gamepad::Gamepads;
use crate::renderer::Renderer;
use crate::{Binding, Frame, Input, World};
use glam::Vec2;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use glutin::surface::{Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use raw_window_handle::HasWindowHandle;
use std::error::Error;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::keyboard::{Key, KeyCode, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{Fullscreen, Window, WindowId};

const STEP: f32 = 1.0 / 60.0;

pub trait Game {
    /// Called at a fixed 60 Hz.
    fn update(&mut self, input: &Input, dt: f32);
    fn render(&mut self, frame: &mut Frame);
    /// The walls that cast shadows.
    fn world(&self) -> &World;
    /// Whether the window should cover the screen. Checked after each update.
    fn fullscreen(&self) -> bool {
        false
    }
    /// Return true to close the window.
    fn quit(&self) -> bool {
        false
    }
}

pub struct Config {
    pub title: String,
    /// Virtual resolution; the window letterboxes to keep its shape.
    pub width: u32,
    pub height: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            title: "RenderScythe".into(),
            width: 960,
            height: 540,
        }
    }
}

/// Open a window and run `game` until it is closed.
pub fn run(config: Config, game: impl Game) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = App {
        config,
        game,
        input: Input::default(),
        gamepads: Gamepads::new(),
        graphics: None,
        error: None,
        last: Instant::now(),
        next_frame: Instant::now(),
        fullscreen: false,
        accumulator: 0.0,
        time: 0.0,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

// Field order matters: GL objects drop before the context, the context before the window.
struct Graphics {
    renderer: Renderer,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Window,
}

struct App<G> {
    config: Config,
    game: G,
    input: Input,
    gamepads: Gamepads,
    graphics: Option<Graphics>,
    error: Option<Box<dyn Error>>,
    last: Instant,
    next_frame: Instant,
    /// The last setting applied to the window.
    fullscreen: bool,
    accumulator: f32,
    time: f32,
}

/// Largest centred area of the window with the virtual screen's aspect ratio.
fn letterbox(window: (u32, u32), virtual_size: (u32, u32)) -> [i32; 4] {
    let (w, h) = (window.0 as f32, window.1 as f32);
    let scale = (w / virtual_size.0 as f32).min(h / virtual_size.1 as f32);
    let (vw, vh) = (virtual_size.0 as f32 * scale, virtual_size.1 as f32 * scale);
    [
        ((w - vw) / 2.0) as i32,
        ((h - vh) / 2.0) as i32,
        vw as i32,
        vh as i32,
    ]
}

/// One frame at the monitor's refresh rate, or at 60 Hz if that is unknown.
fn frame_period(window: &Window) -> Duration {
    let millihertz = window
        .current_monitor()
        .or_else(|| window.available_monitors().next())
        .and_then(|m| m.refresh_rate_millihertz())
        .unwrap_or(60_000)
        .clamp(30_000, 500_000);
    Duration::from_secs_f64(1000.0 / f64::from(millihertz))
}

fn create_graphics(
    event_loop: &ActiveEventLoop,
    config: &Config,
) -> Result<Graphics, Box<dyn Error>> {
    let attributes = Window::default_attributes()
        .with_title(&config.title)
        .with_inner_size(LogicalSize::new(config.width, config.height));
    let (window, gl_config) = DisplayBuilder::new()
        .with_window_attributes(Some(attributes))
        .build(event_loop, ConfigTemplateBuilder::new(), |mut configs| {
            // The picker has no way to fail; a display with no configs cannot be used anyway.
            configs.next().expect("no OpenGL configs")
        })?;
    let window = window.ok_or("no window created")?;
    let handle = window.window_handle()?.as_raw();
    let display = gl_config.display();
    let context_attributes = ContextAttributesBuilder::new()
        .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
        .build(Some(handle));
    let surface_attributes = window.build_surface_attributes(Default::default())?;
    // SAFETY: `handle` comes from `window`, which outlives the context and surface
    // (see the field order of `Graphics`).
    let (context, surface) = unsafe {
        let context = display.create_context(&gl_config, &context_attributes)?;
        let surface = display.create_window_surface(&gl_config, &surface_attributes)?;
        (context, surface)
    };
    let context = context.make_current(&surface)?;
    // No vsync: it blocks while the window is hidden. The loop limits the frame rate itself.
    // Carry on if the driver refuses.
    let _ = surface.set_swap_interval(&context, SwapInterval::DontWait);
    // SAFETY: the context was just made current on this thread, we only ever use this
    // one context, and `Graphics` drops the renderer before it.
    let gl = unsafe { scythe_gl::Gl::load(|name| display.get_proc_address(name)) };
    let renderer = Renderer::new(gl, config.width, config.height)?;
    Ok(Graphics {
        renderer,
        surface,
        context,
        window,
    })
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_none() {
            match create_graphics(event_loop, &self.config) {
                Ok(graphics) => self.graphics = Some(graphics),
                Err(e) => {
                    self.error = Some(e);
                    event_loop.exit();
                }
            }
            self.last = Instant::now();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(g) = &mut self.graphics else { return };
        let virtual_size = (self.config.width, self.config.height);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let (Some(w), Some(h)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                {
                    g.surface.resize(&g.context, w, h);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state == ElementState::Pressed;
                let physical = match event.physical_key {
                    PhysicalKey::Code(code) => Some(code),
                    _ => None,
                };
                let logical = layout_key(&event.key_without_modifiers());
                if down {
                    // Your layout wins, and the physical key is the fallback (Shift, F-keys, ...).
                    if let Some(code) = logical.or(physical) {
                        self.input.set(Binding::Key(code), true);
                    }
                } else {
                    // Let go of both, so changing layout mid press can never leave a key stuck.
                    for code in [logical, physical].into_iter().flatten() {
                        self.input.set(Binding::Key(code), false);
                    }
                }
            }
            WindowEvent::MouseInput { button, state, .. } => {
                self.input
                    .set(Binding::Mouse(button), state == ElementState::Pressed);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let size = g.window.inner_size();
                let [x, y, w, h] = letterbox((size.width, size.height), virtual_size);
                if w > 0 && h > 0 {
                    self.input.mouse = Vec2::new(
                        (position.x as f32 - x as f32) / w as f32 * virtual_size.0 as f32,
                        (position.y as f32 - y as f32) / h as f32 * virtual_size.1 as f32,
                    );
                }
            }
            WindowEvent::Focused(false) => self.input.release_all(),
            WindowEvent::RedrawRequested => {
                let mut frame = Frame::default();
                frame.blend = (self.accumulator / STEP).clamp(0.0, 1.0);
                frame.time = self.time;
                self.game.render(&mut frame);
                let size = g.window.inner_size();
                let viewport = letterbox((size.width, size.height), virtual_size);
                g.renderer
                    .render(&frame, self.game.world(), viewport, self.time);
                if let Err(e) = g.surface.swap_buffers(&g.context) {
                    self.error = Some(e.into());
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    /// The frame limiter. Game updates happen here rather than while drawing, so a hidden
    /// or covered window keeps running (a host must never stall its friends).
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(g) = &self.graphics else { return };
        let now = Instant::now();
        if now >= self.next_frame {
            // Cap the catch-up so a stall does not cause a spiral of updates.
            let elapsed = (now - self.last).as_secs_f32().min(0.25);
            self.last = now;
            self.accumulator += elapsed;
            self.time += elapsed;
            self.gamepads.poll(&mut self.input);
            while self.accumulator >= STEP {
                self.game.update(&self.input, STEP);
                self.input.end_update();
                self.accumulator -= STEP;
            }
            if self.game.quit() {
                event_loop.exit();
                return;
            }
            // Only act on changes, so the window manager's own shortcut is not undone.
            if self.game.fullscreen() != self.fullscreen {
                self.fullscreen = !self.fullscreen;
                g.window
                    .set_fullscreen(self.fullscreen.then_some(Fullscreen::Borderless(None)));
            }
            g.window.request_redraw();
            // Keep a steady rhythm, but do not try to repay frames that were missed.
            let period = frame_period(&g.window);
            self.next_frame += period;
            if self.next_frame <= now {
                self.next_frame = now + period;
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}

/// The key as your layout and xkb options see it, as the key code the game's binds use.
fn layout_key(key: &Key) -> Option<KeyCode> {
    Some(match key {
        Key::Character(c) => match c.to_ascii_lowercase().as_str() {
            "a" => KeyCode::KeyA,
            "b" => KeyCode::KeyB,
            "c" => KeyCode::KeyC,
            "d" => KeyCode::KeyD,
            "e" => KeyCode::KeyE,
            "f" => KeyCode::KeyF,
            "g" => KeyCode::KeyG,
            "h" => KeyCode::KeyH,
            "i" => KeyCode::KeyI,
            "j" => KeyCode::KeyJ,
            "k" => KeyCode::KeyK,
            "l" => KeyCode::KeyL,
            "m" => KeyCode::KeyM,
            "n" => KeyCode::KeyN,
            "o" => KeyCode::KeyO,
            "p" => KeyCode::KeyP,
            "q" => KeyCode::KeyQ,
            "r" => KeyCode::KeyR,
            "s" => KeyCode::KeyS,
            "t" => KeyCode::KeyT,
            "u" => KeyCode::KeyU,
            "v" => KeyCode::KeyV,
            "w" => KeyCode::KeyW,
            "x" => KeyCode::KeyX,
            "y" => KeyCode::KeyY,
            "z" => KeyCode::KeyZ,

            "0" => KeyCode::Digit0,
            "1" => KeyCode::Digit1,
            "2" => KeyCode::Digit2,
            "3" => KeyCode::Digit3,
            "4" => KeyCode::Digit4,
            "5" => KeyCode::Digit5,
            "6" => KeyCode::Digit6,
            "7" => KeyCode::Digit7,
            "8" => KeyCode::Digit8,
            "9" => KeyCode::Digit9,
            _ => return None,
        },
        Key::Named(named) => match named {
            NamedKey::Escape => KeyCode::Escape,
            NamedKey::Enter => KeyCode::Enter,
            NamedKey::Space => KeyCode::Space,
            NamedKey::Tab => KeyCode::Tab,
            NamedKey::Backspace => KeyCode::Backspace,
            NamedKey::ArrowUp => KeyCode::ArrowUp,
            NamedKey::ArrowDown => KeyCode::ArrowDown,
            NamedKey::ArrowLeft => KeyCode::ArrowLeft,
            NamedKey::ArrowRight => KeyCode::ArrowRight,
            NamedKey::CapsLock => KeyCode::CapsLock,
            _ => return None,
        },
        _ => return None,
    })
}
