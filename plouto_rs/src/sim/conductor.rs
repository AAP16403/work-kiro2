//! The Conductor: marks one ally, which then attacks far more often, and lobs slow notes.
//!
//! The mark breaks when the Conductor dies, when the ally strays past `RANGE`, or when cover
//! comes between them. A note homes on the player and a single shot destroys it.

use crate::sim::ai_skill::AiSkill;
use crate::sim::behaviors::{
    can_propose_attack, make_proposal, steer_clear_of_obstacles, sustained_cd_scale, BehaviorContext,
};
use crate::sim::director::AttackDirector;
use crate::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use crate::sim::locomotion::MoveIntent;
use crate::sim::math::{point_segment_distance_sq, Vec2};
use crate::sim::perception::Perception;
use crate::sim::projectile::Projectile;
use crate::sim::squads::enemy_card;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::steer::safe_dir;
use crate::sim::tactics::SquadContext;

pub const RANGE: f32 = 420.0;
/// How much faster the marked ally's attacks come back.
pub const HASTE: f32 = 0.4;
const REMARK_S: f32 = 1.5;
pub const NOTE_WINDUP_S: f32 = 0.7;
const NOTE_COOLDOWN_S: f32 = 3.4;
pub const NOTE_SPEED: f32 = 112.0;
const NOTE_TURN: f32 = 2.0;
const NOTE_TTL: f32 = 4.5;
const MAX_NOTES: usize = 3;
const NOTE_RANGE: f32 = 480.0;
pub const NOTE: &str = "note";

/// Who a Conductor is leading, and whether this enemy is being led.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Baton {
    pub target: u64,
    pub cooldown: f32,
    /// Set on the marked ally.
    pub led: bool,
}

fn notes(projectiles: &[Projectile]) -> usize {
    projectiles.iter().filter(|p| p.projectile_type == NOTE).count()
}

pub(crate) fn update_conductor(
    enemy_idx: usize,
    enemy: &mut Enemy,
    ctx: &mut BehaviorContext<'_>,
    perception: &Perception,
    skill: &AiSkill,
    squad: &SquadContext,
    director: &mut AttackDirector,
) -> MoveIntent {
    if enemy.ai.sub_state == EnemySubState::ConductorWindup {
        enemy.ai.sub_timer -= ctx.dt;
        if enemy.ai.sub_timer <= 0.0 {
            let aim = safe_dir(perception.player_pos - enemy.pos, Vec2::new(1.0, 0.0));
            let damage = (8 + ctx.wave / 5).min(16);
            ctx.projectiles.push(
                Projectile::new(enemy.pos + aim * 16.0, aim * NOTE_SPEED, damage, NOTE_TTL, "enemy", NOTE)
                    .with_source("conductor"),
            );
            enemy.attack_cd = NOTE_COOLDOWN_S / sustained_cd_scale(enemy);
            enemy.ai.sub_state = EnemySubState::None;
        }
        return MoveIntent::hold();
    }
    let dvec = perception.player_pos - enemy.pos;
    let d = dvec.length();
    enemy.attack_cd -= ctx.dt;
    if enemy.attack_cd <= 0.0
        && d < NOTE_RANGE
        && notes(ctx.projectiles) < MAX_NOTES
        && can_propose_attack(skill, perception)
    {
        director.propose(make_proposal(enemy_idx, enemy, 1, NOTE_RANGE, d, perception, squad));
    }
    let dir = safe_dir(dvec, Vec2::new(1.0, 0.0));
    MoveIntent::role(steer_clear_of_obstacles(enemy, dir, ctx.obstacles), 1.0, None)
}

pub(crate) fn commit(enemy: &mut Enemy) {
    enemy.ai.sub_state = EnemySubState::ConductorWindup;
    enemy.ai.sub_timer = NOTE_WINDUP_S;
    enemy.ai.windup_span = NOTE_WINDUP_S;
}

fn clear_line(state: &SimState, a: Vec2, b: Vec2) -> bool {
    !state.runtime.enable_obstacles
        || state
            .obstacles
            .iter()
            .all(|o| point_segment_distance_sq(o.pos, a, b) > o.radius * o.radius)
}

fn can_lead(e: &Enemy) -> bool {
    !e.is_dead
        && e.hp > 0
        && !e.is_boss()
        && !matches!(e.role, EnemyRole::Conductor | EnemyRole::EggSac | EnemyRole::Swarm | EnemyRole::Shard)
}

/// Keeps marks up, hurries marked allies, steers notes and lets shots destroy them.
pub(crate) fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) {
    steer_notes(state, dt, events);
    for e in state.enemies.iter_mut() {
        e.baton.led = false;
    }
    if !state.enemies.iter().any(|e| e.role == EnemyRole::Conductor) {
        return;
    }
    let now = state.time;
    for i in 0..state.enemies.len() {
        let e = &state.enemies[i];
        if e.role != EnemyRole::Conductor || e.is_dead || e.hp <= 0 {
            continue;
        }
        let (pos, target) = (e.pos, e.baton.target);
        let held = state
            .enemies
            .iter()
            .position(|o| o.id == target && can_lead(o))
            .filter(|&j| {
                let at = state.enemies[j].pos;
                (at - pos).length() <= RANGE && clear_line(state, pos, at)
            });
        if let Some(j) = held {
            lead(&mut state.enemies[j], dt, now);
            continue;
        }
        let e = &mut state.enemies[i];
        if e.baton.target != 0 {
            e.baton.target = 0;
            e.baton.cooldown = REMARK_S;
        }
        e.baton.cooldown -= dt;
        if e.baton.cooldown > 0.0 {
            continue;
        }
        // The most dangerous ally it can see and nobody else is leading.
        let taken: Vec<u64> = state.enemies.iter().map(|o| o.baton.target).filter(|&t| t != 0).collect();
        let pick = state
            .enemies
            .iter()
            .filter(|o| can_lead(o) && !taken.contains(&o.id))
            .filter(|o| (o.pos - pos).length() <= RANGE && clear_line(state, pos, o.pos))
            .max_by_key(|o| (enemy_card(o.role).map_or(0, |c| c.threat), std::cmp::Reverse(o.id)))
            .map(|o| o.id);
        if let Some(id) = pick {
            state.enemies[i].baton.target = id;
            events.push(SimEvent::AudioCue("event_warn"));
        }
    }
}

fn lead(e: &mut Enemy, dt: f32, now: f32) {
    e.baton.led = true;
    if e.is_stunned(now) {
        return;
    }
    // Cooldowns come back sooner; warnings stay as long as ever.
    let extra = dt * HASTE;
    e.attack_cd -= extra;
    if let Some(cd) = e.ai.lunge_cd.as_mut() {
        *cd -= extra;
    }
    e.ai.role_cd = (e.ai.role_cd - extra).max(0.0);
}

fn steer_notes(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) {
    if !state.projectiles.iter().any(|p| p.projectile_type == NOTE) {
        return;
    }
    let player = state.player.pos;
    let mut i = 0;
    while i < state.projectiles.len() {
        if state.projectiles[i].projectile_type != NOTE {
            i += 1;
            continue;
        }
        let note = &mut state.projectiles[i];
        let want = safe_dir(player - note.pos, note.vel);
        let have = safe_dir(note.vel, want);
        let turn = (have.x * want.y - have.y * want.x).atan2(have.dot(want));
        let step = turn.clamp(-NOTE_TURN * dt, NOTE_TURN * dt);
        let (s, c) = step.sin_cos();
        note.vel = Vec2::new(have.x * c - have.y * s, have.x * s + have.y * c) * NOTE_SPEED;
        let (at, from) = (note.pos, note.prev_pos.unwrap_or(note.pos));
        let shot = state.projectiles.iter().position(|p| {
            let a = p.prev_pos.unwrap_or(p.pos);
            p.owner == "player"
                && (point_segment_distance_sq(at, a, p.pos) <= 17.0 * 17.0
                    || point_segment_distance_sq(p.pos, from, at) <= 17.0 * 17.0)
        });
        let Some(shot) = shot else {
            i += 1;
            continue;
        };
        events.push(SimEvent::HitParticles { pos: at, color: [255, 232, 180] });
        if state.projectiles[shot].pierce_left > 0 {
            state.projectiles.remove(i);
        } else {
            state.projectiles.remove(i.max(shot));
            state.projectiles.remove(i.min(shot));
            i = i.min(shot);
        }
    }
}
