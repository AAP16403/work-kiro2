use std::f32::consts::TAU;

use crate::sim::config::{
    CROSS_ARM_RATIO, DONUT_INNER_RATIO, MAP_CIRCLE, MAP_CROSS, MAP_DIAMOND, MAP_DONUT,
};
use crate::sim::math::{clamp_entity_to_map, Vec2};
use crate::sim::rng::SimRng;

pub const CAPTURE_RING_RADIUS: f32 = 72.0;
pub const CAPTURE_RING_FILL_SECONDS: f32 = 4.0;
pub const CAPTURE_RING_TTL: f32 = 18.0;
pub const CAPTURE_RING_XP: i32 = 65;

pub const LOOT_DRONE_RADIUS: f32 = 22.0;
pub const LOOT_DRONE_TTL: f32 = 10.5;
pub const LOOT_DRONE_XP: i32 = 85;

pub const DONUT_PULSE_INTERVAL: f32 = 7.0;
pub const DONUT_PULSE_WARN: f32 = 1.2;
pub const CROSS_SURGE_INTERVAL: f32 = 6.0;
pub const DIAMOND_BOUNCE_DAMAGE_MULT: f32 = 1.30;

#[derive(Debug, Clone)]
pub struct CaptureRing {
    pub pos: Vec2,
    pub radius: f32,
    pub progress: f32,
    pub elapsed: f32,
    pub ttl: f32,
}

#[derive(Debug, Clone)]
pub struct LootDrone {
    pub pos: Vec2,
    pub vel: Vec2,
    pub orbit_phase: f32,
    pub radius: f32,
    pub hp: i32,
    pub max_hp: i32,
    pub elapsed: f32,
    pub ttl: f32,
    pub hit_flash: f32,
}

#[derive(Debug, Clone)]
pub enum ArenaObjective {
    CaptureRing(CaptureRing),
    LootDrone(LootDrone),
}

impl ArenaObjective {
    pub fn pos(&self) -> Vec2 {
        match self {
            ArenaObjective::CaptureRing(c) => c.pos,
            ArenaObjective::LootDrone(d) => d.pos,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ArenaObjective::CaptureRing(_) => "OVERCHARGE RING",
            ArenaObjective::LootDrone(_) => "LOOT DRONE",
        }
    }

    pub fn time_left(&self) -> f32 {
        match self {
            ArenaObjective::CaptureRing(c) => (c.ttl - c.elapsed).max(0.0),
            ArenaObjective::LootDrone(d) => (d.ttl - d.elapsed).max(0.0),
        }
    }
}

pub enum ObjectiveStepOutcome {
    None,
    CaptureCompleted(Vec2),
    CaptureExpired(Vec2),
    DroneEscaped(Vec2),
}

pub fn pick_objective_point(
    room_radius: f32,
    map_type: &str,
    player_pos: Vec2,
    rng: &mut SimRng,
) -> Vec2 {
    let min_r = if map_type == MAP_DONUT {
        room_radius * DONUT_INNER_RATIO + CAPTURE_RING_RADIUS * 0.9
    } else {
        room_radius * 0.16
    };
    let max_r = room_radius * 0.72;
    let mut best = clamp_entity_to_map(
        Vec2::new(min_r.max(room_radius * 0.45), 0.0),
        room_radius,
        CAPTURE_RING_RADIUS * 0.65,
        map_type,
    );
    let mut best_dist = -1.0_f32;
    for _ in 0..16 {
        let ang = rng.range_f32(0.0, TAU);
        let r = rng.range_f32(min_r, max_r.max(min_r + 1.0));
        let pt = clamp_entity_to_map(
            Vec2::new(ang.cos() * r, ang.sin() * r),
            room_radius,
            CAPTURE_RING_RADIUS * 0.65,
            map_type,
        );
        let d = (pt - player_pos).length();
        if d >= 110.0 && d <= room_radius * 0.85 {
            return pt;
        }
        if d > best_dist {
            best_dist = d;
            best = pt;
        }
    }
    best
}

pub fn spawn_wave_objective(
    wave: i32,
    is_boss_wave: bool,
    room_radius: f32,
    map_type: &str,
    player_pos: Vec2,
    rng: &mut SimRng,
) -> Option<ArenaObjective> {
    if is_boss_wave || wave < 2 {
        return None;
    }
    // Guarantee an objective on Wave 2 so players feel risk/reward loops right away.
    if wave > 2 && rng.f32() >= 0.75 {
        return None;
    }
    let spawn_ring = if wave == 2 { true } else { rng.f32() < 0.55 };
    if spawn_ring {
        let pos = pick_objective_point(room_radius, map_type, player_pos, rng);
        Some(ArenaObjective::CaptureRing(CaptureRing {
            pos,
            radius: CAPTURE_RING_RADIUS,
            progress: 0.0,
            elapsed: 0.0,
            ttl: CAPTURE_RING_TTL,
        }))
    } else {
        let ang = rng.range_f32(0.0, TAU);
        let spawn_r = room_radius * 0.76;
        let start = clamp_entity_to_map(
            Vec2::new(ang.cos() * spawn_r, ang.sin() * spawn_r),
            room_radius,
            34.0,
            map_type,
        );
        let tangent = Vec2::new(-ang.sin(), ang.cos()) * if rng.index(2) == 0 { 1.0 } else { -1.0 };
        let hp = 32 + wave * 12;
        Some(ArenaObjective::LootDrone(LootDrone {
            pos: start,
            vel: tangent * 150.0,
            orbit_phase: ang,
            radius: LOOT_DRONE_RADIUS,
            hp,
            max_hp: hp,
            elapsed: 0.0,
            ttl: LOOT_DRONE_TTL,
            hit_flash: 0.0,
        }))
    }
}

pub fn step_objective(
    obj: &mut ArenaObjective,
    dt: f32,
    player_pos: Vec2,
    room_radius: f32,
    map_type: &str,
) -> ObjectiveStepOutcome {
    match obj {
        ArenaObjective::CaptureRing(c) => {
            c.elapsed += dt;
            let inside = (player_pos - c.pos).length_squared() <= c.radius * c.radius;
            if inside {
                c.progress = (c.progress + dt / CAPTURE_RING_FILL_SECONDS).clamp(0.0, 1.0);
                if c.progress >= 1.0 {
                    return ObjectiveStepOutcome::CaptureCompleted(c.pos);
                }
            } else {
                c.progress = (c.progress - dt * 0.18).max(0.0);
            }
            if c.elapsed >= c.ttl {
                return ObjectiveStepOutcome::CaptureExpired(c.pos);
            }
            ObjectiveStepOutcome::None
        }
        ArenaObjective::LootDrone(d) => {
            d.elapsed += dt;
            d.hit_flash = (d.hit_flash - dt).max(0.0);
            // Smooth figure-8 / wide orbit evasion curve inside the arena bounds.
            let dir_sign = if d.vel.x * (-d.pos.y) + d.vel.y * d.pos.x >= 0.0 {
                1.0
            } else {
                -1.0
            };
            d.orbit_phase += dt * 0.95 * dir_sign;
            let target_r = if map_type == MAP_DONUT {
                room_radius * (DONUT_INNER_RATIO + 0.30)
            } else {
                room_radius * 0.56 + (d.elapsed * 1.4).sin() * (room_radius * 0.16)
            };
            let target = Vec2::new(
                d.orbit_phase.cos() * target_r,
                d.orbit_phase.sin() * target_r,
            );
            let to_target = target - d.pos;
            let speed = 165.0;
            if to_target.length_squared() > 1.0 {
                d.vel = to_target.normalized() * speed;
            }
            d.pos = clamp_entity_to_map(d.pos + d.vel * dt, room_radius, 34.0, map_type);
            if d.elapsed >= d.ttl {
                return ObjectiveStepOutcome::DroneEscaped(d.pos);
            }
            ObjectiveStepOutcome::None
        }
    }
}

/// Active movement speed multiplier granted by each arena shape's signature geometry.
pub fn arena_speed_bonus(map_type: &str, player_pos: Vec2, room_radius: f32) -> f32 {
    let r = player_pos.length();
    match map_type {
        MAP_CIRCLE if r >= room_radius * 0.62 => 1.14,
        MAP_DONUT if r <= room_radius * DONUT_INNER_RATIO + 75.0 => 1.18,
        _ => 1.0,
    }
}

/// Active lane buff on Cross maps: returns `true` when standing inside the currently surging cardinal arm.
pub fn cross_surge_active_arm(timer: f32) -> usize {
    // Alternates between 0 = horizontal X-arm, 1 = vertical Y-arm every CROSS_SURGE_INTERVAL.
    let cycle = (timer / CROSS_SURGE_INTERVAL).floor() as i32;
    (cycle.rem_euclid(2)) as usize
}

pub fn player_in_cross_surge(
    map_type: &str,
    player_pos: Vec2,
    room_radius: f32,
    timer: f32,
) -> bool {
    if map_type != MAP_CROSS {
        return false;
    }
    let half_w = room_radius * CROSS_ARM_RATIO;
    match cross_surge_active_arm(timer) {
        0 => player_pos.y.abs() <= half_w * 0.72,
        _ => player_pos.x.abs() <= half_w * 0.72,
    }
}

pub fn diamond_ricochet_bonus(map_type: &str) -> bool {
    map_type == MAP_DIAMOND
}

pub fn arena_mechanic_label(map_type: &str) -> &'static str {
    match map_type {
        MAP_CIRCLE => "RIM BOOST (+14% SPD)",
        MAP_DONUT => "CORE PULSE & SLIPSTREAM",
        MAP_CROSS => "CARDINAL SURGE LANES",
        MAP_DIAMOND => "MIRROR WALLS (+30% RICOCHET)",
        _ => "",
    }
}
