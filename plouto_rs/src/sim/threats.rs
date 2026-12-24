//! Shared hooks for the newer enemies. Each one keeps its rules in its own file.

use crate::sim::enemy::Enemy;
use crate::sim::{burrower, conductor, harvester, splitter, tether};
use crate::sim::state::{SimEvent, SimState};

/// A hit an enemy lands on the player this step. `step` applies it like any other damage.
pub struct Strike {
    pub amount: i32,
    pub source: &'static str,
}

/// Damage of a marked area attack at this wave.
pub fn strike_damage(wave: i32, base: i32, cap: i32) -> i32 {
    (base + wave / 4).min(cap)
}

/// Runs once a step after movement.
pub fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) -> Vec<Strike> {
    let mut strikes = Vec::new();
    splitter::tick(state, dt.max(0.0), events, &mut strikes);
    tether::tick(state, dt.max(0.0), events, &mut strikes);
    burrower::tick(state, events, &mut strikes);
    harvester::tick(state, dt.max(0.0), events);
    conductor::tick(state, dt.max(0.0), events);
    strikes
}

/// Runs when an enemy is destroyed, after it has left the list.
pub fn on_death(state: &mut SimState, dead: &Enemy, events: &mut Vec<SimEvent>) {
    splitter::on_death(state, dead, events);
    harvester::on_death(state, dead, events);
}
