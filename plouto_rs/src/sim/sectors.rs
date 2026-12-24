//! Sectors: the route through a run.
//!
//! A sector is the waves up to and including a boss. After each boss the player picks the next one
//! from three offers; sometimes a break inside a sector holds a short event instead. Each sector
//! type in `SECTORS` has an arena shape, a colour mood, one rule and one reward.
//!
//! The rule becomes `SectorRules` on `SimState`, read at a few points in `step`. Offers and event
//! timing come from their own seeded stream, so a daily run offers everyone the same route.

use crate::sim::config::{ELITE_HP_MULT, MAP_CIRCLE, MAP_CROSS, MAP_DIAMOND, MAP_DONUT};
use crate::sim::drone::DroneState;
use crate::sim::enemy::{assign_run_keys, Enemy};
use crate::sim::intermission as stop;
use crate::sim::level::{enemy_stats, ENEMY_CLASSES};
use crate::sim::math::{random_spawn_map_edge, Vec2};
use crate::sim::mutations::{max_stacks, Rarity};
use crate::sim::mutators::RunRules;
use crate::sim::perception::PerceptionMemory;
use crate::sim::powerup::PowerUp;
use crate::sim::rng::SimRng;
use crate::sim::rpg::{apply_perm_reward, relic_rewards};
use crate::sim::squads::SquadState;
use crate::sim::state::{SimEvent, SimState};

// --- Tuning -----------------------------------------------------------------------------------
const EVENT_CHANCE: f32 = 0.35;
/// From this sector (counting from 0) one offer may hide its rule.
const HIDDEN_FROM: u32 = 3;
const HIDDEN_CHANCE: f32 = 0.3;
const FAVOR_SHARE: f32 = 0.6;
const ELITE_COURT_MULT: f32 = 2.0;
const FAST_SPEED: f32 = 1.18;
const FAST_HULL: f32 = 0.75;
const FEW_COUNT: f32 = 0.7;
const FEW_HULL: f32 = 1.4;
const HEAL_CUT: f32 = 0.5;
const PRESS_TEMPO: f32 = 2.0;
pub const HUNTER_AFTER_S: f32 = 40.0;
const HUNTER_HULL: f32 = 3.0;
const CHAMPION_HULL: f32 = 2.0;
const ARCHIVE_HULL: f32 = 1.25;
const ACID_RADIUS: f32 = 34.0;
const ACID_DAMAGE: i32 = 6;
const ACID_ARM_S: f32 = 0.7;
const ACID_LIFE_S: f32 = 2.8;
const DRONE_WAVES: u8 = 3;
/// Seconds the warp into a new sector lasts.
pub const WARP_S: f32 = 1.1;
// ----------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    None,
    Favor(&'static str),
    Elites,
    Meteors,
    Flares,
    Fast,
    Dark,
    Acid,
    DryDock,
    WarFront,
    Few,
    Hunted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reward {
    None,
    Scrap,
    Reroll,
    Luck,
    Repair,
    Drops,
    Pick,
    Stardust,
    Epic,
    Relic,
}

impl Reward {
    /// How generous it is. Matches the threat of the sector that pays it.
    pub fn value(self) -> u8 {
        match self {
            Reward::None => 0,
            Reward::Scrap | Reward::Reroll | Reward::Luck | Reward::Repair | Reward::Drops => 1,
            Reward::Pick | Reward::Stardust => 2,
            Reward::Epic | Reward::Relic => 3,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Reward::None => "",
            Reward::Scrap => "+40 scrap after the boss",
            Reward::Reroll => "Free shop reroll after the boss",
            Reward::Luck => "Better shop luck after the boss",
            Reward::Repair => "Repair 25% after the boss",
            Reward::Drops => "A power-up drops every wave",
            Reward::Pick => "Extra upgrade pick after the boss",
            Reward::Stardust => "Double Stardust for this sector",
            Reward::Epic => "An Epic card after the boss",
            Reward::Relic => "A relic after the boss",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SectorDef {
    pub name: &'static str,
    pub shape: &'static str,
    /// Light colour of the floor.
    pub accent: [u8; 3],
    /// Nebula colour of the sky.
    pub sky: [u8; 3],
    pub rule: Rule,
    pub rule_text: &'static str,
    pub reward: Reward,
    pub threat: u8,
}

macro_rules! sector {
    ($name:expr, $shape:expr, $accent:expr, $sky:expr, $rule:expr, $text:expr, $reward:expr, $threat:expr) => {
        SectorDef {
            name: $name,
            shape: $shape,
            accent: $accent,
            sky: $sky,
            rule: $rule,
            rule_text: $text,
            reward: $reward,
            threat: $threat,
        }
    };
}

/// Index 0 is the first sector of every run: the arena from Settings, with nothing added.
pub const SECTORS: &[SectorDef] = &[
    sector!("Home Space", MAP_CIRCLE, [84, 176, 255], [120, 84, 230], Rule::None, "No special rule", Reward::None, 0),
    sector!("Swarm Nest", MAP_DONUT, [150, 232, 96], [70, 160, 90], Rule::Favor("swarmers"), "Many more swarms", Reward::Repair, 1),
    sector!("Gun Range", MAP_CROSS, [255, 164, 72], [190, 100, 60], Rule::Favor("gunline"), "Many more gunners", Reward::Reroll, 1),
    sector!("Blast Yard", MAP_DIAMOND, [255, 118, 82], [170, 60, 50], Rule::Favor("explosive"), "Many more bombers", Reward::Scrap, 1),
    sector!("Bulwark", MAP_CIRCLE, [150, 185, 215], [80, 110, 150], Rule::Few, "Fewer, much tougher enemies", Reward::Luck, 1),
    sector!("Redline", MAP_CROSS, [255, 84, 104], [190, 40, 80], Rule::Fast, "Enemies are fast but frail", Reward::Drops, 1),
    sector!("Black Reach", MAP_CIRCLE, [142, 112, 255], [50, 36, 110], Rule::Dark, "Darkness hides the edge", Reward::Stardust, 2),
    sector!("Sniper Deck", MAP_CROSS, [128, 214, 255], [60, 120, 190], Rule::Favor("marksmen"), "Many more snipers", Reward::Pick, 2),
    sector!("Iron Works", MAP_DIAMOND, [224, 146, 94], [130, 80, 50], Rule::Favor("bruisers"), "Many more tanks", Reward::Pick, 2),
    sector!("Wing Roost", MAP_DONUT, [84, 228, 200], [40, 140, 140], Rule::Favor("pressure"), "Many more flankers", Reward::Stardust, 2),
    sector!("Acid Marsh", MAP_DONUT, [186, 240, 64], [100, 140, 30], Rule::Acid, "Fallen enemies leave acid", Reward::Stardust, 2),
    sector!("Dry Dock", MAP_DIAMOND, [234, 208, 146], [140, 116, 80], Rule::DryDock, "All repairs are halved", Reward::Pick, 2),
    sector!("Meteor Belt", MAP_CIRCLE, [255, 190, 80], [150, 90, 40], Rule::Meteors, "Meteor shower every wave", Reward::Relic, 3),
    sector!("Sun Forge", MAP_DONUT, [255, 214, 92], [200, 130, 40], Rule::Flares, "Solar flare every wave", Reward::Epic, 3),
    sector!("Elite Court", MAP_DIAMOND, [255, 110, 214], [150, 50, 140], Rule::Elites, "Twice the elites, double XP and score", Reward::Relic, 3),
    sector!("War Front", MAP_CROSS, [255, 96, 72], [160, 36, 36], Rule::WarFront, "Squads attack twice as often", Reward::Epic, 3),
    sector!("Hunting Ground", MAP_DONUT, [255, 140, 165], [130, 40, 70], Rule::Hunted, "A hunter joins waves over 40 s", Reward::Relic, 3),
];

/// The numbers a sector's rule changes. Everything neutral in the first sector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectorRules {
    pub favor: Option<&'static str>,
    pub elite_mult: f32,
    pub elites_pay_double: bool,
    pub count_mult: f32,
    pub speed_mult: f32,
    pub hull_mult: f32,
    /// Arena event forced on every wave: 0 meteors, 1 solar flare.
    pub forced_event: Option<usize>,
    pub darkness: bool,
    pub acid: bool,
    pub heal_mult: f32,
    pub tempo: f32,
    pub hunter: bool,
}

impl SectorRules {
    pub fn of(rule: Rule) -> Self {
        let mut r = Self {
            favor: None,
            elite_mult: 1.0,
            elites_pay_double: false,
            count_mult: 1.0,
            speed_mult: 1.0,
            hull_mult: 1.0,
            forced_event: None,
            darkness: false,
            acid: false,
            heal_mult: 1.0,
            tempo: 1.0,
            hunter: false,
        };
        match rule {
            Rule::None => {}
            Rule::Favor(class) => r.favor = Some(class),
            Rule::Elites => {
                r.elite_mult = ELITE_COURT_MULT;
                r.elites_pay_double = true;
            }
            Rule::Meteors => r.forced_event = Some(0),
            Rule::Flares => r.forced_event = Some(1),
            Rule::Fast => {
                r.speed_mult = FAST_SPEED;
                r.hull_mult = FAST_HULL;
            }
            Rule::Dark => r.darkness = true,
            Rule::Acid => r.acid = true,
            Rule::DryDock => r.heal_mult = HEAL_CUT,
            Rule::WarFront => r.tempo = PRESS_TEMPO,
            Rule::Few => {
                r.count_mult = FEW_COUNT;
                r.hull_mult = FEW_HULL;
            }
            Rule::Hunted => r.hunter = true,
        }
        r
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub kind: u8,
    /// A "?" sector: the rule shows only on arrival, and a relic is added to the reward.
    pub hidden: bool,
}

#[derive(Debug, Clone)]
pub struct SectorState {
    /// Sectors finished before this one.
    pub number: u32,
    pub kind: u8,
    pub hidden: bool,
    /// Sector types already finished, oldest first.
    pub done: Vec<u8>,
    pub offers: Vec<Offer>,
    pub event: Option<u8>,
    /// An event follows this many cleared waves of the sector (0: none).
    pub event_after: u8,
    pub waves_done: u8,
    /// What the last finished sector paid.
    pub paid: String,
    pub rules: SectorRules,
    /// Sim time the sector was entered, for the warp.
    pub entered_at: f32,
    wave_started: f32,
    hunter_called: bool,
    pub champion: Option<u64>,
    pub bounty: bool,
    pub tough_next: bool,
    pub drone_waves: u8,
    pub epic_due: bool,
    kills_at_start: i32,
}

impl SectorState {
    pub fn new(seed: u64) -> Self {
        Self {
            number: 0,
            kind: 0,
            hidden: false,
            done: Vec::new(),
            offers: Vec::new(),
            event: None,
            event_after: roll_event_break(seed, 0),
            waves_done: 0,
            paid: String::new(),
            rules: SectorRules::of(Rule::None),
            entered_at: -100.0,
            wave_started: 0.0,
            hunter_called: false,
            champion: None,
            bounty: false,
            tough_next: false,
            drone_waves: 0,
            epic_due: false,
            kills_at_start: 0,
        }
    }

    pub fn def(&self) -> &'static SectorDef {
        def(self.kind)
    }
}

pub fn def(kind: u8) -> &'static SectorDef {
    &SECTORS[(kind as usize).min(SECTORS.len() - 1)]
}

/// A stream of its own, so offers depend on the seed and the route only.
fn stream(seed: u64, number: u32, salt: u64) -> SimRng {
    SimRng::new(seed ^ salt ^ u64::from(number + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn roll_event_break(seed: u64, number: u32) -> u8 {
    let mut rng = stream(seed, number, 0x0E7E);
    if rng.f32() < EVENT_CHANCE {
        2 + rng.index(2) as u8
    } else {
        0
    }
}

/// Three sectors for sector `number`: all different, at least two shapes, at least one of threat 1,
/// none of the last two finished.
pub fn roll_offers(seed: u64, number: u32, done: &[u8], boss_every: i32) -> Vec<Offer> {
    let mut rng = stream(seed, number, 0x5EC7);
    // The last wave of the coming sector decides which enemy classes exist there.
    let last_wave = (number as i32 + 1) * boss_every.max(1) - 1;
    let recent = &done[done.len().saturating_sub(2)..];
    let pool: Vec<u8> = (1..SECTORS.len() as u8)
        .filter(|k| !recent.contains(k))
        .filter(|&k| match def(k).rule {
            Rule::Favor(class) => ENEMY_CLASSES
                .iter()
                .any(|c| c.key == class && c.unlock_wave <= last_wave),
            _ => true,
        })
        .collect();
    let mut offers: Vec<Offer> = Vec::new();
    for _ in 0..64 {
        let mut pick = pool.clone();
        rng.shuffle(&mut pick);
        pick.truncate(3);
        let easy = pick.iter().any(|&k| def(k).threat == 1);
        let shapes = pick.iter().any(|&k| def(k).shape != def(pick[0]).shape);
        offers = pick.into_iter().map(|kind| Offer { kind, hidden: false }).collect();
        if easy && shapes {
            break;
        }
    }
    if number >= HIDDEN_FROM && rng.f32() < HIDDEN_CHANCE {
        // Never hide the only easy one.
        let easy = offers.iter().filter(|o| def(o.kind).threat == 1).count();
        let picks: Vec<usize> = (0..offers.len())
            .filter(|&i| easy > 1 || def(offers[i].kind).threat > 1)
            .collect();
        if !picks.is_empty() {
            offers[picks[rng.index(picks.len())]].hidden = true;
        }
    }
    offers
}

/// The run rules a wave is spawned with.
pub fn spawn_rules(state: &SimState) -> RunRules {
    let mut rules = state.rules;
    let s = &state.sector.rules;
    rules.favor_class = s.favor;
    rules.favor_share = FAVOR_SHARE;
    rules.elite_chance_mult *= s.elite_mult;
    rules.spawn_size_mult *= s.count_mult;
    rules
}

/// The enemy limit of a wave, lowered where the rule asks for fewer.
pub fn enemy_cap(state: &SimState, cap: usize) -> usize {
    ((cap as f32 * state.sector.rules.count_mult).round() as usize).max(1)
}

/// Applies the sector's rule to a freshly spawned enemy. Bosses keep their own numbers.
pub fn shape_enemy(state: &SimState, e: &mut Enemy) {
    if e.is_boss() {
        return;
    }
    let mut hull = state.sector.rules.hull_mult;
    if state.sector.tough_next {
        hull *= ARCHIVE_HULL;
    }
    scale_hull(e, hull);
    e.speed *= state.sector.rules.speed_mult;
}

fn scale_hull(e: &mut Enemy, mult: f32) {
    if mult == 1.0 {
        return;
    }
    let apply = |v: i32| ((v as f32 * mult).round() as i32).max(i32::from(v > 0));
    e.hp = apply(e.hp);
    e.max_hp = apply(e.max_hp);
    e.shield = apply(e.shield);
    e.ai.shield_max = apply(e.ai.shield_max);
}

/// A lone elite that arrives at the far side of the arena.
fn special_enemy(state: &mut SimState, behavior: &str, affix: &str, hull: f32) -> Enemy {
    let (hp, speed, attack_mult) = enemy_stats(behavior, state.wave, &state.difficulty);
    let mut pos = Vec2::ZERO;
    let mut far = -1.0;
    for _ in 0..8 {
        let p = random_spawn_map_edge(
            Vec2::ZERO,
            state.room_radius * 0.94,
            &state.map_type,
            &mut state.rng,
        );
        let d = (p - state.player.pos).length();
        if d > far {
            (pos, far) = (p, d);
        }
    }
    let hp = (hp as f32 * ELITE_HP_MULT) as i32;
    let id = state.alloc_id();
    let mut e = Enemy::new(id, pos, hp, speed * state.rules.enemy_speed_mult, behavior);
    e.is_elite = true;
    e.elite_affix = affix.to_string();
    if affix == "shielded" {
        e.shield = hp / 4;
        e.ai.shield_max = e.shield;
    }
    e.attack_cd = 1.2;
    e.ai.attack_mult = attack_mult;
    scale_hull(&mut e, hull);
    crate::sim::victory::harden(&mut e, crate::sim::victory::current_mult(state));
    assign_run_keys(&mut e, &mut state.enemy_spawn_count);
    e
}

/// Called once the wave's enemies are in.
pub fn on_wave_start(state: &mut SimState, events: &mut Vec<SimEvent>) {
    state.sector.wave_started = state.time;
    state.sector.hunter_called = false;
    state.sector.tough_next = false;
    if state.sector.drone_waves > 0 {
        state.player.drone_until = state.player.drone_until.max(state.time + 600.0);
    }
    if std::mem::take(&mut state.sector.bounty) {
        let champion = special_enemy(state, "tank", "shielded", CHAMPION_HULL);
        state.sector.champion = Some(champion.id);
        events.push(banner("BOUNTY TARGET", "Kill the champion for its chest", [255, 212, 95]));
        state.enemies.push(champion);
    }
    if state.sector.def().reward == Reward::Drops && state.rules.pickups_enabled {
        let kind = ["heal", "shield", "damage", "firerate"][state.rng.index(4)];
        let pos = random_spawn_map_edge(
            Vec2::ZERO,
            state.room_radius * 0.6,
            &state.map_type,
            &mut state.rng,
        );
        let pos = crate::sim::math::clamp_entity_to_map(pos, state.room_radius, 18.0, &state.map_type);
        state.powerups.push(PowerUp::new(pos, kind, None));
    }
}

/// Runs near the end of every step. `before` is the hull and max hull the step began with.
pub fn on_step(state: &mut SimState, before: (i32, i32), events: &mut Vec<SimEvent>) {
    let heal_mult = state.sector.rules.heal_mult;
    if heal_mult < 1.0 && state.player.hp > 0 {
        // New maximum hull from levels is not a repair.
        let gained = (state.player.hp - before.0) - (state.player.max_hp - before.1).max(0);
        let lost = (gained as f32 * (1.0 - heal_mult)).floor() as i32;
        if lost > 0 {
            state.player.hp -= lost;
            events.push(SimEvent::Popup {
                pos: state.player.pos + Vec2::new(0.0, 22.0),
                text: format!("DRY DOCK -{lost}"),
                color: [234, 208, 146],
                big: false,
            });
        }
    }
    if state.sector.rules.hunter
        && state.wave_active
        && !state.sector.hunter_called
        && state.time - state.sector.wave_started >= HUNTER_AFTER_S
        && !state.enemies.iter().any(|e| e.is_boss())
    {
        state.sector.hunter_called = true;
        let hunter = special_enemy(state, "charger", "swift", HUNTER_HULL);
        events.push(banner("HUNTED", "A hunter has found you", [255, 120, 140]));
        events.push(SimEvent::AudioCue("event_warn"));
        state.enemies.push(hunter);
    }
}

/// Extra effects of an enemy's death.
pub fn on_kill(state: &mut SimState, id: u64, pos: Vec2, boss: bool, events: &mut Vec<SimEvent>) {
    if state.sector.champion == Some(id) {
        state.sector.champion = None;
        for (i, kind) in ["heal", "datacore", "apex"].into_iter().enumerate() {
            let at = pos + Vec2::new(i as f32 * 34.0 - 34.0, 0.0);
            let at = crate::sim::math::clamp_entity_to_map(at, state.room_radius, 18.0, &state.map_type);
            state.powerups.push(PowerUp::new(at, kind, None));
        }
        stop::add_scrap(state, 30);
        events.push(SimEvent::Popup {
            pos,
            text: "CHAMPION CHEST".to_string(),
            color: [255, 212, 95],
            big: true,
        });
    }
    if state.sector.rules.acid && !boss {
        state.traps.push(
            crate::sim::hazards::Trap::new(pos, ACID_RADIUS, ACID_DAMAGE, ACID_LIFE_S, ACID_ARM_S, "acid_pool")
                .with_source("sector"),
        );
    }
}

/// Makes the best card of a fresh draft Epic when a sector promised one.
pub fn bless_draft(state: &mut SimState) {
    if !state.sector.epic_due {
        return;
    }
    let Some(offer) = state.pending_mutation_offer.as_mut() else {
        return;
    };
    let room = |key: &str| max_stacks(key).saturating_sub(state.mutations.stacks_of(key));
    let best = (0..offer.options.len()).max_by_key(|&i| (room(offer.options[i].key), 3 - i.min(3)));
    if let Some(i) = best {
        if let Some(r) = offer.rarities.get_mut(i) {
            *r = Rarity::Epic.capped(room(offer.options[i].key));
            state.sector.epic_due = false;
        }
    }
}

fn banner(title: &str, subtitle: &str, color: [u8; 3]) -> SimEvent {
    SimEvent::Banner {
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        color,
        duration: 2.6,
    }
}

fn free_relics(state: &SimState) -> Vec<&'static crate::sim::rpg::PermRewardDef> {
    relic_rewards()
        .filter(|r| !state.run_permanent_rewards.iter().any(|k| k == r.key))
        .filter(|r| {
            state.rules.pickups_enabled
                || !matches!(r.key, "relic_graviton" | "relic_salvage_mesh")
        })
        .collect()
}

/// Gives a relic the run does not own yet and returns its name.
fn grant_relic(state: &mut SimState) -> Option<&'static str> {
    let pool = free_relics(state);
    if pool.is_empty() {
        return None;
    }
    let pick = pool[state.rng.index(pool.len())];
    apply_perm_reward(
        &mut state.player,
        &mut state.run_permanent_rewards,
        pick.key,
        &mut state.dash_cd_mult,
    );
    Some(pick.title)
}

fn max_hull(state: &mut SimState, delta: i32) {
    state.player.max_hp = (state.player.max_hp + delta).max(1);
    state.player.hp = (state.player.hp + delta.max(0)).min(state.player.max_hp);
}

/// Hull a repair of `share` of the hull gives here, after the sector's rule.
pub fn repair_amount(state: &SimState, share: f32) -> i32 {
    (state.player.max_hp as f32 * share * state.sector.rules.heal_mult).round() as i32
}

fn repair(state: &mut SimState, share: f32) -> i32 {
    let want = repair_amount(state, share);
    let got = (state.player.max_hp - state.player.hp).clamp(0, want);
    state.player.hp += got;
    got
}

/// Counts a cleared wave and, after a boss, pays the sector's reward.
pub fn on_wave_clear(state: &mut SimState, boss: bool) {
    state.sector.waves_done = state.sector.waves_done.saturating_add(1);
    state.sector.champion = None;
    if state.sector.drone_waves > 0 {
        state.sector.drone_waves -= 1;
        if state.sector.drone_waves == 0 {
            state.player.drone_until = state.time;
        }
    }
    if !boss {
        return;
    }
    let def = state.sector.def();
    let mut paid: Vec<String> = Vec::new();
    match def.reward {
        Reward::None => {}
        Reward::Scrap => {
            stop::add_scrap(state, 40);
            paid.push("+40 scrap".into());
        }
        Reward::Reroll => {
            stop::add_free_reroll(state);
            paid.push("a free shop reroll".into());
        }
        Reward::Luck => {
            stop::add_shop_luck(state);
            paid.push("better shop luck".into());
        }
        Reward::Repair => paid.push(format!("+{} hull", repair(state, 0.25))),
        // Paid out wave by wave, so there is nothing to report here.
        Reward::Drops => {}
        Reward::Pick => {
            state.pending_level_ups += 1;
            paid.push("an extra upgrade pick".into());
        }
        Reward::Stardust => {
            let kills = (state.run_stats.kills - state.sector.kills_at_start).max(0);
            let waves = i32::from(state.sector.waves_done);
            let bonus = waves * 4 + kills / 8 + 20;
            state.run_stats.bonus_stardust += bonus;
            paid.push(format!("+{bonus} Stardust"));
        }
        Reward::Epic => {
            state.pending_level_ups += 1;
            state.sector.epic_due = true;
            paid.push("an Epic card".into());
        }
        Reward::Relic => match grant_relic(state) {
            Some(name) => paid.push(format!("the relic {name}")),
            None => {
                state.pending_level_ups += 1;
                paid.push("an extra upgrade pick".into());
            }
        },
    }
    if state.sector.hidden {
        if let Some(name) = grant_relic(state) {
            paid.push(format!("the relic {name}"));
        }
    }
    state.sector.paid = if paid.is_empty() {
        String::new()
    } else {
        format!("{} paid {}", def.name, paid.join(" and "))
    };
}

/// True when a break inside a sector holds an event.
pub fn event_due(state: &SimState) -> bool {
    state.sector.event_after > 0 && state.sector.waves_done == state.sector.event_after
}

/// Rolls what a stop shows. False skips it.
pub fn open_event(state: &mut SimState) -> bool {
    let mut rng = stream(state.seed, state.sector.number, 0xCA2D);
    let pool: Vec<u8> = (0..EVENT_COUNT)
        .filter(|&id| event_view(state, id).choices.first().is_some_and(|c| c.enabled))
        .collect();
    if pool.is_empty() {
        return false;
    }
    state.sector.event = Some(pool[rng.index(pool.len())]);
    true
}

pub fn open_offers(state: &mut SimState) -> bool {
    state.sector.offers = roll_offers(
        state.seed,
        state.sector.number + 1,
        &route_done(state),
        state.rules.boss_wave_every,
    );
    !state.sector.offers.is_empty()
}

/// Sector types finished, counting the current one once its boss is down.
fn route_done(state: &SimState) -> Vec<u8> {
    let mut done = state.sector.done.clone();
    done.push(state.sector.kind);
    done
}

/// Takes offer `index`: the arena, its rule and its mood. Leaves the stop.
pub fn choose_sector(state: &mut SimState, index: usize) -> Vec<SimEvent> {
    let mut events = Vec::new();
    if state.pending_stop != Some(stop::Stop::Sector) {
        return events;
    }
    let Some(&offer) = state.sector.offers.get(index) else {
        return events;
    };
    let def = def(offer.kind);
    state.sector.done = route_done(state);
    state.sector.number += 1;
    state.sector.kind = offer.kind;
    state.sector.hidden = offer.hidden;
    state.sector.offers.clear();
    state.sector.waves_done = 0;
    state.sector.event_after = roll_event_break(state.seed, state.sector.number);
    state.sector.rules = SectorRules::of(def.rule);
    state.sector.kills_at_start = state.run_stats.kills;
    state.sector.entered_at = state.time;
    enter_arena(state, def.shape);
    events.push(banner(&def.name.to_ascii_uppercase(), def.rule_text, def.accent));
    events.push(SimEvent::AudioCue("event_warn"));
    stop::close_stop(state);
    events
}

/// Moves the run into an empty arena of the given shape.
pub fn enter_arena(state: &mut SimState, shape: &str) {
    state.map_type = shape.to_string();
    state.enemies.clear();
    state.pending_splits.clear();
    state.pending_reflects.clear();
    state.projectiles.clear();
    state.traps.clear();
    state.lasers.clear();
    state.thunders.clear();
    state.arena_cages.clear();
    state.boss_meteors.clear();
    state.shock_rings.clear();
    state.phalanx_spears.clear();
    state.refraction_nodes.clear();
    state.gravity_fields.clear();
    state.ultra_waves.clear();
    state.echo_rings.clear();
    state.afterburn.segments.clear();
    state.swarm_brain = None;
    state.arena_event = None;
    state.objective = None;
    state.arena_mechanic_timer = 0.0;
    state.donut_pulse_warned = false;
    let start = if shape == MAP_DONUT {
        Vec2::new(0.0, -(state.room_radius * 0.68))
    } else {
        Vec2::ZERO
    };
    state.player.pos = start;
    state.player.move_vel = Vec2::ZERO;
    state.player.is_dashing = false;
    for pu in &mut state.powerups {
        pu.pos = crate::sim::math::clamp_entity_to_map(pu.pos, state.room_radius, 18.0, shape);
    }
    let drone = state.drone.active;
    state.drone = DroneState::new();
    state.drone.active = drone;
    state.drone.pos = start;
    state.perception_mem = PerceptionMemory::new(
        state.player.max_hp,
        state.perception_mem.view_w,
        state.perception_mem.view_h,
    );
    state.squads = SquadState::new(start);
    state.squads.tempo = state.sector.rules.tempo;
    state.director = Default::default();
    state.squad_tactics = Default::default();
}

#[derive(Debug, Clone)]
pub struct Choice {
    pub label: &'static str,
    pub detail: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct EventView {
    pub title: &'static str,
    pub story: &'static str,
    pub color: [u8; 3],
    pub choices: Vec<Choice>,
}

pub const EVENT_COUNT: u8 = 9;
const DICE_SCRAP: i32 = 40;

pub fn event_view(state: &SimState, id: u8) -> EventView {
    let hp = state.player.hp;
    let relics = !free_relics(state).is_empty();
    let yes = |label, detail: &str| Choice { label, detail: detail.to_string(), enabled: true };
    let cost = |label, detail: String, enabled| Choice { label, detail, enabled };
    let leave = |label| yes(label, "Nothing happens.");
    let vein = (state.player.max_hp / 5).max(1);
    let (title, story, color, choices) = match id {
        0 => (
            "SALVAGE TRADE",
            "A dead freighter still holds one working relic.",
            [194, 132, 255],
            vec![
                cost("Trade hull", "-20 max hull. Gain a random relic.".into(), relics && state.player.max_hp > 40),
                leave("Leave"),
            ],
        ),
        1 => (
            "LOADED DICE",
            "A trader offers one roll. The odds are on the table.",
            [255, 212, 95],
            vec![
                cost(
                    "Roll",
                    format!("Pay {DICE_SCRAP} scrap. 50%: a random relic. 50%: nothing."),
                    relics && stop::scrap(state) >= DICE_SCRAP,
                ),
                leave("Leave"),
            ],
        ),
        2 => (
            "DRIFTING DRONE",
            "A lost combat drone is calling for help.",
            [96, 236, 208],
            vec![
                yes("Free it", "It fights for you for 3 waves."),
                yes("Scrap it", "+30 scrap."),
            ],
        ),
        3 => (
            "BOUNTY BOARD",
            "A champion is hunting nearby.",
            [255, 120, 100],
            vec![
                yes("Accept", "Next wave adds a champion tank. Kill it for a repair, a Data Core, an Apex Core and 30 scrap."),
                leave("Refuse"),
            ],
        ),
        4 => (
            "FIELD MEDIC",
            "A repair barge has time for one job.",
            [128, 255, 188],
            vec![
                cost(
                    "Patch up",
                    format!("Repair {:.0}% of max hull.", 30.0 * state.sector.rules.heal_mult),
                    hp < state.player.max_hp,
                ),
                yes("Reinforce", "+15 max hull."),
                leave("Leave"),
            ],
        ),
        5 => (
            "LIVE RELAY",
            "An old relay is still full of power. It bites.",
            [255, 195, 95],
            vec![
                cost(
                    "Tap it",
                    "-15 hull. Gain 1 Ultra charge.".into(),
                    hp > 15 && state.player.ultra_charges < state.player.ultra_max_charges,
                ),
                leave("Leave"),
            ],
        ),
        6 => (
            "SEALED ARCHIVE",
            "Opening it will wake the next wave.",
            [128, 214, 255],
            vec![
                yes("Open it", "Gain a level now. Next wave's enemies have +25% hull."),
                leave("Leave"),
            ],
        ),
        7 => (
            "STARDUST VEIN",
            "A rich vein in a sharp rock.",
            [255, 212, 95],
            vec![
                cost("Mine it", format!("-{vein} hull. +25 Stardust when the run ends."), hp > vein),
                leave("Leave"),
            ],
        ),
        _ => (
            "OLD SHRINE",
            "It grants one of two gifts.",
            [84, 176, 255],
            vec![
                yes("Ward", "+40 shield now."),
                yes("Insight", "+2 upgrade rerolls."),
            ],
        ),
    };
    EventView { title, story, color, choices }
}

/// Takes choice `index` of the open event and leaves the stop.
pub fn choose_event(state: &mut SimState, index: usize) -> Vec<SimEvent> {
    let mut events = Vec::new();
    if state.pending_stop != Some(stop::Stop::Event) {
        return events;
    }
    let Some(id) = state.sector.event else {
        return events;
    };
    let view = event_view(state, id);
    let Some(choice) = view.choices.get(index).filter(|c| c.enabled) else {
        return events;
    };
    let mut result: Option<String> = None;
    match (id, index) {
        (0, 0) => {
            max_hull(state, -20);
            result = grant_relic(state).map(|n| format!("Relic gained: {n}"));
        }
        (1, 0) => {
            stop::try_spend_scrap(state, DICE_SCRAP);
            result = if state.rng.f32() < 0.5 {
                grant_relic(state).map(|n| format!("You won: {n}"))
            } else {
                Some("The dice came up empty".to_string())
            };
        }
        (2, 0) => {
            state.sector.drone_waves = DRONE_WAVES;
            state.player.drone_until = state.player.drone_until.max(state.time + 600.0);
            events.push(SimEvent::AudioCue("drone_spawn"));
            result = Some("Drone joined for 3 waves".to_string());
        }
        (2, 1) => stop::add_scrap(state, 30),
        (3, 0) => {
            state.sector.bounty = true;
            result = Some("The champion arrives next wave".to_string());
        }
        (4, 0) => result = Some(format!("+{} hull", repair(state, 0.3))),
        (4, 1) => max_hull(state, 15),
        (5, 0) => {
            state.player.hp -= 15;
            state.player.ultra_charges += 1;
        }
        (6, 0) => {
            state.sector.tough_next = true;
            let xp = state.xp_next - state.xp;
            state.xp += xp.max(0) - 1;
            // The last point goes through the normal path, so the level pays out in full.
            crate::sim::step::grant_xp(state, 1, &mut events);
        }
        (7, 0) => {
            state.player.hp -= (state.player.max_hp / 5).max(1);
            state.run_stats.bonus_stardust += 25;
        }
        (8, 0) => state.player.shield = (state.player.shield + 40).min(crate::sim::config::SHIELD_MAX),
        (8, 1) => state.rerolls_left = state.rerolls_left.saturating_add(2),
        _ => {}
    }
    state.sector.event = None;
    events.push(banner(
        view.title,
        result.as_deref().unwrap_or(&choice.detail),
        view.color,
    ));
    events.push(SimEvent::AudioCue("pickup_rare"));
    stop::close_stop(state);
    events
}

/// Answers whatever stop is open with its first sector, or its last choice (the safe one). For
/// bots and tests; returns the change to record.
pub fn answer_stop(state: &mut SimState) -> Option<crate::sim::replay::RunChangeKind> {
    use crate::sim::replay::RunChangeKind;
    match state.pending_stop? {
        stop::Stop::Sector => {
            choose_sector(state, 0);
            Some(RunChangeKind::SectorPicked(0))
        }
        stop::Stop::Event => {
            let last = event_view(state, state.sector.event?).choices.len() - 1;
            choose_event(state, last);
            Some(RunChangeKind::EventPicked(last as u8))
        }
        _ => {
            stop::close_stop(state);
            Some(RunChangeKind::StopClosed)
        }
    }
}
