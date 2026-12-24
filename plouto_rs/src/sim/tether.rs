//! The Tether Twins: two craft joined by a beam.
//!
//! The twin with the lower id leads. After a warning that shows where the beam is, both swing to
//! opposite sides of where the player was, so the beam sweeps once across that spot. It is one
//! straight segment with open ends, never a ring, and a dash goes through it. Destroy either twin
//! and the other is enraged for four seconds. A twin without a partner fires single shots.

use std::f32::consts::FRAC_PI_2;

use crate::sim::ai_skill::AiSkill;
use crate::sim::behaviors::{
    add_windup_telegraph, can_propose_attack, make_proposal, remove_telegraph,
    steer_clear_of_obstacles, sustained_cd_scale, BehaviorContext,
};
use crate::sim::director::AttackDirector;
use crate::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use crate::sim::locomotion::MoveIntent;
use crate::sim::math::{clamp_entity_to_map, point_segment_distance_sq, Vec2};
use crate::sim::perception::Perception;
use crate::sim::projectile::Projectile;
use crate::sim::squads::wrap_pi;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::steer::safe_dir;
use crate::sim::tactics::SquadContext;
use crate::sim::threats::{strike_damage, Strike};

pub const WINDUP_S: f32 = 0.9;
pub const SWEEP_S: f32 = 1.5;
/// Farther apart than this the beam cannot hold.
pub const MAX_SPAN: f32 = 520.0;
pub const BEAM_HALF_WIDTH: f32 = 8.0;
pub const ENRAGE_S: f32 = 4.0;
const BEAM_COOLDOWN_S: f32 = 4.5;
const SWEEP_RADIUS: f32 = 185.0;
/// Each twin ends this far past the side, so the beam crosses the marked spot.
const PAST: f32 = 0.42;
const SHOT_WINDUP_S: f32 = 0.45;
const SHOT_COOLDOWN_S: f32 = 2.6;
const ENRAGED_COOLDOWN_S: f32 = 0.9;
const SHOT_SPEED: f32 = 235.0;
const ENRAGED_SPEED: f32 = 1.35;

/// Link between two twins. All zero for everyone else.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Twin {
    pub partner: u64,
    /// True once a partner has been lost; it does not pair again.
    pub lost: bool,
    pub enrage: f32,
    /// Centre the sweep turns about.
    pub center: Vec2,
    pub from_angle: f32,
    pub from_radius: f32,
    pub to_angle: f32,
    pub to_radius: f32,
    /// The beam has hit, or the sweep has been laid out.
    pub hit: bool,
    pub laid: bool,
}

fn sweeping(e: &Enemy) -> bool {
    matches!(e.ai.sub_state, EnemySubState::TetherWindup | EnemySubState::TetherSweep)
}

fn polar(angle: f32) -> Vec2 {
    Vec2::new(angle.cos(), angle.sin())
}

/// Where a sweeping twin is `left` seconds before the end.
pub fn path_point(e: &Enemy, left: f32) -> Vec2 {
    let t = &e.twin;
    let p = (1.0 - left / SWEEP_S).clamp(0.0, 1.0);
    let angle = t.from_angle + wrap_pi(t.to_angle - t.from_angle) * p;
    t.center + polar(angle) * (t.from_radius + (t.to_radius - t.from_radius) * p)
}

fn lay_out(e: &mut Enemy, center: Vec2, goal: f32, room: f32, map: &str) {
    let rel = e.pos - center;
    e.twin.center = center;
    e.twin.from_angle = rel.y.atan2(rel.x);
    e.twin.from_radius = rel.length();
    let end = clamp_entity_to_map(center + polar(goal) * SWEEP_RADIUS, room, e.radius + 6.0, map);
    let to = end - center;
    e.twin.to_angle = to.y.atan2(to.x);
    e.twin.to_radius = to.length();
    e.twin.laid = true;
    e.twin.hit = false;
}

fn stop(e: &mut Enemy) {
    if sweeping(e) {
        e.ai.sub_state = EnemySubState::None;
        e.attack_cd = e.attack_cd.max(2.0);
    }
    e.twin.laid = false;
}

/// Pairs twins, keeps a pair in step, and lands the beam.
pub(crate) fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>, out: &mut Vec<Strike>) {
    if !state.enemies.iter().any(|e| e.role == EnemyRole::Tether) {
        return;
    }
    let alive = |e: &Enemy| e.role == EnemyRole::Tether && !e.is_dead && e.hp > 0;
    // Pair the unpaired in list order.
    let mut waiting: Option<usize> = None;
    for i in 0..state.enemies.len() {
        let e = &state.enemies[i];
        if !alive(e) || e.twin.partner != 0 || e.twin.lost {
            continue;
        }
        match waiting.take() {
            Some(first) => {
                state.enemies[i].twin.partner = state.enemies[first].id;
                state.enemies[first].twin.partner = state.enemies[i].id;
            }
            None => waiting = Some(i),
        }
    }
    let player = state.player.pos;
    let now = state.time;
    for i in 0..state.enemies.len() {
        if !alive(&state.enemies[i]) {
            continue;
        }
        let e = &mut state.enemies[i];
        e.twin.enrage = (e.twin.enrage - dt).max(0.0);
        if e.twin.partner == 0 {
            continue;
        }
        let (id, partner) = (e.id, e.twin.partner);
        let Some(j) = state.enemies.iter().position(|o| o.id == partner && alive(o)) else {
            let e = &mut state.enemies[i];
            stop(e);
            e.twin.partner = 0;
            e.twin.lost = true;
            e.twin.enrage = ENRAGE_S;
            e.attack_cd = 0.4;
            events.push(SimEvent::Popup {
                pos: e.pos + Vec2::new(0.0, -32.0),
                text: "ENRAGED".to_string(),
                color: [255, 120, 90],
                big: false,
            });
            events.push(SimEvent::AudioCue("event_warn"));
            continue;
        };
        if id > partner {
            continue;
        }
        if !sweeping(&state.enemies[i]) {
            // The follower finishes with the leader.
            stop(&mut state.enemies[j]);
            continue;
        }
        if state.enemies[i].is_stunned(now) || state.enemies[j].is_stunned(now) {
            stop(&mut state.enemies[i]);
            stop(&mut state.enemies[j]);
            continue;
        }
        if !state.enemies[i].twin.laid {
            let (a, b) = (state.enemies[i].pos - player, state.enemies[j].pos - player);
            let (ta, tb) = (a.y.atan2(a.x), b.y.atan2(b.x));
            // The middle of the shorter way between them, then out to each side of it.
            let mid = ta + wrap_pi(tb - ta) * 0.5;
            let side = if wrap_pi(ta - mid) >= 0.0 { 1.0 } else { -1.0 };
            let goal = mid + side * (FRAC_PI_2 + PAST);
            let other = mid - side * (FRAC_PI_2 + PAST);
            let (room, map) = (state.room_radius, state.map_type.clone());
            lay_out(&mut state.enemies[i], player, goal, room, &map);
            lay_out(&mut state.enemies[j], player, other, room, &map);
        }
        // The follower copies the leader's clock.
        let (sub, left) = (state.enemies[i].ai.sub_state, state.enemies[i].ai.sub_timer);
        let other = &mut state.enemies[j];
        other.ai.sub_state = sub;
        other.ai.sub_timer = left;
        other.ai.windup_span = WINDUP_S;
        if sub == EnemySubState::TetherSweep && !state.enemies[i].twin.hit {
            let (a, b) = (state.enemies[i].pos, state.enemies[j].pos);
            let reach = BEAM_HALF_WIDTH + state.player_radius() * 0.4;
            if state.player.invincibility_timer <= 0.0
                && (a - b).length() <= MAX_SPAN
                && point_segment_distance_sq(player, a, b) <= reach * reach
            {
                state.enemies[i].twin.hit = true;
                out.push(Strike { amount: strike_damage(state.wave, 11, 22), source: "tether beam" });
                events.push(SimEvent::AudioCue("reflect"));
            }
        }
    }
}

pub(crate) fn update_tether(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    match enemy.ai.sub_state {
        EnemySubState::TetherWindup => {
            // The leader keeps time; the follower is told in `tick`.
            if enemy.id < enemy.twin.partner {
                enemy.ai.sub_timer -= ctx.dt;
                if enemy.ai.sub_timer <= 0.0 {
                    enemy.ai.sub_state = EnemySubState::TetherSweep;
                    enemy.ai.sub_timer = SWEEP_S;
                }
            }
            return MoveIntent::hold();
        }
        EnemySubState::TetherSweep => {
            if enemy.id < enemy.twin.partner {
                enemy.ai.sub_timer -= ctx.dt;
                if enemy.ai.sub_timer <= 0.0 {
                    enemy.ai.sub_state = EnemySubState::None;
                    enemy.twin.laid = false;
                    enemy.attack_cd = BEAM_COOLDOWN_S / sustained_cd_scale(enemy);
                    return MoveIntent::hold();
                }
            }
            let to = path_point(enemy, enemy.ai.sub_timer) - enemy.pos;
            let mult = (to.length() / ctx.dt.max(1e-4) / enemy.speed.max(1.0)).min(3.0);
            return MoveIntent::committed(safe_dir(to, Vec2::ZERO), mult);
        }
        EnemySubState::TetherShot => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.sub_timer <= 0.0 {
                remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
                enemy.ai.telegraph_beam_id = None;
                let aim = safe_dir(enemy.ai.sniper_aim - enemy.pos, Vec2::new(1.0, 0.0));
                ctx.projectiles.push(
                    Projectile::new(enemy.pos, aim * SHOT_SPEED, strike_damage(ctx.wave, 4, 12), 2.2, "enemy", "bullet")
                        .with_source("tether"),
                );
                let base = if enemy.twin.enrage > 0.0 { ENRAGED_COOLDOWN_S } else { SHOT_COOLDOWN_S };
                enemy.attack_cd = base / sustained_cd_scale(enemy);
                enemy.ai.sub_state = EnemySubState::None;
            }
            return MoveIntent::hold();
        }
        _ => {}
    }
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    enemy.attack_cd -= ctx.dt;
    // Paired twins only use the beam, and only the leader asks for it.
    let paired = enemy.twin.partner != 0;
    let leads = paired
        && enemy.id < enemy.twin.partner
        && ctx.enemy_snaps.iter().any(|s| {
            s.0 == enemy.twin.partner
                && (s.1 - enemy.pos).length() < MAX_SPAN - 60.0
                && (s.1 - perception.player_pos).length() < 360.0
        });
    let range = if paired { 340.0 } else { 380.0 };
    if enemy.attack_cd <= 0.0
        && d < range
        && (leads || !paired)
        && can_propose_attack(skill, perception)
    {
        director.propose(make_proposal(enemy_idx, enemy, 1, range, d, perception, squad));
    }
    let dir = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let pace = if enemy.twin.enrage > 0.0 { ENRAGED_SPEED } else { 1.0 };
    MoveIntent::role(steer_clear_of_obstacles(enemy, dir, ctx.obstacles), pace, None)
}

pub(crate) fn commit(
    enemy: &mut Enemy,
    lasers: &mut Vec<crate::sim::hazards::LaserBeam>,
    next_id: &mut u64,
    aim: Vec2,
) {
    if enemy.twin.partner != 0 {
        enemy.ai.sub_state = EnemySubState::TetherWindup;
        enemy.ai.sub_timer = WINDUP_S;
        enemy.ai.windup_span = WINDUP_S;
        enemy.twin.laid = false;
    } else {
        enemy.ai.sub_state = EnemySubState::TetherShot;
        enemy.ai.sub_timer = SHOT_WINDUP_S;
        enemy.ai.windup_span = SHOT_WINDUP_S;
        let dir = safe_dir(aim - enemy.pos, Vec2::new(1.0, 0.0));
        enemy.ai.sniper_aim = enemy.pos + dir * 360.0;
        enemy.ai.telegraph_beam_id = Some(add_windup_telegraph(
            lasers,
            next_id,
            enemy.pos,
            enemy.ai.sniper_aim,
            SHOT_WINDUP_S,
        ));
    }
}
