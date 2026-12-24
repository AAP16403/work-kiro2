//! The Sentinel's front shield: an arc held ahead of its body that stops the player's direct shots.
//!
//! Only shots that cross the arc from outside are stopped, so a shot that starts behind the shield
//! is never eaten. Blasts, arcs, blades, Nova and Ultra do not use this file and so pass through.
//! The shield swings to where the player was, locks for a beat, then swings again, so a player
//! who keeps moving gets round it. State lives on the enemy and is hashed with it.

use std::f32::consts::{PI, TAU};

use crate::sim::behaviors::cancel_attack_for_interrupt;
use crate::sim::config::enemy_color;
use crate::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use crate::sim::math::{clamp_entity_to_map, Vec2};
use crate::sim::projectile::Projectile;
use crate::sim::squads::wrap_pi;
use crate::sim::state::{SimEvent, SimState};

/// Distance from the Sentinel's centre to the shield.
pub const ARC_RADIUS: f32 = 46.0;
/// Half of the 130 degrees it covers.
pub const ARC_HALF: f32 = 65.0 * PI / 180.0;
/// Swing speed in radians per second (60 degrees); half while planted.
pub const TURN_RATE: f32 = PI / 3.0;
/// The shield locks this long after each swing.
pub const LOCK_S: f32 = 0.6;
/// Shield health as a multiple of the Sentinel's own.
pub const SHIELD_HP_MULT: f32 = 1.5;
pub const STAGGER_S: f32 = 2.0;
pub const REFORM_S: f32 = 6.0;
pub const BASH_WINDUP_S: f32 = 0.6;
pub const BASH_S: f32 = 0.4;
pub const BASH_SPEED: f32 = 330.0;
/// The shield is down this long after a bash.
pub const BASH_OPEN_S: f32 = 1.0;
pub const PLANT_WAVE: i32 = 16;
pub const PLANT_S: f32 = 2.5;
const PLANT_COOLDOWN_S: f32 = 8.0;
const BASH_SHOVE: f32 = 46.0;
const BREAK_PUSH: f32 = 36.0;
const BREAK_PUSH_RANGE: f32 = 130.0;
/// Marks a shield in a projectile's `hit_ids`, apart from the body with the same id.
pub const SHIELD_BIT: u64 = 1 << 63;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bulwark {
    /// Direction the shield faces, as a world angle.
    pub facing: f32,
    goal: f32,
    swinging: bool,
    lock: f32,
    pub hp: i32,
    /// Zero until the first step, and for every enemy without a shield.
    pub max: i32,
    /// Seconds until a broken shield reforms.
    pub down: f32,
    /// Seconds the shield stays lowered after a bash.
    pub open: f32,
    /// Seconds left standing planted to cover a shooter.
    pub plant: f32,
    plant_cd: f32,
    /// 1 on a hit, fading to 0.
    pub flash: f32,
    pub bash_hit: bool,
    last_pos: Vec2,
    moved: Vec2,
    /// Set on allies standing in a shield's shadow.
    pub covered: bool,
}

pub const fn carries_shield(role: EnemyRole) -> bool {
    matches!(role, EnemyRole::Sentinel)
}

pub fn is_up(e: &Enemy) -> bool {
    let b = &e.bulwark;
    carries_shield(e.role) && !e.is_dead && e.hp > 0 && b.hp > 0 && b.down <= 0.0 && b.open <= 0.0
}

pub fn facing_dir(e: &Enemy) -> Vec2 {
    Vec2::new(e.bulwark.facing.cos(), e.bulwark.facing.sin())
}

/// Where the segment `a`->`b` enters the arc from outside, as (fraction of the segment, point).
/// `moved` is how far the carrier travelled during this step.
fn cross(e: &Enemy, a: Vec2, b: Vec2, pad: f32, moved: Vec2) -> Option<(f32, Vec2)> {
    let r = ARC_RADIUS + pad;
    let s = a - (e.pos - moved);
    let d = (b - e.pos) - s;
    let (aa, half_b, c) = (d.dot(d), s.dot(d), s.dot(s) - r * r);
    if c <= 0.0 || aa <= 1e-9 {
        return None;
    }
    let disc = half_b * half_b - aa * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-half_b - disc.sqrt()) / aa;
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let hit = s + d * t;
    (hit.normalized().dot(facing_dir(e)) >= ARC_HALF.cos()).then(|| (t, e.pos + hit))
}

/// Contact between a projectile's path this step and a raised shield: (leg, fraction, point).
pub fn intercept(e: &Enemy, p: &Projectile, pad: f32) -> Option<(usize, f32, Vec2)> {
    if !is_up(e) {
        return None;
    }
    let moved = e.bulwark.moved;
    if let Some((start, bounce)) = p.pre_bounce_segment {
        if let Some((t, at)) = cross(e, start, bounce, pad, moved) {
            return Some((0, t, at));
        }
        let out = p.prev_pos.unwrap_or(bounce);
        return cross(e, out, p.pos, pad, moved).map(|(t, at)| (1, t, at));
    }
    let start = p.prev_pos.unwrap_or(p.pos);
    cross(e, start, p.pos, pad, moved).map(|(t, at)| (0, t, at))
}

/// Piercing shots go through a shield at half damage.
pub fn pierces(p: &Projectile) -> bool {
    p.pierce_left > 0
        || p.pierced_count > 0
        || p.projectile_type == "railgun"
        || p.weapon_name == "singularity_lance"
}

/// First raised shield a straight beam runs into: (enemy index, point).
pub fn beam_block(enemies: &[Enemy], from: Vec2, to: Vec2) -> Option<(usize, Vec2)> {
    enemies
        .iter()
        .enumerate()
        .filter(|(_, e)| is_up(e))
        .filter_map(|(i, e)| cross(e, from, to, 0.0, Vec2::ZERO).map(|(t, at)| (t, i, at)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i, at)| (i, at))
}

/// Takes `amount` off the shield of enemy `idx` at `at`, breaking it when it runs out.
pub fn damage(state: &mut SimState, idx: usize, amount: i32, at: Vec2, events: &mut Vec<SimEvent>) {
    let color = enemy_color("sentinel", state.runtime.colorblind_palette);
    let e = &mut state.enemies[idx];
    e.bulwark.hp = (e.bulwark.hp - amount.max(0)).max(0);
    e.bulwark.flash = 1.0;
    let normal = (at - e.pos).normalized();
    if e.bulwark.hp > 0 {
        events.push(SimEvent::ShieldBlock { pos: at, normal, color });
        events.push(SimEvent::Audio {
            clip: "ricochet",
            volume: 0.5,
            pitch_jitter: 0.08,
            min_gap: 0.05,
        });
        return;
    }
    break_shield(state, idx, events);
}

fn break_shield(state: &mut SimState, idx: usize, events: &mut Vec<SimEvent>) {
    let now = state.time;
    let color = enemy_color("sentinel", state.runtime.colorblind_palette);
    let e = &mut state.enemies[idx];
    e.bulwark.down = REFORM_S;
    e.bulwark.plant = 0.0;
    e.bulwark.open = 0.0;
    e.stun_until = e.stun_until.max(now + STAGGER_S);
    e.vel = Vec2::ZERO;
    e.prev_pos = e.pos;
    cancel_attack_for_interrupt(e, &mut state.lasers, 1.0);
    let (pos, dir, squad, id) = (e.pos, facing_dir(e), e.ai.squad, e.id);
    for other in state.enemies.iter_mut() {
        let away = other.pos - pos;
        let near = away.length_squared() <= BREAK_PUSH_RANGE * BREAK_PUSH_RANGE;
        if other.id != id && !other.is_boss() && other.ai.squad == squad && near {
            let to = other.pos + away.normalized() * BREAK_PUSH;
            other.pos = clamp_entity_to_map(to, state.room_radius, other.radius + 6.0, &state.map_type);
        }
    }
    state.hitstop = state.hitstop.max(0.06);
    state.add_shake(7.0, Some(9.0));
    events.push(SimEvent::ShieldBreak { pos, dir, color });
    events.push(SimEvent::Audio { clip: "explode", volume: 0.6, pitch_jitter: 0.04, min_gap: 0.05 });
    events.push(SimEvent::Popup {
        pos: pos + Vec2::new(0.0, -36.0),
        text: "SHIELD BROKEN".to_string(),
        color,
        big: true,
    });
}

fn swing(b: &mut Bulwark, want: f32, rate: f32, dt: f32) {
    if b.swinging {
        let left = wrap_pi(b.goal - b.facing);
        let step = rate * dt;
        if left.abs() <= step {
            b.facing = b.goal;
            b.swinging = false;
            b.lock = LOCK_S;
        } else {
            b.facing = wrap_pi(b.facing + step * left.signum());
        }
    } else if b.lock > 0.0 {
        b.lock -= dt;
    } else if wrap_pi(want - b.facing).abs() > 0.05 {
        b.goal = want;
        b.swinging = true;
    }
}

/// Runs once a step after movement: raises, turns, plants and reforms shields, marks covered
/// allies and reports whether a bash reached the player this step.
pub fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) -> Option<Vec2> {
    let dt = dt.max(0.0);
    let player = state.player.pos;
    for e in state.enemies.iter_mut() {
        e.bulwark.covered = false;
    }
    if !state.enemies.iter().any(|e| carries_shield(e.role)) {
        return None;
    }
    let mut bash = None;
    let now = state.time;
    for i in 0..state.enemies.len() {
        let e = &state.enemies[i];
        if !carries_shield(e.role) || e.is_dead || e.hp <= 0 {
            continue;
        }
        let to_player = player - e.pos;
        let want = to_player.y.atan2(to_player.x);
        let shooter_near = state.wave >= PLANT_WAVE
            && state.enemies.iter().any(|o| {
                matches!(
                    o.ai.sub_state,
                    EnemySubState::RangedWindup
                        | EnemySubState::SniperWindup
                        | EnemySubState::SpitterWindup
                ) && (o.pos - e.pos).length_squared() <= 220.0 * 220.0
            });
        let e = &mut state.enemies[i];
        let stunned = e.is_stunned(now);
        let bashing = matches!(
            e.ai.sub_state,
            EnemySubState::SentinelBashWindup | EnemySubState::SentinelBashing
        );
        let b = &mut e.bulwark;
        if b.max == 0 {
            b.max = ((e.max_hp as f32 * SHIELD_HP_MULT).round() as i32).max(1);
            b.hp = b.max;
            b.facing = want;
            b.last_pos = e.pos;
        }
        b.moved = e.pos - b.last_pos;
        // A far jump is a placement, not travel.
        if b.moved.length_squared() > 900.0 {
            b.moved = Vec2::ZERO;
        }
        b.last_pos = e.pos;
        b.flash = (b.flash - dt * 5.0).max(0.0);
        b.open = (b.open - dt).max(0.0);
        b.plant = (b.plant - dt).max(0.0);
        b.plant_cd = (b.plant_cd - dt).max(0.0);
        if b.down > 0.0 {
            b.down = (b.down - dt).max(0.0);
            if b.down <= 0.0 {
                b.hp = b.max;
                b.flash = 1.0;
                events.push(SimEvent::AudioCue("shield_up"));
            }
        }
        if stunned || bashing {
            b.swinging = false;
        } else {
            let rate = if b.plant > 0.0 { TURN_RATE * 0.5 } else { TURN_RATE };
            swing(b, want, rate, dt);
        }
        if shooter_near && !stunned && !bashing && b.plant_cd <= 0.0 && b.down <= 0.0 && b.open <= 0.0 {
            b.plant = PLANT_S;
            b.plant_cd = PLANT_COOLDOWN_S;
        }
        if e.ai.sub_state == EnemySubState::SentinelBashing && !e.bulwark.bash_hit && !stunned {
            let reach = ARC_RADIUS + 12.0;
            if to_player.length() <= reach && to_player.normalized().dot(facing_dir(e)) >= 0.25 {
                e.bulwark.bash_hit = true;
                bash = Some(facing_dir(e));
            }
        }
    }
    for i in 0..state.enemies.len() {
        let pos = state.enemies[i].pos;
        if carries_shield(state.enemies[i].role) {
            continue;
        }
        let covered = state
            .enemies
            .iter()
            .any(|s| is_up(s) && cross(s, player, pos, 0.0, Vec2::ZERO).is_some());
        state.enemies[i].bulwark.covered = covered;
    }
    debug_assert!(state.enemies.iter().all(|e| e.bulwark.facing.abs() <= TAU));
    bash
}

/// How far a bash throws the player. Never enough to pin: the Sentinel stops for a second after.
pub fn shove(state: &mut SimState, dir: Vec2, pad: f32) {
    let to = state.player.pos + dir * BASH_SHOVE;
    state.player.pos = clamp_entity_to_map(to, state.room_radius, pad, &state.map_type);
    state.perception_mem.player_knocked_back = true;
}

/// Where a shooter stands behind a shield: `rank` 0 is the Gunner nearest the middle.
pub fn shadow_post(cover: Vec2, anchor: Vec2, depth: f32, seat: usize, same: usize) -> Vec2 {
    let mut away = (cover - anchor).normalized();
    if away.length_squared() < 0.5 {
        away = Vec2::new(1.0, 0.0);
    }
    let side = Vec2::new(-away.y, away.x);
    let spread = (seat as f32 - (same as f32 - 1.0) * 0.5) * 34.0;
    cover + away * depth + side * spread
}
