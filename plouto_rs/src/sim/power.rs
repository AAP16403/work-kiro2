//! Player power and its limits. Every number that decides how strong the player gets, and how
//! bosses resist it, is tuned here.
//!
//! Damage is built from separate multipliers (level, cores, surge, build, weapon mastery) so each
//! source stays worth taking. The pause screen shows the same breakdown through `StatSheet`.

use crate::sim::enemy::Enemy;
use crate::sim::mutations::MutationState;
use crate::sim::state::SimState;

// Every level gives this for free, on top of the card pick.
pub const LEVEL_DAMAGE: f32 = 0.04;
pub const LEVEL_HULL: i32 = 3;
/// Every fifth level is a milestone draft: all cards are Rare or better.
pub const MILESTONE_EVERY: i32 = 5;

// One rank of each core.
pub const CORE_MAX_RANK: u8 = 10;
pub const CORE_POWER: f32 = 0.07;
pub const CORE_CADENCE: f32 = 0.05;
pub const CORE_CRIT_CHANCE: f32 = 0.03;
pub const CORE_CRIT_MULT: f32 = 0.08;
pub const CORE_HULL: i32 = 12;
pub const CORE_SPEED: f32 = 0.03;
pub const CORE_DASH: f32 = 0.03;
pub const CORE_BARRIER: i32 = 6;

// Surges: the red, yellow and blue pickups. A repeat pickup raises the tier and adds time.
pub const SURGE_SECONDS: f32 = 12.0;
pub const SURGE_MAX_TIER: u8 = 3;
pub const SURGE_DAMAGE: [f32; 4] = [0.0, 0.20, 0.35, 0.50];
pub const SURGE_FIRE: [f32; 4] = [0.0, 0.20, 0.35, 0.50];
pub const SURGE_SPEED: [f32; 4] = [0.0, 0.15, 0.25, 0.35];
/// A repeat pickup adds its full time, up to this many times the base duration.
pub const TIMED_STACK_CAP: f32 = 2.0;

// Weapon mastery: collecting a weapon again raises its mark.
pub const MASTERY_MAX: u8 = 5;
pub const MASTERY_DAMAGE: f32 = 0.12;

pub const PLAYER_SPEED_CAP: f32 = 340.0;

/// Damage the player takes grows by this share per wave, to keep pace with hull upgrades.
pub const WAVE_THREAT: f32 = 0.01;
/// Extra threat per wave from wave 11 to 40. Hulls grow faster than attacks in the second half.
pub const LATE_THREAT: f32 = 0.018;

// New pickups.
pub const AEGIS_SECONDS: f32 = 3.5;
pub const DATACORE_LEVEL_FRAC: f32 = 0.40;
pub const NOVA_RADIUS: f32 = 460.0;

// Mutations.
pub const EXECUTE_HULL_FRAC: f32 = 0.35;
pub const EXECUTE_BONUS: [f32; 4] = [0.0, 0.20, 0.35, 0.50];
pub const SLIPSTREAM_SECONDS: f32 = 2.5;
pub const SLIPSTREAM_BONUS: [f32; 4] = [0.0, 0.15, 0.25, 0.35];
pub const CHILL_SECONDS: f32 = 1.6;
pub const CHILL_SLOW: [f32; 4] = [0.0, 0.18, 0.28, 0.38];
/// Bosses keep their speed; a chilled boss takes extra damage instead.
pub const CHILL_BOSS_BONUS: [f32; 4] = [0.0, 0.05, 0.08, 0.12];
// Damage of effects, in seconds of the ship's own gun. See `families`.
pub const STORMCALLER_SECONDS: [f32; 4] = [0.0, 0.060, 0.085, 0.110];
pub const BLADE_SECONDS: [f32; 4] = [0.0, 0.100, 0.110, 0.120];
pub const WINGMAN_SECONDS: [f32; 4] = [0.0, 0.060, 0.065, 0.070];
pub const PHASE_MISSILE_SECONDS: f32 = 0.07;
pub const PULSE_NOVA_SECONDS: f32 = 0.40;
/// An Arc Conduit bolt, as a share of one gun bolt.
pub const ARC_SHARE: [f32; 4] = [0.0, 0.50, 0.65, 0.80];
/// A Detonator blast, as a share of the victim's hull, plus a little of the gun.
pub const DETONATOR_HULL: [f32; 4] = [0.0, 0.12, 0.18, 0.25];
pub const DETONATOR_SECONDS: f32 = 0.04;
pub const ULTRA_SECONDS: f32 = 1.2;
pub const WEAVE_DELAY: f32 = 4.0;
pub const WEAVE_PER_SECOND: [f32; 4] = [0.0, 3.0, 4.5, 6.0];
pub const WEAVE_CAP: [i32; 4] = [0, 20, 35, 50];
pub const SCAVENGER_TIME: [f32; 4] = [0.0, 0.15, 0.30, 0.45];
pub const SCAVENGER_DROPS: [f32; 4] = [0.0, 0.20, 0.40, 0.60];
pub const REAPER_PER_KILL: f32 = 0.03;
pub const REAPER_MAX: u8 = 15;
pub const REAPER_SECONDS: f32 = 5.0;

// Boss armour. No single hit may take more than this share of a boss's health, and damage above a
// steady pace is softened, so a lucky build shortens a boss fight without skipping it.
pub const BOSS_HIT_CAP: f32 = 0.05;
/// Share of max health per second a boss takes at full strength.
pub const BOSS_SOFT_DPS: f32 = 0.03;
const BOSS_HEAT_SECONDS: f32 = 4.0;
/// After this long a boss's armour cracks and it takes more damage every second, so a weak build
/// faces a long fight but not an endless one.
pub const BOSS_CRACK_AFTER: f32 = 45.0;
const BOSS_CRACK_RATE: f32 = 0.04;
pub const BOSS_CRACK_MAX: f32 = 2.5;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Surge {
    pub tier: u8,
    pub until: f32,
}

impl Surge {
    pub fn tier_at(&self, now: f32) -> usize {
        if now < self.until {
            self.tier.min(SURGE_MAX_TIER) as usize
        } else {
            0
        }
    }

    /// Applies one pickup: tier up while active, plus stacked time.
    pub fn collect(&mut self, now: f32, seconds: f32) -> u8 {
        self.tier = (self.tier_at(now) as u8 + 1).min(SURGE_MAX_TIER);
        self.until = stacked_until(self.until, now, seconds);
        self.tier
    }
}

/// End time after collecting a timed power-up that may already be running.
pub fn stacked_until(until: f32, now: f32, seconds: f32) -> f32 {
    (until.max(now) + seconds).min(now + seconds * TIMED_STACK_CAP)
}

pub fn level_damage_mult(level: i32) -> f32 {
    1.0 + (level - 1).max(0) as f32 * LEVEL_DAMAGE
}

pub fn wave_threat_mult(wave: i32) -> f32 {
    1.0 + (wave - 1).clamp(0, 60) as f32 * WAVE_THREAT
        + (wave - 10).clamp(0, 30) as f32 * LATE_THREAT
}

pub fn is_milestone(level: i32) -> bool {
    level > 0 && level % MILESTONE_EVERY == 0
}

fn at(table: &[f32; 4], stacks: u8) -> f32 {
    table[stacks.min(3) as usize]
}

pub fn execute_bonus(mutations: &MutationState, enemy: &Enemy) -> f32 {
    let max_hp = enemy.ai.boss_max_hp.max(enemy.max_hp).max(1) as f32;
    if enemy.hp as f32 > max_hp * EXECUTE_HULL_FRAC {
        return 0.0;
    }
    let bonus = at(&EXECUTE_BONUS, mutations.stacks_of("executioner"));
    if enemy.is_boss() {
        bonus * 0.5
    } else {
        bonus
    }
}

pub fn scavenger_time_mult(mutations: &MutationState) -> f32 {
    1.0 + at(&SCAVENGER_TIME, mutations.stacks_of("scavenger"))
}

pub fn scavenger_drop_mult(mutations: &MutationState) -> f32 {
    1.0 + at(&SCAVENGER_DROPS, mutations.stacks_of("scavenger"))
}

/// Every boss kill raises the mark of the ship's own gun, so it stays useful between pickups.
/// Returns the gun's name and new mark, or `None` once it is at the maximum.
pub fn upgrade_own_gun(state: &mut SimState) -> Option<(String, u8)> {
    let gun = state
        .player
        .weapon_base
        .as_ref()
        .unwrap_or(&state.player.current_weapon)
        .clone();
    let mark = state.player.weapon_mastery.entry(gun.key).or_insert(1);
    if *mark >= MASTERY_MAX {
        return None;
    }
    *mark += 1;
    Some((gun.name, *mark))
}

pub fn mastery_mult(mark: u8) -> f32 {
    1.0 + mark.clamp(1, MASTERY_MAX).saturating_sub(1) as f32 * MASTERY_DAMAGE
}

/// 1.0 at first; higher in a long fight, lower while the boss is shrugging off a burst.
pub fn boss_armor_mult(boss: &Enemy) -> f32 {
    let calm = BOSS_SOFT_DPS * BOSS_HEAT_SECONDS;
    let burst = if boss.ai.burst_heat <= calm {
        1.0
    } else {
        // Squared, so a build ten times as strong wins about twice as fast, not ten times.
        (calm / boss.ai.burst_heat).powi(2)
    };
    burst * boss_crack_mult(boss)
}

pub fn boss_crack_mult(boss: &Enemy) -> f32 {
    (1.0 + (boss.ai.fight_time - BOSS_CRACK_AFTER).max(0.0) * BOSS_CRACK_RATE).min(BOSS_CRACK_MAX)
}

/// Limits one non-Ultra hit on a boss and remembers it.
pub fn soften_boss_hit(boss: &mut Enemy, amount: i32) -> i32 {
    let max_hp = boss.ai.boss_max_hp.max(boss.max_hp).max(1) as f32;
    let softened = (amount as f32 * boss_armor_mult(boss)).min(max_hp * BOSS_HIT_CAP);
    let dealt = softened.round().max(1.0);
    boss.ai.burst_heat += dealt / max_hp;
    dealt as i32
}

pub fn cool_boss(boss: &mut Enemy, dt: f32) {
    boss.ai.burst_heat *= (-dt / BOSS_HEAT_SECONDS).exp();
    boss.ai.fight_time += dt;
}

/// Everything the player should be able to read about their own ship.
#[derive(Debug, Clone, PartialEq)]
pub struct StatSheet {
    pub level: i32,
    pub weapon: String,
    pub weapon_mark: u8,
    /// Damage of one projectile without a critical hit.
    pub hit_damage: f32,
    pub projectiles: usize,
    pub shots_per_second: f32,
    pub crit_chance: f32,
    pub crit_mult: f32,
    /// Average gun damage per second if every shot lands.
    pub gun_dps: f32,
    pub max_hull: i32,
    pub speed: f32,
    pub dash_seconds: f32,
    /// Active damage multipliers, in the order they apply. Neutral ones are left out.
    pub damage_sources: Vec<(&'static str, f32)>,
}

impl SimState {
    fn core_rank(&self, key: &str) -> f32 {
        self.mutations.stacks_of(key) as f32
    }

    pub fn weapon_mark(&self) -> u8 {
        self.player
            .weapon_mastery
            .get(&self.player.current_weapon.key)
            .copied()
            .unwrap_or(1)
    }

    fn slipstream_bonus(&self) -> f32 {
        if self.time < self.player.slipstream_until {
            at(&SLIPSTREAM_BONUS, self.mutations.stacks_of("slipstream"))
        } else {
            0.0
        }
    }

    /// Named damage multipliers from growth and build.
    pub fn damage_sources(&self) -> [(&'static str, f32); 8] {
        [
            ("Ship", crate::sim::ships::damage_mult(self)),
            ("Level", level_damage_mult(self.level)),
            ("Items", self.items.stats.value(crate::sim::items::Stat::Damage)),
            ("Power Core", 1.0 + CORE_POWER * self.core_rank("core_power")),
            (
                "Damage Surge",
                1.0 + SURGE_DAMAGE[self.player.surge_damage.tier_at(self.time)],
            ),
            ("Slipstream", 1.0 + self.slipstream_bonus()),
            (
                "Reaper Protocol",
                1.0 + REAPER_PER_KILL * self.evolution.reaper_stacks() as f32,
            ),
            ("Doctrine", self.doctrine_damage()),
        ]
    }

    /// Multiplier on fire speed from cores and surges.
    pub fn cadence_mult(&self) -> f32 {
        1.0 + CORE_CADENCE * self.core_rank("core_cadence")
            + SURGE_FIRE[self.player.surge_fire.tier_at(self.time)]
    }

    pub fn power_speed_mult(&self) -> f32 {
        1.0 + CORE_SPEED * self.core_rank("core_thruster")
            + SURGE_SPEED[self.player.surge_speed.tier_at(self.time)]
    }

    pub fn core_crit_chance(&self) -> f32 {
        CORE_CRIT_CHANCE * self.core_rank("core_precision")
    }

    pub fn core_crit_mult(&self) -> f32 {
        CORE_CRIT_MULT * self.core_rank("core_precision")
    }

    pub fn core_dash_mult(&self) -> f32 {
        1.0 - CORE_DASH * self.core_rank("core_thruster")
    }

    pub fn stat_sheet(&self) -> StatSheet {
        let weapon = &self.player.current_weapon;
        let mark = self.weapon_mark();
        let hit_damage = self.gun_hit(weapon);
        let interval = self.gun_interval(weapon);
        let crit_chance = self.total_weapon_crit_chance(weapon.crit_chance);
        let crit_mult = weapon.crit_mult + self.effective_crit_mult() + self.crit_overflow(weapon);
        let twins = if weapon.projectile_type == "mortar" {
            0
        } else {
            self.mutations.stacks_of("twin_barrels") as usize
        };
        let mut damage_sources: Vec<(&'static str, f32)> = self
            .damage_sources()
            .into_iter()
            .chain([
                ("Boon", self.temp_mods.damage),
                ("Mutator", self.rules.player_damage_mult),
                ("Weapon Mark", mastery_mult(mark)),
                ("Gun Family", self.gun_mult(weapon) / mastery_mult(mark) / self.fire_overflow(weapon)),
                ("Spare Fire Rate", self.fire_overflow(weapon)),
            ])
            .filter(|(_, mult)| (mult - 1.0).abs() > 0.001)
            .collect();
        damage_sources.shrink_to_fit();
        StatSheet {
            level: self.level,
            weapon: weapon.name.clone(),
            weapon_mark: mark,
            hit_damage,
            projectiles: weapon.projectile_count + twins,
            shots_per_second: 1.0 / interval,
            crit_chance,
            crit_mult,
            gun_dps: self.dps_of(weapon),
            max_hull: self.player.max_hp,
            speed: self.effective_player_speed(),
            dash_seconds: crate::sim::config::DASH_COOLDOWN
                * self.dash_cd_difficulty
                * self.effective_dash_cd_mult(),
            damage_sources,
        }
    }
}
