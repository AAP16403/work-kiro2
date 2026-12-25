use std::collections::BTreeMap;

use crate::sim::config::{
    enemy_radius, ELITE_HP_MULT, ELITE_SHIELDED_HP_FRAC, ELITE_SPAWN_BASE_WAVE, ELITE_SPAWN_CHANCE,
    ELITE_SWIFT_SPEED_MULT, ULTRA_GUARANTEE_WAVE_GAP, ULTRA_KILL_BASE_CHANCE,
    ULTRA_KILL_PITY_THRESHOLD, ULTRA_SPAWN_MIN_WAVE, ULTRA_WAVE_SPAWN_BASE, ULTRA_WAVE_SPAWN_MAX,
    ULTRA_WAVE_SPAWN_PER_WAVE,
};
use crate::sim::drone::DRONE_DROP_SHARE;
use crate::sim::enemy::{boss_title, Enemy, EnemyRole};
use crate::sim::math::{clamp_entity_to_map, random_spawn_map_edge, Vec2};
use crate::sim::mutators::RunRules;
use crate::sim::powerup::PowerUp;
use crate::sim::rng::SimRng;
use crate::sim::squads::{muster, wrap_pi, EnemyCard, ENEMY_CARDS};
use crate::sim::waves;
use crate::sim::weapons::{
    get_upgrade_key_for_wave, milestone_weapon_key, weapon_drop_key, Weapon,
};

#[derive(Debug, Clone, Copy)]
pub struct DifficultyMods {
    pub spawn: f32,
    pub hp: f32,
    pub speed: f32,
    pub powerup: f32,
    pub boss_hp: f32,
    pub dash_cd: f32,
    pub max_enemies: usize,
}

pub fn difficulty_mods(difficulty: &str) -> DifficultyMods {
    match difficulty.to_ascii_lowercase().as_str() {
        "easy" => DifficultyMods {
            spawn: 0.85,
            hp: 0.88,
            speed: 0.92,
            powerup: 1.15,
            boss_hp: 0.85,
            dash_cd: 0.90,
            max_enemies: 10,
        },
        "hard" => DifficultyMods {
            spawn: 1.12,
            hp: 1.16,
            speed: 1.08,
            powerup: 0.90,
            boss_hp: 1.18,
            dash_cd: 1.12,
            max_enemies: 14,
        },
        _ => DifficultyMods {
            spawn: 1.0,
            hp: 1.0,
            speed: 1.0,
            powerup: 1.0,
            boss_hp: 1.0,
            dash_cd: 1.0,
            max_enemies: 12,
        },
    }
}

#[derive(Debug, Clone, Copy)]
struct EnemyStatProfile {
    hp_offset: f32,
    hp_mult: f32,
    speed_mult: f32,
    attack_mult: f32,
    boss_hp_mult: Option<f32>,
}

const DEFAULT_PROFILE: EnemyStatProfile = EnemyStatProfile {
    hp_offset: 0.0,
    hp_mult: 1.0,
    speed_mult: 1.0,
    attack_mult: 1.0,
    boss_hp_mult: None,
};

fn profile_for(behavior: &str) -> EnemyStatProfile {
    match behavior {
        "chaser" => EnemyStatProfile {
            speed_mult: 1.32,
            ..DEFAULT_PROFILE
        },
        "bomber" => EnemyStatProfile {
            hp_offset: -8.0,
            speed_mult: 1.2,
            ..DEFAULT_PROFILE
        },
        "ranged" => EnemyStatProfile {
            hp_offset: -5.0,
            speed_mult: 0.85,
            attack_mult: 1.2,
            ..DEFAULT_PROFILE
        },
        "charger" => EnemyStatProfile {
            hp_offset: 10.0,
            speed_mult: 1.05,
            attack_mult: 0.8,
            ..DEFAULT_PROFILE
        },
        "swarm" => EnemyStatProfile {
            hp_mult: 0.5,
            speed_mult: 1.45,
            attack_mult: 0.5,
            ..DEFAULT_PROFILE
        },
        "tank" => EnemyStatProfile {
            hp_mult: 2.0,
            speed_mult: 0.55,
            attack_mult: 0.9,
            ..DEFAULT_PROFILE
        },
        "sentinel" => EnemyStatProfile {
            hp_mult: 1.1,
            speed_mult: 0.8,
            ..DEFAULT_PROFILE
        },
        "splitter" => EnemyStatProfile {
            hp_mult: 1.6,
            speed_mult: 0.7,
            ..DEFAULT_PROFILE
        },
        "shard" => EnemyStatProfile {
            hp_mult: 0.3,
            speed_mult: 1.5,
            ..DEFAULT_PROFILE
        },
        "tether" => EnemyStatProfile {
            speed_mult: 1.15,
            ..DEFAULT_PROFILE
        },
        "burrower" => EnemyStatProfile {
            hp_mult: 1.2,
            speed_mult: 1.0,
            ..DEFAULT_PROFILE
        },
        "harvester" => EnemyStatProfile {
            speed_mult: 1.3,
            ..DEFAULT_PROFILE
        },
        "conductor" => EnemyStatProfile {
            hp_mult: 1.1,
            speed_mult: 0.8,
            ..DEFAULT_PROFILE
        },
        "spitter" => EnemyStatProfile {
            hp_offset: -3.0,
            speed_mult: 0.9,
            attack_mult: 1.5,
            ..DEFAULT_PROFILE
        },
        "flyer" => EnemyStatProfile {
            hp_offset: -7.0,
            speed_mult: 1.55,
            attack_mult: 0.7,
            ..DEFAULT_PROFILE
        },
        "engineer" => EnemyStatProfile {
            hp_offset: 6.0,
            speed_mult: 0.75,
            attack_mult: 1.1,
            ..DEFAULT_PROFILE
        },
        "sniper" => EnemyStatProfile {
            hp_offset: -10.0,
            speed_mult: 0.78,
            attack_mult: 1.15,
            ..DEFAULT_PROFILE
        },
        "egg_sac" => EnemyStatProfile {
            hp_offset: 3.0,
            speed_mult: 0.0,
            ..DEFAULT_PROFILE
        },
        "boss_thunder" => EnemyStatProfile {
            speed_mult: 0.92,
            attack_mult: 1.8,
            boss_hp_mult: Some(1.00),
            ..DEFAULT_PROFILE
        },
        "boss_laser" => EnemyStatProfile {
            speed_mult: 1.12,
            attack_mult: 1.8,
            boss_hp_mult: Some(0.96),
            ..DEFAULT_PROFILE
        },
        "boss_trapmaster" => EnemyStatProfile {
            speed_mult: 0.88,
            attack_mult: 1.7,
            boss_hp_mult: Some(1.02),
            ..DEFAULT_PROFILE
        },
        "boss_swarmqueen" => EnemyStatProfile {
            speed_mult: 0.98,
            attack_mult: 1.7,
            boss_hp_mult: Some(0.92),
            ..DEFAULT_PROFILE
        },
        "boss_brute" => EnemyStatProfile {
            speed_mult: 1.06,
            attack_mult: 1.9,
            boss_hp_mult: Some(1.08),
            ..DEFAULT_PROFILE
        },
        "boss_abyss_gaze" => EnemyStatProfile {
            speed_mult: 1.02,
            attack_mult: 2.05,
            boss_hp_mult: Some(1.04),
            ..DEFAULT_PROFILE
        },
        "boss_womb_core" => EnemyStatProfile {
            speed_mult: 0.94,
            attack_mult: 2.15,
            boss_hp_mult: Some(1.10),
            ..DEFAULT_PROFILE
        },
        "boss_eclipse_archon" => EnemyStatProfile {
            speed_mult: 1.10,
            attack_mult: 2.0,
            boss_hp_mult: Some(1.14),
            ..DEFAULT_PROFILE
        },
        _ => DEFAULT_PROFILE,
    }
}

/// Health added to keep pace with what the shop sells: a share per wave past the first visits.
pub const SHOP_BOSS_HP_PER_WAVE: f32 = 0.092;
pub const SHOP_HP_PER_WAVE: f32 = 0.110;

pub fn enemy_stats(behavior: &str, wave: i32, difficulty: &str) -> (i32, f32, f32) {
    let mods = difficulty_mods(difficulty);
    let w = wave.max(1) as f32;
    let prof = profile_for(behavior);
    let base_hp = 22.0 + w * 5.0 + w * w * 0.12;
    let base_speed = 55.0 + w * 2.0;
    let is_boss = behavior.starts_with("boss_");

    let mut hp = if is_boss {
        // Player damage multiplies over a run, so boss health climbs with the cube of the wave.
        // `examples/profile_progression.rs` measures the result. Past wave 45 it grows in a line.
        let c = w.min(45.0);
        let endless = (w - 45.0).max(0.0);
        let curve =
            900.0 + 130.0 * c + 6.0 * c * c + 0.45 * c * c * c + 3400.0 * endless;
        curve * prof.boss_hp_mult.unwrap_or(1.0)
    } else if behavior == "swarm" {
        (base_hp * prof.hp_mult + prof.hp_offset).max(8.0)
    } else {
        (base_hp + prof.hp_offset) * prof.hp_mult
    };

    let speed = base_speed * prof.speed_mult * mods.speed;
    let atk_mult = prof.attack_mult.clamp(0.5, 2.5);
    hp *= if is_boss { mods.boss_hp } else { mods.hp };
    let shop_rate = if is_boss {
        SHOP_BOSS_HP_PER_WAVE
    } else {
        SHOP_HP_PER_WAVE
    };
    let from = if is_boss { 5.0 } else { 10.0 };
    hp *= 1.0 + (w.min(45.0) - from).max(0.0) * shop_rate;
    ((hp.round() as i32).max(1), speed, atk_mult)
}

pub fn spawn_attack_cd_range(behavior: &str) -> (f32, f32) {
    if behavior.starts_with("boss_") {
        (0.6, 1.6)
    } else if behavior == "engineer" {
        (0.6, 1.4)
    } else if behavior == "sniper" {
        (1.0, 1.8)
    } else {
        (0.2, 1.0)
    }
}

/// Constructs a boss-summoned add with wave/difficulty stats, attack scaling, and initial cooldown.
pub fn make_summoned_enemy(
    id: u64,
    pos: Vec2,
    behavior: &str,
    wave: i32,
    difficulty: &str,
    rng: &mut SimRng,
) -> Enemy {
    let (hp, speed, attack_mult) = enemy_stats(behavior, wave, difficulty);
    let mut enemy = Enemy::new(id, pos, hp, speed, behavior);
    enemy.max_hp = hp;
    let (lo, hi) = spawn_attack_cd_range(behavior);
    enemy.attack_cd = rng.range_f32(lo, hi) / attack_mult.clamp(0.6, 1.6);
    enemy.ai.attack_mult = attack_mult;
    enemy
}

const INTRO: [&str; 5] = [
    "boss_thunder",
    "boss_laser",
    "boss_trapmaster",
    "boss_swarmqueen",
    "boss_brute",
];
const LATE: [&str; 3] = ["boss_abyss_gaze", "boss_womb_core", "boss_eclipse_archon"];

/// Only preview guaranteed encounters. Later rematches roll at spawn time.
pub fn scheduled_boss(wave: i32) -> Option<&'static str> {
    let interval = crate::sim::config::BOSS_WAVE_EVERY;
    if wave <= 0 || wave % interval != 0 {
        return None;
    }
    INTRO
        .iter()
        .chain(&LATE)
        .nth((wave / interval - 1) as usize)
        .copied()
}

pub fn get_boss_for_wave(wave: i32, rng: &mut SimRng) -> &'static str {
    let interval = crate::sim::config::BOSS_WAVE_EVERY;
    let idx = (wave / interval - 1).max(0) as usize;
    if let Some(boss) = scheduled_boss((idx as i32 + 1) * interval) {
        return boss;
    }
    if rng.f32() < 0.28 {
        let legacy_pool = &INTRO[2..];
        let pick = rng.index(legacy_pool.len());
        return legacy_pool[pick];
    }
    LATE[(idx - INTRO.len()) % LATE.len()]
}

/// A group of enemies that is unlocked and rolled together. Members and their shares come from
/// `squads::ENEMY_CARDS`.
#[derive(Debug, Clone, Copy)]
pub struct EnemyClass {
    pub key: &'static str,
    pub unlock_wave: i32,
    pub weight: f32,
}

const fn class(key: &'static str, unlock_wave: i32, weight: f32) -> EnemyClass {
    EnemyClass { key, unlock_wave, weight }
}

pub const ENEMY_CLASSES: &[EnemyClass] = &[
    class("frontline", 1, 3.0),
    class("gunline", 2, 2.2),
    class("explosive", 3, 1.6),
    class("swarmers", 4, 1.7),
    class("control", 6, 1.2),
    class("bruisers", 7, 1.0),
    class("pressure", 9, 1.3),
    class("marksmen", 8, 0.9),
    class("sentinels", 11, 0.8),
    class("mitosis", 13, 0.8),
    class("twins", 16, 0.8),
    class("burrow", 18, 0.8),
    class("harvest", 21, 0.6),
    class("maestro", 24, 0.6),
];

// Authored class combinations give the first ten waves an intentional cadence. Boss waves are
// resolved before plan_wave, so their slots are empty. Later waves are built in `waves`.
const EARLY_WAVE_TEMPLATES: [&[&str]; 10] = [
    &["frontline"],
    &["frontline", "gunline"],
    &["frontline", "explosive"],
    &["frontline", "swarmers"],
    &[], // Wave 5 is a boss encounter.
    &["frontline", "control", "gunline"],
    &["frontline", "bruisers", "gunline"],
    &["frontline", "marksmen", "explosive"],
    &["frontline", "pressure", "swarmers"],
    &[], // Wave 10 is a boss encounter.
];

pub fn threat_value(behavior: &str) -> i32 {
    if let Some(card) = ENEMY_CARDS.iter().find(|c| c.key == behavior) {
        return card.threat;
    }
    match behavior {
        "boss_thunder" | "boss_laser" => 20,
        "boss_trapmaster" | "boss_swarmqueen" => 22,
        "boss_brute" => 24,
        "boss_abyss_gaze" => 28,
        "boss_womb_core" => 30,
        "boss_eclipse_archon" => 32,
        _ => 1,
    }
}

pub fn wave_cap(wave: i32, base_cap: usize) -> usize {
    // The larger arena has room for bigger waves later in a run.
    let steps = ((wave - 5).max(0) * 2 / 5) as usize;
    base_cap + steps.min(12)
}

#[derive(Debug, Clone)]
pub struct EnemySpawnPlan {
    /// Theme of the wave, `0` for none. See `waves`.
    pub theme: u8,
    pub behavior_counts: BTreeMap<String, usize>,
    pub combo_value: i32,
    pub combo_text: String,
    pub intro_hint: Option<&'static str>,
}

fn wave_intro_hint(wave: i32, counts: &BTreeMap<String, usize>) -> Option<&'static str> {
    let has = |behavior: &str| counts.get(behavior).copied().unwrap_or(0) > 0;
    match wave {
        2 if has("ranged") => Some("RANGED FIRE"),
        3 if has("bomber") => Some("BOMBERS"),
        4 if has("swarm") => Some("SWARMERS"),
        6 if has("engineer") => Some("ENGINEER SUPPORT"),
        7 if has("tank") => Some("HEAVY TANKS"),
        8 if has("sniper") => Some("SNIPER FIRE"),
        9 if has("tank") && (has("spitter") || has("flyer")) => Some("TANKS + FLANKERS"),
        9 if has("spitter") || has("flyer") => Some("FLANKERS"),
        11 if has("sentinel") => Some("SENTINEL: GET BEHIND IT"),
        13 if has("splitter") => Some("SPLITTER: KILL THE PIECES"),
        16 if has("tether") => Some("TWINS: DASH THE BEAM"),
        18 if has("burrower") => Some("BURROWER: WATCH BELOW"),
        21 if has("harvester") => Some("HARVESTER: IT STEALS"),
        24 if has("conductor") => Some("CONDUCTOR: HIT IT FIRST"),
        _ => None,
    }
}

fn spaced_wave_spawn(
    behavior: &str,
    spawned: &[Enemy],
    player_pos: Vec2,
    room_radius: f32,
    map_type: &str,
    entry: Option<f32>,
    rng: &mut SimRng,
) -> Vec2 {
    let spawn_radius = room_radius * 0.94;
    let new_radius = enemy_radius(behavior);
    let min_player_gap = (room_radius * 0.34)
        .max(new_radius + 36.0)
        .min(room_radius * 0.72);
    let mut best = Vec2::ZERO;
    let mut best_quality = f32::NEG_INFINITY;

    for _ in 0..80 {
        let candidate = random_spawn_map_edge(Vec2::ZERO, spawn_radius, map_type, rng);
        let clearance = spawned
            .iter()
            .map(|enemy| (candidate - enemy.pos).length() - (new_radius + enemy.radius + 10.0))
            .fold(f32::INFINITY, f32::min);
        let player_clearance = (candidate - player_pos).length() - min_player_gap;
        // Squad members come in together, within about 20 degrees of their side.
        let stray = entry.map_or(0.0, |side| {
            (wrap_pi(candidate.y.atan2(candidate.x) - side).abs() - 0.35).max(0.0) * room_radius
        });
        // Room to appear matters more than arriving on the right side.
        let room = clearance.min(player_clearance).min(0.0);
        let quality = if room < 0.0 { room - 10_000.0 } else { -stray };
        if quality >= 0.0 {
            return candidate;
        }
        if quality > best_quality {
            best = candidate;
            best_quality = quality;
        }
    }

    best
}

/// Classes and counts of one of the first ten waves.
fn lesson_wave(
    w: i32,
    total: usize,
    favor: Option<(&str, f32)>,
    rng: &mut SimRng,
) -> BTreeMap<String, usize> {
    let active: Vec<EnemyClass> = ENEMY_CLASSES
        .iter()
        .copied()
        .filter(|c| w >= c.unlock_wave)
        .collect();

    let uniq_target = match w {
        1 => 1,
        2..=6 => 2,
        _ => 3,
    }
    .min(active.len())
    .min(total);
    let mut pool = active;
    let mut selected: Vec<EnemyClass> = Vec::with_capacity(uniq_target);

    // Teach one new pressure role at a time, then keep a close-range threat, a ranged angle,
    // and a rotating wildcard in later waves. This gives new attacks room to read before they
    // are combined into denser encounters.
    if (1..=10).contains(&w) {
        for key in EARLY_WAVE_TEMPLATES[(w - 1) as usize]
            .iter()
            .take(uniq_target)
        {
            if let Some(index) = pool.iter().position(|class| class.key == *key) {
                selected.push(pool.remove(index));
            }
        }
        // Keep the director stable if a future roster edit removes or relocks
        // one of the authored entries. The fallback order is fixed and only
        // draws from classes that are already unlocked for this wave.
        for key in [
            "frontline",
            "gunline",
            "swarmers",
            "explosive",
            "control",
            "bruisers",
            "pressure",
            "marksmen",
        ] {
            if selected.len() >= uniq_target {
                break;
            }
            if let Some(index) = pool.iter().position(|class| class.key == key) {
                selected.push(pool.remove(index));
            }
        }
    } else {
        if let Some(frontline) = pool.iter().position(|class| class.key == "frontline") {
            selected.push(pool.remove(frontline));
        }
        if w >= 7 && selected.len() < uniq_target {
            let pressure_choices: Vec<usize> = pool
                .iter()
                .enumerate()
                .filter(|(_, class)| class.key == "gunline" || class.key == "pressure")
                .map(|(i, _)| i)
                .collect();
            if !pressure_choices.is_empty() {
                let index = pressure_choices[rng.index(pressure_choices.len())];
                selected.push(pool.remove(index));
            }
        }
        let scheduled_class = match w {
            2 => "gunline",
            3 => "explosive",
            4 => "swarmers",
            6 => "control",
            7 => "bruisers",
            8 => "marksmen",
            9 => "pressure",
            _ => "",
        };
        if !scheduled_class.is_empty() && selected.len() < uniq_target {
            if let Some(index) = pool.iter().position(|class| class.key == scheduled_class) {
                selected.push(pool.remove(index));
            }
        }
        while !pool.is_empty() && selected.len() < uniq_target {
            let weights: Vec<f32> = pool.iter().map(|c| c.weight.max(0.1)).collect();
            let idx = rng.weighted_index(&weights);
            selected.push(pool.remove(idx));
        }
    }

    let mut counts_by_idx = vec![1usize; selected.len()];
    let remaining = total.saturating_sub(selected.len());
    let max_per_class = ((total as f32) * 0.6).round().max(1.0) as usize;

    for _ in 0..remaining {
        let selectable: Vec<usize> = (0..selected.len())
            .filter(|&i| counts_by_idx[i] < max_per_class)
            .collect();
        let choices = if selectable.is_empty() {
            (0..selected.len()).collect::<Vec<_>>()
        } else {
            selectable
        };
        let weights: Vec<f32> = choices
            .iter()
            .map(|&i| selected[i].weight.max(0.1))
            .collect();
        let picked = choices[rng.weighted_index(&weights)];
        counts_by_idx[picked] += 1;
    }

    // A sector may hand most of the wave to one class.
    if let Some((key, share)) = favor {
        if let Some(&class) = ENEMY_CLASSES.iter().find(|c| c.key == key && w >= c.unlock_wave) {
            let slot = selected.iter().position(|c| c.key == key).unwrap_or_else(|| {
                selected.push(class);
                counts_by_idx.push(0);
                selected.len() - 1
            });
            let want = ((total as f32 * share).round() as usize).min(total);
            while counts_by_idx[slot] < want {
                let from = (0..selected.len())
                    .filter(|&i| i != slot && counts_by_idx[i] > 0)
                    .max_by_key(|&i| counts_by_idx[i]);
                let Some(from) = from else { break };
                counts_by_idx[from] -= 1;
                counts_by_idx[slot] += 1;
            }
        }
    }

    let mut behavior_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (cls, count) in selected.iter().zip(counts_by_idx) {
        let members: Vec<&EnemyCard> = ENEMY_CARDS.iter().filter(|m| m.class == cls.key).collect();
        let weights: Vec<f32> = members.iter().map(|m| m.share.max(0.05)).collect();
        for _ in 0..count {
            let m_idx = rng.weighted_index(&weights);
            let name = members[m_idx].key.to_string();
            *behavior_counts.entry(name).or_insert(0) += 1;
        }
    }
    behavior_counts
}

pub fn plan_wave(
    wave: i32,
    difficulty: &str,
    cap: usize,
    size_mult: f32,
    favor: Option<(&str, f32)>,
    rng: &mut SimRng,
) -> EnemySpawnPlan {
    plan_wave_after(wave, difficulty, cap, size_mult, favor, 0, rng)
}

/// Like `plan_wave`, never repeating the theme `last`.
pub fn plan_wave_after(
    wave: i32,
    difficulty: &str,
    cap: usize,
    size_mult: f32,
    favor: Option<(&str, f32)>,
    last: u8,
    rng: &mut SimRng,
) -> EnemySpawnPlan {
    let w = wave.max(1);
    let cap_i = cap.max(1);
    let base = 4 + ((w as f32) * 1.4) as usize;
    let spawn_mult = difficulty_mods(difficulty).spawn;
    let total = (((base as f32) * spawn_mult * size_mult) as usize)
        .max(1)
        .min(cap_i);

    // Waves 1-10 teach one thing at a time; later ones are built around a theme.
    let (theme, behavior_counts) = if w > waves::LESSON_WAVES {
        let (theme, mut counts) = waves::compose(w, total, last, rng);
        // A sector may hand most of the wave to one class.
        if let Some((class, share)) = favor {
            waves::favour(&mut counts, w, class, share);
        }
        (theme, counts)
    } else {
        (0, lesson_wave(w, total, favor, rng))
    };

    let combo_value: i32 = behavior_counts
        .iter()
        .map(|(b, &n)| threat_value(b) * (n as i32))
        .sum();
    let mut sorted: Vec<(&String, &usize)> = behavior_counts.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let parts: Vec<String> = sorted
        .into_iter()
        .take(4)
        .map(|(b, &n)| {
            let name = match b.as_str() {
                "chaser" => "CHASER",
                "charger" => "CHARGER",
                "ranged" => "RANGED",
                "bomber" => "BOMBER",
                "engineer" => "ENGINEER",
                "spitter" => "SPITTER",
                "flyer" => "FLYER",
                "tank" => "TANK",
                "sentinel" => "SENTINEL",
                "swarm" => "SWARM",
                "egg_sac" => "EGG SAC",
                "sniper" => "SNIPER",
                "splitter" => "SPLITTER",
                "tether" => "TWINS",
                "burrower" => "BURROWER",
                "harvester" => "HARVESTER",
                "conductor" => "CONDUCTOR",
                _ => "ENEMY",
            };
            format!("{}x{}", name, n)
        })
        .collect();
    let combo_lines = parts
        .chunks(2)
        .map(|row| row.join("  ·  "))
        .collect::<Vec<_>>()
        .join("\n");

    EnemySpawnPlan {
        theme,
        intro_hint: wave_intro_hint(w, &behavior_counts),
        behavior_counts,
        combo_value,
        combo_text: combo_lines,
    }
}

pub fn choose_elite_affix(rng: &mut SimRng) -> &'static str {
    const AFFIXES: &[(&str, f32)] = &[
        ("volatile", 3.0),
        ("swift", 3.0),
        ("shielded", 3.0),
        ("splitter", 2.0),
        ("reflector", 2.0),
        ("mender", 2.0),
        ("warden", 2.0),
    ];
    let weights: Vec<f32> = AFFIXES.iter().map(|a| a.1).collect();
    AFFIXES[rng.weighted_index(&weights)].0
}

#[derive(Debug, Clone)]
pub struct UltraPityTracker {
    pub last_ultra_wave: i32,
    pub kills_since_ultra: i32,
    /// Kills since the last power-up dropped.
    pub dry_kills: i32,
    /// Scavenger bonus on the drop chance.
    pub drop_mult: f32,
    /// Player hull share, so repairs drop when they are needed.
    pub hull_frac: f32,
}

impl Default for UltraPityTracker {
    fn default() -> Self {
        Self {
            last_ultra_wave: 0,
            kills_since_ultra: 0,
            dry_kills: 0,
            drop_mult: 1.0,
            hull_frac: 1.0,
        }
    }
}

pub const POWERUP_POOL_WEIGHTS: &[(&str, f32)] = &[
    ("heal", 1.0),
    ("damage", 1.0),
    ("speed", 1.0),
    ("firerate", 1.0),
    ("shield", 1.0),
    ("repulsor", 0.7),
    ("laser", 1.0),
    ("boost", 1.0),
    ("ricochet", 0.5),
    ("homing", 0.3),
    ("time_slow", 0.2),
    ("magnet", 0.5),
    ("chain", 0.3),
    ("datacore", 0.35),
    ("nova", 0.3),
    ("aegis", 0.25),
    ("apex", 0.12),
];
/// A power-up always drops after this many kills without one.
pub const DROP_PITY_KILLS: i32 = 9;

fn pick_powerup_kind_for_wave(
    wave: i32,
    source: &str,
    pity: &mut UltraPityTracker,
    rng: &mut SimRng,
) -> String {
    let weights: Vec<f32> = POWERUP_POOL_WEIGHTS
        .iter()
        .map(|&(kind, weight)| match kind {
            "heal" if pity.hull_frac < 0.45 => weight * 3.0,
            "heal" if pity.hull_frac > 0.95 => weight * 0.3,
            _ => weight,
        })
        .collect();
    let idx = rng.weighted_index(&weights);
    let mut kind = POWERUP_POOL_WEIGHTS[idx].0.to_string();

    let r = rng.f32();
    if r < 0.07 {
        kind = "boost".to_string();
    } else if r < 0.13 {
        kind = "vortex".to_string();
    } else if wave >= 3 && r < 0.20 {
        kind = "weapon".to_string();
    } else if wave >= 3 && r < 0.20 + DRONE_DROP_SHARE {
        kind = "drone".to_string();
    }

    if wave < ULTRA_SPAWN_MIN_WAVE {
        return kind;
    }

    let gap = ULTRA_GUARANTEE_WAVE_GAP.max(1);
    if source == "wave" && (wave - pity.last_ultra_wave) >= gap {
        pity.last_ultra_wave = wave;
        pity.kills_since_ultra = 0;
        return "ultra".to_string();
    }
    if source == "kill" && pity.kills_since_ultra >= ULTRA_KILL_PITY_THRESHOLD.max(8) {
        pity.last_ultra_wave = wave;
        pity.kills_since_ultra = 0;
        return "ultra".to_string();
    }

    let ultra_chance = if source == "wave" {
        (ULTRA_WAVE_SPAWN_BASE
            + ((wave - ULTRA_SPAWN_MIN_WAVE).max(0) as f32) * ULTRA_WAVE_SPAWN_PER_WAVE)
            .min(ULTRA_WAVE_SPAWN_MAX)
    } else {
        ULTRA_KILL_BASE_CHANCE
    };
    if rng.f32() < ultra_chance {
        pity.last_ultra_wave = wave;
        pity.kills_since_ultra = 0;
        return "ultra".to_string();
    }
    kind
}

fn make_powerup(pos: Vec2, kind: &str, wave: i32, rules: &RunRules, rng: &mut SimRng) -> PowerUp {
    let resolved = if rules.vampire_hull && kind == "heal" {
        "shield"
    } else {
        kind
    };
    if resolved == "weapon" {
        let wkey = weapon_drop_key(wave, rng);
        PowerUp::new(pos, "weapon", Some(wkey.to_string()))
    } else {
        PowerUp::new(pos, resolved, None)
    }
}

pub fn maybe_spawn_wave_powerup(
    wave: i32,
    difficulty: &str,
    room_radius: f32,
    map_type: &str,
    rules: &RunRules,
    pity: &mut UltraPityTracker,
    rng: &mut SimRng,
    powerups: &mut Vec<PowerUp>,
) {
    if !rules.pickups_enabled {
        return;
    }
    let gap = ULTRA_GUARANTEE_WAVE_GAP.max(1);
    let force_ultra = wave >= ULTRA_SPAWN_MIN_WAVE && (wave - pity.last_ultra_wave) >= gap;
    let chance = 0.33 * difficulty_mods(difficulty).powerup;
    if force_ultra || rng.f32() < chance {
        let kind = if force_ultra {
            "ultra".to_string()
        } else {
            pick_powerup_kind_for_wave(wave, "wave", pity, rng)
        };
        let frac = rng.range_f32(0.38, 0.88);
        let pos = clamp_entity_to_map(
            random_spawn_map_edge(Vec2::ZERO, room_radius * frac, map_type, rng),
            room_radius,
            18.0,
            map_type,
        );
        powerups.push(make_powerup(pos, &kind, wave, rules, rng));
        if kind == "ultra" {
            pity.last_ultra_wave = wave;
            pity.kills_since_ultra = 0;
        }
    }

    if let Some(weapon) = milestone_weapon_key(wave) {
        let pos = clamp_entity_to_map(
            random_spawn_map_edge(Vec2::ZERO, room_radius * 0.68, map_type, rng),
            room_radius,
            18.0,
            map_type,
        );
        powerups.push(PowerUp::new(pos, "weapon", Some(weapon.to_string())));
    }
}

pub fn spawn_loot_on_enemy_death(
    behavior: &str,
    pos: Vec2,
    wave: i32,
    difficulty: &str,
    rules: &RunRules,
    current_weapon: Option<&Weapon>,
    pity: &mut UltraPityTracker,
    rng: &mut SimRng,
    powerups: &mut Vec<PowerUp>,
) {
    if !rules.pickups_enabled {
        return;
    }
    if behavior.starts_with("boss_") {
        let boss_weapon_key = get_upgrade_key_for_wave(wave + 1, current_weapon, rng);
        let wpos = pos + Vec2::new(rng.range_f32(-20.0, 20.0), rng.range_f32(-20.0, 20.0));
        powerups.push(PowerUp::new(
            wpos,
            "weapon",
            Some(boss_weapon_key.to_string()),
        ));

        let sustain_raw = ["heal", "shield", "laser"][rng.index(3)];
        let sustain = if rules.vampire_hull && sustain_raw == "heal" {
            "shield"
        } else {
            sustain_raw
        };
        let spos = pos + Vec2::new(rng.range_f32(-35.0, 35.0), rng.range_f32(-35.0, 35.0));
        powerups.push(PowerUp::new(spos, sustain, None));

        if wave >= ULTRA_SPAWN_MIN_WAVE
            && (wave - pity.last_ultra_wave) >= ULTRA_GUARANTEE_WAVE_GAP.max(2)
        {
            let upos = pos + Vec2::new(rng.range_f32(-30.0, 30.0), rng.range_f32(-30.0, 30.0));
            powerups.push(PowerUp::new(upos, "ultra", None));
            pity.last_ultra_wave = wave;
            pity.kills_since_ultra = 0;
        }

        if rng.f32() < 0.35 {
            let mut kind2 = ["damage", "apex", "datacore"][rng.index(3)];
            let r = rng.f32();
            if r < 0.08 {
                kind2 = "vortex";
            } else if wave >= 5 && r < 0.30 {
                kind2 = "ultra";
            }
            let bpos = pos + Vec2::new(rng.range_f32(-45.0, 45.0), rng.range_f32(-45.0, 45.0));
            powerups.push(PowerUp::new(bpos, kind2, None));
        }
        return;
    }

    pity.kills_since_ultra += 1;
    let force_ultra =
        wave >= ULTRA_SPAWN_MIN_WAVE && pity.kills_since_ultra >= ULTRA_KILL_PITY_THRESHOLD.max(8);
    let chance = 0.15 * difficulty_mods(difficulty).powerup * pity.drop_mult;
    pity.dry_kills += 1;
    let overdue = pity.dry_kills >= DROP_PITY_KILLS;
    if force_ultra || overdue || rng.f32() < chance {
        pity.dry_kills = 0;
        let kind = if force_ultra {
            "ultra".to_string()
        } else {
            pick_powerup_kind_for_wave(wave, "kill", pity, rng)
        };
        let ppos = pos + Vec2::new(rng.range_f32(-50.0, 50.0), rng.range_f32(-50.0, 50.0));
        powerups.push(make_powerup(ppos, &kind, wave, rules, rng));
        if kind == "ultra" {
            pity.last_ultra_wave = wave;
            pity.kills_since_ultra = 0;
        }
    }
}

/// Every new boss phase drops one pickup, so pushing through a phase is its own reward.
pub fn drop_phase_reward(state: &mut crate::sim::state::SimState, boss_pos: Vec2) {
    if !state.rules.pickups_enabled {
        return;
    }
    let hurt = state.player.hp * 2 < state.player.max_hp;
    let kind = if hurt {
        "heal"
    } else {
        ["damage", "firerate", "shield"][state.rng.index(3)]
    };
    // Between the boss and the player, so it is reachable without touching the boss.
    let toward = (state.player.pos - boss_pos).normalized();
    let pos = clamp_entity_to_map(
        boss_pos + toward * 110.0,
        state.room_radius,
        18.0,
        &state.map_type,
    );
    let drop = make_powerup(pos, kind, state.wave, &state.rules, &mut state.rng);
    state.powerups.push(drop);
}

pub struct WaveSpawnResult {
    /// Name of the wave's theme for the banner.
    pub theme_name: Option<&'static str>,
    pub enemies: Vec<Enemy>,
    pub combo_value: i32,
    pub combo_text: String,
    pub intro_hint: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_wave_enemies(
    wave: i32,
    difficulty: &str,
    map_type: &str,
    room_radius: f32,
    max_enemies: usize,
    rules: &RunRules,
    player_pos: Vec2,
    next_id: &mut u64,
    rng: &mut SimRng,
) -> WaveSpawnResult {
    spawn_wave_after(wave, difficulty, map_type, room_radius, max_enemies, rules, player_pos, next_id, &mut 0, rng)
}

/// Like `spawn_wave_enemies`, keeping `last_theme` so no theme comes twice in a row.
#[allow(clippy::too_many_arguments)]
pub fn spawn_wave_after(
    wave: i32,
    difficulty: &str,
    map_type: &str,
    room_radius: f32,
    max_enemies: usize,
    rules: &RunRules,
    player_pos: Vec2,
    next_id: &mut u64,
    last_theme: &mut u8,
    rng: &mut SimRng,
) -> WaveSpawnResult {
    let mut enemies = Vec::new();
    let boss_every = rules.boss_wave_every.max(1);
    if wave % boss_every == 0 {
        let behavior_name = get_boss_for_wave(wave, rng);
        let (hp, mut speed, attack_mult) = enemy_stats(behavior_name, wave, difficulty);
        speed *= rules.enemy_speed_mult;
        let pos = spaced_wave_spawn(
            behavior_name,
            &enemies,
            player_pos,
            room_radius,
            map_type,
            None,
            rng,
        );
        let id = *next_id;
        *next_id += 1;
        let mut e = Enemy::new(id, pos, hp, speed, behavior_name);
        let (lo, hi) = spawn_attack_cd_range(behavior_name);
        e.attack_cd = rng.range_f32(lo, hi) / attack_mult.clamp(0.6, 1.6);
        e.ai.attack_mult = attack_mult;
        enemies.push(e);
        return WaveSpawnResult {
            enemies,
            theme_name: None,
            combo_value: threat_value(behavior_name),
            combo_text: format!("BOSS {}", boss_title(behavior_name)),
            intro_hint: None,
        };
    }

    let w_cap = wave_cap(wave, max_enemies);
    let favor = rules.favor_class.map(|class| (class, rules.favor_share));
    let plan = plan_wave_after(wave, difficulty, w_cap, rules.spawn_size_mult, favor, *last_theme, rng);
    if plan.theme != 0 {
        *last_theme = plan.theme;
    }

    // Squads are settled before anyone spawns, so each one can arrive from its own side.
    let roster: Vec<&String> = plan
        .behavior_counts
        .iter()
        .flat_map(|(name, &count)| std::iter::repeat_n(name, count))
        .collect();
    let roles: Vec<EnemyRole> = roster
        .iter()
        .map(|name| EnemyRole::from_key(name).unwrap_or(EnemyRole::Chaser))
        .collect();
    let squads = muster(&roles);
    let sides = squads.iter().flatten().max().map_or(1, |&last| last as usize + 1);
    let first_side = rng.range_f32(0.0, std::f32::consts::TAU);

    {
        for (behavior_name, squad) in roster.into_iter().zip(squads) {
            let entry = squad.map(|s| first_side + std::f32::consts::TAU * s as f32 / sides as f32);
            let (mut hp, mut speed, attack_mult) = enemy_stats(behavior_name, wave, difficulty);
            speed *= rules.enemy_speed_mult;
            let pos = spaced_wave_spawn(
                behavior_name,
                &enemies,
                player_pos,
                room_radius,
                map_type,
                entry,
                rng,
            );

            let mut is_elite = false;
            let mut affix = "";
            let mut shield_val = 0;
            if wave >= ELITE_SPAWN_BASE_WAVE {
                let chance = ((ELITE_SPAWN_CHANCE
                    + ((wave - ELITE_SPAWN_BASE_WAVE) as f32) * 0.015)
                    * rules.elite_chance_mult)
                    .min(0.75);
                if rng.f32() < chance {
                    is_elite = true;
                    affix = choose_elite_affix(rng);
                    // Prevent suicide melee roles from rolling healer affix when a non-support hull spawns.
                    if affix == "mender"
                        && matches!(behavior_name.as_str(), "swarm" | "chaser" | "charger")
                    {
                        affix = if rng.f32() < 0.5 { "swift" } else { "volatile" };
                    }
                    // Splitters already come apart, and twins come in pairs.
                    if affix == "splitter" && matches!(behavior_name.as_str(), "splitter" | "tether") {
                        affix = "shielded";
                    }
                    hp = ((hp as f32) * ELITE_HP_MULT).round() as i32;
                    if affix == "swift" {
                        speed *= ELITE_SWIFT_SPEED_MULT;
                    } else if affix == "shielded" {
                        shield_val = ((hp as f32) * ELITE_SHIELDED_HP_FRAC).round() as i32;
                    }
                }
            }

            let id = *next_id;
            *next_id += 1;
            let mut e = Enemy::new(id, pos, hp, speed, behavior_name);
            e.max_hp = hp;
            e.is_elite = is_elite;
            e.elite_affix = affix.to_string();
            e.shield = shield_val;
            e.ai.shield_max = shield_val;
            e.ai.squad = squad;
            if affix == "mender" {
                e.ai.mender_cd = 1.2 + ((id.wrapping_mul(37) % 120) as f32 / 100.0);
            } else if affix == "warden" {
                e.ai.elite_action_cd = 2.0 + ((id.wrapping_mul(29) % 150) as f32 / 100.0);
            }
            let (lo, hi) = spawn_attack_cd_range(behavior_name);
            e.attack_cd = rng.range_f32(lo, hi) / attack_mult.clamp(0.6, 1.6);
            e.ai.attack_mult = attack_mult;
            enemies.push(e);
        }
    }

    WaveSpawnResult {
        theme_name: waves::theme_name(plan.theme),
        enemies,
        combo_value: plan.combo_value,
        combo_text: plan.combo_text,
        intro_hint: plan.intro_hint,
    }
}
