//! The Harvester: flies to loose power-ups and carries them off.
//!
//! Destroying it drops everything it took, plus one more. It never touches a pickup within
//! `GUARD` units of the player, fires weak single shots and breaks away when hit.

use crate::sim::ai_skill::AiSkill;
use crate::sim::behaviors::{
    add_windup_telegraph, can_propose_attack, dodge_player_projectiles, make_proposal,
    remove_telegraph, steer_clear_of_obstacles, sustained_cd_scale, BehaviorContext,
};
use crate::sim::director::AttackDirector;
use crate::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use crate::sim::hazards::LaserBeam;
use crate::sim::locomotion::MoveIntent;
use crate::sim::math::{clamp_entity_to_map, Vec2};
use crate::sim::perception::Perception;
use crate::sim::powerup::PowerUp;
use crate::sim::projectile::Projectile;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::steer::safe_dir;
use crate::sim::tactics::SquadContext;

pub const GUARD: f32 = 120.0;
pub const HOLD: usize = 3;
const REACH: f32 = 26.0;
const FLEE_S: f32 = 1.1;
const SHOT_WINDUP_S: f32 = 0.4;
const SHOT_COOLDOWN_S: f32 = 2.8;
const SHOT_SPEED: f32 = 220.0;
const SHOT_RANGE: f32 = 360.0;
/// What the extra drop can be.
const BONUS: [&str; 4] = ["heal", "shield", "damage", "firerate"];

/// What a Harvester is carrying. Empty for everyone else.
#[derive(Debug, Clone, Default)]
pub struct Haul {
    pub cargo: Vec<PowerUp>,
    pub flee: f32,
    /// Where the pickup it is after lies.
    pub after: Option<Vec2>,
}

/// The loose pickup it is after.
pub fn quarry<'a>(from: Vec2, player: Vec2, loose: &'a [PowerUp]) -> Option<&'a PowerUp> {
    loose
        .iter()
        .filter(|p| (p.pos - player).length() > GUARD)
        .min_by(|a, b| (a.pos - from).length_squared().total_cmp(&(b.pos - from).length_squared()))
}

pub(crate) fn update_harvester(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    if enemy.ai.sub_state == EnemySubState::HarvesterWindup {
        enemy.ai.sub_timer -= ctx.dt;
        if enemy.ai.sub_timer <= 0.0 {
            remove_telegraph(ctx.lasers, enemy.ai.telegraph_beam_id);
            enemy.ai.telegraph_beam_id = None;
            let aim = safe_dir(enemy.ai.sniper_aim - enemy.pos, Vec2::new(1.0, 0.0));
            let damage = (4 + ctx.wave / 6).min(11);
            ctx.projectiles.push(
                Projectile::new(enemy.pos, aim * SHOT_SPEED, damage, 2.2, "enemy", "bullet")
                    .with_source("harvester"),
            );
            enemy.attack_cd = SHOT_COOLDOWN_S / sustained_cd_scale(enemy);
            enemy.ai.sub_state = EnemySubState::None;
        }
        return MoveIntent::hold();
    }
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir = safe_dir(dvec, Vec2::new(1.0, 0.0));
    if enemy.haul.flee > 0.0 {
        let side = Vec2::new(-dir.y, dir.x) * if enemy.spawn_index % 2 == 0 { 0.7 } else { -0.7 };
        let mut away = safe_dir(side - dir, -dir);
        let ahead = enemy.pos + away * 90.0;
        if (clamp_entity_to_map(ahead, ctx.room_radius, 24.0, ctx.map_type) - ahead).length() > 4.0 {
            away = safe_dir(side + safe_dir(-enemy.pos, side), side);
        }
        return MoveIntent::evade(steer_clear_of_obstacles(enemy, away, ctx.obstacles), 1.3);
    }
    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0 && d < SHOT_RANGE && can_propose_attack(skill, perception) {
        director.propose(make_proposal(enemy_idx, enemy, 1, SHOT_RANGE, d, perception, squad));
    }
    let dodge = dodge_player_projectiles(
        enemy,
        ctx.projectiles,
        90.0,
        3,
        true,
        ctx.dt,
        skill,
        ctx.room_radius,
        ctx.map_type,
        ctx.rng,
    );
    if enemy.haul.cargo.len() < HOLD {
        // `tick` chooses the pickup; the behaviour only flies there.
        if let Some(target) = enemy.haul.after {
            let to = safe_dir(target - enemy.pos, dir);
            let steer = safe_dir(to + dodge * 0.8, to);
            return MoveIntent::evade(steer_clear_of_obstacles(enemy, steer, ctx.obstacles), 1.15);
        }
    }
    MoveIntent::role(steer_clear_of_obstacles(enemy, safe_dir(dir + dodge, dir), ctx.obstacles), 1.0, None)
}

pub(crate) fn commit(enemy: &mut Enemy, lasers: &mut Vec<LaserBeam>, next_id: &mut u64, aim: Vec2) {
    enemy.ai.sub_state = EnemySubState::HarvesterWindup;
    enemy.ai.sub_timer = SHOT_WINDUP_S;
    enemy.ai.windup_span = SHOT_WINDUP_S;
    let dir = safe_dir(aim - enemy.pos, Vec2::new(1.0, 0.0));
    enemy.ai.sniper_aim = enemy.pos + dir * SHOT_RANGE;
    enemy.ai.telegraph_beam_id = Some(add_windup_telegraph(
        lasers,
        next_id,
        enemy.pos,
        enemy.ai.sniper_aim,
        SHOT_WINDUP_S,
    ));
}

pub(crate) fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) {
    let player = state.player.pos;
    for i in 0..state.enemies.len() {
        let e = &mut state.enemies[i];
        if e.role != EnemyRole::Harvester || e.is_dead || e.hp <= 0 {
            continue;
        }
        e.haul.flee = (e.haul.flee - dt).max(0.0);
        if e.hit_flash_timer > 0.0 {
            e.haul.flee = FLEE_S;
        }
        let from = e.pos;
        if e.haul.cargo.len() >= HOLD {
            e.haul.after = None;
            continue;
        }
        let grab = state.powerups.iter().position(|p| {
            (p.pos - from).length() <= REACH && (p.pos - player).length() > GUARD
        });
        if let Some(at) = grab {
            let taken = state.powerups.remove(at);
            events.push(SimEvent::TetherBeam { from: taken.pos, to: from, color: [200, 255, 110] });
            events.push(SimEvent::Popup {
                pos: from + Vec2::new(0.0, -34.0),
                text: "STOLEN".to_string(),
                color: [210, 255, 120],
                big: false,
            });
            events.push(SimEvent::AudioCue("reflect"));
            state.enemies[i].haul.cargo.push(taken);
        }
        state.enemies[i].haul.after = quarry(from, player, &state.powerups).map(|p| p.pos);
    }
}

pub(crate) fn on_death(state: &mut SimState, dead: &Enemy, events: &mut Vec<SimEvent>) {
    if dead.role != EnemyRole::Harvester || dead.haul.cargo.is_empty() {
        return;
    }
    let mut drops = dead.haul.cargo.clone();
    let bonus = BONUS[state.rng.index(BONUS.len())];
    drops.push(PowerUp::new(dead.pos, bonus, None));
    let count = drops.len();
    for (i, mut drop) in drops.into_iter().enumerate() {
        let a = i as f32 / count as f32 * std::f32::consts::TAU;
        drop.pos = clamp_entity_to_map(
            dead.pos + Vec2::new(a.cos(), a.sin()) * 46.0,
            state.room_radius,
            18.0,
            &state.map_type,
        );
        drop.ttl = drop.ttl.max(18.0);
        state.powerups.push(drop);
    }
    events.push(SimEvent::Popup {
        pos: dead.pos + Vec2::new(0.0, -40.0),
        text: "LOOT RECOVERED".to_string(),
        color: [210, 255, 120],
        big: true,
    });
}
