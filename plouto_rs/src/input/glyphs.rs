//! Controller and keyboard labels for menus and HUD hints.

/// Which input device the player is currently using.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputDevice {
    #[default]
    KeyboardMouse,
    Gamepad,
    Touch,
}

/// One-line controls summary for menus.
pub fn controls_hint(d: InputDevice) -> String {
    use crate::input::bindings::{label, move_label, Action};
    String::from(match d {
        InputDevice::KeyboardMouse => {
            return format!(
                "{} Move  |  Click Shoot  |  {} Dash  |  {} Boost  |  {} / RMB Ultra",
                move_label(),
                label(Action::Dash),
                label(Action::Boost),
                label(Action::Ultra),
            )
        }
        InputDevice::Gamepad => {
            "L-Stick Move  |  R-Stick Aim  |  RT Fire  |  A Dash  |  LT Boost  |  Y Ultra  |  Start Pause"
        }
        InputDevice::Touch => "Left Stick Move  |  Right Stick Aim / Fire  |  Dash  |  Boost  |  Ultra  |  Pause",
    })
}

/// Label for the confirm action.
pub fn confirm_label(d: InputDevice) -> &'static str {
    match d {
        InputDevice::KeyboardMouse => "Enter",
        InputDevice::Gamepad => "A",
        InputDevice::Touch => "Tap",
    }
}

/// Label for the back / cancel action.
pub fn back_label(d: InputDevice) -> &'static str {
    match d {
        InputDevice::KeyboardMouse => "Esc",
        InputDevice::Gamepad => "B",
        InputDevice::Touch => "Back",
    }
}
