//! Controller input. gilrs reads the gamepads on its own thread, and the UI
//! only ever receives abstract actions, the same ones the keyboard produces.
//! Keep the action names in sync with src/input/actions.ts.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::game::Games;

const REPEAT_DELAY: Duration = Duration::from_millis(300);
const REPEAT_INTERVAL: Duration = Duration::from_millis(90);
/// The stick has to travel this far to count, and come back this far to stop.
const STICK_ENGAGE: f32 = 0.5;
const STICK_RELEASE: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    Options,
    Home,
}

impl Action {
    fn is_direction(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Left | Self::Right)
    }
}

#[derive(Clone, Serialize)]
struct InputEvent {
    action: Action,
    repeat: bool,
}

/// Number of connected gamepads, for the status bar.
#[derive(Default)]
pub struct Controllers(pub AtomicUsize);

fn button_action(button: Button) -> Option<Action> {
    match button {
        Button::DPadUp => Some(Action::Up),
        Button::DPadDown => Some(Action::Down),
        Button::DPadLeft => Some(Action::Left),
        Button::DPadRight => Some(Action::Right),
        Button::South => Some(Action::Confirm),
        Button::East => Some(Action::Back),
        Button::Start => Some(Action::Options),
        Button::Mode => Some(Action::Home),
        _ => None,
    }
}

/// Direction of the left stick. `current` makes the thresholds sticky, so a
/// stick resting near the edge of the dead zone does not flicker.
fn stick_direction(x: f32, y: f32, current: Option<Action>) -> Option<Action> {
    let threshold = if current.is_some() {
        STICK_RELEASE
    } else {
        STICK_ENGAGE
    };
    if x.abs().max(y.abs()) < threshold {
        None
    } else if x.abs() > y.abs() {
        Some(if x > 0.0 { Action::Right } else { Action::Left })
    } else {
        // Positive y is up.
        Some(if y > 0.0 { Action::Up } else { Action::Down })
    }
}

#[derive(Default)]
struct Stick {
    x: f32,
    y: f32,
    direction: Option<Action>,
}

/// Repeats the most recently pressed direction while it is held.
#[derive(Default)]
struct Repeater {
    held: Option<(GamepadId, Action, Instant)>,
}

impl Repeater {
    fn press(&mut self, id: GamepadId, action: Action, now: Instant) {
        if action.is_direction() {
            self.held = Some((id, action, now + REPEAT_DELAY));
        }
    }

    fn release(&mut self, id: GamepadId, action: Action) {
        if matches!(self.held, Some((i, a, _)) if i == id && a == action) {
            self.held = None;
        }
    }

    fn disconnect(&mut self, id: GamepadId) {
        if matches!(self.held, Some((i, ..)) if i == id) {
            self.held = None;
        }
    }

    fn poll(&mut self, now: Instant) -> Option<Action> {
        let (_, action, due) = self.held.as_mut()?;
        if now < *due {
            return None;
        }
        *due = now + REPEAT_INTERVAL;
        Some(*action)
    }

    /// How long the input thread may sleep before the next repeat is due.
    fn timeout(&self, now: Instant) -> Option<Duration> {
        self.held
            .map(|(_, _, due)| due.saturating_duration_since(now))
    }
}

fn emit(app: &AppHandle, action: Action, repeat: bool) {
    // While a game runs, the hidden launcher must not react to its input.
    if app.state::<Games>().is_running() {
        return;
    }
    if let Err(error) = app.emit("input-action", InputEvent { action, repeat }) {
        eprintln!("cannot send input to the UI: {error}");
    }
}

fn count(app: &AppHandle, gilrs: &Gilrs) {
    let connected = gilrs.gamepads().count();
    app.state::<Controllers>()
        .0
        .store(connected, Ordering::Relaxed);
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || run(app));
}

fn run(app: AppHandle) {
    let mut gilrs = match Gilrs::new() {
        Ok(gilrs) => gilrs,
        Err(error) => {
            // The keyboard still works.
            eprintln!("controller input unavailable: {error}");
            return;
        }
    };
    count(&app, &gilrs);

    let mut sticks: HashMap<GamepadId, Stick> = HashMap::new();
    let mut repeater = Repeater::default();

    loop {
        let timeout = repeater.timeout(Instant::now());
        if let Some(event) = gilrs.next_event_blocking(timeout) {
            let id = event.id;
            let now = Instant::now();
            match event.event {
                EventType::ButtonPressed(button, _) => {
                    if button == Button::Mode {
                        app.state::<Games>()
                            .pad_home_down
                            .store(true, Ordering::Relaxed);
                    }
                    if let Some(action) = button_action(button) {
                        repeater.press(id, action, now);
                        emit(&app, action, false);
                    }
                }
                EventType::ButtonReleased(button, _) => {
                    if button == Button::Mode {
                        app.state::<Games>()
                            .pad_home_down
                            .store(false, Ordering::Relaxed);
                    }
                    if let Some(action) = button_action(button) {
                        repeater.release(id, action);
                    }
                }
                EventType::AxisChanged(axis @ (Axis::LeftStickX | Axis::LeftStickY), value, _) => {
                    let stick = sticks.entry(id).or_default();
                    if axis == Axis::LeftStickX {
                        stick.x = value;
                    } else {
                        stick.y = value;
                    }
                    let direction = stick_direction(stick.x, stick.y, stick.direction);
                    if direction != stick.direction {
                        if let Some(old) = stick.direction {
                            repeater.release(id, old);
                        }
                        if let Some(new) = direction {
                            repeater.press(id, new, now);
                            emit(&app, new, false);
                        }
                        stick.direction = direction;
                    }
                }
                EventType::Connected => count(&app, &gilrs),
                EventType::Disconnected => {
                    sticks.remove(&id);
                    repeater.disconnect(id);
                    count(&app, &gilrs);
                }
                _ => {}
            }
        }
        if let Some(action) = repeater.poll(Instant::now()) {
            emit(&app, action, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_map_by_position() {
        assert_eq!(button_action(Button::South), Some(Action::Confirm));
        assert_eq!(button_action(Button::East), Some(Action::Back));
        assert_eq!(button_action(Button::North), None);
    }

    #[test]
    fn stick_has_a_dead_zone_with_hysteresis() {
        assert_eq!(stick_direction(0.4, 0.0, None), None);
        assert_eq!(stick_direction(0.6, 0.1, None), Some(Action::Right));
        assert_eq!(
            stick_direction(0.4, 0.0, Some(Action::Right)),
            Some(Action::Right)
        );
        assert_eq!(stick_direction(0.3, 0.0, Some(Action::Right)), None);
        assert_eq!(stick_direction(0.1, 0.9, None), Some(Action::Up));
        assert_eq!(stick_direction(0.1, -0.9, None), Some(Action::Down));
    }
}
