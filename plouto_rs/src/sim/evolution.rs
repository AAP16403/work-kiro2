//! Mutation evolutions: a maxed mutation plus its catalyst fuse into a build-defining upgrade.
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::f32::consts::TAU;

use crate::sim::math::{dist_sq, Vec2};
use crate::sim::mutations::EVOLUTIONS;
use crate::sim::projectile::Projectile;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::step::{damage_enemy_idx, kill_enemy_by_id};

const STORM_INTERVAL: f32 = 2.2;
const STORM_RANGE: f32 = 420.0;
const STORM_TARGETS: usize = 5;
const TEMPEST_EVERY: u32 = 12;
const TEMPEST_RING: usize = 14;
const HALO_INTERVAL: f32 = 1.5;
const HALO_RADIUS: f32 = 130.0;
const HALO_BULLET_CLEAR: f32 = 90.0;
const LANCE_EVERY: u32 = 7;
const CARRIER_INTERVAL: f32 = 3.0;
const CARRIER_MISSILES: usize = 5;
const PHANTOM_DELAY: f32 = 0.45;
const PHANTOM_RADIUS: f32 = 120.0;

#[derive(Debug, Clone, Default)]
pub struct EvolutionState {
    storm_cd: f32,
    halo_cd: f32,
    carrier_cd: f32,
    carrier_phase: f32,
    trigger_pulls: u32,
    lance_shots: u32,
    /// Afterimages left by dashes: start point and seconds until they detonate.
    afterimages: Vec<(Vec2, f32)>,
    /// Evolutions whose forging has already been announced.
    announced: BTreeSet<&'static str>,
}

fn owns(state: &SimState, key: &str) -> bool {
    state.mutations.stacks_of(key) > 0
}

/// Damages one enemy by id and kills it if the hit was lethal.
fn hit_enemy(
    state: &mut SimState,
    eid: u64,
    dmg: i32,
    source: &'static str,
    events: &mut Vec<SimEvent>,
) {
    if let Some(ei) = state.enemies.iter().position(|e| e.id == eid) {
        damage_enemy_idx(state, ei, dmg, false, source, events);
        if state.enemies.get(ei).is_some_and(|e| e.hp <= 0) {
            kill_enemy_by_id(state, eid, true, false, events);
        }
    }
}

/// Living enemies within `radius` of `center`, as (id, pos).
fn enemies_within(state: &SimState, center: Vec2, radius: f32) -> Vec<(u64, Vec2)> {
    let r2 = radius * radius;
    state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && dist_sq(e.pos, center) <= r2)
        .map(|e| (e.id, e.pos))
        .collect()
}

/// Damage from a weapon-relative multiplier, never below 1.
fn scaled_damage(state: &SimState, mult: f32) -> i32 {
    ((state.effective_player_damage() as f32) * mult)
        .round()
        .max(1.0) as i32
}

/// Runs every simulation step after the player's weapon fired.
pub fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) {
    // Announce each newly owned evolution exactly once.
    for evo in EVOLUTIONS {
        if owns(state, evo.def.key) && !state.evolution.announced.contains(evo.def.key) {
            state.evolution.announced.insert(evo.def.key);
            events.push(SimEvent::EvolutionForged {
                pos: state.player.pos,
                color: evo.def.accent,
            });
            events.push(SimEvent::AudioCue("evolution"));
        }
    }

    if owns(state, "evo_storm_lattice") {
        state.evolution.storm_cd -= dt;
        if state.evolution.storm_cd <= 0.0 {
            state.evolution.storm_cd = STORM_INTERVAL;
            storm_lattice_strike(state, events);
        }
    }

    if owns(state, "evo_solar_halo") {
        state.evolution.halo_cd -= dt;
        if state.evolution.halo_cd <= 0.0 {
            state.evolution.halo_cd = HALO_INTERVAL;
            solar_pulse(state, events);
        }
    }

    if owns(state, "evo_swarm_carrier") {
        state.evolution.carrier_cd -= dt;
        if state.evolution.carrier_cd <= 0.0 {
            state.evolution.carrier_cd = CARRIER_INTERVAL;
            launch_carrier_missiles(state, events);
        }
    }

    if !state.evolution.afterimages.is_empty() {
        let mut due = Vec::new();
        state.evolution.afterimages.retain_mut(|(pos, t)| {
            *t -= dt;
            if *t <= 0.0 {
                due.push(*pos);
                false
            } else {
                true
            }
        });
        for pos in due {
            phantom_detonate(state, pos, events);
        }
    }
}

fn storm_lattice_strike(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut targets: Vec<(f32, u64, Vec2)> = enemies_within(state, state.player.pos, STORM_RANGE)
        .into_iter()
        .map(|(id, pos)| (dist_sq(pos, state.player.pos), id, pos))
        .collect();
    // Nearest first; ties broken by id so the strike order is deterministic.
    targets.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    let dmg = scaled_damage(state, 1.6);
    let from = state.player.pos;
    for (_, eid, pos) in targets.into_iter().take(STORM_TARGETS) {
        events.push(SimEvent::TetherBeam {
            from,
            to: pos,
            color: [110, 232, 255],
        });
        events.push(SimEvent::HitParticles {
            pos,
            color: [150, 240, 255],
        });
        hit_enemy(state, eid, dmg, "storm lattice", events);
    }
}

fn solar_pulse(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let center = state.player.pos;
    let color = [255, 214, 120];
    events.push(SimEvent::Shockwave {
        pos: center,
        color,
        max_radius: HALO_RADIUS,
        ttl: 0.34,
    });
    events.push(SimEvent::ArenaPulse {
        pos: center,
        radius: HALO_RADIUS,
        color,
    });
    events.push(SimEvent::AudioCue("meteor_impact"));
    state.projectiles.retain(|p| {
        !(p.owner == "enemy" && dist_sq(p.pos, center) <= HALO_BULLET_CLEAR * HALO_BULLET_CLEAR)
    });
    let dmg = scaled_damage(state, 1.2);
    for (eid, _) in enemies_within(state, center, HALO_RADIUS) {
        hit_enemy(state, eid, dmg, "solar halo", events);
    }
}

fn launch_carrier_missiles(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let dmg = scaled_damage(state, 0.9);
    // The phase turns each volley so the missiles do not always fly the same spokes.
    state.evolution.carrier_phase = (state.evolution.carrier_phase + 0.7).rem_euclid(TAU);
    for i in 0..CARRIER_MISSILES {
        let ang = state.evolution.carrier_phase + (i as f32) * (TAU / CARRIER_MISSILES as f32);
        let dir = Vec2::new(ang.cos(), ang.sin());
        let mut p = Projectile::new(
            state.player.pos + dir * 14.0,
            dir * 300.0,
            dmg,
            2.4,
            "player",
            "missile",
        );
        p.homing_left = 2.4;
        p.weapon_name = "swarm_carrier".to_string();
        state.projectiles.push(p);
    }
    events.push(SimEvent::AudioCue("drone_fire"));
}

fn phantom_detonate(state: &mut SimState, pos: Vec2, events: &mut Vec<SimEvent>) {
    let color = [190, 160, 255];
    events.push(SimEvent::Shockwave {
        pos,
        color,
        max_radius: PHANTOM_RADIUS,
        ttl: 0.3,
    });
    let dmg = scaled_damage(state, 2.0);
    for (eid, _) in enemies_within(state, pos, PHANTOM_RADIUS) {
        hit_enemy(state, eid, dmg, "phantom drive", events);
    }
}

/// Runs when the weapon fires, before the shots enter the simulation.
pub fn on_player_shots(
    state: &mut SimState,
    muzzle: Vec2,
    aim: Vec2,
    shots: &mut Vec<Projectile>,
    _events: &mut Vec<SimEvent>,
) {
    let Some(template) = shots.first().cloned() else {
        return;
    };
    let speed = template.vel.length();

    if owns(state, "evo_bullet_tempest") {
        state.evolution.trigger_pulls += 1;
        if state.evolution.trigger_pulls % TEMPEST_EVERY == 0
            && template.projectile_type != "mortar"
        {
            let dmg = scaled_damage(state, 0.6);
            for i in 0..TEMPEST_RING {
                let ang = (i as f32) * (TAU / TEMPEST_RING as f32);
                let mut p = template.clone();
                p.pos = muzzle;
                p.vel = Vec2::new(ang.cos(), ang.sin()) * speed;
                p.damage = dmg;
                p.is_crit = false;
                shots.push(p);
            }
        }
    }

    if owns(state, "evo_singularity_lance") {
        state.evolution.lance_shots += 1;
        if state.evolution.lance_shots % LANCE_EVERY == 0 && template.projectile_type != "mortar" {
            let mut p = template.clone();
            p.pos = muzzle;
            p.vel = aim.normalized() * speed * 0.55;
            p.damage = scaled_damage(state, 2.5);
            p.pierce_left = 99;
            p.ttl = p.ttl.max(2.0);
            p.flight_duration = p.ttl;
            p.weapon_name = "singularity_lance".to_string();
            shots.push(p);
        }
    }
}

/// Runs when a dash starts; the player still stands on the dash's start point.
pub fn on_dash(state: &mut SimState, _events: &mut Vec<SimEvent>) {
    if owns(state, "evo_phantom_drive") {
        state
            .evolution
            .afterimages
            .push((state.player.pos, PHANTOM_DELAY));
    }
}
