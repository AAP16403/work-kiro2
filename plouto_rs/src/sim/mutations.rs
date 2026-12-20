use std::collections::BTreeMap;
use std::f32::consts::TAU;

use crate::sim::math::Vec2;
use crate::sim::rng::SimRng;

pub const MUTATION_MAX_STACKS: u8 = 3;
pub const SYNERGY_THRESHOLD: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MutationTag {
    Ballistic,
    Volt,
    Kinetic,
    Drone,
}

impl MutationTag {
    pub fn label(self) -> &'static str {
        match self {
            MutationTag::Ballistic => "BALLISTIC",
            MutationTag::Volt => "VOLT",
            MutationTag::Kinetic => "KINETIC",
            MutationTag::Drone => "DRONE",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            MutationTag::Ballistic => [255, 198, 108],
            MutationTag::Volt => [110, 232, 255],
            MutationTag::Kinetic => [155, 255, 165],
            MutationTag::Drone => [210, 155, 255],
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MutationDef {
    pub key: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub tag: MutationTag,
    pub accent: [u8; 3],
}

pub const MUTATIONS: &[MutationDef] = &[
    MutationDef {
        key: "twin_barrels",
        title: "Twin Barrels",
        desc: "+1 extra angled bolt per stack on every shot.",
        tag: MutationTag::Ballistic,
        accent: [255, 200, 105],
    },
    MutationDef {
        key: "chain_arc",
        title: "Arc Conduit",
        desc: "Hits can chain lightning to nearby foes (100% on crit).",
        tag: MutationTag::Volt,
        accent: [105, 235, 255],
    },
    MutationDef {
        key: "dash_missiles",
        title: "Phase Missiles",
        desc: "Dashing launches 2/3/4 homing micro-rockets.",
        tag: MutationTag::Kinetic,
        accent: [130, 255, 185],
    },
    MutationDef {
        key: "ricochet_split",
        title: "Prism Split",
        desc: "+1 wall bounce per stack; first bounce splits in two.",
        tag: MutationTag::Ballistic,
        accent: [255, 224, 130],
    },
    MutationDef {
        key: "orbit_blades",
        title: "Orbital Blades",
        desc: "1/2/3 plasma orbs orbit you, slicing foes and bullets.",
        tag: MutationTag::Kinetic,
        accent: [165, 255, 150],
    },
    MutationDef {
        key: "piercing_core",
        title: "Rail Core",
        desc: "+1 pierce per stack; +20% damage per enemy pierced.",
        tag: MutationTag::Ballistic,
        accent: [255, 168, 118],
    },
    MutationDef {
        key: "shock_nova",
        title: "Pulse Nova",
        desc: "Every 6/5/4 kills triggers a knockback shockwave.",
        tag: MutationTag::Volt,
        accent: [118, 205, 255],
    },
    MutationDef {
        key: "magnet_surge",
        title: "Tractor Core",
        desc: "+55 magnet, +12% XP per stack, +10 shield on level-up.",
        tag: MutationTag::Drone,
        accent: [195, 162, 255],
    },
    MutationDef {
        key: "rapid_overclock",
        title: "Hair Trigger",
        desc: "+15/28/40% faster fire cadence and tighter recoil.",
        tag: MutationTag::Kinetic,
        accent: [120, 245, 210],
    },
    MutationDef {
        key: "volatile_kills",
        title: "Detonator",
        desc: "Killed foes detonate in a safe chain AoE blast.",
        tag: MutationTag::Volt,
        accent: [255, 140, 105],
    },
    MutationDef {
        key: "mini_drone",
        title: "Wingman Pod",
        desc: "Permanent orbiting drone escorts you and auto-fires.",
        tag: MutationTag::Drone,
        accent: [222, 152, 255],
    },
    MutationDef {
        key: "ultra_dynamo",
        title: "Core Dynamo",
        desc: "Kills and Overdrive charge Ultra; +20% Ultra dmg/stack.",
        tag: MutationTag::Drone,
        accent: [255, 150, 218],
    },
];

pub fn mutation_def(key: &str) -> Option<&'static MutationDef> {
    MUTATIONS.iter().find(|m| m.key == key)
}

#[derive(Debug, Clone, Default)]
pub struct MutationOffer {
    pub options: Vec<&'static MutationDef>,
    pub triggered_level: i32,
}

/// Deterministic, replay-hashed collection of owned mutation stacks and runtime counters.
#[derive(Debug, Clone, Default)]
pub struct MutationState {
    pub stacks: BTreeMap<String, u8>,
    pub blade_angle: f32,
    pub wingman_angle: f32,
    pub wingman_cd: f32,
    pub blade_hit_cds: BTreeMap<u64, f32>,
}

impl MutationState {
    pub fn stacks_of(&self, key: &str) -> u8 {
        self.stacks.get(key).copied().unwrap_or(0)
    }

    pub fn add_stack(&mut self, key: &str) -> u8 {
        if mutation_def(key).is_none() {
            return 0;
        }
        let entry = self.stacks.entry(key.to_string()).or_insert(0);
        *entry = (*entry + 1).min(MUTATION_MAX_STACKS);
        *entry
    }

    pub fn total_stacks(&self) -> u32 {
        self.stacks.values().map(|&v| v as u32).sum()
    }

    pub fn tag_count(&self, tag: MutationTag) -> u8 {
        MUTATIONS
            .iter()
            .filter(|m| m.tag == tag && self.stacks_of(m.key) > 0)
            .count() as u8
    }

    pub fn has_synergy(&self, tag: MutationTag) -> bool {
        self.tag_count(tag) >= SYNERGY_THRESHOLD
    }

    pub fn active_synergies(&self) -> Vec<MutationTag> {
        [
            MutationTag::Ballistic,
            MutationTag::Volt,
            MutationTag::Kinetic,
            MutationTag::Drone,
        ]
        .into_iter()
        .filter(|&tag| self.has_synergy(tag))
        .collect()
    }

    pub fn fire_interval_mult(&self) -> f32 {
        match self.stacks_of("rapid_overclock") {
            0 => 1.0,
            1 => 0.87,
            2 => 0.78,
            _ => 0.71,
        }
    }

    pub fn projectile_speed_mult(&self) -> f32 {
        if self.has_synergy(MutationTag::Ballistic) {
            1.15
        } else {
            1.0
        }
    }

    pub fn crit_mult_bonus(&self) -> f32 {
        if self.has_synergy(MutationTag::Ballistic) {
            0.10
        } else {
            0.0
        }
    }

    pub fn dash_cd_mult(&self) -> f32 {
        if self.has_synergy(MutationTag::Kinetic) {
            0.85
        } else {
            1.0
        }
    }

    pub fn move_speed_mult(&self) -> f32 {
        if self.has_synergy(MutationTag::Kinetic) {
            1.10
        } else {
            1.0
        }
    }

    pub fn volt_mult(&self) -> f32 {
        if self.has_synergy(MutationTag::Volt) {
            1.20
        } else {
            1.0
        }
    }

    pub fn magnet_bonus(&self) -> f32 {
        (self.stacks_of("magnet_surge") as f32) * 55.0
    }

    pub fn xp_mult(&self) -> f32 {
        1.0 + (self.stacks_of("magnet_surge") as f32) * 0.12
    }

    pub fn extra_bounces(&self) -> i32 {
        self.stacks_of("ricochet_split") as i32
    }

    pub fn extra_pierce(&self) -> i32 {
        self.stacks_of("piercing_core") as i32
    }

    pub fn ultra_damage_mult(&self) -> f32 {
        1.0 + (self.stacks_of("ultra_dynamo") as f32) * 0.20
    }

    pub fn ultra_charge_mult(&self) -> f32 {
        let base = if self.has_synergy(MutationTag::Drone) {
            1.15
        } else {
            1.0
        };
        let dynamo = match self.stacks_of("ultra_dynamo") {
            0 => 1.0,
            1 => 1.25,
            2 => 1.55,
            _ => 1.90,
        };
        base * dynamo
    }

    pub fn wingman_fire_interval(&self) -> Option<f32> {
        let s = self.stacks_of("mini_drone");
        if s == 0 {
            return None;
        }
        let base = match s {
            1 => 0.62,
            2 => 0.44,
            _ => 0.30,
        };
        let syn = if self.has_synergy(MutationTag::Drone) {
            0.80
        } else {
            1.0
        };
        Some(base * syn)
    }

    pub fn wingman_world_pos(&self, player_pos: Vec2) -> Option<Vec2> {
        if self.stacks_of("mini_drone") == 0 {
            return None;
        }
        Some(
            player_pos
                + Vec2::new(
                    self.wingman_angle.cos() * 42.0,
                    self.wingman_angle.sin() * 42.0,
                ),
        )
    }

    pub fn orbit_blade_positions(&self, player_pos: Vec2) -> Vec<Vec2> {
        let count = self.stacks_of("orbit_blades") as usize;
        if count == 0 {
            return Vec::new();
        }
        let orbit_r = 56.0;
        (0..count)
            .map(|i| {
                let ang = self.blade_angle + (i as f32) * (TAU / count as f32);
                player_pos + Vec2::new(ang.cos() * orbit_r, ang.sin() * orbit_r)
            })
            .collect()
    }

    pub fn tick_orbits(&mut self, dt: f32) {
        if self.stacks_of("orbit_blades") > 0 {
            self.blade_angle = (self.blade_angle + dt * 3.4).rem_euclid(TAU);
        }
        if self.stacks_of("mini_drone") > 0 {
            self.wingman_angle = (self.wingman_angle + dt * 2.1).rem_euclid(TAU);
        }
        self.wingman_cd = (self.wingman_cd - dt).max(0.0);
        self.blade_hit_cds.retain(|_, cd| {
            *cd -= dt;
            *cd > 0.0
        });
    }
}

/// XP threshold for advancing from `level` to `level + 1`.
/// Level 1 -> 2 costs 60 XP (~5 kills in Wave 1) so the first build-defining draft lands fast.
pub fn xp_threshold_for_level(level: i32) -> i32 {
    let lv = (level - 1).max(0);
    60 + lv * 45 + lv * lv * 10
}

pub fn enemy_xp_value(behavior: &str, is_elite: bool, double_elites: bool) -> i32 {
    if behavior.starts_with("boss_") {
        return 120;
    }
    let base = match behavior {
        "swarm" => 6,
        "chaser" | "ranged" | "flyer" => 12,
        "charger" | "spitter" | "engineer" | "bomber" | "sniper" => 16,
        "tank" => 22,
        "egg_sac" => 14,
        _ => 10,
    };
    if is_elite {
        let mult = if double_elites { 4.0 } else { 2.2 };
        ((base as f32) * mult).round() as i32
    } else {
        base
    }
}

pub fn ultra_capacitor_cost(dynamo_stacks: u8) -> f32 {
    match dynamo_stacks {
        0 => 42.0,
        1 => 26.0,
        2 => 20.0,
        _ => 14.0,
    }
}

/// Deterministically pick up to 3 distinct un-maxed mutations, slightly biasing toward owned tags.
pub fn roll_mutation_offer(
    mutations: &MutationState,
    level: i32,
    rng: &mut SimRng,
) -> Option<MutationOffer> {
    let mut pool: Vec<&'static MutationDef> = MUTATIONS
        .iter()
        .filter(|m| mutations.stacks_of(m.key) < MUTATION_MAX_STACKS)
        .collect();
    if pool.is_empty() {
        return None;
    }
    let mut picked = Vec::with_capacity(3.min(pool.len()));
    while picked.len() < 3 && !pool.is_empty() {
        let weights: Vec<f32> = pool
            .iter()
            .map(|m| {
                let owned = mutations.stacks_of(m.key);
                let tag_affinity = mutations.tag_count(m.tag);
                let w = 1.0 + if owned > 0 { 0.35 } else { 0.0 } + (tag_affinity as f32) * 0.25;
                w
            })
            .collect();
        let idx = rng.weighted_index(&weights);
        picked.push(pool.remove(idx));
    }
    Some(MutationOffer {
        options: picked,
        triggered_level: level,
    })
}

pub fn synergy_desc(tag: MutationTag) -> &'static str {
    match tag {
        MutationTag::Ballistic => "+15% bolt speed & +10% crit dmg",
        MutationTag::Volt => "+20% arc / nova / blast power",
        MutationTag::Kinetic => "-15% dash CD & +10% speed",
        MutationTag::Drone => "+25% wingman rate & +15% Ultra charge",
    }
}
