use crate::sim::config::MAP_DONUT;
use crate::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use crate::sim::math::{
    arena_edge_normal, arena_inside, clamp_entity_to_map, donut_pit_radius, perp, Vec2,
};

#[inline]
pub fn safe_dir(v: Vec2, fallback: Vec2) -> Vec2 {
    let n = v.normalized();
    if n.length_squared() > 1e-9 {
        return n;
    }
    let fb = fallback.normalized();
    if fb.length_squared() > 1e-9 {
        return fb;
    }
    Vec2::new(1.0, 0.0)
}

pub fn holding_telegraph(enemy: &Enemy) -> bool {
    match enemy.role {
        EnemyRole::Charger => matches!(
            enemy.ai.sub_state,
            EnemySubState::ChargerWindup
                | EnemySubState::ChargerCharging
                | EnemySubState::ChargerCooldown
        ),
        EnemyRole::Flyer => matches!(
            enemy.ai.sub_state,
            EnemySubState::FlyerWindup | EnemySubState::FlyerDashing
        ),
        EnemyRole::Sniper => matches!(
            enemy.ai.sub_state,
            EnemySubState::SniperWindup | EnemySubState::SniperRecover
        ),
        EnemyRole::Ranged => enemy.ai.sub_state == EnemySubState::RangedWindup,
        EnemyRole::Spitter => enemy.ai.sub_state == EnemySubState::SpitterWindup,
        EnemyRole::Engineer => enemy.ai.sub_state == EnemySubState::EngineerWindup,
        EnemyRole::Bomber => enemy.ai.sub_state == EnemySubState::BomberWindup,
        EnemyRole::Tank => enemy.ai.sub_state == EnemySubState::TankWindup,
        EnemyRole::Sentinel => enemy.ai.sub_state == EnemySubState::SentinelBashWindup,
        EnemyRole::Splitter => enemy.ai.sub_state == EnemySubState::SplitterWindup,
        EnemyRole::Burrower => enemy.ai.sub_state != EnemySubState::None,
        EnemyRole::Harvester => enemy.ai.sub_state == EnemySubState::HarvesterWindup,
        EnemyRole::Conductor => enemy.ai.sub_state == EnemySubState::ConductorWindup,
        EnemyRole::Tether => matches!(
            enemy.ai.sub_state,
            EnemySubState::TetherWindup | EnemySubState::TetherSweep | EnemySubState::TetherShot
        ),
        EnemyRole::Chaser => enemy.ai.lunge_windup > 0.0 || enemy.ai.lunge_t > 0.0,
        _ => false,
    }
}

#[inline]
fn donut_segment_clears_pit(from: Vec2, to: Vec2, room_radius: f32, pad: f32) -> bool {
    let pit_r = donut_pit_radius(room_radius, pad);
    let seg = to - from;
    let seg_len2 = seg.length_squared();
    if seg_len2 <= 1e-6 {
        return to.length_squared() >= pit_r * pit_r;
    }
    let t = ((-from).dot(seg) / seg_len2).clamp(0.0, 1.0);
    let closest = from + seg * t;
    closest.length_squared() >= pit_r * pit_r
}

fn slot_candidate_valid(
    enemy_pos: Vec2,
    cand: Vec2,
    room_radius: f32,
    pad: f32,
    map_type: &str,
) -> bool {
    if !arena_inside(cand, room_radius, map_type) {
        return false;
    }
    let clamped = clamp_entity_to_map(cand, room_radius, pad, map_type);
    if (clamped - cand).length_squared() > 1.5 {
        return false;
    }
    if map_type == MAP_DONUT && !donut_segment_clears_pit(enemy_pos, cand, room_radius, pad) {
        return false;
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_arena_slot(
    enemy_pos: Vec2,
    anchor: Vec2,
    slot_ang: f32,
    radius: f32,
    pad: f32,
    room_radius: f32,
    map_type: &str,
    spawn_index: i64,
) -> Vec2 {
    let slide_step = 6.0_f32.to_radians();
    // Try 6-degree angle sliding up to +-60 degrees on the target ring.
    for step in 0..=10 {
        let signs: &[f32] = if step == 0 { &[0.0] } else { &[1.0, -1.0] };
        for &sign in signs {
            let ang = slot_ang + sign * (step as f32) * slide_step;
            let cand = anchor + Vec2::new(ang.cos(), ang.sin()) * radius;
            if slot_candidate_valid(enemy_pos, cand, room_radius, pad, map_type) {
                return cand;
            }
        }
    }

    // Inward ring fallback when outer arcs hit an arena wall or corner.
    for r_scale in [0.75_f32, 0.55] {
        let r = radius * r_scale;
        for step in 0..=5 {
            let signs: &[f32] = if step == 0 { &[0.0] } else { &[1.0, -1.0] };
            for &sign in signs {
                let ang = slot_ang + sign * (step as f32) * slide_step;
                let cand = anchor + Vec2::new(ang.cos(), ang.sin()) * r;
                if slot_candidate_valid(enemy_pos, cand, room_radius, pad, map_type) {
                    return cand;
                }
            }
        }
    }

    let raw = anchor + Vec2::new(slot_ang.cos(), slot_ang.sin()) * radius;
    let clamped = clamp_entity_to_map(raw, room_radius, pad, map_type);
    if (clamped - raw).length_squared() > 4.0 {
        let edge_n = arena_edge_normal(clamped, room_radius, map_type);
        let tangent = perp(edge_n);
        let stagger = ((spawn_index.rem_euclid(3) - 1) as f32) * 14.0;
        return clamp_entity_to_map(clamped + tangent * stagger, room_radius, pad, map_type);
    }
    clamped
}
