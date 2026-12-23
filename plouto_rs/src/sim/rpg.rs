use serde::{Deserialize, Serialize};

use crate::sim::config::{SHIELD_MAX, ULTRA_MAX_CHARGES_HARD_CAP};
use crate::sim::player::Player;
use crate::sim::rng::SimRng;
use crate::sim::weapons::PLAYER_FIRE_RATE_EFFECTIVE_FLOOR;

#[derive(Debug, Clone, Copy)]
pub struct TempRewardDef {
    pub key: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub duration: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct PermRewardDef {
    pub key: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveTempReward {
    pub key: String,
    pub waves_left: i32,
    pub duration: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct TempMods {
    pub damage: f32,
    pub speed: f32,
    pub fire_rate: f32,
    pub magnet: f32,
    pub incoming_damage: f32,
    pub ultra_cd: f32,
    pub crit_chance: f32,
    pub crit_mult: f32,
    pub boost_inf: bool,
    pub hostile_speed: f32,
    pub breach_rounds: bool,
    pub dash_screen: bool,
    pub hull_on_clear: i32,
    pub combo_grace: f32,
    pub ram_damage_mult: f32,
    pub weapon_time_mult: f32,
    pub ultra_cover: f32,
    pub shield_on_spawn: i32,
    pub dash_cd_mult: f32,
}

impl Default for TempMods {
    fn default() -> Self {
        Self {
            damage: 1.0,
            speed: 1.0,
            fire_rate: 1.0,
            magnet: 0.0,
            incoming_damage: 1.0,
            ultra_cd: 1.0,
            crit_chance: 0.0,
            crit_mult: 0.0,
            boost_inf: false,
            hostile_speed: 1.0,
            breach_rounds: false,
            dash_screen: false,
            hull_on_clear: 0,
            combo_grace: 0.0,
            ram_damage_mult: 1.0,
            weapon_time_mult: 1.0,
            ultra_cover: 0.0,
            shield_on_spawn: 0,
            dash_cd_mult: 1.0,
        }
    }
}

pub const TEMP_REWARD_POOL: &[TempRewardDef] = &[
    TempRewardDef {
        key: "temp_overdrive",
        title: "Overdrive",
        desc: "+28% damage.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_haste",
        title: "Haste Drive",
        desc: "+22% move speed.",
        duration: 3,
    },
    TempRewardDef {
        key: "temp_rapidfire",
        title: "Hot Trigger",
        desc: "Fire faster within each weapon's reload limit.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_magnet",
        title: "Magnet Core",
        desc: "Pull pickups from 80 units farther away.",
        duration: 3,
    },
    TempRewardDef {
        key: "temp_guard",
        title: "Aegis Skin",
        desc: "Take 18% less damage.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_ultra_flux",
        title: "Ultra Flux",
        desc: "Gain 1 Ultra charge. Ultra cooldown is 30% shorter.",
        duration: 3,
    },
    TempRewardDef {
        key: "temp_boost_overdrive",
        title: "Hyper Overdrive",
        desc: "Unlimited Boost and +25% move speed.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_crit_lens",
        title: "Targeting Optics",
        desc: "+25 percentage points to crit chance and +0.5x crit multiplier.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_cold_front",
        title: "Cold Front",
        desc: "Enemies and hostile projectiles run 14% slower.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_breach_rounds",
        title: "Breach Rounds",
        desc: "Direct gun hits bypass Tank armor and Warden fields.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_static_wake",
        title: "Static Wake",
        desc: "Each Dash clears nearby hostile shots where it ends.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_field_repairs",
        title: "Field Repairs",
        desc: "Repair up to 8 hull after each cleared wave.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_signal_lock",
        title: "Signal Lock",
        desc: "Your combo gets 1.25 extra seconds before it starts to decay.",
        duration: 3,
    },
    TempRewardDef {
        key: "temp_ramjet",
        title: "Ramjet",
        desc: "Boost rams deal 50% more damage.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_long_fuse",
        title: "Long Fuse",
        desc: "Weapons you pick up get 25% more time on their timer.",
        duration: 3,
    },
    TempRewardDef {
        key: "temp_flux_screen",
        title: "Flux Screen",
        desc: "Become invulnerable for 0.75 seconds when you fire Ultra.",
        duration: 3,
    },
    TempRewardDef {
        key: "temp_reserve_array",
        title: "Reserve Array",
        desc: "Gain up to 12 shield at the start of each wave.",
        duration: 2,
    },
    TempRewardDef {
        key: "temp_slipdrive",
        title: "Slipdrive",
        desc: "Dash recharge takes 30% less time.",
        duration: 2,
    },
];

pub const PERM_REWARD_POOL: &[PermRewardDef] = &[
    PermRewardDef {
        key: "perm_damage",
        title: "Core Damage",
        desc: "+1 base damage this run (about +10%)",
    },
    PermRewardDef {
        key: "perm_speed",
        title: "Servo Boost",
        desc: "+12 move speed this run",
    },
    PermRewardDef {
        key: "perm_hp",
        title: "Hull Plating",
        desc: "+15 max hull and restore up to 15 hull now",
    },
    PermRewardDef {
        key: "perm_fire",
        title: "Trigger Tuning",
        desc: "Fire 7% faster this run; explosive weapons keep their reload floors",
    },
    PermRewardDef {
        key: "perm_shield",
        title: "Shield Layer",
        desc: "+40 shield now",
    },
    PermRewardDef {
        key: "perm_ultra",
        title: "Ultra Charge",
        desc: "+1 Ultra charge now and +1 max (up to 4)",
    },
    PermRewardDef {
        key: "perm_dash",
        title: "Quick Dash",
        desc: "Dash recharges 15% faster this run",
    },
    PermRewardDef {
        key: "perm_double_dash",
        title: "Double Dash",
        desc: "+1 max dash charge and refill your dash stock",
    },
    PermRewardDef {
        key: "perm_boost_cap",
        title: "Boost Battery",
        desc: "+30 max Boost energy and restore up to 30 energy now",
    },
    PermRewardDef {
        key: "perm_crit",
        title: "Precision Calibration",
        desc: "+8% Crit Chance & +0.25x Crit Mult this run",
    },
    PermRewardDef {
        key: "relic_graviton",
        title: "Graviton Charm",
        desc: "Power-ups are pulled from much farther away",
    },
    PermRewardDef {
        key: "relic_soul_rivet",
        title: "Soul Rivet",
        desc: "Recover 6 hull after every wave clear",
    },
    PermRewardDef {
        key: "relic_phase_shard",
        title: "Phase Shard",
        desc: "Dash endings pulse nearby enemies for bonus damage",
    },
    PermRewardDef {
        key: "relic_aegis_relay",
        title: "Aegis Relay",
        desc: "Firing Ultra restores up to 35 shield",
    },
    PermRewardDef {
        key: "relic_deadeye",
        title: "Deadeye Lens",
        desc: "Direct gun hits deal +20% damage to non-boss enemies at 25% hull or less.",
    },
    PermRewardDef {
        key: "relic_vector_jets",
        title: "Vector Jets",
        desc: "Starting a Dash restores up to 16 Boost energy.",
    },
    PermRewardDef {
        key: "relic_counterweight",
        title: "Counterweight",
        desc: "Take 25% less contact damage.",
    },
    PermRewardDef {
        key: "relic_feedback_coil",
        title: "Feedback Coil",
        desc: "A Boost ram knocks 0.4 seconds off your current Dash recharge.",
    },
    PermRewardDef {
        key: "relic_impact_loom",
        title: "Impact Loom",
        desc: "When a hit breaks your shield, gain at least 0.65 seconds of cover.",
    },
    PermRewardDef {
        key: "relic_salvage_mesh",
        title: "Salvage Mesh",
        desc: "Weapon pickups also restore up to 10 shield.",
    },
    PermRewardDef {
        key: "relic_pulse_capacitor",
        title: "Pulse Capacitor",
        desc: "Firing Ultra refills your Boost energy and all Dash charges.",
    },
    PermRewardDef {
        key: "relic_rangefinder",
        title: "Rangefinder",
        desc: "Direct gun hits deal +15% damage when the target is 240 units or more from you.",
    },
    PermRewardDef {
        key: "relic_cold_start",
        title: "Cold Start",
        desc: "Refill 1 Dash charge at the start of each wave.",
    },
    PermRewardDef {
        key: "relic_bounty_mark",
        title: "Bounty Mark",
        desc: "Score 25% more points for credited elite kills.",
    },
];

pub const DASH_CD_FLOOR: f32 = 0.6;
pub const FIRE_RATE_FLOOR: f32 = PLAYER_FIRE_RATE_EFFECTIVE_FLOOR;

pub fn temp_reward_short_name(key: &str) -> Option<&'static str> {
    match key {
        "temp_overdrive" => Some("Overdrive"),
        "temp_haste" => Some("Haste"),
        "temp_rapidfire" => Some("Rapidfire"),
        "temp_magnet" => Some("Magnet"),
        "temp_guard" => Some("Guard"),
        "temp_ultra_flux" => Some("Ultra Flux"),
        "temp_boost_overdrive" => Some("Hyper Boost"),
        "temp_crit_lens" => Some("Optics"),
        _ => TEMP_REWARD_POOL
            .iter()
            .find(|reward| reward.key == key)
            .map(|reward| reward.title),
    }
}

pub fn perm_reward_short_name(key: &str) -> Option<&'static str> {
    match key {
        "perm_damage" => Some("Core Damage"),
        "perm_speed" => Some("Servo"),
        "perm_hp" => Some("Hull"),
        "perm_fire" => Some("Trigger"),
        "perm_shield" => Some("Shield"),
        "perm_ultra" => Some("Ultra+"),
        "perm_dash" => Some("Dash+"),
        "perm_double_dash" => Some("Dash^2"),
        "perm_boost_cap" => Some("Boost+"),
        "perm_crit" => Some("Crit+"),
        "relic_graviton" => Some("Graviton"),
        "relic_soul_rivet" => Some("Soul Rivet"),
        "relic_phase_shard" => Some("Phase Shard"),
        "relic_aegis_relay" => Some("Aegis Relay"),
        _ => PERM_REWARD_POOL
            .iter()
            .find(|reward| reward.key == key)
            .map(|reward| reward.title),
    }
}

pub fn reward_category(key: &str) -> &'static str {
    match key {
        "temp_overdrive" | "temp_rapidfire" | "temp_crit_lens" | "perm_damage" | "perm_fire"
        | "perm_crit" | "temp_breach_rounds" | "temp_ramjet" => "OFFENSE",
        "temp_haste"
        | "temp_boost_overdrive"
        | "temp_slipdrive"
        | "perm_speed"
        | "perm_dash"
        | "perm_double_dash"
        | "perm_boost_cap" => "MOBILITY",
        "temp_guard" | "perm_hp" | "perm_shield" | "temp_static_wake" | "temp_field_repairs"
        | "temp_reserve_array" => "DEFENSE",
        "temp_magnet" | "temp_cold_front" | "temp_signal_lock" | "temp_long_fuse" => "UTILITY",
        "temp_ultra_flux" | "temp_flux_screen" | "perm_ultra" => "ULTRA",
        _ if key.starts_with("relic_") => "RELIC",
        _ => "BOON",
    }
}

pub fn category_color(cat: &str) -> [u8; 3] {
    match cat {
        "OFFENSE" => [255, 116, 98],
        "MOBILITY" => [98, 196, 255],
        "DEFENSE" => [122, 228, 152],
        "UTILITY" => [255, 214, 110],
        "ULTRA" => [200, 142, 255],
        "RELIC" => [194, 132, 255],
        _ => [160, 176, 204],
    }
}

pub fn recompute_temp_mods(active: &[ActiveTempReward]) -> TempMods {
    let mut m = TempMods::default();
    for fx in active {
        match fx.key.as_str() {
            "temp_overdrive" => m.damage *= 1.28,
            "temp_haste" => m.speed *= 1.22,
            "temp_rapidfire" => m.fire_rate *= 0.78,
            "temp_magnet" => m.magnet += 80.0,
            "temp_guard" => m.incoming_damage *= 0.82,
            "temp_ultra_flux" => m.ultra_cd *= 0.7,
            "temp_boost_overdrive" => {
                m.speed *= 1.25;
                m.boost_inf = true;
            }
            "temp_crit_lens" => {
                m.crit_chance += 0.25;
                m.crit_mult += 0.50;
            }
            "temp_cold_front" => m.hostile_speed = 0.86,
            "temp_breach_rounds" => m.breach_rounds = true,
            "temp_static_wake" => m.dash_screen = true,
            "temp_field_repairs" => m.hull_on_clear = 8,
            "temp_signal_lock" => m.combo_grace = 1.25,
            "temp_ramjet" => m.ram_damage_mult = 1.50,
            "temp_long_fuse" => m.weapon_time_mult = 1.25,
            "temp_flux_screen" => m.ultra_cover = 0.75,
            "temp_reserve_array" => m.shield_on_spawn = 12,
            "temp_slipdrive" => m.dash_cd_mult = 0.70,
            _ => {}
        }
    }
    m
}

pub fn advance_temp_rewards(active: &mut Vec<ActiveTempReward>) {
    active.retain_mut(|fx| {
        fx.waves_left -= 1;
        fx.duration = fx.waves_left;
        fx.waves_left > 0
    });
}

pub fn apply_temp_reward(active: &mut Vec<ActiveTempReward>, key: &str, duration: i32) -> bool {
    let k = key.trim().to_ascii_lowercase();
    let Some(def) = TEMP_REWARD_POOL.iter().find(|reward| reward.key == k) else {
        return false;
    };
    let dur = duration.clamp(1, def.duration).min(def.duration);
    if let Some(existing) = active.iter_mut().find(|fx| fx.key == k) {
        existing.waves_left = existing.waves_left.max(dur);
        existing.duration = existing.waves_left;
        return true;
    }
    active.push(ActiveTempReward {
        key: k,
        waves_left: dur,
        duration: dur,
    });
    true
}

pub fn apply_perm_reward(
    player: &mut Player,
    run_perms: &mut Vec<String>,
    key: &str,
    dash_cd_mult: &mut f32,
) -> bool {
    let k = key.trim().to_ascii_lowercase();
    let applied = match k.as_str() {
        "perm_damage" => {
            player.damage += 1;
            true
        }
        "perm_speed" => {
            player.speed += 12.0;
            true
        }
        "perm_hp" => {
            player.max_hp += 15;
            player.hp = (player.hp + 15).min(player.max_hp);
            true
        }
        "perm_fire" => {
            if player.fire_rate <= FIRE_RATE_FLOOR {
                false
            } else {
                player.fire_rate = (player.fire_rate * 0.93).max(FIRE_RATE_FLOOR);
                true
            }
        }
        "perm_shield" => {
            player.shield = (player.shield + 40).min(SHIELD_MAX);
            true
        }
        "perm_ultra" => {
            player.ultra_max_charges =
                (player.ultra_max_charges + 1).min(ULTRA_MAX_CHARGES_HARD_CAP);
            player.ultra_charges = (player.ultra_charges + 1).min(player.ultra_max_charges);
            true
        }
        "perm_dash" => {
            *dash_cd_mult = (*dash_cd_mult * 0.85).max(DASH_CD_FLOOR);
            true
        }
        "perm_double_dash" => {
            player.dash_max_charges = (player.dash_max_charges + 1).min(2);
            player.dash_charges = player.dash_max_charges;
            true
        }
        "perm_boost_cap" => {
            player.boost_max_energy += 30.0;
            player.boost_energy = (player.boost_energy + 30.0).min(player.boost_max_energy);
            true
        }
        "perm_crit" => {
            player.crit_chance_bonus += 0.08;
            player.crit_mult_bonus += 0.25;
            true
        }
        _ if PERM_REWARD_POOL.iter().any(|reward| reward.key == k)
            && reward_category(&k) == "RELIC" =>
        {
            !has_relic(run_perms, &k)
        }
        _ => false,
    };

    if applied {
        run_perms.push(k);
    }
    applied
}

fn perm_is_noop(key: &str, player: &Player, dash_cd_mult: f32, run_perms: &[String]) -> bool {
    match key {
        "perm_dash" => dash_cd_mult <= DASH_CD_FLOOR,
        "perm_shield" => player.shield >= SHIELD_MAX,
        "perm_ultra" => player.ultra_max_charges >= ULTRA_MAX_CHARGES_HARD_CAP,
        "perm_double_dash" => player.dash_max_charges >= 2,
        "perm_fire" => player.fire_rate <= FIRE_RATE_FLOOR,
        _ if reward_category(key) == "RELIC" => has_relic(run_perms, key),
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn roll_boss_rewards(
    active_temp: &[ActiveTempReward],
    last_temp_key: &str,
    last_perm_key: &str,
    player: &Player,
    dash_cd_mult: f32,
    run_perms: &[String],
    pickups_enabled: bool,
    rng: &mut SimRng,
) -> (Vec<&'static TempRewardDef>, Vec<&'static PermRewardDef>) {
    let eligible_boons = TEMP_REWARD_POOL.iter().filter(|reward| {
        pickups_enabled || !matches!(reward.key, "temp_long_fuse" | "temp_magnet")
    });
    let mut temp_candidates: Vec<&'static TempRewardDef> = eligible_boons
        .clone()
        .filter(|x| !active_temp.iter().any(|a| a.key == x.key) && x.key != last_temp_key)
        .collect();
    if temp_candidates.len() < 3 {
        temp_candidates = eligible_boons
            .clone()
            .filter(|x| !active_temp.iter().any(|a| a.key == x.key))
            .collect();
        if temp_candidates.len() < 3 {
            temp_candidates = eligible_boons.collect();
        }
    }

    let perm_candidates: Vec<&'static PermRewardDef> = PERM_REWARD_POOL
        .iter()
        .filter(|reward| {
            pickups_enabled || !matches!(reward.key, "relic_graviton" | "relic_salvage_mesh")
        })
        .filter(|x| x.key != last_perm_key && !perm_is_noop(x.key, player, dash_cd_mult, run_perms))
        .collect();

    let temp_offer = category_balanced_draw(
        temp_candidates,
        3,
        rng,
        |reward| reward_category(reward.key),
        |reward| reward.key,
    );
    let perm_offer = category_balanced_draw(
        perm_candidates,
        3,
        rng,
        |reward| reward_category(reward.key),
        |reward| reward.key,
    );
    (temp_offer, perm_offer)
}

fn category_balanced_draw<T: Copy>(
    mut candidates: Vec<T>,
    count: usize,
    rng: &mut SimRng,
    category_of: impl Fn(T) -> &'static str,
    key_of: impl Fn(T) -> &'static str,
) -> Vec<T> {
    let mut categories: Vec<&'static str> = candidates.iter().copied().map(&category_of).collect();
    categories.sort_unstable();
    categories.dedup();
    rng.shuffle(&mut categories);
    // Make a unique relic part of the run draft when one is still available.
    if let Some(index) = categories.iter().position(|&category| category == "RELIC") {
        categories.swap(0, index);
    }

    let mut selected = Vec::with_capacity(count.min(candidates.len()));
    let mut selected_keys = Vec::with_capacity(count.min(candidates.len()));
    for category in categories.into_iter().take(count) {
        let mut group: Vec<T> = candidates
            .iter()
            .copied()
            .filter(|reward| category_of(*reward) == category)
            .collect();
        rng.shuffle(&mut group);
        if let Some(reward) = group.first().copied() {
            selected.push(reward);
            selected_keys.push(key_of(reward));
        }
    }

    if selected.len() < count {
        rng.shuffle(&mut candidates);
        for reward in candidates {
            if selected_keys.contains(&key_of(reward)) {
                continue;
            }
            selected.push(reward);
            selected_keys.push(key_of(reward));
            if selected.len() == count {
                break;
            }
        }
    }
    selected
}

pub fn format_temp_hud(active: &[ActiveTempReward]) -> String {
    let mut parts = Vec::new();
    for fx in active.iter().take(2) {
        if let Some(name) = temp_reward_short_name(&fx.key) {
            if fx.waves_left > 0 {
                parts.push(format!("{name}:{}", fx.waves_left));
            }
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("Temp {}", parts.join(", "))
    }
}

pub fn format_perm_hud(run_perms: &[String]) -> String {
    let mut stacks: Vec<(&'static str, usize)> = Vec::new();
    for key in run_perms {
        if reward_category(key) == "RELIC" {
            continue;
        }
        let Some(name) = perm_reward_short_name(key) else {
            continue;
        };
        if let Some((_, count)) = stacks.iter_mut().find(|(existing, _)| *existing == name) {
            *count += 1;
        } else {
            stacks.push((name, 1));
        }
    }
    if stacks.is_empty() {
        String::new()
    } else {
        let shown = stacks
            .into_iter()
            .map(|(name, count)| {
                if count > 1 {
                    format!("{name} x{count}")
                } else {
                    name.to_string()
                }
            })
            .collect::<Vec<_>>();
        format!("Build {}", shown.join(" · "))
    }
}

pub fn has_relic(run_perms: &[String], key: &str) -> bool {
    run_perms.iter().any(|owned| owned == key)
}

pub fn relic_rewards() -> impl Iterator<Item = &'static PermRewardDef> {
    PERM_REWARD_POOL
        .iter()
        .filter(|reward| reward_category(reward.key) == "RELIC")
}

pub fn format_relic_hud(run_perms: &[String]) -> String {
    let names: Vec<&str> = run_perms
        .iter()
        .filter(|key| reward_category(key) == "RELIC")
        .filter_map(|key| perm_reward_short_name(key))
        .collect();
    if names.is_empty() {
        String::new()
    } else {
        format!("Relics {}", names.join(", "))
    }
}
