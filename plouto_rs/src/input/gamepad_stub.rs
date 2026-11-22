//! Android gamepad support is left to Android's touch controls for this port.
//! Keep the desktop-facing API available so shared application code compiles.

use crate::input::rumble::RumbleRequest;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    LeftBumper,
    RightBumper,
    Start,
    Select,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PadEvent {
    Pressed(PadButton),
    Released(PadButton),
    Connected(String),
    Disconnected,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PadSnapshot {
    pub connected: bool,
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub held: [bool; 12],
}

pub struct GamepadManager;

impl GamepadManager {
    pub fn new() -> Self {
        Self
    }

    pub fn poll(&mut self) -> Vec<PadEvent> {
        Vec::new()
    }

    pub fn snapshot(&self) -> PadSnapshot {
        PadSnapshot::default()
    }

    pub fn is_held(&self, _button: PadButton) -> bool {
        false
    }

    pub fn rumble(&mut self, _request: RumbleRequest) {}
}

impl Default for GamepadManager {
    fn default() -> Self {
        Self::new()
    }
}
