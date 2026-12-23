//! Boss signature attacks: one choreographed set piece per boss.
//!
//! Every cast opens with a silent windup, then fires beats on a fixed schedule. Each beat is a
//! telegraphed hazard (at least 0.7 s of warning) or a bullet pattern with a readable gap, so the
//! player always has a guaranteed way through.
use std::f32::consts::TAU;

use crate::sim::behaviors::BehaviorContext;
use crate::sim::bosses::{
    boss_damage, brute_damage, fire_fan, fire_ring, push_shock_ring, push_slam, BRUTE_MOLTEN,
    BRUTE_POUND_RADIUS,
};
use crate::sim::enemy::{Enemy, EnemySubState};
use crate::sim::hazards::{BossMeteor, LaserBeam, ShockRing, ThunderLine};
use crate::sim::math::{arena_inside, clamp_entity_to_map, Vec2};
use crate::sim::projectile::Projectile;
use crate::sim::steer::safe_dir;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignatureCast {
    /// Enemy-time seconds since the cast began.
    pub t: f32,
    /// Next beat of the choreography to emit.
    pub beat: u32,
    /// Direction toward the player when the cast began, in degrees. Fixes the pattern's facing.
    pub aim_deg: f32,
}

/// Silent windup before the first hazard of every signature.
const WINDUP: f32 = 0.9;
/// Enemy-time seconds between signatures in phase III.
const CAST_COOLDOWN: f32 = 26.0;
/// Enemy-time seconds between WORLDBREAKER's pounds.
const WORLDBREAKER_BEAT: f32 = 0.8;

/// How far WORLDBREAKER's fists are raised, 0..1; 0 once the last pound has landed.
pub fn worldbreaker_raise(cast: &SignatureCast) -> f32 {
    if cast.beat >= beat_count("boss_brute") {
        return 0.0;
    }
    let until = beat_time("boss_brute", cast.beat) - cast.t;
    // Fists stay planted for a moment after each impact before they rise again.
    let raise = if cast.beat == 0 { WINDUP } else { WORLDBREAKER_BEAT - 0.25 };
    (1.0 - until / raise).clamp(0.0, 1.0)
}

/// Name shown on the banner when the cast begins.
pub fn signature_name(behavior: &str) -> &'static str {
    match behavior {
        "boss_thunder" => "TEMPEST LATTICE",
        "boss_laser" => "KALEIDOSCOPE",
        "boss_trapmaster" => "MELTDOWN GRID",
        "boss_swarmqueen" => "HIVE BLOOM",
        "boss_brute" => "WORLDBREAKER",
        "boss_abyss_gaze" => "THE UNBLINKING",
        "boss_womb_core" => "STARFALL PHALANX",
        "boss_eclipse_archon" => "ECLIPSE REQUIEM",
        _ => "",
    }
}

fn beat_count(behavior: &str) -> u32 {
    match behavior {
        "boss_thunder" => 5,
        "boss_laser" => 24,
        "boss_trapmaster" => 4,
        "boss_swarmqueen" => 36,
        "boss_brute" => 6,
        "boss_abyss_gaze" => 14,
        "boss_womb_core" => 9,
        "boss_eclipse_archon" => 6,
        _ => 0,
    }
}

/// Enemy-time at which beat `beat` fires, measured from the start of the cast.
fn beat_time(behavior: &str, beat: u32) -> f32 {
    let b = beat as f32;
    let t = match behavior {
        "boss_thunder" => b * 0.95,
        "boss_laser" => b * 0.2,
        "boss_trapmaster" => b * 1.35,
        // Halfway through the bloom the spiral unwinds after a short pause.
        "boss_swarmqueen" => b * 0.13 + if beat >= 18 { 0.6 } else { 0.0 },
        "boss_brute" => b * WORLDBREAKER_BEAT,
        "boss_abyss_gaze" => b * 0.36,
        "boss_womb_core" => b * 0.7,
        // Beat 3 is the thunder cross, placed midway between rings 3 and 4.
        "boss_eclipse_archon" => match beat {
            0..=2 => b * 1.15,
            3 => 2.3 + 0.575,
            _ => (b - 1.0) * 1.15,
        },
        _ => 0.0,
    };
    WINDUP + t
}

/// How long the cast keeps the boss busy after its last beat, so that hazards resolve first.
fn cast_tail(behavior: &str) -> f32 {
    match behavior {
        "boss_thunder" => 1.1,
        "boss_laser" => 0.9,
        "boss_trapmaster" => 1.3,
        "boss_abyss_gaze" | "boss_womb_core" => 1.0,
        "boss_swarmqueen" => 0.3,
        // The last rings roll out to their full reach while the brute stands spent.
        "boss_brute" => 3.2,
        "boss_eclipse_archon" => 0.4,
        _ => 0.0,
    }
}

fn cast_end(behavior: &str) -> f32 {
    let n = beat_count(behavior);
    if n == 0 {
        return 0.0;
    }
    beat_time(behavior, n - 1) + cast_tail(behavior)
}

fn dir_deg(deg: f32) -> Vec2 {
    let a = deg.to_radians();
    Vec2::new(a.cos(), a.sin())
}

fn dir_rad(rad: f32) -> Vec2 {
    Vec2::new(rad.cos(), rad.sin())
}

/// Advances the signature. Returns true while the cast owns the boss, so normal AI is skipped.
pub fn update_signature(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
) -> bool {
    let mut cast = match enemy.ai.signature {
        Some(cast) => cast,
        None => {
            if enemy.ai.phase >= 2 && enemy.ai.signature_cd > 0.0 {
                enemy.ai.signature_cd -= ctx.dt;
            }
            // Never interrupt a committed attack; the signature waits for the next free frame.
            let due = enemy.ai.signature_cd <= 0.0
                && matches!(
                    enemy.ai.sub_state,
                    EnemySubState::None | EnemySubState::EclipseOrbit
                )
                && beat_count(&enemy.behavior) > 0;
            if enemy.ai.phase < 1 || !due {
                return false;
            }
            enemy.ai.signature_cd = CAST_COOLDOWN;
            // A set piece needs the whole arena; never cast it on a caged player.
            ctx.arena_cages.retain(|c| c.owner_id != enemy.id);
            let d = ctx.player_pos - enemy.pos;
            let aim_deg = if d.length_squared() > 1e-6 {
                d.y.atan2(d.x).to_degrees()
            } else {
                0.0
            };
            if enemy.behavior == "boss_brute" {
                worldbreaker_slam(enemy, ctx, difficulty, WINDUP);
            }
            SignatureCast {
                t: 0.0,
                beat: 0,
                aim_deg,
            }
        }
    };

    enemy.vel = Vec2::ZERO;
    cast.t += ctx.dt;
    let behavior = enemy.behavior.clone();
    let n = beat_count(&behavior);
    while cast.beat < n && cast.t >= beat_time(&behavior, cast.beat) {
        fire_beat(enemy, &cast, ctx, difficulty, thunders, cast.beat);
        cast.beat += 1;
    }

    if cast.t >= cast_end(&behavior) {
        enemy.ai.signature = None;
        enemy.attack_cd = enemy.attack_cd.max(1.0);
    } else {
        enemy.ai.signature = Some(cast);
    }
    true
}

fn fire_beat(
    enemy: &Enemy,
    cast: &SignatureCast,
    ctx: &mut BehaviorContext<'_>,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
    beat: u32,
) {
    match enemy.behavior.as_str() {
        "boss_thunder" => thunder_volley(enemy, ctx, difficulty, thunders, beat),
        "boss_laser" => kaleidoscope_beat(enemy, cast, ctx, difficulty, beat),
        "boss_trapmaster" => meltdown_grid(enemy, ctx, difficulty, beat),
        "boss_swarmqueen" => hive_bloom_beat(enemy, cast, ctx, difficulty, beat),
        "boss_brute" => worldbreaker_beat(enemy, cast, ctx, difficulty, beat),
        "boss_abyss_gaze" => unblinking_beat(enemy, ctx, difficulty, beat),
        "boss_womb_core" => starfall_ring(enemy, ctx, difficulty, beat),
        "boss_eclipse_archon" => eclipse_beat(enemy, cast, ctx, difficulty, thunders, beat),
        _ => {}
    }
}

/// TEMPEST LATTICE: five volleys of full-arena thunder lines; the safe lanes shift each volley.
fn thunder_volley(
    enemy: &Enemy,
    ctx: &BehaviorContext<'_>,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
    beat: u32,
) {
    const ANGLES: [f32; 5] = [0.0, 45.0, 90.0, 135.0, 0.0];
    const SPACING: f32 = 150.0;
    let dmg = boss_damage(difficulty, ctx.wave, 9.0, 0.2, 24);
    let r = ctx.room_radius;
    let dir = dir_deg(ANGLES[beat as usize]);
    let normal = dir.perp();
    let shift = if beat % 2 == 1 { SPACING * 0.5 } else { 0.0 };
    let reach = (r / SPACING).ceil() as i32;
    for k in -reach..=reach {
        let off = k as f32 * SPACING + shift;
        if off.abs() >= r {
            continue;
        }
        let half = (r * r - off * off).sqrt();
        let centre = normal * off;
        let a = clamp_entity_to_map(centre - dir * half, r, 0.0, ctx.map_type);
        let b = clamp_entity_to_map(centre + dir * half, r, 0.0, ctx.map_type);
        thunders.push(
            ThunderLine::new(a, b, dmg, 14.0, 0.20, 0.85, [255, 235, 110], "enemy")
                .with_source(&enemy.behavior),
        );
    }
}

/// KALEIDOSCOPE: four beam spokes that step round the boss, with two slow rings mid-sweep.
fn kaleidoscope_beat(
    enemy: &Enemy,
    cast: &SignatureCast,
    ctx: &mut BehaviorContext<'_>,
    difficulty: &str,
    beat: u32,
) {
    let dmg = boss_damage(difficulty, ctx.wave, 10.0, 0.2, 24);
    let reach = ctx.room_radius * 2.2;
    for i in 0..4 {
        let deg = cast.aim_deg + beat as f32 * 9.0 + i as f32 * 90.0;
        let end = clamp_entity_to_map(enemy.pos + dir_deg(deg) * reach, ctx.room_radius, 0.0, ctx.map_type);
        ctx.lasers.push(
            LaserBeam::new(enemy.pos, end, dmg, 12.0, 0.12, 0.7, [255, 100, 255], "enemy")
                .with_source(&enemy.behavior),
        );
    }
    if beat == 8 || beat == 16 {
        let ring_dmg = boss_damage(difficulty, ctx.wave, 6.0, 0.15, 18);
        fire_ring(
            ctx.projectiles,
            enemy.pos,
            14,
            110.0,
            ring_dmg,
            4.0,
            cast.aim_deg,
            "plasma",
            &enemy.behavior,
        );
    }
}

/// MELTDOWN GRID: a 150-unit grid of meteors, one checkerboard colour per beat.
fn meltdown_grid(enemy: &Enemy, ctx: &mut BehaviorContext<'_>, difficulty: &str, beat: u32) {
    const CELL: f32 = 150.0;
    const RADIUS: f32 = 62.0;
    let dmg = boss_damage(difficulty, ctx.wave, 12.0, 0.2, 24);
    let parity = (beat % 2) as i32;
    let reach = (ctx.room_radius / CELL).ceil() as i32;
    for i in -reach..=reach {
        for j in -reach..=reach {
            if (i + j).rem_euclid(2) != parity {
                continue;
            }
            let pos = Vec2::new(i as f32 * CELL, j as f32 * CELL);
            if !arena_inside(pos, ctx.room_radius, ctx.map_type) {
                continue;
            }
            ctx.boss_meteors.push(BossMeteor {
                owner_id: enemy.id,
                source: enemy.behavior.clone(),
                pos,
                radius: RADIUS,
                damage: dmg,
                warn_total: 1.1,
                warn_left: 1.1,
                color: [255, 150, 70],
            });
        }
    }
}

/// HIVE BLOOM: a three-arm spiral of slow bullets that unwinds after the halfway pause.
fn hive_bloom_beat(
    enemy: &Enemy,
    cast: &SignatureCast,
    ctx: &mut BehaviorContext<'_>,
    difficulty: &str,
    beat: u32,
) {
    let dmg = boss_damage(difficulty, ctx.wave, 6.0, 0.15, 18);
    let turn = if beat < 18 {
        beat as f32 * 10.0
    } else {
        170.0 - (beat as f32 - 17.0) * 10.0
    };
    for arm in 0..3 {
        let dir = dir_deg(cast.aim_deg + turn + arm as f32 * 120.0);
        ctx.projectiles.push(
            Projectile::new(enemy.pos, dir * 150.0, dmg, 3.2, "enemy", "plasma")
                .with_source(&enemy.behavior),
        );
    }
}

/// The warned slam under the fists that goes with each WORLDBREAKER pound.
fn worldbreaker_slam(enemy: &Enemy, ctx: &mut BehaviorContext<'_>, difficulty: &str, warn: f32) {
    let dmg = brute_damage(difficulty, ctx.wave, 13.0);
    push_slam(
        ctx.traps,
        &enemy.behavior,
        enemy.pos,
        BRUTE_POUND_RADIUS,
        dmg,
        warn,
    );
}

/// WORLDBREAKER: six giant pounds, the third and sixth doubled, with rubble falling around the
/// player between them. The ground under the player and three of eight sides stay clear.
fn worldbreaker_beat(
    enemy: &Enemy,
    cast: &SignatureCast,
    ctx: &mut BehaviorContext<'_>,
    difficulty: &str,
    beat: u32,
) {
    const RUBBLE_RADIUS: f32 = 52.0;
    const RUBBLE_DISTANCE: f32 = 150.0;
    let dmg = brute_damage(difficulty, ctx.wave, 12.0);
    let ring = ShockRing::new(enemy.id, &enemy.behavior, enemy.pos, 760.0, dmg).with_speed(240.0);
    push_shock_ring(ctx.shock_rings, ring.clone());
    if beat == 2 || beat == 5 {
        push_shock_ring(ctx.shock_rings, ring.with_delay(0.3));
    }
    if beat + 1 >= beat_count("boss_brute") {
        return;
    }
    worldbreaker_slam(enemy, ctx, difficulty, WORLDBREAKER_BEAT);
    let rubble = brute_damage(difficulty, ctx.wave, 10.0);
    for octant in [1, 2, 4, 6, 7] {
        let angle = cast.aim_deg + beat as f32 * 75.0 + octant as f32 * 45.0;
        let pos = ctx.player_pos + dir_deg(angle) * RUBBLE_DISTANCE;
        if !arena_inside(pos, ctx.room_radius, ctx.map_type) {
            continue;
        }
        ctx.boss_meteors.push(BossMeteor {
            owner_id: enemy.id,
            source: enemy.behavior.clone(),
            pos,
            radius: RUBBLE_RADIUS,
            damage: rubble,
            warn_total: 0.9,
            warn_left: 0.9,
            color: BRUTE_MOLTEN,
        });
    }
}

/// THE UNBLINKING: a meteor that chases the player's position every beat, with a fan every fourth.
fn unblinking_beat(enemy: &Enemy, ctx: &mut BehaviorContext<'_>, difficulty: &str, beat: u32) {
    const RADIUS: f32 = 58.0;
    let dmg = boss_damage(difficulty, ctx.wave, 10.0, 0.2, 22);
    let pos = clamp_entity_to_map(ctx.player_pos, ctx.room_radius, RADIUS * 0.65, ctx.map_type);
    ctx.boss_meteors.push(BossMeteor {
        owner_id: enemy.id,
        source: enemy.behavior.clone(),
        pos,
        radius: RADIUS,
        damage: dmg,
        warn_total: 0.85,
        warn_left: 0.85,
        color: [175, 130, 255],
    });
    if beat % 4 == 3 {
        let fan_dmg = boss_damage(difficulty, ctx.wave, 7.0, 0.15, 18);
        let aim = safe_dir(ctx.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
        fire_fan(
            ctx.projectiles,
            enemy.pos,
            aim,
            5,
            50.0,
            230.0,
            fan_dmg,
            2.4,
            "plasma",
            &enemy.behavior,
        );
    }
}

/// STARFALL PHALANX: meteor rings sweep out and back in. Each ring has one meteor removed,
/// placed where the player stands, so there is always a way through.
fn starfall_ring(enemy: &Enemy, ctx: &mut BehaviorContext<'_>, difficulty: &str, beat: u32) {
    const RING_ORDER: [f32; 9] = [1.0, 2.0, 3.0, 4.0, 5.0, 4.0, 3.0, 2.0, 1.0];
    const METEOR_RADIUS: f32 = 44.0;
    const RING_SPACING: f32 = 95.0;
    let dmg = boss_damage(difficulty, ctx.wave, 9.0, 0.2, 22);
    let ring_radius = RING_SPACING * RING_ORDER[beat as usize];
    // Adjacent meteors touch (chord 2r) and rings are 95 apart, so neighbouring rings never overlap.
    let count = (TAU * ring_radius / (2.0 * METEOR_RADIUS)).floor() as i32;
    let step = TAU / count as f32;
    let to_player = ctx.player_pos - enemy.pos;
    let open = to_player.y.atan2(to_player.x);
    for i in 0..count {
        let angle = i as f32 * step;
        let mut diff = (angle - open).rem_euclid(TAU);
        diff = diff.min(TAU - diff);
        if diff <= 0.5 * step {
            continue;
        }
        let pos = enemy.pos + dir_rad(angle) * ring_radius;
        if !arena_inside(pos, ctx.room_radius, ctx.map_type) {
            continue;
        }
        ctx.boss_meteors.push(BossMeteor {
            owner_id: enemy.id,
            source: enemy.behavior.clone(),
            pos,
            radius: METEOR_RADIUS,
            damage: dmg,
            warn_total: 0.85,
            warn_left: 0.85,
            color: [255, 220, 140],
        });
    }
}

/// ECLIPSE REQUIEM: dense rings closed except for a wedge that moves each ring, and a thunder
/// cross through the boss between rings 3 and 4.
fn eclipse_beat(
    enemy: &Enemy,
    cast: &SignatureCast,
    ctx: &mut BehaviorContext<'_>,
    difficulty: &str,
    thunders: &mut Vec<ThunderLine>,
    beat: u32,
) {
    if beat == 3 {
        let dmg = boss_damage(difficulty, ctx.wave, 9.0, 0.2, 24);
        let reach = ctx.room_radius * 2.0;
        for axis in [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)] {
            let a = clamp_entity_to_map(enemy.pos - axis * reach, ctx.room_radius, 0.0, ctx.map_type);
            let b = clamp_entity_to_map(enemy.pos + axis * reach, ctx.room_radius, 0.0, ctx.map_type);
            thunders.push(
                ThunderLine::new(a, b, dmg, 14.0, 0.20, 0.85, [200, 190, 255], "enemy")
                    .with_source(&enemy.behavior),
            );
        }
        return;
    }
    let ring = if beat < 3 { beat } else { beat - 1 } as f32;
    let wedge = cast.aim_deg + ring * 65.0;
    let dmg = boss_damage(difficulty, ctx.wave, 7.0, 0.15, 20);
    for i in 0..40 {
        let angle = cast.aim_deg + i as f32 * 9.0;
        let mut diff = (angle - wedge).rem_euclid(360.0);
        diff = diff.min(360.0 - diff);
        if diff <= 27.5 {
            continue;
        }
        ctx.projectiles.push(
            Projectile::new(enemy.pos, dir_deg(angle) * 220.0, dmg, 2.6, "enemy", "plasma")
                .with_source(&enemy.behavior),
        );
    }
}
