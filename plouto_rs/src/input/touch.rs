//! Multi-pointer touch controls shared by Android event handling and the HUD.
//! Coordinates use physical pixels with the game's screen convention: origin at
//! bottom-left, +x right, +y up. Layout dimensions are expressed in density-scaled dp.

use std::collections::HashMap;

use crate::input::mapping::apply_radial_deadzone;

const STICK_RADIUS_DP: f32 = 80.0;
const STICK_DEADZONE: f32 = 0.18;
const TAP_SLOP_DP: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Debug, Clone, Copy)]
pub struct TouchEvent {
    pub id: u64,
    pub phase: TouchPhase,
    pub pos: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchOwner {
    MoveStick,
    AimStick,
    Dash,
    Boost,
    Ultra,
    Pause,
    AutoFire,
    Ui,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TouchRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl TouchRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[0] <= self.x + self.w && p[1] >= self.y && p[1] <= self.y + self.h
    }

    pub fn center(self) -> [f32; 2] {
        [self.x + self.w * 0.5, self.y + self.h * 0.5]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TouchLayout {
    pub width: f32,
    pub height: f32,
    pub density: f32,
    pub safe: f32,
    pub move_zone: TouchRect,
    pub aim_zone: TouchRect,
    pub dash_button: TouchRect,
    pub boost_button: TouchRect,
    pub ultra_button: TouchRect,
    pub pause_button: TouchRect,
    pub auto_fire_button: TouchRect,
    pub move_idle: [f32; 2],
    pub aim_idle: [f32; 2],
}

impl TouchLayout {
    pub fn new(width: u32, height: u32, density: f32) -> Self {
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let d = if density.is_finite() {
            density.clamp(1.0, 4.0)
        } else {
            1.0
        };
        let dp = |value: f32| value * d;
        let safe = dp(24.0);
        let button = dp(68.0);
        let rect_at = |cx: f32, cy: f32, side: f32| {
            TouchRect::new(cx - side * 0.5, cy - side * 0.5, side, side)
        };
        let right = w - safe;
        let bottom = safe;
        let dash = rect_at(right - dp(245.0), bottom + dp(162.0), button);
        let boost = rect_at(right - dp(163.0), bottom + dp(226.0), button);
        let ultra = rect_at(right - dp(57.0), bottom + dp(176.0), button);
        let pause = TouchRect::new(w - safe - dp(48.0), h - safe - dp(48.0), dp(48.0), dp(48.0));
        let auto_fire = TouchRect::new(safe, h - safe - dp(105.0), dp(105.0), dp(38.0));

        Self {
            width: w,
            height: h,
            density: d,
            safe,
            move_zone: TouchRect::new(safe, bottom, (w * 0.42 - safe).max(0.0), h * 0.68 - bottom),
            aim_zone: TouchRect::new(
                w * 0.58,
                bottom,
                (right - w * 0.58).max(0.0),
                h * 0.56 - bottom,
            ),
            dash_button: dash,
            boost_button: boost,
            ultra_button: ultra,
            pause_button: pause,
            auto_fire_button: auto_fire,
            move_idle: [safe + w * 0.18, bottom + dp(82.0)],
            aim_idle: [right - w * 0.18, bottom + dp(82.0)],
        }
    }

    pub fn stick_radius(self) -> f32 {
        STICK_RADIUS_DP * self.density
    }

    fn owner_for_down(
        self,
        p: [f32; 2],
        playing: bool,
        move_busy: bool,
        aim_busy: bool,
    ) -> TouchOwner {
        if playing {
            if self.pause_button.contains(p) {
                return TouchOwner::Pause;
            }
            if self.auto_fire_button.contains(p) {
                return TouchOwner::AutoFire;
            }
            // Action buttons claim contacts before either stick activation zone.
            if self.dash_button.contains(p) {
                return TouchOwner::Dash;
            }
            if self.ultra_button.contains(p) {
                return TouchOwner::Ultra;
            }
            if self.boost_button.contains(p) {
                return TouchOwner::Boost;
            }
            if self.move_zone.contains(p) && !move_busy {
                return TouchOwner::MoveStick;
            }
            if self.aim_zone.contains(p) && !aim_busy {
                return TouchOwner::AimStick;
            }
        }
        TouchOwner::Ui
    }
}

#[derive(Debug, Clone, Copy)]
struct Pointer {
    owner: TouchOwner,
    start: [f32; 2],
    current: [f32; 2],
    max_distance: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TouchTransition {
    pub owner: Option<TouchOwner>,
    pub ui_tap: Option<[f32; 2]>,
    pub dash_pressed: bool,
    pub ultra_pressed: bool,
    pub pause_pressed: bool,
    pub auto_fire_toggled: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TouchSample {
    pub move_dir: [f32; 2],
    pub aim_dir: Option<[f32; 2]>,
    pub aim_strength: f32,
    pub fire_held: bool,
    pub boost_held: bool,
    pub ultra_held: bool,
}

#[derive(Default)]
pub struct TouchControls {
    pointers: HashMap<u64, Pointer>,
    move_pointer: Option<u64>,
    aim_pointer: Option<u64>,
}

impl TouchControls {
    pub fn on_event(
        &mut self,
        event: TouchEvent,
        layout: TouchLayout,
        playing: bool,
    ) -> TouchTransition {
        match event.phase {
            TouchPhase::Down => {
                if self.pointers.contains_key(&event.id) {
                    return TouchTransition::default();
                }
                let owner = layout.owner_for_down(
                    event.pos,
                    playing,
                    self.move_pointer.is_some(),
                    self.aim_pointer.is_some(),
                );
                self.pointers.insert(
                    event.id,
                    Pointer {
                        owner,
                        start: event.pos,
                        current: event.pos,
                        max_distance: 0.0,
                    },
                );
                match owner {
                    TouchOwner::MoveStick => self.move_pointer = Some(event.id),
                    TouchOwner::AimStick => self.aim_pointer = Some(event.id),
                    _ => {}
                }
                TouchTransition {
                    owner: Some(owner),
                    dash_pressed: owner == TouchOwner::Dash,
                    ultra_pressed: owner == TouchOwner::Ultra,
                    pause_pressed: owner == TouchOwner::Pause,
                    auto_fire_toggled: owner == TouchOwner::AutoFire,
                    ..TouchTransition::default()
                }
            }
            TouchPhase::Move => {
                let Some(pointer) = self.pointers.get_mut(&event.id) else {
                    return TouchTransition::default();
                };
                pointer.current = event.pos;
                pointer.max_distance = pointer.max_distance.max(distance(pointer.start, event.pos));
                TouchTransition {
                    owner: Some(pointer.owner),
                    ..TouchTransition::default()
                }
            }
            TouchPhase::Up => {
                let Some(pointer) = self.pointers.remove(&event.id) else {
                    return TouchTransition::default();
                };
                if self.move_pointer == Some(event.id) {
                    self.move_pointer = None;
                }
                if self.aim_pointer == Some(event.id) {
                    self.aim_pointer = None;
                }
                // A drag that returns to its starting point is still a drag.
                let moved = pointer.max_distance.max(distance(pointer.start, event.pos));
                let ui_tap = (pointer.owner == TouchOwner::Ui
                    && moved <= TAP_SLOP_DP * layout.density)
                    .then_some(event.pos);
                TouchTransition {
                    owner: Some(pointer.owner),
                    ui_tap,
                    ..TouchTransition::default()
                }
            }
            TouchPhase::Cancel => {
                let Some(pointer) = self.pointers.remove(&event.id) else {
                    return TouchTransition::default();
                };
                if self.move_pointer == Some(event.id) {
                    self.move_pointer = None;
                }
                if self.aim_pointer == Some(event.id) {
                    self.aim_pointer = None;
                }
                TouchTransition {
                    owner: Some(pointer.owner),
                    ..TouchTransition::default()
                }
            }
        }
    }

    pub fn sample(&mut self, layout: TouchLayout) -> TouchSample {
        let move_dir = self
            .move_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| stick_vector(p.start, p.current, layout))
            .unwrap_or([0.0, 0.0]);
        let aim_raw = self
            .aim_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| stick_vector(p.start, p.current, layout));
        let aim = aim_raw;
        let aim_strength = aim
            .map(|v| (v[0] * v[0] + v[1] * v[1]).sqrt())
            .unwrap_or(0.0);
        let sample = TouchSample {
            move_dir,
            aim_dir: aim.filter(|v| v[0] * v[0] + v[1] * v[1] > 1.0e-8),
            aim_strength,
            fire_held: aim_strength > 0.5,
            boost_held: self.pointers.values().any(|p| p.owner == TouchOwner::Boost),
            ultra_held: self.pointers.values().any(|p| p.owner == TouchOwner::Ultra),
        };
        sample
    }

    pub fn stick_visuals(&self) -> (Option<([f32; 2], [f32; 2])>, Option<([f32; 2], [f32; 2])>) {
        let movement = self
            .move_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| (p.start, p.current));
        let aim = self
            .aim_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| (p.start, p.current));
        (movement, aim)
    }

    pub fn is_held(&self, owner: TouchOwner) -> bool {
        self.pointers.values().any(|pointer| pointer.owner == owner)
    }

    pub fn cancel_all(&mut self) {
        self.pointers.clear();
        self.move_pointer = None;
        self.aim_pointer = None;
    }
}

fn stick_vector(origin: [f32; 2], current: [f32; 2], layout: TouchLayout) -> [f32; 2] {
    let radius = STICK_RADIUS_DP * layout.density;
    let dx = current[0] - origin[0];
    let dy = current[1] - origin[1];
    let mag = (dx * dx + dy * dy).sqrt();
    if mag <= 0.001 {
        return [0.0, 0.0];
    }
    let scale = mag.min(radius) / radius / mag;
    apply_radial_deadzone([dx * scale, dy * scale], STICK_DEADZONE)
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: u64, phase: TouchPhase, pos: [f32; 2]) -> TouchEvent {
        TouchEvent { id, phase, pos }
    }

    #[test]
    fn ui_drag_returning_to_start_does_not_tap() {
        let layout = TouchLayout::new(1000, 600, 2.0);
        let mut controls = TouchControls::default();
        let start = [100.0, 100.0];
        controls.on_event(event(1, TouchPhase::Down, start), layout, false);
        controls.on_event(event(1, TouchPhase::Move, [150.0, 100.0]), layout, false);
        let result = controls.on_event(event(1, TouchPhase::Up, start), layout, false);
        assert!(result.ui_tap.is_none());

        controls.on_event(event(2, TouchPhase::Down, start), layout, false);
        controls.on_event(event(2, TouchPhase::Move, [110.0, 100.0]), layout, false);
        assert_eq!(
            controls
                .on_event(event(2, TouchPhase::Up, start), layout, false)
                .ui_tap,
            Some(start)
        );
    }

    #[test]
    fn cancelling_one_stick_preserves_the_other_and_releases_buttons() {
        let layout = TouchLayout::new(1000, 600, 1.0);
        let mut controls = TouchControls::default();
        let movement = layout.move_idle;
        let aim = layout.aim_idle;
        assert_eq!(
            controls
                .on_event(event(1, TouchPhase::Down, movement), layout, true)
                .owner,
            Some(TouchOwner::MoveStick)
        );
        assert_eq!(
            controls
                .on_event(event(2, TouchPhase::Down, aim), layout, true)
                .owner,
            Some(TouchOwner::AimStick)
        );
        controls.on_event(
            event(1, TouchPhase::Move, [movement[0] + 80.0, movement[1]]),
            layout,
            true,
        );
        controls.on_event(
            event(2, TouchPhase::Move, [aim[0] - 80.0, aim[1]]),
            layout,
            true,
        );
        assert!(controls.sample(layout).fire_held);
        controls.on_event(event(1, TouchPhase::Cancel, movement), layout, true);
        let sample = controls.sample(layout);
        assert_eq!(sample.move_dir, [0.0, 0.0]);
        assert!(sample.fire_held);
        let boost = layout.boost_button.center();
        assert_eq!(
            controls
                .on_event(event(3, TouchPhase::Down, boost), layout, true)
                .owner,
            Some(TouchOwner::Boost)
        );
        assert!(controls.sample(layout).boost_held);
        controls.cancel_all();
        let sample = controls.sample(layout);
        assert!(!sample.fire_held && !sample.boost_held);
    }
}
