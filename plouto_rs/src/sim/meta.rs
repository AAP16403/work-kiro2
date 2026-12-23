//! Permanent hangar upgrades bought with Stardust between runs.
//!
//! Levels are copied into the run at start, so recordings replay exactly. Daily Challenge runs
//! ignore them, which keeps the daily comparison fair.

use serde::{Deserialize, Serialize};

use crate::sim::config::SHIELD_MAX;
use crate::sim::player::Player;

pub const META_COUNT: usize = 8;

#[derive(Debug, Clone, Copy)]
pub struct MetaDef {
    pub key: &'static str,
    pub name: &'static str,
    /// Effect of one level.
    pub desc: &'static str,
    pub max_level: u8,
    pub base_cost: i32,
    pub accent: [u8; 3],
}

pub const META_UPGRADES: [MetaDef; META_COUNT] = [
    MetaDef { key: "hull", name: "Hull Plating", desc: "+8 max hull", max_level: 5, base_cost: 40, accent: [120, 235, 150] },
    MetaDef { key: "ordnance", name: "Ordnance Lab", desc: "+1 base damage", max_level: 3, base_cost: 90, accent: [255, 150, 105] },
    MetaDef { key: "thrusters", name: "Ion Thrusters", desc: "+3% move speed", max_level: 3, base_cost: 60, accent: [120, 215, 255] },
    MetaDef { key: "capacitor", name: "Ultra Capacitor", desc: "+8% Ultra charge", max_level: 3, base_cost: 70, accent: [255, 200, 110] },
    MetaDef { key: "salvage", name: "Salvage Scanner", desc: "+8% XP gained", max_level: 3, base_cost: 60, accent: [195, 160, 255] },
    MetaDef { key: "reroll", name: "Mutation Splicer", desc: "+1 draft reroll per run", max_level: 3, base_cost: 80, accent: [255, 140, 205] },
    MetaDef { key: "barrier", name: "Launch Barrier", desc: "+10 starting shield", max_level: 3, base_cost: 50, accent: [110, 225, 245] },
    MetaDef { key: "focus", name: "Focus Lens", desc: "+0.15s Focus, +2% crit", max_level: 3, base_cost: 75, accent: [235, 245, 160] },
];

const HULL: usize = 0;
const ORDNANCE: usize = 1;
const THRUSTERS: usize = 2;
const CAPACITOR: usize = 3;
const SALVAGE: usize = 4;
const REROLL: usize = 5;
const BARRIER: usize = 6;
const FOCUS: usize = 7;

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
        (lv < def.max_level).then(|| def.base_cost * (lv as i32 + 1))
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

    pub fn bonus_max_hp(&self) -> i32 {
        self.level(HULL) as i32 * 8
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

    pub fn apply_to_player(&self, player: &mut Player) {
        player.max_hp += self.bonus_max_hp();
        player.hp += self.bonus_max_hp();
        // Whole points: base damage is about 10, so small percentages would round away to nothing.
        player.damage += self.level(ORDNANCE) as i32;
        player.speed *= 1.0 + self.level(THRUSTERS) as f32 * 0.03;
        player.crit_chance_bonus += self.level(FOCUS) as f32 * 0.02;
        player.shield = (player.shield + self.level(BARRIER) as i32 * 10).min(SHIELD_MAX);
    }
}

/// Stardust paid out when a run ends. Leaving during wave 1 with no kills pays nothing.
pub fn stardust_for_run(wave: i32, kills: i32, bosses: i32) -> i32 {
    if kills <= 0 {
        return 0;
    }
    (wave.max(1) - 1) * 4 + kills / 8 + bosses * 20
}
