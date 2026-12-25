//! Families tie the RPG together. Cards, shop items, ships and picked-up guns all belong to the
//! same six families, and every point in a family strengthens everything in it:
//!
//! - **Effects** (blasts, lightning, blades, missiles, drones, Ultra) deal damage worth so many
//!   seconds of the ship's own gun, times the family's power. So gun upgrades help every build,
//!   and points in the family make its effects rival the gun.
//! - **Sets** pay stat bonuses at `SET_AT` points.
//! - The first family to reach `DOCTRINE_AT` becomes the run's **doctrine** and changes how the
//!   ship fights until the run ends.

use crate::sim::items::{tag_count, Tag, TAGS};
use crate::sim::math::{dist_sq, Vec2};
use crate::sim::mutations::{MutationState, EVOLUTIONS, MUTATIONS};
use crate::sim::projectile::Projectile;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::step::{damage_enemy_idx, kill_enemy_by_id};
use crate::sim::weapons::{get_effective_fire_rate, weapon_min_cooldown, Weapon};

/// Points at which a family's three set bonuses start.
pub const SET_AT: [u32; 3] = [3, 6, 9];
pub const DOCTRINE_AT: u32 = 10;
/// Extra effect damage per point.
pub const POWER_PER_POINT: f32 = 0.06;
/// Points an evolution counts for; other cards count one per level.
pub const EVOLUTION_POINTS: u32 = 2;
/// Extra damage per point for a picked-up gun of a Blast or Storm build.
pub const GUN_PER_POINT: f32 = 0.04;
/// Fire rate past what a gun can use becomes damage at this rate.
pub const OVERFLOW_RATE: f32 = 0.7;

// Doctrines.
pub const SECOND_GUN_DAMAGE: f32 = 0.6;
pub const LONE_GUN_BONUS: f32 = 0.15;
pub const ECHO_DELAY: f32 = 0.4;
pub const ECHO_DAMAGE: f32 = 0.5;
const ECHO_MAX: usize = 24;
pub const THUNDER_EVERY: u32 = 24;
const THUNDER_TARGETS: usize = 6;
const THUNDER_SECONDS: f32 = 0.36;
const THUNDER_RANGE: f32 = 460.0;
pub const IMAGE_SECONDS: f32 = 2.5;
const IMAGE_MAX: usize = 3;
const IMAGE_SHOT_EVERY: f32 = 0.25;
pub const IMAGE_DAMAGE: f32 = 0.45;
pub const BASTION_BONUS: f32 = 0.25;
const BASTION_SECONDS: f32 = 1.3;
const BASTION_RADIUS: f32 = 190.0;
/// Blast doctrine: gun hits between explosions, and their size.
const SHELL_EVERY: u32 = 12;
const SHELL_RADIUS: f32 = 88.0;
const SHELL_SECONDS: f32 = 0.16;
const JACKPOT_EVERY: f32 = 5.0;
const JACKPOT_MISSILES: usize = 5;
const JACKPOT_SECONDS: f32 = 0.14;
const JACKPOT_SURGE_SECONDS: f32 = 2.0;

// Cards that live here.
pub const RIPOSTE_SECONDS: [f32; 4] = [0.0, 0.45, 0.70, 0.95];
const RIPOSTE_RADIUS: [f32; 4] = [0.0, 130.0, 150.0, 170.0];
pub const SPIKES_SECONDS: [f32; 4] = [0.0, 0.55, 0.85, 1.15];
const SPIKES_RADIUS: f32 = 140.0;
const SPIKES_COOLDOWN: f32 = 0.5;

/// A blast that goes off once more.
#[derive(Debug, Clone)]
struct Echo {
    pos: Vec2,
    radius: f32,
    damage: i32,
    left: f32,
}

/// A copy of the ship left behind by a dash.
#[derive(Debug, Clone)]
pub struct AfterImage {
    pub pos: Vec2,
    pub left: f32,
    shot_cd: f32,
}

impl AfterImage {
    /// True for a moment after the copy fires, for its muzzle flick.
    pub fn flick(&self) -> bool {
        self.shot_cd > IMAGE_SHOT_EVERY - 0.07
    }
}

#[derive(Debug, Clone, Default)]
pub struct FamilyState {
    points: [u32; TAGS.len()],
    pub doctrine: Option<Tag>,
    echoes: Vec<Echo>,
    pub images: Vec<AfterImage>,
    gun_hits: u32,
    /// Explosions waiting for the next step.
    shells: Vec<Vec2>,
    jackpot_cd: f32,
    second_cd: f32,
    shield_up: bool,
    spikes_cd: f32,
}

impl FamilyState {
    pub fn points(&self, family: Tag) -> u32 {
        self.points.get(family as usize).copied().unwrap_or(0)
    }

    /// How full the Thunderhead strike is, 0..1.
    pub fn thunder_charge(&self) -> f32 {
        self.gun_hits as f32 / THUNDER_EVERY as f32
    }

    pub fn all_points(&self) -> [u32; TAGS.len()] {
        self.points
    }

    /// Multiplier on the damage of the family's effects.
    pub fn power(&self, family: Tag) -> f32 {
        1.0 + POWER_PER_POINT * self.points(family) as f32
    }

    pub fn is_doctrine(&self, family: Tag) -> bool {
        self.doctrine == Some(family)
    }
}

/// Points that mutations and evolutions add to `family`.
pub fn card_points(mutations: &MutationState, family: Tag) -> u32 {
    let cards: u32 = MUTATIONS
        .iter()
        .filter(|m| m.tag == family)
        .map(|m| u32::from(mutations.stacks_of(m.key)))
        .sum();
    let evolutions = EVOLUTIONS
        .iter()
        .filter(|e| e.def.tag == family && mutations.stacks_of(e.def.key) > 0)
        .count() as u32;
    cards + evolutions * EVOLUTION_POINTS
}

/// The family a ship belongs to. The Vanguard has a point in every one.
pub fn ship_family(ship_id: &str) -> Option<Tag> {
    match ship_id {
        "interceptor" => Some(Tag::Swift),
        "lancer" => Some(Tag::Gunner),
        "bulwark" => Some(Tag::Hull),
        "tactician" => Some(Tag::Storm),
        "prospector" => Some(Tag::Fortune),
        _ => None,
    }
}

pub fn ship_points(ship_id: &str, family: Tag) -> u32 {
    match ship_family(ship_id) {
        Some(own) if own == family => 2,
        Some(_) => 0,
        None => 1,
    }
}

/// Points a relic adds to its family.
pub const RELIC_POINTS: u32 = 2;

pub fn relic_family(key: &str) -> Option<Tag> {
    Some(match key {
        "relic_deadeye" | "relic_rangefinder" => Tag::Gunner,
        "relic_feedback_coil" => Tag::Blast,
        "relic_phase_shard" | "relic_vector_jets" | "relic_cold_start" => Tag::Swift,
        "relic_soul_rivet" | "relic_counterweight" | "relic_impact_loom" => Tag::Hull,
        "relic_aegis_relay" | "relic_pulse_capacitor" => Tag::Storm,
        "relic_graviton" | "relic_salvage_mesh" | "relic_bounty_mark" => Tag::Fortune,
        _ => return None,
    })
}

/// The family a picked-up gun belongs to.
pub fn gun_family(projectile_type: &str) -> Tag {
    match projectile_type {
        "missile" | "flak" | "mortar" => Tag::Blast,
        "plasma" => Tag::Storm,
        _ => Tag::Gunner,
    }
}

/// Every point a run has in `family` right now.
pub fn count(state: &SimState, family: Tag) -> u32 {
    tag_count(&state.items.owned, family)
        + card_points(&state.mutations, family)
        + ship_points(&state.ship_id, family)
        + state
            .run_permanent_rewards
            .iter()
            .filter(|r| relic_family(r) == Some(family))
            .count() as u32
            * RELIC_POINTS
}

/// Recounts the points; sets, hull and the doctrine follow. Cheap when nothing changed.
pub fn refresh(state: &mut SimState) {
    let points = TAGS.map(|t| count(state, t));
    if points == state.families.points {
        return;
    }
    state.families.points = points;
    state.items.stats = crate::sim::items::ItemStats::with_points(&state.items.owned, &points);
    crate::sim::items::refresh_hull(state);
    if state.families.doctrine.is_none() {
        // The strongest one, and the first in the list if two arrive together.
        let best = TAGS
            .into_iter()
            .filter(|&t| points[t as usize] >= DOCTRINE_AT)
            .max_by_key(|&t| (points[t as usize], std::cmp::Reverse(t as usize)));
        state.families.doctrine = best;
        state.families.shield_up = state.player.shield > 0;
    }
}

impl SimState {
    /// The ship's own gun, even while another is picked up.
    pub fn own_gun(&self) -> &Weapon {
        self.player.weapon_base.as_ref().unwrap_or(&self.player.current_weapon)
    }

    pub fn mark_of(&self, weapon: &Weapon) -> u8 {
        self.player.weapon_mastery.get(&weapon.key).copied().unwrap_or(1)
    }

    /// Seconds between shots of `weapon`.
    pub fn gun_interval(&self, weapon: &Weapon) -> f32 {
        get_effective_fire_rate(weapon, self.effective_player_fire_rate()).max(weapon_min_cooldown(weapon))
    }

    /// Fire rate that `weapon` cannot use, turned into damage.
    pub fn fire_overflow(&self, weapon: &Weapon) -> f32 {
        let ratio = self.raw_player_fire_rate() / crate::sim::config::PLAYER_FIRE_RATE;
        let wanted = weapon.fire_rate * ratio.min(1.0).powf(crate::sim::config::FIRE_RATE_CURVE);
        1.0 + (self.gun_interval(weapon) / wanted.max(0.01) - 1.0).max(0.0) * OVERFLOW_RATE
    }

    /// Damage multiplier of a gun from its mark, its family and spare fire rate.
    pub fn gun_mult(&self, weapon: &Weapon) -> f32 {
        let family = match gun_family(&weapon.projectile_type) {
            Tag::Gunner => 1.0,
            f => 1.0 + GUN_PER_POINT * self.families.points(f) as f32,
        };
        crate::sim::power::mastery_mult(self.mark_of(weapon)) * family * self.fire_overflow(weapon)
    }

    /// Damage of one bolt of `weapon` without a critical hit.
    pub fn gun_hit(&self, weapon: &Weapon) -> f32 {
        (weapon.damage as f32 + 5.0) * self.player_power() / 10.0 * self.gun_mult(weapon)
    }

    /// Average damage per second of `weapon` if every bolt lands.
    pub fn dps_of(&self, weapon: &Weapon) -> f32 {
        let twins = if weapon.projectile_type == "mortar" {
            0.0
        } else {
            f32::from(self.mutations.stacks_of("twin_barrels")) * crate::sim::mutations::TWIN_DAMAGE
        };
        let volley = weapon.projectile_count as f32 + twins;
        let crit = self.total_weapon_crit_chance(weapon.crit_chance);
        let crit_mult = weapon.crit_mult + self.effective_crit_mult() + self.crit_overflow(weapon);
        self.gun_hit(weapon) * volley * (1.0 + crit * (crit_mult - 1.0)) / self.gun_interval(weapon).max(0.01)
    }

    /// Crit chance past the cap, added to the crit multiplier.
    pub fn crit_overflow(&self, weapon: &Weapon) -> f32 {
        (weapon.crit_chance + self.effective_crit_chance() - 0.85).max(0.0)
    }

    /// Damage of an effect worth `seconds` of the ship's own gun, raised by its family.
    pub fn effect_damage(&self, family: Tag, seconds: f32) -> i32 {
        (self.dps_of(self.own_gun()) * seconds * self.families.power(family)).round().max(1.0) as i32
    }

    /// The doctrine's share of the ship's damage.
    pub fn doctrine_damage(&self) -> f32 {
        match self.families.doctrine {
            Some(Tag::Hull) if self.player.shield > 0 => 1.0 + BASTION_BONUS,
            Some(Tag::Gunner) if self.player.weapon_base.is_none() => 1.0 + LONE_GUN_BONUS,
            _ => 1.0,
        }
    }
}

/// Damages every living enemy within `radius` of `center`.
pub(crate) fn blast(
    state: &mut SimState,
    center: Vec2,
    radius: f32,
    damage: i32,
    source: &'static str,
    events: &mut Vec<SimEvent>,
) {
    let ids: Vec<u64> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && dist_sq(e.pos, center) <= (radius + e.radius * 0.5).powi(2))
        .map(|e| e.id)
        .collect();
    for id in ids {
        strike(state, id, damage, source, events);
    }
}

fn strike(state: &mut SimState, id: u64, damage: i32, source: &'static str, events: &mut Vec<SimEvent>) {
    if let Some(i) = state.enemies.iter().position(|e| e.id == id) {
        damage_enemy_idx(state, i, damage, false, source, events);
        if state.enemies.get(i).is_some_and(|e| e.id == id && e.hp <= 0) {
            kill_enemy_by_id(state, id, true, false, events);
        }
    }
}

fn wave(pos: Vec2, radius: f32, color: [u8; 3], ttl: f32) -> SimEvent {
    SimEvent::Shockwave { pos, color, max_radius: radius, ttl }
}

/// Every explosion of the player reports here. With the Blast doctrine it goes off once more.
pub(crate) fn on_blast(state: &mut SimState, pos: Vec2, radius: f32, damage: i32) {
    if state.families.is_doctrine(Tag::Blast) && state.families.echoes.len() < ECHO_MAX {
        state.families.echoes.push(Echo {
            pos,
            radius,
            damage: ((damage as f32 * ECHO_DAMAGE).round() as i32).max(1),
            left: ECHO_DELAY,
        });
    }
}

/// A shot of the player's guns landed. The lightning itself waits for `tick`.
pub(crate) fn on_gun_hit(state: &mut SimState, at: Vec2) {
    let f = &mut state.families;
    match f.doctrine {
        Some(Tag::Storm) => f.gun_hits += 1,
        Some(Tag::Blast) => {
            f.gun_hits += 1;
            if f.gun_hits >= SHELL_EVERY {
                f.gun_hits = 0;
                f.shells.push(at);
            }
        }
        _ => {}
    }
}

fn thunderhead(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if !state.families.is_doctrine(Tag::Storm) || state.families.gun_hits < THUNDER_EVERY {
        return;
    }
    state.families.gun_hits = 0;
    let from = state.player.pos;
    let mut near: Vec<(f32, u64, Vec2)> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && dist_sq(e.pos, from) <= THUNDER_RANGE * THUNDER_RANGE)
        .map(|e| (dist_sq(e.pos, from), e.id, e.pos))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let damage = state.effect_damage(Tag::Storm, THUNDER_SECONDS);
    for (_, id, pos) in near.into_iter().take(THUNDER_TARGETS) {
        events.push(SimEvent::TetherBeam { from: pos + Vec2::new(-170.0, -170.0), to: pos, color: [190, 180, 255] });
        events.push(wave(pos, 60.0, [175, 170, 255], 0.22));
        strike(state, id, damage, "thunderhead", events);
    }
    events.push(SimEvent::AudioCue("meteor_impact"));
}

pub(crate) fn on_dash(state: &mut SimState) {
    if state.families.is_doctrine(Tag::Swift) {
        if state.families.images.len() >= IMAGE_MAX {
            state.families.images.remove(0);
        }
        state.families.images.push(AfterImage {
            pos: state.player.pos,
            left: IMAGE_SECONDS,
            shot_cd: 0.0,
        });
    }
}

/// Launches `n` homing missiles in a ring from the ship.
fn missiles(state: &mut SimState, n: usize, damage: i32, name: &str, events: &mut Vec<SimEvent>) {
    for i in 0..n {
        let ang = state.time * 1.7 + i as f32 * std::f32::consts::TAU / n as f32;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let mut p = Projectile::new(state.player.pos + dir * 14.0, dir * 320.0, damage, 2.4, "player", "missile");
        p.homing_left = 2.4;
        p.weapon_name = name.to_string();
        state.projectiles.push(p);
    }
    events.push(SimEvent::AudioCue("drone_fire"));
}

fn jackpot(state: &mut SimState, events: &mut Vec<SimEvent>) {
    state.families.jackpot_cd = JACKPOT_EVERY;
    let damage = state.effect_damage(Tag::Fortune, JACKPOT_SECONDS);
    missiles(state, JACKPOT_MISSILES, damage, "jackpot", events);
}

pub(crate) fn on_pickup(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if !state.families.is_doctrine(Tag::Fortune) {
        return;
    }
    jackpot(state, events);
    let now = state.time;
    let p = &mut state.player;
    for surge in [&mut p.surge_damage, &mut p.surge_fire, &mut p.surge_speed] {
        if surge.until > now {
            surge.until += JACKPOT_SURGE_SECONDS;
        }
    }
}

/// Riposte: a Perfect Dodge cuts everything round the ship.
pub(crate) fn on_perfect_dodge(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let level = state.mutations.stacks_of("riposte").min(3) as usize;
    if level == 0 {
        return;
    }
    let (pos, radius) = (state.player.pos, RIPOSTE_RADIUS[level]);
    let damage = state.effect_damage(Tag::Swift, RIPOSTE_SECONDS[level]);
    events.push(wave(pos, radius, [120, 245, 225], 0.26));
    events.push(SimEvent::ArenaPulse { pos, radius, color: [120, 245, 225] });
    state.projectiles.retain(|p| p.owner != "enemy" || dist_sq(p.pos, pos) > radius * radius);
    blast(state, pos, radius, damage, "riposte", events);
}

/// The player's own gun fires beside a picked-up one (Gunner doctrine).
pub(crate) fn second_gun(state: &mut SimState, aim: Vec2, dt: f32) {
    state.families.second_cd -= dt;
    let Some(gun) = state.player.weapon_base.clone() else {
        return;
    };
    if !state.families.is_doctrine(Tag::Gunner) || state.families.second_cd > 0.0 {
        return;
    }
    state.families.second_cd = state.gun_interval(&gun);
    let side = Vec2::new(-aim.y, aim.x) * 9.0;
    let damage = (state.dps_of(&gun) * state.gun_interval(&gun) * SECOND_GUN_DAMAGE).round().max(1.0) as i32;
    let mut p = Projectile::new(
        state.player.pos + aim * 10.0 + side,
        aim * gun.projectile_speed,
        damage,
        2.4,
        "player",
        &gun.projectile_type,
    );
    p.weapon_name = gun.name.clone();
    p.pierce_left = state.mutations.extra_pierce();
    state.projectiles.push(p);
}

/// Runs every simulation step.
pub(crate) fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) {
    let before = state.families.doctrine;
    refresh(state);
    if let (None, Some(tag)) = (before, state.families.doctrine) {
        events.push(SimEvent::EvolutionForged { pos: state.player.pos, color: tag.color() });
        events.push(SimEvent::AudioCue("evolution"));
        events.push(SimEvent::Banner {
            title: format!("{} DOCTRINE", tag.label()),
            subtitle: tag.doctrine().1.to_string(),
            color: tag.color(),
            duration: 3.2,
        });
    }

    thunderhead(state, events);
    for pos in std::mem::take(&mut state.families.shells) {
        let radius = SHELL_RADIUS * state.items.stats.value(crate::sim::items::Stat::BlastSize);
        let damage = state.effect_damage(Tag::Blast, SHELL_SECONDS);
        events.push(wave(pos, radius, [255, 165, 95], 0.24));
        on_blast(state, pos, radius, damage);
        blast(state, pos, radius, damage, "aftershock", events);
    }
    if state.families.is_doctrine(Tag::Fortune) && state.wave_active {
        state.families.jackpot_cd -= dt;
        if state.families.jackpot_cd <= 0.0 && state.enemies.iter().any(|e| !e.is_dead && e.hp > 0) {
            jackpot(state, events);
        }
    }

    if !state.families.echoes.is_empty() {
        let mut due = Vec::new();
        state.families.echoes.retain_mut(|e| {
            e.left -= dt;
            if e.left <= 0.0 {
                due.push(e.clone());
            }
            e.left > 0.0
        });
        for e in due {
            events.push(wave(e.pos, e.radius, [255, 150, 95], 0.24));
            blast(state, e.pos, e.radius, e.damage, "aftershock", events);
        }
    }

    if !state.families.images.is_empty() {
        let damage = (state.dps_of(state.own_gun()) * IMAGE_SHOT_EVERY * IMAGE_DAMAGE
            * state.families.power(Tag::Swift))
        .round()
        .max(1.0) as i32;
        let foes: Vec<Vec2> = state
            .enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0 && !e.is_buried())
            .map(|e| e.pos)
            .collect();
        let mut shots = Vec::new();
        state.families.images.retain_mut(|image| {
            image.left -= dt;
            image.shot_cd -= dt;
            if image.shot_cd <= 0.0 {
                let aim = foes
                    .iter()
                    .min_by(|a, b| dist_sq(**a, image.pos).total_cmp(&dist_sq(**b, image.pos)));
                if let Some(at) = aim.filter(|at| dist_sq(**at, image.pos) < 520.0 * 520.0) {
                    image.shot_cd = IMAGE_SHOT_EVERY;
                    let dir = (*at - image.pos).normalized();
                    let mut p = Projectile::new(image.pos + dir * 12.0, dir * 460.0, damage, 1.4, "player", "bolt");
                    p.weapon_name = "afterimage".to_string();
                    p.homing_left = 0.25;
                    shots.push(p);
                }
            }
            image.left > 0.0
        });
        state.projectiles.extend(shots);
    }

    // Hull: a broken shield bursts, and spikes answer every hit.
    let up = state.player.shield > 0;
    if state.families.is_doctrine(Tag::Hull) && state.families.shield_up && !up {
        let pos = state.player.pos;
        let damage = state.effect_damage(Tag::Hull, BASTION_SECONDS);
        events.push(wave(pos, BASTION_RADIUS, [160, 210, 130], 0.34));
        events.push(SimEvent::AudioCue("meteor_impact"));
        blast(state, pos, BASTION_RADIUS, damage, "bastion", events);
    }
    state.families.shield_up = up;
    state.families.spikes_cd = (state.families.spikes_cd - dt).max(0.0);
    let level = state.mutations.stacks_of("spiked_hull").min(3) as usize;
    let hurt = state.player.last_hurt > 0.0 && state.time - state.player.last_hurt <= dt * 1.5;
    if level > 0 && hurt && state.families.spikes_cd <= 0.0 {
        state.families.spikes_cd = SPIKES_COOLDOWN;
        let pos = state.player.pos;
        let damage = state.effect_damage(Tag::Hull, SPIKES_SECONDS[level]);
        events.push(wave(pos, SPIKES_RADIUS, [190, 225, 150], 0.26));
        blast(state, pos, SPIKES_RADIUS, damage, "spiked hull", events);
    }
}
