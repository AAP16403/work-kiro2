//! Permanent hangar upgrades bought with Stardust between runs.
//!
//! Levels are copied into the run at start, so recordings replay exactly. Daily Challenge runs
//! ignore them, which keeps the daily comparison fair.

use serde::{Deserialize, Serialize};

use crate::sim::config::SHIELD_MAX;
use crate::sim::player::Player;

pub const META_COUNT: usize = 14;

pub const BRANCH_NAMES: [&str; 3] = ["HULL", "WEAPONS", "FORTUNE"];

// ---- Tuning. A maxed tree with mastery is about 25% stronger at wave 1 ---------------------------
const RANK_COSTS: [i32; 5] = [50, 150, 400, 1000, 1600];
const HULL_PER_RANK: i32 = 3;
const DAMAGE_PER_RANK: f32 = 0.03;
const SPEED_PER_RANK: f32 = 0.02;
const BARRIER_PER_RANK: i32 = 3;
const CRIT_PER_RANK: f32 = 0.01;
const LUCK_PER_RANK: f32 = 0.04;

#[derive(Debug, Clone, Copy)]
pub struct MetaDef {
    pub key: &'static str,
    pub name: &'static str,
    /// Effect of one level.
    pub desc: &'static str,
    pub max_level: u8,
    /// Index into `RANK_COSTS` of the first rank.
    first_cost: u8,
    /// Index into `BRANCH_NAMES`.
    pub branch: u8,
    pub accent: [u8; 3],
}

impl MetaDef {
    /// Price of rank `level + 1`.
    pub fn cost_of(&self, level: u8) -> i32 {
        RANK_COSTS[(self.first_cost + level).min(4) as usize]
    }
}

const fn def(
    key: &'static str,
    name: &'static str,
    desc: &'static str,
    max_level: u8,
    first_cost: u8,
    branch: u8,
    accent: [u8; 3],
) -> MetaDef {
    MetaDef { key, name, desc, max_level, first_cost, branch, accent }
}

/// New entries go at the end: saved runs store levels by position.
pub const META_UPGRADES: [MetaDef; META_COUNT] = [
    def("hull", "Hull Plating", "+3 max hull", 5, 0, 0, [120, 235, 150]),
    def("ordnance", "Ordnance Lab", "+3% damage", 3, 0, 1, [255, 150, 105]),
    def("thrusters", "Ion Thrusters", "+2% move speed", 3, 0, 0, [120, 215, 255]),
    def("capacitor", "Ultra Capacitor", "+8% Ultra charge", 3, 0, 1, [255, 200, 110]),
    def("salvage", "Salvage Scanner", "+8% XP gained", 3, 0, 2, [195, 160, 255]),
    def("reroll", "Mutation Splicer", "+1 draft reroll per run", 3, 0, 2, [255, 140, 205]),
    def("barrier", "Launch Barrier", "+3 starting shield", 3, 0, 0, [110, 225, 245]),
    def("focus", "Focus Lens", "+0.15s Focus, +1% crit", 3, 0, 1, [235, 245, 160]),
    def("revive", "Second Wind", "Revive once at 30% hull", 1, 3, 0, [255, 190, 190]),
    def("armoury", "Armoury", "Start with a common item", 1, 2, 1, [255, 215, 130]),
    def("luck", "Lucky Charm", "+4% drop chance", 3, 0, 2, [150, 240, 190]),
    def("broker", "Broker", "First shop of a run is 20% off", 1, 2, 2, [255, 208, 90]),
    def("restock", "Restock", "+1 free shop reroll per run", 2, 1, 2, [170, 200, 255]),
    def("charts", "Star Charts", "See what ? sectors hide", 1, 2, 2, [180, 170, 255]),
];

const HULL: usize = 0;
const ORDNANCE: usize = 1;
const THRUSTERS: usize = 2;
const CAPACITOR: usize = 3;
const SALVAGE: usize = 4;
const REROLL: usize = 5;
const BARRIER: usize = 6;
const FOCUS: usize = 7;
const REVIVE: usize = 8;
const ARMOURY: usize = 9;
const LUCK: usize = 10;
const BROKER: usize = 11;
const RESTOCK: usize = 12;
const CHARTS: usize = 13;

/// Owned level of every upgrade, indexed like `META_UPGRADES`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaUpgrades(pub [u8; META_COUNT]);

impl MetaUpgrades {
    pub fn level(&self, idx: usize) -> u8 {
        self.0
            .get(idx)
            .map_or(0, |&lv| lv.min(META_UPGRADES[idx].max_level))
    }

    /// Price of the next level, or `None` when maxed.
    pub fn next_cost(&self, idx: usize) -> Option<i32> {
        let def = META_UPGRADES.get(idx)?;
        let lv = self.level(idx);
        (lv < def.max_level).then(|| def.cost_of(lv))
    }

    /// Buys one level when affordable. Returns true on success.
    pub fn try_buy(&mut self, idx: usize, stardust: &mut i32) -> bool {
        match self.next_cost(idx) {
            Some(cost) if *stardust >= cost => {
                *stardust -= cost;
                self.0[idx] = self.level(idx) + 1;
                true
            }
            _ => false,
        }
    }

    /// Stardust a respec gives back: the price of every owned rank.
    pub fn refund_value(&self) -> i32 {
        (0..META_COUNT)
            .flat_map(|i| (0..self.level(i)).map(move |lv| META_UPGRADES[i].cost_of(lv)))
            .sum()
    }

    /// Sells every rank back. Returns the Stardust refunded.
    pub fn respec(&mut self, stardust: &mut i32) -> i32 {
        let back = self.refund_value();
        *stardust = stardust.saturating_add(back);
        *self = Self::default();
        back
    }

    pub fn bonus_max_hp(&self) -> i32 {
        self.level(HULL) as i32 * HULL_PER_RANK
    }
    pub fn damage_mult(&self) -> f32 {
        1.0 + self.level(ORDNANCE) as f32 * DAMAGE_PER_RANK
    }
    pub fn ultra_charge_mult(&self) -> f32 {
        1.0 + self.level(CAPACITOR) as f32 * 0.08
    }
    pub fn xp_mult(&self) -> f32 {
        1.0 + self.level(SALVAGE) as f32 * 0.08
    }
    pub fn rerolls(&self) -> u8 {
        1 + self.level(REROLL)
    }
    pub fn focus_bonus_seconds(&self) -> f32 {
        self.level(FOCUS) as f32 * 0.15
    }
    /// Drop chance multiplier.
    pub fn luck_mult(&self) -> f32 {
        1.0 + self.level(LUCK) as f32 * LUCK_PER_RANK
    }
    /// Survive death once per run.
    pub fn revives(&self) -> bool {
        self.level(REVIVE) > 0
    }
    /// Start each run with one random common item.
    pub fn starting_common_item(&self) -> bool {
        self.level(ARMOURY) > 0
    }
    /// The first shop of a run is cheaper.
    pub fn broker(&self) -> bool {
        self.level(BROKER) > 0
    }
    /// Free shop rerolls per run.
    pub fn shop_rerolls(&self) -> u8 {
        self.level(RESTOCK)
    }
    /// The rule of a `?` sector is shown.
    pub fn charts(&self) -> bool {
        self.level(CHARTS) > 0
    }

    pub fn apply_to_player(&self, player: &mut Player) {
        player.max_hp += self.bonus_max_hp();
        player.hp += self.bonus_max_hp();
        // Damage goes through `ships::damage_mult`: small shares would round away here.
        player.speed *= 1.0 + self.level(THRUSTERS) as f32 * SPEED_PER_RANK;
        player.crit_chance_bonus += self.level(FOCUS) as f32 * CRIT_PER_RANK;
        player.shield = (player.shield + self.level(BARRIER) as i32 * BARRIER_PER_RANK).min(SHIELD_MAX);
    }
}

/// Stardust paid out when a run ends. Leaving during wave 1 with no kills pays nothing.
pub fn stardust_for_run(wave: i32, kills: i32, bosses: i32) -> i32 {
    if kills <= 0 {
        return 0;
    }
    (wave.max(1) - 1) * 4 + kills / 8 + bosses * 20
}
