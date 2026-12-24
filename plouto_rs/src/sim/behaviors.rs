use std::f32::consts::TAU;

use crate::sim::bulwark;
use crate::sim::burrower;
use crate::sim::conductor;
use crate::sim::harvester;
use crate::sim::splitter;
use crate::sim::tether;
use crate::sim::ai_skill::AiSkill;
use crate::sim::config::{
    MAX_ACTIVE_CONSTRUCTIONS, PLAYER_RADIUS, TANK_PROJ_SPEED, TANK_PROJ_TTL, TANK_RANGE,
};
use crate::sim::director::{attack_category_for_role, AttackDirector, AttackProposal};
use crate::sim::enemy::{swarm_formation_key, Enemy, EnemyAi, EnemyRole, EnemySubState};
use crate::sim::hazards::{
    ArenaCage, BossMeteor, GravityField, LaserBeam, PhalanxSpear, RefractionNode, ShockRing, Trap,
};
use crate::sim::layout::Obstacle;
use crate::sim::locomotion::MoveIntent;
use crate::sim::math::{arena_inside, clamp_entity_to_map, perp, point_segment_distance_sq, Vec2};
use crate::sim::perception::Perception;
use crate::sim::projectile::Projectile;
use crate::sim::rng::SimRng;
use crate::sim::steer::safe_dir;
use crate::sim::tactics::{
    choose_bomber_corner_drop, choose_engineer_tactic_mine_spot, SquadContext, SquadPermutation,
};

pub const TELEGRAPH_OWNER: &str = "telegraph";
pub const TELEGRAPH_COLOR: [u8; 3] = [235, 235, 230];
pub const TELEGRAPH_THICKNESS: f32 = 5.0;

const LUNGE_WINDUP_S: f32 = 0.36;
const PROJECTILE_DODGE_HORIZON_S: f32 = 0.42;
const MAX_DODGE_CANDIDATES: usize = 8;
const MAX_ATTACK_WAIT_SECONDS: f32 = 1.6;
pub const BOMBER_WINDUP_SECONDS: f32 = 0.60;
pub const BOMBER_FUSE_SECONDS: f32 = 1.25;
pub const TANK_WINDUP_SECONDS: f32 = 0.48;
pub const FLYER_WINDUP_SECONDS: f32 = 0.45;
pub const FLYER_DASH_TIMEOUT_SECONDS: f32 = 1.35;
pub const SWARM_SURGE_TELEGRAPH_SECONDS: f32 = 0.48;

/// From this wave Chasers, Flyers, Bombers and Swarmers add a second step to their attack.
pub const VETERAN_WAVE: i32 = 20;
const SECOND_SLASH_S: f32 = 0.24;
const SKIP_DISTANCE: f32 = 100.0;
const SKIP_FUSE_S: f32 = 0.75;
/// Marks a late-wave bomb that bounces once when it bursts.
pub const SKIP_BOMB: &str = "skip";

// Phase Stalker (chaser)
const BLINK_COOLDOWN_S: f32 = 3.4;
const BLINK_OUT_S: f32 = 0.16;
const BLINK_WINDUP_S: f32 = 0.42;
const BLINK_DISTANCE: f32 = 85.0;
const BLINK_MIN_DISTANCE: f32 = 70.0;
const BLINKS_PER_SECOND: usize = 2;
const PHASE_COLOR: [u8; 3] = [190, 120, 255];
// Comet Ram (charger)
const RAM_OVERSHOOT: f32 = 130.0;
const RAM_TRAIL_SPACING: f32 = 38.0;
const RAM_DAZE_S: f32 = 1.0;
// Strafing Run (flyer)
const STRAFE_SPEED_MULT: f32 = 2.6;
const STRAFE_OFFSET: f32 = 70.0;
const STRAFE_DART_GAP_S: f32 = 0.09;
const STRAFE_DART_SPEED: f32 = 150.0;
// Discus (ranged)
const DISCUS_WINDUP_S: f32 = 0.45;
const DISCUS_APEX_PAUSE_S: f32 = 0.45;
// Acid Mortar (spitter)
const MORTAR_WINDUP_S: f32 = 0.45;
const ACID_ARM_S: f32 = 0.75;
const ACID_LIFE_S: f32 = 3.2;
const MAX_ACID_POOLS: usize = 9;
// Quake Guard (tank)
const STOMP_RANGE: f32 = 170.0;
const STOMP_WINDUP_S: f32 = 0.60;
// Fence Builder (engineer)
const FENCE_COOLDOWN_S: f32 = 4.0;
const FENCE_WARN_S: f32 = 0.7;
const FENCE_LIVE_S: f32 = 0.5;
const FENCE_SPAN: f32 = 230.0;
// Carpet Runner (bomber)
const CARPET_GAP_S: f32 = 0.22;
const CARPET_SPACING: f32 = 80.0;
// Sniper follow-up shot
const FOLLOW_UP_AIM_S: f32 = 0.55;
const FOLLOW_UP_STEP_S: f32 = 0.3;
const SNIPER_BEAM_WIDTH: f32 = 11.0;
const SPIT_SPEED: f32 = 200.0;
const SPIT_RANGE: f32 = 500.0;
const QUAKE_COLOR: [u8; 3] = [255, 170, 90];

fn discus_speed(wave: i32) -> f32 {
    if early_wave(wave) {
        190.0
    } else {
        (215.0 + wave as f32 * 1.5).min(270.0)
    }
}

/// Charger lane: through the aimed point and on, stopping at the arena edge.
/// `role_t` records that the lane ends on a wall, which dazes the charger.
fn aim_ram(enemy: &mut Enemy, aim: Vec2, room_radius: f32, map_type: &str) {
    let length = (aim - enemy.pos).length() + RAM_OVERSHOOT;
    let end = ray_clip(
        enemy.pos,
        enemy.ai.charge_dir,
        length,
        enemy.radius + 6.0,
        room_radius,
        map_type,
    );
    enemy.ai.charge_target = end;
    enemy.ai.role_t = if (end - enemy.pos).length() < length - 8.0 {
        1.0
    } else {
        0.0
    };
}

/// Enemy-time ramp from the previous aim-intent snapshot to the new one.
const AIM_INTENT_BLEND_S: f32 = 0.12;
/// Enemy-time ease for the chaser orbit flip (tangential weight to zero, swap, back).
const ORBIT_FLIP_RAMP_S: f32 = 0.20;
/// Enemy-time ease from slowed to full pursuit speed after a chaser lunge.
const POST_LUNGE_EASE_S: f32 = 0.30;
/// Width of the smoothstep window centred on each distance-band edge.
const BAND_BLEND_WIDTH: f32 = 40.0;

/// Hermite smoothstep on `[0, 1]` (input is clamped).
fn smooth01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rises from 0 to 1 across a `BAND_BLEND_WIDTH` window centred on `edge` as `x` increases.
fn band_rise(x: f32, edge: f32) -> f32 {
    smooth01((x - (edge - BAND_BLEND_WIDTH * 0.5)) / BAND_BLEND_WIDTH)
}

/// Aim-intent value currently in use: eases from `aim_intent_prev` to `last_seen_intent`.
fn aim_intent_shown(ai: &EnemyAi) -> Vec2 {
    if ai.aim_intent_blend_t <= 0.0 {
        return ai.last_seen_intent;
    }
    let s = smooth01(1.0 - ai.aim_intent_blend_t / AIM_INTENT_BLEND_S);
    ai.aim_intent_prev + (ai.last_seen_intent - ai.aim_intent_prev) * s
}

#[derive(Debug, Clone)]
pub struct SwarmBrain {
    pub mode: String, // "encircle", "surge", "regroup"
    pub mode_t: f32,
    pub focus: Vec2,
    pub ring_r: f32,
    pub flank_sign: f32,
    pub orbit_phase: f32,
    pub last_t: f32,
    pub subgroup_modes: [SwarmMode; 3],
    pub subgroup_timers: [f32; 3],
    pub subgroup_flank_signs: [f32; 3],
    pub subgroup_orbit_phases: [f32; 3],
    pub subgroup_targets: [Vec2; 3],
    subgroup_directions: [Vec2; 3],
    /// A pack is on its second dive.
    pub rebound: [bool; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwarmMode {
    Encircle,
    SurgeTelegraph,
    Surge,
    Regroup,
}

impl SwarmMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Encircle => "encircle",
            Self::SurgeTelegraph => "surge_telegraph",
            Self::Surge => "surge",
            Self::Regroup => "regroup",
        }
    }
}

impl SwarmBrain {
    pub fn new(now: f32, rng: &mut SimRng) -> Self {
        let orbit_phase = rng.range_f32(0.0, TAU);
        let flank_sign = if rng.f32() < 0.5 { 1.0 } else { -1.0 };
        Self {
            mode: "encircle".to_string(),
            mode_t: 1.8,
            focus: Vec2::ZERO,
            ring_r: 120.0,
            flank_sign,
            orbit_phase,
            last_t: now,
            subgroup_modes: [SwarmMode::Encircle; 3],
            subgroup_timers: [1.8, 2.35, 2.9],
            subgroup_flank_signs: [flank_sign, -flank_sign, flank_sign],
            subgroup_orbit_phases: [
                orbit_phase,
                orbit_phase + TAU / 3.0,
                orbit_phase + 2.0 * TAU / 3.0,
            ],
            subgroup_targets: [Vec2::ZERO; 3],
            subgroup_directions: [Vec2::new(1.0, 0.0); 3],
            rebound: [false; 3],
        }
    }

    pub fn surge_target(&self, enemy: &Enemy, room_radius: f32, map_type: &str) -> Vec2 {
        let (group, lane) = swarm_formation_key(enemy);
        let slot = (lane % 5) as f32 - 2.0;
        let spread = [9.0, 15.0, 22.0][group];
        let raw =
            self.subgroup_targets[group] + self.subgroup_directions[group].perp() * slot * spread;
        clamp_entity_to_map(raw, room_radius, enemy.radius + 4.0, map_type)
    }
}

pub struct BehaviorContext<'a> {
    pub player_pos: Vec2,
    pub player_vel: Vec2,
    pub dt: f32,
    /// Accumulated enemy-time clock, already scaled by Time Slow.
    pub enemy_time: f32,
    pub wave: i32,
    pub room_radius: f32,
    pub map_type: &'a str,
    pub next_id: &'a mut u64,
    pub rng: &'a mut SimRng,
    pub enemy_snaps: &'a [(u64, Vec2, Vec2, bool)], // (id, pos, vel, is_swarm)
    pub swarm_snaps: &'a [(u64, Vec2, Vec2, usize)], // (id, pos, vel, stable subgroup)
    pub spawn_snaps: &'a [(u64, Vec2, f32)],        // (id, position, radius)
    pub live_non_boss_count: usize,
    pub non_boss_spawn_cap: usize,
    pub obstacles: &'a [Obstacle],
    pub projectiles: &'a mut Vec<Projectile>,
    pub traps: &'a mut Vec<Trap>,
    pub lasers: &'a mut Vec<LaserBeam>,
    pub arena_cages: &'a mut Vec<ArenaCage>,
    pub boss_meteors: &'a mut Vec<BossMeteor>,
    pub shock_rings: &'a mut Vec<ShockRing>,
    pub phalanx_spears: &'a mut Vec<PhalanxSpear>,
    pub refraction_nodes: &'a mut Vec<RefractionNode>,
    pub gravity_fields: &'a mut Vec<GravityField>,
    pub swarm_brain: &'a mut Option<SwarmBrain>,
    pub queued_spawns: &'a mut Vec<Enemy>,
}

pub fn sustained_cd_scale(enemy: &Enemy) -> f32 {
    let m = enemy.ai.attack_mult.clamp(0.6, 1.6);
    1.0 + (m - 1.0) * 0.5
}

/// Legacy linear lead direction retained for `bosses.rs` until Task 3.
pub fn lead_dir(
    shooter_pos: Vec2,
    target_pos: Vec2,
    target_vel: Vec2,
    proj_speed: f32,
    mult: f32,
) -> Vec2 {
    let d = (target_pos - shooter_pos).length();
    let t = (d / proj_speed.max(1.0)) * mult;
    let aim_pos = target_pos + target_vel * t;
    safe_dir(aim_pos - shooter_pos, Vec2::new(1.0, 0.0))
}

/// Exact quadratic projectile intercept predictor with reaction delay, skill-scaled lead,
/// arena clamping, and aim jitter.
#[allow(clippy::too_many_arguments)]
pub fn predict_target(
    shooter_pos: Vec2,
    proj_speed: f32,
    enemy: &mut Enemy,
    perception: &Perception,
    skill: &AiSkill,
    dt: f32,
    room_radius: f32,
    map_type: &str,
    rng: &mut SimRng,
    jitter_scale: f32,
) -> Vec2 {
    enemy.ai.retarget_left = (enemy.ai.retarget_left - dt.max(0.0)).max(0.0);
    if enemy.ai.retarget_left <= 0.0 {
        // The new snapshot ramps in from whatever intent is currently shown (no ramp on the first).
        enemy.ai.aim_intent_prev = aim_intent_shown(&enemy.ai);
        enemy.ai.aim_intent_blend_t = if enemy.ai.aim_intent_ready {
            AIM_INTENT_BLEND_S
        } else {
            0.0
        };
        enemy.ai.aim_intent_ready = true;
        enemy.ai.last_seen_intent = perception.smoothed_vel * 0.72 + perception.intent_vel * 0.28;
        enemy.ai.retarget_left = skill.reaction_s;
    }
    let v = aim_intent_shown(&enemy.ai);
    enemy.ai.aim_intent_blend_t = (enemy.ai.aim_intent_blend_t - dt.max(0.0)).max(0.0);

    let d = perception.player_pos - shooter_pos;
    let s = proj_speed.max(1.0);

    let a = v.length_squared() - s * s;
    let b = 2.0 * d.dot(v);
    let c = d.length_squared();

    let mut t_hit = d.length() / s;
    if a.abs() < 1e-4 {
        if b < -1e-4 {
            t_hit = -c / b;
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let sqrt_disc = disc.sqrt();
            let t1 = (-b - sqrt_disc) / (2.0 * a);
            let t2 = (-b + sqrt_disc) / (2.0 * a);
            let best = match (t1 > 0.0, t2 > 0.0) {
                (true, true) => Some(t1.min(t2)),
                (true, false) => Some(t1),
                (false, true) => Some(t2),
                (false, false) => None,
            };
            if let Some(t) = best {
                t_hit = t;
            }
        }
    }
    t_hit = t_hit.clamp(0.0, 1.5);

    let raw_aim = perception.player_pos + v * (t_hit * skill.lead_quality);
    // Keep the predicted point finite; fall back to the player's position otherwise.
    let raw_aim = if raw_aim.x.is_finite() && raw_aim.y.is_finite() {
        raw_aim
    } else {
        perception.player_pos
    };
    let mut target = clamp_entity_to_map(raw_aim, room_radius, 8.0, map_type);

    if skill.aim_jitter_deg > 0.0 && jitter_scale > 0.0 {
        let offset = target - shooter_pos;
        if offset.length_squared() > 1e-6 {
            let max_jit = skill.aim_jitter_deg * jitter_scale;
            let deg = rng.range_f32(-max_jit, max_jit);
            target = clamp_entity_to_map(
                shooter_pos + offset.rotated_deg(deg),
                room_radius,
                8.0,
                map_type,
            );
        }
    }

    target
}

/// Inverse-square separation from other enemies within `radius`.
pub fn separation_inv_sq(
    pos: Vec2,
    self_id: u64,
    snaps: &[(u64, Vec2, Vec2, bool)],
    radius: f32,
    weight: f32,
) -> Vec2 {
    let mut acc = Vec2::ZERO;
    let mut count = 0usize;
    for &(oid, opos, _, _) in snaps {
        if oid == self_id {
            continue;
        }
        let dvec = pos - opos;
        let d = dvec.length();
        if d <= 1e-6 || d > radius {
            continue;
        }
        acc += dvec / (d * d);
        count += 1;
    }
    if count == 0 {
        return Vec2::ZERO;
    }
    acc.normalized() * weight
}

#[inline]
fn projectile_threat_key(p: &Projectile) -> u64 {
    let vx = p.vel.x.to_bits() as u64;
    let vy = p.vel.y.to_bits() as u64;
    let dmg = (p.damage as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut h =
        vx.wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ vy.wrapping_mul(0x94d0_49bb_1331_11eb) ^ dmg;
    h ^= h >> 30;
    h.max(1)
}

/// Evade player projectiles whose projected path comes close within the reaction window.
/// Enforces per-threat `dodge_reaction_s`, `dodge_chance`, and arena-edge safety.
#[allow(clippy::too_many_arguments)]
pub fn dodge_player_projectiles(
    enemy: &mut Enemy,
    projectiles: &[Projectile],
    danger_radius: f32,
    max_count: usize,
    lateral: bool,
    dt: f32,
    skill: &AiSkill,
    room_radius: f32,
    map_type: &str,
    rng: &mut SimRng,
) -> Vec2 {
    if enemy.ai.dodge_active_left > 0.0 {
        return enemy.ai.dodge_direction;
    }
    if enemy.ai.dodge_cooldown_left > 0.0 {
        return Vec2::ZERO;
    }
    let reaction_radius = (enemy.radius + danger_radius * 0.28)
        .max(18.0)
        .min(danger_radius * 0.75);
    let reaction_radius_sq = reaction_radius * reaction_radius;
    let fallback_side = det_sign(enemy, false);
    let threat_limit = max_count.min(MAX_DODGE_CANDIDATES);
    if threat_limit == 0 {
        return Vec2::ZERO;
    }

    let mut raw_candidates = [(0_u64, 0.0_f32, Vec2::ZERO); MAX_DODGE_CANDIDATES];
    let mut raw_count = 0usize;

    for p in projectiles {
        if p.owner != "player" {
            continue;
        }
        let projectile_speed_sq = p.vel.length_squared();
        if projectile_speed_sq <= 1e-6 {
            continue;
        }
        let relative_pos = enemy.pos - p.pos;
        let relative_vel = enemy.vel - p.vel;
        let relative_speed_sq = relative_vel.length_squared();
        if relative_speed_sq <= 1e-6 {
            continue;
        }
        let closest_t = -relative_pos.dot(relative_vel) / relative_speed_sq;
        if closest_t <= 0.0 || closest_t > PROJECTILE_DODGE_HORIZON_S {
            continue;
        }
        let closest_offset = relative_pos + relative_vel * closest_t;
        let miss_sq = closest_offset.length_squared();
        if miss_sq >= reaction_radius_sq {
            continue;
        }
        let vnorm = p.vel.normalized();
        let side_axis = perp(vnorm);
        let miss_side = closest_offset.dot(side_axis);
        let side = if miss_side.abs() > 1e-4 {
            if miss_side > 0.0 {
                1.0
            } else {
                -1.0
            }
        } else {
            fallback_side
        };
        let proximity = (1.0 - miss_sq.sqrt() / reaction_radius).clamp(0.0, 1.0);
        let urgency = (1.0 - closest_t / PROJECTILE_DODGE_HORIZON_S).clamp(0.0, 1.0);
        let threat_score = proximity * proximity * (0.55 + 0.45 * urgency);
        let escape = if lateral {
            side_axis * side
        } else {
            safe_dir(closest_offset, side_axis * fallback_side)
        };
        let key = projectile_threat_key(p);

        let insert_at = raw_candidates[..raw_count]
            .iter()
            .position(|(_, score, _)| threat_score > *score)
            .unwrap_or(raw_count);
        if insert_at >= threat_limit {
            continue;
        }
        let new_count = (raw_count + 1).min(threat_limit);
        for idx in (insert_at..new_count.saturating_sub(1)).rev() {
            raw_candidates[idx + 1] = raw_candidates[idx];
        }
        raw_candidates[insert_at] = (key, threat_score, escape);
        raw_count = new_count;
    }

    // Prune stale threat_seen slots not present this tick.
    for slot in &mut enemy.ai.threat_seen {
        if slot.0 != 0
            && !raw_candidates[..raw_count]
                .iter()
                .any(|&(k, _, _)| k == slot.0)
        {
            *slot = (0, 0.0);
        }
    }

    if raw_count == 0 {
        return Vec2::ZERO;
    }

    // Advance seen_time for active threats and filter to threats that passed dodge_reaction_s.
    let mut threats = [(0.0_f32, Vec2::ZERO); MAX_DODGE_CANDIDATES];
    let mut threat_count = 0usize;
    let step_dt = dt.max(1.0 / 120.0);
    for &(key, score, escape) in &raw_candidates[..raw_count] {
        let seen_t = if let Some(slot) = enemy.ai.threat_seen.iter_mut().find(|s| s.0 == key) {
            slot.1 += step_dt;
            slot.1
        } else {
            let target_slot =
                if let Some(empty) = enemy.ai.threat_seen.iter_mut().find(|s| s.0 == 0) {
                    empty
                } else {
                    // Fixed-size array fallback: overwrite oldest/smallest seen_time.
                    let mut min_idx = 0;
                    for i in 1..enemy.ai.threat_seen.len() {
                        if enemy.ai.threat_seen[i].1 < enemy.ai.threat_seen[min_idx].1 {
                            min_idx = i;
                        }
                    }
                    &mut enemy.ai.threat_seen[min_idx]
                };
            *target_slot = (key, step_dt);
            step_dt
        };

        if seen_t >= skill.dodge_reaction_s {
            threats[threat_count] = (score, escape);
            threat_count += 1;
        }
    }

    if threat_count == 0 {
        return Vec2::ZERO;
    }

    // Skill-gated dodge probability roll with brief backoff on miss so we don't re-roll 60x/s.
    if rng.f32() >= skill.dodge_chance {
        enemy.ai.dodge_cooldown_left = 0.25;
        return Vec2::ZERO;
    }

    let steer = threats[..threat_count]
        .iter()
        .fold(Vec2::ZERO, |sum, (score, escape)| sum + *escape * *score);
    let mut direction = if steer.length_squared() <= 1e-8 {
        threats[0].1
    } else {
        steer.normalized()
    };

    // Arena-edge safety check: if dodging across an outer wall or Donut pit, flip once.
    let edge_pad = enemy.radius + 8.0;
    let is_edge_safe = |pt: Vec2| {
        (clamp_entity_to_map(pt, room_radius, edge_pad, map_type) - pt).length_squared() <= 0.25
    };
    let probe = enemy.pos + direction * 36.0;
    if !is_edge_safe(probe) {
        let flipped = -direction;
        let flip_probe = enemy.pos + flipped * 36.0;
        if is_edge_safe(flip_probe) {
            direction = flipped;
        }
    }

    if direction.length_squared() > 1e-8 {
        let cooldown = match enemy.role {
            EnemyRole::Chaser => 0.58,
            EnemyRole::Flyer => 0.52,
            EnemyRole::Ranged => 0.72,
            EnemyRole::Spitter => 0.76,
            EnemyRole::Sniper => 0.92,
            EnemyRole::Tank => 1.15,
            _ => 0.82,
        };
        enemy.ai.dodge_direction = direction;
        enemy.ai.dodge_active_left = 0.16;
        enemy.ai.dodge_cooldown_left = cooldown;
    }
    direction
}

pub fn add_windup_telegraph(
    lasers: &mut Vec<LaserBeam>,
    next_id: &mut u64,
    start: Vec2,
    end: Vec2,
    duration: f32,
) -> u64 {
    let id = *next_id;
    *next_id += 1;
    let beam = LaserBeam::new(
        start,
        end,
        0,
        TELEGRAPH_THICKNESS,
        0.0,
        duration.max(0.01),
        TELEGRAPH_COLOR,
        TELEGRAPH_OWNER,
    )
    .with_id(id);
    lasers.push(beam);
    id
}

pub fn set_windup_telegraph(
    lasers: &mut [LaserBeam],
    beam_id: Option<u64>,
    start: Vec2,
    end: Vec2,
) {
    let Some(id) = beam_id else {
        return;
    };
    if let Some(beam) = lasers
        .iter_mut()
        .find(|b| b.id == id && b.owner == TELEGRAPH_OWNER)
    {
        beam.start = start;
        beam.end = end;
    }
}

fn refresh_windup_telegraph(
    lasers: &mut Vec<LaserBeam>,
    next_id: &mut u64,
    beam_id: &mut Option<u64>,
    start: Vec2,
    end: Vec2,
    remaining: f32,
) {
    let exists = beam_id.is_some_and(|id| {
        lasers
            .iter()
            .any(|beam| beam.id == id && beam.owner == TELEGRAPH_OWNER)
    });
    if exists {
        set_windup_telegraph(lasers, *beam_id, start, end);
    } else {
        *beam_id = Some(add_windup_telegraph(
            lasers,
            next_id,
            start,
            end,
            remaining.max(0.06),
        ));
    }
}

pub fn remove_telegraph(lasers: &mut Vec<LaserBeam>, beam_id: Option<u64>) {
    if let Some(id) = beam_id {
        lasers.retain(|b| b.id != id);
    }
}

/// Cancel a committed enemy action when a stun or boss phase transition makes
/// its target/cue stale. Launched projectiles and deployed floor hazards remain
/// committed; the next attack waits through an explicit recovery interval.
pub fn cancel_attack_for_interrupt(
    enemy: &mut Enemy,
    lasers: &mut Vec<LaserBeam>,
    recovery_seconds: f32,
) {
    remove_telegraph(lasers, enemy.ai.telegraph_beam_id);
    lasers.retain(|b| {
        !(b.owner == "enemy"
            && b.source == enemy.behavior
            && (enemy.behavior == "boss_laser" || b.warn <= 0.0))
    });
    enemy.ai.telegraph_beam_id = None;
    enemy.ai.director_granted = false;
    enemy.ai.sub_state = EnemySubState::None;
    enemy.ai.state_timer = None;
    enemy.ai.sub_timer = 0.0;
    enemy.ai.forward_lock_t = 0.0;
    enemy.ai.lunge_t = 0.0;
    enemy.ai.lunge_windup = 0.0;
    enemy.ai.charger_dashing = false;
    enemy.ai.burst_left = 0;
    enemy.ai.burst_gap = 0.0;
    enemy.ai.brace_t = None;
    enemy.ai.push_t = 0.0;
    enemy.ai.burst_shots_left = 0;
    enemy.ai.charge_brake_t = 0.0;
    enemy.ai.engineer_bolt_mode = false;
    enemy.ai.encore = 0;
    enemy.ai.shield_channel_left = 0.0;
    enemy.ai.summon_target_count = 0;
    if !enemy.is_boss() {
        // Drops a pending blink or follow-up; bosses keep their own use of these timers.
        enemy.ai.role_t = 0.0;
    }
    enemy.vel = Vec2::ZERO;
    enemy.attack_cd = enemy.attack_cd.max(recovery_seconds.max(0.0));
}

pub fn append_trap_capped(traps: &mut Vec<Trap>, trap: Trap) -> bool {
    if traps.len() >= MAX_ACTIVE_CONSTRUCTIONS {
        return false;
    }
    traps.push(trap);
    true
}

/// The wave-1-to-3 versions of the role extras are smaller and weaker.
fn early_wave(wave: i32) -> bool {
    wave <= 3
}

/// Places a floor hazard made by a regular enemy. It leaves room in the shared trap cap for
/// mines and, more of it while a boss is alive, for boss hazards.
fn push_role_trap(ctx: &mut BehaviorContext<'_>, trap: Trap) -> bool {
    let boss_alive = ctx.enemy_snaps.len() > ctx.live_non_boss_count;
    let reserve = if boss_alive { 6 } else { 2 };
    if ctx.traps.len() >= MAX_ACTIVE_CONSTRUCTIONS - reserve {
        return false;
    }
    if trap.kind == "acid_pool" && acid_pools(ctx.traps) >= MAX_ACID_POOLS {
        return false;
    }
    append_trap_capped(ctx.traps, trap)
}

fn acid_pools(traps: &[Trap]) -> usize {
    traps.iter().filter(|t| t.kind == "acid_pool").count()
}

fn acid_pool(pos: Vec2, radius: f32, source: &str) -> Trap {
    Trap::new(
        pos,
        radius,
        5,
        ACID_ARM_S + ACID_LIFE_S,
        ACID_ARM_S,
        "acid_pool",
    )
    .with_source(source)
}

/// Furthest point along `dir`, up to `length`, that an entity of size `pad` can reach in a
/// straight line without crossing the arena edge.
fn ray_clip(
    start: Vec2,
    dir: Vec2,
    length: f32,
    pad: f32,
    room_radius: f32,
    map_type: &str,
) -> Vec2 {
    let mut reached = start;
    let mut travelled = 0.0;
    while travelled < length {
        travelled = (travelled + 8.0_f32).min(length);
        let next = start + dir * travelled;
        if (clamp_entity_to_map(next, room_radius, pad, map_type) - next).length_squared() > 1.0 {
            break;
        }
        reached = next;
    }
    reached
}

/// Spot beside or behind the player (relative to their movement) for a phasing chaser.
/// `None` when the arena leaves no spot at a fair distance.
fn blink_spot(enemy: &Enemy, ctx: &BehaviorContext<'_>) -> Option<Vec2> {
    let toward = safe_dir(ctx.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
    let heading = if ctx.player_vel.length_squared() > 400.0 {
        ctx.player_vel.normalized()
    } else {
        toward
    };
    let side = perp(heading) * det_sign(enemy, true);
    let back = -heading;
    let mut options = [side, -side, back, (back + side).normalized()];
    if enemy.ai.role_n == 2 {
        options = [back, side, -side, (back - side).normalized()];
    }
    options.iter().find_map(|&option| {
        let spot = clamp_entity_to_map(
            ctx.player_pos + option * BLINK_DISTANCE,
            ctx.room_radius,
            enemy.radius + 6.0,
            ctx.map_type,
        );
        let fair = (spot - ctx.player_pos).length() >= BLINK_MIN_DISTANCE
            && !ctx
                .obstacles
                .iter()
                .any(|ob| (ob.pos - spot).length() < ob.radius + enemy.radius);
        fair.then_some(spot)
    })
}

/// Short-lived warning stroke that needs no owner to expire.
fn flash_line(lasers: &mut Vec<LaserBeam>, next_id: &mut u64, a: Vec2, b: Vec2, secs: f32, color: [u8; 3]) {
    let id = add_windup_telegraph(lasers, next_id, a, b, secs);
    if let Some(beam) = lasers.iter_mut().find(|beam| beam.id == id) {
        beam.color = color;
    }
}

/// Closest pair of live mines a fence can span, in stable trap order.
fn fence_pair(traps: &[Trap]) -> Option<(Vec2, Vec2)> {
    let live: Vec<Vec2> = traps
        .iter()
        .filter(|t| t.kind == "mine" && t.ttl > FENCE_WARN_S + FENCE_LIVE_S)
        .map(|t| t.pos)
        .collect();
    let mut best: Option<(f32, Vec2, Vec2)> = None;
    for (i, &a) in live.iter().enumerate() {
        for &b in &live[i + 1..] {
            let d = (a - b).length();
            if d <= FENCE_SPAN && best.is_none_or(|(len, _, _)| d < len) {
                best = Some((d, a, b));
            }
        }
    }
    best.map(|(_, a, b)| (a, b))
}

fn det_sign(enemy: &Enemy, mix_seed: bool) -> f32 {
    let val = if mix_seed {
        ((enemy.seed * 1000.0) as i64) + enemy.spawn_index
    } else {
        enemy.spawn_index
    };
    if val.rem_euclid(2) != 0 {
        1.0
    } else {
        -1.0
    }
}

pub fn steer_clear_of_obstacles(enemy: &Enemy, direction: Vec2, obstacles: &[Obstacle]) -> Vec2 {
    if direction.length_squared() <= 1e-6 {
        return Vec2::ZERO;
    }
    let desired = safe_dir(direction, Vec2::new(1.0, 0.0));
    if obstacles.is_empty() {
        return desired;
    }

    let lateral_axis = perp(desired);
    let look_ahead = (enemy.radius + 54.0).clamp(46.0, 82.0);
    let mut left_pressure = 0.0;
    let mut right_pressure = 0.0;
    for obstacle in obstacles {
        let offset = obstacle.pos - enemy.pos;
        let along = offset.dot(desired);
        let reach = look_ahead + obstacle.radius;
        if along < -enemy.radius * 0.25 || along > reach {
            continue;
        }
        let lateral = offset.dot(lateral_axis);
        let clearance = obstacle.radius + enemy.radius + 14.0;
        if lateral.abs() >= clearance {
            continue;
        }
        let urgency = (1.0 - along.max(0.0) / reach).clamp(0.0, 1.0)
            * (1.0 - lateral.abs() / clearance).clamp(0.0, 1.0);
        if lateral >= 0.0 {
            left_pressure += urgency;
        } else {
            right_pressure += urgency;
        }
    }

    let pressure = left_pressure + right_pressure;
    if pressure <= 0.01 {
        return desired;
    }
    let side = if (left_pressure - right_pressure).abs() < 0.02 {
        det_sign(enemy, false)
    } else if left_pressure < right_pressure {
        1.0
    } else {
        -1.0
    };
    safe_dir(
        desired + lateral_axis * side * (0.62 + pressure.min(1.0) * 0.42),
        desired,
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
/// Where a skipping bomb hops to when it first bursts.
pub(crate) fn skip_bomb(from: &Projectile, room_radius: f32, map_type: &str) -> Projectile {
    let ahead = from.pos + safe_dir(from.vel, Vec2::new(1.0, 0.0)) * SKIP_DISTANCE;
    let to = clamp_entity_to_map(ahead, room_radius, 8.0, map_type);
    Projectile::new(from.pos, (to - from.pos) / SKIP_FUSE_S, from.damage, SKIP_FUSE_S, "enemy", "bomb")
        .with_source(&from.source)
}

pub(crate) fn make_proposal(
    enemy_idx: usize,
    enemy: &Enemy,
    weight: u8,
    attack_range: f32,
    dist_to_player: f32,
    perception: &Perception,
    squad: &SquadContext,
) -> AttackProposal {
    AttackProposal {
        enemy_idx,
        enemy_id: enemy.id,
        spawn_index: enemy.spawn_index,
        role: enemy.role,
        category: attack_category_for_role(enemy.role),
        weight,
        range_ok: dist_to_player <= attack_range,
        on_screen: perception
            .on_screen_rect
            .contains(enemy.pos, enemy.radius + 16.0),
        sniper_visible: enemy.role == EnemyRole::Sniper
            && perception.on_screen_rect.contains(enemy.pos, 180.0),
        denied_t: enemy.ai.attack_denied_t,
        attack_range,
        dist_to_player,
        tactic_bonus: squad.director_priority_bonus(enemy.role)
            // Guns like to fire from behind a shield.
            + if enemy.bulwark.covered && attack_category_for_role(enemy.role) == crate::sim::director::AttackCategory::Ranged {
                1.0
            } else {
                0.0
            },
    }
}

/// No attack starts in the middle of a dash; harder settings also wait out every i-frame.
#[inline]
pub(crate) fn can_propose_attack(skill: &AiSkill, perception: &Perception) -> bool {
    !perception.is_dashing && (!skill.respects_iframes || perception.invulnerable_left <= 0.0)
}

/// Aim-awareness sidestep trigger for Ranged and Sniper: when the player keeps their
/// crosshair within 12° for >= 0.35s, flip strafe side and initiate a relocation sidestep.
fn update_aimed_at_sidestep(enemy: &mut Enemy, perception: &Perception, dt: f32) {
    let from_player = enemy.pos - perception.player_pos;
    let d = from_player.length();
    if d > 1e-3 && d < 520.0 {
        let dir_from = from_player / d;
        let aim = safe_dir(perception.aim_dir, Vec2::ZERO);
        if aim.length_squared() > 0.5 && aim.dot(dir_from) >= 12.0_f32.to_radians().cos() {
            enemy.ai.aimed_at_t += dt;
            if enemy.ai.aimed_at_t >= 0.35 {
                let cur = *enemy.ai.strafe_sign.get_or_insert(det_sign(enemy, false));
                enemy.ai.strafe_sign = Some(-cur);
                enemy.ai.relocate_t = enemy.ai.relocate_t.max(0.65);
                enemy.ai.aimed_at_t = 0.0;
            }
            return;
        }
    }
    enemy.ai.aimed_at_t = (enemy.ai.aimed_at_t - dt * 1.5).max(0.0);
}

/// Dedicated backline escort movement for `mender` elites so healers shadow allies
/// from behind the frontline instead of rushing face-first into the player.
fn update_mender_escort(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
) -> Option<MoveIntent> {
    if !(enemy.is_elite && enemy.elite_affix == "mender") || enemy.ai.lone_mender {
        return None;
    }
    // Only override suicide/frontline hulls or any mender that gets pulled too close (<185u).
    let d_player = (perception.player_pos - enemy.pos).length();
    let is_frontline_hull = matches!(
        enemy.role,
        EnemyRole::Chaser | EnemyRole::Charger | EnemyRole::Flyer | EnemyRole::Swarm
    );
    if !is_frontline_hull && d_player >= 185.0 {
        return None;
    }
    // Find nearest living non-self ally to shadow from behind.
    let anchor_ally = ctx
        .enemy_snaps
        .iter()
        .filter(|&&(oid, _, _, _)| oid != enemy.id)
        .min_by(|a, b| {
            (a.1 - enemy.pos)
                .length_squared()
                .total_cmp(&(b.1 - enemy.pos).length_squared())
        })
        .map(|&(_, opos, _, _)| opos)?;

    let away_from_player = safe_dir(anchor_ally - perception.player_pos, Vec2::new(1.0, 0.0));
    let safe_post = clamp_entity_to_map(
        anchor_ally + away_from_player * 92.0,
        ctx.room_radius,
        enemy.radius + 8.0,
        ctx.map_type,
    );
    let dodge = dodge_player_projectiles(
        enemy,
        ctx.projectiles,
        95.0,
        4,
        true,
        ctx.dt,
        skill,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
    );
    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.0);
    let to_post = safe_dir(safe_post - enemy.pos, away_from_player);
    let retreat = if d_player < 190.0 {
        safe_dir(enemy.pos - perception.player_pos, away_from_player) * 1.15
    } else {
        Vec2::ZERO
    };
    let steer = steer_clear_of_obstacles(
        enemy,
        (to_post * 0.95 + retreat + sep * 0.6 + dodge * 1.4).normalized(),
        ctx.obstacles,
    );
    if dodge.length_squared() > 1e-6 {
        Some(MoveIntent::evade(steer, 1.05))
    } else {
        Some(MoveIntent::role(steer, 0.95, Some(safe_post)))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_regular_behavior(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    enemy.ai.dodge_active_left = (enemy.ai.dodge_active_left - ctx.dt).max(0.0);
    enemy.ai.dodge_cooldown_left = (enemy.ai.dodge_cooldown_left - ctx.dt).max(0.0);
    enemy.ai.elite_action_cd = (enemy.ai.elite_action_cd - ctx.dt).max(0.0);

    // Shielded elite channeling Aegis Recharge holds position visibly.
    if enemy.is_elite && enemy.elite_affix == "shielded" && enemy.ai.shield_channel_left > 0.0 {
        return MoveIntent::hold();
    }

    // Mender backline escort keeps healer elites behind teammates instead of rushing forward.
    if let Some(escort_intent) = update_mender_escort(enemy, ctx, perception, skill) {
        return escort_intent;
    }

    let mut intent = match enemy.role {
        EnemyRole::Chaser => {
            update_chase(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Ranged => {
            update_ranged(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Swarm => update_swarm(enemy, ctx, perception, skill, squad, director),
        EnemyRole::Charger => {
            update_charger(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Tank => update_tank(enemy_idx, enemy, ctx, perception, skill, squad, director),
        EnemyRole::Spitter => {
            update_spitter(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Flyer => update_flyer(enemy_idx, enemy, ctx, perception, skill, squad, director),
        EnemyRole::Sniper => {
            update_sniper(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Engineer => {
            update_engineer(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Bomber => {
            update_bomber(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::EggSac => {
            update_egg_sac(enemy, ctx);
            MoveIntent::hold()
        }
        EnemyRole::Boss => MoveIntent::hold(),
        EnemyRole::Sentinel => {
            update_sentinel(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Splitter => {
            splitter::update_splitter(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Shard => splitter::update_shard(enemy, ctx, perception),
        EnemyRole::Harvester => {
            harvester::update_harvester(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Conductor => {
            conductor::update_conductor(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Burrower => {
            burrower::update_burrower(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
        EnemyRole::Tether => {
            tether::update_tether(enemy_idx, enemy, ctx, perception, skill, squad, director)
        }
    };

    // Active elite behavior modifiers (outside committed attacks & holds):
    if enemy.is_elite
        && !matches!(
            intent.kind,
            crate::sim::locomotion::IntentKind::Hold
                | crate::sim::locomotion::IntentKind::Committed
        )
    {
        // Swift Slipstream Step: lateral micro-burst when aimed at or dodging.
        if enemy.elite_affix == "swift" && enemy.ai.elite_action_cd <= 0.0 {
            let from_p = enemy.pos - perception.player_pos;
            let d = from_p.length();
            let aimed_at = d > 1e-3
                && d < 320.0
                && safe_dir(perception.aim_dir, Vec2::ZERO).dot(from_p / d)
                    >= 14.0_f32.to_radians().cos();
            if aimed_at || enemy.ai.dodge_active_left > 0.0 {
                let side = perp(safe_dir(from_p, Vec2::new(1.0, 0.0))) * det_sign(enemy, true);
                let probe = enemy.pos + side * 46.0;
                let clamped =
                    clamp_entity_to_map(probe, ctx.room_radius, enemy.radius + 8.0, ctx.map_type);
                let slip_dir = if (clamped - probe).length_squared() <= 4.0 {
                    side
                } else {
                    -side
                };
                enemy.ai.dodge_direction = slip_dir;
                enemy.ai.dodge_active_left = 0.18;
                enemy.ai.elite_action_cd = 3.2;
                intent = MoveIntent::evade(slip_dir, 2.1);
            }
        }
        // Volatile <40% HP Unstable Overcharge surge.
        if enemy.elite_affix == "volatile"
            && (enemy.hp as f32) <= (enemy.max_hp.max(1) as f32) * 0.40
        {
            intent.speed_mult *= 1.15;
        }
    }

    intent
}

/// Same-tick commit pass for proposals granted by `AttackDirector::resolve`.
/// Eliminates 1-tick commit latency while preserving vector-order independence.
#[allow(clippy::too_many_arguments)]
pub fn commit_granted_attacks(
    enemies: &mut [Enemy],
    intents: &mut [Option<MoveIntent>],
    lasers: &mut Vec<LaserBeam>,
    next_id: &mut u64,
    rng: &mut SimRng,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    wave: i32,
    room_radius: f32,
    map_type: &str,
) {
    // Chasers that phased in the last second; keeps a pack from blinking all at once.
    let mut recent_blinks = enemies
        .iter()
        .filter(|e| e.role == EnemyRole::Chaser && e.ai.role_cd > BLINK_COOLDOWN_S - 1.0)
        .count();
    for (idx, enemy) in enemies.iter_mut().enumerate() {
        if !enemy.ai.director_granted {
            continue;
        }
        enemy.ai.director_granted = false;
        if enemy.is_dead || enemy.hp <= 0 {
            continue;
        }

        let dir = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
        match enemy.role {
            EnemyRole::Sniper => {
                // role_n 1 = the sidestep is done and this is the quick second shot.
                let follow_up = enemy.ai.role_n == 1;
                let aim_time = if follow_up {
                    FOLLOW_UP_AIM_S
                } else {
                    crate::sim::config::SNIPER_AIM_SECONDS
                };
                let mut aim_pt = predict_target(
                    enemy.pos,
                    2000.0,
                    enemy,
                    perception,
                    skill,
                    0.0,
                    room_radius,
                    map_type,
                    rng,
                    0.35,
                );
                // Flush & Execute: bias lock onto the forced escape side right after Bomber/Charger flush.
                if squad.has(SquadPermutation::FlushAndExecute) && squad.flush_window_active {
                    aim_pt = clamp_entity_to_map(
                        aim_pt + squad.flush_escape_dir * 38.0,
                        room_radius,
                        10.0,
                        map_type,
                    );
                }
                enemy.ai.sniper_aim = aim_pt;
                enemy.ai.role_n = if follow_up { 2 } else { 0 };
                enemy.ai.sub_state = EnemySubState::SniperWindup;
                enemy.ai.sub_timer = aim_time;
                let aim_dir = safe_dir(enemy.ai.sniper_aim - enemy.pos, dir);
                let end = enemy.pos + aim_dir * (room_radius * 2.2);
                let beam_id = add_windup_telegraph(lasers, next_id, enemy.pos, end, aim_time);
                enemy.ai.telegraph_beam_id = Some(beam_id);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Chaser => {
                let d = (perception.player_pos - enemy.pos).length();
                let third = enemy.ai.role_n == 2;
                let blink = !third
                    && d >= 90.0
                    && enemy.ai.role_cd <= 0.0
                    && recent_blinks < BLINKS_PER_SECOND;
                if !blink && !third {
                    enemy.ai.lunge_cd = Some(0.25);
                    continue;
                }
                let aim_pt = predict_target(
                    enemy.pos,
                    (enemy.speed * 1.7).max(120.0),
                    enemy,
                    perception,
                    skill,
                    0.0,
                    room_radius,
                    map_type,
                    rng,
                    0.25,
                );
                let lunge_dir = safe_dir(aim_pt - enemy.pos, dir);
                let planned_t = 0.28 + rng.range_f32(0.0, 0.1);
                enemy.ai.sub_timer = planned_t;
                enemy.ai.lunge_cd = Some(1.4 + rng.range_f32(0.0, 0.6));
                enemy.ai.lunge_dir = lunge_dir;
                enemy.ai.role_n = (enemy.ai.role_n + 1) % 3;
                if blink {
                    recent_blinks += 1;
                    enemy.ai.role_cd = BLINK_COOLDOWN_S;
                    enemy.ai.role_t = 1.0;
                    enemy.ai.lunge_windup = BLINK_OUT_S + BLINK_WINDUP_S;
                    // Collapsing cross where it phases out.
                    for arm in [Vec2::new(14.0, 14.0), Vec2::new(14.0, -14.0)] {
                        flash_line(
                            lasers,
                            next_id,
                            enemy.pos - arm,
                            enemy.pos + arm,
                            BLINK_OUT_S,
                            PHASE_COLOR,
                        );
                    }
                } else {
                    enemy.ai.lunge_windup = LUNGE_WINDUP_S;
                    let reach = enemy.speed * 1.7 * planned_t;
                    let bid = add_windup_telegraph(
                        lasers,
                        next_id,
                        enemy.pos,
                        enemy.pos + lunge_dir * reach,
                        LUNGE_WINDUP_S,
                    );
                    enemy.ai.telegraph_beam_id = Some(bid);
                }
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Charger => {
                const WINDUP_TIME: f32 = 0.5;
                let raw_aim = predict_target(
                    enemy.pos,
                    (enemy.speed * 3.0).max(120.0),
                    enemy,
                    perception,
                    skill,
                    0.0,
                    room_radius,
                    map_type,
                    rng,
                    0.25,
                );
                let aim = clamp_entity_to_map(raw_aim, room_radius, enemy.radius + 6.0, map_type);
                enemy.ai.sub_state = EnemySubState::ChargerWindup;
                enemy.ai.state_timer = Some(WINDUP_TIME);
                enemy.ai.charge_dir = safe_dir(aim - enemy.pos, dir);
                aim_ram(enemy, aim, room_radius, map_type);
                let bid = add_windup_telegraph(
                    lasers,
                    next_id,
                    enemy.pos,
                    enemy.ai.charge_target,
                    WINDUP_TIME,
                );
                enemy.ai.telegraph_beam_id = Some(bid);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Flyer => {
                let orbit_sign = *enemy.ai.orbit_sign.get_or_insert(det_sign(enemy, true));
                // ScissorsDive: pass on the side the player is escaping to.
                let escape = squad.player_escape_dir.dot(perp(dir));
                let preferred = if squad.has(SquadPermutation::ScissorsDive) && escape != 0.0 {
                    escape.signum()
                } else {
                    orbit_sign
                };
                enemy.ai.encore = 0;
                start_strafe(enemy, lasers, next_id, perception.player_pos, preferred, wave, room_radius, map_type);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Bomber => {
                let d = (perception.player_pos - enemy.pos).length();
                let base_pred = predict_target(
                    enemy.pos,
                    (d / BOMBER_FUSE_SECONDS).max(120.0),
                    enemy,
                    perception,
                    skill,
                    0.0,
                    room_radius,
                    map_type,
                    rng,
                    0.0,
                );
                enemy.ai.move_target = choose_bomber_corner_drop(
                    base_pred,
                    perception,
                    squad,
                    BOMBER_FUSE_SECONDS,
                    room_radius,
                    map_type,
                    enemy.seed,
                );
                enemy.ai.sub_state = EnemySubState::BomberWindup;
                enemy.ai.sub_timer = BOMBER_WINDUP_SECONDS;
                refresh_windup_telegraph(
                    lasers,
                    next_id,
                    &mut enemy.ai.telegraph_beam_id,
                    enemy.pos,
                    enemy.ai.move_target,
                    BOMBER_WINDUP_SECONDS,
                );
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Engineer => {
                if enemy.ai.role_n == 1 {
                    enemy.ai.sub_state = EnemySubState::EngineerWindup;
                    enemy.ai.sub_timer = 0.25;
                    enemy.ai.windup_span = 0.25;
                } else if enemy.ai.engineer_bolt_mode {
                    let aim_pt = predict_target(
                        enemy.pos,
                        225.0,
                        enemy,
                        perception,
                        skill,
                        0.0,
                        room_radius,
                        map_type,
                        rng,
                        0.5,
                    );
                    let aim = safe_dir(aim_pt - enemy.pos, dir);
                    enemy.ai.sniper_aim = enemy.pos + aim * 360.0;
                    enemy.ai.sub_state = EnemySubState::EngineerWindup;
                    enemy.ai.sub_timer = 0.38;
                    enemy.ai.windup_span = 0.38;
                    refresh_windup_telegraph(
                        lasers,
                        next_id,
                        &mut enemy.ai.telegraph_beam_id,
                        enemy.pos,
                        enemy.ai.sniper_aim,
                        0.38,
                    );
                } else {
                    enemy.ai.move_target =
                        clamp_entity_to_map(enemy.ai.move_target, room_radius, 34.0, map_type);
                    enemy.ai.sub_state = EnemySubState::EngineerWindup;
                    enemy.ai.sub_timer = 0.54;
                    enemy.ai.windup_span = 0.54;
                }
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Ranged => {
                let proj_speed = discus_speed(wave);
                let aim_pt = predict_target(
                    enemy.pos,
                    proj_speed,
                    enemy,
                    perception,
                    skill,
                    0.0,
                    room_radius,
                    map_type,
                    rng,
                    0.75,
                );
                let aim = safe_dir(aim_pt - enemy.pos, dir);
                // The disc turns a little past the player so it crosses them both ways.
                let reach = ((aim_pt - enemy.pos).length() + 90.0).clamp(150.0, 340.0);
                enemy.ai.sniper_aim =
                    ray_clip(enemy.pos, aim, reach, 8.0, room_radius, map_type);
                enemy.ai.sub_state = EnemySubState::RangedWindup;
                enemy.ai.sub_timer = DISCUS_WINDUP_S;
                enemy.ai.windup_span = DISCUS_WINDUP_S;
                refresh_windup_telegraph(
                    lasers,
                    next_id,
                    &mut enemy.ai.telegraph_beam_id,
                    enemy.pos,
                    enemy.ai.sniper_aim,
                    DISCUS_WINDUP_S,
                );
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Spitter => {
                // volley_mode 0 = acid mortar, 1 = the aimed shot between lobs.
                if enemy.ai.volley_mode == 0 {
                    let heading_to = perception.player_pos + perception.smoothed_vel;
                    enemy.ai.sniper_aim =
                        clamp_entity_to_map(heading_to, room_radius, 20.0, map_type);
                    enemy.ai.sub_timer = MORTAR_WINDUP_S;
                } else {
                    let aim_pt = predict_target(
                        enemy.pos,
                        SPIT_SPEED,
                        enemy,
                        perception,
                        skill,
                        0.0,
                        room_radius,
                        map_type,
                        rng,
                        0.65,
                    );
                    let aim = safe_dir(aim_pt - enemy.pos, dir);
                    enemy.ai.sniper_aim = enemy.pos + aim * SPIT_RANGE;
                    enemy.ai.sub_timer = 0.38;
                }
                enemy.ai.sub_state = EnemySubState::SpitterWindup;
                enemy.ai.windup_span = enemy.ai.sub_timer;
                refresh_windup_telegraph(
                    lasers,
                    next_id,
                    &mut enemy.ai.telegraph_beam_id,
                    enemy.pos,
                    enemy.ai.sniper_aim,
                    enemy.ai.sub_timer,
                );
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Tank => {
                if (perception.player_pos - enemy.pos).length() <= STOMP_RANGE {
                    enemy.ai.role_n = 1;
                    enemy.ai.sub_state = EnemySubState::TankWindup;
                    enemy.ai.sub_timer = STOMP_WINDUP_S;
                    enemy.ai.windup_span = STOMP_WINDUP_S;
                    // Octagon around the feet: the stomp is coming.
                    let reach = enemy.radius + 34.0;
                    for i in 0..8 {
                        let a = Vec2::new(reach, 0.0).rotated_deg(i as f32 * 45.0);
                        let b = Vec2::new(reach, 0.0).rotated_deg((i + 1) as f32 * 45.0);
                        flash_line(
                            lasers,
                            next_id,
                            enemy.pos + a,
                            enemy.pos + b,
                            STOMP_WINDUP_S,
                            QUAKE_COLOR,
                        );
                    }
                    if let Some(slot) = intents.get_mut(idx) {
                        *slot = Some(MoveIntent::hold());
                    }
                    continue;
                }
                enemy.ai.role_n = 0;
                let aim_pt = predict_target(
                    enemy.pos,
                    TANK_PROJ_SPEED,
                    enemy,
                    perception,
                    skill,
                    0.0,
                    room_radius,
                    map_type,
                    rng,
                    0.45,
                );
                let fallback_aim = safe_dir(aim_pt - enemy.pos, dir);
                let aim = if enemy.ai.turret_dir.length_squared() > 0.25 {
                    safe_dir(
                        enemy.ai.turret_dir * 0.55 + fallback_aim * 0.45,
                        fallback_aim,
                    )
                } else {
                    fallback_aim
                };
                enemy.ai.turret_dir = aim;
                enemy.ai.sniper_aim = enemy.pos + aim * TANK_RANGE;
                enemy.ai.burst_shots_left =
                    if enemy.ai.push_t > 0.0 || squad.has(SquadPermutation::PhalanxScreen) {
                        2
                    } else {
                        1
                    };
                enemy.ai.sub_state = EnemySubState::TankWindup;
                enemy.ai.sub_timer = TANK_WINDUP_SECONDS;
                enemy.ai.windup_span = TANK_WINDUP_SECONDS;
                refresh_windup_telegraph(
                    lasers,
                    next_id,
                    &mut enemy.ai.telegraph_beam_id,
                    enemy.pos,
                    enemy.ai.sniper_aim,
                    TANK_WINDUP_SECONDS,
                );
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Swarm | EnemyRole::EggSac | EnemyRole::Boss | EnemyRole::Shard => {}
            EnemyRole::Tether => {
                let aim = perception.player_pos + perception.smoothed_vel * 0.3;
                tether::commit(enemy, lasers, next_id, aim);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Burrower => {
                burrower::commit(enemy);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Harvester => {
                let aim = perception.player_pos + perception.smoothed_vel * 0.3;
                harvester::commit(enemy, lasers, next_id, aim);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Conductor => {
                conductor::commit(enemy);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Splitter => {
                splitter::commit_slam(enemy);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
            EnemyRole::Sentinel => {
                // The shield locks onto the rush line, so a sidestep gets round it.
                enemy.bulwark.facing = dir.y.atan2(dir.x);
                enemy.ai.lunge_dir = dir;
                enemy.ai.sub_state = EnemySubState::SentinelBashWindup;
                enemy.ai.sub_timer = bulwark::BASH_WINDUP_S;
                enemy.ai.windup_span = bulwark::BASH_WINDUP_S;
                let reach = bulwark::BASH_SPEED * bulwark::BASH_S + bulwark::ARC_RADIUS;
                let end = ray_clip(enemy.pos, dir, reach, 8.0, room_radius, map_type);
                let bid = add_windup_telegraph(
                    lasers,
                    next_id,
                    enemy.pos,
                    end,
                    bulwark::BASH_WINDUP_S,
                );
                enemy.ai.telegraph_beam_id = Some(bid);
                if let Some(slot) = intents.get_mut(idx) {
                    *slot = Some(MoveIntent::hold());
                }
            }
        }
    }
}

/// Lays out a Flyer's pass beside the player and warns along it.
#[allow(clippy::too_many_arguments)]
fn start_strafe(
    enemy: &mut Enemy,
    lasers: &mut Vec<LaserBeam>,
    next_id: &mut u64,
    player: Vec2,
    preferred: f32,
    wave: i32,
    room_radius: f32,
    map_type: &str,
) {
    let dir = safe_dir(player - enemy.pos, Vec2::new(1.0, 0.0));
        let d = (player - enemy.pos).length();
        let lean = (STRAFE_OFFSET / d.max(1.0)).min(0.9).asin();
        let along = d * lean.cos();
        let run = |sign: f32| {
            let run_dir = dir.rotated_rad(lean * sign);
            let end = ray_clip(
                enemy.pos,
                run_dir,
                along + 150.0,
                enemy.radius + 6.0,
                room_radius,
                map_type,
            );
            (sign, run_dir, end)
        };
        let mut pass = run(preferred);
        let other = run(-preferred);
        if (pass.2 - enemy.pos).length() < along + 60.0
            && (other.2 - enemy.pos).length() > (pass.2 - enemy.pos).length()
        {
            pass = other;
        }
        let (sign, run_dir, end) = pass;
        enemy.ai.charge_dir = run_dir;
        // Darts go sideways, back toward the player's side of the line.
        enemy.ai.lunge_dir = perp(run_dir) * -sign;
        enemy.ai.sub_state = EnemySubState::FlyerWindup;
        enemy.ai.state_timer = Some(FLYER_WINDUP_SECONDS);
        enemy.ai.dash_target = end;
        let darts: u8 = if early_wave(wave) { 4 } else { 6 };
        enemy.ai.role_n = darts;
        // Centre the dart string on the closest approach.
        let lead = f32::from(darts - 1) * 0.5 * STRAFE_DART_GAP_S;
        let speed = (enemy.speed * STRAFE_SPEED_MULT).max(1.0);
        enemy.ai.role_t = (along / speed - lead).max(0.0);
        let bid = add_windup_telegraph(
            lasers,
            next_id,
            enemy.pos,
            end,
            FLYER_WINDUP_SECONDS,
        );
        enemy.ai.telegraph_beam_id = Some(bid);
}

#[allow(clippy::too_many_arguments)]
fn update_sniper(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    const COMFORT_NEAR: f32 = 240.0;
    const COMFORT_FAR: f32 = 385.0;
    const SNIPER_FIRE_RANGE: f32 = 460.0;
    const MAX_RANGE_MULT: f32 = 2.2;
    let lock_time = crate::sim::config::SNIPER_LOCK_SECONDS;
    let recover_time = crate::sim::config::SNIPER_RECOVER_SECONDS;

    if matches!(
        enemy.ai.sub_state,
        EnemySubState::None | EnemySubState::SniperRecover
    ) {
        update_aimed_at_sidestep(enemy, perception, ctx.dt);
    }

    let to_player = perception.player_pos - enemy.pos;
    let distance = to_player.length();
    let dir = safe_dir(to_player, Vec2::new(1.0, 0.0));
    let sign = *enemy.ai.strafe_sign.get_or_insert(det_sign(enemy, false));
    let separation = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 52.0, 1.0);
    let dodge = if matches!(
        enemy.ai.sub_state,
        EnemySubState::None | EnemySubState::SniperRecover
    ) {
        dodge_player_projectiles(
            enemy,
            ctx.projectiles,
            110.0,
            5,
            true,
            ctx.dt,
            skill,
            ctx.room_radius,
            ctx.map_type,
            ctx.rng,
        )
    } else {
        Vec2::ZERO
    };

    match enemy.ai.sub_state {
        EnemySubState::None => {
            enemy.ai.relocate_t = (enemy.ai.relocate_t - ctx.dt).max(0.0);
            // Distance bands blend across their edges (smoothstep over BAND_BLEND_WIDTH)
            // instead of switching hard: far (approach), near (retreat), and mid (strafe).
            let far_w = band_rise(distance, COMFORT_FAR);
            let near_w = 1.0 - band_rise(distance, COMFORT_NEAR);
            let mid_w = (1.0 - far_w - near_w).max(0.0);
            let dodging = dodge.length_squared() > 1e-6;
            let (steer, speed_mult) = if dodging {
                let radial = dir * (0.45 * (far_w - near_w));
                (radial + separation * 0.5 + dodge * 1.4, 0.95)
            } else {
                let lat = if enemy.ai.relocate_t > 0.0 { 1.15 } else { 1.0 };
                let mid_speed = if enemy.ai.relocate_t > 0.0 {
                    0.92
                } else {
                    0.72
                };
                (
                    dir * (0.9 * far_w - 0.95 * near_w)
                        + perp(dir) * (sign * lat * mid_w)
                        + separation * (0.6 * far_w + 0.8 * near_w + 0.75 * mid_w),
                    0.9 * far_w + 0.95 * near_w + mid_speed * mid_w,
                )
            };
            let move_dir = steer_clear_of_obstacles(enemy, steer, ctx.obstacles);

            enemy.attack_cd -= ctx.dt;
            let on_screen_inset = perception.on_screen_rect.contains(enemy.pos, -20.0);
            let forced_ready = enemy.ai.attack_denied_t >= MAX_ATTACK_WAIT_SECONDS;
            if enemy.attack_cd <= 0.0
                && distance < SNIPER_FIRE_RANGE
                && distance > 90.0
                && can_propose_attack(skill, perception)
            {
                if on_screen_inset || forced_ready {
                    director.propose(make_proposal(
                        enemy_idx,
                        enemy,
                        2,
                        SNIPER_FIRE_RANGE,
                        distance,
                        perception,
                        squad,
                    ));
                } else {
                    enemy.ai.attack_denied_t += ctx.dt.max(0.0);
                }
            }

            if dodge.length_squared() > 1e-6 {
                MoveIntent::evade(move_dir, speed_mult)
            } else {
                MoveIntent::role(move_dir, speed_mult, None)
            }
        }
        EnemySubState::SniperWindup => {
            enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
            if enemy.ai.sub_timer > lock_time && !perception.is_dashing {
                enemy.ai.sniper_aim = predict_target(
                    enemy.pos,
                    2000.0,
                    enemy,
                    perception,
                    skill,
                    ctx.dt,
                    ctx.room_radius,
                    ctx.map_type,
                    ctx.rng,
                    0.0,
                );
            }
            let aim_dir = safe_dir(enemy.ai.sniper_aim - enemy.pos, dir);
            let end = enemy.pos + aim_dir * (ctx.room_radius * MAX_RANGE_MULT);
            refresh_windup_telegraph(
                ctx.lasers,
                ctx.next_id,
                &mut enemy.ai.telegraph_beam_id,
                enemy.pos,
                end,
                enemy.ai.sub_timer,
            );
            if enemy.ai.sub_timer <= lock_time {
                if let Some(id) = enemy.ai.telegraph_beam_id {
                    if let Some(beam) = ctx
                        .lasers
                        .iter_mut()
                        .find(|b| b.id == id && b.owner == TELEGRAPH_OWNER)
                    {
                        beam.color = [255, 112, 165];
                    }
                }
            }

            if enemy.ai.sub_timer <= 0.0 {
                remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
                enemy.ai.telegraph_beam_id = None;
                let damage = 12 + ctx.wave / 3;
                ctx.lasers.push(LaserBeam::new(
                    enemy.pos,
                    end,
                    damage,
                    SNIPER_BEAM_WIDTH,
                    0.12,
                    0.0,
                    [255, 92, 170],
                    "enemy",
                ));
                enemy.attack_cd = (2.55 + ctx.rng.range_f32(0.25, 0.7)) / sustained_cd_scale(enemy);
                enemy.ai.sub_state = EnemySubState::SniperRecover;
                enemy.ai.strafe_sign = Some(-sign);
                // Same reach the beam's hit test uses: a miss earns one quick second shot.
                let hit_r = SNIPER_BEAM_WIDTH * 0.55 + PLAYER_RADIUS * 0.35;
                let missed = point_segment_distance_sq(perception.player_pos, enemy.pos, end)
                    > hit_r * hit_r;
                if enemy.ai.role_n == 0 && missed && !early_wave(ctx.wave) {
                    enemy.ai.role_n = 1;
                    enemy.ai.sub_timer = FOLLOW_UP_STEP_S;
                } else {
                    enemy.ai.role_n = 0;
                    enemy.ai.sub_timer = recover_time;
                }
            }
            MoveIntent::hold()
        }
        EnemySubState::SniperRecover => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.role_n == 1 {
                // Sidestep, then ask the director for the second shot; give up after a second.
                if enemy.ai.sub_timer > 0.0 {
                    let mut side = perp(dir) * sign;
                    let probe = enemy.pos + side * 70.0;
                    let pad = enemy.radius + 6.0;
                    if clamp_entity_to_map(probe, ctx.room_radius, pad, ctx.map_type) != probe {
                        side = -side;
                    }
                    return MoveIntent::committed(side, 2.4);
                }
                if enemy.ai.sub_timer > -1.0 && distance < SNIPER_FIRE_RANGE * 1.2 {
                    if can_propose_attack(skill, perception) {
                        director.propose(make_proposal(
                            enemy_idx,
                            enemy,
                            2,
                            SNIPER_FIRE_RANGE * 1.2,
                            distance,
                            perception,
                            squad,
                        ));
                    }
                    return MoveIntent::hold();
                }
                enemy.ai.role_n = 0;
                enemy.ai.sub_timer = 0.0;
            }
            let retreat = if distance < COMFORT_NEAR {
                -dir * 0.45
            } else {
                Vec2::ZERO
            };
            let lateral = if dodge.length_squared() > 1e-6 {
                dodge * 1.4
            } else {
                perp(dir) * sign * 0.78
            };
            let move_dir = steer_clear_of_obstacles(
                enemy,
                lateral + retreat + separation * 0.65,
                ctx.obstacles,
            );
            if enemy.ai.sub_timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::None;
            }
            if dodge.length_squared() > 1e-6 {
                MoveIntent::evade(move_dir, 0.78)
            } else {
                MoveIntent::role(move_dir, 0.78, None)
            }
        }
        _ => {
            enemy.ai.sub_state = EnemySubState::None;
            MoveIntent::hold()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_chase(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    if enemy.ai.lunge_cd.is_none() {
        enemy.ai.lunge_cd = Some(ctx.rng.range_f32(0.4, 1.2));
        // Spawn-order stagger so a pack does not phase together.
        enemy.ai.role_cd = 0.6 + enemy.spawn_index.rem_euclid(4) as f32 * 0.45;
    }
    enemy.ai.role_cd = (enemy.ai.role_cd - ctx.dt).max(0.0);
    let det_o = det_sign(enemy, true);
    let mut orbit_sign = *enemy.ai.orbit_sign.get_or_insert(det_o);

    let dist_to_player = (perception.player_pos - enemy.pos).length();
    enemy.ai.relocate_t = (enemy.ai.relocate_t - ctx.dt).max(0.0);
    if enemy.ai.lunge_windup <= 0.0
        && enemy.ai.lunge_t <= 0.0
        && enemy.ai.relocate_t <= 0.0
        && dist_to_player < 240.0
        && dist_to_player > 1e-3
    {
        let from_player = (enemy.pos - perception.player_pos) / dist_to_player;
        let aim_norm = safe_dir(perception.aim_dir, Vec2::ZERO);
        if aim_norm.length_squared() > 0.5
            && aim_norm.dot(from_player) >= 18.0_f32.to_radians().cos()
        {
            // The sign swap is deferred: the tangential weight eases to zero first (see below).
            enemy.ai.orbit_flip_pending = true;
            enemy.ai.relocate_t = 0.65;
        }
    }
    // Orbit flip ramp (enemy time): ease the tangential weight to zero, swap the sign at zero,
    // then ease it back in with the new sign. Runs every tick so a pending flip always completes.
    if enemy.ai.orbit_flip_pending {
        enemy.ai.orbit_gain = (enemy.ai.orbit_gain - ctx.dt.max(0.0) / ORBIT_FLIP_RAMP_S).max(0.0);
        if enemy.ai.orbit_gain <= 0.0 {
            orbit_sign = -orbit_sign;
            enemy.ai.orbit_sign = Some(orbit_sign);
            enemy.ai.orbit_flip_pending = false;
        }
    } else {
        enemy.ai.orbit_gain = (enemy.ai.orbit_gain + ctx.dt.max(0.0) / ORBIT_FLIP_RAMP_S).min(1.0);
    }
    let predicted = predict_target(
        enemy.pos,
        enemy.speed.max(90.0),
        enemy,
        perception,
        skill,
        ctx.dt,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
        0.0,
    );
    let dir_to = safe_dir(predicted - enemy.pos, Vec2::new(1.0, 0.0));
    let orbit = perp(dir_to) * (orbit_sign * enemy.ai.orbit_gain);
    let dodge = if enemy.ai.lunge_windup <= 0.0 && enemy.ai.lunge_t <= 0.0 {
        dodge_player_projectiles(
            enemy,
            ctx.projectiles,
            70.0,
            4,
            true,
            ctx.dt,
            skill,
            ctx.room_radius,
            ctx.map_type,
            ctx.rng,
        )
    } else {
        Vec2::ZERO
    };
    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.1);

    let pressure = if dist_to_player < 160.0 {
        (160.0 - dist_to_player) / 160.0
    } else {
        0.0
    };

    let lcd = enemy.ai.lunge_cd.unwrap_or(0.0) - ctx.dt;
    enemy.ai.lunge_cd = Some(lcd);
    let was_lunging = enemy.ai.lunge_t > 0.0;
    enemy.ai.lunge_t = (enemy.ai.lunge_t - ctx.dt).max(0.0);
    if was_lunging && enemy.ai.lunge_t <= 0.0 {
        // The lunge just expired: pursuit eases back up to full speed instead of snapping.
        enemy.ai.post_lunge_t = POST_LUNGE_EASE_S;
        if ctx.wave >= VETERAN_WAVE && enemy.ai.encore == 0 {
            // A second, shorter slash along a fresh line, with its own warning.
            enemy.ai.encore = 1;
            enemy.ai.role_t = 0.0;
            enemy.ai.lunge_windup = LUNGE_WINDUP_S;
            enemy.ai.sub_timer = SECOND_SLASH_S;
            enemy.ai.lunge_dir = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
            enemy.ai.heading = enemy.ai.lunge_dir;
            let reach = enemy.speed * 1.7 * SECOND_SLASH_S;
            enemy.ai.telegraph_beam_id = Some(add_windup_telegraph(
                ctx.lasers,
                ctx.next_id,
                enemy.pos,
                enemy.pos + enemy.ai.lunge_dir * reach,
                LUNGE_WINDUP_S,
            ));
        } else {
            enemy.ai.encore = 0;
        }
    }
    enemy.ai.post_lunge_t = (enemy.ai.post_lunge_t - ctx.dt.max(0.0)).max(0.0);

    if enemy.ai.lunge_windup > 0.0 {
        enemy.ai.lunge_windup = (enemy.ai.lunge_windup - ctx.dt).max(0.0);
        if enemy.ai.role_t > 0.0 {
            if enemy.ai.lunge_windup > BLINK_WINDUP_S {
                return MoveIntent::hold();
            }
            // Phase in, then give the full windup from the new side.
            enemy.ai.role_t = 0.0;
            enemy.ai.lunge_windup = BLINK_WINDUP_S;
            let from = enemy.pos;
            if let Some(spot) = blink_spot(enemy, ctx) {
                enemy.pos = spot;
                enemy.prev_pos = spot;
                enemy.vel = Vec2::ZERO;
                flash_line(ctx.lasers, ctx.next_id, from, spot, BLINK_OUT_S, PHASE_COLOR);
            }
            enemy.ai.lunge_dir = safe_dir(perception.player_pos - enemy.pos, dir_to);
            enemy.ai.heading = enemy.ai.lunge_dir;
            let reach = enemy.speed * 1.7 * enemy.ai.sub_timer;
            enemy.ai.telegraph_beam_id = Some(add_windup_telegraph(
                ctx.lasers,
                ctx.next_id,
                enemy.pos,
                enemy.pos + enemy.ai.lunge_dir * reach,
                BLINK_WINDUP_S,
            ));
            return MoveIntent::hold();
        }
        if enemy.ai.lunge_windup > 0.0 {
            return MoveIntent::hold();
        }
        remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
        enemy.ai.telegraph_beam_id = None;
        enemy.ai.lunge_t = if enemy.ai.sub_timer > 0.0 {
            enemy.ai.sub_timer
        } else {
            0.33
        };
        enemy.ai.sub_timer = 0.0;
    } else if enemy.ai.lunge_t <= 0.0 && lcd <= 0.0 && can_propose_attack(skill, perception) {
        // Two attacks in three phase to the flank; the third is a plain frontal lunge.
        let third = enemy.ai.role_n == 2;
        let blink_ready =
            !third && (90.0..=260.0).contains(&dist_to_player) && enemy.ai.role_cd <= 0.0;
        let lunge_ready = third && dist_to_player > 80.0 && dist_to_player < 240.0;
        if blink_ready || lunge_ready {
            director.propose(make_proposal(
                enemy_idx,
                enemy,
                1,
                260.0,
                dist_to_player,
                perception,
                squad,
            ));
        }
    }

    if enemy.ai.lunge_t > 0.0 {
        let ld = if enemy.ai.lunge_dir.length_squared() > 1e-6 {
            enemy.ai.lunge_dir
        } else {
            dir_to
        };
        return MoveIntent::committed(ld, 1.7);
    }

    let mv =
        (dir_to * (1.0 + pressure * 0.25) + orbit * (0.28 + pressure * 0.35) + sep + dodge * 1.05)
            .normalized();
    // Post-lunge ease: 0.35x rising to 1.0x over POST_LUNGE_EASE_S (1.0x when not easing).
    let post_lunge_scale = if enemy.ai.post_lunge_t > 0.0 {
        let progress = 1.0 - enemy.ai.post_lunge_t / POST_LUNGE_EASE_S;
        0.35 + 0.65 * smooth01(progress)
    } else {
        1.0
    };
    let speed_mult = (1.0 + pressure * 0.22) * post_lunge_scale;
    let move_dir = steer_clear_of_obstacles(enemy, mv, ctx.obstacles);
    if dodge.length_squared() > 1e-6 {
        MoveIntent::evade(move_dir, speed_mult)
    } else {
        MoveIntent::role(move_dir, speed_mult, None)
    }
}

fn charger_clear_path(
    start: Vec2,
    dir: Vec2,
    reach: f32,
    enemy_radius: f32,
    room_radius: f32,
    map_type: &str,
    obstacles: &[Obstacle],
) -> bool {
    let end = start + dir * reach;
    for step in 1..=4 {
        let sample = start + dir * (reach * (step as f32 * 0.25));
        if !arena_inside(sample, room_radius, map_type) {
            return false;
        }
        let clamped = clamp_entity_to_map(sample, room_radius, enemy_radius + 6.0, map_type);
        if (clamped - sample).length_squared() > 4.0 {
            return false;
        }
    }
    !obstacles.iter().any(|ob| {
        point_segment_distance_sq(ob.pos, start, end) <= (ob.radius + enemy_radius + 4.0).powi(2)
    })
}

#[allow(clippy::too_many_arguments)]
fn update_charger(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    const CHARGE_SPEED_MULT: f32 = 3.0;
    const COOLDOWN_TIME: f32 = 0.7;
    const BRAKE_TIME: f32 = 0.25;
    const REPOSITION_DIST: f32 = 215.0;

    if enemy.ai.sub_state == EnemySubState::None {
        enemy.ai.sub_state = EnemySubState::ChargerRepositioning;
        enemy.ai.state_timer = Some(0.0);
    }

    let dvec = perception.player_pos - enemy.pos;
    let dist_to_player = dvec.length();
    let dir_to_player = safe_dir(dvec, Vec2::new(1.0, 0.0));

    let timer = enemy.ai.state_timer.unwrap_or(0.0) - ctx.dt;
    enemy.ai.state_timer = Some(timer);

    match enemy.ai.sub_state {
        EnemySubState::ChargerRepositioning => {
            enemy.ai.charger_dashing = false;
            let clear = charger_clear_path(
                enemy.pos,
                dir_to_player,
                120.0,
                enemy.radius,
                ctx.room_radius,
                ctx.map_type,
                ctx.obstacles,
            );
            if dist_to_player < REPOSITION_DIST && can_propose_attack(skill, perception) && clear {
                director.propose(make_proposal(
                    enemy_idx,
                    enemy,
                    2,
                    REPOSITION_DIST,
                    dist_to_player,
                    perception,
                    squad,
                ));
            }
            let mut steer = Vec2::ZERO;
            let mut count = 0usize;
            for &(oid, opos, _, _) in ctx.enemy_snaps {
                if oid == enemy.id {
                    continue;
                }
                let dv = enemy.pos - opos;
                let d = dv.length();
                if d > 0.0 && d < 60.0 {
                    steer += dv / (d * d);
                    count += 1;
                }
            }
            if count > 0 {
                steer /= count as f32;
            }
            // When the straight lane is blocked by Donut pit or Cross corner, steer onto a flank angle.
            let base_dir = if !clear && dist_to_player < REPOSITION_DIST * 1.3 {
                let flank = perp(dir_to_player) * det_sign(enemy, false);
                safe_dir(flank * 0.85 + dir_to_player * 0.3, flank)
            } else {
                dir_to_player
            };
            let move_dir = steer_clear_of_obstacles(enemy, base_dir + steer * 0.5, ctx.obstacles);
            MoveIntent::role(move_dir, 1.0, None)
        }
        EnemySubState::ChargerWindup => {
            if timer > 0.15 {
                let raw_aim = predict_target(
                    enemy.pos,
                    (enemy.speed * CHARGE_SPEED_MULT).max(120.0),
                    enemy,
                    perception,
                    skill,
                    ctx.dt,
                    ctx.room_radius,
                    ctx.map_type,
                    ctx.rng,
                    0.0,
                );
                let aim =
                    clamp_entity_to_map(raw_aim, ctx.room_radius, enemy.radius + 6.0, ctx.map_type);
                enemy.ai.charge_dir = safe_dir(aim - enemy.pos, dir_to_player);
                aim_ram(enemy, aim, ctx.room_radius, ctx.map_type);
                set_windup_telegraph(
                    ctx.lasers,
                    enemy.ai.telegraph_beam_id,
                    enemy.pos,
                    enemy.ai.charge_target,
                );
            }
            if timer <= 0.0 {
                remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
                enemy.ai.telegraph_beam_id = None;
                enemy.ai.sub_state = EnemySubState::ChargerCharging;
                enemy.ai.charger_dashing = true;
                if enemy.ai.charge_dir.length_squared() <= 1e-6 {
                    enemy.ai.charge_dir =
                        safe_dir(enemy.ai.charge_target - enemy.pos, dir_to_player);
                }
                enemy.ai.state_timer = Some(1.15);
                // Burning road: pieces laid and the spot of the last one.
                enemy.ai.role_n = 0;
                enemy.ai.move_target = enemy.pos;
            }
            MoveIntent::hold()
        }
        EnemySubState::ChargerCharging => {
            enemy.ai.charger_dashing = true;
            let cd = safe_dir(enemy.ai.charge_dir, dir_to_player);
            let rem = enemy.ai.charge_target - enemy.pos;
            let max_pieces: u8 = if early_wave(ctx.wave) { 6 } else { 9 };
            if enemy.ai.role_n < max_pieces
                && (enemy.pos - enemy.ai.move_target).length() >= RAM_TRAIL_SPACING
            {
                enemy.ai.move_target = enemy.pos;
                let fire = Trap::new(enemy.pos, 20.0, 5, 2.2, 0.12, "fire_trail")
                    .with_source("charger");
                if push_role_trap(ctx, fire) {
                    enemy.ai.role_n += 1;
                }
            }
            let reached = rem.length() < 30.0 || cd.dot(rem.normalized()) < 0.0;
            if timer <= 0.0 || reached {
                let crashed = reached && enemy.ai.role_t > 0.0;
                enemy.ai.sub_state = EnemySubState::ChargerCooldown;
                enemy.ai.state_timer = Some(if crashed {
                    BRAKE_TIME + RAM_DAZE_S
                } else {
                    COOLDOWN_TIME
                });
                enemy.ai.charge_brake_t = BRAKE_TIME;
                enemy.ai.charger_dashing = false;
                return MoveIntent::committed(cd, 0.55);
            }
            MoveIntent::committed(cd, CHARGE_SPEED_MULT)
        }
        EnemySubState::ChargerCooldown => {
            enemy.ai.charger_dashing = false;
            if timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::ChargerRepositioning;
            }
            if enemy.ai.charge_brake_t > 0.0 {
                enemy.ai.charge_brake_t = (enemy.ai.charge_brake_t - ctx.dt).max(0.0);
                let frac = (enemy.ai.charge_brake_t / BRAKE_TIME).clamp(0.0, 1.0);
                let cd = safe_dir(enemy.ai.charge_dir, dir_to_player);
                return MoveIntent::committed(cd, 0.55 * frac);
            }
            MoveIntent::hold()
        }
        _ => MoveIntent::hold(),
    }
}

#[allow(clippy::too_many_arguments)]
fn update_flyer(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    const CIRCLING_DUR: f32 = 2.05;
    const CIRCLING_DIST: f32 = 150.0;

    if enemy.ai.sub_state == EnemySubState::None {
        enemy.ai.sub_state = EnemySubState::FlyerCircling;
        enemy.ai.state_timer = Some(CIRCLING_DUR + ctx.rng.range_f32(-0.5, 0.5));
    }

    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));

    match enemy.ai.sub_state {
        EnemySubState::FlyerCircling => {
            let timer = enemy.ai.state_timer.unwrap_or(0.0) - ctx.dt;
            enemy.ai.state_timer = Some(timer.max(0.0));
            // A run needs room to pass beside the player.
            if timer <= 0.0 && d >= 100.0 && can_propose_attack(skill, perception) {
                director.propose(make_proposal(
                    enemy_idx, enemy, 1, 320.0, d, perception, squad,
                ));
            }
            let dodge = dodge_player_projectiles(
                enemy,
                ctx.projectiles,
                95.0,
                4,
                true,
                ctx.dt,
                skill,
                ctx.room_radius,
                ctx.map_type,
                ctx.rng,
            );
            let mut acc = Vec2::ZERO;
            let mut count = 0usize;
            for &(oid, opos, _, _) in ctx.enemy_snaps {
                if oid == enemy.id {
                    continue;
                }
                let dv = enemy.pos - opos;
                let dist = dv.length();
                if dist <= 1e-6 || dist > 50.0 {
                    continue;
                }
                acc += (dv / dist) * (1.0 - dist / 50.0);
                count += 1;
            }
            let sep = if count == 0 {
                Vec2::ZERO
            } else {
                (acc / count as f32).normalized() * 1.2
            };
            // Radial pull blends across its +/-20 edges (smoothstep) instead of switching on/off.
            let radial_w =
                band_rise(d, CIRCLING_DIST + 20.0) - (1.0 - band_rise(d, CIRCLING_DIST - 20.0));
            let radial = dir_to * radial_w;
            // Ease the strafe to zero, reverse it, then ease back in (same ramp as the chaser).
            if enemy.ai.orbit_flip_pending {
                enemy.ai.orbit_gain =
                    (enemy.ai.orbit_gain - ctx.dt.max(0.0) / ORBIT_FLIP_RAMP_S).max(0.0);
                if enemy.ai.orbit_gain <= 0.0 {
                    let current = *enemy.ai.orbit_sign.get_or_insert(det_sign(enemy, true));
                    enemy.ai.orbit_sign = Some(-current);
                    enemy.ai.orbit_flip_pending = false;
                }
            } else {
                enemy.ai.orbit_gain =
                    (enemy.ai.orbit_gain + ctx.dt.max(0.0) / ORBIT_FLIP_RAMP_S).min(1.0);
            }
            let orbit_sign = *enemy.ai.orbit_sign.get_or_insert(det_sign(enemy, true));
            let strafe = perp(dir_to) * (orbit_sign * enemy.ai.orbit_gain);
            let move_dir = steer_clear_of_obstacles(
                enemy,
                radial * 0.6 + strafe * 0.4 + sep * 0.5 + dodge * 0.85,
                ctx.obstacles,
            );
            if dodge.length_squared() > 1e-6 {
                MoveIntent::evade(move_dir, 1.0)
            } else {
                MoveIntent::role(move_dir, 1.0, None)
            }
        }
        EnemySubState::FlyerWindup => {
            let timer = enemy.ai.state_timer.unwrap_or(0.0) - ctx.dt;
            enemy.ai.state_timer = Some(timer);
            if timer <= 0.0 {
                remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
                enemy.ai.telegraph_beam_id = None;
                enemy.ai.sub_state = EnemySubState::FlyerDashing;
                let dash_speed = (enemy.speed * STRAFE_SPEED_MULT).max(1.0);
                enemy.ai.state_timer = Some(
                    ((enemy.ai.dash_target - enemy.pos).length() / dash_speed + 0.2)
                        .clamp(0.18, FLYER_DASH_TIMEOUT_SECONDS),
                );
            }
            MoveIntent::hold()
        }
        EnemySubState::FlyerDashing => {
            let dash_left = enemy.ai.state_timer.unwrap_or(0.0) - ctx.dt;
            enemy.ai.state_timer = Some(dash_left);
            enemy.ai.role_t -= ctx.dt;
            if enemy.ai.role_n > 0 && enemy.ai.role_t <= 0.0 {
                enemy.ai.role_t += STRAFE_DART_GAP_S;
                enemy.ai.role_n -= 1;
                ctx.projectiles.push(
                    Projectile::new(
                        enemy.pos,
                        enemy.ai.lunge_dir * STRAFE_DART_SPEED,
                        (5 + ctx.wave / 4).min(10),
                        1.6,
                        "enemy",
                        "bullet",
                    )
                    .with_source("flyer"),
                );
            }
            let dvec = enemy.ai.dash_target - enemy.pos;
            if dvec.length() < 20.0 || dash_left <= 0.0 {
                if ctx.wave >= VETERAN_WAVE && enemy.ai.encore == 0 {
                    // It wheels round for a second pass from the other end.
                    enemy.ai.encore = 1;
                    let side = -enemy.ai.orbit_sign.unwrap_or(1.0);
                    start_strafe(enemy, ctx.lasers, ctx.next_id, perception.player_pos, side, ctx.wave, ctx.room_radius, ctx.map_type);
                    return MoveIntent::hold();
                }
                enemy.ai.encore = 0;
                // The strafe sign reverses through a ramp in FlyerCircling, not in one tick.
                enemy.ai.orbit_flip_pending = true;
                enemy.ai.sub_state = EnemySubState::FlyerCircling;
                enemy.ai.state_timer = Some(CIRCLING_DUR + ctx.rng.range_f32(-0.5, 0.5));
                return MoveIntent::hold();
            }
            MoveIntent::committed(dvec.normalized(), STRAFE_SPEED_MULT)
        }
        _ => MoveIntent::hold(),
    }
}

#[allow(clippy::too_many_arguments)]
fn update_bomber(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    if enemy.ai.sub_state == EnemySubState::BomberWindup {
        enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
        refresh_windup_telegraph(
            ctx.lasers,
            ctx.next_id,
            &mut enemy.ai.telegraph_beam_id,
            enemy.pos,
            enemy.ai.move_target,
            enemy.ai.sub_timer,
        );
        if enemy.ai.sub_timer > 0.0 {
            return MoveIntent::hold();
        }
        remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
        enemy.ai.telegraph_beam_id = None;
        // Every second attack is a carpet: a row of bombs walking along the player's path.
        let carpet = enemy.ai.role_n % 2 == 1;
        enemy.ai.role_n = (enemy.ai.role_n + 1) % 2;
        let bombs = match (carpet, early_wave(ctx.wave)) {
            (false, _) => 1,
            (true, true) => 2,
            (true, false) => 3,
        };
        let path = if perception.smoothed_vel.length_squared() > 400.0 {
            perception.smoothed_vel.normalized()
        } else {
            safe_dir(enemy.ai.move_target - enemy.pos, Vec2::new(1.0, 0.0))
        };
        for i in 0..bombs {
            let target = clamp_entity_to_map(
                enemy.ai.move_target + path * (i as f32 * CARPET_SPACING),
                ctx.room_radius,
                8.0,
                ctx.map_type,
            );
            let fuse = BOMBER_FUSE_SECONDS + i as f32 * CARPET_GAP_S;
            let mut bomb = Projectile::new(
                enemy.pos,
                (target - enemy.pos) / fuse,
                14 + ctx.wave / 3,
                fuse,
                "enemy",
                "bomb",
            )
            .with_source("bomber");
            if !carpet && ctx.wave >= VETERAN_WAVE {
                bomb.weapon_name = SKIP_BOMB.to_string();
            }
            ctx.projectiles.push(bomb);
        }
        enemy.attack_cd = (2.8 + ctx.rng.range_f32(0.0, 0.5)) / sustained_cd_scale(enemy);
        enemy.ai.sub_state = EnemySubState::None;
        return MoveIntent::hold();
    }

    let dvec = perception.player_pos - enemy.pos;
    let dist_to_player = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.2);
    let dodge = dodge_player_projectiles(
        enemy,
        ctx.projectiles,
        85.0,
        3,
        true,
        ctx.dt,
        skill,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
    );
    let sign = det_sign(enemy, false);
    // Distance bands (near 130, far 250) blend across their edges instead of switching hard.
    let far_w = band_rise(dist_to_player, 250.0);
    let near_w = 1.0 - band_rise(dist_to_player, 130.0);
    let mid_w = (1.0 - far_w - near_w).max(0.0);
    let dodging = dodge.length_squared() > 1e-6;
    let (mv, speed_mult) = if dodging {
        let radial = dir_to * (0.45 * (far_w - near_w));
        ((radial + sep * 0.6 + dodge * 1.25).normalized(), 1.0)
    } else {
        let near_vec = -dir_to + sep;
        let far_vec = dir_to + sep * 0.8;
        let mid_vec = sep + Vec2::new(-dir_to.y, dir_to.x) * sign * 0.65;
        (
            (near_vec * near_w + far_vec * far_w + mid_vec * mid_w).normalized(),
            1.05 * near_w + 0.9 * far_w + 0.75 * mid_w,
        )
    };
    let move_dir = steer_clear_of_obstacles(enemy, mv, ctx.obstacles);

    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0 && dist_to_player < 380.0 && can_propose_attack(skill, perception) {
        director.propose(make_proposal(
            enemy_idx,
            enemy,
            1,
            380.0,
            dist_to_player,
            perception,
            squad,
        ));
    }
    if dodging {
        MoveIntent::evade(move_dir, speed_mult)
    } else {
        MoveIntent::role(move_dir, speed_mult, None)
    }
}

#[allow(clippy::too_many_arguments)]
fn update_engineer(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    // role_t marks the first tick: no fence until the Engineer has had time to set up.
    if enemy.ai.role_t == 0.0 {
        enemy.ai.role_t = 1.0;
        enemy.ai.role_cd = enemy.ai.role_cd.max(2.0);
    }
    enemy.ai.role_cd = (enemy.ai.role_cd - ctx.dt).max(0.0);

    if enemy.ai.sub_state == EnemySubState::EngineerWindup {
        enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
        if enemy.ai.role_n == 1 {
            if enemy.ai.sub_timer > 0.0 {
                return MoveIntent::hold();
            }
            if let Some((a, b)) = fence_pair(ctx.traps) {
                // Two Engineers never stack a fence on the same span.
                if !ctx.lasers.iter().any(|l| l.start == a && l.end == b) {
                    ctx.lasers.push(
                        LaserBeam::new(
                            a,
                            b,
                            9,
                            8.0,
                            FENCE_LIVE_S,
                            FENCE_WARN_S,
                            [90, 235, 255],
                            "enemy",
                        )
                        .with_source("engineer"),
                    );
                }
            }
            enemy.ai.role_cd = FENCE_COOLDOWN_S;
            enemy.ai.role_n = 0;
            enemy.ai.sub_state = EnemySubState::None;
            return MoveIntent::hold();
        }
        if enemy.ai.engineer_bolt_mode {
            refresh_windup_telegraph(
                ctx.lasers,
                ctx.next_id,
                &mut enemy.ai.telegraph_beam_id,
                enemy.pos,
                enemy.ai.sniper_aim,
                enemy.ai.sub_timer,
            );
            if enemy.ai.sub_timer > 0.0 {
                return MoveIntent::hold();
            }
            remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
            enemy.ai.telegraph_beam_id = None;
            let aim = safe_dir(enemy.ai.sniper_aim - enemy.pos, Vec2::new(1.0, 0.0));
            ctx.projectiles.push(
                Projectile::new(
                    enemy.pos,
                    aim * 225.0,
                    (7 + ctx.wave / 4).min(14),
                    2.0,
                    "enemy",
                    "plasma",
                )
                .with_source("engineer"),
            );
            enemy.ai.engineer_bolt_mode = false;
            enemy.attack_cd = (1.65 + ctx.rng.range_f32(0.0, 0.35)) / sustained_cd_scale(enemy);
            enemy.ai.sub_state = EnemySubState::None;
            return MoveIntent::hold();
        }
        if enemy.ai.sub_timer > 0.0 {
            return MoveIntent::hold();
        }

        let deployed = append_trap_capped(
            ctx.traps,
            Trap::new(enemy.ai.move_target, 28.0, 16, 10.0, 0.7, "mine"),
        );
        enemy.attack_cd = if deployed {
            (2.9 + ctx.rng.range_f32(0.0, 0.6)) / sustained_cd_scale(enemy)
        } else {
            0.85
        };
        enemy.ai.sub_state = EnemySubState::None;
        return MoveIntent::hold();
    }

    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir_to = if d > 1e-6 { dvec / d } else { Vec2::ZERO };
    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.1);
    let sign = det_sign(enemy, false);

    // MobileBastion: stay sheltered behind the nearest Tank inside shield-pulse range.
    let intent = if squad.has(SquadPermutation::MobileBastion) {
        if let Some(tpos) = squad.tank_anchor_pos {
            let away = safe_dir(tpos - perception.player_pos, -dir_to);
            let post = clamp_entity_to_map(
                tpos + away * 78.0,
                ctx.room_radius,
                enemy.radius + 6.0,
                ctx.map_type,
            );
            let to_post = safe_dir(post - enemy.pos, away);
            let mv = steer_clear_of_obstacles(enemy, to_post * 0.95 + sep * 0.5, ctx.obstacles);
            MoveIntent::role(mv, 0.9, Some(post))
        } else {
            let strafe = perp(dir_to) * sign;
            let mv = steer_clear_of_obstacles(enemy, strafe * 0.8 + sep, ctx.obstacles);
            MoveIntent::role(mv, 0.85, None)
        }
    } else {
        // Distance bands (far 270, near 190) blend across their edges instead of switching hard.
        let far_w = band_rise(d, 270.0);
        let near_w = 1.0 - band_rise(d, 190.0);
        let mid_w = (1.0 - far_w - near_w).max(0.0);
        let strafe = perp(dir_to) * sign;
        let steer = dir_to * (far_w - near_w) + (strafe * 0.8 + sep + dir_to * 0.1) * mid_w;
        let move_dir = steer_clear_of_obstacles(enemy, steer, ctx.obstacles);
        MoveIntent::role(move_dir, 0.85 * (far_w + mid_w) + 0.95 * near_w, None)
    };

    enemy.attack_cd -= ctx.dt;
    enemy.ai.role_n = 0;
    if enemy.ai.role_cd <= 0.0
        && can_propose_attack(skill, perception)
        && fence_pair(ctx.traps).is_some()
    {
        enemy.ai.role_n = 1;
        director.propose(make_proposal(
            enemy_idx, enemy, 1, 600.0, d, perception, squad,
        ));
    } else if enemy.attack_cd <= 0.0 && d < 420.0 && can_propose_attack(skill, perception) {
        if ctx.traps.len() >= MAX_ACTIVE_CONSTRUCTIONS {
            // Do not waste a director slot when first hitting construction cap; after a short pause,
            // fall back to a telegraphed arc-bolt on the next ready cycle instead of idling forever.
            if !enemy.ai.engineer_bolt_mode {
                enemy.ai.engineer_bolt_mode = true;
                enemy.attack_cd = 0.85;
            } else {
                director.propose(make_proposal(
                    enemy_idx, enemy, 1, 380.0, d, perception, squad,
                ));
            }
        } else {
            enemy.ai.engineer_bolt_mode = false;
            let mut base = predict_target(
                enemy.pos,
                180.0,
                enemy,
                perception,
                skill,
                0.0,
                ctx.room_radius,
                ctx.map_type,
                ctx.rng,
                0.6,
            );
            base = choose_engineer_tactic_mine_spot(
                base,
                squad,
                ctx.room_radius,
                ctx.map_type,
                enemy.seed,
            );
            let max_r = ctx.room_radius * 0.86;
            if base.length() > max_r {
                base = base.normalized() * max_r;
            }
            let is_valid_mine_spot = |cand: Vec2| -> bool {
                let mines_clear = ctx
                    .traps
                    .iter()
                    .filter(|t| t.kind == "mine")
                    .all(|t| (t.pos - cand).length_squared() >= 70.0 * 70.0);
                let obstacles_clear = !ctx
                    .obstacles
                    .iter()
                    .any(|ob| (ob.pos - cand).length_squared() < (ob.radius + 28.0).powi(2));
                mines_clear && obstacles_clear
            };
            let mut chosen = None;
            let base_clamped = clamp_entity_to_map(base, ctx.room_radius, 34.0, ctx.map_type);
            if is_valid_mine_spot(base_clamped) {
                chosen = Some(base_clamped);
            } else {
                for step in 0..8 {
                    let ang = enemy.seed + (step as f32) * (TAU / 8.0);
                    let cand = clamp_entity_to_map(
                        base + Vec2::new(ang.cos(), ang.sin()) * 74.0,
                        ctx.room_radius,
                        34.0,
                        ctx.map_type,
                    );
                    if is_valid_mine_spot(cand) {
                        chosen = Some(cand);
                        break;
                    }
                }
            }
            if let Some(target) = chosen {
                enemy.ai.move_target = target;
                director.propose(make_proposal(
                    enemy_idx, enemy, 1, 420.0, d, perception, squad,
                ));
            } else {
                enemy.attack_cd = 0.65;
            }
        }
    }
    intent
}

#[allow(clippy::too_many_arguments)]
fn update_ranged(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    if enemy.ai.sub_state == EnemySubState::RangedWindup {
        enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
        refresh_windup_telegraph(
            ctx.lasers,
            ctx.next_id,
            &mut enemy.ai.telegraph_beam_id,
            enemy.pos,
            enemy.ai.sniper_aim,
            enemy.ai.sub_timer,
        );
        if enemy.ai.sub_timer > 0.0 {
            return MoveIntent::hold();
        }

        remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
        enemy.ai.telegraph_beam_id = None;
        let speed = discus_speed(ctx.wave);
        let lane = enemy.ai.sniper_aim - enemy.pos;
        let aim = safe_dir(lane, Vec2::new(1.0, 0.0));
        let out_s = (lane.length() / speed).max(0.3);
        // Matches the return speed step() gives the disc, plus slack for a moving owner.
        let back_s = lane.length() / (speed.max(240.0) * 1.18);
        let flight = out_s + DISCUS_APEX_PAUSE_S + back_s + 0.15;
        let damage = if early_wave(ctx.wave) {
            6
        } else {
            (8 + ctx.wave / 3).min(18)
        };
        let mut disc = Projectile::new(
            enemy.pos,
            aim * speed,
            damage,
            flight,
            "enemy",
            "boomerang_lance",
        )
        .with_source("ranged");
        disc.boomerang_timer = out_s;
        disc.boomerang_owner_id = enemy.id;
        disc.boomerang_speed = speed;
        ctx.projectiles.push(disc);
        enemy.ai.burst_left = 0;
        // Empty-handed until the disc is due back.
        enemy.ai.role_cd = flight;
        enemy.attack_cd =
            ((1.45 + ctx.rng.range_f32(0.2, 0.55)) / sustained_cd_scale(enemy)).max(flight);
        enemy.ai.relocate_t = 0.5 + ctx.rng.range_f32(0.0, 0.6);
        let dir_to = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
        let perp_dot = perception.intent_vel.dot(perp(dir_to));
        if perp_dot.abs() > 12.0 {
            enemy.ai.strafe_sign = Some(if perp_dot > 0.0 { 1.0 } else { -1.0 });
        } else if let Some(sign) = enemy.ai.strafe_sign {
            enemy.ai.strafe_sign = Some(-sign);
        }
        enemy.ai.sub_state = EnemySubState::None;
        return MoveIntent::hold();
    }

    update_aimed_at_sidestep(enemy, perception, ctx.dt);
    let det_s = det_sign(enemy, false);
    let strafe_sign = *enemy.ai.strafe_sign.get_or_insert(det_s);
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let strafe = perp(dir_to) * strafe_sign;
    let dodge = dodge_player_projectiles(
        enemy,
        ctx.projectiles,
        90.0,
        4,
        true,
        ctx.dt,
        skill,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
    );
    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.1);
    enemy.ai.relocate_t = (enemy.ai.relocate_t - ctx.dt).max(0.0);

    // Distance bands (far 220, near 140) blend across their edges instead of switching hard.
    let far_w = band_rise(d, 220.0);
    let near_w = 1.0 - band_rise(d, 140.0);
    let mid_w = (1.0 - far_w - near_w).max(0.0);
    let dodging = dodge.length_squared() > 1e-6;
    let (mv, speed_mult) = if dodging {
        let radial = dir_to * (0.45 * (far_w - near_w));
        ((radial + sep * 0.55 + dodge * 1.4).normalized(), 0.95)
    } else {
        let lateral = strafe * if enemy.ai.relocate_t > 0.0 { 1.0 } else { 0.72 };
        let far_vec = dir_to * 0.95 + sep * 0.8;
        let near_vec = -dir_to * 0.95 + sep;
        let mid_vec = lateral + dir_to * 0.1 + sep * 0.9;
        (
            (far_vec * far_w + near_vec * near_w + mid_vec * mid_w).normalized(),
            0.95 * (far_w + near_w) + 0.75 * mid_w,
        )
    };
    let move_dir = steer_clear_of_obstacles(enemy, mv, ctx.obstacles);

    enemy.attack_cd -= ctx.dt;
    enemy.ai.role_cd = (enemy.ai.role_cd - ctx.dt).max(0.0);

    if d < 350.0
        && enemy.attack_cd <= 0.0
        && enemy.ai.role_cd <= 0.0
        && can_propose_attack(skill, perception)
    {
        director.propose(make_proposal(
            enemy_idx, enemy, 1, 350.0, d, perception, squad,
        ));
    }

    if dodge.length_squared() > 1e-6 {
        MoveIntent::evade(move_dir, speed_mult)
    } else {
        MoveIntent::role(move_dir, speed_mult, None)
    }
}

#[allow(clippy::too_many_arguments)]
fn update_spitter(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    if enemy.ai.sub_state == EnemySubState::SpitterWindup {
        enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
        refresh_windup_telegraph(
            ctx.lasers,
            ctx.next_id,
            &mut enemy.ai.telegraph_beam_id,
            enemy.pos,
            enemy.ai.sniper_aim,
            enemy.ai.sub_timer,
        );
        if enemy.ai.sub_timer > 0.0 {
            return MoveIntent::hold();
        }

        remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
        enemy.ai.telegraph_beam_id = None;
        let cd_scale = sustained_cd_scale(enemy);
        let aim = safe_dir(enemy.ai.sniper_aim - enemy.pos, Vec2::new(1.0, 0.0));
        if enemy.ai.volley_mode == 0 {
            // Globs around the spot the player is heading to, across their path.
            let center = enemy.ai.sniper_aim;
            let path = if perception.smoothed_vel.length_squared() > 400.0 {
                perception.smoothed_vel.normalized()
            } else {
                aim
            };
            let early = early_wave(ctx.wave);
            let spots: &[f32] = if early {
                &[0.0, 1.0]
            } else {
                &[0.0, 1.0, -1.0]
            };
            for &side in spots {
                let pos = clamp_entity_to_map(
                    center + perp(path) * (side * 64.0),
                    ctx.room_radius,
                    20.0,
                    ctx.map_type,
                );
                push_role_trap(
                    ctx,
                    acid_pool(pos, if early { 30.0 } else { 34.0 }, "spitter"),
                );
            }
            enemy.attack_cd = (2.0 + ctx.rng.range_f32(0.0, 0.3)) / cd_scale;
        } else {
            ctx.projectiles.push(
                Projectile::new(
                    enemy.pos,
                    aim * SPIT_SPEED,
                    (6 + ctx.wave / 4).min(14),
                    2.5,
                    "enemy",
                    "spread",
                )
                .with_source("spitter"),
            );
            if let Some(sign) = enemy.ai.strafe_sign {
                enemy.ai.strafe_sign = Some(-sign);
            }
            enemy.attack_cd = (1.3 + ctx.rng.range_f32(0.0, 0.35)) / cd_scale;
        }
        enemy.ai.volley_mode = 1 - enemy.ai.volley_mode;
        enemy.ai.sub_state = EnemySubState::None;
        return MoveIntent::hold();
    }

    let det_s = det_sign(enemy, false);
    let sign = *enemy.ai.strafe_sign.get_or_insert(det_s);
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.1);
    let dodge = dodge_player_projectiles(
        enemy,
        ctx.projectiles,
        95.0,
        4,
        true,
        ctx.dt,
        skill,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
    );

    // Distance bands (far 200, near 120) blend across their edges instead of switching hard.
    let far_w = band_rise(d, 200.0);
    let near_w = 1.0 - band_rise(d, 120.0);
    let mid_w = (1.0 - far_w - near_w).max(0.0);
    let dodging = dodge.length_squared() > 1e-6;
    let (mv, speed_mult) = if dodging {
        let radial = dir_to * (0.4 * (far_w - near_w));
        ((radial + sep * 0.55 + dodge * 1.4).normalized(), 0.95)
    } else {
        let strafe = perp(dir_to) * sign;
        let far_vec = dir_to * 0.75 + sep * 0.8;
        let near_vec = -dir_to * 0.75 + sep;
        let mid_vec = strafe * 0.9 + sep * 0.8 + dir_to * 0.1;
        (
            (far_vec * far_w + near_vec * near_w + mid_vec * mid_w).normalized(),
            0.8 * far_w + 0.95 * (near_w + mid_w),
        )
    };
    let move_dir = steer_clear_of_obstacles(enemy, mv, ctx.obstacles);

    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0 && d < 340.0 && can_propose_attack(skill, perception) {
        // No room for more acid: spit instead of lobbing nothing.
        if enemy.ai.volley_mode == 0 && acid_pools(ctx.traps) >= MAX_ACID_POOLS {
            enemy.ai.volley_mode = 1;
        }
        director.propose(make_proposal(
            enemy_idx, enemy, 2, 340.0, d, perception, squad,
        ));
    }

    if dodge.length_squared() > 1e-6 {
        MoveIntent::evade(move_dir, speed_mult)
    } else {
        MoveIntent::role(move_dir, speed_mult, None)
    }
}

fn update_swarm(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    const PERCEPTION_R2: f32 = 95.0 * 95.0;
    const SEP_W: f32 = 1.7;
    const ALIGN_W: f32 = 0.9;
    const COH_W: f32 = 0.9;

    let (group, lane) = swarm_formation_key(enemy);
    let mut group_counts = [0usize; 3];
    let mut group_centers = [Vec2::ZERO; 3];
    for &(_, pos, _, snapshot_group) in ctx.swarm_snaps {
        if snapshot_group < 3 {
            group_counts[snapshot_group] += 1;
            group_centers[snapshot_group] += pos;
        }
    }
    let ally_count = group_counts.iter().sum::<usize>();
    if ally_count == 0 {
        return MoveIntent::hold();
    }
    for group_idx in 0..3 {
        if group_counts[group_idx] > 0 {
            group_centers[group_idx] /= group_counts[group_idx] as f32;
        }
    }

    let brain = ctx
        .swarm_brain
        .get_or_insert_with(|| SwarmBrain::new(ctx.enemy_time, ctx.rng));

    // Each stable subgroup advances on the enemy clock, but at a different
    // phase so the whole swarm never commits to the same move at once.
    let tick_advanced = ctx.enemy_time > brain.last_t;
    let bdt = if tick_advanced { ctx.dt.max(0.0) } else { 0.0 };
    brain.last_t = ctx.enemy_time;
    if bdt > 0.0 {
        let mut committed_this_tick = brain.subgroup_modes.iter().enumerate().any(|(i, mode)| {
            group_counts[i] > 0 && matches!(mode, SwarmMode::SurgeTelegraph | SwarmMode::Surge)
        });
        for group_idx in 0..3 {
            if group_counts[group_idx] == 0 {
                brain.subgroup_modes[group_idx] = SwarmMode::Encircle;
                brain.subgroup_timers[group_idx] = 0.8 + 0.4 * group_idx as f32;
                continue;
            }
            brain.subgroup_timers[group_idx] -= bdt;
            if brain.subgroup_timers[group_idx] <= 0.0 {
                brain.subgroup_modes[group_idx] = match brain.subgroup_modes[group_idx] {
                    SwarmMode::Encircle => {
                        let center = group_centers[group_idx];
                        let to_player = perception.player_pos - center;
                        if committed_this_tick
                            || director.boss_has_priority()
                            || perception.breathing_room_left > 0.0
                            || to_player.length_squared() > 220.0_f32.powi(2)
                        {
                            brain.subgroup_timers[group_idx] = 0.18;
                            continue;
                        }
                        let dir = safe_dir(to_player, Vec2::new(1.0, 0.0));
                        let flank = dir.perp() * brain.subgroup_flank_signs[group_idx];
                        let target = match group_idx {
                            0 => perception.player_pos + dir * 18.0,
                            1 => {
                                perception.player_pos + perception.smoothed_vel * 0.28 + dir * 24.0
                            }
                            _ => perception.player_pos + flank * 58.0 + dir * 24.0,
                        };
                        brain.subgroup_targets[group_idx] = target;
                        brain.subgroup_directions[group_idx] = safe_dir(target - center, dir);
                        committed_this_tick = true;
                        brain.subgroup_timers[group_idx] = SWARM_SURGE_TELEGRAPH_SECONDS;
                        SwarmMode::SurgeTelegraph
                    }
                    SwarmMode::SurgeTelegraph => {
                        brain.subgroup_timers[group_idx] = [0.90, 1.05, 1.18][group_idx];
                        SwarmMode::Surge
                    }
                    SwarmMode::Surge if ctx.wave >= VETERAN_WAVE && !brain.rebound[group_idx] => {
                        // Late waves: the pack wheels and dives once more from where it ended up.
                        brain.rebound[group_idx] = true;
                        let center = group_centers[group_idx];
                        let dir = safe_dir(perception.player_pos - center, Vec2::new(1.0, 0.0));
                        brain.subgroup_targets[group_idx] = perception.player_pos + dir * 30.0;
                        brain.subgroup_directions[group_idx] = dir;
                        brain.subgroup_timers[group_idx] = SWARM_SURGE_TELEGRAPH_SECONDS;
                        SwarmMode::SurgeTelegraph
                    }
                    SwarmMode::Surge => {
                        brain.rebound[group_idx] = false;
                        brain.subgroup_timers[group_idx] = 1.15 + ctx.rng.range_f32(0.0, 0.45);
                        brain.subgroup_flank_signs[group_idx] *= -1.0;
                        SwarmMode::Regroup
                    }
                    SwarmMode::Regroup => {
                        brain.subgroup_timers[group_idx] = 1.8 + ctx.rng.range_f32(0.0, 0.7);
                        SwarmMode::Encircle
                    }
                };
            }
            let orbit_speed = match brain.subgroup_modes[group_idx] {
                SwarmMode::Encircle => 0.62,
                SwarmMode::SurgeTelegraph => 0.38,
                SwarmMode::Surge => 0.22,
                SwarmMode::Regroup => 0.35,
            };
            brain.subgroup_orbit_phases[group_idx] =
                (brain.subgroup_orbit_phases[group_idx] + bdt * orbit_speed).rem_euclid(TAU);
        }
        brain.orbit_phase = brain.subgroup_orbit_phases[0];
    }

    brain.mode = brain.subgroup_modes[0].as_str().to_string();
    brain.mode_t = brain.subgroup_timers[0];
    brain.flank_sign = brain.subgroup_flank_signs[0];

    let group_count = group_counts[group].max(1);
    let group_center = if group_counts[group] > 0 {
        group_centers[group]
    } else {
        enemy.pos
    };
    let center_to_player = perception.player_pos - group_center;
    let dir_to_group = safe_dir(center_to_player, Vec2::new(1.0, 0.0));
    let mode = brain.subgroup_modes[group];
    if mode == SwarmMode::SurgeTelegraph {
        director.reserve_swarm_approach();
        return MoveIntent::hold();
    }
    if mode == SwarmMode::Surge {
        director.reserve_swarm_approach();
        let target = brain.surge_target(enemy, ctx.room_radius, ctx.map_type);
        if group == 0 {
            brain.focus = target;
            brain.ring_r = 14.0;
        }
        let delta = target - enemy.pos;
        if delta.length_squared() < 12.0_f32.powi(2) {
            return MoveIntent::hold();
        }
        return MoveIntent::role(delta.normalized(), [1.55, 1.42, 1.30][group], Some(target));
    }
    let flank = perp(dir_to_group) * brain.subgroup_flank_signs[group];
    let lead_t = match mode {
        SwarmMode::Encircle => 0.16,
        SwarmMode::SurgeTelegraph => 0.16,
        SwarmMode::Surge => 0.08,
        SwarmMode::Regroup => 0.12,
    };
    let predicted = perception.player_pos + perception.smoothed_vel * lead_t;
    // BreachAndFlood: stage behind the front Tank so Swarm surges split around Tank shoulders.
    let base_focus = if mode == SwarmMode::Encircle && squad.has(SquadPermutation::BreachAndFlood) {
        if let Some(tpos) = squad.tank_anchor_pos {
            let away = safe_dir(tpos - perception.player_pos, -dir_to_group);
            tpos + away * 48.0
        } else {
            predicted
        }
    } else {
        predicted
    };
    let focus = match mode {
        SwarmMode::Encircle => base_focus + flank * (22.0 + group_count as f32 * 1.2),
        SwarmMode::SurgeTelegraph => predicted + flank * (22.0 + group_count as f32 * 1.2),
        SwarmMode::Surge => predicted,
        SwarmMode::Regroup => {
            predicted - dir_to_group * (16.0 + group_count as f32 * 2.0).min(45.0)
        }
    };
    let base_r = (150.0 - group_count as f32 * 3.4).clamp(82.0, 132.0);
    let ring_r = match mode {
        SwarmMode::SurgeTelegraph => base_r,
        SwarmMode::Surge => 14.0,
        SwarmMode::Regroup => base_r * 1.18,
        SwarmMode::Encircle => base_r,
    };
    if group == 0 {
        brain.focus = focus;
        brain.ring_r = ring_r;
    }

    let mut sep_acc = Vec2::ZERO;
    let mut sep_n = 0usize;
    let mut align_acc = Vec2::ZERO;
    let mut align_n = 0usize;
    let mut coh_acc = Vec2::ZERO;
    let mut coh_n = 0usize;
    const OTHER_GROUP_SEP_R2: f32 = 52.0 * 52.0;
    for &(oid, opos, ovel, other_group) in ctx.swarm_snaps {
        if oid == enemy.id {
            continue;
        }
        let dvec = enemy.pos - opos;
        let d2 = dvec.length_squared();
        if other_group == group {
            if d2 >= PERCEPTION_R2 {
                continue;
            }
            let d = d2.sqrt();
            if d > 1e-6 {
                sep_acc += (dvec / d) / d.max(0.2);
                sep_n += 1;
            }
            if ovel.length_squared() > 1e-6 {
                align_acc += ovel.normalized();
                align_n += 1;
            }
            coh_acc += opos;
            coh_n += 1;
        } else if d2 < OTHER_GROUP_SEP_R2 {
            let d = d2.sqrt();
            if d > 1e-6 {
                sep_acc += ((dvec / d) / d.max(0.2)) * 0.75;
                sep_n += 1;
            }
        }
    }

    let sep = if sep_n > 0 {
        sep_acc / sep_n as f32
    } else {
        Vec2::ZERO
    };
    let align = if align_n > 0 {
        let avg = align_acc / align_n as f32;
        if avg.length_squared() > 1e-6 {
            (avg - enemy.vel.normalized()).normalized()
        } else {
            Vec2::ZERO
        }
    } else {
        Vec2::ZERO
    };
    let coh = if coh_n > 0 {
        ((coh_acc / coh_n as f32) - enemy.pos).normalized()
    } else {
        Vec2::ZERO
    };
    let dodge = dodge_player_projectiles(
        enemy,
        ctx.projectiles,
        90.0,
        4,
        true,
        ctx.dt,
        skill,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
    );

    let dvec = perception.player_pos - enemy.pos;
    let to_player = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let slot_ang = brain.subgroup_orbit_phases[group] + (lane % 8) as f32 * (TAU / 8.0);
    let slot_r = ring_r + (lane / 8) as f32 * 22.0;
    let slot_target = focus + Vec2::new(slot_ang.cos(), slot_ang.sin()) * slot_r;

    let to_slot = (slot_target - enemy.pos).normalized();

    let (move_dir, speed_mult) = match mode {
        SwarmMode::Regroup => (
            (to_slot * 1.2 - to_player * 0.55
                + coh * (COH_W * 0.55)
                + align * (ALIGN_W * 0.8)
                + sep * (SEP_W * 1.05)
                + dodge * 0.7)
                .normalized(),
            0.95,
        ),
        _ => (
            (to_slot * 1.1
                + flank * 0.35
                + to_player * 0.45
                + sep * SEP_W
                + align * (ALIGN_W * 0.8)
                + coh * (COH_W * 0.45)
                + dodge * 0.9)
                .normalized(),
            1.05,
        ),
    };

    let move_dir = steer_clear_of_obstacles(enemy, move_dir, ctx.obstacles);
    if dodge.length_squared() > 1e-6 {
        MoveIntent::evade(move_dir, speed_mult)
    } else {
        MoveIntent::role(move_dir, speed_mult, None)
    }
}

#[allow(clippy::too_many_arguments)]
fn update_tank(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    const TANK_ENGAGE_RANGE: f32 = 340.0;

    if enemy.ai.sub_state == EnemySubState::TankWindup {
        enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
        if enemy.ai.role_n == 1 {
            if enemy.ai.sub_timer > 0.0 {
                return MoveIntent::hold();
            }
            let (reach, damage) = if early_wave(ctx.wave) {
                (160.0, 8)
            } else {
                (190.0, 10)
            };
            ctx.shock_rings.push(
                ShockRing::new(enemy.id, "tank", enemy.pos, reach, damage)
                    .with_speed(190.0)
                    .with_color(QUAKE_COLOR),
            );
            enemy.attack_cd = (2.4 + ctx.rng.range_f32(0.0, 0.4)) / sustained_cd_scale(enemy);
            enemy.ai.role_n = 0;
            enemy.ai.sub_state = EnemySubState::None;
            return MoveIntent::hold();
        }
        refresh_windup_telegraph(
            ctx.lasers,
            ctx.next_id,
            &mut enemy.ai.telegraph_beam_id,
            enemy.pos,
            enemy.ai.sniper_aim,
            enemy.ai.sub_timer,
        );
        if enemy.ai.sub_timer > 0.0 {
            return MoveIntent::hold();
        }
        remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
        enemy.ai.telegraph_beam_id = None;
        let aim = safe_dir(enemy.ai.sniper_aim - enemy.pos, Vec2::new(1.0, 0.0));
        let dmg = (12 + ctx.wave / 3).min(24);
        ctx.projectiles.push(
            Projectile::new(
                enemy.pos,
                aim * TANK_PROJ_SPEED,
                dmg,
                TANK_PROJ_TTL,
                "enemy",
                "bullet",
            )
            .with_source("tank"),
        );
        enemy.ai.burst_shots_left = enemy.ai.burst_shots_left.saturating_sub(1);
        if enemy.ai.burst_shots_left > 0 {
            let dir_to = safe_dir(perception.player_pos - enemy.pos, aim);
            let aim_pt = predict_target(
                enemy.pos,
                TANK_PROJ_SPEED,
                enemy,
                perception,
                skill,
                ctx.dt,
                ctx.room_radius,
                ctx.map_type,
                ctx.rng,
                0.35,
            );
            let follow_aim = safe_dir(aim_pt - enemy.pos, dir_to);
            enemy.ai.turret_dir = follow_aim;
            enemy.ai.sniper_aim = enemy.pos + follow_aim * TANK_RANGE;
            enemy.ai.sub_timer = 0.26;
            // Follow-up keeps its 0.26 s windup; windup_span makes attack_phase() start at 0.
            enemy.ai.windup_span = 0.26;
            refresh_windup_telegraph(
                ctx.lasers,
                ctx.next_id,
                &mut enemy.ai.telegraph_beam_id,
                enemy.pos,
                enemy.ai.sniper_aim,
                0.26,
            );
            return MoveIntent::hold();
        }
        enemy.attack_cd = (1.75 + ctx.rng.range_f32(0.0, 0.35)) / sustained_cd_scale(enemy);
        enemy.ai.sub_state = EnemySubState::None;
        return MoveIntent::hold();
    }
    if enemy.ai.brace_t.is_none() {
        enemy.ai.brace_t = Some(ctx.rng.range_f32(0.0, 0.9));
    }

    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));

    // Smoothly slew turret toward predicted player position at 90°/s * coordination.
    let desired_turret_pt = predict_target(
        enemy.pos,
        TANK_PROJ_SPEED,
        enemy,
        perception,
        skill,
        ctx.dt,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
        0.0,
    );
    let desired_turret = safe_dir(desired_turret_pt - enemy.pos, dir_to);
    let cur_turret = safe_dir(enemy.ai.turret_dir, dir_to);
    let dot = cur_turret.dot(desired_turret).clamp(-1.0, 1.0);
    let cross = cur_turret.x * desired_turret.y - cur_turret.y * desired_turret.x;
    let ang_diff = cross.atan2(dot);
    let max_turn = (90.0 * skill.coordination).to_radians() * ctx.dt.max(0.0);
    enemy.ai.turret_dir = if ang_diff.abs() <= max_turn {
        desired_turret
    } else {
        cur_turret
            .rotated_rad(ang_diff.signum() * max_turn)
            .normalized()
    };

    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.1);
    let dodge = dodge_player_projectiles(
        enemy,
        ctx.projectiles,
        75.0,
        2,
        false,
        ctx.dt,
        skill,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
    );

    let mut brace_t = (enemy.ai.brace_t.unwrap_or(0.0) - ctx.dt).max(0.0);
    enemy.ai.push_t = (enemy.ai.push_t - ctx.dt).max(0.0);
    let phalanx_cover = squad.has(SquadPermutation::PhalanxScreen) && squad.shooter_winding;
    if brace_t <= 0.0 && (d < 270.0 || phalanx_cover) {
        enemy.ai.push_t = 0.72;
        enemy.attack_cd = (enemy.attack_cd - 0.35).max(0.0);
        brace_t = 2.0 + ctx.rng.range_f32(0.0, 0.7);
    }
    enemy.ai.brace_t = Some(brace_t);

    let intent = if d > 105.0 {
        let (mv, speed_mult) = if enemy.ai.push_t > 0.0 {
            ((dir_to * 1.15 + sep * 0.4 + dodge * 0.35).normalized(), 1.0)
        } else {
            (
                (dir_to * 0.75 + sep * 0.6 + dodge * 0.55).normalized(),
                0.70,
            )
        };
        let move_dir = steer_clear_of_obstacles(enemy, mv, ctx.obstacles);
        if dodge.length_squared() > 1e-6 {
            MoveIntent::evade(move_dir, speed_mult)
        } else {
            MoveIntent::role(move_dir, speed_mult, None)
        }
    } else {
        MoveIntent::hold()
    };

    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0 && d < TANK_ENGAGE_RANGE && can_propose_attack(skill, perception) {
        director.propose(make_proposal(
            enemy_idx,
            enemy,
            1,
            TANK_ENGAGE_RANGE,
            d,
            perception,
            squad,
        ));
    }

    intent
}

/// Holds the shield between the player and its squad, and rushes a player who comes close.
#[allow(clippy::too_many_arguments)]
fn update_sentinel(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    const BASH_RANGE: f32 = 165.0;
    match enemy.ai.sub_state {
        EnemySubState::SentinelBashWindup => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.sub_timer <= 0.0 {
                remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
                enemy.ai.telegraph_beam_id = None;
                enemy.ai.sub_state = EnemySubState::SentinelBashing;
                enemy.ai.sub_timer = bulwark::BASH_S;
                enemy.bulwark.bash_hit = false;
            }
            return MoveIntent::hold();
        }
        EnemySubState::SentinelBashing => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.sub_timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::None;
                enemy.bulwark.open = bulwark::BASH_OPEN_S;
                enemy.attack_cd =
                    (4.2 + ctx.rng.range_f32(0.0, 0.8)) / sustained_cd_scale(enemy);
                return MoveIntent::hold();
            }
            let mult = bulwark::BASH_SPEED / enemy.speed.max(1.0);
            return MoveIntent::committed(enemy.ai.lunge_dir, mult);
        }
        _ => {}
    }
    // Recovering from a bash, or planted to cover a shooter.
    if enemy.bulwark.open > 0.0 || enemy.bulwark.plant > 0.0 {
        return MoveIntent::hold();
    }
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0
        && d < BASH_RANGE
        && bulwark::is_up(enemy)
        && perception.invulnerable_left <= 0.0
        && can_propose_attack(skill, perception)
    {
        director.propose(make_proposal(
            enemy_idx, enemy, 1, BASH_RANGE, d, perception, squad,
        ));
    }
    let sep = separation_inv_sq(enemy.pos, enemy.id, ctx.enemy_snaps, 44.0, 1.1);
    let dir = safe_dir(dvec, Vec2::new(1.0, 0.0));
    MoveIntent::role(steer_clear_of_obstacles(enemy, dir + sep * 0.5, ctx.obstacles), 1.0, None)
}

fn update_egg_sac(enemy: &mut Enemy, ctx: &mut BehaviorContext<'_>) {
    enemy.ai.hatch_timer -= ctx.dt;
    if enemy.ai.hatch_timer <= 0.0 {
        enemy.hp = -1;
        let radius = if early_wave(ctx.wave) { 28.0 } else { 34.0 };
        push_role_trap(ctx, acid_pool(enemy.pos, radius, "egg_sac"));
        let queued_non_boss = ctx
            .queued_spawns
            .iter()
            .filter(|spawn| !spawn.is_boss())
            .count();
        let hatch_count = 3.min(
            ctx.non_boss_spawn_cap
                .saturating_sub(ctx.live_non_boss_count.saturating_add(queued_non_boss)),
        );
        let child_radius = crate::sim::config::enemy_radius("swarm");
        let mut placements = Vec::with_capacity(hatch_count);
        for child_idx in 0..hatch_count {
            let base_angle = enemy.seed + child_idx as f32 * TAU / 3.0;
            let mut chosen = None;
            for attempt in 0..16 {
                let ring = enemy.radius + child_radius + 16.0 + (attempt / 4) as f32 * 22.0;
                let angle = base_angle + (attempt as f32) * (TAU / 12.0);
                let raw = enemy.pos + Vec2::new(angle.cos(), angle.sin()) * ring;
                let candidate =
                    clamp_entity_to_map(raw, ctx.room_radius, child_radius + 6.0, ctx.map_type);
                let overlaps_live =
                    ctx.spawn_snaps
                        .iter()
                        .any(|&(other_id, other_pos, other_radius)| {
                            other_id != enemy.id
                                && (candidate - other_pos).length_squared()
                                    < (child_radius + other_radius + 6.0).powi(2)
                        });
                let overlaps_queued = ctx.queued_spawns.iter().any(|other| {
                    (candidate - other.pos).length_squared()
                        < (child_radius + other.radius + 6.0).powi(2)
                });
                let overlaps_hatch = placements.iter().any(|pos: &Vec2| {
                    (candidate - *pos).length_squared() < (child_radius * 2.0 + 6.0).powi(2)
                });
                if !overlaps_live && !overlaps_queued && !overlaps_hatch {
                    chosen = Some(candidate);
                    break;
                }
            }
            let fallback_angle = base_angle + child_idx as f32 * 0.37;
            let fallback = enemy.pos
                + Vec2::new(fallback_angle.cos(), fallback_angle.sin())
                    * (enemy.radius + child_radius + 16.0);
            placements.push(chosen.unwrap_or_else(|| {
                clamp_entity_to_map(fallback, ctx.room_radius, child_radius + 6.0, ctx.map_type)
            }));
        }
        for pos in placements {
            let eid = *ctx.next_id;
            *ctx.next_id += 1;
            ctx.queued_spawns
                .push(Enemy::new(eid, pos, 12 + ctx.wave, 110.0, "swarm"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::ai_skill::ai_skill;
    use crate::sim::perception::WorldRect;

    #[test]
    fn predict_target_solves_quadratic_intercept_for_moving_target() {
        let mut enemy = Enemy::new(1, Vec2::ZERO, 50, 80.0, "ranged");
        let perception = Perception {
            player_pos: Vec2::new(200.0, 0.0),
            smoothed_vel: Vec2::new(0.0, 100.0),
            intent_vel: Vec2::new(0.0, 100.0),
            aim_dir: Vec2::new(1.0, 0.0),
            is_dashing: false,
            invulnerable_left: 0.0,
            boosting: false,
            hull_frac: 1.0,
            ultra_ready: false,
            on_screen_rect: WorldRect {
                min: Vec2::new(-800.0, -800.0),
                max: Vec2::new(800.0, 800.0),
            },
            breathing_room_left: 0.0,
        };
        let mut skill = ai_skill("hard", 20);
        skill.lead_quality = 1.0;
        skill.aim_jitter_deg = 0.0;
        let mut rng = SimRng::new(1);

        let pred = predict_target(
            Vec2::ZERO,
            200.0,
            &mut enemy,
            &perception,
            &skill,
            1.0 / 60.0,
            760.0,
            "circle",
            &mut rng,
            0.0,
        );
        // Moving perpendicular (+y at 100), intercept must lead +y accurately.
        assert!(pred.y > 90.0 && pred.y < 140.0);
        assert!((pred.x - 200.0).abs() < 1.0);
    }
}
