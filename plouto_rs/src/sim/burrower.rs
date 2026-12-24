//! The Burrower: dives under the floor, where nothing can hit it, and comes up elsewhere.
//!
//! A moving crack shows where it is. It stops, marks a ring, erupts inside that ring and then
//! lies stunned on the surface.

use crate::sim::ai_skill::AiSkill;
use crate::sim::behaviors::{
    can_propose_attack, make_proposal, steer_clear_of_obstacles, sustained_cd_scale, BehaviorContext,
};
use crate::sim::director::AttackDirector;
use crate::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use crate::sim::locomotion::MoveIntent;
use crate::sim::math::{clamp_entity_to_map, Vec2};
use crate::sim::perception::Perception;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::steer::safe_dir;
use crate::sim::tactics::SquadContext;
use crate::sim::threats::{strike_damage, Strike};

pub const DIG_S: f32 = 0.45;
pub const UNDER_MIN_S: f32 = 0.8;
pub const UNDER_MAX_S: f32 = 2.2;
pub const MARK_S: f32 = 0.8;
pub const ERUPT_RADIUS: f32 = 74.0;
pub const STUN_S: f32 = 1.2;
const TUNNEL_SPEED: f32 = 270.0;
const DIG_RANGE: f32 = 420.0;
const COOLDOWN_S: f32 = 3.4;

pub(crate) fn update_burrower(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    match enemy.ai.sub_state {
        EnemySubState::BurrowDig => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.sub_timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::BurrowUnder;
                enemy.ai.sub_timer = UNDER_MAX_S;
            }
            return MoveIntent::hold();
        }
        EnemySubState::BurrowUnder => {
            enemy.ai.sub_timer -= ctx.dt;
            let want = perception.player_pos + perception.smoothed_vel * 0.25;
            let to = clamp_entity_to_map(want, ctx.room_radius, enemy.radius + 8.0, ctx.map_type) - enemy.pos;
            let spent = UNDER_MAX_S - enemy.ai.sub_timer;
            if enemy.ai.sub_timer <= 0.0 || (spent >= UNDER_MIN_S && to.length() < 26.0) {
                enemy.ai.sub_state = EnemySubState::BurrowMark;
                enemy.ai.sub_timer = MARK_S;
                return MoveIntent::hold();
            }
            if to.length() < 12.0 {
                return MoveIntent::hold();
            }
            let mult = TUNNEL_SPEED / enemy.speed.max(1.0);
            return MoveIntent::committed(safe_dir(to, Vec2::ZERO), mult);
        }
        EnemySubState::BurrowMark => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.sub_timer <= 0.0 {
                // `tick` lands the eruption in this same step.
                enemy.ai.sub_state = EnemySubState::BurrowErupt;
            }
            return MoveIntent::hold();
        }
        _ => {}
    }
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0 && d < DIG_RANGE && can_propose_attack(skill, perception) {
        director.propose(make_proposal(enemy_idx, enemy, 1, DIG_RANGE, d, perception, squad));
    }
    let dir = safe_dir(dvec, Vec2::new(1.0, 0.0));
    MoveIntent::role(steer_clear_of_obstacles(enemy, dir, ctx.obstacles), 1.0, None)
}

pub(crate) fn commit(enemy: &mut Enemy) {
    enemy.ai.sub_state = EnemySubState::BurrowDig;
    enemy.ai.sub_timer = DIG_S;
    enemy.ai.windup_span = DIG_S;
}

pub(crate) fn tick(state: &mut SimState, events: &mut Vec<SimEvent>, out: &mut Vec<Strike>) {
    let player = state.player.pos;
    let pad = state.player_radius() * 0.5;
    let now = state.time;
    let wave = state.wave;
    for e in state.enemies.iter_mut() {
        if e.role != EnemyRole::Burrower || e.ai.sub_state != EnemySubState::BurrowErupt {
            continue;
        }
        e.ai.sub_state = EnemySubState::None;
        e.stun_until = now + STUN_S;
        e.vel = Vec2::ZERO;
        e.prev_pos = e.pos;
        e.attack_cd = COOLDOWN_S / sustained_cd_scale(e);
        events.push(SimEvent::Shockwave { pos: e.pos, color: [226, 164, 96], max_radius: ERUPT_RADIUS, ttl: 0.3 });
        events.push(SimEvent::DeathExplosion { pos: e.pos, color: [190, 140, 92], behavior: "eruption".to_string() });
        events.push(SimEvent::AudioCue("meteor_impact"));
        if (player - e.pos).length() <= ERUPT_RADIUS + pad {
            out.push(Strike { amount: strike_damage(wave, 12, 24), source: "eruption" });
        }
    }
}
