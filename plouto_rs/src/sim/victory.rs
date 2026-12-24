//! The goal of a run and what comes after it. Clearing the first boss wave at or after
//! `FINAL_WAVE` wins the run. The player may then carry on in endless mode, where every
//! `DEPTH_WAVES` waves is one Depth and enemies grow past the normal curve.
//!
//! The sim stops on the winning step (`victory_pending`) until `enter_endless` is called, which
//! opens the reward for that boss. Finishing the run instead needs no sim change.

use crate::sim::enemy::Enemy;
use crate::sim::state::{SimEvent, SimState};

pub const FINAL_WAVE: i32 = 40;
pub const DEPTH_WAVES: i32 = 5;

/// Stardust for a win: what 25 cleared waves pay. Paid once per run.
pub const WIN_STARDUST: i32 = 100;
pub const WIN_STARDUST_EASY: f32 = 0.75;
pub const WIN_STARDUST_HARD: f32 = 1.5;

/// How much stronger enemies are at one Depth, on top of the normal wave curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthMult {
    pub hp: f32,
    pub damage: f32,
    pub speed: f32,
    pub extra_enemies: usize,
}

const fn depth_row(hp: f32, damage: f32, speed: f32, extra_enemies: usize) -> DepthMult {
    DepthMult { hp, damage, speed, extra_enemies }
}

/// Depth 1 to 5. Deeper than that, health and damage keep compounding; speed and numbers stop.
pub const DEPTHS: [DepthMult; 5] = [
    depth_row(1.35, 1.25, 1.02, 1),
    depth_row(1.80, 1.55, 1.04, 2),
    depth_row(2.50, 1.95, 1.06, 3),
    depth_row(3.40, 2.45, 1.08, 4),
    depth_row(4.60, 3.10, 1.10, 4),
];
const DEEP_HP_STEP: f32 = 1.4;
const DEEP_DAMAGE_STEP: f32 = 1.3;

pub fn depth_mult(depth: i32) -> DepthMult {
    if depth <= 0 {
        return depth_row(1.0, 1.0, 1.0, 0);
    }
    let last = DEPTHS.len() as i32;
    let mut m = DEPTHS[(depth.min(last) - 1) as usize];
    let beyond = (depth - last).clamp(0, 30);
    m.hp *= DEEP_HP_STEP.powi(beyond);
    m.damage *= DEEP_DAMAGE_STEP.powi(beyond);
    m
}

/// The Depth of the current wave; 0 outside endless mode.
pub fn depth(state: &SimState) -> i32 {
    if state.endless {
        (state.wave - state.win_wave - 1).max(0) / DEPTH_WAVES + 1
    } else {
        0
    }
}

pub fn current_mult(state: &SimState) -> DepthMult {
    depth_mult(depth(state))
}

/// True on the first wave of a Depth.
pub fn starts_depth(state: &SimState) -> bool {
    state.endless && (state.wave - state.win_wave - 1) % DEPTH_WAVES == 0
}

/// Applies the Depth to a freshly spawned enemy. Call exactly once per enemy.
pub fn harden(enemy: &mut Enemy, m: DepthMult) {
    if m.hp == 1.0 && m.speed == 1.0 {
        return;
    }
    let grow = |v: i32| ((v as f32) * m.hp).round() as i32;
    enemy.hp = grow(enemy.hp);
    enemy.max_hp = grow(enemy.max_hp);
    enemy.shield = grow(enemy.shield);
    enemy.ai.shield_max = grow(enemy.ai.shield_max);
    enemy.speed *= m.speed;
}

/// Marks the run as won if the wave just cleared is the winning one. Returns true when it did;
/// the caller then holds back the boss reward.
pub(crate) fn check_win(state: &mut SimState, cleared_wave: i32, events: &mut Vec<SimEvent>) -> bool {
    let boss_every = state.rules.boss_wave_every.max(1);
    if state.won || cleared_wave < FINAL_WAVE || cleared_wave % boss_every != 0 {
        return false;
    }
    state.won = true;
    state.victory_pending = true;
    state.win_wave = cleared_wave;
    state.win_time = state.time;
    state.run_stats.won = true;
    state.run_stats.won_hard = state.difficulty == "hard";
    state.run_stats.win_time_s = state.time;
    events.push(SimEvent::Victory);
    true
}

/// Carries on past the win: opens the reward for the final boss. Does nothing unless the victory
/// is waiting for an answer.
pub fn enter_endless(state: &mut SimState) -> Vec<SimEvent> {
    let mut events = Vec::new();
    if !state.victory_pending {
        return events;
    }
    state.victory_pending = false;
    state.endless = true;
    state.run_stats.depth = depth(state);
    crate::sim::step::open_boss_reward(state, &mut events);
    events
}

pub fn win_stardust(difficulty: &str) -> i32 {
    let mult = match difficulty {
        "easy" => WIN_STARDUST_EASY,
        "hard" => WIN_STARDUST_HARD,
        _ => 1.0,
    };
    (WIN_STARDUST as f32 * mult).round() as i32
}
