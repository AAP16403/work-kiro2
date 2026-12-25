//! Shop items, the scrap they are bought with, and the stat totals they add up to.
//! The catalogue and every tuning number live here; `shop.rs` sells them.

use crate::sim::math::Vec2;
use crate::sim::power::SURGE_SECONDS;
use crate::sim::state::{SimEvent, SimState};

// Scrap income.
pub const SCRAP_PER_THREAT: f32 = 0.45;
/// Kill pay grows by this share per wave, to keep pace with prices.
pub const SCRAP_WAVE_GROWTH: f32 = 0.03;
pub const SCRAP_ELITE_MULT: f32 = 2.5;
pub const SCRAP_BOSS: [i32; 2] = [20, 3]; // flat, per wave
pub const SCRAP_WAVE_CLEAR: i32 = 5; // plus the wave number
pub const SCRAP_OBJECTIVE: i32 = 8;
pub const SCRAP_DODGE: i32 = 2;
const SCRAP_COLOR: [u8; 3] = [255, 196, 92];

// Special rules.
pub const FREE_DASH_EVERY: u8 = 5;
pub const INTEREST_RATE: f32 = 0.05;
pub const INTEREST_MAX: i32 = 15;
pub const CORNERED_FIRE: f32 = 0.20;
pub const SELL_FRAC: f32 = 0.25;
pub const APPRAISER_FRAC: f32 = 0.60;
pub const STATION_PASS_OFF: f32 = 0.12;
pub const PATCH_HEAL: i32 = 4;

pub const TIER_PRICE: [i32; 4] = [12, 22, 38, 62];
const TIER_STACKS: [u8; 4] = [5, 4, 3, 2];
/// Chance of a tag is raised by this much per owned item of that tag, up to the cap.
pub const TAG_PULL: f32 = 0.12;
pub const TAG_PULL_CAP: f32 = 1.20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    Damage,
    FireRate,
    CritChance,
    CritDamage,
    MoveSpeed,
    DashRecharge,
    MaxHull,
    Armour,
    WaveShield,
    PickupReach,
    PowerupTime,
    PowerupDrop,
    Xp,
    ScrapGain,
    Luck,
    UltraCharge,
    BossDamage,
    EliteDamage,
    BlastSize,
    ProjectileSpeed,
}
pub const STAT_COUNT: usize = 20;

impl Stat {
    pub fn label(self) -> &'static str {
        match self {
            Stat::Damage => "Damage",
            Stat::FireRate => "Fire rate",
            Stat::CritChance => "Crit chance",
            Stat::CritDamage => "Crit damage",
            Stat::MoveSpeed => "Move speed",
            Stat::DashRecharge => "Dash recharge",
            Stat::MaxHull => "Max hull",
            Stat::Armour => "Armour",
            Stat::WaveShield => "Shield per wave",
            Stat::PickupReach => "Pickup reach",
            Stat::PowerupTime => "Power-up time",
            Stat::PowerupDrop => "Power-up drops",
            Stat::Xp => "XP",
            Stat::ScrapGain => "Scrap gain",
            Stat::Luck => "Luck",
            Stat::UltraCharge => "Ultra charge",
            Stat::BossDamage => "Boss damage",
            Stat::EliteDamage => "Elite damage",
            Stat::BlastSize => "Blast size",
            Stat::ProjectileSpeed => "Shot speed",
        }
    }

    /// Plain numbers rather than percentages.
    pub fn is_flat(self) -> bool {
        matches!(self, Stat::WaveShield | Stat::PickupReach)
    }

    /// "+22% Damage".
    pub fn line(self, value: f32) -> String {
        if self.is_flat() {
            format!("{value:+.0} {}", self.label())
        } else {
            format!("{:+.0}% {}", value * 100.0, self.label())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Gunner,
    Blast,
    Swift,
    Hull,
    Storm,
    Fortune,
    /// Stat cores. They belong to no family.
    Core,
}
pub const TAGS: [Tag; 6] = [
    Tag::Gunner,
    Tag::Blast,
    Tag::Swift,
    Tag::Hull,
    Tag::Storm,
    Tag::Fortune,
];

impl Tag {
    pub fn label(self) -> &'static str {
        ["GUNNER", "BLAST", "SWIFT", "HULL", "STORM", "FORTUNE", "CORE"][self as usize]
    }

    pub fn color(self) -> [u8; 3] {
        [
            [255, 190, 100],
            [255, 125, 90],
            [120, 235, 220],
            [160, 210, 130],
            [175, 160, 255],
            [255, 222, 110],
            [255, 214, 140],
        ][self as usize]
    }

    /// Bonuses at `families::SET_AT` points in this family. They add up.
    pub fn set_bonus(self) -> [(Stat, f32); 3] {
        use Stat::*;
        match self {
            Tag::Gunner => [(CritDamage, 0.15), (FireRate, 0.10), (Damage, 0.12)],
            Tag::Blast => [(BlastSize, 0.15), (Damage, 0.08), (BlastSize, 0.25)],
            Tag::Swift => [(DashRecharge, 0.15), (MoveSpeed, 0.08), (DashRecharge, 0.20)],
            Tag::Hull => [(Armour, 0.08), (MaxHull, 0.12), (Armour, 0.15)],
            Tag::Storm => [(UltraCharge, 0.15), (CritChance, 0.08), (UltraCharge, 0.30)],
            Tag::Fortune => [(Luck, 0.15), (PowerupTime, 0.20), (PowerupDrop, 0.25)],
            Tag::Core => [(Damage, 0.0); 3],
        }
    }

    /// Name and rule of the family's doctrine.
    pub fn doctrine(self) -> (&'static str, &'static str) {
        match self {
            Tag::Gunner => ("Second Gun", "Your own gun fires beside every gun you pick up"),
            Tag::Blast => ("Aftershock", "Every 12th gun hit explodes, and all your explosions go off twice"),
            Tag::Swift => ("Afterimage", "Dashes leave a copy that keeps shooting"),
            Tag::Hull => ("Bastion", "Shields add 25% damage and burst when they break"),
            Tag::Storm => ("Thunderhead", "Every 24 gun hits, lightning strikes 6 enemies"),
            Tag::Fortune => ("Jackpot", "Missiles fly every 5 seconds and with every pickup, which also extends surges"),
            Tag::Core => ("", ""),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    None,
    FreeFifthDash,
    BlastScrap,
    BlockFirstHit,
    Interest,
    Cornered,
    Appraiser,
    StationPass,
    Haggle,
    BossBounty,
    Patch,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemDef {
    pub key: &'static str,
    pub name: &'static str,
    /// 1 to 4.
    pub tier: u8,
    pub tags: &'static [Tag],
    pub price_base: i32,
    pub mods: &'static [(Stat, f32)],
    pub special: Special,
    pub max_stacks: u8,
    pub cursed: bool,
    /// The special rule in words. Empty for items that are only numbers.
    pub text: &'static str,
}

const fn item(
    key: &'static str,
    name: &'static str,
    tier: u8,
    tags: &'static [Tag],
    mods: &'static [(Stat, f32)],
) -> ItemDef {
    ItemDef {
        key,
        name,
        tier,
        tags,
        price_base: TIER_PRICE[tier as usize - 1],
        mods,
        special: Special::None,
        max_stacks: TIER_STACKS[tier as usize - 1],
        cursed: false,
        text: "",
    }
}

const fn rule(
    key: &'static str,
    name: &'static str,
    tier: u8,
    tags: &'static [Tag],
    special: Special,
    text: &'static str,
) -> ItemDef {
    let mut def = item(key, name, tier, tags, &[]);
    def.special = special;
    def.text = text;
    def.max_stacks = 1;
    def
}

const fn curse(
    key: &'static str,
    name: &'static str,
    tags: &'static [Tag],
    mods: &'static [(Stat, f32)],
) -> ItemDef {
    let mut def = item(key, name, 3, tags, mods);
    def.cursed = true;
    def.max_stacks = 1;
    def
}

use Stat::*;
use Tag::*;

pub const ITEMS: &[ItemDef] = &[
    // Tier I
    item("hot_rounds", "Hot Rounds", 1, &[Gunner], &[(Damage, 0.12), (ProjectileSpeed, -0.05)]),
    item("cheap_scope", "Cheap Scope", 1, &[Gunner], &[(CritChance, 0.07), (FireRate, -0.04)]),
    item("scrap_plate", "Scrap Plate", 1, &[Hull], &[(Armour, 0.12), (MoveSpeed, -0.03)]),
    item("rivets", "Rivet Bag", 1, &[Hull], &[(MaxHull, 0.12), (Damage, -0.03)]),
    item("jet_grease", "Jet Grease", 1, &[Swift], &[(MoveSpeed, 0.08), (Armour, -0.04)]),
    item("dash_coil", "Dash Coil", 1, &[Swift], &[(DashRecharge, 0.14), (MaxHull, -0.04)]),
    item("spare_cell", "Spare Cell", 1, &[Storm], &[(UltraCharge, 0.18), (MaxHull, -0.03)]),
    item("buffer_pack", "Buffer Pack", 1, &[Hull], &[(WaveShield, 14.0), (ScrapGain, -0.05)]),
    item("tow_magnet", "Tow Magnet", 1, &[Fortune], &[(PickupReach, 45.0)]),
    item("bent_clover", "Bent Clover", 1, &[Fortune], &[(Luck, 0.20)]),
    item("short_fuse", "Short Fuse", 1, &[Blast], &[(BlastSize, 0.20), (ProjectileSpeed, -0.06)]),
    item("rail_grease", "Rail Grease", 1, &[Gunner, Swift], &[(ProjectileSpeed, 0.18)]),
    item("long_timer", "Long Timer", 1, &[Storm], &[(PowerupTime, 0.22)]),
    // Tier II
    item("heavy_rounds", "Heavy Rounds", 2, &[Gunner], &[(Damage, 0.20), (FireRate, -0.06)]),
    item("fast_feed", "Fast Feed", 2, &[Gunner], &[(FireRate, 0.18), (CritDamage, -0.10)]),
    item("hollow_points", "Hollow Points", 2, &[Gunner], &[(CritDamage, 0.35), (Damage, -0.04)]),
    item("packed_charge", "Packed Charge", 2, &[Blast], &[(BlastSize, 0.32), (MoveSpeed, -0.05)]),
    item("demo_kit", "Demo Kit", 2, &[Blast], &[(Damage, 0.14), (BlastSize, 0.10), (MaxHull, -0.06)]),
    item("ballast", "Ballast", 2, &[Hull], &[(MaxHull, 0.22), (MoveSpeed, -0.08)]),
    item("bulwark", "Bulwark Frame", 2, &[Hull], &[(Armour, 0.22), (DashRecharge, -0.10)]),
    item("vent_jets", "Vent Jets", 2, &[Swift], &[(MoveSpeed, 0.13), (Armour, -0.08)]),
    item("reflex_wire", "Reflex Wire", 2, &[Swift], &[(DashRecharge, 0.25), (MaxHull, -0.08)]),
    item("storm_dynamo", "Storm Dynamo", 2, &[Storm], &[(UltraCharge, 0.30), (Damage, -0.04)]),
    item("drop_beacon", "Drop Beacon", 2, &[Storm, Fortune], &[(PowerupDrop, 0.30)]),
    item("elite_tags", "Hunter Tags", 2, &[Gunner], &[(EliteDamage, 0.28)]),
    item("boss_breaker", "Boss Breaker", 2, &[Blast], &[(BossDamage, 0.20), (FireRate, -0.05)]),
    item("loaded_dice", "Loaded Dice", 2, &[Fortune], &[(Luck, 0.40), (MaxHull, -0.05)]),
    item("ledger", "Salvage Ledger", 2, &[Fortune], &[(ScrapGain, 0.20), (Damage, -0.06)]),
    item("study_lamp", "Study Lamp", 2, &[Storm], &[(Xp, 0.18), (PickupReach, -30.0)]),
    // Special rules
    rule("appraiser", "Appraiser", 1, &[Fortune], Special::Appraiser, "Sell value 60%."),
    rule("blast_salvage", "Blast Salvage", 2, &[Blast], Special::BlastScrap, "Kills by blast pay double scrap."),
    rule("credit_chip", "Credit Chip", 2, &[Fortune], Special::Interest, "Each wave: 5% of unspent scrap, max 15."),
    rule("haggle_bot", "Haggle Bot", 2, &[Fortune], Special::Haggle, "Rerolls cost half."),
    rule("bounty_chip", "Bounty Chip", 2, &[Storm], Special::BossBounty, "Bosses pay double scrap."),
    rule("skip_drive", "Skip Drive", 3, &[Swift], Special::FreeFifthDash, "Every 5th dash is free."),
    rule("ablative_skin", "Ablative Skin", 3, &[Hull], Special::BlockFirstHit, "First hit each wave is blocked."),
    rule("patch_swarm", "Patch Swarm", 3, &[Hull], Special::Patch, "Each wave cleared repairs 4 hull."),
    rule("cornered_core", "Cornered Core", 3, &[Gunner, Swift], Special::Cornered, "Below half hull: +20% fire rate."),
    rule("station_pass", "Station Pass", 3, &[Fortune], Special::StationPass, "Shop prices 12% lower."),
    // Tier III
    item("rail_core", "Rail Core", 3, &[Gunner], &[(Damage, 0.32), (MoveSpeed, -0.06)]),
    item("focus_lens", "Focus Lens", 3, &[Gunner], &[(CritChance, 0.12), (CritDamage, 0.20)]),
    item("cluster_rig", "Cluster Rig", 3, &[Blast], &[(BlastSize, 0.28), (Damage, 0.16), (FireRate, -0.08)]),
    item("storm_bank", "Storm Bank", 3, &[Storm], &[(UltraCharge, 0.40), (PowerupTime, 0.25), (MaxHull, -0.08)]),
    // Tier IV
    item("titan_frame", "Titan Frame", 4, &[Hull], &[(MaxHull, 0.35), (Armour, 0.18), (MoveSpeed, -0.10)]),
    item("zero_drag", "Zero Drag", 4, &[Swift], &[(MoveSpeed, 0.15), (DashRecharge, 0.30), (Damage, -0.08)]),
    item("apex_barrel", "Apex Barrel", 4, &[Gunner], &[(Damage, 0.45), (FireRate, -0.10)]),
    item("giant_slayer", "Giant Slayer", 4, &[Storm, Blast], &[(BossDamage, 0.35), (EliteDamage, 0.35), (MaxHull, -0.10)]),
    // Cursed
    curse("blood_engine", "Blood Engine", &[Gunner], &[(Damage, 0.45), (MaxHull, -0.25)]),
    curse("glass_reactor", "Glass Reactor", &[Storm], &[(FireRate, 0.40), (Armour, -0.30)]),
    curse("greed_engine", "Greed Engine", &[Fortune], &[(ScrapGain, 0.60), (Luck, 0.40), (Damage, -0.15)]),
    curse("void_heart", "Void Heart", &[Storm], &[(UltraCharge, 0.60), (CritDamage, 0.45), (MoveSpeed, -0.18)]),
    curse("iron_curse", "Iron Curse", &[Hull], &[(Armour, 0.60), (MoveSpeed, -0.16), (DashRecharge, -0.20)]),
    curse("dirty_warhead", "Dirty Warhead", &[Blast], &[(BlastSize, 0.60), (Damage, 0.22), (MaxHull, -0.18)]),
];

pub fn item_index(key: &str) -> Option<u8> {
    ITEMS.iter().position(|i| i.key == key).map(|i| i as u8)
}

/// Full effect of one kind of build: items plus set bonuses, as raw sums.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ItemStats(pub [f32; STAT_COUNT]);

/// Full value up to `knee`, half past it, never above `cap`.
fn soft(x: f32, knee: f32, cap: f32) -> f32 {
    if x > knee {
        (knee + (x - knee) * 0.5).min(cap)
    } else {
        x
    }
}

impl ItemStats {
    pub fn of(owned: &[(u8, u8)]) -> Self {
        Self::with_points(owned, &TAGS.map(|t| tag_count(owned, t)))
    }

    /// Items plus the set bonuses of the run's family points.
    pub fn with_points(owned: &[(u8, u8)], points: &[u32; TAGS.len()]) -> Self {
        let mut out = Self::default();
        for &(idx, n) in owned {
            for &(stat, value) in ITEMS[idx as usize].mods {
                out.0[stat as usize] += value * n as f32;
            }
        }
        for tag in TAGS {
            let have = points[tag as usize];
            for (step, (stat, value)) in tag.set_bonus().into_iter().enumerate() {
                if have >= crate::sim::families::SET_AT[step] {
                    out.0[stat as usize] += value;
                }
            }
        }
        out
    }

    pub fn raw(&self, stat: Stat) -> f32 {
        self.0[stat as usize]
    }

    /// The value the game really uses, after caps and diminishing returns: a multiplier, or the
    /// added amount for crit, shield and reach.
    pub fn value(&self, stat: Stat) -> f32 {
        let x = self.raw(stat);
        match stat {
            Damage => (1.0 + x).max(0.5),
            FireRate => 1.0 + soft(x, 0.4, 0.8).max(-0.3),
            CritChance => soft(x, 0.25, 0.45),
            CritDamage => x.max(-0.5),
            MoveSpeed => 1.0 + soft(x, 0.2, 0.4).max(-0.4),
            // Multiplier on the dash cooldown.
            DashRecharge => 1.0 / (1.0 + x.clamp(-0.4, 0.8)),
            MaxHull => 1.0 + x.clamp(-0.5, 1.5),
            // Multiplier on damage taken.
            Armour => {
                if x > 0.0 {
                    1.0 - (x / (1.0 + x)).min(0.45)
                } else {
                    1.0 - x
                }
            }
            WaveShield => x.max(0.0),
            PickupReach => x.max(-90.0),
            ScrapGain => 1.0 + x.max(-0.5),
            Luck => 1.0 + x.clamp(0.0, 2.0),
            BlastSize => 1.0 + x.min(0.9),
            ProjectileSpeed => 1.0 + x.clamp(-0.3, 0.5),
            PowerupTime | PowerupDrop | Xp | UltraCharge | BossDamage | EliteDamage => {
                1.0 + x.max(-0.5)
            }
        }
    }
}

pub fn tag_count(owned: &[(u8, u8)], tag: Tag) -> u32 {
    owned
        .iter()
        .filter(|(i, _)| ITEMS[*i as usize].tags.contains(&tag))
        .map(|(_, n)| *n as u32)
        .sum()
}

/// Everything about items and scrap that the run carries. Hashed with the sim.
#[derive(Debug, Clone, Default)]
pub struct ItemState {
    /// (catalogue index, stacks), in the order first bought.
    pub owned: Vec<(u8, u8)>,
    pub scrap: i32,
    /// All scrap ever paid in this run.
    pub earned: i32,
    carry: f32,
    /// Hull the items are adding right now (may be negative).
    hull_bonus: i32,
    pub stats: ItemStats,
    dash_count: u8,
    pub block_ready: bool,
    /// Set while a blast is dealing damage.
    pub(crate) blast_kill: bool,
    /// Surges bought for the next wave.
    pub surge_pack: Option<[u8; 2]>,
}

impl ItemState {
    pub fn stacks(&self, idx: u8) -> u8 {
        self.owned.iter().find(|(i, _)| *i == idx).map_or(0, |(_, n)| *n)
    }

    pub fn has(&self, special: Special) -> bool {
        self.owned.iter().any(|(i, _)| ITEMS[*i as usize].special == special)
    }

    pub fn sell_frac(&self) -> f32 {
        if self.has(Special::Appraiser) {
            APPRAISER_FRAC
        } else {
            SELL_FRAC
        }
    }
}

/// Adds or removes one stack and applies what changes at once (totals and hull).
pub fn change_stacks(state: &mut SimState, idx: u8, add: bool) {
    let owned = &mut state.items.owned;
    match owned.iter().position(|(i, _)| *i == idx) {
        Some(at) if add => owned[at].1 = owned[at].1.saturating_add(1),
        Some(at) => {
            owned[at].1 -= 1;
            if owned[at].1 == 0 {
                owned.remove(at);
            }
        }
        None if add => owned.push((idx, 1)),
        None => return,
    }
    let points = TAGS.map(|t| crate::sim::families::count(state, t));
    state.items.stats = ItemStats::with_points(&state.items.owned, &points);
    refresh_hull(state);
    crate::sim::families::refresh(state);
}

/// Keeps the percentage hull bonus in step with a hull that levels keep raising.
pub fn refresh_hull(state: &mut SimState) {
    let base = (state.player.max_hp - state.items.hull_bonus).max(1);
    let bonus = (base as f32 * (state.items.stats.value(MaxHull) - 1.0)).round() as i32;
    let delta = bonus - state.items.hull_bonus;
    if delta == 0 {
        return;
    }
    state.items.hull_bonus = bonus;
    state.player.max_hp = (base + bonus).max(1);
    state.player.hp = (state.player.hp + delta.max(0)).clamp(1, state.player.max_hp);
}

/// Pays scrap, with the gain bonus and a small popup.
pub fn pay(state: &mut SimState, amount: f32, pos: Vec2, events: &mut Vec<SimEvent>) {
    state.items.carry +=
        amount * state.items.stats.value(ScrapGain) * crate::sim::ships::scrap_mult(state);
    let whole = state.items.carry.floor() as i32;
    if whole <= 0 {
        return;
    }
    state.items.carry -= whole as f32;
    state.items.scrap = state.items.scrap.saturating_add(whole);
    state.items.earned = state.items.earned.saturating_add(whole);
    events.push(SimEvent::Popup {
        pos: pos + Vec2::new(0.0, 16.0),
        text: format!("+{whole} SCRAP"),
        color: SCRAP_COLOR,
        big: false,
    });
}

pub(crate) fn on_kill(
    state: &mut SimState,
    behavior: &str,
    elite: bool,
    pos: Vec2,
    events: &mut Vec<SimEvent>,
) {
    let wave = state.wave.max(1);
    let mut amount = if behavior.starts_with("boss_") {
        let lump = (SCRAP_BOSS[0] + SCRAP_BOSS[1] * wave) as f32;
        if state.items.has(Special::BossBounty) {
            lump * 2.0
        } else {
            lump
        }
    } else {
        let threat = crate::sim::level::threat_value(behavior) as f32;
        let elite_mult = if elite { SCRAP_ELITE_MULT } else { 1.0 };
        threat * SCRAP_PER_THREAT * (1.0 + SCRAP_WAVE_GROWTH * wave as f32) * elite_mult
    };
    if state.items.blast_kill && state.items.has(Special::BlastScrap) {
        amount *= 2.0;
    }
    pay(state, amount, pos, events);
}

pub(crate) fn on_wave_clear(state: &mut SimState, wave: i32, events: &mut Vec<SimEvent>) {
    let interest = if state.items.has(Special::Interest) {
        ((state.items.scrap as f32 * INTEREST_RATE).floor() as i32).min(INTEREST_MAX)
    } else {
        0
    };
    let pos = state.player.pos + Vec2::new(0.0, -20.0);
    pay(state, (SCRAP_WAVE_CLEAR + wave + interest) as f32, pos, events);
    if state.items.has(Special::Patch) {
        state.player.hp = (state.player.hp + PATCH_HEAL).min(state.player.max_hp);
    }
    let shield = state.items.stats.value(WaveShield).round() as i32;
    let room = (crate::sim::config::SHIELD_MAX - state.player.shield).max(0);
    state.player.shield += shield.min(room);
    refresh_hull(state);
}

pub(crate) fn on_wave_start(state: &mut SimState) {
    state.items.block_ready = state.items.has(Special::BlockFirstHit);
    if let Some(pack) = state.items.surge_pack.take() {
        let seconds = SURGE_SECONDS * state.items.stats.value(PowerupTime);
        let now = state.time;
        for kind in pack {
            let p = &mut state.player;
            match kind {
                0 => p.surge_damage.collect(now, seconds),
                1 => p.surge_fire.collect(now, seconds),
                _ => p.surge_speed.collect(now, seconds),
            };
        }
    }
}

pub(crate) fn on_dash(state: &mut SimState) {
    if !state.items.has(Special::FreeFifthDash) {
        return;
    }
    state.items.dash_count += 1;
    if state.items.dash_count >= FREE_DASH_EVERY {
        state.items.dash_count = 0;
        state.player.dash_charges =
            (state.player.dash_charges + 1).min(state.player.dash_max_charges);
    }
}

impl SimState {
    /// Fire speed from items, with the cornered rule.
    pub fn item_fire_rate(&self) -> f32 {
        let cornered = self.items.has(Special::Cornered) && self.player.hp * 2 < self.player.max_hp;
        self.items.stats.value(FireRate) * if cornered { 1.0 + CORNERED_FIRE } else { 1.0 }
    }
}
