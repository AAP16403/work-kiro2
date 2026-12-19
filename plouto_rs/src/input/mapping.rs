//! Input mapping shared by keyboard, pointer, touch and gamepad.
//!
//! Nothing in this module touches gilrs or the game state. Inputs are raw
//! stick values in the range -1..1 with the Y axis pointing UP (positive y),
//! which matches the gilrs convention used by `PadSnapshot`.
//!
//! Keyboard, gamepad and touch express directions in screen axes. Convert
//! them once at the boundary so the ship and reticle follow those directions.

use crate::sim::math::Vec2;

/// Winit reports rightward and downward physical pixels from the top-left.
/// The HUD and world projection use rightward and upward pixels.
pub fn window_to_screen(pos: [f32; 2], height: f32) -> [f32; 2] {
    [pos[0], height - pos[1]]
}

/// Default radial deadzone applied to both sticks.
pub const DEFAULT_DEADZONE: f32 = 0.18;

/// Trigger value (0..1) above which a trigger counts as pressed.
pub const TRIGGER_THRESHOLD: f32 = 0.35;

/// Right-stick magnitude (after deadzone) above which the stick also counts as
/// holding fire, so pushing the aim stick fires without a trigger or bumper.
pub const AIM_FIRE_THRESHOLD: f32 = 0.5;

/// World units in front of the player where the virtual aim point is placed.
pub const AIM_DISTANCE: f32 = 260.0;

/// Raw left-stick magnitude above which a menu navigation direction is produced.
const NAV_THRESHOLD: f32 = 0.6;

/// Delay before a held menu direction starts repeating, in seconds.
const NAV_INITIAL_DELAY: f32 = 0.35;

/// Interval between repeats while a menu direction stays held, in seconds.
const NAV_REPEAT_INTERVAL: f32 = 0.12;

/// Radial deadzone. Magnitudes at or below `deadzone` map to zero. Above it the
/// magnitude is rescaled so the output runs from 0 at the deadzone edge to 1 at
/// full deflection, clamped to 1. Direction is preserved.
///
/// `deadzone` is clamped to 0..0.99 so the rescale never divides by zero.
/// Non-finite input yields zero.
pub fn apply_radial_deadzone(v: [f32; 2], deadzone: f32) -> [f32; 2] {
    let mag = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if !mag.is_finite() {
        return [0.0, 0.0];
    }
    let dz = if deadzone.is_finite() {
        deadzone.clamp(0.0, 0.99)
    } else {
        DEFAULT_DEADZONE
    };
    if mag <= dz {
        return [0.0, 0.0];
    }
    let out_mag = ((mag - dz) / (1.0 - dz)).min(1.0);
    let scale = out_mag / mag;
    [v[0] * scale, v[1] * scale]
}

/// Invert the isometric projection without scaling analog input strength.
/// Pointer input is already converted by iso_to_world_cam.
pub fn screen_to_world_input(screen: Vec2) -> Vec2 {
    use crate::sim::config::{ISO_SCALE_X, ISO_SCALE_Y};
    let x = screen.x / ISO_SCALE_X;
    let y = screen.y / ISO_SCALE_Y;
    Vec2::new(x + y, y - x).normalized() * screen.length().min(1.0)
}

/// World-space movement vector with the stick's post-deadzone magnitude.
pub fn stick_to_move(v: [f32; 2], deadzone: f32) -> Vec2 {
    let d = apply_radial_deadzone(v, deadzone);
    screen_to_world_input(Vec2::new(d[0], d[1]))
}

/// Normalized world-space aim direction, or `None` while the stick is inside
/// the deadzone. The caller keeps its last aim direction when this returns
/// `None`, so the aim point holds still once the stick is released.
pub fn stick_to_aim_dir(v: [f32; 2], deadzone: f32) -> Option<Vec2> {
    let dir = stick_to_move(v, deadzone);
    if dir.length_squared() <= 1e-12 {
        None
    } else {
        Some(dir.normalized())
    }
}

/// Four-way menu direction. Screen-style: up is y > 0 on the stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavDir4 {
    Up,
    Down,
    Left,
    Right,
}

/// Converts a stick deflection to a four-way menu direction. The dominant axis
/// wins, and the result is `None` unless the magnitude exceeds 0.6. Ties go to
/// the vertical axis.
pub fn stick_to_nav(v: [f32; 2]) -> Option<NavDir4> {
    if !v[0].is_finite() || !v[1].is_finite() {
        return None;
    }
    let mag = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if mag <= NAV_THRESHOLD {
        return None;
    }
    if v[0].abs() > v[1].abs() {
        if v[0] > 0.0 {
            Some(NavDir4::Right)
        } else {
            Some(NavDir4::Left)
        }
    } else if v[1] > 0.0 {
        Some(NavDir4::Up)
    } else {
        Some(NavDir4::Down)
    }
}

/// Key-repeat state for menu navigation.
///
/// A new direction fires immediately. A direction held past 0.35s then repeats
/// every 0.12s. Releasing the stick (`None`) resets the state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavRepeat {
    held: Option<NavDir4>,
    timer: f32,
    repeating: bool,
}

impl NavRepeat {
    pub fn new() -> Self {
        Self {
            held: None,
            timer: 0.0,
            repeating: false,
        }
    }

    /// Feed the current direction and the frame time in seconds. Returns the
    /// direction to act on this frame, or `None`.
    pub fn update(&mut self, dir: Option<NavDir4>, dt: f32) -> Option<NavDir4> {
        let Some(d) = dir else {
            self.held = None;
            self.timer = 0.0;
            self.repeating = false;
            return None;
        };

        if self.held != Some(d) {
            self.held = Some(d);
            self.timer = 0.0;
            self.repeating = false;
            return Some(d);
        }

        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let threshold = if self.repeating {
            NAV_REPEAT_INTERVAL
        } else {
            NAV_INITIAL_DELAY
        };
        // A stalled frame can span many repeats. Emit at most one action per
        // update and retain only the fractional interval, avoiding a burst of
        // queued navigation after the frame resumes.
        let elapsed = self.timer as f64 + dt as f64;
        if elapsed >= threshold as f64 {
            self.timer = ((elapsed - threshold as f64) % NAV_REPEAT_INTERVAL as f64) as f32;
            self.repeating = true;
            return Some(d);
        }
        self.timer = elapsed as f32;
        None
    }
}

impl Default for NavRepeat {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_does_not_queue_repeats_after_a_stalled_frame() {
        let mut repeat = NavRepeat::new();
        let up = Some(NavDir4::Up);
        assert_eq!(repeat.update(up, 0.0), up);
        assert_eq!(repeat.update(up, 10.0), up);
        assert_eq!(repeat.update(up, 0.0), None);
        assert_eq!(repeat.update(up, 0.0), None);
    }

    #[test]
    fn navigation_restarts_on_release_and_direction_change() {
        let mut repeat = NavRepeat::new();
        let up = Some(NavDir4::Up);
        let right = Some(NavDir4::Right);
        assert_eq!(repeat.update(up, 0.0), up);
        assert_eq!(repeat.update(up, 0.2), None);
        assert_eq!(repeat.update(up, 0.16), up);
        assert_eq!(repeat.update(right, 0.0), right);
        assert_eq!(repeat.update(None, 0.0), None);
        assert_eq!(repeat.update(right, 0.0), right);
    }

    #[test]
    fn projected_steering_and_aim_follow_the_stick_in_all_eight_directions() {
        use crate::sim::math::to_iso_vec;
        for x in -1..=1 {
            for y in -1..=1 {
                let screen = Vec2::new(x as f32, y as f32).normalized();
                let stick = [screen.x * 0.6, screen.y * 0.6];
                let movement = stick_to_move(stick, 0.2);
                let aim = stick_to_aim_dir(stick, 0.2);
                if screen == Vec2::ZERO {
                    assert_eq!(movement, Vec2::ZERO);
                    assert_eq!(aim, None);
                } else {
                    assert!((movement.length() - 0.5).abs() < 1e-5);
                    assert!((to_iso_vec(movement) - screen).length() < 1e-5);
                    assert!((to_iso_vec(aim.unwrap()) - screen).length() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn invalid_stick_values_are_neutral() {
        assert_eq!(
            apply_radial_deadzone([f32::NAN, 0.0], DEFAULT_DEADZONE),
            [0.0, 0.0]
        );
        assert_eq!(stick_to_nav([f32::INFINITY, 1.0]), None);
        assert_eq!(stick_to_nav([0.0, 1.0]), Some(NavDir4::Up));
    }
}
