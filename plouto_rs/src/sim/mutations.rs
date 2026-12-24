use std::collections::BTreeMap;
use std::f32::consts::TAU;

use crate::sim::math::Vec2;
use crate::sim::power::{is_milestone, CORE_MAX_RANK};
use crate::sim::rng::SimRng;

pub const MUTATION_MAX_STACKS: u8 = 3;
pub const SYNERGY_THRESHOLD: u8 = 2;
pub const CHAIN_ARC_CHANCE: [f32; 4] = [0.0, 0.25, 0.45, 0.65];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MutationTag {
    Ballistic,
    Volt,
    Kinetic,
    Drone,
    Core,
}

impl MutationTag {
    pub fn label(self) -> &'static str {
        match self {
            MutationTag::Ballistic => "BALLISTIC",
            MutationTag::Volt => "VOLT",
            MutationTag::Kinetic => "KINETIC",
            MutationTag::Drone => "DRONE",
            MutationTag::Core => "CORE",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            MutationTag::Ballistic => [255, 198, 108],
            MutationTag::Volt => [110, 232, 255],
            MutationTag::Kinetic => [155, 255, 165],
            MutationTag::Drone => [210, 155, 255],
            MutationTag::Core => [255, 214, 140],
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
        desc: "+1 pierce per stack; +20% damage per enemy pierced, up to 4.",
        tag: MutationTag::Ballistic,
        accent: [255, 168, 118],
    },
    MutationDef {
        key: "shock_nova",
        title: "Pulse Nova",
        desc: "Every 6/5/4 kills: a shockwave damages, stuns and reflects shots.",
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
        desc: "+15/28/40% faster fire cadence.",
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
        desc: "+20% Ultra damage and +15% Ultra charge per stack.",
        tag: MutationTag::Drone,
        accent: [255, 150, 218],
    },
    MutationDef {
        key: "executioner",
        title: "Executioner",
        desc: "Hits deal more damage to enemies below 35% hull (half as much bonus on bosses).",
        tag: MutationTag::Ballistic,
        accent: [255, 128, 128],
    },
    MutationDef {
        key: "slipstream",
        title: "Slipstream",
        desc: "Dashing raises all your damage for 2.5 seconds.",
        tag: MutationTag::Kinetic,
        accent: [140, 255, 235],
    },
    MutationDef {
        key: "cryo_rounds",
        title: "Cryo Rounds",
        desc: "Gun hits slow enemies. Chilled bosses take more damage instead.",
        tag: MutationTag::Volt,
        accent: [160, 225, 255],
    },
    MutationDef {
        key: "stormcaller",
        title: "Stormcaller",
        desc: "Critical hits call a lightning strike that damages everything nearby.",
        tag: MutationTag::Volt,
        accent: [175, 170, 255],
    },
    MutationDef {
        key: "aegis_weave",
        title: "Aegis Weave",
        desc: "Shield regrows after 4 seconds without being hit.",
        tag: MutationTag::Drone,
        accent: [130, 205, 255],
    },
    MutationDef {
        key: "scavenger",
        title: "Scavenger",
        desc: "Power-ups last longer and drop more often.",
        tag: MutationTag::Drone,
        accent: [205, 235, 120],
    },
];

const fn core(
    key: &'static str,
    title: &'static str,
    desc: &'static str,
    accent: [u8; 3],
) -> MutationDef {
    MutationDef {
        key,
        title,
        desc,
        tag: MutationTag::Core,
        accent,
    }
}

/// Plain stat upgrades. One is in almost every draft, so a level is never wasted.
pub const CORES: &[MutationDef] = &[
    core("core_power", "Power Core", "All your damage goes up.", [255, 120, 105]),
    core("core_cadence", "Cadence Core", "Every weapon fires faster.", [255, 228, 110]),
    core("core_precision", "Precision Core", "More critical hits, and they hurt more.", [255, 190, 90]),
    core("core_hull", "Hull Core", "Raises max hull and repairs the same amount now.", [125, 240, 150]),
    core("core_thruster", "Thruster Core", "Move faster and recharge Dash sooner.", [110, 190, 255]),
    core("core_barrier", "Barrier Core", "Gain shield at the start of every wave.", [110, 225, 245]),
];

/// How many levels one card gives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rarity {
    #[default]
    Common,
    Rare,
    Epic,
}

impl Rarity {
    pub fn levels(self) -> u8 {
        self as u8 + 1
    }

    pub fn label(self) -> &'static str {
        match self {
            Rarity::Common => "COMMON",
            Rarity::Rare => "RARE",
            Rarity::Epic => "EPIC",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Rarity::Common => [168, 186, 212],
            Rarity::Rare => [96, 176, 255],
            Rarity::Epic => [214, 128, 255],
        }
    }

    /// Better cards become more common as the run goes on. Milestones never give Commons.
    fn roll(level: i32, rng: &mut SimRng) -> Self {
        let lv = level.max(1) as f32;
        let milestone = is_milestone(level);
        let epic = (0.03 + 0.003 * lv).min(0.12) * if milestone { 2.5 } else { 1.0 };
        let rare = (0.18 + 0.006 * lv).min(0.36);
        let r = rng.f32();
        if r < epic {
            Rarity::Epic
        } else if milestone || r < epic + rare {
            Rarity::Rare
        } else {
            Rarity::Common
        }
    }

    /// Drops to what still fits when a card is close to its maximum.
    pub(crate) fn capped(self, room: u8) -> Self {
        match room {
            0 | 1 => Rarity::Common,
            2 => self.min(Rarity::Rare),
            _ => self,
        }
    }
}

/// A mutation evolution: `base` at max stacks plus at least one `catalyst` stack.
#[derive(Debug, Clone, Copy)]
pub struct EvolutionDef {
    pub def: MutationDef,
    pub base: &'static str,
    pub catalyst: &'static str,
}

pub const EVOLUTIONS: &[EvolutionDef] = &[
    EvolutionDef {
        def: MutationDef {
            key: "evo_storm_lattice",
            title: "Storm Lattice",
            desc: "Bolts strike the 5 nearest foes every 2.2 s.",
            tag: MutationTag::Volt,
            accent: [150, 245, 255],
        },
        base: "chain_arc",
        catalyst: "shock_nova",
    },
    EvolutionDef {
        def: MutationDef {
            key: "evo_bullet_tempest",
            title: "Bullet Tempest",
            desc: "Every 12th shot also fires a 14-way ring.",
            tag: MutationTag::Ballistic,
            accent: [255, 214, 140],
        },
        base: "twin_barrels",
        catalyst: "rapid_overclock",
    },
    EvolutionDef {
        def: MutationDef {
            key: "evo_solar_halo",
            title: "Solar Halo",
            desc: "A solar pulse every 1.5 s burns nearby foes and clears bullets.",
            tag: MutationTag::Kinetic,
            accent: [255, 230, 130],
        },
        base: "orbit_blades",
        catalyst: "volatile_kills",
    },
    EvolutionDef {
        def: MutationDef {
            key: "evo_singularity_lance",
            title: "Singularity Lance",
            desc: "Every 7th shot becomes a piercing slow bolt of huge damage.",
            tag: MutationTag::Ballistic,
            accent: [255, 180, 150],
        },
        base: "piercing_core",
        catalyst: "ricochet_split",
    },
    EvolutionDef {
        def: MutationDef {
            key: "evo_swarm_carrier",
            title: "Swarm Carrier",
            desc: "Every 3 s launches 5 homing micro missiles.",
            tag: MutationTag::Drone,
            accent: [235, 180, 255],
        },
        base: "mini_drone",
        catalyst: "ultra_dynamo",
    },
    EvolutionDef {
        def: MutationDef {
            key: "evo_phantom_drive",
            title: "Phantom Drive",
            desc: "Dash afterimages detonate 0.45 s later.",
            tag: MutationTag::Kinetic,
            accent: [185, 255, 215],
        },
        base: "dash_missiles",
        catalyst: "magnet_surge",
    },
    EvolutionDef {
        def: MutationDef {
            key: "evo_absolute_zero",
            title: "Absolute Zero",
            desc: "Every 5 s, freezes nearby enemies for 0.9 s and chills bosses.",
            tag: MutationTag::Volt,
            accent: [190, 240, 255],
        },
        base: "cryo_rounds",
        catalyst: "aegis_weave",
    },
    EvolutionDef {
        def: MutationDef {
            key: "evo_reaper_protocol",
            title: "Reaper Protocol",
            desc: "Each kill adds 3% damage for 5 s, up to 45%.",
            tag: MutationTag::Ballistic,
            accent: [255, 110, 130],
        },
        base: "executioner",
        catalyst: "slipstream",
    },
];

pub fn mutation_def(key: &str) -> Option<&'static MutationDef> {
    MUTATIONS
        .iter()
        .chain(CORES)
        .chain(EVOLUTIONS.iter().map(|e| &e.def))
        .find(|m| m.key == key)
}

pub fn evolution_def(key: &str) -> Option<&'static EvolutionDef> {
    EVOLUTIONS.iter().find(|e| e.def.key == key)
}

/// Base at max stacks and catalyst owned, and the evolution not taken yet.
/// Highest level of a card: evolutions 1, mutations 3, cores 10.
pub fn max_stacks(key: &str) -> u8 {
    if evolution_def(key).is_some() {
        1
    } else if CORES.iter().any(|c| c.key == key) {
        CORE_MAX_RANK
    } else {
        MUTATION_MAX_STACKS
    }
}

pub fn evolution_available(mutations: &MutationState, evo: &EvolutionDef) -> bool {
    mutations.stacks_of(evo.def.key) == 0
        && mutations.stacks_of(evo.base) >= MUTATION_MAX_STACKS
        && mutations.stacks_of(evo.catalyst) >= 1
}

#[derive(Debug, Clone, Default)]
pub struct MutationOffer {
    pub options: Vec<&'static MutationDef>,
    /// Rarity of each option, in the same order.
    pub rarities: Vec<Rarity>,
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
        let cap = max_stacks(key);
        let entry = self.stacks.entry(key.to_string()).or_insert(0);
        *entry = (*entry + 1).min(cap);
        *entry
    }

    pub fn total_stacks(&self) -> u32 {
        self.stacks.values().map(|&v| v as u32).sum()
    }

    pub fn tag_count(&self, tag: MutationTag) -> u8 {
        let mutations = MUTATIONS
            .iter()
            .filter(|m| m.tag == tag && self.stacks_of(m.key) > 0)
            .count();
        let evolutions = EVOLUTIONS
            .iter()
            .filter(|e| e.def.tag == tag && self.stacks_of(e.def.key) > 0)
            .count();
        (mutations + evolutions) as u8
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
            1 => 1.15,
            2 => 1.30,
            _ => 1.50,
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
/// XP needed to leave `level`. Gentle enough for about 33 levels in a 40-wave run.
pub fn xp_threshold_for_level(level: i32) -> i32 {
    let lv = (level - 1).max(0);
    60 + lv * 14 + lv * lv * 7 / 10
}

pub fn enemy_xp_value(behavior: &str, is_elite: bool, double_elites: bool) -> i32 {
    if behavior.starts_with("boss_") {
        return 120;
    }
    let base = match behavior {
        "swarm" => 6,
        "chaser" | "ranged" | "flyer" => 12,
        "charger" | "spitter" | "engineer" | "bomber" | "sniper" | "sentinel" => 16,
        "tank" => 22,
        "splitter" => 20,
        "shard" => 4,
        "tether" => 16,
        "burrower" => 18,
        "harvester" => 20,
        "conductor" => 24,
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

/// Deterministically pick three cards: ready evolutions first, then mutations biased toward owned
/// tags, with the last free slot kept for a core.
pub fn roll_mutation_offer(
    mutations: &MutationState,
    level: i32,
    rng: &mut SimRng,
) -> Option<MutationOffer> {
    const SLOTS: usize = 3;
    let mut options: Vec<&'static MutationDef> = EVOLUTIONS
        .iter()
        .filter(|evo| evolution_available(mutations, evo))
        .take(SLOTS)
        .map(|evo| &evo.def)
        .collect();
    let open = |defs: &'static [MutationDef]| -> Vec<&'static MutationDef> {
        defs.iter()
            .filter(|m| mutations.stacks_of(m.key) < max_stacks(m.key))
            .collect()
    };
    let mut pool = open(MUTATIONS);
    let mut cores = open(CORES);
    let core_slots = usize::from(!cores.is_empty());
    while options.len() + core_slots < SLOTS && !pool.is_empty() {
        let weights: Vec<f32> = pool
            .iter()
            .map(|m| {
                let owned = mutations.stacks_of(m.key);
                1.0 + if owned > 0 { 0.6 } else { 0.0 } + mutations.tag_count(m.tag) as f32 * 0.25
            })
            .collect();
        options.push(pool.remove(rng.weighted_index(&weights)));
    }
    while options.len() < SLOTS && !cores.is_empty() {
        options.push(cores.remove(rng.index(cores.len())));
    }
    while options.len() < SLOTS && !pool.is_empty() {
        options.push(pool.remove(rng.index(pool.len())));
    }
    if options.is_empty() {
        return None;
    }
    let rarities = options
        .iter()
        .map(|m| Rarity::roll(level, rng).capped(max_stacks(m.key) - mutations.stacks_of(m.key)))
        .collect();
    Some(MutationOffer {
        options,
        rarities,
        triggered_level: level,
    })
}

/// What a card gives in total at one level, for "now" and "next" lines. Empty at level 0.
pub fn level_effect(key: &str, level: u8) -> String {
    use crate::sim::power as p;
    if level == 0 {
        return String::new();
    }
    let i = level.min(3) as usize;
    let n = level as i32;
    let pct = |v: f32| (v * 100.0).round() as i32;
    match key {
        "twin_barrels" => format!("+{n} bolt{}", if n == 1 { "" } else { "s" }),
        "chain_arc" => format!("{}% chance to arc", pct(CHAIN_ARC_CHANCE[i])),
        "dash_missiles" => format!("{} rockets per Dash", n + 1),
        "ricochet_split" => format!("+{n} bounce{}", if n == 1 { "" } else { "s" }),
        "orbit_blades" => format!("{n} blade{}", if n == 1 { "" } else { "s" }),
        "piercing_core" => format!("+{n} pierce"),
        "shock_nova" => format!("Nova every {} kills", 7 - n),
        "magnet_surge" => format!("+{} reach, +{}% XP", 55 * n, 12 * n),
        "rapid_overclock" => format!("{}% faster fire", [0, 15, 28, 40][i]),
        "volatile_kills" => format!("{}% damage blast", pct((0.25 + 0.15 * n as f32) * 1.45)),
        "mini_drone" => format!("{:.1} shots per second", [0.0, 1.0 / 0.62, 1.0 / 0.44, 1.0 / 0.30][i]),
        "ultra_dynamo" => format!("+{}% Ultra damage", 20 * n),
        "executioner" => format!("+{}% to weak targets", pct(p::EXECUTE_BONUS[i])),
        "slipstream" => format!("+{}% after a Dash", pct(p::SLIPSTREAM_BONUS[i])),
        "cryo_rounds" => format!("{}% slower", pct(p::CHILL_SLOW[i])),
        "stormcaller" => format!("{}% damage strike", pct(p::STORMCALLER_DAMAGE[i])),
        "aegis_weave" => format!("Regrows to {} shield", p::WEAVE_CAP[i]),
        "scavenger" => format!("+{}% time, +{}% drops", pct(p::SCAVENGER_TIME[i]), pct(p::SCAVENGER_DROPS[i])),
        "core_power" => format!("+{}% damage", pct(p::CORE_POWER * n as f32)),
        "core_cadence" => format!("+{}% fire rate", pct(p::CORE_CADENCE * n as f32)),
        "core_precision" => format!(
            "+{}% crit, +{:.2}x",
            pct(p::CORE_CRIT_CHANCE * n as f32),
            p::CORE_CRIT_MULT * n as f32
        ),
        "core_hull" => format!("+{} max hull", p::CORE_HULL * n),
        "core_thruster" => format!("+{}% speed, -{}% Dash wait", pct(p::CORE_SPEED * n as f32), pct(p::CORE_DASH * n as f32)),
        "core_barrier" => format!("+{} shield per wave", p::CORE_BARRIER * n),
        _ => String::new(),
    }
}

pub fn synergy_desc(tag: MutationTag) -> &'static str {
    match tag {
        MutationTag::Ballistic => "+15% bolt speed & +10% crit dmg",
        MutationTag::Volt => "+20% arc / nova / blast power",
        MutationTag::Kinetic => "-15% dash CD & +10% speed",
        MutationTag::Drone => "+25% wingman rate & +15% Ultra charge",
        MutationTag::Core => "",
    }
}
