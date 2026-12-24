//! Rebindable gameplay keys. Menus keep their fixed keys, arrows always also move and Esc
//! always also pauses. `label` is what every on-screen key caption prints.

use std::sync::RwLock;

use serde_json::{Map, Value};
use winit::keyboard::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    Dash,
    Boost,
    Ultra,
    AutoFire,
    Pause,
}

pub const ACTIONS: [Action; 9] = [
    Action::MoveUp,
    Action::MoveDown,
    Action::MoveLeft,
    Action::MoveRight,
    Action::Dash,
    Action::Boost,
    Action::Ultra,
    Action::AutoFire,
    Action::Pause,
];

impl Action {
    pub fn title(self) -> &'static str {
        match self {
            Action::MoveUp => "Move Up",
            Action::MoveDown => "Move Down",
            Action::MoveLeft => "Move Left",
            Action::MoveRight => "Move Right",
            Action::Dash => "Dash",
            Action::Boost => "Boost",
            Action::Ultra => "Ultra",
            Action::AutoFire => "Auto-Fire",
            Action::Pause => "Pause",
        }
    }

    fn setting_key(self) -> &'static str {
        match self {
            Action::MoveUp => "move_up",
            Action::MoveDown => "move_down",
            Action::MoveLeft => "move_left",
            Action::MoveRight => "move_right",
            Action::Dash => "dash",
            Action::Boost => "boost",
            Action::Ultra => "ultra",
            Action::AutoFire => "auto_fire",
            Action::Pause => "pause",
        }
    }
}

macro_rules! keys {
    ($(($code:ident, $label:expr)),* $(,)?) => {
        /// Keys that can be bound: (key, saved name, caption).
        const KEYS: &[(KeyCode, &str, &str)] = &[$((KeyCode::$code, stringify!($code), $label)),*];
    };
}

keys![
    (KeyA, "A"), (KeyB, "B"), (KeyC, "C"), (KeyD, "D"), (KeyE, "E"), (KeyF, "F"), (KeyG, "G"),
    (KeyH, "H"), (KeyI, "I"), (KeyJ, "J"), (KeyK, "K"), (KeyL, "L"), (KeyM, "M"), (KeyN, "N"),
    (KeyO, "O"), (KeyP, "P"), (KeyQ, "Q"), (KeyR, "R"), (KeyS, "S"), (KeyT, "T"), (KeyU, "U"),
    (KeyV, "V"), (KeyW, "W"), (KeyX, "X"), (KeyY, "Y"), (KeyZ, "Z"),
    (Digit0, "0"), (Digit1, "1"), (Digit2, "2"), (Digit3, "3"), (Digit4, "4"),
    (Digit5, "5"), (Digit6, "6"), (Digit7, "7"), (Digit8, "8"), (Digit9, "9"),
    (Numpad0, "NUM 0"), (Numpad1, "NUM 1"), (Numpad2, "NUM 2"), (Numpad3, "NUM 3"),
    (Numpad4, "NUM 4"), (Numpad5, "NUM 5"), (Numpad6, "NUM 6"), (Numpad7, "NUM 7"),
    (Numpad8, "NUM 8"), (Numpad9, "NUM 9"), (NumpadEnter, "NUM ENTER"),
    (Space, "SPACE"), (ShiftLeft, "SHIFT"), (ControlLeft, "CTRL"), (AltLeft, "ALT"),
    (Tab, "TAB"), (CapsLock, "CAPS"), (Enter, "ENTER"), (Backspace, "BACKSPACE"),
    (Comma, ","), (Period, "."), (Slash, "/"), (Semicolon, ";"), (Quote, "'"),
    (BracketLeft, "["), (BracketRight, "]"), (Backslash, "\\"), (Minus, "-"), (Equal, "="),
    (Backquote, "`"),
];

/// Both Shift, Ctrl and Alt keys count as one.
fn normalize(code: KeyCode) -> KeyCode {
    match code {
        KeyCode::ShiftRight => KeyCode::ShiftLeft,
        KeyCode::ControlRight => KeyCode::ControlLeft,
        KeyCode::AltRight => KeyCode::AltLeft,
        other => other,
    }
}

fn entry(code: KeyCode) -> Option<&'static (KeyCode, &'static str, &'static str)> {
    let code = normalize(code);
    KEYS.iter().find(|k| k.0 == code)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bindings([KeyCode; 9]);

impl Default for Bindings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Bindings {
    pub const DEFAULT: Bindings = Bindings([
        KeyCode::KeyW,
        KeyCode::KeyS,
        KeyCode::KeyA,
        KeyCode::KeyD,
        KeyCode::Space,
        KeyCode::ShiftLeft,
        KeyCode::KeyQ,
        KeyCode::KeyF,
        KeyCode::KeyP,
    ]);

    pub fn key(&self, action: Action) -> KeyCode {
        self.0[action as usize]
    }

    pub fn matches(&self, action: Action, code: KeyCode) -> bool {
        self.key(action) == normalize(code)
    }

    /// Binds `code` to `action`; an action already using it takes the old key.
    /// False for keys that cannot be bound (Esc, arrows, function keys).
    pub fn assign(&mut self, action: Action, code: KeyCode) -> bool {
        let Some(&(code, _, _)) = entry(code) else {
            return false;
        };
        let old = self.0[action as usize];
        if let Some(other) = self.0.iter().position(|k| *k == code) {
            self.0[other] = old;
        }
        self.0[action as usize] = code;
        true
    }

    pub fn label(&self, action: Action) -> &'static str {
        entry(self.key(action)).map_or("?", |k| k.2)
    }

    /// Reads the saved object. Missing, unknown or repeated keys fall back to free defaults.
    pub fn from_json(value: Option<&Value>) -> Self {
        let saved: [Option<KeyCode>; 9] = std::array::from_fn(|i| {
            let name = value?.get(ACTIONS[i].setting_key())?.as_str()?;
            KEYS.iter().find(|k| k.1 == name).map(|k| k.0)
        });
        let mut out: [Option<KeyCode>; 9] = [None; 9];
        for i in 0..9 {
            if let Some(code) = saved[i].filter(|c| !out.contains(&Some(*c))) {
                out[i] = Some(code);
            }
        }
        for i in 0..9 {
            if out[i].is_none() {
                let spare = std::iter::once(Self::DEFAULT.0[i])
                    .chain(Self::DEFAULT.0)
                    .chain(KEYS.iter().map(|k| k.0))
                    .find(|c| !out.contains(&Some(*c)));
                out[i] = spare;
            }
        }
        Bindings(std::array::from_fn(|i| out[i].unwrap_or(Self::DEFAULT.0[i])))
    }

    pub fn to_json(&self) -> Value {
        let map: Map<String, Value> = ACTIONS
            .iter()
            .filter_map(|&a| {
                let name = entry(self.key(a))?.1;
                Some((a.setting_key().to_string(), Value::from(name)))
            })
            .collect();
        Value::Object(map)
    }
}

static ACTIVE: RwLock<Bindings> = RwLock::new(Bindings::DEFAULT);

/// Sets the bindings that captions print.
pub fn set_active(bindings: Bindings) {
    if let Ok(mut active) = ACTIVE.write() {
        *active = bindings;
    }
}

pub fn active() -> Bindings {
    ACTIVE.read().map(|b| *b).unwrap_or_default()
}

/// Caption of the key bound to `action`, e.g. "SPACE".
pub fn label(action: Action) -> &'static str {
    active().label(action)
}

/// The four movement keys, e.g. "WASD" or "I/J/K/L".
pub fn move_label() -> String {
    let keys = [
        Action::MoveUp,
        Action::MoveLeft,
        Action::MoveDown,
        Action::MoveRight,
    ]
    .map(label);
    if keys.iter().all(|k| k.chars().count() == 1) {
        keys.concat()
    } else {
        keys.join("/")
    }
}
