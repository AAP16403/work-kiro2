//! The Splitter and its shards.
//!
//! A Splitter slams the ground around itself after a marked warning. Destroyed, it breaks into
//! three fast shards that scatter. Two or more still alive five seconds later rush together and
//! rejoin into a smaller Splitter, which breaks into two shards that cannot rejoin.

use std::f32::consts::TAU;

use crate::sim::ai_skill::AiSkill;
use crate::sim::behaviors::{
    can_propose_attack, make_proposal, steer_clear_of_obstacles, sustained_cd_scale, BehaviorContext,
};
use crate::sim::config::enemy_color;
use crate::sim::director::AttackDirector;
use crate::sim::enemy::{assign_run_keys, Enemy, EnemyRole, EnemySubState};
use crate::sim::locomotion::MoveIntent;
use crate::sim::math::{clamp_entity_to_map, perp, Vec2};
use crate::sim::perception::Perception;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::steer::safe_dir;
use crate::sim::tactics::SquadContext;
use crate::sim::threats::{strike_damage, Strike};

pub const SLAM_RANGE: f32 = 120.0;
pub const SLAM_RADIUS: f32 = 88.0;
pub const SLAM_WINDUP_S: f32 = 0.65;
const SLAM_FLASH_S: f32 = 0.18;
const SLAM_COOLDOWN_S: f32 = 4.0;
pub const PIECES: u8 = 3;
const PIECES_SMALL: u8 = 2;
/// Never more shards than this on the field.
pub const MAX_SHARDS: usize = 9;
/// Share of the Splitter's health each shard has.
const SHARD_HP_FRAC: f32 = 0.2;
/// Share of the first Splitter's health each rejoining shard brings back.
const REJOIN_HP_FRAC: f32 = 0.18;
pub const REJOIN_AFTER_S: f32 = 5.0;
const JOIN_MAX_S: f32 = 2.2;
const JOIN_RANGE: f32 = 34.0;
const SCATTER_S: f32 = 0.45;
const SHARD_HOLD_RANGE: f32 = 185.0;
pub const SMALL_SCALE: f32 = 0.78;

/// Family of a Splitter or shard. All zero for everyone else.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Brood {
    /// 0 is a whole Splitter, 1 its shards and the rejoined one, 2 the last shards.
    pub generation: u8,
    /// Id of the Splitter the shards came from.
    pub id: u64,
    /// Health of that Splitter.
    pub parent_hp: i32,
    pub age: f32,
    /// Seconds spent rushing to rejoin; zero when not rejoining.
    pub joining: f32,
    pub meet: Vec2,
    pub scatter: Vec2,
    pub struck: bool,
}

pub fn can_rejoin(e: &Enemy) -> bool {
    e.role == EnemyRole::Shard && e.brood.generation == 1
}

pub(crate) fn on_death(state: &mut SimState, dead: &Enemy, events: &mut Vec<SimEvent>) {
    if dead.role != EnemyRole::Splitter {
        return;
    }
    let live = state.enemies.iter().filter(|e| e.role == EnemyRole::Shard && e.hp > 0).count();
    let want = if dead.brood.generation == 0 { PIECES } else { PIECES_SMALL };
    let count = (want as usize).min(MAX_SHARDS.saturating_sub(live));
    let turn = (dead.spawn_index as f32 * 0.73).rem_euclid(TAU);
    let hp = ((dead.max_hp as f32 * SHARD_HP_FRAC).round() as i32).max(1);
    for i in 0..count {
        let a = turn + i as f32 * TAU / count as f32;
        let dir = Vec2::new(a.cos(), a.sin());
        let id = state.alloc_id();
        let pos = clamp_entity_to_map(dead.pos + dir * 14.0, state.room_radius, 18.0, &state.map_type);
        let mut shard = Enemy::new(id, pos, hp, dead.speed * 2.3, "shard");
        shard.brood = Brood {
            generation: dead.brood.generation + 1,
            id: dead.id,
            parent_hp: dead.max_hp,
            scatter: dir,
            ..Brood::default()
        };
        shard.ai.attack_mult = dead.ai.attack_mult;
        assign_run_keys(&mut shard, &mut state.enemy_spawn_count);
        state.enemies.push(shard);
    }
    if count > 0 {
        events.push(SimEvent::Shockwave {
            pos: dead.pos,
            color: enemy_color("splitter", state.runtime.colorblind_palette),
            max_radius: 52.0,
            ttl: 0.3,
        });
        events.push(SimEvent::AudioCue("split"));
    }
}

/// Ages shards, starts and finishes rejoins, and lands slams.
pub(crate) fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>, out: &mut Vec<Strike>) {
    let player = state.player.pos;
    let wave = state.wave;
    let pad = state.player_radius() * 0.5;
    let mut broods: Vec<u64> = Vec::new();
    for e in state.enemies.iter_mut().filter(|e| !e.is_dead && e.hp > 0) {
        if e.role == EnemyRole::Splitter
            && e.ai.sub_state == EnemySubState::SplitterSlam
            && !e.brood.struck
        {
            e.brood.struck = true;
            events.push(SimEvent::Shockwave {
                pos: e.pos,
                color: [255, 170, 205],
                max_radius: SLAM_RADIUS,
                ttl: 0.3,
            });
            events.push(SimEvent::AudioCue("split"));
            if (player - e.pos).length() <= SLAM_RADIUS + pad {
                out.push(Strike { amount: strike_damage(wave, 11, 22), source: "splitter slam" });
            }
        }
        if e.role == EnemyRole::Shard {
            e.brood.age += dt;
            if can_rejoin(e) && !broods.contains(&e.brood.id) {
                broods.push(e.brood.id);
            }
        }
    }
    for brood in broods {
        rejoin(state, brood, dt, events);
    }
}

fn rejoin(state: &mut SimState, brood: u64, dt: f32, events: &mut Vec<SimEvent>) {
    let members: Vec<usize> = (0..state.enemies.len())
        .filter(|&i| {
            let e = &state.enemies[i];
            can_rejoin(e) && e.brood.id == brood && !e.is_dead && e.hp > 0
        })
        .collect();
    let count = members.len();
    if count < 2 {
        for &i in &members {
            state.enemies[i].brood.joining = 0.0;
        }
        return;
    }
    let youngest = members.iter().map(|&i| state.enemies[i].brood.age).fold(f32::INFINITY, f32::min);
    if youngest < REJOIN_AFTER_S {
        return;
    }
    let sum = members.iter().fold(Vec2::ZERO, |s, &i| s + state.enemies[i].pos);
    let meet = sum * (1.0 / count as f32);
    let mut together = true;
    let mut long = false;
    for &i in &members {
        let e = &mut state.enemies[i];
        e.brood.joining += dt;
        e.brood.meet = meet;
        together &= (e.pos - meet).length() <= JOIN_RANGE;
        long |= e.brood.joining >= JOIN_MAX_S;
    }
    if !together && !long {
        return;
    }
    let lead = state.enemies[members[0]].clone();
    state.enemies.retain(|e| !(can_rejoin(e) && e.brood.id == brood));
    let hp = ((lead.brood.parent_hp as f32 * REJOIN_HP_FRAC * count as f32).round() as i32).max(1);
    let id = state.alloc_id();
    let pos = clamp_entity_to_map(meet, state.room_radius, 20.0, &state.map_type);
    let mut whole = Enemy::new(id, pos, hp, lead.speed / 2.3, "splitter");
    whole.radius *= SMALL_SCALE;
    whole.brood = Brood { generation: 1, id: brood, parent_hp: lead.brood.parent_hp, ..Brood::default() };
    whole.attack_cd = 1.5;
    whole.ai.attack_mult = lead.ai.attack_mult;
    assign_run_keys(&mut whole, &mut state.enemy_spawn_count);
    state.enemies.push(whole);
    let color = enemy_color("splitter", state.runtime.colorblind_palette);
    events.push(SimEvent::Shockwave { pos, color, max_radius: 60.0, ttl: 0.35 });
    events.push(SimEvent::Popup {
        pos: pos + Vec2::new(0.0, -34.0),
        text: "REJOINED".to_string(),
        color,
        big: false,
    });
    events.push(SimEvent::AudioCue("split"));
}

pub(crate) fn update_splitter(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    match enemy.ai.sub_state {
        EnemySubState::SplitterWindup => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.sub_timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::SplitterSlam;
                enemy.ai.sub_timer = SLAM_FLASH_S;
                enemy.brood.struck = false;
            }
            return MoveIntent::hold();
        }
        EnemySubState::SplitterSlam => {
            enemy.ai.sub_timer -= ctx.dt;
            if enemy.ai.sub_timer <= 0.0 {
                enemy.ai.sub_state = EnemySubState::None;
                enemy.attack_cd =
                    (SLAM_COOLDOWN_S + ctx.rng.range_f32(0.0, 0.8)) / sustained_cd_scale(enemy);
            }
            return MoveIntent::hold();
        }
        _ => {}
    }
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0
        && d < SLAM_RANGE
        && perception.invulnerable_left <= 0.0
        && can_propose_attack(skill, perception)
    {
        director.propose(make_proposal(enemy_idx, enemy, 1, SLAM_RANGE, d, perception, squad));
    }
    let dir = safe_dir(dvec, Vec2::new(1.0, 0.0));
    MoveIntent::role(steer_clear_of_obstacles(enemy, dir, ctx.obstacles), 1.0, None)
}

pub(crate) fn commit_slam(enemy: &mut Enemy) {
    enemy.ai.sub_state = EnemySubState::SplitterWindup;
    enemy.ai.sub_timer = SLAM_WINDUP_S;
    enemy.ai.windup_span = SLAM_WINDUP_S;
}

/// Shards fly apart, keep their distance, then rush to each other.
pub(crate) fn update_shard(
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
) -> MoveIntent {
    if enemy.brood.age < SCATTER_S {
        return MoveIntent::committed(enemy.brood.scatter, 1.5);
    }
    if enemy.brood.joining > 0.0 {
        let dir = safe_dir(enemy.brood.meet - enemy.pos, enemy.brood.scatter);
        return MoveIntent::committed(dir, 1.2);
    }
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    let dir = safe_dir(dvec, Vec2::new(1.0, 0.0));
    let sign = if enemy.spawn_index % 2 == 0 { 1.0 } else { -1.0 };
    let radial = ((d - SHARD_HOLD_RANGE) / 60.0).clamp(-1.0, 1.0);
    let mut mv = dir * radial + perp(dir) * (sign * 0.9);
    // Turn inward rather than grind along the wall.
    let ahead = enemy.pos + safe_dir(mv, dir) * 70.0;
    if (clamp_entity_to_map(ahead, ctx.room_radius, 20.0, ctx.map_type) - ahead).length() > 4.0 {
        mv = -perp(dir) * sign + safe_dir(-enemy.pos, dir) * 0.8;
    }
    MoveIntent::evade(steer_clear_of_obstacles(enemy, safe_dir(mv, dir), ctx.obstacles), 1.0)
}
