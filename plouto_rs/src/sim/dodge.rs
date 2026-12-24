//! Perfect Dodge and Focus.
//!
//! Dashing through a live threat (hostile shot, beam, meteor or an attacking body) is rewarded
//! once per dash: the dash is refunded, the Ultra capacitor gains charge and enemies slow down
//! for a short Focus window. Enemy time slows; the player keeps full speed.

use crate::sim::math::{point_segment_distance_sq, Vec2};
use crate::sim::state::{SimEvent, SimState};

pub const FOCUS_SECONDS: f32 = 0.85;
pub const FOCUS_ENEMY_SCALE: f32 = 0.30;
/// Extra reach beyond the two hit radii that still counts as a close call.
pub const PERFECT_DODGE_MARGIN: f32 = 14.0;
pub const PERFECT_DODGE_ULTRA_CHARGE: f32 = 2.0;
pub const PERFECT_DODGE_SCORE: i32 = 150;

#[derive(Debug, Clone, Default)]
pub struct FocusState {
    /// Set when a dash starts, cleared when that dash earns its reward.
    pub armed: bool,
    pub focus_until: f32,
    pub perfect_dodges: u32,
}

impl FocusState {
    pub fn is_active(&self, now: f32) -> bool {
        now < self.focus_until
    }

    /// Remaining Focus as 0..1, for rendering.
    pub fn strength(&self, now: f32) -> f32 {
        ((self.focus_until - now) / FOCUS_SECONDS).clamp(0.0, 1.0)
    }

    pub fn enemy_time_scale(&self, now: f32) -> f32 {
        if self.is_active(now) {
            FOCUS_ENEMY_SCALE
        } else {
            1.0
        }
    }
}

/// True when something that would really have hurt overlaps the dash path right now.
fn close_call(state: &SimState, from: Vec2, to: Vec2) -> bool {
    let pr = state.player_radius() + PERFECT_DODGE_MARGIN;
    let near = |p: Vec2, r: f32| point_segment_distance_sq(p, from, to) <= (pr + r).powi(2);
    state
        .projectiles
        .iter()
        .any(|p| p.owner == "enemy" && p.damage > 0 && near(p.pos, SimState::projectile_radius_of(&p.projectile_type)))
        || state.enemies.iter().any(|e| {
            !e.is_dead
                && e.hp > 0
                && !e.is_stunned(state.time)
                && (e.ai.charger_dashing || e.ai.lunge_t > 0.0)
                && near(e.pos, e.radius)
        })
        || state
            .boss_meteors
            .iter()
            .any(|m| m.warn_left <= 0.18 && near(m.pos, m.radius))
        || state
            .shock_rings
            .iter()
            .any(|r| !r.hit_done && r.front_touches(to, state.player_radius()))
        || state.lasers.iter().any(|l| {
            l.damage > 0
                && l.owner != "player"
                && l.t + 0.10 >= l.warn
                && point_segment_distance_sq(to, l.start, l.end)
                    <= (pr + l.thickness * 0.5).powi(2)
        })
        || state.thunders.iter().any(|l| {
            l.damage > 0
                && l.t + 0.10 >= l.warn
                && point_segment_distance_sq(to, l.start, l.end)
                    <= (pr + l.thickness * 0.5).powi(2)
        })
}

/// Called once per step after the player moved. Returns true when the reward fired.
pub fn update_perfect_dodge(
    state: &mut SimState,
    from: Vec2,
    events: &mut Vec<SimEvent>,
) -> bool {
    if !state.focus.armed {
        return false;
    }
    if !state.player.is_dashing {
        state.focus.armed = false;
        return false;
    }
    if !close_call(state, from, state.player.pos) {
        return false;
    }
    state.focus.armed = false;
    state.focus.perfect_dodges += 1;
    state.focus.focus_until = state.time + FOCUS_SECONDS + state.meta.focus_bonus_seconds();
    state.player.dash_charges = (state.player.dash_charges + 1).min(state.player.dash_max_charges);
    state.score.score = state.score.score.saturating_add(PERFECT_DODGE_SCORE);
    let pos = state.player.pos;
    let scrap = crate::sim::items::SCRAP_DODGE + state.wave / 10;
    crate::sim::items::pay(state, scrap as f32, pos, events);
    events.push(SimEvent::PerfectDodge { pos });
    events.push(SimEvent::AudioCue("perfect_dodge"));
    events.push(SimEvent::Popup {
        pos: pos + Vec2::new(0.0, -34.0),
        text: "PERFECT DODGE".to_string(),
        color: [150, 245, 255],
        big: true,
    });
    true
}
