//! Ships and their variants: the one loadout choice, the small rules each variant plays by, and
//! per-ship mastery.
//!
//! A ship is a base hull (`archetypes.rs`) with four variants. Variant 1 is the plain hull. The
//! others change how it plays and always give something up. Rules hook into the sim through the
//! `on_*` functions below. Mastery is earned per ship from run XP and gives small starting perks,
//! variants 2-4 at levels 3, 6 and 9, and a gold trim at 10. Daily Challenge ignores all of it.

use crate::sim::archetypes::{get_archetype, ArchetypeDef};
use crate::sim::items::Tag;
use crate::sim::math::{clamp_entity_to_map, Vec2};
use crate::sim::powerup::PowerUp;
use crate::sim::state::{SimEvent, SimState};
use crate::sim::step::{damage_enemy_idx, kill_enemy_by_id};

// ---- Tuning ----------------------------------------------------------------------------------
/// Total run XP needed for mastery levels 1-10.
pub const MASTERY_XP: [i32; 10] = [0, 100, 250, 450, 700, 1000, 1400, 1900, 2500, 3200];
pub const MASTERY_MAX_LEVEL: u8 = 10;
const XP_PER_WAVE: i32 = 10;
const XP_PER_BOSS: i32 = 40;
const XP_WIN: i32 = 300;
/// Mastery levels that unlock variants 1-4.
pub const VARIANT_LEVEL: [u8; 4] = [1, 3, 6, 9];
/// Mastery levels that give a perk, in the order of `ShipDef::perks`.
pub const PERK_LEVEL: [u8; 5] = [2, 4, 5, 7, 8];

const FIRE_SEGMENT_SPACING: f32 = 18.0;
const REPAIR_EVERY: u32 = 12;
const REPAIR_HULL: i32 = 4;
const FURY_MAX: f32 = 0.35;
const DASH_CUT_LENGTH: f32 = 130.0;
const DASH_CUT_WIDTH: f32 = 30.0;
const DASH_CUT_SECONDS: f32 = 0.20;
const PULL_RADIUS: f32 = 110.0;
const PULL_STEP: f32 = 34.0;
const ANCHOR_STILL_BONUS: f32 = 1.35;
const ANCHOR_MOVING: f32 = 0.90;
const ANCHOR_STILL_SPEED: f32 = 25.0;
const BOUNCES: i32 = 2;
const RAM_SHIELD: i32 = 6;
const RECHARGE_DELAY: f32 = 4.0;
const RECHARGE_PER_SECOND: f32 = 8.0;
const RECHARGE_CAP: i32 = 40;
const THORNS_RADIUS: f32 = 140.0;
const THORNS_SECONDS: f32 = 0.35;
const STRIKE_EVERY: u32 = 8;
const STRIKE_SECONDS: f32 = 0.45;
const MAGNET_REACH: f32 = 3.5;
const PICKUP_SHIELD: i32 = 8;
/// Prospector: extra scrap earned and extra power-up drop chance.
const PROSPECTOR_SCRAP: f32 = 1.30;
const PROSPECTOR_LUCK: f32 = 1.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    None,
    Fire,
    Repair,
    Fury,
    NoShield,
    DashCut,
    Pull,
    Anchor,
    Bounce,
    Ram,
    Recharge,
    Thorns,
    Charged,
    Strike,
    Jackpot,
    Magnet,
    PickupShield,
}

pub struct VariantDef {
    pub id: &'static str,
    pub name: &'static str,
    /// Skin whose colours this variant wears.
    pub look: &'static str,
    pub up: &'static str,
    pub down: &'static str,
    pub rule: Rule,
    /// Multiplier on gun and weapon damage.
    pub damage: f32,
    /// A mutation owned from the start, on top of the hull's own.
    pub extra: Option<&'static str>,
    tweak: fn(&mut ArchetypeDef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perk {
    Hull,
    Damage,
    Speed,
    Shield,
    Crit,
}

impl Perk {
    pub fn text(self) -> &'static str {
        match self {
            Perk::Hull => "+2% max hull",
            Perk::Damage => "+2% damage",
            Perk::Speed => "+1.5% speed",
            Perk::Shield => "+5 starting shield",
            Perk::Crit => "+1% crit chance",
        }
    }
}

/// How a ship is unlocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    Free,
    Wave(i32),
    Kills(i32),
    Bosses(i32),
    Runs(i32),
}

impl Goal {
    pub fn text(self) -> String {
        match self {
            Goal::Free => "Free".to_string(),
            Goal::Wave(v) => format!("Reach wave {v}"),
            Goal::Kills(v) => format!("Destroy {v} enemies in total"),
            Goal::Bosses(v) => format!("Defeat {v} bosses in total"),
            Goal::Runs(v) => format!("Finish {v} runs"),
        }
    }
}

pub struct ShipDef {
    pub id: &'static str,
    pub name: &'static str,
    pub up: &'static str,
    pub down: &'static str,
    pub goal: Goal,
    pub perks: [Perk; 5],
    pub variants: [VariantDef; 4],
}

impl ShipDef {
    pub fn base(&self) -> &'static ArchetypeDef {
        get_archetype(self.id)
    }
    /// Index of `variant_id`; the plain hull when unknown.
    pub fn variant_index(&self, variant_id: &str) -> usize {
        self.variants.iter().position(|v| v.id == variant_id).unwrap_or(0)
    }
}

pub const STANDARD: &str = "standard";

const fn standard(up: &'static str, down: &'static str) -> VariantDef {
    VariantDef {
        id: STANDARD,
        name: "Standard",
        look: "classic",
        up,
        down,
        rule: Rule::None,
        damage: 1.0,
        extra: None,
        tweak: |_| {},
    }
}

macro_rules! variant {
    ($id:literal, $name:literal, $look:literal, $up:literal, $down:literal, $rule:ident, $damage:literal, $extra:expr, $tweak:expr) => {
        VariantDef {
            id: $id,
            name: $name,
            look: $look,
            up: $up,
            down: $down,
            rule: Rule::$rule,
            damage: $damage,
            extra: $extra,
            tweak: $tweak,
        }
    };
}

use Perk::{Crit, Damage, Hull, Shield, Speed};

pub static SHIPS: [ShipDef; 6] = [
    ShipDef {
        id: "vanguard",
        name: "Vanguard",
        up: "Balanced in every way",
        down: "No speciality",
        goal: Goal::Free,
        perks: [Hull, Damage, Shield, Damage, Hull],
        variants: [
            standard("Balanced in every way", "No speciality"),
            variant!("ember", "Ember", "ember", "Kills leave fire", "-10% speed", Fire, 1.0, None,
                |a| a.speed_mult *= 0.90),
            variant!("verdant", "Verdant", "verdant", "Every 12th kill repairs 4 hull", "-10% damage",
                Repair, 0.90, None, |_| {}),
            variant!("crimson", "Crimson", "crimson", "Up to +35% damage as hull drops", "-15% max hull",
                Fury, 1.0, None, |a| a.max_hp_mult *= 0.85),
        ],
    },
    ShipDef {
        id: "interceptor",
        name: "Interceptor",
        up: "Fast, with 2 dashes",
        down: "-15% max hull",
        goal: Goal::Free,
        perks: [Speed, Damage, Hull, Damage, Speed],
        variants: [
            standard("Fast, with 2 dashes", "-15% max hull"),
            variant!("ghost", "Ghost", "ghost", "3 short dashes", "No shields", NoShield, 1.0, None,
                |a| {
                    a.extra_dash_charges += 1;
                    a.starting_shield = 0;
                }),
            variant!("neon_surge", "Neon Surge", "neon_surge", "Dashing cuts enemies in your path",
                "-10% damage", DashCut, 0.90, None, |_| {}),
            variant!("frost", "Frost", "frost", "Shots chill enemies", "-15% fire rate", None, 1.0,
                Some("cryo_rounds"), |a| a.fire_rate_mult *= 1.15),
        ],
    },
    ShipDef {
        id: "lancer",
        name: "Rail-Lancer",
        up: "Piercing shots, high crit",
        down: "-10% max hull",
        goal: Goal::Wave(6),
        perks: [Damage, Crit, Hull, Crit, Damage],
        variants: [
            standard("Piercing shots, high crit", "-10% max hull"),
            variant!("void", "Void", "void", "Piercing shots pull enemies together", "-30% shot speed",
                Pull, 1.0, None, |a| a.projectile_speed_mult *= 0.70),
            variant!("solar", "Solar", "solar", "+35% damage while still", "-10% damage while moving",
                Anchor, 1.0, None, |_| {}),
            variant!("storm", "Storm", "storm", "Shots bounce off walls twice", "No pierce", Bounce, 1.0,
                None, |a| a.base_pierce = 0),
        ],
    },
    ShipDef {
        id: "bulwark",
        name: "Bulwark",
        up: "Extra hull, shield and a blade",
        down: "-8% speed",
        goal: Goal::Kills(200),
        perks: [Hull, Shield, Damage, Hull, Shield],
        variants: [
            standard("Extra hull, shield and a blade", "-8% speed"),
            variant!("obsidian", "Obsidian", "obsidian", "Rams hit 3x and restore 6 shield",
                "Gun never crits", Ram, 1.0, None, |a| a.ram_damage_mult *= 3.0),
            variant!("frost", "Frost", "frost", "Shield regrows to 40 after 4s unhurt", "-15% damage",
                Recharge, 0.85, None, |_| {}),
            variant!("crimson", "Crimson", "crimson", "Getting hit blasts nearby enemies", "-12% speed",
                Thorns, 1.0, None, |a| a.speed_mult *= 0.88),
        ],
    },
    ShipDef {
        id: "tactician",
        name: "Tactician",
        up: "Fast levels, has a Wingman",
        down: "-10% max hull",
        goal: Goal::Bosses(3),
        perks: [Shield, Damage, Hull, Damage, Shield],
        variants: [
            standard("Fast levels, has a Wingman", "-10% max hull"),
            variant!("neon", "Neon", "neon", "Stronger Wingman, fires faster", "-15% damage", None, 0.85,
                Some("mini_drone"), |_| {}),
            variant!("solar", "Solar", "solar", "Start with 1 Ultra, +30% Ultra charge", "-15% XP",
                Charged, 1.0, None, |a| {
                    a.ultra_charge_mult *= 1.30;
                    a.xp_mult *= 0.85;
                }),
            variant!("storm", "Storm", "storm", "Every 8th kill calls lightning", "-10% fire rate",
                Strike, 1.0, None, |a| a.fire_rate_mult *= 1.10),
        ],
    },
    ShipDef {
        id: "prospector",
        name: "Prospector",
        up: "+30% scrap, +35% drops",
        down: "-10% damage",
        goal: Goal::Runs(4),
        perks: [Hull, Speed, Damage, Shield, Damage],
        variants: [
            standard("+30% scrap, +35% drops", "-10% damage"),
            variant!("solar", "Solar", "solar", "Elites and bosses drop extra pickups", "-15% max hull",
                Jackpot, 1.0, None, |a| a.max_hp_mult *= 0.85),
            variant!("void", "Void", "void", "Pickups fly to you from far away", "-12% speed", Magnet,
                1.0, None, |a| a.speed_mult *= 0.88),
            variant!("verdant", "Verdant", "verdant", "Every pickup gives 8 shield", "-10% fire rate",
                PickupShield, 1.0, None, |a| a.fire_rate_mult *= 1.10),
        ],
    },
];

pub fn ship(id: &str) -> &'static ShipDef {
    SHIPS.iter().find(|s| s.id == id).unwrap_or(&SHIPS[0])
}

pub fn ship_of(state: &SimState) -> &'static ShipDef {
    ship(&state.ship_id)
}

pub fn variant_of(state: &SimState) -> &'static VariantDef {
    let ship = ship_of(state);
    &ship.variants[ship.variant_index(&state.variant_id)]
}

/// Hull stats of a ship with a variant applied.
pub fn stats(ship: &ShipDef, variant: usize) -> ArchetypeDef {
    let mut a = *ship.base();
    (ship.variants[variant.min(3)].tweak)(&mut a);
    a
}

pub fn level_for_xp(xp: i32) -> u8 {
    MASTERY_XP.iter().filter(|need| xp >= **need).count().max(1) as u8
}

/// Mastery XP for a finished run. Leaving without a kill earns nothing.
pub fn xp_for_run(wave: i32, kills: i32, bosses: i32, won: bool) -> i32 {
    if kills <= 0 {
        return 0;
    }
    wave.max(1) * XP_PER_WAVE + bosses * XP_PER_BOSS + if won { XP_WIN } else { 0 }
}

/// Perks owned at `level`.
pub fn perks(ship: &ShipDef, level: u8) -> impl Iterator<Item = Perk> + '_ {
    ship.perks
        .iter()
        .zip(PERK_LEVEL)
        .filter(move |(_, need)| level >= *need)
        .map(|(p, _)| *p)
}

/// What reaching `level` gives, in a few words.
pub fn reward_text(ship: &ShipDef, level: u8) -> String {
    if let Some(i) = PERK_LEVEL.iter().position(|l| *l == level) {
        return ship.perks[i].text().to_string();
    }
    match VARIANT_LEVEL.iter().position(|l| *l == level) {
        Some(i) if i > 0 => format!("{} variant", ship.variants[i].name),
        _ => "Gold trim".to_string(),
    }
}

/// Start-of-run changes that are not hull stats: variant extras and mastery perks.
pub(crate) fn apply_start(state: &mut SimState) {
    let (ship, variant) = (ship_of(state), variant_of(state));
    if let Some(key) = variant.extra {
        state.mutations.add_stack(key);
    }
    if variant.rule == Rule::Charged {
        state.player.ultra_charges = 1;
    }
    for perk in perks(ship, state.mastery) {
        let p = &mut state.player;
        match perk {
            Perk::Hull => {
                let more = (p.max_hp as f32 * 0.02).round() as i32;
                p.max_hp += more;
                p.hp += more;
            }
            Perk::Speed => p.speed *= 1.015,
            Perk::Shield => p.shield = (p.shield + 5).min(crate::sim::config::SHIELD_MAX),
            Perk::Crit => p.crit_chance_bonus += 0.01,
            Perk::Damage => {} // see `damage_mult`
        }
    }
    if variant.rule == Rule::NoShield {
        state.player.shield = 0;
    }
}

fn rule(state: &SimState) -> Rule {
    variant_of(state).rule
}

/// The ship's share of the damage multiplier: variant, mastery and hangar.
pub fn damage_mult(state: &SimState) -> f32 {
    let variant = variant_of(state);
    let mastery = 1.0
        + 0.02
            * perks(ship_of(state), state.mastery)
                .filter(|p| *p == Perk::Damage)
                .count() as f32;
    let situational = match variant.rule {
        Rule::Fury => {
            let missing = 1.0 - state.player.hp as f32 / state.player.max_hp.max(1) as f32;
            1.0 + FURY_MAX * missing.clamp(0.0, 1.0)
        }
        Rule::Anchor if state.player.move_vel.length() < ANCHOR_STILL_SPEED => ANCHOR_STILL_BONUS,
        Rule::Anchor => ANCHOR_MOVING,
        _ => 1.0,
    };
    variant.damage * mastery * situational * state.meta.damage_mult()
}

/// Scrap earned is multiplied by this.
pub fn scrap_mult(state: &SimState) -> f32 {
    if state.ship_id == "prospector" {
        PROSPECTOR_SCRAP
    } else {
        1.0
    }
}

/// Power-up and rare-find chance is multiplied by this.
pub fn luck_mult(state: &SimState) -> f32 {
    let ship = if state.ship_id == "prospector" { PROSPECTOR_LUCK } else { 1.0 };
    ship * state.meta.luck_mult()
}

pub fn leaves_fire(state: &SimState) -> bool {
    rule(state) == Rule::Fire
}

pub fn never_crits(state: &SimState) -> bool {
    rule(state) == Rule::Ram
}

pub fn extra_bounces(state: &SimState) -> i32 {
    if rule(state) == Rule::Bounce {
        BOUNCES
    } else {
        0
    }
}

pub fn magnet_reach(state: &SimState) -> f32 {
    if rule(state) == Rule::Magnet {
        MAGNET_REACH
    } else {
        1.0
    }
}

/// Damages every living enemy that `hit` selects, by an effect of `family` worth `seconds` of the gun.
fn blast(
    state: &mut SimState,
    family: Tag,
    seconds: f32,
    source: &'static str,
    hit: impl Fn(Vec2, f32) -> bool,
    events: &mut Vec<SimEvent>,
) {
    let amount = state.effect_damage(family, seconds);
    let ids: Vec<u64> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && hit(e.pos, e.radius))
        .map(|e| e.id)
        .collect();
    for id in ids {
        if let Some(i) = state.enemies.iter().position(|e| e.id == id) {
            damage_enemy_idx(state, i, amount, false, source, events);
            if state.enemies.get(i).is_some_and(|e| e.id == id && e.hp <= 0) {
                kill_enemy_by_id(state, id, true, false, events);
            }
        }
    }
}

pub(crate) fn on_dash(state: &mut SimState, events: &mut Vec<SimEvent>) {
    match rule(state) {
        Rule::NoShield => state.player.dash_timer *= 0.6,
        Rule::DashCut => {
            let from = state.player.pos;
            let dir = state.player.dash_direction;
            blast(
                state,
                Tag::Swift,
                DASH_CUT_SECONDS,
                "dash cut",
                |p, r| {
                    let along = (p - from).dot(dir).clamp(0.0, DASH_CUT_LENGTH);
                    (p - (from + dir * along)).length() <= r + DASH_CUT_WIDTH
                },
                events,
            );
            events.push(SimEvent::TetherBeam {
                from,
                to: from + dir * DASH_CUT_LENGTH,
                color: state.run_skin.palette.trail,
            });
        }
        _ => {}
    }
}

/// Called for every enemy the player destroys.
pub(crate) fn on_kill(
    state: &mut SimState,
    pos: Vec2,
    big: bool,
    events: &mut Vec<SimEvent>,
) {
    state.ship_kills = state.ship_kills.wrapping_add(1);
    match rule(state) {
        Rule::Fire => {
            for offset in [-1.0_f32, 0.0, 1.0] {
                state.afterburn.next_drop_at = 0.0;
                state
                    .afterburn
                    .maybe_drop(pos + Vec2::new(offset * FIRE_SEGMENT_SPACING, 0.0), state.time);
            }
        }
        Rule::Repair if state.ship_kills % REPAIR_EVERY == 0 => {
            let gain = REPAIR_HULL.min(state.player.max_hp - state.player.hp);
            if gain > 0 {
                state.player.hp += gain;
                events.push(SimEvent::Popup {
                    pos: state.player.pos,
                    text: format!("+{gain} HULL"),
                    color: [125, 240, 165],
                    big: false,
                });
            }
        }
        Rule::Strike if state.ship_kills % STRIKE_EVERY == 0 => {
            let target = state
                .enemies
                .iter()
                .filter(|e| !e.is_dead && e.hp > 0)
                .min_by(|a, b| {
                    (a.pos - pos).length_squared().total_cmp(&(b.pos - pos).length_squared())
                })
                .map(|e| e.id);
            if let Some(id) = target {
                let Some(i) = state.enemies.iter().position(|e| e.id == id) else {
                    return;
                };
                let at = state.enemies[i].pos;
                events.push(SimEvent::TetherBeam {
                    from: at + Vec2::new(0.0, -220.0),
                    to: at,
                    color: state.run_skin.palette.accent,
                });
                let amount = state.effect_damage(Tag::Storm, STRIKE_SECONDS);
                damage_enemy_idx(state, i, amount, false, "storm strike", events);
                if state.enemies.get(i).is_some_and(|e| e.id == id && e.hp <= 0) {
                    kill_enemy_by_id(state, id, true, false, events);
                }
            }
        }
        Rule::Jackpot if big => {
            for (kind, dx) in [("heal", -26.0_f32), ("shield", 26.0)] {
                let at = clamp_entity_to_map(
                    pos + Vec2::new(dx, 0.0),
                    state.room_radius,
                    16.0,
                    &state.map_type,
                );
                state.powerups.push(PowerUp::new(at, kind, None));
            }
        }
        _ => {}
    }
}

/// A shot that pierces on through `target` drags its neighbours in behind it.
pub(crate) fn on_pierce(state: &mut SimState, target: u64, at: Vec2) {
    if rule(state) != Rule::Pull {
        return;
    }
    let (radius, map) = (state.room_radius, state.map_type.clone());
    for e in &mut state.enemies {
        if e.id == target || e.is_dead || e.is_boss() {
            continue;
        }
        let away = e.pos - at;
        let d = away.length();
        if d > 1.0 && d <= PULL_RADIUS {
            let next = e.pos - away * (PULL_STEP.min(d * 0.7) / d);
            e.pos = clamp_entity_to_map(next, radius, e.radius + 6.0, &map);
        }
    }
}

pub(crate) fn on_ram(state: &mut SimState) {
    if rule(state) == Rule::Ram {
        state.player.shield = (state.player.shield + RAM_SHIELD).min(crate::sim::config::SHIELD_MAX);
    }
}

pub(crate) fn on_pickup(state: &mut SimState) {
    if rule(state) == Rule::PickupShield {
        state.player.shield =
            (state.player.shield + PICKUP_SHIELD).min(crate::sim::config::SHIELD_MAX);
    }
}

/// Runs once at the end of every step.
pub(crate) fn tick(state: &mut SimState, dt: f32, events: &mut Vec<SimEvent>) {
    match rule(state) {
        Rule::NoShield => state.player.shield = 0,
        Rule::Recharge => {
            if state.time - state.player.last_hurt >= RECHARGE_DELAY
                && state.player.shield < RECHARGE_CAP
            {
                state.ship_carry += RECHARGE_PER_SECOND * dt;
                let whole = state.ship_carry as i32;
                state.ship_carry -= whole as f32;
                state.player.shield = (state.player.shield + whole).min(RECHARGE_CAP);
            }
        }
        // `last_hurt` is this step's time only when a hit landed during it.
        Rule::Thorns if state.player.last_hurt == state.time && state.time > 0.0 => {
            let at = state.player.pos;
            events.push(SimEvent::Shockwave {
                pos: at,
                color: state.run_skin.palette.glow,
                max_radius: THORNS_RADIUS,
                ttl: 0.3,
            });
            blast(
                state,
                Tag::Hull,
                THORNS_SECONDS,
                "thorns",
                |p, r| (p - at).length() <= THORNS_RADIUS + r,
                events,
            );
        }
        _ => {}
    }
}
