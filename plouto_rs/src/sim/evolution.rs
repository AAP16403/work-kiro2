//! Mutation evolutions: a maxed mutation plus its catalyst fuse into a build-defining upgrade.
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::f32::consts::TAU;

use crate::sim::families::on_blast;
use crate::sim::items::{Stat, Tag};
use crate::sim::math::{dist_sq, Vec2};
use crate::sim::mutations::EVOLUTIONS;
use crate::sim::power::{
    CHILL_SECONDS, NOVA_RADIUS, REAPER_MAX, REAPER_SECONDS, SLIPSTREAM_SECONDS, STORMCALLER_SECONDS,
    WEAVE_CAP, WEAVE_DELAY, WEAVE_PER_SECOND,
};
use crate::sim::projectile::Projectile;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::step::{damage_enemy_idx, kill_enemy_by_id};

const STORM_INTERVAL: f32 = 2.2;
const STORM_RANGE: f32 = 420.0;
const STORM_TARGETS: usize = 5;
const TEMPEST_EVERY: u32 = 8;
/// Damage of a ring bolt, as a share of one gun bolt.
const TEMPEST_SHARE: f32 = 0.8;
// Damage in seconds of the ship's own gun.
const LATTICE_SECONDS: f32 = 0.25;
const HALO_SECONDS: f32 = 0.35;
const CARRIER_SECONDS: f32 = 0.14;
const PHANTOM_SECONDS: f32 = 0.45;
const LANCE_SECONDS: f32 = 0.28;
const ZERO_SECONDS: f32 = 0.45;
const NOVA_BOMB_SECONDS: f32 = 1.0;
const TEMPEST_RING: usize = 14;
const HALO_INTERVAL: f32 = 1.5;
const HALO_RADIUS: f32 = 190.0;
const HALO_BULLET_CLEAR: f32 = 90.0;
const LANCE_EVERY: u32 = 7;
const CARRIER_INTERVAL: f32 = 3.0;
const CARRIER_MISSILES: usize = 5;
const PHANTOM_DELAY: f32 = 0.45;
const PHANTOM_RADIUS: f32 = 120.0;
const STRIKE_COOLDOWN: f32 = 0.35;
const STRIKE_RADIUS: f32 = 78.0;
const FREEZE_INTERVAL: f32 = 5.0;
const FREEZE_RADIUS: f32 = 280.0;
const FREEZE_SECONDS: f32 = 0.9;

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
    /// Stormcaller strikes waiting for the next step, and the time until another may be queued.
    strikes: Vec<Vec2>,
    strike_cd: f32,
    weave_carry: f32,
    freeze_cd: f32,
    reaper: u8,
    reaper_left: f32,
}

impl EvolutionState {
    pub fn reaper_stacks(&self) -> u8 {
        self.reaper
    }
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

    state.evolution.strike_cd = (state.evolution.strike_cd - dt).max(0.0);
    for pos in std::mem::take(&mut state.evolution.strikes) {
        lightning_strike(state, pos, events);
    }

    if state.evolution.reaper > 0 {
        state.evolution.reaper_left -= dt;
        if state.evolution.reaper_left <= 0.0 {
            state.evolution.reaper = 0;
        }
    }

    tick_aegis_weave(state, dt);

    if owns(state, "evo_absolute_zero") {
        state.evolution.freeze_cd -= dt;
        if state.evolution.freeze_cd <= 0.0 {
            state.evolution.freeze_cd = FREEZE_INTERVAL;
            absolute_zero(state, events);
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
    let dmg = state.effect_damage(Tag::Storm, LATTICE_SECONDS);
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
    let dmg = state.effect_damage(Tag::Swift, HALO_SECONDS);
    for (eid, _) in enemies_within(state, center, HALO_RADIUS) {
        hit_enemy(state, eid, dmg, "solar halo", events);
    }
}

fn launch_carrier_missiles(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let dmg = state.effect_damage(Tag::Fortune, CARRIER_SECONDS);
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
    let radius = PHANTOM_RADIUS * state.items.stats.value(Stat::BlastSize);
    events.push(SimEvent::Shockwave {
        pos,
        color,
        max_radius: radius,
        ttl: 0.3,
    });
    let dmg = state.effect_damage(Tag::Blast, PHANTOM_SECONDS);
    on_blast(state, pos, radius, dmg);
    for (eid, _) in enemies_within(state, pos, radius) {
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
            let dmg = ((state.gun_hit(&state.player.current_weapon) * TEMPEST_SHARE).round() as i32).max(1);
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
            p.damage = state.effect_damage(Tag::Gunner, LANCE_SECONDS);
            p.pierce_left = 99;
            p.ttl = p.ttl.max(2.0);
            p.flight_duration = p.ttl;
            p.weapon_name = "singularity_lance".to_string();
            shots.push(p);
        }
    }
}

/// Regrows shield up to the weave's own cap once the player has avoided damage for a while.
fn tick_aegis_weave(state: &mut SimState, dt: f32) {
    let stacks = state.mutations.stacks_of("aegis_weave").min(3) as usize;
    let calm = state.time - state.player.last_hurt >= WEAVE_DELAY;
    if stacks == 0 || !calm || state.player.shield >= WEAVE_CAP[stacks] {
        state.evolution.weave_carry = 0.0;
        return;
    }
    state.evolution.weave_carry += WEAVE_PER_SECOND[stacks] * dt;
    let whole = state.evolution.weave_carry.floor();
    state.evolution.weave_carry -= whole;
    state.player.shield = (state.player.shield + whole as i32).min(WEAVE_CAP[stacks]);
}

/// Marks a critical hit for a Stormcaller strike on the next step.
pub fn queue_strike(state: &mut SimState, pos: Vec2) {
    if owns(state, "stormcaller") && state.evolution.strike_cd <= 0.0 {
        state.evolution.strike_cd = STRIKE_COOLDOWN;
        state.evolution.strikes.push(pos);
    }
}

fn lightning_strike(state: &mut SimState, pos: Vec2, events: &mut Vec<SimEvent>) {
    let color = [175, 170, 255];
    events.push(SimEvent::TetherBeam {
        from: pos + Vec2::new(-150.0, -150.0),
        to: pos,
        color,
    });
    events.push(SimEvent::Shockwave {
        pos,
        color,
        max_radius: STRIKE_RADIUS,
        ttl: 0.22,
    });
    let stacks = state.mutations.stacks_of("stormcaller").min(3) as usize;
    let dmg = state.effect_damage(Tag::Storm, STORMCALLER_SECONDS[stacks]);
    for (eid, _) in enemies_within(state, pos, STRIKE_RADIUS) {
        hit_enemy(state, eid, dmg, "stormcaller", events);
    }
}

fn absolute_zero(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let (center, now) = (state.player.pos, state.time);
    let color = [190, 240, 255];
    let targets = enemies_within(state, center, FREEZE_RADIUS);
    if targets.is_empty() {
        state.evolution.freeze_cd = 0.25;
        return;
    }
    events.push(SimEvent::Shockwave {
        pos: center,
        color,
        max_radius: FREEZE_RADIUS,
        ttl: 0.4,
    });
    events.push(SimEvent::ArenaPulse {
        pos: center,
        radius: FREEZE_RADIUS,
        color,
    });
    events.push(SimEvent::AudioCue("time_slow_on"));
    let dmg = state.effect_damage(Tag::Storm, ZERO_SECONDS);
    for (eid, pos) in targets {
        if let Some(enemy) = state.enemies.iter_mut().find(|e| e.id == eid) {
            enemy.chill_until = now + CHILL_SECONDS * 1.5;
            if !enemy.is_boss() {
                enemy.stun_until = enemy.stun_until.max(now + FREEZE_SECONDS);
            }
        }
        events.push(SimEvent::HitParticles { pos, color });
        hit_enemy(state, eid, dmg, "absolute zero", events);
    }
}

/// Nova Bomb pickup: clears hostile shots and blasts everything near the ship.
pub fn nova_bomb(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let center = state.player.pos;
    let color = [255, 170, 90];
    state.projectiles.retain(|p| p.owner != "enemy");
    for (radius, ttl) in [(NOVA_RADIUS, 0.55), (NOVA_RADIUS * 0.6, 0.4)] {
        events.push(SimEvent::Shockwave {
            pos: center,
            color,
            max_radius: radius,
            ttl,
        });
    }
    events.push(SimEvent::ArenaPulse {
        pos: center,
        radius: NOVA_RADIUS,
        color,
    });
    events.push(SimEvent::AudioCue("meteor_impact"));
    state.add_shake(9.0, None);
    let dmg = state.effect_damage(Tag::Blast, NOVA_BOMB_SECONDS) + state.wave * 4;
    on_blast(state, center, NOVA_RADIUS, dmg);
    for (eid, _) in enemies_within(state, center, NOVA_RADIUS) {
        hit_enemy(state, eid, dmg, "nova bomb", events);
    }
}

/// Runs on every kill credited to the player.
pub fn on_kill(state: &mut SimState) {
    if owns(state, "evo_reaper_protocol") {
        state.evolution.reaper = (state.evolution.reaper + 1).min(REAPER_MAX);
        state.evolution.reaper_left = REAPER_SECONDS;
    }
}

/// Runs when a dash starts; the player still stands on the dash's start point.
pub fn on_dash(state: &mut SimState, _events: &mut Vec<SimEvent>) {
    if owns(state, "slipstream") {
        state.player.slipstream_until = state.time + SLIPSTREAM_SECONDS;
    }
    if owns(state, "evo_phantom_drive") {
        state
            .evolution
            .afterimages
            .push((state.player.pos, PHANTOM_DELAY));
    }
}
