//! Aims for the player on touch screens while the aiming thumb is busy with a button.
//!
//! Boost, Dash and Ultra sit under the same thumb as the aim stick, so the game takes over the
//! aim while they are in use. Touching the aim stick always wins. This only shapes the recorded
//! input, so replays and saved runs are unaffected.
use crate::input::mapping::AIM_DISTANCE;
use crate::input::touch::TouchSample;
use crate::sim::bulwark;
use crate::sim::config::ULTRA_BEAM_THICKNESS;
use crate::sim::enemy::Enemy;
use crate::sim::math::{point_segment_distance_sq, Vec2};
use crate::sim::state::SimState;

/// Enemies farther than this are left alone.
const RANGE: f32 = 760.0;
/// The aim stays on for this long after the button, while the thumb travels back.
const LINGER_S: f32 = 0.35;
/// A held Ultra fires on release, a step or two after the finger has left.
const ULTRA_LINGER_S: f32 = 0.15;
/// Another enemy must be this much closer before the aim leaves its target.
const SWITCH: f32 = 0.7;
/// Enemies behind a raised shield count as this much farther away.
const SHIELDED: f32 = 1.8;
const TURN_RATE: f32 = 20.0;
const ULTRA_REACH: f32 = 900.0;

/// The buttons that matter to the assist on this step.
#[derive(Debug, Clone, Copy, Default)]
pub struct Buttons {
    pub boost: bool,
    pub dash: bool,
    /// Pressed on this step or still held.
    pub ultra: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    pub dir: Vec2,
    /// World point aimed at.
    pub point: Vec2,
}

#[derive(Debug, Default)]
pub struct AimAssist {
    left: f32,
    ultra_left: f32,
    target: Option<u64>,
    aim: Option<Aim>,
}

fn hittable(e: &Enemy) -> bool {
    !e.is_dead && e.hp > 0 && !e.is_buried()
}

/// Where `e` will be when a shot from `from` arrives.
fn lead(e: &Enemy, from: Vec2, shot_speed: f32) -> Vec2 {
    let flight = ((e.pos - from).length() / shot_speed.max(200.0)).min(0.5);
    e.pos + e.vel * flight
}

/// The enemy worth shooting: the nearest one, preferring the current target and open shots.
fn pick_target(state: &SimState, current: Option<u64>) -> Option<&Enemy> {
    let from = state.player.pos;
    let cost = |e: &Enemy| {
        let mut d = (e.pos - from).length();
        if bulwark::beam_block(&state.enemies, from, e.pos).is_some() {
            d *= SHIELDED;
        }
        if current == Some(e.id) {
            d *= SWITCH;
        }
        d
    };
    state
        .enemies
        .iter()
        .filter(|e| hittable(e) && (e.pos - from).length_squared() <= RANGE * RANGE)
        .map(|e| (cost(e), e))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)))
        .map(|(_, e)| e)
}

/// The line that catches the most: bosses first, then elites, then plain numbers.
fn ultra_line(state: &SimState) -> Option<Vec2> {
    let from = state.player.pos;
    let foes: Vec<(&Enemy, f32)> = state
        .enemies
        .iter()
        .filter(|e| hittable(e) && (e.pos - from).length_squared() <= ULTRA_REACH * ULTRA_REACH)
        .map(|e| (e, SimState::enemy_radius_of(&e.behavior) + ULTRA_BEAM_THICKNESS * 0.5))
        .collect();
    let mut best: Option<(f32, f32, Vec2)> = None;
    for (aimed, _) in &foes {
        let to = aimed.pos - from;
        let dist = to.length();
        if dist < 1.0 {
            continue;
        }
        let end = from + to * (ULTRA_REACH / dist);
        let caught: f32 = foes
            .iter()
            .filter(|(e, r)| point_segment_distance_sq(e.pos, from, end) <= r * r)
            .map(|(e, _)| if e.is_boss() { 12.0 } else if e.is_elite { 2.0 } else { 1.0 })
            .sum();
        if best.is_none_or(|(c, d, _)| caught > c || (caught == c && dist < d)) {
            best = Some((caught, dist, to * (1.0 / dist)));
        }
    }
    best.map(|b| b.2)
}

fn turn(from: Vec2, to: Vec2, max: f32) -> Vec2 {
    let angle = (from.x * to.y - from.y * to.x).atan2(from.dot(to));
    from.rotated_deg(angle.clamp(-max, max).to_degrees())
}

impl AimAssist {
    /// Advances one simulation step. Returns the aim to use, or `None` to leave it to the player.
    pub fn update(
        &mut self,
        state: &SimState,
        touch: &TouchSample,
        buttons: Buttons,
        facing: Vec2,
        dt: f32,
    ) -> Option<Aim> {
        self.left = (self.left - dt).max(0.0);
        self.ultra_left = (self.ultra_left - dt).max(0.0);
        if buttons.boost || buttons.dash || state.player.is_dashing || buttons.ultra {
            self.left = LINGER_S;
        }
        if buttons.ultra {
            self.ultra_left = ULTRA_LINGER_S;
        }
        self.aim = None;
        if touch.aim_dir.is_some() {
            *self = Self::default();
            return None;
        }
        if self.left <= 0.0 {
            self.target = None;
            return None;
        }

        let from = state.player.pos;
        if self.ultra_left > 0.0 {
            // Ultra goes off in an instant, so there is no time to swing round.
            if let Some(dir) = ultra_line(state) {
                self.aim = Some(Aim { dir, point: from + dir * AIM_DISTANCE });
                return self.aim;
            }
        }
        let foe = pick_target(state, self.target)?;
        let spot = lead(foe, from, state.player.current_weapon.projectile_speed);
        self.target = Some(foe.id);
        let to = spot - from;
        let dist = to.length().max(1.0);
        let dir = turn(facing.normalized(), to.normalized(), TURN_RATE * dt).normalized();
        self.aim = Some(Aim { dir, point: from + dir * dist });
        self.aim
    }

    /// The aim used on the last step, while the assist is on.
    pub fn aim(&self) -> Option<Aim> {
        self.aim
    }

    /// The enemy being tracked, for its on-screen marker.
    pub fn target(&self) -> Option<u64> {
        self.aim.and(self.target).filter(|_| self.ultra_left <= 0.0)
    }
}
