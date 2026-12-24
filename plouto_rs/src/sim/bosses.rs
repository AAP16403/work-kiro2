use std::f32::consts::{PI, TAU};

use crate::sim::ai_skill::AiSkill;
use crate::sim::behaviors::{
    append_trap_capped, cancel_attack_for_interrupt, predict_target, steer_clear_of_obstacles,
    BehaviorContext, SwarmMode,
};
use crate::sim::config::{
    BOSS_LASER_SWEEP_BASE_DEG, BOSS_LASER_SWEEP_PER_PHASE_DEG, BOSS_RAGE_COOLDOWN_MULT,
    BOSS_RAGE_EXTRA_PROJECTILES, BOSS_RAGE_HP_FRAC, DIAMOND_EXTENT_RATIO, DONUT_INNER_RATIO,
    MAP_CROSS, MAP_DONUT, MAX_ACTIVE_CONSTRUCTIONS, RAGE_BANNER_COLOR, RAGE_BANNER_TITLE,
};
use crate::sim::enemy::{
    boss_title, BossPersona, Enemy, EnemySubState, ABYSS_GAZE_TELEGRAPH, SWARMQUEEN_TELEGRAPH,
    TRAPMASTER_TELEGRAPH, WOMB_PULSE_TELEGRAPH,
};
use crate::sim::hazards::{
    ArenaCage, BossMeteor, GravityField, LaserBeam, PhalanxSpear, RefractionNode, ShockRing,
    ThunderLine, Trap,
};
use crate::sim::level::{difficulty_mods, make_summoned_enemy};
use crate::sim::layout::resolve_circle_obstacles;
use crate::sim::locomotion::route_point;
use crate::sim::math::{arena_inside, clamp_entity_to_map, perp, Vec2};
use crate::sim::perception::Perception;
use crate::sim::projectile::Projectile;
use crate::sim::steer::safe_dir;

pub const BRUTE_CHARGE_TIME: f32 = 1.15;
pub const BRUTE_FOLLOWUP_CHARGE_TIME: f32 = 0.68;
pub const BRUTE_FOLLOWUP_TELEGRAPH_TIME: f32 = 0.56;
pub const BRUTE_POUND_WINDUP: f32 = 0.55;
/// Impact to impact within a combo: a stride, then the fists go up for `BRUTE_POUND_RAISE`.
pub const BRUTE_POUND_GAP: f32 = 0.75;
pub const BRUTE_POUND_RAISE: f32 = 0.4;
pub const BRUTE_POUND_RADIUS: f32 = 95.0;
const BRUTE_POUND_STEP: f32 = 50.0;
pub const BRUTE_LEAP_RANGE: f32 = 250.0;
pub const BRUTE_LEAP_WINDUP: f32 = 0.5;
/// The landing marker stops following the player this long before takeoff.
pub const BRUTE_LEAP_LOCK: f32 = 0.25;
pub const BRUTE_LEAP_TIME: f32 = 0.65;
pub const BRUTE_LEAP_RADIUS: f32 = 125.0;
pub const BRUTE_STOMP_WINDUP: f32 = 0.5;
pub const BRUTE_CRASH_STUN: f32 = 1.4;
const BRUTE_CRASH_BREAK_FILL: f32 = 0.15;
const BRUTE_RECOVER_TIME: f32 = 0.8;
pub(crate) const BRUTE_MOLTEN: [u8; 3] = [255, 126, 34];
const FAULT_METEORS: i32 = 8;
pub const FAULT_RADIUS: f32 = 46.0;
/// Rubble shaken loose by a wall crash; wider than a fault eruption, which the renderer reads.
const CRASH_RUBBLE_RADIUS: f32 = 48.0;
const FAULT_SPACING: f32 = 62.0;
pub const MAX_SHOCK_RINGS: usize = 6;
pub const TRAPMASTER_SPIKE_RADIUS: f32 = 26.0;
const TRAPMASTER_SPIKE_PADDING: f32 = 32.0;
pub const ECLIPSE_GAP_HALF_WIDTH: f32 = 0.42;
/// Brood Matriarch and Origin Nexus: idle time between attacks per phase.
const PACE_GAP: [f32; 3] = [1.3, 1.0, 0.7];
/// The opening to punish after their biggest attack.
const PACE_PUNISH: [f32; 3] = [1.3, 1.15, 1.0];
const SILK_WARN: [f32; 3] = [0.8, 0.75, 0.6];
const SILK_TTL: f32 = 2.2;
const SILK_WIDTH: f32 = 30.0;
const SILK_FAN_DEG: f32 = 30.0;
const SHRIEK_WINDUP: [f32; 3] = [0.7, 0.65, 0.5];
/// Longer than the dash cooldown, so each ring can be dashed.
const SHRIEK_ECHO_DELAY: f32 = 1.6;
const SHRIEK_REACH: f32 = 560.0;
const ARTERY_WARN: [f32; 3] = [0.8, 0.7, 0.6];
/// Second, rotated set of artery spokes, this long after the first.
const ARTERY_ECHO: [f32; 3] = [0.0, 0.7, 0.55];
const ARTERY_SPOKES: i32 = 8;
const ARTERY_WIDTH: f32 = 22.0;
/// Systole: two meteor rings round the nexus; safe inside about 140 or beyond 400.
const SYSTOLE_RINGS: [f32; 2] = [215.0, 325.0];
const SYSTOLE_METEOR_RADIUS: f32 = 70.0;
const SYSTOLE_SPACING: f32 = 90.0;
const SYSTOLE_WARN: [f32; 3] = [1.2, 1.15, 1.05];
/// Diastole (phase II on): the safe heart of the systole erupts next.
const DIASTOLE_RADIUS: f32 = 170.0;
const DIASTOLE_WARN: [f32; 3] = [0.0, 0.75, 0.6];

// Storm Sovereign. Arrays are per phase.
const THUNDER_STALK: [f32; 3] = [1.35, 1.05, 0.80];
pub const THUNDERCLAP_WINDUP: [f32; 3] = [0.90, 0.75, 0.65];
const THUNDERCLAP_SPEED: f32 = 230.0;
const THUNDERCLAP_REACH: f32 = 480.0;
/// Longer than the dash cooldown, so one dash is ready for each ring.
const THUNDERCLAP_RING_GAP: f32 = 1.6;
const THUNDERCLAP_STRIKE_WARN: f32 = 1.2;
const THUNDERCLAP_STRIKE_RADIUS: f32 = 66.0;
/// First row warning, then one more row every `STORM_FRONT_ROW_DELAY`.
pub const STORM_FRONT_WARN: [f32; 3] = [0.95, 0.80, 0.65];
const STORM_FRONT_ROW_DELAY: f32 = 0.35;
/// Row offsets along the player's path. The first row sits where the player is heading.
const STORM_FRONT_ROWS: [f32; 4] = [0.0, 140.0, -140.0, 280.0];
pub const STORM_FRONT_RADIUS: f32 = 55.0;
pub const STORM_FRONT_SPACING: f32 = 100.0;
const STORM_FRONT_PUNISH: f32 = 0.85;

// Prisma Overlord. Arrays are per phase.
/// Pause on arrival at an anchor, and the longest flight to it.
const LASER_PAUSE: [f32; 3] = [0.40, 0.25, 0.15];
const LASER_FLIGHT: [f32; 3] = [0.80, 0.60, 0.45];
const LASER_PUNISH: f32 = 0.80;
pub const PRISM_WALL_WARN: [f32; 3] = [0.85, 0.75, 0.65];
const PRISM_WALL_TTL: [f32; 3] = [1.20, 1.40, 1.60];
pub const LENS_WARN: f32 = 0.85;
/// Extra warning for each later lens mark.
const LENS_STEP: f32 = 0.50;
pub const LENS_RADIUS: f32 = 56.0;
/// Keeps marks apart, so a player who stands still is under one of them only.
const LENS_SPACING: f32 = 125.0;

/// Forge Warden rest between attacks, by phase.
const TRAPMASTER_GAP: [f32; 3] = [1.1, 0.8, 0.6];
/// Punish window after a chained Slag Lane (phases II and III).
const TRAPMASTER_PUNISH: f32 = 1.15;
/// SLAG LANE: meteors laid along the player's orbit, ahead of their movement.
pub const SLAG_LANE_RADIUS: f32 = 50.0;
const SLAG_LANE_SPACING: f32 = 75.0;
pub const SLAG_LANE_WARN: f32 = 0.9;
/// The follow-up lanes sit this far inside / outside the first and land this much later.
const SLAG_LANE_OFFSET: f32 = 110.0;
const SLAG_LANE_STAGGER: f32 = 0.65;
/// ANVIL RING: a forge shockwave to dash through.
const ANVIL_WINDUP: f32 = 0.7;
const ANVIL_RING_SPEED: f32 = 240.0;
const ANVIL_RING_REACH: f32 = 560.0;

/// Eclipse Archon rest and reposition time between attacks, by phase.
const ECLIPSE_GAP: [f32; 3] = [0.8, 0.55, 0.4];
const ECLIPSE_ESCAPE: [f32; 3] = [0.55, 0.45, 0.35];
/// Punish window after the NIGHTFALL chain.
const ECLIPSE_PUNISH: f32 = 1.2;
/// NIGHTFALL: the ground the player is heading into falls dark.
pub const NIGHT_RADIUS: f32 = 72.0;
const NIGHT_SPACING: f32 = 100.0;
/// The dark starts this far behind the player, so they must turn back to leave it.
const NIGHT_EDGE: f32 = 40.0;
const NIGHT_WARN: [f32; 3] = [1.2, 1.05, 0.95];
/// Sunfall steps: meteors dropped where the player is about to be.
pub const SUNFALL_RADIUS: f32 = 60.0;
const SUNFALL_WARN: [f32; 3] = [0.8, 0.75, 0.7];
const CORONA_RING_SPEED: f32 = 250.0;
const CORONA_RING_REACH: f32 = 640.0;

/// One beat of an Eclipse Archon chain.
#[derive(Debug, Clone, Copy)]
enum EclipsePart {
    Night,
    Ring,
    Step,
    Fan,
}

const CHAIN_NIGHTFALL: i32 = 0;
const CHAIN_CORONA: i32 = 1;
const CHAIN_SUNFALL: i32 = 2;

/// (seconds into the chain, part) for each chain and phase.
fn eclipse_chain(chain: i32, phase: i32) -> &'static [(f32, EclipsePart)] {
    use EclipsePart::{Fan, Night, Ring, Step};
    match (chain, phase) {
        (CHAIN_NIGHTFALL, 0) => &[(0.0, Night)],
        (CHAIN_NIGHTFALL, 1) => &[(0.0, Night), (1.25, Night), (2.3, Fan)],
        (CHAIN_NIGHTFALL, _) => &[
            (0.0, Night),
            (1.1, Night),
            (2.15, Ring),
            (2.75, Step),
            (3.1, Step),
            (3.7, Fan),
        ],
        (CHAIN_CORONA, 0) => &[(0.0, Ring)],
        (CHAIN_CORONA, 1) => &[(0.0, Ring), (0.55, Step), (0.95, Step), (1.5, Fan)],
        (CHAIN_CORONA, _) => &[
            (0.0, Ring),
            (0.45, Step),
            (0.8, Step),
            (1.45, Night),
            (2.3, Fan),
            (2.7, Step),
            (3.05, Step),
            (3.6, Night),
        ],
        (_, 1) => &[(0.0, Step), (0.4, Step)],
        _ => &[(0.0, Step), (0.35, Step), (0.9, Fan)],
    }
}

fn push_meteor(
    enemy: &Enemy,
    ctx: &mut BehaviorContext<'_>,
    pos: Vec2,
    radius: f32,
    damage: i32,
    warn: f32,
    color: [u8; 3],
) {
    if !arena_inside(pos, ctx.room_radius, ctx.map_type) {
        return;
    }
    ctx.boss_meteors.push(BossMeteor {
        owner_id: enemy.id,
        source: enemy.behavior.clone(),
        pos,
        radius,
        damage,
        warn_total: warn,
        warn_left: warn,
        color,
    });
}

/// Lays the SLAG LANE and returns how long until its last meteor lands.
fn lay_slag_lane(
    enemy: &Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    difficulty: &str,
) -> f32 {
    let phase = enemy.ai.phase;
    let rel = perception.player_pos - enemy.pos;
    let dist = rel.length().max(120.0);
    let bearing = rel.y.atan2(rel.x);
    let heading = if rel.x * perception.smoothed_vel.y - rel.y * perception.smoothed_vel.x < 0.0 {
        -1.0
    } else {
        1.0
    };
    let dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.2, 24);
    let inner = if dist > 200.0 {
        -SLAG_LANE_OFFSET
    } else {
        SLAG_LANE_OFFSET
    };
    let offsets: &[f32] = match phase {
        0 => &[0.0],
        1 => &[0.0, inner],
        _ => &[0.0, -SLAG_LANE_OFFSET, SLAG_LANE_OFFSET],
    };
    let mut last = SLAG_LANE_WARN;
    for &offset in offsets {
        let r = dist + offset;
        if r < 60.0 {
            continue;
        }
        let warn = if offset == 0.0 {
            SLAG_LANE_WARN
        } else {
            SLAG_LANE_WARN + SLAG_LANE_STAGGER
        };
        last = last.max(warn);
        for i in -2..(5 + phase) {
            let a = bearing + heading * i as f32 * (SLAG_LANE_SPACING / r);
            let pos = enemy.pos + Vec2::new(a.cos(), a.sin()) * r;
            push_meteor(enemy, ctx, pos, SLAG_LANE_RADIUS, dmg, warn, BRUTE_MOLTEN);
        }
    }
    last
}

fn eclipse_part(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
    part: EclipsePart,
) {
    let phase = enemy.ai.phase.clamp(0, 2);
    let tier = phase as usize;
    let away = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
    match part {
        EclipsePart::Night => {
            let mut n = if perception.smoothed_vel.length() > 40.0 {
                perception.smoothed_vel.normalized()
            } else {
                away
            };
            // Never put the only way out through the arena wall.
            let exit = perception.player_pos - n * (NIGHT_EDGE + NIGHT_RADIUS + 40.0);
            if !arena_inside(exit, ctx.room_radius, ctx.map_type) {
                n = -n;
            }
            let side = perp(n);
            let dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.18, 25);
            for row in 0..3 {
                let along = row as f32 * NIGHT_SPACING - NIGHT_EDGE;
                for col in 0..6 {
                    let across = (col as f32 - 2.5) * NIGHT_SPACING;
                    let pos = perception.player_pos + n * along + side * across;
                    let warn = NIGHT_WARN[tier];
                    push_meteor(enemy, ctx, pos, NIGHT_RADIUS, dmg, warn, [120, 90, 220]);
                }
            }
        }
        EclipsePart::Ring => {
            let dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.18, 25);
            let ring = ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, CORONA_RING_REACH, dmg)
                .with_speed(CORONA_RING_SPEED)
                .with_color([110, 235, 220]);
            push_shock_ring(ctx.shock_rings, ring);
        }
        EclipsePart::Step => {
            let warn = SUNFALL_WARN[tier];
            let pos = clamp_entity_to_map(
                perception.player_pos + perception.smoothed_vel * warn,
                ctx.room_radius,
                16.0,
                ctx.map_type,
            );
            let dmg = boss_damage(difficulty, ctx.wave, 10.0, 0.16, 22);
            push_meteor(enemy, ctx, pos, SUNFALL_RADIUS, dmg, warn, [255, 214, 110]);
        }
        EclipsePart::Fan => {
            let pred = boss_predict_target(enemy, 245.0, 0.9, 0.15, perception, skill, ctx);
            fire_fan(
                ctx.projectiles,
                enemy.pos,
                safe_dir(pred - enemy.pos, away),
                rage_volley(enemy, 5 + phase),
                52.0,
                245.0,
                boss_damage(difficulty, ctx.wave, 6.0, 0.12, 16),
                2.6,
                "plasma",
                &enemy.behavior,
            );
        }
    }
}

fn start_eclipse_chain(enemy: &mut Enemy, chain: i32, lead_in: f32) {
    enemy.ai.sub_state = if chain == CHAIN_NIGHTFALL {
        EnemySubState::EclipseNightfall
    } else {
        EnemySubState::EclipseCorona
    };
    enemy.ai.volley_mode = chain;
    enemy.ai.burst_left = 0;
    // Negative while winding up; counts up through the beats.
    enemy.ai.sub_timer = -lead_in;
}

/// Signed per-volley rotation (radians) applied to Eclipse Archon's safe opening in later phases.
pub fn eclipse_safe_step_rad(enemy: &Enemy) -> f32 {
    let step = match enemy.ai.phase {
        0 => 0.0,
        1 => 0.34,
        _ => 0.38,
    };
    if enemy.ai.volley_mode == 1
        || (enemy.ai.volley_mode == 0 && enemy.ai.persona == BossPersona::Cautious)
    {
        -step
    } else {
        step
    }
}

/// World-space angle (radians) of Eclipse Archon's safe opening for the given burst volley index.
/// Mode 2 (return sweep) advances on volley 1 and returns cleanly to the opening wedge on volley 2+.
pub fn eclipse_safe_angle(enemy: &Enemy, volley: i32) -> f32 {
    let base_dir = safe_dir(enemy.ai.charge_dir, Vec2::new(1.0, 0.0));
    let steps = if enemy.ai.volley_mode == 2 {
        match volley.rem_euclid(3) {
            1 => 1.0,
            _ => 0.0,
        }
    } else {
        volley as f32
    };
    base_dir.y.atan2(base_dir.x) + steps * eclipse_safe_step_rad(enemy)
}

pub fn abyss_fan_half_angle(enemy: &Enemy) -> f32 {
    match enemy.ai.phase {
        0 => 36.0,
        1 => 42.0,
        _ if enemy.ai.volley_mode == 1 => 35.0,
        _ => 28.0,
    }
}

/// Arena-safe spike position shared by the Forge Warden simulation and its warning marks.
pub fn trapmaster_spike_position(
    center: Vec2,
    base_angle: f32,
    index: usize,
    count: usize,
    ring_radius: f32,
    room_radius: f32,
    map_type: &str,
) -> Vec2 {
    let count = count.max(1);
    let angle = base_angle + (index as f32 / count as f32) * TAU;
    let raw = center + Vec2::new(angle.cos(), angle.sin()) * ring_radius;
    clamp_entity_to_map(raw, room_radius, TRAPMASTER_SPIKE_PADDING, map_type)
}

/// Horseshoe or linear barricade spike position for Forge Warden's reworked arena sculpting.
pub fn trapmaster_sculpted_spike_position(
    center: Vec2,
    base_angle: f32,
    volley_mode: i32,
    index: usize,
    count: usize,
    ring_radius: f32,
    room_radius: f32,
    map_type: &str,
) -> Vec2 {
    let count = count.max(1);
    if volley_mode == 1 {
        // Linear barricade perpendicular to player movement heading.
        let dir = Vec2::new(base_angle.cos(), base_angle.sin());
        let side = perp(dir);
        let centered = index as f32 - (count - 1) as f32 * 0.5;
        let raw = center + dir * 48.0 + side * (centered * 64.0);
        return clamp_entity_to_map(raw, room_radius, TRAPMASTER_SPIKE_PADDING, map_type);
    }
    // Horseshoe cage: leaves a deliberate 110° open mouth along `base_angle` where the Forge Fan fires.
    let open_half = 55.0_f32.to_radians();
    let span = TAU - open_half * 2.0;
    let frac = if count == 1 {
        0.5
    } else {
        index as f32 / (count - 1) as f32
    };
    let angle = base_angle + open_half + frac * span;
    let raw = center + Vec2::new(angle.cos(), angle.sin()) * ring_radius;
    clamp_entity_to_map(raw, room_radius, TRAPMASTER_SPIKE_PADDING, map_type)
}

#[derive(Debug, Clone)]
pub struct BossRageBanner {
    pub title: &'static str,
    pub subtitle: String,
    pub color: [u8; 3],
}

/// The single transition result consumed by banners and encounter state.
/// A phase change cancels an unlaunched action, preserves already released
/// hazards with their existing warning, and gives the boss a short reset.
#[derive(Debug, Clone)]
pub struct BossTransition {
    pub previous_phase: i32,
    pub phase: i32,
    pub phase_changed: bool,
    pub rage_banner: Option<BossRageBanner>,
}

pub const BOSS_PHASE_RECOVERY_SECONDS: f32 = 0.35;

pub fn is_raged(enemy: &Enemy) -> bool {
    enemy.ai.rage
}

pub fn update_boss_rage(enemy: &mut Enemy) -> Option<BossRageBanner> {
    if enemy.ai.rage {
        return None;
    }
    let max_hp = enemy.ai.boss_max_hp.max(enemy.hp).max(1);
    if (enemy.hp as f32) / (max_hp as f32) > BOSS_RAGE_HP_FRAC {
        return None;
    }
    enemy.ai.rage = true;
    if enemy.attack_cd > 0.0 {
        enemy.attack_cd *= BOSS_RAGE_COOLDOWN_MULT;
    }
    Some(BossRageBanner {
        title: RAGE_BANNER_TITLE,
        subtitle: format!("{}  -  ATTACKS QUICKEN", boss_title(&enemy.behavior)),
        color: RAGE_BANNER_COLOR,
    })
}

pub fn rage_cooldown(enemy: &Enemy, seconds: f32) -> f32 {
    if is_raged(enemy) {
        seconds * BOSS_RAGE_COOLDOWN_MULT
    } else {
        seconds
    }
}

pub fn rage_volley(enemy: &Enemy, count: i32) -> i32 {
    if is_raged(enemy) {
        count + BOSS_RAGE_EXTRA_PROJECTILES
    } else {
        count
    }
}

pub fn brute_charge_speed(speed: f32, phase: i32) -> f32 {
    let mut s = speed * 2.85;
    if phase >= 1 {
        s *= 1.08;
    }
    if phase >= 2 {
        s *= 1.05;
    }
    s
}

pub fn brute_charge_time(enemy: &Enemy) -> f32 {
    if enemy.ai.volley_mode >= 2 {
        BRUTE_FOLLOWUP_CHARGE_TIME
    } else if enemy.ai.phase >= 2 {
        BRUTE_CHARGE_TIME * 0.80
    } else {
        BRUTE_CHARGE_TIME
    }
}

pub fn brute_charge_windup_time(enemy: &Enemy) -> f32 {
    if enemy.ai.volley_mode >= 2 {
        BRUTE_FOLLOWUP_TELEGRAPH_TIME
    } else {
        0.72
    }
}

/// Direction and drawn length of the brute's telegraphed charge, or None outside its telegraph.
pub fn brute_charge_lane(enemy: &Enemy, room_radius: f32, map_type: &str) -> Option<(Vec2, f32)> {
    if enemy.ai.sub_state != EnemySubState::BruteTelegraph {
        return None;
    }
    let dir = enemy.ai.charge_dir.normalized();
    if dir.length_squared() <= 1e-9 {
        return None;
    }
    let reach = brute_charge_speed(enemy.speed, enemy.ai.phase) * brute_charge_time(enemy);
    let wall_pad = enemy.radius + 6.0;
    let inside_playable = |pt: Vec2| {
        let clamped = clamp_entity_to_map(pt, room_radius, wall_pad, map_type);
        (clamped - pt).length_squared() <= 1e-3
    };
    let sample_count = (reach / 20.0).ceil().clamp(1.0, 128.0) as usize;
    let mut low = 0.0;
    let mut high = reach;
    let mut found_boundary = false;
    for sample in 1..=sample_count {
        let distance = reach * sample as f32 / sample_count as f32;
        if !inside_playable(enemy.pos + dir * distance) {
            high = distance;
            low = reach * (sample - 1) as f32 / sample_count as f32;
            found_boundary = true;
            break;
        }
    }
    if !found_boundary {
        return Some((dir, reach));
    }
    for _ in 0..20 {
        let middle = (low + high) * 0.5;
        if inside_playable(enemy.pos + dir * middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some((dir, low.max(0.0)))
}

fn append_trap_pair_capped(traps: &mut Vec<Trap>, first: Trap, second: Trap) -> bool {
    if traps.len().saturating_add(2) > MAX_ACTIVE_CONSTRUCTIONS {
        return false;
    }
    traps.push(first);
    traps.push(second);
    true
}

fn boss_init(enemy: &mut Enemy) {
    if enemy.ai.boss_initialized {
        return;
    }
    enemy.ai.boss_initialized = true;
    enemy.ai.boss_max_hp = enemy.hp.max(enemy.max_hp);
    let personas = [
        BossPersona::Aggressive,
        BossPersona::Cautious,
        BossPersona::Trickster,
    ];
    let idx = ((enemy.seed * 1000.0) as usize) % personas.len();
    enemy.ai.persona = personas[idx];
    enemy.ai.phase = 0;
    enemy.ai.gun_idx = 0;
}

fn boss_phase(enemy: &Enemy) -> i32 {
    let max_hp = enemy.ai.boss_max_hp.max(1);
    let r = enemy.hp as f32 / max_hp as f32;
    if r > 0.66 {
        0
    } else if r > 0.33 {
        1
    } else {
        2
    }
}

pub(crate) fn boss_damage(difficulty: &str, wave: i32, base: f32, wave_scale: f32, cap: i32) -> i32 {
    let mult = difficulty_mods(difficulty).hp;
    let dmg = (base + (wave as f32) * wave_scale) * mult;
    (dmg.round() as i32).clamp(1, cap)
}

fn boss_cd(difficulty: &str, base: f32, phase: i32, floor: f32, persona: BossPersona) -> f32 {
    let mut cd = base;
    if phase == 1 {
        cd *= 0.94;
    } else if phase >= 2 {
        cd *= 0.86;
    }
    match persona {
        BossPersona::Aggressive => cd *= 0.94,
        BossPersona::Cautious => cd *= 1.05,
        BossPersona::Trickster => {}
    }
    match difficulty.to_ascii_lowercase().as_str() {
        "easy" => cd *= 1.12,
        "hard" => cd *= 0.94,
        _ => {}
    }
    cd.max(floor)
}

fn boss_adds_cap(max_enemies: usize, bonus: usize) -> usize {
    (max_enemies + bonus).clamp(max_enemies + 1, max_enemies + 4)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_fan(
    projectiles: &mut Vec<Projectile>,
    origin: Vec2,
    aim: Vec2,
    count: i32,
    spread_deg: f32,
    speed: f32,
    damage: i32,
    ttl: f32,
    ptype: &str,
    source: &str,
) {
    let n = count.max(1);
    if n == 1 {
        projectiles.push(
            Projectile::new(origin, aim * speed, damage, ttl, "enemy", ptype).with_source(source),
        );
        return;
    }
    let step = spread_deg / (n - 1) as f32;
    let start = -spread_deg * 0.5;
    for i in 0..n {
        let d = aim.rotated_deg(start + step * i as f32);
        projectiles.push(
            Projectile::new(origin, d * speed, damage, ttl, "enemy", ptype).with_source(source),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_ring(
    projectiles: &mut Vec<Projectile>,
    origin: Vec2,
    count: i32,
    speed: f32,
    damage: i32,
    ttl: f32,
    start_deg: f32,
    ptype: &str,
    source: &str,
) {
    let n = count.max(3);
    let step = 360.0 / n as f32;
    for i in 0..n {
        let a = (start_deg + (i as f32) * step).to_radians();
        let d = Vec2::new(a.cos(), a.sin());
        projectiles.push(
            Projectile::new(origin, d * speed, damage, ttl, "enemy", ptype).with_source(source),
        );
    }
}

/// Arena-routed boss steering helper that navigates cleanly around Donut pits and Cross corners.
pub(crate) fn boss_move_toward(
    enemy: &mut Enemy,
    target: Vec2,
    speed_mult: f32,
    ctx: &BehaviorContext<'_>,
) {
    let pad = enemy.radius + 6.0;
    let wp = route_point(
        enemy.pos,
        target,
        ctx.map_type,
        ctx.room_radius,
        pad,
        enemy.spawn_index,
    );
    let desired = safe_dir(wp - enemy.pos, Vec2::new(1.0, 0.0));
    let move_dir = steer_clear_of_obstacles(enemy, desired, ctx.obstacles);
    enemy.vel = move_dir * (enemy.speed * speed_mult);
    enemy.pos = clamp_entity_to_map(
        enemy.pos + enemy.vel * ctx.dt,
        ctx.room_radius,
        pad,
        ctx.map_type,
    );
}

/// Skill-aware boss intercept predictor that ignores player dash spikes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn boss_predict_target(
    enemy: &mut Enemy,
    proj_speed: f32,
    max_lead_s: f32,
    jitter_scale: f32,
    perception: &Perception,
    skill: &AiSkill,
    ctx: &mut BehaviorContext<'_>,
) -> Vec2 {
    let pred = predict_target(
        enemy.pos,
        proj_speed,
        enemy,
        perception,
        skill,
        ctx.dt,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
        jitter_scale,
    );
    let lead_vec = pred - perception.player_pos;
    let max_dist = (perception.smoothed_vel.length().max(120.0)) * max_lead_s.max(0.0);
    let clamped_lead = if lead_vec.length() > max_dist && lead_vec.length() > 1e-4 {
        perception.player_pos + lead_vec.normalized() * max_dist
    } else {
        pred
    };
    clamp_entity_to_map(clamped_lead, ctx.room_radius, 14.0, ctx.map_type)
}

/// Where a player who keeps circling the boss will be after `t` seconds.
fn orbit_lead(boss: Vec2, player: Vec2, vel: Vec2, t: f32, ctx: &BehaviorContext<'_>) -> Vec2 {
    let rel = player - boss;
    let dist = rel.length();
    if dist < 1.0 || vel.length_squared() < 30.0_f32.powi(2) {
        return player;
    }
    let out = rel / dist;
    let turn = (out.x * vel.y - out.y * vel.x) / dist * t;
    let reach = (dist + vel.dot(out) * t).max(60.0);
    let lead = boss + out.rotated_deg(turn.to_degrees()) * reach;
    clamp_entity_to_map(lead, ctx.room_radius, 14.0, ctx.map_type)
}

fn strike_zone(
    enemy: &Enemy,
    pos: Vec2,
    radius: f32,
    damage: i32,
    warn: f32,
    color: [u8; 3],
) -> BossMeteor {
    BossMeteor {
        owner_id: enemy.id,
        source: enemy.behavior.clone(),
        pos,
        radius,
        damage,
        warn_total: warn,
        warn_left: warn,
        color,
    }
}

fn phase_value(table: [f32; 3], phase: i32) -> f32 {
    table[phase.clamp(0, 2) as usize]
}

/// Idle time before the next Matriarch or Nexus attack.
fn pace_gap(enemy: &Enemy, difficulty: &str) -> f32 {
    let base = phase_value(PACE_GAP, enemy.ai.phase);
    rage_cooldown(enemy, boss_cd(difficulty, base, 0, 0.45, enemy.ai.persona))
}

/// Cancel unlaunched phase-bound boss hazards on phase shift while preserving
/// already-committed projectiles and warning-paired ground pulses.
pub fn cancel_boss_hazards_on_interrupt(enemy: &Enemy, ctx: &mut BehaviorContext<'_>) {
    let oid = enemy.id;
    ctx.arena_cages.retain(|c| c.owner_id != oid);
    ctx.boss_meteors.retain(|m| m.owner_id != oid);
    ctx.shock_rings.retain(|r| r.owner_id != oid);
    ctx.phalanx_spears
        .retain(|s| s.owner_id != oid || s.launched);
    ctx.refraction_nodes.retain(|n| n.owner_id != oid);
    ctx.gravity_fields.retain(|g| g.owner_id != oid);
}

#[allow(clippy::too_many_arguments)]
pub fn update_boss_enemy(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
    max_enemies: usize,
    total_live_enemies: usize,
    non_boss_count: usize,
    egg_sac_count: usize,
    thunders: &mut Vec<ThunderLine>,
) -> BossTransition {
    boss_init(enemy);
    let previous_phase = enemy.ai.phase;
    let new_phase = boss_phase(enemy);
    let phase_changed = previous_phase != new_phase;
    if phase_changed {
        enemy.ai.phase = new_phase;
        cancel_attack_for_interrupt(enemy, ctx.lasers, BOSS_PHASE_RECOVERY_SECONDS);
        cancel_boss_hazards_on_interrupt(enemy, ctx);
        // The new phase opens with its own signature.
        enemy.ai.signature = None;
        enemy.ai.signature_cd = -1.0;
    }
    let rage_banner = update_boss_rage(enemy);
    let transition = BossTransition {
        previous_phase,
        phase: enemy.ai.phase,
        phase_changed,
        rage_banner,
    };

    if phase_changed {
        enemy.ai.boss_phase_recovery_left = BOSS_PHASE_RECOVERY_SECONDS;
        enemy.attack_cd = enemy.attack_cd.max(BOSS_PHASE_RECOVERY_SECONDS);
        return transition;
    }
    if enemy.ai.boss_phase_recovery_left > 0.0 {
        enemy.ai.boss_phase_recovery_left =
            (enemy.ai.boss_phase_recovery_left - ctx.dt.max(0.0)).max(0.0);
        enemy.vel = Vec2::ZERO;
        if enemy.ai.boss_phase_recovery_left > 0.0 {
            return transition;
        }
    }

    if crate::sim::signature::update_signature(enemy, ctx, difficulty, thunders) {
        return transition;
    }

    match enemy.behavior.as_str() {
        "boss_thunder" => update_boss_thunder(enemy, ctx, perception, skill, difficulty, thunders),
        "boss_laser" => update_boss_laser(enemy, ctx, perception, skill, difficulty),
        "boss_trapmaster" => update_boss_trapmaster(
            enemy,
            ctx,
            perception,
            skill,
            difficulty,
            max_enemies,
            total_live_enemies,
        ),
        "boss_swarmqueen" => update_boss_swarmqueen(
            enemy,
            ctx,
            perception,
            skill,
            difficulty,
            max_enemies,
            non_boss_count,
            egg_sac_count,
            thunders,
        ),
        "boss_brute" => update_boss_brute(enemy, ctx, perception, skill, difficulty),
        "boss_abyss_gaze" => update_boss_abyss_gaze(enemy, ctx, perception, skill, difficulty),
        "boss_womb_core" => {
            update_boss_womb_core(enemy, ctx, perception, skill, difficulty, thunders)
        }
        "boss_eclipse_archon" => {
            update_boss_eclipse_archon(enemy, ctx, perception, skill, difficulty)
        }
        _ => {}
    }
    transition
}

// ============================================================================
// WAVE 5 — STORM SOVEREIGN (`boss_thunder`)
// Rework: Multi-Blink Electric Tripwire + Converging Thunder Cross-Cage + P3 Spiral Storm Surge
// ============================================================================
pub const THUNDER_CAGE_WINDUP: f32 = 0.72;

#[derive(Clone, Copy)]
pub struct ThunderCageLane {
    pub start: Vec2,
    pub end: Vec2,
    pub warn: f32,
    pub crosscut: bool,
}

pub fn thunder_cage_lanes(
    enemy: &Enemy,
    room_radius: f32,
) -> impl Iterator<Item = ThunderCageLane> + '_ {
    let aim = safe_dir(enemy.ai.charge_dir, Vec2::new(1.0, 0.0));
    let center = enemy.ai.move_target;
    let dir = if enemy.ai.volley_mode == 1 {
        aim.perp()
    } else {
        aim
    };
    let side = dir.perp();
    let inward = if center.dot(side) > 0.0 { -1.0 } else { 1.0 };
    let span = room_radius * 2.4 + center.length();
    // Scale the cage width with the arena. Keep the first rail on the locked
    // target and place the other rails inward when the player is at the rim.
    let (parallel, cuts): (&[f32], &[f32]) = match enemy.ai.phase {
        0 => (&[0.0, 0.56], &[0.0]),
        1 => (&[0.0, 0.36, 0.76], &[0.0]),
        _ => (&[0.0, 0.30, 0.60, 0.90], &[-0.19, 0.19]),
    };
    parallel
        .iter()
        .map(move |&offset| {
            let anchor = center + side * (offset * room_radius * inward);
            ThunderCageLane {
                start: anchor - dir * span,
                end: anchor + dir * span,
                warn: 0.18,
                crosscut: false,
            }
        })
        .chain(cuts.iter().enumerate().map(move |(i, &offset)| {
            let anchor = center + dir * (offset * room_radius);
            ThunderCageLane {
                start: anchor - side * span,
                end: anchor + side * span,
                warn: 0.46 + i as f32 * 0.42,
                crosscut: true,
            }
        }))
}

pub fn thunder_cage_fan(enemy: &Enemy, room_radius: f32, wave: i32) -> (i32, f32, f32, f32) {
    let spread = [72.0, 90.0, 108.0][enemy.ai.phase.clamp(0, 2) as usize];
    let speed = 210.0 + wave as f32 * 1.5;
    let reach = room_radius * 1.5 + enemy.pos.length() + 24.0;
    (
        rage_volley(enemy, 3 + enemy.ai.phase),
        spread,
        speed,
        reach / speed,
    )
}

pub fn thunder_tripwire_segments(enemy: &Enemy) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    let anchors = &enemy.ai.summon_targets[..(enemy.ai.summon_target_count as usize).min(3)];
    anchors
        .iter()
        .copied()
        .zip(
            anchors
                .iter()
                .copied()
                .skip(1)
                .chain(std::iter::once(enemy.pos)),
        )
        .filter(|&(start, end)| (end - start).length_squared() > 36.0_f32.powi(2))
}

fn pick_thunder_blink_target(
    enemy: &Enemy,
    player_pos: Vec2,
    ctx: &mut BehaviorContext<'_>,
) -> Vec2 {
    let pad = enemy.radius + 6.0;
    let mut best = enemy.pos;
    let mut best_score = f32::NEG_INFINITY;
    for _ in 0..10 {
        let ang = ctx.rng.range_f32(0.0, TAU);
        let dist = ctx
            .rng
            .range_f32(215.0, (ctx.room_radius * 0.56).max(270.0));
        let raw = player_pos + Vec2::new(ang.cos(), ang.sin()) * dist;
        let cand = clamp_entity_to_map(raw, ctx.room_radius, pad, ctx.map_type);
        let dp = (cand - player_pos).length();
        let d_self = (cand - enemy.pos).length();
        let score = d_self.min(280.0) - (dp - 270.0).abs() * 0.9;
        if score > best_score {
            best_score = score;
            best = cand;
        }
    }
    best
}

fn update_boss_thunder(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
) {
    let phase = enemy.ai.phase;
    let persona = enemy.ai.persona;

    if enemy.ai.sub_state == EnemySubState::None {
        enemy.ai.sub_state = EnemySubState::ThunderStalk;
        enemy.ai.sub_timer = if phase == 0 { 0.8 } else { 0.48 };
    }
    let phase_idx = phase.clamp(0, 2) as usize;
    let stalk = rage_cooldown(
        enemy,
        boss_cd(difficulty, THUNDER_STALK[phase_idx], phase, 0.6, persona),
    );
    enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
    let timer = enemy.ai.sub_timer;

    match enemy.ai.sub_state {
        EnemySubState::ThunderStalk => {
            let dir_to = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
            let side = if enemy.seed > PI { 1.0 } else { -1.0 };
            let orbit_pt = perception.player_pos + perp(dir_to) * (side * 240.0);
            boss_move_toward(enemy, orbit_pt, 0.65, ctx);
            if timer <= 0.0 {
                enemy.vel = Vec2::ZERO;
                // 0 cage, 1 tripwire, 2 spiral (phase III), 3 thunderclap, 4 storm front
                let cycle: &[usize] = if phase >= 2 {
                    &[0, 1, 2, 3, 4]
                } else {
                    &[0, 1, 3, 4]
                };
                let cycle_len = cycle.len();
                let move_roll = cycle[enemy.ai.gun_idx % cycle_len];
                let rotation = (enemy.ai.gun_idx / cycle_len) % 2;
                enemy.ai.gun_idx += 1;
                if move_roll == 1 {
                    // Move 1: Multi-Blink Electric Tripwire (2 blinks P1, 3 blinks P2/P3)
                    enemy.ai.burst_left = if phase == 0 { 2 } else { 3 };
                    enemy.ai.summon_target_count = 0;
                    enemy.ai.volley_mode = 0;
                    enemy.ai.sub_state = EnemySubState::ThunderTeleportOut;
                    enemy.ai.sub_timer = 0.34;
                } else if move_roll == 0 {
                    // Move 2: Converging Thunder Cross-Cage
                    let pred = if perception.smoothed_vel.length_squared() < 30.0_f32.powi(2) {
                        perception.player_pos
                    } else {
                        boss_predict_target(enemy, 320.0, 0.38, 0.25, perception, skill, ctx)
                    };
                    enemy.ai.move_target = pred;
                    enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
                    enemy.ai.volley_mode = rotation as i32;
                    enemy.ai.sub_state = EnemySubState::ThunderCageWindup;
                    enemy.ai.sub_timer = THUNDER_CAGE_WINDUP;
                } else if move_roll == 3 {
                    enemy.ai.sub_state = EnemySubState::ThunderClapWindup;
                    enemy.ai.sub_timer = THUNDERCLAP_WINDUP[phase_idx];
                } else if move_roll == 4 {
                    let last_warn = storm_front(enemy, ctx, perception, difficulty);
                    enemy.ai.sub_state = EnemySubState::ThunderStormFront;
                    enemy.ai.sub_timer = last_warn + STORM_FRONT_PUNISH;
                } else {
                    // Move 3 (P3): Spiral Storm Surge
                    enemy.ai.burst_left = 1;
                    enemy.ai.summon_target_count = 0;
                    enemy.ai.volley_mode = 2;
                    enemy.ai.sub_state = EnemySubState::ThunderTeleportOut;
                    enemy.ai.sub_timer = 0.36;
                }
            }
        }
        EnemySubState::ThunderTeleportOut => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                // Record blink origin for Tripwire tether before jumping
                if enemy.ai.volley_mode == 0 && (enemy.ai.summon_target_count as usize) < 3 {
                    let slot = enemy.ai.summon_target_count as usize;
                    enemy.ai.summon_targets[slot] = enemy.pos;
                    enemy.ai.summon_target_count += 1;
                }
                let target = if enemy.ai.volley_mode == 2 {
                    let mid = if ctx.map_type == MAP_DONUT {
                        Vec2::new(0.0, -(ctx.room_radius * 0.64))
                    } else {
                        Vec2::ZERO
                    };
                    clamp_entity_to_map(mid, ctx.room_radius, enemy.radius + 6.0, ctx.map_type)
                } else {
                    pick_thunder_blink_target(enemy, perception.player_pos, ctx)
                };
                enemy.pos = target;
                enemy.prev_pos = enemy.pos;
                enemy.ai.sub_state = EnemySubState::ThunderTeleportIn;
                enemy.ai.sub_timer = 0.22;
            }
        }
        EnemySubState::ThunderTeleportIn => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                enemy.ai.burst_left -= 1;
                if enemy.ai.burst_left > 0 {
                    enemy.ai.sub_state = EnemySubState::ThunderTeleportOut;
                    enemy.ai.sub_timer = 0.28;
                } else if enemy.ai.volley_mode == 2 {
                    // Launch P3 Spiral Storm Surge
                    let dir_to = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
                    enemy.ai.charge_dir = dir_to;
                    enemy.ai.laser_tick = 0.0;
                    enemy.ai.sub_state = EnemySubState::ThunderSpiralAttack;
                    enemy.ai.sub_timer = 1.75;
                    // Drop 2 outer framing ThunderLines to keep the player rotating
                    let th_dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.20, 26);
                    let pv = perp(dir_to);
                    let span = ctx.room_radius * 2.0;
                    for side in [-1.0_f32, 1.0] {
                        let anchor = perception.player_pos + pv * (side * 155.0);
                        thunders.push(
                            ThunderLine::new(
                                anchor - dir_to * span,
                                anchor + dir_to * span,
                                th_dmg,
                                13.0,
                                0.18,
                                0.95,
                                [160, 230, 255],
                                "enemy",
                            )
                            .with_source(&enemy.behavior),
                        );
                    }
                } else {
                    let count = rage_volley(enemy, if phase == 0 { 8 } else { 10 });
                    let angle = ctx.rng.range_f32(0.0, TAU);
                    enemy.ai.charge_dir = Vec2::new(angle.cos(), angle.sin());
                    enemy.ai.laser_tick = count as f32;
                    enemy.ai.sub_state = EnemySubState::ThunderWindup;
                    enemy.ai.sub_timer = 0.60;
                }
            }
        }
        EnemySubState::ThunderWindup => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::ThunderAttack;
                enemy.ai.sub_timer = 0.0;
            }
        }
        EnemySubState::ThunderAttack => {
            enemy.vel = Vec2::ZERO;
            let proj_speed = 212.0 + (ctx.wave as f32) * 2.0;
            let dmg = boss_damage(difficulty, ctx.wave, 5.5, 0.14, 16);
            let ring_count = enemy.ai.laser_tick.round().max(3.0) as i32;
            let start_angle = enemy
                .ai
                .charge_dir
                .y
                .atan2(enemy.ai.charge_dir.x)
                .to_degrees();
            let th_dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.22, 26);

            // Connect consecutive blink anchors with live Tripwire ThunderLines!
            for (a, b) in thunder_tripwire_segments(enemy) {
                thunders.push(
                    ThunderLine::new(a, b, th_dmg, 14.0, 0.20, 0.85, [255, 235, 110], "enemy")
                        .with_source(&enemy.behavior),
                );
            }

            let gun = ["plasma", "bullet"][enemy.ai.thunder_projectile_cycle % 2];
            enemy.ai.thunder_projectile_cycle += 1;
            let src = enemy.behavior.clone();
            fire_ring(
                ctx.projectiles,
                enemy.pos,
                ring_count,
                proj_speed * 0.9,
                dmg,
                2.8,
                start_angle,
                gun,
                &src,
            );
            if phase >= 2 {
                let second_count = (ring_count / 2).max(4);
                let interlace = 180.0 / ring_count as f32;
                fire_ring(
                    ctx.projectiles,
                    enemy.pos,
                    second_count,
                    proj_speed * 0.74,
                    dmg,
                    2.8,
                    start_angle + interlace,
                    gun,
                    &src,
                );
            }

            enemy.ai.summon_target_count = 0;
            enemy.ai.sub_state = EnemySubState::ThunderStalk;
            enemy.ai.sub_timer = stalk;
        }
        EnemySubState::ThunderCageWindup => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                let th_dmg = boss_damage(difficulty, ctx.wave, 12.5, 0.22, 26);
                for lane in thunder_cage_lanes(enemy, ctx.room_radius) {
                    thunders.push(
                        ThunderLine::new(
                            lane.start,
                            lane.end,
                            th_dmg,
                            if lane.crosscut { 13.0 } else { 14.0 },
                            if lane.crosscut { 0.24 } else { 0.22 },
                            lane.warn,
                            if lane.crosscut {
                                [165, 225, 255]
                            } else {
                                [255, 235, 110]
                            },
                            "enemy",
                        )
                        .with_warning_start(if lane.crosscut { lane.warn - 0.46 } else { 0.0 })
                        .with_source(&enemy.behavior),
                    );
                }
                let aim = enemy.ai.charge_dir;
                let (count, spread, speed, ttl) =
                    thunder_cage_fan(enemy, ctx.room_radius, ctx.wave);
                let dmg = boss_damage(difficulty, ctx.wave, 5.5, 0.13, 15);
                fire_fan(
                    ctx.projectiles,
                    enemy.pos,
                    aim,
                    count,
                    spread,
                    speed,
                    dmg,
                    ttl,
                    "plasma",
                    &enemy.behavior,
                );
                enemy.ai.sub_state = EnemySubState::ThunderStalk;
                enemy.ai.sub_timer = stalk;
            }
        }
        EnemySubState::ThunderClapWindup => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                thunderclap(enemy, ctx, perception, difficulty);
                enemy.ai.sub_state = EnemySubState::ThunderStalk;
                enemy.ai.sub_timer = stalk;
            }
        }
        EnemySubState::ThunderStormFront => {
            // The boss stands spent while the front rolls through: the punish window.
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::ThunderStalk;
                enemy.ai.sub_timer = 0.25;
            }
        }
        EnemySubState::ThunderSpiralAttack => {
            enemy.vel = Vec2::ZERO;
            enemy.ai.laser_tick -= ctx.dt;
            if enemy.ai.laser_tick <= 0.0 {
                enemy.ai.laser_tick = rage_cooldown(enemy, 0.20);
                enemy.ai.charge_dir = enemy.ai.charge_dir.rotated_deg(24.0).normalized();
                let dmg = boss_damage(difficulty, ctx.wave, 5.5, 0.13, 16);
                let speed = 195.0 + ctx.wave as f32 * 1.8;
                let base_deg = enemy
                    .ai
                    .charge_dir
                    .y
                    .atan2(enemy.ai.charge_dir.x)
                    .to_degrees();
                fire_ring(
                    ctx.projectiles,
                    enemy.pos,
                    4,
                    speed,
                    dmg,
                    2.6,
                    base_deg,
                    "plasma",
                    &enemy.behavior,
                );
            }
            if timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::ThunderStalk;
                // Punish window after the longest barrage.
                enemy.ai.sub_timer = rage_cooldown(enemy, 1.0);
            }
        }
        _ => {}
    }
}

/// THUNDERCLAP: shockwave rings to dash through. Phase II adds a strike where the player is
/// heading, phase III a second ring.
fn thunderclap(
    enemy: &Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    difficulty: &str,
) {
    let phase = enemy.ai.phase;
    let dmg = boss_damage(difficulty, ctx.wave, 11.0, 0.2, 24);
    let ring = ShockRing::new(
        enemy.id,
        &enemy.behavior,
        enemy.pos,
        THUNDERCLAP_REACH,
        dmg,
    )
    .with_speed(THUNDERCLAP_SPEED)
    .with_color([255, 235, 110]);
    push_shock_ring(ctx.shock_rings, ring.clone());
    if phase >= 2 {
        push_shock_ring(ctx.shock_rings, ring.with_delay(THUNDERCLAP_RING_GAP));
    } else if phase == 1 {
        let pos = orbit_lead(
            enemy.pos,
            perception.player_pos,
            perception.smoothed_vel,
            THUNDERCLAP_STRIKE_WARN,
            ctx,
        );
        ctx.boss_meteors.push(strike_zone(
            enemy,
            pos,
            THUNDERCLAP_STRIKE_RADIUS,
            dmg,
            THUNDERCLAP_STRIKE_WARN,
            [165, 225, 255],
        ));
    }
}

/// STORM FRONT: rows of strikes across the player's path, each with one gap to thread.
/// Returns the warning time of the last row.
fn storm_front(
    enemy: &Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    difficulty: &str,
) -> f32 {
    let phase = enemy.ai.phase.clamp(0, 2) as usize;
    let first_warn = STORM_FRONT_WARN[phase];
    let dmg = boss_damage(difficulty, ctx.wave, 11.0, 0.2, 24);
    let vel = perception.smoothed_vel;
    let player = perception.player_pos;
    let center = orbit_lead(enemy.pos, player, vel, first_warn, ctx);
    let ahead = if vel.length_squared() < 30.0_f32.powi(2) {
        safe_dir(player - enemy.pos, Vec2::new(1.0, 0.0))
    } else {
        // The direction of travel on arrival at `center`.
        let next = orbit_lead(enemy.pos, player, vel, first_warn + 0.1, ctx);
        safe_dir(next - center, safe_dir(vel, Vec2::new(1.0, 0.0)))
    };
    let side = ahead.perp();
    let first_gap: i32 = if ctx.rng.range_f32(0.0, 1.0) < 0.5 { 1 } else { -1 };
    let mut warn = first_warn;
    for (row, &offset) in STORM_FRONT_ROWS.iter().take(phase + 2).enumerate() {
        warn = first_warn + row as f32 * STORM_FRONT_ROW_DELAY;
        let gap = if row % 2 == 0 { first_gap } else { -first_gap };
        for k in -4..=4 {
            let pos = center + ahead * offset + side * (k as f32 * STORM_FRONT_SPACING);
            if k == gap || !arena_inside(pos, ctx.room_radius, ctx.map_type) {
                continue;
            }
            ctx.boss_meteors.push(strike_zone(
                enemy,
                pos,
                STORM_FRONT_RADIUS,
                dmg,
                warn,
                [255, 235, 110],
            ));
        }
    }
    warn
}

// ============================================================================
// WAVE 10 — PRISMA OVERLORD (`boss_laser`)
// Rework: Smart Anchors + Refraction Crystal Nodes (3-way laser triangles) + Opposed Windmill Sweep + Led Wing Volley
// ============================================================================
fn pick_smart_laser_anchor(enemy: &Enemy, player_pos: Vec2, ctx: &BehaviorContext<'_>) -> Vec2 {
    let c_diag = ctx.room_radius * 0.56;
    let c_card = ctx.room_radius * 0.76;
    let anchors = [
        Vec2::new(c_diag, c_diag),
        Vec2::new(-c_diag, c_diag),
        Vec2::new(c_diag, -c_diag),
        Vec2::new(-c_diag, -c_diag),
        Vec2::new(c_card, 0.0),
        Vec2::new(-c_card, 0.0),
        Vec2::new(0.0, c_card),
        Vec2::new(0.0, -c_card),
    ];
    let pad = enemy.radius + 6.0;
    let mut best = clamp_entity_to_map(anchors[0], ctx.room_radius, pad, ctx.map_type);
    let mut best_score = f32::NEG_INFINITY;
    for (idx, &raw) in anchors.iter().enumerate() {
        let cand = clamp_entity_to_map(raw, ctx.room_radius, pad, ctx.map_type);
        let d_self = (cand - enemy.pos).length();
        let d_player = (cand - player_pos).length();
        if d_self < 130.0 || d_player < 160.0 {
            continue;
        }
        let ideal_dist_penalty = (d_player - 330.0).abs();
        let tie = ((idx as f32 + enemy.seed) * 1.7).sin() * 14.0;
        let score = 400.0 - ideal_dist_penalty + tie;
        if score > best_score {
            best_score = score;
            best = cand;
        }
    }
    best
}

fn update_boss_laser(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
) {
    let phase = enemy.ai.phase;
    let persona = enemy.ai.persona;

    if enemy.ai.sub_state == EnemySubState::None {
        enemy.ai.sub_state = EnemySubState::LaserReposition;
        enemy.ai.sub_timer = 0.0;
    }
    enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
    let timer = enemy.ai.sub_timer;
    let phase_idx = phase.clamp(0, 2) as usize;
    let pause = rage_cooldown(enemy, LASER_PAUSE[phase_idx]);

    match enemy.ai.sub_state {
        EnemySubState::LaserReposition => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                enemy.ai.move_target = pick_smart_laser_anchor(enemy, perception.player_pos, ctx);
                enemy.ai.sub_state = EnemySubState::LaserMoving;
                enemy.ai.sub_timer = LASER_FLIGHT[phase_idx];
            }
        }
        EnemySubState::LaserMoving => {
            let dvec = enemy.ai.move_target - enemy.pos;
            if dvec.length() < 24.0 || timer <= 0.0 {
                enemy.vel = Vec2::ZERO;
                let pred = boss_predict_target(enemy, 420.0, 0.35, 0.15, perception, skill, ctx);
                enemy.ai.charge_dir = safe_dir(pred - enemy.pos, Vec2::new(1.0, 0.0));
                // 0 sweep, 1 crystal nodes, 2 prism wall, 3 lens focus
                let mode = enemy.ai.gun_idx % 4;
                enemy.ai.gun_idx += 1;
                if mode == 1 {
                    // Move 2: Deploy 2 (P1/P2) or 3 (P3) destructible Refraction Crystal Nodes!
                    let node_count = if phase >= 2 { 3 } else { 2 };
                    let node_hp = (65 + ctx.wave * 7).min(240);
                    let base_ang = enemy.ai.charge_dir.y.atan2(enemy.ai.charge_dir.x);
                    let spread_angles: &[f32] = if node_count == 3 {
                        &[-0.95, 0.0, 0.95]
                    } else {
                        &[-0.78, 0.78]
                    };
                    ctx.refraction_nodes.retain(|n| n.owner_id != enemy.id);
                    for (i, &off) in spread_angles.iter().enumerate() {
                        let a = base_ang + off;
                        let target_raw =
                            perception.player_pos + Vec2::new(a.cos(), a.sin()) * 230.0;
                        let target_pos =
                            clamp_entity_to_map(target_raw, ctx.room_radius, 36.0, ctx.map_type);
                        let to_p_deg =
                            safe_dir(perception.player_pos - target_pos, Vec2::new(1.0, 0.0));
                        let aim_deg = to_p_deg.y.atan2(to_p_deg.x).to_degrees();
                        let nid = *ctx.next_id;
                        *ctx.next_id += 1;
                        ctx.refraction_nodes.push(RefractionNode {
                            id: nid,
                            owner_id: enemy.id,
                            source: enemy.behavior.clone(),
                            pos: enemy.pos,
                            target_pos,
                            hp: node_hp,
                            max_hp: node_hp,
                            radius: 18.0,
                            ttl: 3.4,
                            active_angles_deg: [
                                aim_deg - 42.0,
                                aim_deg + (i as f32 * 7.0 - 3.5),
                                aim_deg + 42.0,
                            ],
                            fire_cd: 0.78,
                            fired_beams: false,
                        });
                    }
                    enemy.ai.sub_state = EnemySubState::LaserRefractDeploy;
                    enemy.ai.sub_timer = 1.45;
                } else if mode == 2 {
                    prism_wall(enemy, ctx, perception, difficulty);
                    enemy.ai.sub_state = EnemySubState::LaserPrismWindup;
                    enemy.ai.sub_timer = PRISM_WALL_WARN[phase_idx];
                } else if mode == 3 {
                    lens_focus(enemy, ctx, perception, difficulty);
                    enemy.ai.sub_state = EnemySubState::LaserLensWindup;
                    enemy.ai.sub_timer = LENS_WARN;
                } else {
                    enemy.ai.sub_state = EnemySubState::LaserCharge;
                    enemy.ai.sub_timer = 0.75;
                }
            } else {
                boss_move_toward(enemy, enemy.ai.move_target, 1.55, ctx);
            }
        }
        EnemySubState::LaserRefractDeploy => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                let pred = boss_predict_target(enemy, 195.0, 0.45, 0.2, perception, skill, ctx);
                enemy.ai.charge_dir = safe_dir(pred - enemy.pos, enemy.ai.charge_dir);
                enemy.ai.volley_mode = 0;
                enemy.ai.sub_state = EnemySubState::LaserWingWindup;
                enemy.ai.sub_timer = 0.46;
            }
        }
        EnemySubState::LaserPrismWindup | EnemySubState::LaserLensWindup => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                // Phase III chains the wing volley into the lit walls or falling marks.
                if phase >= 2 {
                    let pred = boss_predict_target(enemy, 195.0, 0.45, 0.2, perception, skill, ctx);
                    enemy.ai.charge_dir = safe_dir(pred - enemy.pos, enemy.ai.charge_dir);
                    enemy.ai.volley_mode = 0;
                    enemy.ai.sub_state = EnemySubState::LaserWingWindup;
                    enemy.ai.sub_timer = 0.46;
                } else {
                    enemy.ai.sub_state = EnemySubState::LaserReposition;
                    enemy.ai.sub_timer = pause;
                }
            }
        }
        EnemySubState::LaserCharge => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::LaserAttack;
                enemy.ai.sub_timer = 2.05;
                enemy.ai.laser_tick = 0.0;
            }
        }
        EnemySubState::LaserAttack => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                // Sweep beams have no warning; lit walls and crystal beams keep theirs.
                ctx.lasers.retain(|beam| {
                    !(beam.owner == "enemy" && beam.source == enemy.behavior && beam.warn <= 0.0)
                });
                if phase >= 1 {
                    let pred = boss_predict_target(enemy, 195.0, 0.45, 0.2, perception, skill, ctx);
                    enemy.ai.charge_dir = safe_dir(pred - enemy.pos, enemy.ai.charge_dir);
                    // Marks the wing that closes a sweep: the punish window follows it.
                    enemy.ai.volley_mode = 1;
                    enemy.ai.sub_state = EnemySubState::LaserWingWindup;
                    enemy.ai.sub_timer = 0.46;
                } else {
                    enemy.ai.sub_state = EnemySubState::LaserReposition;
                    enemy.ai.sub_timer = LASER_PUNISH;
                }
                return;
            }
            let base_angle = enemy
                .ai
                .charge_dir
                .y
                .atan2(enemy.ai.charge_dir.x)
                .to_degrees();
            let sweep_extent =
                (BOSS_LASER_SWEEP_BASE_DEG + 18.0) + phase as f32 * BOSS_LASER_SWEEP_PER_PHASE_DEG;
            let attack_progress = (1.0 - timer / 2.05).clamp(0.0, 1.0);
            let sweep_offset = (attack_progress * 2.0 - 1.0) * sweep_extent;

            // Opposed beams cover both front AND rear flanks so walking behind isn't free standing DPS!
            let offsets: [f32; 4] = if phase >= 2 {
                [
                    sweep_offset,
                    sweep_offset + 90.0,
                    sweep_offset + 180.0,
                    sweep_offset + 270.0,
                ]
            } else if phase == 1 {
                [
                    sweep_offset,
                    -sweep_offset,
                    sweep_offset + 180.0,
                    -sweep_offset + 180.0,
                ]
            } else {
                [sweep_offset, sweep_offset + 180.0, -sweep_offset, 0.0]
            };
            let beams: usize = match phase {
                0 => {
                    if is_raged(enemy) {
                        3
                    } else {
                        2
                    }
                }
                1 => {
                    if is_raged(enemy) {
                        4
                    } else {
                        3
                    }
                }
                _ => {
                    if persona == BossPersona::Aggressive || is_raged(enemy) {
                        4
                    } else {
                        3
                    }
                }
            };
            let dmg = boss_damage(difficulty, ctx.wave, 9.5, 0.18, 20);

            enemy.ai.laser_tick -= ctx.dt;
            let reset_hit = enemy.ai.laser_tick <= 0.0;
            if reset_hit {
                let base_tick = match phase {
                    0 => 0.22,
                    1 => 0.18,
                    _ => 0.15,
                };
                enemy.ai.laser_tick = rage_cooldown(enemy, base_tick);
            }

            let mut slot = 0usize;
            for beam in ctx.lasers.iter_mut() {
                if beam.owner == "enemy"
                    && beam.source == enemy.behavior
                    && beam.warn <= 0.0
                    && slot < beams
                {
                    let rad = (base_angle + offsets[slot]).to_radians();
                    let bdir = Vec2::new(rad.cos(), rad.sin());
                    beam.start = enemy.pos;
                    beam.end = enemy.pos + bdir * (ctx.room_radius * 2.2);
                    beam.damage = dmg;
                    beam.thickness = 12.0;
                    beam.ttl = 0.08;
                    beam.warn = 0.0;
                    beam.t = 0.0;
                    if reset_hit {
                        beam.hit_done = false;
                    }
                    slot += 1;
                }
            }
            for &off in &offsets[slot..beams] {
                let rad = (base_angle + off).to_radians();
                let bdir = Vec2::new(rad.cos(), rad.sin());
                let start = enemy.pos;
                let end = start + bdir * (ctx.room_radius * 2.2);
                ctx.lasers.push(
                    LaserBeam::new(start, end, dmg, 12.0, 0.08, 0.0, [255, 100, 255], "enemy")
                        .with_source(&enemy.behavior),
                );
            }
        }
        EnemySubState::LaserWingWindup => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                let aim = safe_dir(enemy.ai.charge_dir, Vec2::new(1.0, 0.0));
                let damage = boss_damage(difficulty, ctx.wave, 5.5, 0.12, 16);
                fire_fan(
                    ctx.projectiles,
                    enemy.pos,
                    aim,
                    rage_volley(enemy, 5 + phase.min(2)),
                    56.0,
                    188.0 + ctx.wave as f32,
                    damage,
                    2.4,
                    "plasma",
                    &enemy.behavior,
                );
                enemy.ai.sub_state = EnemySubState::LaserReposition;
                enemy.ai.sub_timer = if enemy.ai.volley_mode == 1 {
                    LASER_PUNISH
                } else {
                    pause
                };
                enemy.ai.volley_mode = 0;
            }
        }
        _ => {}
    }
}

/// PRISM WALL: a long beam from the boss's side through the spot the player is heading for,
/// which stays lit. Phases II and III cross it with a second one.
fn prism_wall(enemy: &Enemy, ctx: &mut BehaviorContext<'_>, perception: &Perception, difficulty: &str) {
    let phase = enemy.ai.phase.clamp(0, 2) as usize;
    let warn = PRISM_WALL_WARN[phase];
    let center = orbit_lead(
        enemy.pos,
        perception.player_pos,
        perception.smoothed_vel,
        warn,
        ctx,
    );
    let dir = safe_dir(center - enemy.pos, Vec2::new(1.0, 0.0));
    let span = ctx.room_radius * 2.4;
    let dmg = boss_damage(difficulty, ctx.wave, 10.0, 0.2, 22);
    let walls = [dir, dir.perp()];
    for &axis in walls.iter().take(if phase == 0 { 1 } else { 2 }) {
        ctx.lasers.push(
            LaserBeam::new(
                center - axis * span,
                center + axis * span,
                dmg,
                14.0,
                PRISM_WALL_TTL[phase],
                warn,
                [255, 100, 255],
                "enemy",
            )
            .with_source(&enemy.behavior),
        );
    }
}

/// LENS FOCUS: burn marks that land one after another. One under the player, one ahead of them,
/// from phase II one behind (punishes turning back), and in phase III one further ahead.
fn lens_focus(enemy: &Enemy, ctx: &mut BehaviorContext<'_>, perception: &Perception, difficulty: &str) {
    let player = perception.player_pos;
    let vel = perception.smoothed_vel;
    let dmg = boss_damage(difficulty, ctx.wave, 11.0, 0.2, 22);
    let rel = safe_dir(player - enemy.pos, Vec2::new(1.0, 0.0));
    let forward = if vel.length_squared() < 30.0_f32.powi(2) {
        if enemy.seed > PI {
            rel.perp()
        } else {
            rel.perp() * -1.0
        }
    } else {
        safe_dir(vel, rel.perp())
    };
    // A spot `t` seconds along the player's circle (`way` -1 is back the way they came),
    // at least `gap` from where they are now.
    let spot = |t: f32, way: f32, gap: f32, ctx: &BehaviorContext<'_>| {
        let lead = orbit_lead(enemy.pos, player, vel * way, t, ctx);
        if (lead - player).length() >= gap {
            return lead;
        }
        let pos = player + forward * (way * gap);
        clamp_entity_to_map(pos, ctx.room_radius, 14.0, ctx.map_type)
    };
    let ahead_warn = LENS_WARN + LENS_STEP;
    let mut marks = vec![
        (player, LENS_WARN),
        (spot(ahead_warn, 1.0, LENS_SPACING, ctx), ahead_warn),
    ];
    if enemy.ai.phase >= 1 {
        marks.push((spot(ahead_warn, -1.0, LENS_SPACING, ctx), ahead_warn));
    }
    if enemy.ai.phase >= 2 {
        let far_warn = ahead_warn + LENS_STEP;
        marks.push((spot(far_warn, 1.0, 2.0 * LENS_SPACING, ctx), far_warn));
    }
    for (pos, warn) in marks {
        ctx.boss_meteors.push(strike_zone(
            enemy,
            pos,
            LENS_RADIUS,
            dmg,
            warn,
            [215, 130, 255],
        ));
    }
}

// ============================================================================
// WAVE 15 — FORGE WARDEN (`boss_trapmaster`)
// Rework: Horseshoe/Barricade Spikes + Molten Slag Bombs (2.5s pools) + Telegraphed Engineer Call-In
// ============================================================================
fn prune_traps_for_spikes(traps: &mut Vec<Trap>, incoming: usize) {
    while traps.len().saturating_add(incoming) > MAX_ACTIVE_CONSTRUCTIONS {
        let oldest_of_kind = |kind: &str| -> Option<usize> {
            traps
                .iter()
                .enumerate()
                .filter(|(_, tr)| tr.kind == kind)
                .max_by(|(ia, a), (ib, b)| a.t.total_cmp(&b.t).then_with(|| ib.cmp(ia)))
                .map(|(idx, _)| idx)
        };
        if let Some(idx) = oldest_of_kind("spike")
            .or_else(|| oldest_of_kind("molten_pool"))
            .or_else(|| oldest_of_kind("mine"))
        {
            traps.swap_remove(idx);
        } else {
            break;
        }
    }
}

fn boss_summon_points(
    enemy: &Enemy,
    ctx: &BehaviorContext<'_>,
    count: usize,
    child_behavior: &str,
) -> [Vec2; 3] {
    let mut points = [Vec2::ZERO; 3];
    let child_radius = crate::sim::config::enemy_radius(child_behavior);
    let base_radius = enemy.radius + child_radius + 18.0;
    for slot in 0..count.min(points.len()) {
        let mut chosen = None;
        for attempt in 0..24 {
            let ring = base_radius + (attempt / 8) as f32 * 24.0;
            let angle = enemy.seed
                + slot as f32 * TAU / count.max(1) as f32
                + attempt as f32 * (TAU / 24.0);
            let raw = enemy.pos + Vec2::new(angle.cos(), angle.sin()) * ring;
            let candidate =
                clamp_entity_to_map(raw, ctx.room_radius, child_radius + 8.0, ctx.map_type);
            let overlaps_live =
                ctx.spawn_snaps
                    .iter()
                    .any(|&(other_id, other_pos, other_radius)| {
                        other_id != enemy.id
                            && (candidate - other_pos).length_squared()
                                < (child_radius + other_radius + 8.0).powi(2)
                    });
            let overlaps_queued = ctx.queued_spawns.iter().any(|other| {
                (candidate - other.pos).length_squared()
                    < (child_radius + other.radius + 8.0).powi(2)
            });
            let overlaps_planned = points[..slot].iter().any(|other_pos| {
                (candidate - *other_pos).length_squared() < (child_radius * 2.0 + 8.0).powi(2)
            });
            if !overlaps_live && !overlaps_queued && !overlaps_planned {
                chosen = Some(candidate);
                break;
            }
        }
        let angle = enemy.seed + slot as f32 * TAU / count.max(1) as f32;
        let fallback = enemy.pos + Vec2::new(angle.cos(), angle.sin()) * base_radius;
        points[slot] = chosen.unwrap_or_else(|| {
            clamp_entity_to_map(fallback, ctx.room_radius, child_radius + 8.0, ctx.map_type)
        });
    }
    points
}

#[allow(clippy::too_many_arguments)]
fn update_boss_trapmaster(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
    max_enemies: usize,
    total_live_enemies: usize,
) {
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let phase = enemy.ai.phase;
    let persona = enemy.ai.persona;

    let winding = matches!(
        enemy.ai.sub_state,
        EnemySubState::TrapmasterTelegraph
            | EnemySubState::TrapmasterSlagWindup
            | EnemySubState::TrapmasterSummonTelegraph
            | EnemySubState::TrapmasterLane
            | EnemySubState::TrapmasterAnvilWindup
    );
    let move_scale = if winding { 0.40 } else { 1.0 };
    let move_target = if d > 320.0 {
        perception.player_pos
    } else if d < 200.0 {
        enemy.pos - dir_to * 140.0
    } else {
        enemy.pos + perp(dir_to) * 140.0
    };
    boss_move_toward(enemy, move_target, 0.92 * move_scale, ctx);

    if !winding {
        enemy.attack_cd -= ctx.dt;
        if enemy.attack_cd > 0.0 {
            return;
        }
        let adds_cap = boss_adds_cap(max_enemies, 2);
        let can_summon = phase >= 1
            && total_live_enemies + ctx.queued_spawns.len() < adds_cap
            && enemy.ai.gun_idx % 6 == 5;
        // Cycle: spikes, slag bombs, slag lane, anvil ring.
        let mode = enemy.ai.gun_idx % 4;
        enemy.ai.gun_idx += 1;

        if can_summon {
            // Move 3: Explicitly telegraphed Engineer call-in (zero silent spawns!)
            let planned = (if phase >= 2 { 2 } else { 1 })
                .min(adds_cap.saturating_sub(total_live_enemies + ctx.queued_spawns.len()));
            enemy.ai.summon_targets = boss_summon_points(enemy, ctx, planned, "engineer");
            enemy.ai.summon_target_count = planned as u8;
            enemy.ai.sub_state = EnemySubState::TrapmasterSummonTelegraph;
            enemy.ai.sub_timer = 0.75;
            return;
        }

        if mode == 2 {
            // Move 4: Slag Lane. The meteors are their own warning.
            enemy.ai.sub_timer = lay_slag_lane(enemy, ctx, perception, difficulty);
            enemy.ai.sub_state = EnemySubState::TrapmasterLane;
            return;
        }
        if mode == 3 {
            // Move 5: Anvil Ring.
            enemy.ai.sub_state = EnemySubState::TrapmasterAnvilWindup;
            enemy.ai.sub_timer = ANVIL_WINDUP;
            return;
        }

        if mode == 1 {
            // Move 2: Molten Slag Bombs (3/4/5 parabolic shells -> 2.5s molten pools)
            let pred = boss_predict_target(enemy, 240.0, 1.2, 0.25, perception, skill, ctx);
            let lateral = perp(dir_to);
            let count = (3 + phase).min(5) as u8;
            enemy.ai.move_target = pred;
            enemy.ai.summon_targets[0] = pred;
            enemy.ai.summon_targets[1] =
                clamp_entity_to_map(pred + lateral * 95.0, ctx.room_radius, 36.0, ctx.map_type);
            enemy.ai.summon_targets[2] =
                clamp_entity_to_map(pred - lateral * 95.0, ctx.room_radius, 36.0, ctx.map_type);
            enemy.ai.summon_target_count = count;
            enemy.ai.sub_state = EnemySubState::TrapmasterSlagWindup;
            enemy.ai.sub_timer = 0.68;
            return;
        }

        // Move 1: Horseshoe Spike Funnel / Linear Barricade + Forge Fan
        let proj_speed = 200.0 + (ctx.wave as f32) * 1.7;
        let non_prunable = ctx
            .traps
            .iter()
            .filter(|tr| {
                !matches!(tr.kind.as_str(), "spike" | "mine" | "molten_pool")
                    && tr.ttl > TRAPMASTER_TELEGRAPH
            })
            .count();
        let deployable_cap = MAX_ACTIVE_CONSTRUCTIONS.saturating_sub(non_prunable);
        enemy.ai.volley_mode = (enemy.ai.gun_idx as i32 / 4) % 2;
        enemy.ai.sub_state = EnemySubState::TrapmasterTelegraph;
        enemy.ai.sub_timer = TRAPMASTER_TELEGRAPH;
        enemy.ai.summon_target_count = (if phase == 0 { 4 } else { 5 }).min(deployable_cap) as u8;
        let pred = boss_predict_target(enemy, proj_speed, 0.50, 0.20, perception, skill, ctx);
        enemy.ai.move_target = clamp_entity_to_map(
            pred,
            ctx.room_radius,
            TRAPMASTER_SPIKE_PADDING,
            ctx.map_type,
        );
        // Horseshoe mouth faces toward boss (or barricade aligns perpendicular to player intent)
        let mouth_dir =
            if enemy.ai.volley_mode == 1 && perception.intent_vel.length_squared() > 25.0 {
                perception.intent_vel.normalized()
            } else {
                -dir_to
            };
        enemy.ai.sniper_aim = mouth_dir;
        enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
        return;
    }

    enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
    if enemy.ai.sub_timer > 0.0 {
        return;
    }

    match enemy.ai.sub_state {
        EnemySubState::TrapmasterTelegraph => {
            let n = enemy.ai.summon_target_count as usize;
            prune_traps_for_spikes(ctx.traps, n);
            let r = if phase < 2 { 86.0 } else { 96.0 };
            let base_ang = enemy.ai.sniper_aim.y.atan2(enemy.ai.sniper_aim.x);
            let trap_dmg = boss_damage(difficulty, ctx.wave, 12.5, 0.2, 25);
            let center = enemy.ai.move_target;
            for i in 0..n {
                let pos = trapmaster_sculpted_spike_position(
                    center,
                    base_ang,
                    enemy.ai.volley_mode,
                    i,
                    n,
                    r,
                    ctx.room_radius,
                    ctx.map_type,
                );
                append_trap_capped(
                    ctx.traps,
                    Trap::new(pos, TRAPMASTER_SPIKE_RADIUS, trap_dmg, 7.2, 0.72, "spike")
                        .with_source(&enemy.behavior),
                );
            }

            let proj_speed = 200.0 + (ctx.wave as f32) * 1.7;
            let dmg = boss_damage(difficulty, ctx.wave, 5.5, 0.14, 17);
            let aim = safe_dir(enemy.ai.charge_dir, dir_to);
            let src = enemy.behavior.clone();
            // All personas fire in Phase I now (fixing the old silent Cautious bug).
            let fan_count = match phase {
                0 => 4,
                1 => 6,
                _ => 7,
            };
            let spread = match phase {
                0 => 56.0,
                1 => 76.0,
                _ => 88.0,
            };
            fire_fan(
                ctx.projectiles,
                enemy.pos,
                aim,
                rage_volley(enemy, fan_count),
                spread,
                proj_speed,
                dmg + phase,
                2.55,
                "spread",
                &src,
            );
            if phase >= 2 {
                fire_fan(
                    ctx.projectiles,
                    enemy.pos,
                    perp(aim),
                    3,
                    38.0,
                    proj_speed * 0.9,
                    dmg.max(1),
                    2.3,
                    "spread",
                    &src,
                );
            }
        }
        EnemySubState::TrapmasterSlagWindup => {
            let count = (enemy.ai.summon_target_count as usize).clamp(3, 5);
            let fuse = 1.15;
            let dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.18, 24);
            let center = enemy.ai.move_target;
            let lateral = perp(dir_to);
            let offsets = [
                Vec2::ZERO,
                lateral * 95.0,
                -lateral * 95.0,
                dir_to * 88.0 + lateral * 52.0,
                dir_to * 88.0 - lateral * 52.0,
            ];
            for &off in offsets.iter().take(count) {
                let landing =
                    clamp_entity_to_map(center + off, ctx.room_radius, 38.0, ctx.map_type);
                let vel = (landing - enemy.pos) / fuse;
                ctx.projectiles.push(
                    Projectile::new(enemy.pos, vel, dmg, fuse, "enemy", "bomb")
                        .with_source(&enemy.behavior),
                );
            }
        }
        EnemySubState::TrapmasterSummonTelegraph => {
            let adds_cap = boss_adds_cap(max_enemies, 2);
            let count = (enemy.ai.summon_target_count as usize)
                .min(adds_cap.saturating_sub(total_live_enemies + ctx.queued_spawns.len()));
            for pos in enemy.ai.summon_targets.iter().take(count).copied() {
                let id = *ctx.next_id;
                *ctx.next_id += 1;
                ctx.queued_spawns.push(make_summoned_enemy(
                    id, pos, "engineer", ctx.wave, difficulty, ctx.rng,
                ));
            }
        }
        EnemySubState::TrapmasterAnvilWindup => {
            let dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.2, 25);
            let ring = ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, ANVIL_RING_REACH, dmg)
                .with_speed(ANVIL_RING_SPEED);
            push_shock_ring(ctx.shock_rings, ring);
            if phase == 1 {
                fire_fan(
                    ctx.projectiles,
                    enemy.pos,
                    dir_to,
                    rage_volley(enemy, 5),
                    60.0,
                    230.0,
                    boss_damage(difficulty, ctx.wave, 5.5, 0.14, 17),
                    2.55,
                    "spread",
                    &enemy.behavior,
                );
            } else if phase >= 2 {
                // Phase III: the lane lands while the ring is still on its way.
                enemy.ai.sub_timer = lay_slag_lane(enemy, ctx, perception, difficulty);
                enemy.ai.sub_state = EnemySubState::TrapmasterLane;
                return;
            }
        }
        _ => {}
    }

    let tier = phase.clamp(0, 2) as usize;
    let rest = if enemy.ai.sub_state == EnemySubState::TrapmasterLane && phase >= 1 {
        TRAPMASTER_PUNISH
    } else {
        rage_cooldown(enemy, boss_cd(difficulty, TRAPMASTER_GAP[tier], 0, 0.4, persona))
    };
    enemy.ai.summon_target_count = 0;
    enemy.ai.sub_state = EnemySubState::None;
    enemy.ai.sub_timer = 0.0;
    enemy.attack_cd = rest;
}

// ============================================================================
// WAVE 20 — BROOD MATRIARCH (`boss_swarmqueen`)
// Rework: Artillery Egg Launch to Flanks + Queen's Rally Synchronized Surge + P2/P3 Predator Wing-Swoop
// ============================================================================
#[allow(clippy::too_many_arguments)]
fn update_boss_swarmqueen(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
    max_enemies: usize,
    non_boss_count: usize,
    egg_sac_count: usize,
    thunders: &mut Vec<ThunderLine>,
) {
    let phase = enemy.ai.phase;
    let dvec = perception.player_pos - enemy.pos;
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));

    // Predator Wing-Swoop active dash drops trailing spore_pod traps along the wake!
    if enemy.ai.sub_state == EnemySubState::QueenSwoopDash {
        enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
        let cd = safe_dir(enemy.ai.charge_dir, dir_to);
        enemy.vel = cd * (enemy.speed * 2.55);
        enemy.pos = clamp_entity_to_map(
            enemy.pos + enemy.vel * ctx.dt,
            ctx.room_radius,
            enemy.radius + 6.0,
            ctx.map_type,
        );
        enemy.ai.laser_tick -= ctx.dt;
        if enemy.ai.laser_tick <= 0.0 {
            enemy.ai.laser_tick = 0.24;
            let pod_dmg = boss_damage(difficulty, ctx.wave, 10.0, 0.16, 22);
            append_trap_capped(
                ctx.traps,
                Trap::new(enemy.pos, 58.0, pod_dmg, 0.9, 0.65, "spore_pod")
                    .with_source(&enemy.behavior),
            );
        }
        if enemy.ai.sub_timer <= 0.0
            || (enemy.ai.dash_target - enemy.pos).length_squared() < 34.0_f32.powi(2)
        {
            enemy.vel = Vec2::ZERO;
            enemy.ai.sub_state = EnemySubState::None;
            enemy.attack_cd = pace_gap(enemy, difficulty);
        }
        return;
    }

    let move_target = if dvec.length() < 280.0 {
        enemy.pos - dir_to * 150.0 + perp(dir_to) * 90.0
    } else {
        enemy.pos + perp(dir_to) * 160.0
    };
    boss_move_toward(enemy, move_target, 0.78, ctx);

    if enemy.ai.sub_state == EnemySubState::None {
        enemy.attack_cd -= ctx.dt;
        if enemy.attack_cd > 0.0 {
            return;
        }

        let adds_cap = boss_adds_cap(max_enemies, 4);
        let cur_adds = non_boss_count.saturating_add(ctx.queued_spawns.len());
        let add_slots = adds_cap.saturating_sub(cur_adds);
        let max_sacs: usize = if phase < 2 { 2 } else { 3 };
        let queued_sacs = ctx
            .queued_spawns
            .iter()
            .filter(|spawn| spawn.behavior == "egg_sac")
            .count();
        let sac_slots = max_sacs.saturating_sub(egg_sac_count.saturating_add(queued_sacs));
        let live_swarms = non_boss_count.saturating_sub(egg_sac_count);
        let step_slot = enemy.ai.gun_idx % 5;
        enemy.ai.gun_idx += 1;

        enemy.ai.summon_target_count = 0;
        if step_slot == 0 && add_slots > 0 && sac_slots > 0 {
            // Move 1: Artillery Egg Launch to opposite arena flanks!
            let planned = (if phase >= 1 { 2 } else { 1 })
                .min(add_slots)
                .min(sac_slots);
            let flank = perp(dir_to);
            for i in 0..planned {
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let raw = perception.player_pos + flank * (side * 310.0) - dir_to * 80.0;
                enemy.ai.summon_targets[i] =
                    clamp_entity_to_map(raw, ctx.room_radius, 34.0, ctx.map_type);
            }
            enemy.ai.summon_target_count = planned as u8;
            enemy.ai.sub_state = EnemySubState::QueenEggArtilleryWindup;
            enemy.ai.sub_timer = 0.72;
        } else if step_slot == 1 && (live_swarms > 0 || add_slots >= 2) {
            if live_swarms > 0 {
                // Move 2: Queen's Rally — pheromone pulse triggering synchronized Swarm surge + led Acid Fan!
                let pred = boss_predict_target(enemy, 200.0, 0.45, 0.2, perception, skill, ctx);
                enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
                enemy.ai.sub_state = EnemySubState::QueenRallyWindup;
                enemy.ai.sub_timer = 0.65;
            } else {
                let planned = 2.min(add_slots);
                enemy.ai.summon_targets = boss_summon_points(enemy, ctx, planned, "swarm");
                enemy.ai.summon_target_count = planned as u8;
                enemy.ai.sub_state = EnemySubState::QueenSwarmTelegraph;
                enemy.ai.sub_timer = SWARMQUEEN_TELEGRAPH;
            }
        } else if step_slot == 2 && phase >= 1 {
            // Move 3 (P2/P3): Predator Wing-Swoop across player's flank dropping spore pods
            let side = if enemy.ai.gun_idx % 2 == 0 { 1.0 } else { -1.0 };
            let raw_dest = perception.player_pos + dir_to * 165.0 + perp(dir_to) * (side * 120.0);
            let dest =
                clamp_entity_to_map(raw_dest, ctx.room_radius, enemy.radius + 10.0, ctx.map_type);
            enemy.ai.dash_target = dest;
            enemy.ai.charge_dir = safe_dir(dest - enemy.pos, dir_to);
            enemy.ai.sub_state = EnemySubState::QueenSwoopWindup;
            enemy.ai.sub_timer = 0.60;
        } else if step_slot == 3 {
            // Silk Snare: sticky strands stay live across the player's path.
            let warn = phase_value(SILK_WARN, phase);
            spin_silk(enemy, ctx, perception, difficulty, thunders, warn);
            enemy.ai.sub_state = EnemySubState::QueenSilkWindup;
            enemy.ai.sub_timer = warn;
        } else if step_slot == 4 {
            // Brood Shriek: rings to dash through.
            enemy.ai.volley_mode = 0;
            enemy.ai.sub_state = EnemySubState::QueenShriekWindup;
            enemy.ai.sub_timer = phase_value(SHRIEK_WINDUP, phase);
        } else {
            let pred = boss_predict_target(enemy, 200.0, 0.45, 0.2, perception, skill, ctx);
            enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
            enemy.ai.sub_state = EnemySubState::QueenVolleyTelegraph;
            enemy.ai.sub_timer = SWARMQUEEN_TELEGRAPH;
        }
        return;
    }

    enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
    if enemy.ai.sub_timer > 0.0 {
        return;
    }

    match enemy.ai.sub_state {
        EnemySubState::QueenEggArtilleryWindup => {
            let adds_cap = boss_adds_cap(max_enemies, 4);
            let cur_adds = non_boss_count.saturating_add(ctx.queued_spawns.len());
            let add_slots = adds_cap.saturating_sub(cur_adds);
            let max_sacs: usize = if phase < 2 { 2 } else { 3 };
            let queued_sacs = ctx
                .queued_spawns
                .iter()
                .filter(|spawn| spawn.behavior == "egg_sac")
                .count();
            let sac_slots = max_sacs.saturating_sub(egg_sac_count.saturating_add(queued_sacs));
            let count = (enemy.ai.summon_target_count as usize)
                .min(2)
                .min(add_slots)
                .min(sac_slots);
            if count == 0 {
                enemy.ai.sub_state = EnemySubState::QueenVolleyTelegraph;
                enemy.ai.sub_timer = SWARMQUEEN_TELEGRAPH;
                enemy.ai.summon_target_count = 0;
                enemy.ai.charge_dir = dir_to;
                return;
            }
            let fuse = 0.95;
            for pos in enemy.ai.summon_targets.iter().take(count).copied() {
                let vel = (pos - enemy.pos) / fuse;
                ctx.projectiles.push(
                    Projectile::new(enemy.pos, vel, 0, fuse, "enemy", "egg_pod")
                        .with_source(&enemy.behavior),
                );
            }
        }
        EnemySubState::QueenRallyWindup => {
            // Command all Swarm subgroups into an immediate staggered surge!
            if let Some(brain) = ctx.swarm_brain.as_mut() {
                for g in 0..3 {
                    if brain.subgroup_modes[g] == SwarmMode::Encircle {
                        brain.subgroup_timers[g] = 0.05 + g as f32 * 0.35;
                    }
                }
            }
            fire_swarmqueen_volley(enemy, ctx, difficulty, phase);
        }
        EnemySubState::QueenSwoopWindup => {
            enemy.ai.sub_state = EnemySubState::QueenSwoopDash;
            enemy.ai.sub_timer = 0.85;
            enemy.ai.laser_tick = 0.14;
            return;
        }
        EnemySubState::QueenBroodTelegraph => {
            let adds_cap = boss_adds_cap(max_enemies, 4);
            let cur_adds = non_boss_count.saturating_add(ctx.queued_spawns.len());
            let add_slots = adds_cap.saturating_sub(cur_adds);
            let max_sacs: usize = if phase < 2 { 2 } else { 3 };
            let queued_sacs = ctx
                .queued_spawns
                .iter()
                .filter(|spawn| spawn.behavior == "egg_sac")
                .count();
            let sac_slots = max_sacs.saturating_sub(egg_sac_count.saturating_add(queued_sacs));
            let count = (if phase >= 1 { 2 } else { 1 })
                .min(add_slots)
                .min(sac_slots)
                .min(enemy.ai.summon_target_count as usize);
            if count == 0 {
                enemy.ai.sub_state = EnemySubState::QueenVolleyTelegraph;
                enemy.ai.sub_timer = SWARMQUEEN_TELEGRAPH;
                enemy.ai.summon_target_count = 0;
                enemy.ai.charge_dir = dir_to;
                return;
            }
            for pos in enemy.ai.summon_targets.iter().take(count).copied() {
                let id = *ctx.next_id;
                *ctx.next_id += 1;
                let mut sac =
                    make_summoned_enemy(id, pos, "egg_sac", ctx.wave, difficulty, ctx.rng);
                sac.ai.hatch_timer = if phase == 0 { 4.0 } else { 3.0 };
                sac.ai.max_hatch_timer = sac.ai.hatch_timer;
                ctx.queued_spawns.push(sac);
            }
        }
        EnemySubState::QueenSwarmTelegraph => {
            let adds_cap = boss_adds_cap(max_enemies, 4);
            let cur_adds = non_boss_count.saturating_add(ctx.queued_spawns.len());
            let count = 2
                .min(adds_cap.saturating_sub(cur_adds))
                .min(enemy.ai.summon_target_count as usize);
            if count == 0 {
                enemy.ai.sub_state = EnemySubState::QueenVolleyTelegraph;
                enemy.ai.sub_timer = SWARMQUEEN_TELEGRAPH;
                enemy.ai.summon_target_count = 0;
                enemy.ai.charge_dir = dir_to;
                return;
            }
            for pos in enemy.ai.summon_targets.iter().take(count).copied() {
                let id = *ctx.next_id;
                *ctx.next_id += 1;
                ctx.queued_spawns.push(make_summoned_enemy(
                    id, pos, "swarm", ctx.wave, difficulty, ctx.rng,
                ));
            }
        }
        EnemySubState::QueenVolleyTelegraph => {
            fire_swarmqueen_volley(enemy, ctx, difficulty, phase);
        }
        EnemySubState::QueenSilkWindup => {
            if phase >= 2 {
                // Phase III chains a single shriek over the live strands.
                enemy.ai.volley_mode = 1;
                enemy.ai.sub_state = EnemySubState::QueenShriekWindup;
                enemy.ai.sub_timer = phase_value(SHRIEK_WINDUP, phase);
                return;
            }
        }
        EnemySubState::QueenShriekWindup => {
            let chained = enemy.ai.volley_mode == 1;
            let dmg = boss_damage(difficulty, ctx.wave, 9.0, 0.2, 22);
            let ring = ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, SHRIEK_REACH, dmg)
                .with_color([190, 240, 100]);
            push_shock_ring(ctx.shock_rings, ring.clone());
            if phase >= 1 && !chained {
                push_shock_ring(ctx.shock_rings, ring.with_delay(SHRIEK_ECHO_DELAY));
            }
            if phase >= 2 && !chained {
                enemy.ai.charge_dir = dir_to;
                fire_swarmqueen_volley(enemy, ctx, difficulty, phase);
            }
            // Her biggest attack leaves her spent.
            enemy.ai.sub_state = EnemySubState::None;
            enemy.attack_cd = rage_cooldown(enemy, phase_value(PACE_PUNISH, phase));
            return;
        }
        _ => return,
    }

    enemy.ai.summon_target_count = 0;
    enemy.ai.sub_state = EnemySubState::None;
    enemy.attack_cd = pace_gap(enemy, difficulty);
}

/// A silk strand from the queen through where the player is heading; phase II adds one each side.
fn spin_silk(
    enemy: &Enemy,
    ctx: &BehaviorContext<'_>,
    perception: &Perception,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
    warn: f32,
) {
    let lead = perception.player_pos + perception.smoothed_vel * warn;
    let aim = safe_dir(lead - enemy.pos, Vec2::new(1.0, 0.0));
    let dmg = boss_damage(difficulty, ctx.wave, 10.0, 0.2, 22);
    let angles: &[f32] = if enemy.ai.phase == 0 {
        &[0.0]
    } else {
        &[0.0, -SILK_FAN_DEG, SILK_FAN_DEG]
    };
    for &deg in angles {
        let end = enemy.pos + aim.rotated_deg(deg) * (ctx.room_radius * 1.6);
        let color = [175, 240, 110];
        thunders.push(
            ThunderLine::new(enemy.pos, end, dmg, SILK_WIDTH, SILK_TTL, warn, color, "enemy")
                .with_source(&enemy.behavior),
        );
    }
}

fn fire_swarmqueen_volley(
    enemy: &Enemy,
    ctx: &mut BehaviorContext<'_>,
    difficulty: &str,
    phase: i32,
) {
    let dmg = boss_damage(difficulty, ctx.wave, 6.0, 0.15, 18);
    let aim = safe_dir(
        enemy.ai.charge_dir,
        safe_dir(ctx.player_pos - enemy.pos, Vec2::new(1.0, 0.0)),
    );
    fire_fan(
        ctx.projectiles,
        enemy.pos,
        aim,
        rage_volley(enemy, 5 + phase.min(2)),
        60.0,
        202.0,
        dmg,
        2.6,
        "plasma",
        &enemy.behavior,
    );
}

// ============================================================================
// WAVE 25 — GORGON JUGGERNAUT (`boss_brute`)
// A heavy melee titan whose weapon is the ground: pound combos, leap slams, fault lines and
// wall-crashing bull rushes, with a walk and a recovery between them to punish.
// ============================================================================
#[derive(Debug, Clone, Copy, PartialEq)]
enum BruteMove {
    Pound = 1,
    Leap = 2,
    Fault = 3,
    Rush = 4,
    Boulder = 5,
}

/// `gun_idx` holds the brute's memory: the last two moves (4 bits each), whether it has roared,
/// and above those the number of moves picked.
const BRUTE_ROARED_BIT: usize = 1 << 8;

fn brute_remember(enemy: &mut Enemy, mv: BruteMove) {
    let history = ((enemy.ai.gun_idx << 4) | mv as usize) & 0xff;
    let rest = enemy.ai.gun_idx & !0xff;
    enemy.ai.gun_idx = (rest | history) + (BRUTE_ROARED_BIT << 1);
}

/// Distance picks the menu, the move counter walks it, and a move is never used three times running.
fn brute_pick_move(enemy: &Enemy, dist: f32) -> BruteMove {
    use BruteMove::*;
    let menu: &[BruteMove] = if dist <= BRUTE_LEAP_RANGE {
        &[Pound, Fault, Pound, Rush]
    } else if enemy.ai.phase >= 1 && dist > 340.0 {
        &[Leap, Rush, Leap, Fault, Leap, Boulder]
    } else {
        &[Leap, Rush, Leap, Fault]
    };
    let count = enemy.ai.gun_idx / (BRUTE_ROARED_BIT << 1);
    let (last, before) = (enemy.ai.gun_idx & 0xf, (enemy.ai.gun_idx >> 4) & 0xf);
    let mut i = count % menu.len();
    while last == before && menu[i] as usize == last {
        i = (i + 1) % menu.len();
    }
    menu[i]
}

/// How far the fists are raised, 0..1, in a pound windup. 0 while still stepping from the last one.
pub fn brute_pound_ramp(enemy: &Enemy) -> f32 {
    let raise = if enemy.ai.volley_mode == 0 {
        BRUTE_POUND_WINDUP
    } else {
        BRUTE_POUND_RAISE
    };
    (1.0 - enemy.ai.sub_timer / raise).clamp(0.0, 1.0)
}

/// Radius of the current leap's landing slam; each leap of a chain is 10% smaller.
pub fn brute_leap_radius(enemy: &Enemy) -> f32 {
    BRUTE_LEAP_RADIUS * (1.0 - 0.1 * enemy.ai.volley_mode.clamp(0, 2) as f32)
}

/// Progress through a leap's arc, 0 at takeoff and 1 on landing.
pub fn brute_leap_progress(enemy: &Enemy) -> f32 {
    (1.0 - enemy.ai.sub_timer / BRUTE_LEAP_TIME).clamp(0.0, 1.0)
}

/// Ground position under a leaping brute, routed so it stays over the floor of every map.
fn brute_leap_point(from: Vec2, to: Vec2, u: f32, ctx: &BehaviorContext<'_>) -> Vec2 {
    if ctx.map_type == MAP_DONUT {
        // Swing round the pit the short way.
        let a0 = from.y.atan2(from.x);
        let turn = (to.y.atan2(to.x) - a0 + PI).rem_euclid(TAU) - PI;
        let r = from.length() + (to.length() - from.length()) * u;
        let a = a0 + turn * u;
        return Vec2::new(a.cos() * r, a.sin() * r);
    }
    let mid = (from + to) * 0.5;
    if ctx.map_type == MAP_CROSS
        && (clamp_entity_to_map(mid, ctx.room_radius, 0.0, ctx.map_type) - mid).length_squared()
            > 1.0
    {
        // Between two arms of the cross: go by way of the centre.
        return if u < 0.5 {
            from * (1.0 - u * 2.0)
        } else {
            to * (u * 2.0 - 1.0)
        };
    }
    from + (to - from) * u
}

/// Where a leap aimed at `target` can actually come down.
fn brute_landing_spot(enemy: &Enemy, target: Vec2, ctx: &BehaviorContext<'_>) -> Vec2 {
    let pad = enemy.radius + 6.0;
    let spot = clamp_entity_to_map(target, ctx.room_radius, pad, ctx.map_type);
    let spot = resolve_circle_obstacles(spot, enemy.radius, ctx.obstacles, 2);
    clamp_entity_to_map(spot, ctx.room_radius, pad, ctx.map_type)
}

/// Damage of one Juggernaut hit: 9 to 16 before the difficulty multiplier. Combos land several.
pub(crate) fn brute_damage(difficulty: &str, wave: i32, base: f32) -> i32 {
    let raw = ((base + wave as f32 * 0.1) * 0.8).clamp(8.8, 16.0);
    boss_damage(difficulty, 0, raw, 0.0, 40)
}

/// Adds a shockwave unless the arena already holds as many as a player can read.
pub(crate) fn push_shock_ring(rings: &mut Vec<ShockRing>, ring: ShockRing) {
    if rings.len() < MAX_SHOCK_RINGS {
        rings.push(ring);
    }
}

/// Warned ground slam at `pos`: the zone shows for `warn` seconds, then hits once.
pub(crate) fn push_slam(
    traps: &mut Vec<Trap>,
    source: &str,
    pos: Vec2,
    radius: f32,
    damage: i32,
    warn: f32,
) {
    append_trap_pair_capped(
        traps,
        Trap::new(pos, radius, 0, warn, warn, "slam_warn").with_source(source),
        Trap::new(pos, radius, damage, warn + 0.4, warn, "slam").with_source(source),
    );
}

fn brute_rubble(enemy: &Enemy, pos: Vec2, radius: f32, damage: i32, warn: f32) -> BossMeteor {
    BossMeteor {
        owner_id: enemy.id,
        source: enemy.behavior.clone(),
        pos,
        radius,
        damage,
        warn_total: warn,
        warn_left: warn,
        color: BRUTE_MOLTEN,
    }
}

fn brute_start_pounds(enemy: &mut Enemy, ctx: &mut BehaviorContext<'_>, difficulty: &str, count: i32) {
    brute_remember(enemy, BruteMove::Pound);
    enemy.ai.burst_left = count;
    enemy.ai.volley_mode = 0;
    enemy.ai.sub_state = EnemySubState::BrutePoundWindup;
    enemy.ai.sub_timer = BRUTE_POUND_WINDUP;
    let dmg = brute_damage(difficulty, ctx.wave, 12.0);
    push_slam(
        ctx.traps,
        &enemy.behavior,
        enemy.pos,
        BRUTE_POUND_RADIUS,
        dmg,
        BRUTE_POUND_WINDUP,
    );
}

fn brute_start_leap_windup(enemy: &mut Enemy, ctx: &BehaviorContext<'_>, target: Vec2) {
    enemy.ai.sub_state = EnemySubState::BruteLeapWindup;
    enemy.ai.sub_timer = BRUTE_LEAP_WINDUP;
    enemy.ai.move_target = brute_landing_spot(enemy, target, ctx);
    enemy.ai.charge_dir = safe_dir(enemy.ai.move_target - enemy.pos, Vec2::new(1.0, 0.0));
}

fn brute_start_leaps(enemy: &mut Enemy, ctx: &BehaviorContext<'_>, target: Vec2) {
    brute_remember(enemy, BruteMove::Leap);
    enemy.ai.burst_left = if enemy.ai.phase >= 2 { 3 } else { 1 };
    enemy.ai.volley_mode = 0;
    brute_start_leap_windup(enemy, ctx, target);
}

fn brute_recover(enemy: &mut Enemy) {
    enemy.ai.volley_mode = 0;
    enemy.ai.burst_left = 0;
    enemy.ai.sub_state = EnemySubState::BruteRecover;
    enemy.ai.sub_timer = BRUTE_RECOVER_TIME;
}

fn update_boss_brute(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
) {
    let phase = enemy.ai.phase;

    if enemy.ai.sub_state == EnemySubState::None {
        // Spawning, an interrupt or a signature ended: walk before committing to anything.
        enemy.ai.sub_state = EnemySubState::BruteChase;
        enemy.ai.sub_timer = 0.9;
        enemy.ai.volley_mode = 0;
        enemy.ai.burst_left = 0;
    }
    let before = enemy.ai.sub_timer;
    enemy.ai.sub_timer = (before - ctx.dt).max(0.0);
    let timer = enemy.ai.sub_timer;
    let dvec = perception.player_pos - enemy.pos;
    let dist = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));

    match enemy.ai.sub_state {
        EnemySubState::BruteChase => {
            if phase >= 2 && enemy.ai.gun_idx & BRUTE_ROARED_BIT == 0 {
                // Berserk roar, once: a pound windup with no pounds in it.
                enemy.ai.gun_idx |= BRUTE_ROARED_BIT;
                enemy.vel = Vec2::ZERO;
                enemy.ai.burst_left = 0;
                enemy.ai.volley_mode = 0;
                enemy.ai.sub_state = EnemySubState::BrutePoundWindup;
                enemy.ai.sub_timer = BRUTE_POUND_WINDUP;
                return;
            }
            let speed_mod = if enemy.ai.persona == BossPersona::Aggressive {
                0.72
            } else {
                0.62
            };
            boss_move_toward(enemy, perception.player_pos, speed_mod, ctx);
            if timer > 0.0 {
                return;
            }
            enemy.vel = Vec2::ZERO;
            match brute_pick_move(enemy, dist) {
                BruteMove::Pound => {
                    brute_start_pounds(enemy, ctx, difficulty, 2 + phase.clamp(0, 2))
                }
                BruteMove::Leap => brute_start_leaps(enemy, ctx, perception.player_pos),
                BruteMove::Fault => {
                    brute_remember(enemy, BruteMove::Fault);
                    enemy.ai.charge_dir = dir_to;
                    enemy.ai.sub_state = EnemySubState::BruteSeismicWindup;
                    enemy.ai.sub_timer = BRUTE_STOMP_WINDUP;
                }
                BruteMove::Boulder => {
                    brute_remember(enemy, BruteMove::Boulder);
                    let pred =
                        boss_predict_target(enemy, 250.0, 0.50, 0.20, perception, skill, ctx);
                    enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
                    let lat = perp(enemy.ai.charge_dir);
                    for (slot, off) in [-85.0_f32, 0.0, 85.0].into_iter().enumerate() {
                        enemy.ai.summon_targets[slot] = clamp_entity_to_map(
                            pred + lat * off,
                            ctx.room_radius,
                            34.0,
                            ctx.map_type,
                        );
                    }
                    enemy.ai.summon_target_count = 3;
                    enemy.ai.sub_state = EnemySubState::BruteBoulderWindup;
                    enemy.ai.sub_timer = 0.62;
                }
                BruteMove::Rush => {
                    brute_remember(enemy, BruteMove::Rush);
                    let pred = boss_predict_target(
                        enemy,
                        brute_charge_speed(enemy.speed, phase),
                        0.22,
                        0.15,
                        perception,
                        skill,
                        ctx,
                    );
                    enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
                    enemy.ai.volley_mode = 0;
                    enemy.ai.burst_left = phase; // extra follow-up charges after wall impact
                    enemy.ai.sub_state = EnemySubState::BruteTelegraph;
                    enemy.ai.sub_timer = brute_charge_windup_time(enemy);
                }
            }
        }
        EnemySubState::BrutePoundWindup => {
            let roar = enemy.ai.burst_left <= 0;
            enemy.vel = Vec2::ZERO;
            if enemy.ai.volley_mode == 1 {
                // Stride in on the player between pounds, then raise the fists where it stops.
                if before > BRUTE_POUND_RAISE {
                    let reach = enemy.radius + 20.0;
                    if dist > reach {
                        let stride = BRUTE_POUND_STEP / (BRUTE_POUND_GAP - BRUTE_POUND_RAISE);
                        boss_move_toward(
                            enemy,
                            perception.player_pos,
                            stride / enemy.speed.max(1.0),
                            ctx,
                        );
                    }
                    if timer <= BRUTE_POUND_RAISE {
                        let dmg = brute_damage(difficulty, ctx.wave, 12.0);
                        push_slam(
                            ctx.traps,
                            &enemy.behavior,
                            enemy.pos,
                            BRUTE_POUND_RADIUS,
                            dmg,
                            BRUTE_POUND_RAISE,
                        );
                    }
                }
            }
            if timer > 0.0 {
                return;
            }
            if roar {
                let mut ring = ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, 420.0, 0)
                    .with_speed(320.0)
                    .with_color([255, 70, 50]);
                // Already spent: it can neither hurt nor count as a dodge.
                ring.hit_done = true;
                push_shock_ring(ctx.shock_rings, ring);
                brute_start_leaps(enemy, ctx, perception.player_pos);
                return;
            }
            // A combo sends out many rings, so each one costs less than the fist that raised it.
            let dmg = (brute_damage(difficulty, ctx.wave, 11.0) * 3 / 4).max(1);
            let ring = ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, 420.0, dmg);
            let last = enemy.ai.burst_left == 1;
            push_shock_ring(ctx.shock_rings, ring.clone());
            if last && phase >= 2 {
                push_shock_ring(ctx.shock_rings, ring.with_delay(0.35));
            }
            if last {
                brute_recover(enemy);
            } else {
                enemy.ai.burst_left -= 1;
                enemy.ai.volley_mode = 1;
                enemy.ai.sub_timer = BRUTE_POUND_GAP;
            }
        }
        EnemySubState::BruteLeapWindup => {
            enemy.vel = Vec2::ZERO;
            // The marker follows the player, then locks.
            if timer > BRUTE_LEAP_LOCK {
                enemy.ai.move_target = brute_landing_spot(enemy, perception.player_pos, ctx);
                enemy.ai.charge_dir = safe_dir(enemy.ai.move_target - enemy.pos, dir_to);
            }
            if timer <= 0.0 {
                enemy.ai.dash_target = enemy.pos;
                enemy.ai.sub_state = EnemySubState::BruteLeap;
                enemy.ai.sub_timer = BRUTE_LEAP_TIME;
            }
        }
        EnemySubState::BruteLeap => {
            let next = if timer <= 0.0 {
                enemy.ai.move_target
            } else {
                brute_leap_point(
                    enemy.ai.dash_target,
                    enemy.ai.move_target,
                    brute_leap_progress(enemy),
                    ctx,
                )
            };
            enemy.vel = (next - enemy.pos) / ctx.dt.max(1e-5);
            enemy.pos = next;
            if timer > 0.0 {
                return;
            }
            enemy.vel = Vec2::ZERO;
            // The marker has been on the ground since the crouch, so the slam lands at once.
            let slam = brute_damage(difficulty, ctx.wave, 14.0);
            append_trap_capped(
                ctx.traps,
                Trap::new(enemy.pos, brute_leap_radius(enemy), slam, 0.4, 0.0, "slam")
                    .with_source(&enemy.behavior),
            );
            let dmg = brute_damage(difficulty, ctx.wave, 11.0);
            push_shock_ring(
                ctx.shock_rings,
                ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, 360.0, dmg),
            );
            let debris = brute_damage(difficulty, ctx.wave, 8.0);
            fire_ring(
                ctx.projectiles,
                enemy.pos,
                6,
                190.0,
                debris,
                1.8,
                dir_to.y.atan2(dir_to.x).to_degrees() + 30.0,
                "plasma",
                &enemy.behavior,
            );
            enemy.ai.burst_left -= 1;
            if enemy.ai.burst_left > 0 {
                enemy.ai.volley_mode += 1;
                brute_start_leap_windup(enemy, ctx, perception.player_pos);
            } else {
                brute_recover(enemy);
            }
        }
        EnemySubState::BruteTelegraph => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::BruteCharge;
                enemy.ai.sub_timer = brute_charge_time(enemy);
            }
        }
        EnemySubState::BruteCharge => {
            let charge_dir = safe_dir(enemy.ai.charge_dir, dir_to);
            let charge_speed = brute_charge_speed(enemy.speed, phase);
            enemy.vel = charge_dir * charge_speed;
            enemy.pos += enemy.vel * ctx.dt;
            let clamped =
                clamp_entity_to_map(enemy.pos, ctx.room_radius, enemy.radius + 6.0, ctx.map_type);
            if (clamped - enemy.pos).length_squared() > 1e-4 {
                enemy.pos = clamped;
                enemy.vel = Vec2::ZERO;
                let dmg = brute_damage(difficulty, ctx.wave, 11.0);
                push_shock_ring(
                    ctx.shock_rings,
                    ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, 300.0, dmg)
                        .with_delay(0.35),
                );
                // The impact shakes rubble loose behind the brute.
                let rubble = brute_damage(difficulty, ctx.wave, 11.0);
                for deg in [-55.0_f32, 0.0, 55.0] {
                    let pos = clamp_entity_to_map(
                        enemy.pos - charge_dir.rotated_deg(deg) * 115.0,
                        ctx.room_radius,
                        12.0,
                        ctx.map_type,
                    );
                    let meteor = brute_rubble(enemy, pos, CRASH_RUBBLE_RADIUS, rubble, 0.9);
                    ctx.boss_meteors.push(meteor);
                }
                // The crash is the punish window, and it rattles the break gauge.
                let gauge = &mut enemy.ai.break_gauge;
                gauge.fill = (gauge.fill + BRUTE_CRASH_BREAK_FILL).min(0.99);
                gauge.idle = 0.0;
                if enemy.ai.burst_left > 0 {
                    enemy.ai.burst_left -= 1;
                    enemy.ai.volley_mode = 1;
                } else {
                    enemy.ai.volley_mode = 0;
                }
                enemy.ai.sub_state = EnemySubState::BruteStun;
                enemy.ai.sub_timer = BRUTE_CRASH_STUN;
            } else if timer <= 0.0 {
                // A charge that runs out in the open skids into a single pound.
                enemy.vel = Vec2::ZERO;
                brute_start_pounds(enemy, ctx, difficulty, 1);
            }
        }
        EnemySubState::BruteSeismicWindup => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                let aim = safe_dir(enemy.ai.charge_dir, dir_to);
                let dmg = brute_damage(difficulty, ctx.wave, 12.0);
                let lines: &[f32] = if phase >= 1 {
                    &[-28.0, 0.0, 28.0]
                } else {
                    &[0.0]
                };
                for &deg in lines {
                    let dir = aim.rotated_deg(deg);
                    for i in 0..FAULT_METEORS {
                        let reach = enemy.radius + 30.0 + i as f32 * FAULT_SPACING;
                        let pos = enemy.pos + dir * reach;
                        if !arena_inside(pos, ctx.room_radius, ctx.map_type) {
                            continue;
                        }
                        let warn = 0.7 + i as f32 * 0.09;
                        let meteor = brute_rubble(enemy, pos, FAULT_RADIUS, dmg, warn);
                        ctx.boss_meteors.push(meteor);
                    }
                }
                brute_recover(enemy);
            }
        }
        EnemySubState::BruteBoulderWindup => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                let fuse = 1.05;
                let dmg = brute_damage(difficulty, ctx.wave, 12.0);
                for &landing in enemy
                    .ai
                    .summon_targets
                    .iter()
                    .take(enemy.ai.summon_target_count as usize)
                {
                    let vel = (landing - enemy.pos) / fuse;
                    ctx.projectiles.push(
                        Projectile::new(enemy.pos, vel, dmg, fuse, "enemy", "slag_boulder")
                            .with_source(&enemy.behavior),
                    );
                }
                enemy.ai.summon_target_count = 0;
                brute_recover(enemy);
            }
        }
        EnemySubState::BruteStun => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                if enemy.ai.volley_mode == 1 {
                    let pred = boss_predict_target(
                        enemy,
                        brute_charge_speed(enemy.speed, phase),
                        0.20,
                        0.15,
                        perception,
                        skill,
                        ctx,
                    );
                    enemy.ai.volley_mode = 2;
                    enemy.ai.sub_state = EnemySubState::BruteTelegraph;
                    enemy.ai.sub_timer = BRUTE_FOLLOWUP_TELEGRAPH_TIME;
                    enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
                } else {
                    brute_recover(enemy);
                }
            }
        }
        EnemySubState::BruteRecover => {
            enemy.vel = Vec2::ZERO;
            if timer <= 0.0 {
                // A due signature needs a free frame to start on.
                if phase >= 2 && enemy.ai.signature_cd <= 0.0 {
                    enemy.ai.sub_state = EnemySubState::None;
                } else {
                    enemy.ai.sub_state = EnemySubState::BruteChase;
                    enemy.ai.sub_timer = rage_cooldown(enemy, if phase == 0 { 1.3 } else { 0.9 });
                }
            }
        }
        _ => {}
    }
}

// ============================================================================
// WAVE 30 — OCULAR ABYSS (`boss_abyss_gaze`) — COMPLETE REDESIGN
// Gimmick: Abyssal Containment Cage (tightens player movement boundary while player
// shots pass freely through!) + Choreographed Void Meteor Rain + 6-Tendril Salvo & Iris Scissor Sweep
// ============================================================================
fn safe_abyss_cage_center(
    player_pos: Vec2,
    target_r: f32,
    room_radius: f32,
    map_type: &str,
) -> Vec2 {
    if map_type == MAP_DONUT {
        let pit_r = room_radius * DONUT_INNER_RATIO;
        let mid_r = (pit_r + room_radius) * 0.5;
        let dir = safe_dir(player_pos, Vec2::new(0.0, -1.0));
        return dir * mid_r;
    }
    if map_type == MAP_CROSS {
        let cap = (room_radius * 0.25).max(40.0);
        return Vec2::new(player_pos.x.clamp(-cap, cap), player_pos.y.clamp(-cap, cap));
    }
    let max_center = (room_radius - target_r - 28.0).max(20.0);
    if player_pos.length() > max_center {
        player_pos.normalized() * max_center
    } else {
        player_pos
    }
}

fn update_boss_abyss_gaze(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
) {
    let phase = enemy.ai.phase;
    let persona = enemy.ai.persona;
    let dvec = perception.player_pos - enemy.pos;
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let active_cage = ctx
        .arena_cages
        .iter()
        .find(|c| c.owner_id == enemy.id)
        .map(|c| (c.center, c.current_radius));

    // Rim orbit around the active Abyssal Cage (or player orbit when cage is open)
    let hold_still = matches!(
        enemy.ai.sub_state,
        EnemySubState::AbyssTelegraph
            | EnemySubState::AbyssCageWindup
            | EnemySubState::AbyssScissorWindup
    );
    if !hold_still {
        let orbit_sign = match persona {
            BossPersona::Cautious => -1.0,
            BossPersona::Trickster => {
                if (enemy.t / 3.8).floor() as i32 % 2 == 0 {
                    1.0
                } else {
                    -1.0
                }
            }
            BossPersona::Aggressive => 1.0,
        };
        let (anchor, orbit_r) = if let Some((c_center, c_r)) = active_cage {
            (c_center, c_r + 48.0)
        } else {
            (perception.player_pos, 240.0)
        };
        let from_anchor = safe_dir(enemy.pos - anchor, -dir_to);
        let tangent = perp(from_anchor) * orbit_sign;
        let orbit_pt = anchor + safe_dir(from_anchor + tangent * 0.55, tangent) * orbit_r;
        boss_move_toward(enemy, orbit_pt, 0.98, ctx);
    } else {
        enemy.vel = Vec2::ZERO;
    }

    if enemy.ai.sub_state == EnemySubState::None {
        enemy.attack_cd -= ctx.dt;
        if enemy.attack_cd > 0.0 {
            return;
        }
        let step_slot = enemy.ai.gun_idx % 3;
        enemy.ai.gun_idx += 1;

        if step_slot == 0 && active_cage.is_none() {
            // Move 1: Cast Abyssal Containment Cage + follow directly into 6-Tendril Salvo
            let cage_r = (match phase {
                0 => 275.0_f32,
                1 => 255.0,
                _ => 240.0,
            })
            .min(ctx.room_radius * 0.62);
            let center = safe_abyss_cage_center(
                perception.player_pos,
                cage_r,
                ctx.room_radius,
                ctx.map_type,
            );
            enemy.ai.move_target = center;
            enemy.ai.laser_tick = cage_r;
            enemy.ai.sub_state = EnemySubState::AbyssCageWindup;
            enemy.ai.sub_timer = 0.68;
        } else if step_slot == 1 {
            // Move 2: Choreographed Void Meteor Rain spectacle inside the cage/zone!
            let total_meteors = match phase {
                0 => 5,
                1 => 8,
                _ => 11,
            };
            enemy.ai.burst_left = total_meteors;
            enemy.ai.laser_tick = 0.05;
            enemy.ai.sniper_aim = dir_to; // tracks safe corridor angle across waves
            enemy.ai.sub_state = EnemySubState::AbyssMeteorRain;
            enemy.ai.sub_timer = (total_meteors as f32 * 0.28 + 0.55).min(3.4);
        } else if step_slot == 2 {
            // Move 3: Converging Iris Scissor Beams across the caged space -> then drop cage!
            let pred = boss_predict_target(enemy, 320.0, 0.35, 0.15, perception, skill, ctx);
            enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
            enemy.ai.sub_state = EnemySubState::AbyssScissorWindup;
            enemy.ai.sub_timer = 0.72;
        } else {
            // 6-Tendril Whip Salvo
            let proj_speed = 224.0 + (ctx.wave as f32) * 1.5;
            let pred = boss_predict_target(enemy, proj_speed, 0.45, 0.18, perception, skill, ctx);
            enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
            enemy.ai.volley_mode =
                i32::from(phase >= 2 && perception.smoothed_vel.dot(dir_to.perp()).abs() > 68.0);
            let start_rad = ((enemy.t + ABYSS_GAZE_TELEGRAPH) * 32.0).to_radians();
            enemy.ai.sniper_aim = Vec2::new(start_rad.cos(), start_rad.sin());
            enemy.ai.sub_state = EnemySubState::AbyssTelegraph;
            enemy.ai.sub_timer = ABYSS_GAZE_TELEGRAPH;
        }
        return;
    }

    enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);

    match enemy.ai.sub_state {
        EnemySubState::AbyssCageWindup => {
            if enemy.ai.sub_timer <= 0.0 {
                let cage_r = enemy.ai.laser_tick.max(180.0);
                ctx.arena_cages.retain(|c| c.owner_id != enemy.id);
                ctx.arena_cages.push(ArenaCage {
                    owner_id: enemy.id,
                    source: enemy.behavior.clone(),
                    center: enemy.ai.move_target,
                    start_radius: (cage_r + 125.0).min(ctx.room_radius * 0.92),
                    target_radius: cage_r,
                    current_radius: (cage_r + 125.0).min(ctx.room_radius * 0.92),
                    warn_total: 1.15,
                    warn_left: 1.15,
                    ttl: 5.5,
                    escaped: false,
                });
                // Immediately follow cage setup with a crisp 6-Tendril Whip Salvo
                let proj_speed = 224.0 + (ctx.wave as f32) * 1.5;
                let pred =
                    boss_predict_target(enemy, proj_speed, 0.42, 0.18, perception, skill, ctx);
                enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
                let start_rad = ((enemy.t + ABYSS_GAZE_TELEGRAPH) * 32.0).to_radians();
                enemy.ai.sniper_aim = Vec2::new(start_rad.cos(), start_rad.sin());
                enemy.ai.sub_state = EnemySubState::AbyssTelegraph;
                enemy.ai.sub_timer = 0.56;
            }
        }
        EnemySubState::AbyssTelegraph => {
            if enemy.ai.sub_timer <= 0.0 {
                let proj_speed = 224.0 + (ctx.wave as f32) * 1.5;
                let dmg = boss_damage(difficulty, ctx.wave, 6.5, 0.13, 18);
                let aim = safe_dir(enemy.ai.charge_dir, dir_to);
                let ring_start_deg = enemy
                    .ai
                    .sniper_aim
                    .y
                    .atan2(enemy.ai.sniper_aim.x)
                    .to_degrees();
                // 6-Tendril staggered whip volley (3 tendrils left + 3 tendrils right with speed stagger)
                for idx in 0..6 {
                    let frac = (idx as f32 - 2.5) / 2.5;
                    let deg = frac * abyss_fan_half_angle(enemy);
                    let d_shot = aim.rotated_deg(deg);
                    let spd = proj_speed * (0.86 + 0.12 * ((idx % 3) as f32));
                    let socket = enemy.pos + d_shot * (enemy.radius * 0.85);
                    ctx.projectiles.push(
                        Projectile::new(socket, d_shot * spd, dmg, 2.5, "enemy", "plasma")
                            .with_source(&enemy.behavior),
                    );
                }
                if phase >= 1 {
                    fire_ring(
                        ctx.projectiles,
                        enemy.pos,
                        8,
                        proj_speed * 0.78,
                        (dmg - 1).max(1),
                        2.35,
                        ring_start_deg,
                        "bullet",
                        &enemy.behavior,
                    );
                }
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd =
                    rage_cooldown(enemy, boss_cd(difficulty, 1.35, phase, 0.72, persona));
            }
        }
        EnemySubState::AbyssMeteorRain => {
            enemy.ai.laser_tick -= ctx.dt;
            if enemy.ai.burst_left > 0 && enemy.ai.laser_tick <= 0.0 {
                enemy.ai.burst_left -= 1;
                enemy.ai.laser_tick = match phase {
                    0 => 0.34,
                    1 => 0.28,
                    _ => 0.23,
                };
                let (center, rad_bound) = active_cage.unwrap_or((perception.player_pos, 260.0));
                let m_dmg = boss_damage(difficulty, ctx.wave, 13.0, 0.20, 26);
                let m_rad = 54.0;
                // Keep a continuous safe dodge arc around `safe_ang` so every meteor shower is fair!
                let safe_ang = enemy.ai.sniper_aim.y.atan2(enemy.ai.sniper_aim.x);
                let idx = enemy.ai.burst_left as f32;
                let candidate_ang = safe_ang + 0.85 + idx * (TAU / 5.4);
                let dist_r = if enemy.ai.burst_left % 3 == 0 {
                    // Pressure player's current spot occasionally to force movement!
                    (perception.player_pos - center)
                        .length()
                        .min(rad_bound - 46.0)
                } else {
                    ctx.rng.range_f32(55.0, (rad_bound - 46.0).max(75.0))
                };
                let raw_pt = if enemy.ai.burst_left % 3 == 0 {
                    perception.player_pos + perception.smoothed_vel * 0.22
                } else {
                    center + Vec2::new(candidate_ang.cos(), candidate_ang.sin()) * dist_r
                };
                let clamped =
                    clamp_entity_to_map(raw_pt, ctx.room_radius, m_rad * 0.65, ctx.map_type);
                ctx.boss_meteors.push(BossMeteor {
                    owner_id: enemy.id,
                    source: enemy.behavior.clone(),
                    pos: clamped,
                    radius: m_rad,
                    damage: m_dmg,
                    warn_total: 0.85,
                    warn_left: 0.85,
                    color: [175, 130, 255],
                });
            }
            if enemy.ai.sub_timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd = rage_cooldown(enemy, 0.95);
            }
        }
        EnemySubState::AbyssScissorWindup => {
            if enemy.ai.sub_timer <= 0.0 {
                let aim = safe_dir(enemy.ai.charge_dir, dir_to);
                let beam_len = ctx.room_radius * (DIAMOND_EXTENT_RATIO * 1.55);
                let ldmg = boss_damage(difficulty, ctx.wave, 11.5, 0.20, 25);
                let offsets: &[f32] = if phase >= 2 {
                    &[-26.0, 0.0, 26.0]
                } else {
                    &[-20.0, 20.0]
                };
                for &off in offsets {
                    let bdir = aim.rotated_deg(off);
                    ctx.lasers.push(
                        LaserBeam::new(
                            enemy.pos,
                            enemy.pos + bdir * beam_len,
                            ldmg,
                            9.0,
                            0.16,
                            0.62,
                            [190, 215, 255],
                            "enemy",
                        )
                        .with_source(&enemy.behavior),
                    );
                }
                // Drop the Containment Cage after Iris Scissor Sweep for an open-arena punish window!
                ctx.arena_cages.retain(|c| c.owner_id != enemy.id);
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd =
                    rage_cooldown(enemy, boss_cd(difficulty, 1.65, phase, 0.95, persona));
            }
        }
        _ => {
            enemy.ai.sub_state = EnemySubState::None;
        }
    }
}

// ============================================================================
// WAVE 35 — ORIGIN NEXUS (`boss_womb_core`) — COMPLETE REDESIGN
// Gimmick: Elden Ring-Style Gimbal Spear Phalanx (hovering crescent arc of 6/9/12
// crystal spears launched in tight rapid succession!) + Impaling Pulse Stakes + Heartbeat Nova
// ============================================================================
fn spawn_nexus_phalanx_arc(
    enemy: &Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    difficulty: &str,
) {
    let phase = enemy.ai.phase;
    let count: usize = match phase {
        0 => 6,
        1 => 9,
        _ => 12,
    };
    let cadence = match phase {
        0 => 0.18,
        1 => 0.15,
        _ => 0.13,
    };
    let speed = 435.0 + (phase as f32) * 28.0 + (ctx.wave as f32) * 1.4;
    let dmg = boss_damage(difficulty, ctx.wave, 11.4, 0.16, 26);
    let to_p = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
    let base_ang = to_p.y.atan2(to_p.x);
    let arc_r = enemy.radius + 46.0;

    for i in 0..count {
        let (ang, order_idx) = if phase >= 2 {
            // Phase III: Twin Mirrored Dual-Arcs (left 6 + right 6) alternating fire!
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let local = i / 2;
            let frac = local as f32 / 5.0; // 0..1
            let a = base_ang + side * (0.35 + frac * 1.45);
            (a, i)
        } else if phase == 1 {
            // Phase II: Outer-to-inner pincer cascade
            let frac = (i as f32 / (count - 1) as f32) - 0.5;
            let a = base_ang + frac * 2.15;
            let dist_from_edge = i.min(count - 1 - i);
            let ord = dist_from_edge * 2 + usize::from(i >= count / 2);
            (a, ord)
        } else {
            // Phase I: Clean left-to-right crescent sweep
            let frac = (i as f32 / (count - 1) as f32) - 0.5;
            let a = base_ang + frac * 1.85;
            (a, i)
        };
        let offset = Vec2::new(ang.cos(), ang.sin()) * arc_r;
        let sid = *ctx.next_id;
        *ctx.next_id += 1;
        ctx.phalanx_spears.push(PhalanxSpear {
            id: sid,
            owner_id: enemy.id,
            source: enemy.behavior.clone(),
            pos: enemy.pos + offset,
            dir: to_p,
            orbit_offset: offset,
            stage_delay: 0.28 + (order_idx as f32) * cadence,
            lock_total: 0.24,
            lock_left: 0.24,
            speed,
            damage: dmg,
            embed_as_stake: false,
            stake_target: Vec2::ZERO,
            launched: false,
            ttl: 2.2,
        });
    }
}

/// Spoke lanes out of the nexus, one through where the player is heading. From phase II a second
/// set follows in the middle of the first set's gaps.
fn burst_arteries(
    enemy: &Enemy,
    ctx: &BehaviorContext<'_>,
    perception: &Perception,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
    warn: f32,
) {
    let lead = perception.player_pos + perception.smoothed_vel * warn;
    let aim = safe_dir(lead - enemy.pos, Vec2::new(1.0, 0.0));
    let dmg = boss_damage(difficulty, ctx.wave, 10.8, 0.2, 26);
    let step = 360.0 / ARTERY_SPOKES as f32;
    let echo = phase_value(ARTERY_ECHO, enemy.ai.phase);
    for set in 0..if echo > 0.0 { 2 } else { 1 } {
        for i in 0..ARTERY_SPOKES {
            let dir = aim.rotated_deg((i as f32 + set as f32 * 0.5) * step);
            let end = enemy.pos + dir * (ctx.room_radius * 1.6);
            let line = ThunderLine::new(
                enemy.pos,
                end,
                dmg,
                ARTERY_WIDTH,
                0.4,
                warn + set as f32 * echo,
                [255, 90, 140],
                "enemy",
            )
            .with_warning_start(set as f32 * warn)
            .with_source(&enemy.behavior);
            thunders.push(line);
        }
    }
}

fn push_nexus_meteor(
    enemy: &Enemy,
    ctx: &mut BehaviorContext<'_>,
    pos: Vec2,
    radius: f32,
    damage: i32,
    warn: f32,
) {
    ctx.boss_meteors.push(BossMeteor {
        owner_id: enemy.id,
        source: enemy.behavior.clone(),
        pos,
        radius,
        damage,
        warn_total: warn,
        warn_left: warn,
        color: [255, 105, 168],
    });
}

fn contract_systole(enemy: &Enemy, ctx: &mut BehaviorContext<'_>, difficulty: &str, warn: f32) {
    let dmg = boss_damage(difficulty, ctx.wave, 13.2, 0.2, 28);
    for ring in SYSTOLE_RINGS {
        let count = (TAU * ring / SYSTOLE_SPACING).ceil() as i32;
        for i in 0..count {
            let a = i as f32 / count as f32 * TAU;
            let pos = enemy.pos + Vec2::new(a.cos(), a.sin()) * ring;
            if arena_inside(pos, ctx.room_radius, ctx.map_type) {
                push_nexus_meteor(enemy, ctx, pos, SYSTOLE_METEOR_RADIUS, dmg, warn);
            }
        }
    }
}

fn update_boss_womb_core(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
) {
    let phase = enemy.ai.phase;
    let persona = enemy.ai.persona;
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir_to = safe_dir(dvec, Vec2::new(1.0, 0.0));

    let desired = match phase {
        0 => 245.0,
        1 => 230.0,
        _ => 215.0,
    };
    let orbit_pt = if d > desired + 25.0 {
        perception.player_pos
    } else if d < desired - 25.0 {
        enemy.pos - dir_to * 140.0 + perp(dir_to) * 90.0
    } else {
        enemy.pos + perp(dir_to) * 150.0
    };
    let move_mult = match enemy.ai.sub_state {
        // Rooted while its own heartbeat rings are on the floor.
        EnemySubState::NexusSystole | EnemySubState::NexusDiastole => 0.0,
        EnemySubState::NexusPhalanxWindup => 0.35,
        _ => 0.86,
    };
    boss_move_toward(enemy, orbit_pt, move_mult, ctx);

    if enemy.ai.sub_state == EnemySubState::None {
        enemy.attack_cd -= ctx.dt;
        if enemy.attack_cd > 0.0 {
            return;
        }
        let step_slot = enemy.ai.gun_idx % 5;
        enemy.ai.gun_idx += 1;

        if step_slot == 3 {
            // Move 4: Artery Burst (spoke lanes; thread the gaps)
            let warn = phase_value(ARTERY_WARN, phase);
            burst_arteries(enemy, ctx, perception, difficulty, thunders, warn);
            enemy.ai.sub_state = EnemySubState::NexusArteryWindup;
            enemy.ai.sub_timer = warn + phase_value(ARTERY_ECHO, phase);
        } else if step_slot == 4 {
            // Move 5: Systole (get in close or far out before the rings contract)
            let warn = phase_value(SYSTOLE_WARN, phase);
            contract_systole(enemy, ctx, difficulty, warn);
            enemy.ai.sub_state = EnemySubState::NexusSystole;
            enemy.ai.sub_timer = warn;
        } else if step_slot == 0 {
            // Move 1: Gimbal Spear Phalanx (Elden Ring-style floating crescent spear cascade!)
            enemy.ai.charge_dir = dir_to;
            enemy.ai.sub_state = EnemySubState::NexusPhalanxWindup;
            enemy.ai.sub_timer = 0.55;
        } else if step_slot == 1 {
            // Move 2: Impaling Pulse Stakes (fan of spears embedding as chain-detonating stakes!)
            let pred = boss_predict_target(enemy, 380.0, 0.45, 0.15, perception, skill, ctx);
            enemy.ai.move_target = pred;
            enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
            enemy.ai.sub_state = EnemySubState::NexusStakesWindup;
            enemy.ai.sub_timer = 0.62;
        } else {
            // Move 3: Heartbeat Nova (paired womb_warn/womb_pulse floor zones + star orbs)
            let crosswise_speed = perception.smoothed_vel.dot(dir_to.perp());
            let split = phase >= 2 && crosswise_speed.abs() > 60.0;
            let pulse_r = if split {
                62.0
            } else if phase < 2 {
                88.0
            } else {
                98.0
            };
            let pulse_dmg = boss_damage(difficulty, ctx.wave, 14.4, 0.2, 30);
            let pred = boss_predict_target(enemy, 230.0, 0.45, 0.15, perception, skill, ctx);
            let pulse_pos = match persona {
                BossPersona::Aggressive => perception.player_pos,
                BossPersona::Cautious => enemy.pos + dir_to * 150.0,
                BossPersona::Trickster => pred,
            };
            let lateral = dir_to.perp();
            let (offsets, count) = if split {
                ([-78.0, 78.0], 2)
            } else {
                ([0.0, 0.0], 1)
            };
            let mut last_center: Option<Vec2> = None;
            for offset in offsets.into_iter().take(count) {
                let center = clamp_entity_to_map(
                    pulse_pos + lateral * offset,
                    ctx.room_radius,
                    pulse_r + 28.0,
                    ctx.map_type,
                );
                if last_center.is_some_and(|first| (center - first).length() < pulse_r * 2.1) {
                    continue;
                }
                if !append_trap_pair_capped(
                    ctx.traps,
                    Trap::new(
                        center,
                        pulse_r + 16.0,
                        0,
                        WOMB_PULSE_TELEGRAPH,
                        WOMB_PULSE_TELEGRAPH,
                        "womb_warn",
                    )
                    .with_source(&enemy.behavior),
                    Trap::new(
                        center,
                        pulse_r,
                        pulse_dmg,
                        0.9,
                        WOMB_PULSE_TELEGRAPH,
                        "womb_pulse",
                    )
                    .with_source(&enemy.behavior),
                ) {
                    break;
                }
                last_center = Some(center);
            }
            enemy.ai.charge_dir = safe_dir(pred - enemy.pos, dir_to);
            let ring_rad = ((enemy.t + WOMB_PULSE_TELEGRAPH) * 28.0).to_radians();
            enemy.ai.sniper_aim = Vec2::new(ring_rad.cos(), ring_rad.sin());
            enemy.ai.sub_state = EnemySubState::WombPulseTelegraph;
            enemy.ai.sub_timer = WOMB_PULSE_TELEGRAPH;
        }
        return;
    }

    enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);

    match enemy.ai.sub_state {
        EnemySubState::NexusPhalanxWindup => {
            if enemy.ai.sub_timer <= 0.0 {
                spawn_nexus_phalanx_arc(enemy, ctx, perception, difficulty);
                enemy.ai.sub_state = EnemySubState::NexusPhalanxCascade;
                enemy.ai.sub_timer = match phase {
                    0 => 1.55,
                    1 => 1.80,
                    _ => 2.05,
                };
            }
        }
        EnemySubState::NexusPhalanxCascade => {
            let still_staged = ctx
                .phalanx_spears
                .iter()
                .any(|s| s.owner_id == enemy.id && !s.launched);
            if enemy.ai.sub_timer <= 0.0 && !still_staged {
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd = pace_gap(enemy, difficulty);
            }
        }
        EnemySubState::NexusStakesWindup => {
            if enemy.ai.sub_timer <= 0.0 {
                let count: usize = (3 + phase).min(5) as usize;
                let aim = safe_dir(enemy.ai.charge_dir, dir_to);
                let lat = perp(aim);
                let base_target = enemy.ai.move_target;
                let dmg = boss_damage(difficulty, ctx.wave, 13.8, 0.18, 29);
                for i in 0..count {
                    let centered = i as f32 - (count - 1) as f32 * 0.5;
                    let stake_pt = clamp_entity_to_map(
                        base_target + lat * (centered * 68.0),
                        ctx.room_radius,
                        32.0,
                        ctx.map_type,
                    );
                    let sdir = safe_dir(stake_pt - enemy.pos, aim);
                    let sid = *ctx.next_id;
                    *ctx.next_id += 1;
                    ctx.phalanx_spears.push(PhalanxSpear {
                        id: sid,
                        owner_id: enemy.id,
                        source: enemy.behavior.clone(),
                        pos: enemy.pos + sdir * (enemy.radius + 14.0),
                        dir: sdir,
                        orbit_offset: sdir * (enemy.radius + 14.0),
                        stage_delay: (i as f32) * 0.10,
                        lock_total: 0.22,
                        lock_left: 0.22,
                        speed: 410.0,
                        damage: dmg,
                        embed_as_stake: true,
                        stake_target: stake_pt,
                        launched: false,
                        ttl: 1.8,
                    });
                }
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd = pace_gap(enemy, difficulty);
            }
        }
        EnemySubState::WombPulseTelegraph => {
            if enemy.ai.sub_timer <= 0.0 {
                let proj_speed = 216.0 + (ctx.wave as f32) * 1.8;
                let dmg = boss_damage(difficulty, ctx.wave, 7.8, 0.15, 23);
                let aim = safe_dir(enemy.ai.charge_dir, dir_to);
                let ring_start_deg = enemy
                    .ai
                    .sniper_aim
                    .y
                    .atan2(enemy.ai.sniper_aim.x)
                    .to_degrees();
                let src = enemy.behavior.clone();
                fire_fan(
                    ctx.projectiles,
                    enemy.pos,
                    aim,
                    rage_volley(enemy, 5 + phase),
                    72.0,
                    proj_speed,
                    dmg,
                    2.55,
                    "plasma",
                    &src,
                );
                fire_ring(
                    ctx.projectiles,
                    enemy.pos,
                    6 + phase * 2,
                    proj_speed * 0.80,
                    (dmg - 1).max(1),
                    2.45,
                    ring_start_deg,
                    "bullet",
                    &src,
                );
                enemy.ai.sub_state = EnemySubState::None;
                enemy.ai.sub_timer = 0.0;
                enemy.attack_cd = pace_gap(enemy, difficulty);
            }
        }
        EnemySubState::NexusArteryWindup => {
            if enemy.ai.sub_timer <= 0.0 {
                if phase >= 2 {
                    // Phase III chains a heartbeat ring behind the spokes.
                    let dmg = boss_damage(difficulty, ctx.wave, 9.6, 0.2, 26);
                    let ring = ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, 560.0, dmg)
                        .with_color([255, 90, 140]);
                    push_shock_ring(ctx.shock_rings, ring);
                }
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd = pace_gap(enemy, difficulty);
            }
        }
        EnemySubState::NexusSystole => {
            if enemy.ai.sub_timer <= 0.0 {
                let punish = rage_cooldown(enemy, phase_value(PACE_PUNISH, phase));
                if phase >= 1 {
                    let warn = phase_value(DIASTOLE_WARN, phase);
                    let dmg = boss_damage(difficulty, ctx.wave, 13.2, 0.2, 28);
                    push_nexus_meteor(enemy, ctx, enemy.pos, DIASTOLE_RADIUS, dmg, warn);
                    enemy.ai.sub_state = EnemySubState::NexusDiastole;
                    enemy.ai.sub_timer = warn;
                } else {
                    enemy.ai.sub_state = EnemySubState::None;
                    enemy.attack_cd = punish;
                }
            }
        }
        EnemySubState::NexusDiastole => {
            if enemy.ai.sub_timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd = rage_cooldown(enemy, phase_value(PACE_PUNISH, phase));
            }
        }
        _ => {
            enemy.ai.sub_state = EnemySubState::None;
        }
    }
}

// ============================================================================
// WAVE 40 — ECLIPSE ARCHON (`boss_eclipse_archon`) — COMPLETE REDESIGN
// Gimmick: Totality Eclipse (Solar Corona / Black-Hole Gravity Pull + Rotating Safe-Corona Arc)
// + 8-Lance Boomerang Star + Fixed Shifting/Reversing Safe-Wedge Volleys + Corona Cross-Flares
// ============================================================================
fn update_boss_eclipse_archon(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    difficulty: &str,
) {
    let phase = enemy.ai.phase;
    let persona = enemy.ai.persona;
    if enemy.ai.sub_state == EnemySubState::None {
        enemy.ai.sub_state = EnemySubState::EclipseOrbit;
    }

    let to_player = perception.player_pos - enemy.pos;
    let distance = to_player.length();
    let toward = safe_dir(to_player, Vec2::new(1.0, 0.0));
    let orbit_side = match persona {
        BossPersona::Cautious => -1.0,
        BossPersona::Trickster => {
            if (enemy.t / 4.0).floor() as i32 % 2 == 0 {
                1.0
            } else {
                -1.0
            }
        }
        BossPersona::Aggressive => 1.0,
    };

    match enemy.ai.sub_state {
        EnemySubState::EclipseOrbit => {
            let desired = match phase {
                0 => 305.0,
                1 => 275.0,
                _ => 245.0,
            };
            let orbit_pt = if distance > desired + 28.0 {
                perception.player_pos
            } else if distance < desired - 28.0 {
                enemy.pos - toward * 140.0 + perp(toward) * (orbit_side * 100.0)
            } else {
                enemy.pos + perp(toward) * (orbit_side * 165.0)
            };
            boss_move_toward(enemy, orbit_pt, 0.96, ctx);

            enemy.attack_cd -= ctx.dt;
            if enemy.attack_cd <= 0.0 {
                enemy.vel = Vec2::ZERO;
                // Cycle: lances, totality, nightfall, safe-wedge volleys, corona ring.
                let move_slot = enemy.ai.gun_idx % 5;
                enemy.ai.gun_idx += 1;

                if move_slot == 0 {
                    // Move 1: 8-Lance Boomerang Star (Corona Form)
                    enemy.ai.charge_dir = toward;
                    enemy.ai.sub_state = EnemySubState::EclipseLanceWindup;
                    enemy.ai.sub_timer = 0.58;
                } else if move_slot == 1 {
                    // Move 2: Totality Eclipse (Black-Hole Gravity Pull + Rotating Safe-Corona Arc + Cross-Flares)
                    enemy.ai.charge_dir = toward;
                    enemy.ai.sub_state = EnemySubState::EclipseTotalityWindup;
                    enemy.ai.sub_timer = 0.72;
                } else if move_slot == 2 {
                    start_eclipse_chain(enemy, CHAIN_NIGHTFALL, 0.2);
                } else if move_slot == 4 {
                    start_eclipse_chain(enemy, CHAIN_CORONA, 0.65);
                } else {
                    // Move 3: Shifting / Reversing Safe-Wedge Eclipse Volleys
                    enemy.ai.sub_state = EnemySubState::EclipseCharge;
                    enemy.ai.sub_timer = if enemy.ai.rage { 0.65 } else { 0.88 };
                    enemy.ai.charge_dir = toward;
                    let lateral_speed = perception.smoothed_vel.dot(toward.perp());
                    enemy.ai.volley_mode = if phase >= 2 && lateral_speed.abs() < 52.0 {
                        2
                    } else if phase >= 1 && lateral_speed < -52.0 {
                        1
                    } else if phase >= 1 && lateral_speed > 52.0 {
                        3
                    } else {
                        0
                    };
                    enemy.ai.burst_left = 0;
                }
            }
        }
        EnemySubState::EclipseLanceWindup => {
            enemy.vel = Vec2::ZERO;
            enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
            if enemy.ai.sub_timer <= 0.0 {
                // Launch all 8 crown lances outward -> apex pause -> return slice through Event Horizon!
                let base_ang = enemy.ai.charge_dir.y.atan2(enemy.ai.charge_dir.x);
                let lance_speed = 340.0 + phase as f32 * 26.0;
                let dmg = boss_damage(difficulty, ctx.wave, 10.0, 0.16, 22);
                for i in 0..8 {
                    let ang = base_ang + (i as f32) * (TAU / 8.0);
                    let dir = Vec2::new(ang.cos(), ang.sin());
                    let mut lance = Projectile::new(
                        enemy.pos + dir * (enemy.radius + 10.0),
                        dir * lance_speed,
                        dmg,
                        2.55,
                        "enemy",
                        "boomerang_lance",
                    )
                    .with_source(&enemy.behavior);
                    lance.boomerang_stage = 0;
                    lance.boomerang_timer = 0.72;
                    lance.boomerang_owner_id = enemy.id;
                    lance.boomerang_speed = lance_speed;
                    ctx.projectiles.push(lance);
                }
                // Follow with a tight led Corona plasma burst while lances fly out
                let pred = boss_predict_target(enemy, 225.0, 0.42, 0.15, perception, skill, ctx);
                let aim = safe_dir(pred - enemy.pos, toward);
                fire_fan(
                    ctx.projectiles,
                    enemy.pos,
                    aim,
                    rage_volley(enemy, 3 + phase),
                    40.0,
                    225.0,
                    boss_damage(difficulty, ctx.wave, 6.0, 0.12, 16),
                    2.2,
                    "plasma",
                    &enemy.behavior,
                );
                // Sideways drift so the returning lance convergence shifts dynamically!
                let drift_pt = clamp_entity_to_map(
                    enemy.pos + perp(toward) * (orbit_side * 165.0),
                    ctx.room_radius,
                    36.0,
                    ctx.map_type,
                );
                enemy.ai.move_target = drift_pt;
                enemy.ai.sub_state = EnemySubState::EclipseEscape;
                enemy.ai.sub_timer = ECLIPSE_ESCAPE[phase.clamp(0, 2) as usize];
                // Later phases hunt the player while the lances are still out.
                if phase >= 1 {
                    start_eclipse_chain(enemy, CHAIN_SUNFALL, 0.3);
                }
            }
        }
        EnemySubState::EclipseTotalityWindup => {
            enemy.vel = Vec2::ZERO;
            enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
            if enemy.ai.sub_timer <= 0.0 {
                let start_ang = toward.y.atan2(toward.x);
                let pull = match phase {
                    0 => 68.0,
                    1 => 76.0,
                    _ => 84.0,
                };
                let ang_vel = orbit_side * (0.52 + phase as f32 * 0.10);
                let duration = 3.6 + phase as f32 * 0.55;
                ctx.gravity_fields.retain(|g| g.owner_id != enemy.id);
                ctx.gravity_fields.push(GravityField {
                    owner_id: enemy.id,
                    source: enemy.behavior.clone(),
                    center: enemy.pos,
                    pull_strength: pull,
                    safe_angle_rad: start_ang,
                    safe_half_arc_rad: 0.64,
                    angular_vel_rad_s: ang_vel,
                    warn_total: 0.95,
                    warn_left: 0.95,
                    ttl: duration,
                    outer_damage: boss_damage(difficulty, ctx.wave, 9.0, 0.14, 19),
                    pulse_cd: 0.45,
                });
                enemy.ai.sub_state = EnemySubState::EclipseTotalityActive;
                enemy.ai.sub_timer = duration;
                enemy.ai.laser_tick = 0.85;
            }
        }
        EnemySubState::EclipseTotalityActive => {
            enemy.vel = Vec2::ZERO;
            enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
            enemy.ai.laser_tick -= ctx.dt;
            if enemy.ai.laser_tick <= 0.0 {
                enemy.ai.laser_tick = rage_cooldown(enemy, 1.35);
                // Fire twin opposite-side Corona Cross-Flares orthogonal to the safe wedge!
                let safe_ang = ctx
                    .gravity_fields
                    .iter()
                    .find(|g| g.owner_id == enemy.id)
                    .map(|g| g.safe_angle_rad)
                    .unwrap_or_else(|| toward.y.atan2(toward.x));
                let flare_ang = safe_ang + PI * 0.5;
                let fdir = Vec2::new(flare_ang.cos(), flare_ang.sin());
                let span = ctx.room_radius * 2.0;
                let ldmg = boss_damage(difficulty, ctx.wave, 11.0, 0.18, 24);
                ctx.lasers.push(
                    LaserBeam::new(
                        enemy.pos - fdir * span,
                        enemy.pos + fdir * span,
                        ldmg,
                        9.5,
                        0.16,
                        0.72,
                        [115, 245, 225],
                        "enemy",
                    )
                    .with_source(&enemy.behavior),
                );
            }
            if enemy.ai.sub_timer <= 0.0 {
                // Close Totality with an Event Horizon Nova ring + transition into Safe-Wedge Volleys!
                let nova_dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.18, 25);
                append_trap_pair_capped(
                    ctx.traps,
                    Trap::new(enemy.pos, 145.0, 0, 0.72, 0.72, "slam_warn")
                        .with_source(&enemy.behavior),
                    Trap::new(enemy.pos, 145.0, nova_dmg, 1.05, 0.72, "slam")
                        .with_source(&enemy.behavior),
                );
                ctx.gravity_fields.retain(|g| g.owner_id != enemy.id);
                enemy.ai.sub_state = EnemySubState::EclipseCharge;
                enemy.ai.sub_timer = 0.72;
                enemy.ai.charge_dir = toward;
                enemy.ai.volley_mode = if phase >= 2 { 2 } else { 1 };
                enemy.ai.burst_left = 0;
            }
        }
        EnemySubState::EclipseCharge => {
            let locked = safe_dir(enemy.ai.charge_dir, toward);
            let drift = locked.perp() * orbit_side;
            let move_dir = steer_clear_of_obstacles(enemy, drift, ctx.obstacles);
            enemy.vel = move_dir * (enemy.speed * 0.2);
            enemy.pos = clamp_entity_to_map(
                enemy.pos + enemy.vel * ctx.dt,
                ctx.room_radius,
                34.0,
                ctx.map_type,
            );
            enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
            if enemy.ai.sub_timer <= 0.0 {
                enemy.vel = Vec2::ZERO;
                enemy.ai.sub_state = EnemySubState::EclipseBurst;
                enemy.ai.sub_timer = 0.0;
                enemy.ai.burst_left = 0;
            }
        }
        EnemySubState::EclipseBurst => {
            enemy.vel = Vec2::ZERO;
            enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
            let volley_count = 2 + phase; // 2 (P1) / 3 (P2) / 4 (P3)
            if enemy.ai.burst_left < volley_count && enemy.ai.sub_timer <= 0.0 {
                let volley = enemy.ai.burst_left;
                let count = rage_volley(enemy, 10 + phase * 2).max(3);
                let speed = 172.0 + (ctx.wave as f32) * 1.15 + (phase as f32) * 16.0;
                let damage = boss_damage(difficulty, ctx.wave, 5.5, 0.11, 16);
                let safe_angle = eclipse_safe_angle(enemy, volley);
                let gap_half_width = ECLIPSE_GAP_HALF_WIDTH;
                let start_angle = enemy.seed + volley as f32 * (TAU / (count as f32 * 2.0));

                for i in 0..count {
                    let angle = start_angle + (i as f32 / count as f32) * TAU;
                    let delta = (angle - safe_angle + PI).rem_euclid(TAU) - PI;
                    if delta.abs() < gap_half_width {
                        continue;
                    }
                    let direction = Vec2::new(angle.cos(), angle.sin());
                    ctx.projectiles.push(
                        Projectile::new(
                            enemy.pos,
                            direction * speed,
                            damage,
                            2.7,
                            "enemy",
                            if volley % 2 == 0 { "plasma" } else { "bullet" },
                        )
                        .with_source(&enemy.behavior),
                    );
                }

                enemy.ai.burst_left += 1;
                enemy.ai.sub_timer = if enemy.ai.volley_mode == 2 {
                    if volley == 0 {
                        0.46
                    } else {
                        0.34
                    }
                } else if enemy.ai.rage {
                    0.28
                } else {
                    0.36
                };
            } else if enemy.ai.burst_left >= volley_count && enemy.ai.sub_timer <= 0.0 {
                let side = toward.perp() * orbit_side;
                let escape = enemy.pos - toward * 150.0 + side * 120.0;
                enemy.ai.move_target =
                    clamp_entity_to_map(escape, ctx.room_radius, 36.0, ctx.map_type);
                enemy.ai.sub_state = EnemySubState::EclipseEscape;
                enemy.ai.sub_timer = ECLIPSE_ESCAPE[phase.clamp(0, 2) as usize];
            }
        }
        EnemySubState::EclipseEscape => {
            boss_move_toward(enemy, enemy.ai.move_target, 1.75, ctx);
            enemy.ai.sub_timer = (enemy.ai.sub_timer - ctx.dt).max(0.0);
            if (enemy.ai.move_target - enemy.pos).length() < 24.0 || enemy.ai.sub_timer <= 0.0 {
                enemy.vel = Vec2::ZERO;
                enemy.ai.sub_state = EnemySubState::EclipseOrbit;
                let gap = ECLIPSE_GAP[phase.clamp(0, 2) as usize];
                enemy.attack_cd =
                    rage_cooldown(enemy, boss_cd(difficulty, gap, 0, 0.3, persona));
            }
        }
        EnemySubState::EclipseNightfall | EnemySubState::EclipseCorona => {
            enemy.vel = Vec2::ZERO;
            enemy.ai.sub_timer += ctx.dt;
            let chain = enemy.ai.volley_mode;
            let parts = eclipse_chain(chain, phase);
            while let Some(&(at, part)) = parts.get(enemy.ai.burst_left as usize) {
                if enemy.ai.sub_timer < at {
                    break;
                }
                eclipse_part(enemy, ctx, perception, skill, difficulty, part);
                enemy.ai.burst_left += 1;
            }
            let end = parts.last().map_or(0.0, |p| p.0) + 0.6;
            if enemy.ai.sub_timer >= end {
                enemy.ai.sub_state = EnemySubState::EclipseOrbit;
                enemy.ai.burst_left = 0;
                enemy.ai.sub_timer = 0.0;
                let gap = ECLIPSE_GAP[phase.clamp(0, 2) as usize];
                enemy.attack_cd = if chain == CHAIN_NIGHTFALL {
                    ECLIPSE_PUNISH
                } else {
                    rage_cooldown(enemy, boss_cd(difficulty, gap, 0, 0.3, persona))
                };
            }
        }
        _ => {}
    }
}
