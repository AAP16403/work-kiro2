//! Multi-pointer touch controls shared by Android event handling and the HUD.
//! Coordinates use physical pixels with the game's screen convention: origin at
//! bottom-left, +x right, +y up. Layout dimensions are expressed in density-scaled dp.

use std::collections::HashMap;
use std::f32::consts::PI;

use crate::android_platform::SafeInsets;
use crate::input::mapping::{screen_to_world_input, window_to_screen};
use crate::sim::math::Vec2;

/// Default touch radial deadzone (much tighter than analog gamepad sticks
/// because capacitive touchscreens have zero mechanical drift).
pub const DEFAULT_TOUCH_DEADZONE: f32 = 0.06;
pub const TOUCH_DEADZONE_MIN: f32 = 0.02;
pub const TOUCH_DEADZONE_MAX: f32 = 0.24;
pub const TOUCH_DEADZONE_STEP: f32 = 0.02;

pub const DEFAULT_TOUCH_SCALE: f32 = 1.0;
pub const TOUCH_SCALE_MIN: f32 = 0.80;
pub const TOUCH_SCALE_MAX: f32 = 1.20;
pub const TOUCH_SCALE_STEP: f32 = 0.10;

pub const DEFAULT_TOUCH_OPACITY: f32 = 0.80;
pub const TOUCH_OPACITY_MIN: f32 = 0.30;
pub const TOUCH_OPACITY_MAX: f32 = 1.00;
pub const TOUCH_OPACITY_STEP: f32 = 0.10;

/// Post-deadzone aim magnitude thresholds for manual firing (with hysteresis
/// so firing never flickers when hovering near the threshold).
pub const TOUCH_AIM_FIRE_ON: f32 = 0.28;
pub const TOUCH_AIM_FIRE_OFF: f32 = 0.18;

/// Gentle power curve on movement magnitude for fine micro-dodging near center
/// with a C1-smooth start out of the deadzone.
const TOUCH_MOVE_CURVE: f32 = 1.15;
/// Tiny spatial deadband (dp) to filter stationary capacitive sensor jitter.
const TOUCH_MOVE_JITTER_DP: f32 = 0.5;
const TAP_SLOP_DP: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TouchStickMode {
    /// Floating origin anchored on touch-down that follows (leashes) the thumb
    /// past the outer rim so direction reversals stay immediate.
    #[default]
    Dynamic,
    /// Fixed corner-anchored origin at `move_idle` / `aim_idle`.
    Fixed,
}

impl TouchStickMode {
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "fixed" => Self::Fixed,
            _ => Self::Dynamic,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dynamic => "dynamic",
            Self::Fixed => "fixed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dynamic => "Dynamic",
            Self::Fixed => "Fixed",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Dynamic => Self::Fixed,
            Self::Fixed => Self::Dynamic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TouchHandedness {
    /// Movement stick on the left, aim stick and action cluster on the right.
    #[default]
    Right,
    /// Mirrored layout: aim stick and action cluster on the left, movement on the right.
    Left,
}

impl TouchHandedness {
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "left" => Self::Left,
            _ => Self::Right,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Left => "left",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "Right-Handed",
            Self::Left => "Left-Handed",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchConfig {
    pub deadzone: f32,
    pub stick_mode: TouchStickMode,
    pub handedness: TouchHandedness,
    pub scale: f32,
    pub opacity: f32,
}

impl Default for TouchConfig {
    fn default() -> Self {
        Self {
            deadzone: DEFAULT_TOUCH_DEADZONE,
            stick_mode: TouchStickMode::Dynamic,
            handedness: TouchHandedness::Right,
            scale: DEFAULT_TOUCH_SCALE,
            opacity: DEFAULT_TOUCH_OPACITY,
        }
    }
}

impl TouchConfig {
    pub fn sanitized(self) -> Self {
        Self {
            deadzone: if self.deadzone.is_finite() {
                self.deadzone.clamp(TOUCH_DEADZONE_MIN, TOUCH_DEADZONE_MAX)
            } else {
                DEFAULT_TOUCH_DEADZONE
            },
            stick_mode: self.stick_mode,
            handedness: self.handedness,
            scale: if self.scale.is_finite() {
                self.scale.clamp(TOUCH_SCALE_MIN, TOUCH_SCALE_MAX)
            } else {
                DEFAULT_TOUCH_SCALE
            },
            opacity: if self.opacity.is_finite() {
                self.opacity.clamp(TOUCH_OPACITY_MIN, TOUCH_OPACITY_MAX)
            } else {
                DEFAULT_TOUCH_OPACITY
            },
        }
    }

    /// Raw stick deflection (0..1) where manual firing starts.
    pub fn aim_fire_raw_on(self) -> f32 {
        let dz = self.sanitized().deadzone;
        dz + TOUCH_AIM_FIRE_ON * (1.0 - dz)
    }

    /// Raw stick deflection (0..1) below which manual firing releases.
    pub fn aim_fire_raw_off(self) -> f32 {
        let dz = self.sanitized().deadzone;
        dz + TOUCH_AIM_FIRE_OFF * (1.0 - dz)
    }
}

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

impl TouchEvent {
    pub fn from_window(id: u64, phase: TouchPhase, pos: [f32; 2], layout: TouchLayout) -> Self {
        Self {
            id,
            phase,
            pos: window_to_screen(pos, layout.height),
        }
    }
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
    pub hud_scale: f32,
    pub safe: f32,
    pub safe_x: f32,
    pub safe_y: f32,
    pub safe_left: f32,
    pub safe_right: f32,
    pub safe_top: f32,
    pub safe_bottom: f32,
    pub config: TouchConfig,
    pub stick_radius_px: f32,
    pub button_radius: f32,
    pub button_hit_radius: f32,
    pub move_zone: TouchRect,
    pub aim_zone: TouchRect,
    pub dash_button: TouchRect,
    pub boost_button: TouchRect,
    pub ultra_button: TouchRect,
    pub pause_button: TouchRect,
    pub pause_hit: TouchRect,
    pub auto_fire_button: TouchRect,
    pub auto_fire_hit: TouchRect,
    pub move_idle: [f32; 2],
    pub aim_idle: [f32; 2],
}

impl TouchLayout {
    pub fn new(width: u32, height: u32, density: f32) -> Self {
        Self::new_with_config_and_insets(
            width,
            height,
            density,
            TouchConfig::default(),
            SafeInsets::ZERO,
        )
    }

    pub fn new_with_config(width: u32, height: u32, density: f32, config: TouchConfig) -> Self {
        Self::new_with_config_and_insets(width, height, density, config, SafeInsets::ZERO)
    }

    pub fn new_with_config_and_insets(
        width: u32,
        height: u32,
        density: f32,
        config: TouchConfig,
        insets: SafeInsets,
    ) -> Self {
        let config = config.sanitized();
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let d = if density.is_finite() {
            density.clamp(1.0, 4.0)
        } else {
            1.0
        };
        let dp = |value: f32| value * d;
        let w_dp = w / d;
        let h_dp = h / d;
        let clamped_insets = insets.clamped_for(w, h);

        let hs = (h_dp / 430.0).clamp(0.76, 1.18);
        let min_v_dp = (h_dp * 0.032).clamp(10.0, 20.0);
        let min_x_dp = if w_dp / h_dp.max(1.0) > 1.9 {
            min_v_dp.max(18.0)
        } else {
            min_v_dp
        };
        let safe_left = clamped_insets.left.max(dp(min_x_dp));
        let safe_right = clamped_insets.right.max(dp(min_x_dp));
        let safe_top = clamped_insets.top.max(dp(min_v_dp));
        let safe_bottom = clamped_insets.bottom.max(dp(min_v_dp));
        let safe_x = safe_left.max(safe_right);
        let safe_y = safe_bottom;
        let usable_w = (w - safe_left - safe_right).max(1.0);
        let usable_h = (h - safe_top - safe_bottom).max(1.0);
        let top = h - safe_top;
        let mirrored = config.handedness == TouchHandedness::Left;

        // Compact, responsive stick & action sizes that keep the arena open on small phones.
        let usable_h_dp = usable_h / d;
        let stick_r_dp = ((usable_h_dp * 0.145).clamp(44.0, 66.0) * config.scale).clamp(38.0, 78.0);
        let btn_r_dp = ((usable_h_dp * 0.068).clamp(21.0, 30.0) * config.scale).clamp(20.0, 34.0);
        let stick_pad_dp = (usable_h_dp * 0.045).clamp(12.0, 28.0);

        let stick_r = dp(stick_r_dp);
        let btn_r = dp(btn_r_dp);
        let stick_pad = dp(stick_pad_dp);

        let left_idle = [
            (safe_left + stick_r + stick_pad).min(safe_left + usable_w * 0.30),
            (safe_bottom + stick_r + stick_pad).min(safe_bottom + usable_h * 0.44),
        ];
        let right_idle = [
            (w - safe_right - stick_r - stick_pad).max(w - safe_right - usable_w * 0.30),
            (safe_bottom + stick_r + stick_pad).min(safe_bottom + usable_h * 0.44),
        ];
        let (move_idle, aim_idle) = if mirrored {
            (right_idle, left_idle)
        } else {
            (left_idle, right_idle)
        };

        // Ergonomic thumb arc hugging the upper-inner-to-top rim of the aim stick.
        // Right-handed: Dash 180°, Boost 132°, Ultra 84°. Left-handed mirrors across x.
        let ring_extra_dp = 6.0;
        let btn_gap_dp = (usable_h_dp * 0.024).clamp(6.0, 12.0);
        let min_sep_dp = 2.0 * (btn_r_dp + ring_extra_dp) + btn_gap_dp;
        let angle_step = 48.0 * PI / 180.0;
        let min_arc_for_sep = min_sep_dp / (2.0 * (angle_step * 0.5).sin());
        let arc_gap_dp = (usable_h_dp * 0.032).clamp(10.0, 18.0);
        let max_arc_x = if mirrored {
            (w_dp * 0.48 - aim_idle[0] / d - btn_r_dp - 6.0).max(min_arc_for_sep * 0.75)
        } else {
            (aim_idle[0] / d - w_dp * 0.52 - btn_r_dp - 6.0).max(min_arc_for_sep * 0.75)
        };
        let arc_r_dp = (stick_r_dp + btn_r_dp + arc_gap_dp)
            .max(min_arc_for_sep)
            .min(max_arc_x.max(stick_r_dp + btn_r_dp + 6.0));
        let arc_r = dp(arc_r_dp);

        let rect_circle =
            |cx: f32, cy: f32, r: f32| TouchRect::new(cx - r, cy - r, r * 2.0, r * 2.0);
        let (x_min, x_max) = if mirrored {
            (safe_left + btn_r, (w * 0.48 - btn_r).max(safe_left + btn_r))
        } else {
            (
                (w * 0.52 + btn_r).min(w - safe_right - btn_r),
                w - safe_right - btn_r,
            )
        };
        let at_angle = |deg: f32| -> [f32; 2] {
            let rad = deg * PI / 180.0;
            let cx = aim_idle[0] + rad.cos() * arc_r;
            let cy = aim_idle[1] + rad.sin() * arc_r;
            [
                cx.clamp(x_min, x_max),
                cy.clamp(safe_bottom + btn_r + dp(12.0), top - dp(72.0 * hs) - btn_r),
            ]
        };

        let (dash_center, boost_center, ultra_center) = if mirrored {
            (at_angle(0.0), at_angle(48.0), at_angle(96.0))
        } else {
            (at_angle(180.0), at_angle(132.0), at_angle(84.0))
        };

        // Keep generous hit circles that can never overlap neighboring buttons.
        let pair_min = distance(dash_center, boost_center)
            .min(distance(boost_center, ultra_center))
            .min(distance(dash_center, ultra_center));
        let button_hit_radius = (btn_r + dp(6.0))
            .max(dp(24.0))
            .min((pair_min * 0.48).max(btn_r));

        // Top HUD controls: compact visually on small phones while preserving generous hit boxes.
        let pause_size_dp = (42.0 * hs).max(34.0);
        let pause_size = dp(pause_size_dp);
        let pause_button = TouchRect::new(
            w - safe_right - pause_size,
            top - pause_size,
            pause_size,
            pause_size,
        );
        let pause_hit_size = pause_size.max(dp(48.0));
        let pause_hit_x = (pause_button.x - dp(6.0)).min(w - pause_hit_size).max(0.0);
        let pause_hit_y = (pause_button.y - dp(6.0)).min(h - pause_hit_size).max(0.0);
        let pause_hit = TouchRect::new(pause_hit_x, pause_hit_y, w - pause_hit_x, h - pause_hit_y);

        let top_panel_h_dp = 50.0 * hs;
        let auto_h_dp = (30.0 * hs).max(26.0);
        let auto_w_dp = (96.0 * hs).max(80.0);
        // Clear of the level bar that hangs 14 units under the hull panel.
        let auto_y = top - dp(top_panel_h_dp + 16.0 * hs + auto_h_dp);
        let auto_fire_button = TouchRect::new(safe_left, auto_y, dp(auto_w_dp), dp(auto_h_dp));
        let auto_hit_h = dp(44.0).max(auto_fire_button.h);
        let auto_top_cap = top - dp(top_panel_h_dp + 2.0);
        let auto_hit_y = (auto_fire_button.y + auto_fire_button.h * 0.5 - auto_hit_h * 0.5)
            .max(0.0)
            .min((auto_top_cap - auto_hit_h).max(0.0));
        let auto_fire_hit = TouchRect::new(
            (auto_fire_button.x - dp(6.0)).max(0.0),
            auto_hit_y,
            auto_fire_button.w + dp(12.0),
            (auto_top_cap - auto_hit_y).max(auto_fire_button.h),
        );

        // Extend stick capture zones to the physical left/right/bottom edges so
        // bezel-edge thumb drops never register as dead UI taps.
        let left_zone_top = (h * 0.74).min(auto_fire_hit.y.max(h * 0.56));
        let right_zone_top = (h * 0.74).min((pause_hit.y - dp(4.0)).max(h * 0.56));
        let left_zone = TouchRect::new(0.0, 0.0, w * 0.48, left_zone_top);
        let right_zone = TouchRect::new(w * 0.52, 0.0, w * 0.48, right_zone_top);
        let (move_zone, aim_zone) = if mirrored {
            (right_zone, left_zone)
        } else {
            (left_zone, right_zone)
        };

        Self {
            width: w,
            height: h,
            density: d,
            hud_scale: hs * d,
            safe: safe_y,
            safe_x,
            safe_y,
            safe_left,
            safe_right,
            safe_top,
            safe_bottom,
            config,
            stick_radius_px: stick_r,
            button_radius: btn_r,
            button_hit_radius,
            move_zone,
            aim_zone,
            dash_button: rect_circle(dash_center[0], dash_center[1], btn_r),
            boost_button: rect_circle(boost_center[0], boost_center[1], btn_r),
            ultra_button: rect_circle(ultra_center[0], ultra_center[1], btn_r),
            pause_button,
            pause_hit,
            auto_fire_button,
            auto_fire_hit,
            move_idle,
            aim_idle,
        }
    }

    pub fn stick_radius(self) -> f32 {
        self.stick_radius_px
    }

    fn hit_action_button(self, p: [f32; 2]) -> Option<TouchOwner> {
        let candidates = [
            (TouchOwner::Dash, self.dash_button.center()),
            (TouchOwner::Boost, self.boost_button.center()),
            (TouchOwner::Ultra, self.ultra_button.center()),
        ];
        let mut best: Option<(TouchOwner, f32)> = None;
        for (owner, center) in candidates {
            let dist = distance(p, center);
            if dist <= self.button_hit_radius && best.is_none_or(|(_, best_dist)| dist < best_dist)
            {
                best = Some((owner, dist));
            }
        }
        best.map(|(owner, _)| owner)
    }

    fn owner_for_down(
        self,
        p: [f32; 2],
        playing: bool,
        move_busy: bool,
        aim_busy: bool,
    ) -> TouchOwner {
        if playing {
            if self.pause_hit.contains(p) {
                return TouchOwner::Pause;
            }
            if self.auto_fire_hit.contains(p) {
                return TouchOwner::AutoFire;
            }
            // Action buttons claim contacts before either stick activation zone.
            if let Some(button) = self.hit_action_button(p) {
                return button;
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
    origin: [f32; 2],
    current: [f32; 2],
    max_distance: f32,
    aim_firing: bool,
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
    pub move_dir: Vec2,
    pub aim_dir: Option<Vec2>,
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
                let origin = match (owner, layout.config.stick_mode) {
                    (TouchOwner::MoveStick, TouchStickMode::Fixed) => layout.move_idle,
                    (TouchOwner::AimStick, TouchStickMode::Fixed) => layout.aim_idle,
                    _ => event.pos,
                };
                let aim_firing = if owner == TouchOwner::AimStick {
                    let raw = stick_vector(origin, event.pos, layout);
                    let mag = vec2_len(raw);
                    mag > layout.config.aim_fire_raw_on()
                } else {
                    false
                };
                self.pointers.insert(
                    event.id,
                    Pointer {
                        owner,
                        start: event.pos,
                        origin,
                        current: event.pos,
                        max_distance: 0.0,
                        aim_firing,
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
                pointer.max_distance = pointer.max_distance.max(distance(pointer.start, event.pos));
                let is_stick =
                    matches!(pointer.owner, TouchOwner::MoveStick | TouchOwner::AimStick);
                if is_stick
                    && distance(pointer.current, event.pos) < TOUCH_MOVE_JITTER_DP * layout.density
                {
                    return TouchTransition {
                        owner: Some(pointer.owner),
                        ..TouchTransition::default()
                    };
                }
                pointer.current = event.pos;
                if is_stick && layout.config.stick_mode == TouchStickMode::Dynamic {
                    let radius = layout.stick_radius().max(1.0);
                    let dx = pointer.current[0] - pointer.origin[0];
                    let dy = pointer.current[1] - pointer.origin[1];
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist > radius {
                        let pull = (dist - radius) / dist;
                        pointer.origin[0] += dx * pull;
                        pointer.origin[1] += dy * pull;
                    }
                }
                if pointer.owner == TouchOwner::AimStick {
                    let mag = vec2_len(stick_vector(pointer.origin, pointer.current, layout));
                    if pointer.aim_firing {
                        if mag < layout.config.aim_fire_raw_off() {
                            pointer.aim_firing = false;
                        }
                    } else if mag > layout.config.aim_fire_raw_on() {
                        pointer.aim_firing = true;
                    }
                }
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

    pub fn sample(&self, layout: TouchLayout) -> TouchSample {
        let dz = layout.config.sanitized().deadzone;
        let move_stick = self
            .move_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| stick_vector(p.origin, p.current, layout))
            .unwrap_or([0.0, 0.0]);
        let (aim_stick, aim_firing) = self
            .aim_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| (stick_vector(p.origin, p.current, layout), p.aim_firing))
            .unwrap_or(([0.0, 0.0], false));
        let aim = crate::input::mapping::stick_to_move(aim_stick, dz);
        let fire_held =
            aim_firing && aim.length() >= TOUCH_AIM_FIRE_OFF || aim.length() > TOUCH_AIM_FIRE_ON;
        TouchSample {
            move_dir: stick_to_touch_move(move_stick, dz),
            aim_dir: (aim.length_squared() > 1e-12).then(|| aim.normalized()),
            fire_held,
            boost_held: self.pointers.values().any(|p| p.owner == TouchOwner::Boost),
            ultra_held: self.pointers.values().any(|p| p.owner == TouchOwner::Ultra),
        }
    }

    pub fn stick_visuals(&self) -> (Option<([f32; 2], [f32; 2])>, Option<([f32; 2], [f32; 2])>) {
        let movement = self
            .move_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| (p.origin, p.current));
        let aim = self
            .aim_pointer
            .and_then(|id| self.pointers.get(&id))
            .map(|p| (p.origin, p.current));
        (movement, aim)
    }

    pub fn is_aim_firing(&self) -> bool {
        self.aim_pointer
            .and_then(|id| self.pointers.get(&id))
            .is_some_and(|p| p.aim_firing)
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

fn stick_to_touch_move(raw: [f32; 2], deadzone: f32) -> Vec2 {
    let d = crate::input::mapping::apply_radial_deadzone(raw, deadzone);
    let mag = vec2_len(d);
    if mag <= 1e-6 || !mag.is_finite() {
        return Vec2::ZERO;
    }
    let curved = mag.min(1.0).powf(TOUCH_MOVE_CURVE);
    let scale = curved / mag;
    screen_to_world_input(Vec2::new(d[0] * scale, d[1] * scale))
}

fn stick_vector(origin: [f32; 2], current: [f32; 2], layout: TouchLayout) -> [f32; 2] {
    let radius = layout.stick_radius().max(1.0);
    [
        (current[0] - origin[0]) / radius,
        (current[1] - origin[1]) / radius,
    ]
}

fn vec2_len(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::mapping::AIM_DISTANCE;
    use crate::sim::math::{iso_to_world_cam, to_iso_vec};
    use crate::sim::state::{RunSetup, SimInput, SimState};
    use crate::sim::step::step;

    fn event(id: u64, phase: TouchPhase, pos: [f32; 2]) -> TouchEvent {
        TouchEvent { id, phase, pos }
    }

    #[test]
    fn window_touch_drags_match_desktop_bearings_for_movement_aim_and_fire() {
        for (width, height, density) in [(1280, 720, 1.0), (2400, 1080, 3.0)] {
            let layout = TouchLayout::new(width, height, density);
            for (dx, dy) in [
                (1.0, 0.0),
                (-1.0, 0.0),
                (0.0, 1.0),
                (0.0, -1.0),
                (1.0, 1.0),
                (1.0, -1.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
            ] {
                let mut controls = TouchControls::default();
                for (id, origin, owner) in [
                    (1, layout.move_idle, TouchOwner::MoveStick),
                    (2, layout.aim_idle, TouchOwner::AimStick),
                ] {
                    let os_origin = [origin[0], layout.height - origin[1]];
                    let down = TouchEvent::from_window(id, TouchPhase::Down, os_origin, layout);
                    assert_eq!(controls.on_event(down, layout, true).owner, Some(owner));
                    let distance = layout.stick_radius() * 0.8;
                    let os_end = [os_origin[0] + dx * distance, os_origin[1] + dy * distance];
                    let drag = TouchEvent::from_window(id, TouchPhase::Move, os_end, layout);
                    controls.on_event(drag, layout, true);
                }
                let touch = controls.sample(layout);
                let expected_screen = Vec2::new(dx, -dy).normalized();
                let direction = touch.aim_dir.expect("aim outside the deadzone");
                let desktop_aim = iso_to_world_cam(
                    layout.width * 0.5 + dx * 100.0,
                    layout.height * 0.5 - dy * 100.0,
                    Vec2::ZERO,
                    layout.width,
                    layout.height,
                );
                assert!(direction.dot(desktop_aim.normalized()) > 0.9999);

                let mut state = SimState::new(RunSetup::default());
                let start = state.player.pos;
                step(
                    &mut state,
                    &SimInput {
                        move_dir: touch.move_dir,
                        aim_world: start + direction * AIM_DISTANCE,
                        fire_held: touch.fire_held,
                        ..SimInput::default()
                    },
                    1.0 / 60.0,
                );
                assert!(to_iso_vec(state.player.pos - start).dot(expected_screen) > 0.9999);
                let shot = state
                    .projectiles
                    .iter()
                    .find(|shot| shot.owner == "player")
                    .expect("touch fires");
                assert!(to_iso_vec(shot.vel).dot(expected_screen) > 0.995);
            }
        }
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
        assert_eq!(sample.move_dir, Vec2::ZERO);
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
        assert!(!controls.is_aim_firing());
    }

    #[test]
    fn dynamic_stick_leashes_origin_for_instant_direction_reversal() {
        let layout = TouchLayout::new(1280, 720, 2.0); // 640x360 dp
        let mut controls = TouchControls::default();
        let r = layout.stick_radius();
        let start = layout.move_idle;

        assert_eq!(
            controls
                .on_event(event(1, TouchPhase::Down, start), layout, true)
                .owner,
            Some(TouchOwner::MoveStick)
        );
        // Drag far right (2.5x radius) so the origin follows behind the thumb.
        let far_right = [start[0] + r * 2.5, start[1]];
        controls.on_event(event(1, TouchPhase::Move, far_right), layout, true);
        let (vis_origin, _) = controls.stick_visuals().0.expect("active move stick");
        assert!((vis_origin[0] - (far_right[0] - r)).abs() < 0.01);

        // Pulling left just past the radius from peak reverses immediately instead of
        // forcing the thumb all the way back to `start`.
        let reverse_pos = [far_right[0] - r * 1.35, start[1]];
        controls.on_event(event(1, TouchPhase::Move, reverse_pos), layout, true);
        let sample = controls.sample(layout);
        let screen_move = to_iso_vec(sample.move_dir);
        assert!(
            screen_move.x < -0.99,
            "expected immediate left reversal, got {screen_move:?}"
        );
        assert!(sample.move_dir.length() > 0.2);
    }

    #[test]
    fn fixed_stick_anchors_at_idle_and_low_deadzone_is_responsive() {
        let config = TouchConfig {
            deadzone: DEFAULT_TOUCH_DEADZONE,
            stick_mode: TouchStickMode::Fixed,
            scale: 1.0,
            ..TouchConfig::default()
        };
        let layout = TouchLayout::new_with_config(1280, 720, 2.0, config);
        let r = layout.stick_radius();
        let mut controls = TouchControls::default();

        // Inside deadzone (5% < 6%): stays stationary.
        let inside = [layout.move_idle[0] + r * 0.05, layout.move_idle[1]];
        assert_eq!(
            controls
                .on_event(event(1, TouchPhase::Down, inside), layout, true)
                .owner,
            Some(TouchOwner::MoveStick)
        );
        assert_eq!(controls.sample(layout).move_dir, Vec2::ZERO);

        // At 12% throw (previously completely dead under 18%!): smooth non-zero movement.
        let micro = [layout.move_idle[0] + r * 0.12, layout.move_idle[1]];
        controls.on_event(event(1, TouchPhase::Move, micro), layout, true);
        let sample = controls.sample(layout);
        assert!(sample.move_dir.length() > 0.03 && sample.move_dir.length() < 0.15);

        // Dragging past rim keeps fixed origin anchored at move_idle.
        let far = [layout.move_idle[0] + r * 2.0, layout.move_idle[1]];
        controls.on_event(event(1, TouchPhase::Move, far), layout, true);
        let (vis_origin, _) = controls.stick_visuals().0.unwrap();
        assert_eq!(vis_origin, layout.move_idle);
        assert!((controls.sample(layout).move_dir.length() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn manual_aim_fire_threshold_and_hysteresis_are_responsive() {
        let layout = TouchLayout::new(1280, 720, 2.0);
        let r = layout.stick_radius();
        let dz = layout.config.deadzone;
        let raw_for_post = |post: f32| dz + post * (1.0 - dz);
        let start = layout.aim_idle;
        let mut controls = TouchControls::default();

        controls.on_event(event(1, TouchPhase::Down, start), layout, true);
        // Below engage threshold (0.24 < 0.28): aims without firing.
        controls.on_event(
            event(
                1,
                TouchPhase::Move,
                [start[0] + r * raw_for_post(0.24), start[1]],
            ),
            layout,
            true,
        );
        let s = controls.sample(layout);
        assert!(s.aim_dir.is_some());
        assert!(!s.fire_held);

        // Above engage threshold (0.32 > 0.28, much lower than old 0.50!): starts firing.
        controls.on_event(
            event(
                1,
                TouchPhase::Move,
                [start[0] + r * raw_for_post(0.32), start[1]],
            ),
            layout,
            true,
        );
        assert!(controls.sample(layout).fire_held);

        // Inside hysteresis band (0.22 between 0.18 and 0.28): stays firing without flicker.
        controls.on_event(
            event(
                1,
                TouchPhase::Move,
                [start[0] + r * raw_for_post(0.22), start[1]],
            ),
            layout,
            true,
        );
        assert!(controls.sample(layout).fire_held);

        // Below release threshold (0.14 < 0.18): releases cleanly.
        controls.on_event(
            event(
                1,
                TouchPhase::Move,
                [start[0] + r * raw_for_post(0.14), start[1]],
            ),
            layout,
            true,
        );
        assert!(!controls.sample(layout).fire_held);
    }

    #[test]
    fn micro_jitter_does_not_perturb_stick_vector() {
        let layout = TouchLayout::new(1280, 720, 2.0);
        let start = layout.move_idle;
        let mut controls = TouchControls::default();
        controls.on_event(event(1, TouchPhase::Down, start), layout, true);
        let target = [start[0] + layout.stick_radius() * 0.4, start[1]];
        controls.on_event(event(1, TouchPhase::Move, target), layout, true);
        let before = controls.sample(layout).move_dir;

        // 0.3 dp wobble (< 0.5 dp threshold) is ignored.
        controls.on_event(
            event(
                1,
                TouchPhase::Move,
                [target[0], target[1] + 0.3 * layout.density],
            ),
            layout,
            true,
        );
        assert_eq!(controls.sample(layout).move_dir, before);
    }

    #[test]
    fn layouts_stay_non_overlapping_and_compact_across_phone_and_tablet_sizes() {
        let sizes = [
            (1136, 640, 2.0),   // 568x320 dp tiny phone
            (1280, 720, 2.0),   // 640x360 dp small 16:9 phone
            (1800, 900, 2.5),   // 720x360 dp 18:9 phone
            (2400, 1080, 3.0),  // 800x360 dp 20:9 phone
            (2516, 1133, 2.75), // ~915x412 dp modern phone
            (1920, 1200, 2.0),  // 960x600 dp compact tablet
            (2880, 1800, 2.5),  // 1152x720 dp tablet
        ];
        for (w, h, density) in sizes {
            for scale in [0.80, 1.00, 1.20] {
                let config = TouchConfig {
                    deadzone: DEFAULT_TOUCH_DEADZONE,
                    stick_mode: TouchStickMode::Dynamic,
                    scale,
                    ..TouchConfig::default()
                };
                let layout = TouchLayout::new_with_config(w, h, density, config);
                let buttons = [
                    layout.dash_button.center(),
                    layout.boost_button.center(),
                    layout.ultra_button.center(),
                ];

                // Dash stays on the right half so the central combat view stays clear.
                assert!(
                    layout.dash_button.x > layout.width * 0.50,
                    "dash drifted to center on {w}x{h}@{density} scale={scale}: dash.x={}, w={}",
                    layout.dash_button.x,
                    layout.width
                );

                // Every action button stays inside screen bounds and below Pause.
                for (i, c) in buttons.iter().enumerate() {
                    let r = layout.button_radius;
                    assert!(
                        c[0] - r >= 0.0
                            && c[0] + r <= layout.width
                            && c[1] - r >= 0.0
                            && c[1] + r <= layout.pause_button.y,
                        "button {i} out of bounds on {w}x{h}@{density} scale={scale}: {c:?}, pause.y={}",
                        layout.pause_button.y
                    );
                }

                // Action buttons never overlap each other (visual or hit circles).
                for i in 0..3 {
                    for j in (i + 1)..3 {
                        let d = distance(buttons[i], buttons[j]);
                        assert!(
                            d > layout.button_radius * 2.0,
                            "buttons {i},{j} overlap visually on {w}x{h}@{density} scale={scale}: {d}"
                        );
                        assert!(
                            d >= layout.button_hit_radius * 2.0,
                            "buttons {i},{j} hit circles overlap on {w}x{h}@{density} scale={scale}: {d} < {}",
                            layout.button_hit_radius * 2.0
                        );
                    }
                    // Action buttons sit outside the idle aim stick ring.
                    let aim_dist = distance(buttons[i], layout.aim_idle);
                    assert!(
                        aim_dist > layout.stick_radius() + layout.button_radius,
                        "button {i} overlaps aim stick on {w}x{h}@{density} scale={scale}"
                    );
                }

                // Visual buttons sit inside their expanded hit areas.
                assert!(layout.pause_hit.contains(layout.pause_button.center()));
                assert!(layout
                    .pause_hit
                    .contains([layout.pause_button.x, layout.pause_button.y]));
                assert!(layout
                    .auto_fire_hit
                    .contains(layout.auto_fire_button.center()));
                assert!(layout
                    .auto_fire_hit
                    .contains([layout.auto_fire_button.x, layout.auto_fire_button.y]));

                // Bezel-edge thumb drops still capture the move & aim sticks.
                let mut controls = TouchControls::default();
                assert_eq!(
                    controls
                        .on_event(
                            event(1, TouchPhase::Down, [2.0 * density, 2.0 * density]),
                            layout,
                            true
                        )
                        .owner,
                    Some(TouchOwner::MoveStick)
                );
                assert_eq!(
                    controls
                        .on_event(
                            event(
                                2,
                                TouchPhase::Down,
                                [layout.width - 2.0 * density, 2.0 * density]
                            ),
                            layout,
                            true
                        )
                        .owner,
                    Some(TouchOwner::AimStick)
                );

                // Near-miss tap just outside Dash's visual rim still triggers Dash.
                let mut btn_controls = TouchControls::default();
                let dash_c = layout.dash_button.center();
                let near_miss = [dash_c[0] - layout.button_radius - 2.0 * density, dash_c[1]];
                assert_eq!(
                    btn_controls
                        .on_event(event(3, TouchPhase::Down, near_miss), layout, true)
                        .owner,
                    Some(TouchOwner::Dash)
                );
            }
        }
    }

    #[test]
    fn left_handed_layout_mirrors_sticks_and_actions_without_overlap() {
        let config = TouchConfig {
            handedness: TouchHandedness::Left,
            ..TouchConfig::default()
        };
        for (w, h, density) in [(1136, 640, 2.0), (1280, 720, 2.0), (2400, 1080, 3.0)] {
            let layout = TouchLayout::new_with_config(w, h, density, config);
            assert!(layout.aim_idle[0] < layout.width * 0.5);
            assert!(layout.move_idle[0] > layout.width * 0.5);
            assert!(layout.dash_button.x + layout.dash_button.w < layout.width * 0.50);
            assert!(layout.boost_button.x + layout.boost_button.w < layout.width * 0.50);
            assert!(layout.ultra_button.x + layout.ultra_button.w < layout.width * 0.50);
            assert!(layout.pause_button.x > layout.width * 0.50);

            let buttons = [
                layout.dash_button.center(),
                layout.boost_button.center(),
                layout.ultra_button.center(),
            ];
            for i in 0..3 {
                assert!(
                    distance(buttons[i], layout.aim_idle)
                        > layout.stick_radius() + layout.button_radius
                );
                for j in (i + 1)..3 {
                    assert!(distance(buttons[i], buttons[j]) >= layout.button_hit_radius * 2.0);
                }
            }

            let mut controls = TouchControls::default();
            assert_eq!(
                controls
                    .on_event(
                        event(
                            1,
                            TouchPhase::Down,
                            [layout.width - 2.0 * density, 2.0 * density]
                        ),
                        layout,
                        true
                    )
                    .owner,
                Some(TouchOwner::MoveStick)
            );
            assert_eq!(
                controls
                    .on_event(
                        event(2, TouchPhase::Down, [2.0 * density, 2.0 * density]),
                        layout,
                        true
                    )
                    .owner,
                Some(TouchOwner::AimStick)
            );
        }
    }

    #[test]
    fn real_cutout_and_gesture_insets_protect_all_controls() {
        let insets = SafeInsets::new(132.0, 24.0, 72.0, 72.0); // 44dp notch left, 24dp right/top/bottom @ 3x
        for hand in [TouchHandedness::Right, TouchHandedness::Left] {
            let config = TouchConfig {
                handedness: hand,
                ..TouchConfig::default()
            };
            let layout = TouchLayout::new_with_config_and_insets(2400, 1080, 3.0, config, insets);
            assert!(layout.safe_left >= 132.0);
            assert!(layout.safe_right >= 72.0);
            assert!(layout.safe_bottom >= 72.0);
            assert!(layout.auto_fire_button.x >= layout.safe_left);
            assert!(
                layout.pause_button.x + layout.pause_button.w
                    <= layout.width - layout.safe_right + 0.01
            );
            assert!(
                layout.pause_button.y + layout.pause_button.h
                    <= layout.height - layout.safe_top + 0.01
            );
            for btn in [layout.dash_button, layout.boost_button, layout.ultra_button] {
                assert!(btn.x >= layout.safe_left - 0.01);
                assert!(btn.x + btn.w <= layout.width - layout.safe_right + 0.01);
                assert!(btn.y >= layout.safe_bottom - 0.01);
            }
        }
    }
}
