//! Themed waves, used after the ten teaching waves.
//!
//! A theme is one filler enemy and a short list of squad mates that ask for the same kind of play.
//! A wave draws at most `MAX_KINDS` kinds from its theme, and no theme comes twice in a row.

use std::collections::BTreeMap;

use crate::sim::level::ENEMY_CLASSES;
use crate::sim::rng::SimRng;
use crate::sim::squads::ENEMY_CARDS;

/// Waves up to this one are hand-made lessons.
pub const LESSON_WAVES: i32 = 10;
pub const MAX_KINDS: usize = 5;
/// How much more often the filler is picked than any other kind.
const FILLER_WEIGHT: f32 = 2.0;

pub struct Theme {
    pub id: u8,
    pub name: &'static str,
    pub filler: &'static str,
    /// Squad mates; the first unlocked one is always in the wave.
    pub members: &'static [&'static str],
}

pub const THEMES: &[Theme] = &[
    Theme { id: 1, name: "SIEGE", filler: "ranged", members: &["tank", "sniper", "sentinel", "splitter", "bomber"] },
    Theme { id: 2, name: "HUNT", filler: "chaser", members: &["charger", "burrower", "flyer", "tether"] },
    Theme { id: 3, name: "SWARM TIDE", filler: "swarm", members: &["spitter", "splitter", "chaser", "bomber"] },
    Theme { id: 4, name: "BODYGUARD", filler: "ranged", members: &["sentinel", "conductor", "tank", "sniper", "spitter"] },
    Theme { id: 5, name: "AMBUSH", filler: "charger", members: &["bomber", "burrower", "tether", "engineer", "flyer"] },
    Theme { id: 6, name: "HEIST", filler: "flyer", members: &["harvester", "chaser", "ranged", "spitter"] },
];

/// The wave on which each later enemy is shown, mostly alone.
const LESSONS: &[(i32, &str)] = &[
    (11, "sentinel"),
    (13, "splitter"),
    (16, "tether"),
    (18, "burrower"),
    (21, "harvester"),
    (24, "conductor"),
];

pub fn theme_name(id: u8) -> Option<&'static str> {
    THEMES.iter().find(|t| t.id == id).map(|t| t.name)
}

pub fn unlock_wave(key: &str) -> i32 {
    ENEMY_CARDS
        .iter()
        .find(|c| c.key == key)
        .and_then(|c| ENEMY_CLASSES.iter().find(|class| class.key == c.class))
        .map_or(i32::MAX, |class| class.unlock_wave)
}

/// Most of one kind a wave may hold.
pub fn kind_cap(key: &str, wave: i32, total: usize) -> usize {
    match key {
        "sentinel" => if wave <= 20 { 1 } else { 2 },
        "splitter" => if wave < 22 { 1 } else if wave < 32 { 2 } else { 3 },
        "tether" => if wave < 30 { 2 } else { 4 },
        "burrower" => if wave < 28 { 1 } else if wave < 38 { 2 } else { 3 },
        "harvester" => 1,
        "conductor" => if wave < 34 { 1 } else { 2 },
        "tank" => total / 8 + 1,
        "bomber" => total / 5 + 1,
        "sniper" => total / 8 + 1,
        "engineer" => 2,
        _ => total,
    }
}

/// Twins only come in pairs.
fn batch(key: &str) -> usize {
    if key == "tether" { 2 } else { 1 }
}

/// Theme id (0 for a lesson wave) and how many of each enemy.
pub fn compose(wave: i32, total: usize, last: u8, rng: &mut SimRng) -> (u8, BTreeMap<String, usize>) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(&(_, new)) = LESSONS.iter().find(|l| l.0 == wave) {
        let shown = batch(new);
        counts.insert(new.to_string(), shown);
        let rest = total.saturating_sub(shown);
        counts.insert("ranged".to_string(), rest / 2);
        counts.insert("chaser".to_string(), rest - rest / 2);
        counts.retain(|_, n| *n > 0);
        return (0, counts);
    }
    let open: Vec<&Theme> = THEMES
        .iter()
        .filter(|t| t.id != last && unlock_wave(t.members[0]) <= wave)
        .collect();
    let theme = open[rng.index(open.len())];

    let mut pool: Vec<&str> = theme.members.iter().copied().filter(|&k| unlock_wave(k) <= wave).collect();
    let mut kinds = vec![theme.filler];
    if !pool.is_empty() {
        kinds.push(pool.remove(0));
    }
    while kinds.len() < MAX_KINDS && !pool.is_empty() {
        kinds.push(pool.remove(rng.index(pool.len())));
    }
    let mut left = total;
    for &key in &kinds {
        let n = batch(key);
        if n <= left {
            counts.insert(key.to_string(), n);
            left -= n;
        }
    }
    while left > 0 {
        let open: Vec<&str> = kinds
            .iter()
            .copied()
            .filter(|&k| {
                k == theme.filler
                    || (batch(k) <= left && counts.get(k).copied().unwrap_or(0) + batch(k) <= kind_cap(k, wave, total))
            })
            .collect();
        let weights: Vec<f32> = open
            .iter()
            .map(|&k| if k == theme.filler { FILLER_WEIGHT } else { 1.0 })
            .collect();
        let key = open[rng.weighted_index(&weights)];
        *counts.entry(key.to_string()).or_insert(0) += batch(key);
        left -= batch(key);
    }
    (theme.id, counts)
}

/// Hands `share` of a wave to one spawn class (a sector's favourite), taking from the largest other
/// kinds. It keeps to `MAX_KINDS`, and twins still come in pairs.
pub fn favour(counts: &mut BTreeMap<String, usize>, wave: i32, class: &str, share: f32) {
    let members: Vec<&str> = ENEMY_CARDS
        .iter()
        .filter(|c| c.class == class && unlock_wave(c.key) <= wave)
        .map(|c| c.key)
        .collect();
    let Some(&first) = members.first() else { return };
    let total: usize = counts.values().sum();
    let want = ((total as f32 * share).round() as usize).min(total);
    let mut have: usize = members.iter().filter_map(|&k| counts.get(k)).sum();
    if have >= want {
        return;
    }
    let key = members.iter().copied().find(|&k| counts.contains_key(k)).unwrap_or(first);
    // A sixth kind would be one too many: the smallest other one makes way.
    if !counts.contains_key(key) && counts.len() >= MAX_KINDS {
        let smallest = counts.iter().min_by_key(|(_, &n)| n).map(|(k, &n)| (k.clone(), n));
        if let Some((gone, n)) = smallest {
            counts.remove(&gone);
            *counts.entry(key.to_string()).or_insert(0) += n;
            have += n;
        }
    }
    let step = batch(key);
    while have < want {
        let from = counts
            .iter()
            .filter(|(k, &n)| !members.contains(&k.as_str()) && n >= step.max(batch(k)))
            .max_by_key(|(_, &n)| n)
            .map(|(k, _)| k.clone());
        let Some(from) = from else { break };
        let moved = step.max(batch(&from));
        *counts.entry(from).or_insert(0) -= moved;
        *counts.entry(key.to_string()).or_insert(0) += moved;
        have += moved;
    }
    // An odd twin left over from making way goes back to the crowd.
    if let Some(n) = counts.get_mut("tether") {
        if *n % 2 == 1 {
            *n += 1;
            if let Some(big) = counts.iter_mut().filter(|(k, n)| k.as_str() != "tether" && **n > 0).max_by_key(|(_, n)| **n) {
                *big.1 -= 1;
            }
        }
    }
    counts.retain(|_, n| *n > 0);
}
