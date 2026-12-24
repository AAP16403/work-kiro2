//! The station shop: what is on the shelf, what it costs, and buying, selling, locking and
//! rerolling. Every choice here is replayed through a `RunChangeKind`.

use crate::sim::items::{self, change_stacks, tag_count, Special, Stat, ITEMS, TIER_PRICE};
use crate::sim::mutations::{max_stacks, mutation_def, CORES, MUTATIONS};
use crate::sim::power::MASTERY_MAX;
use crate::sim::rpg::{has_relic, relic_rewards, PERM_REWARD_POOL};
use crate::sim::state::{SimEvent, SimState};
use crate::sim::weapons::try_get_weapon;

pub const SLOTS: usize = 6;
/// Hangar upgrade "Broker": share taken off the first shop of a run.
pub const BROKER_OFF: f32 = 0.20;
/// Luck in the shop after a sector that rewards it.
pub const SECTOR_LUCK: f32 = 1.6;
pub const DISCOUNT_CAP: f32 = 0.5;
pub const REPAIR_FRAC: f32 = 0.30;
pub const REINFORCE_HULL: i32 = 15;
// Base prices of what is not an item (items use `TIER_PRICE`).
const PRICE_MARK: i32 = 38;
const PRICE_MUTATION: i32 = 38;
const PRICE_CORE: i32 = 26;
const PRICE_REPAIR: i32 = 14;
const PRICE_REINFORCE: i32 = 22;
const PRICE_RELIC: i32 = 38;
const PRICE_SURGES: i32 = 10;
const PRICE_CRATE: i32 = 16;
/// Scrap an ordinary run holds at a shop, at least. One offer always fits under it.
pub fn average_scrap(wave: i32) -> i32 {
    30 + 4 * wave.max(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    Item(u8),
    /// Raise a gun's mark.
    Mark(String),
    /// One level of a mutation or core.
    Upgrade(&'static str),
    Repair,
    Reinforce,
    Relic(&'static str),
    /// Two surges for the next wave: 0 damage, 1 fire, 2 speed.
    Surges([u8; 2]),
    Crate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub offer: Offer,
    pub price: i32,
    pub sold: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ShopState {
    pub slots: Vec<Slot>,
    /// Paid rerolls this visit.
    pub rerolls: u32,
    pub free_reroll: bool,
    pub visits: u32,
    /// Free rerolls still held, from the hangar and from sectors.
    pub spare_rerolls: u8,
    /// A sector promised better luck: used up by the next visit.
    pub luck_waiting: bool,
    pub luck: f32,
}

/// The wave just cleared, which every price is based on.
pub fn shop_wave(state: &SimState) -> i32 {
    (state.wave - 1).max(1)
}

/// Share of the full price paid. Discounts multiply and never pass the cap.
pub fn price_mult(state: &SimState) -> f32 {
    let mut mult = 1.0;
    if state.items.has(Special::StationPass) {
        mult *= 1.0 - items::STATION_PASS_OFF;
    }
    if state.meta.broker() && state.shop.visits <= 1 {
        mult *= 1.0 - BROKER_OFF;
    }
    f32::max(mult, 1.0 - DISCOUNT_CAP)
}

pub fn price(state: &SimState, base: i32) -> i32 {
    let (b, w) = (base as f32, shop_wave(state) as f32);
    (((b + w + b * 0.1 * w) * price_mult(state)).round() as i32).max(1)
}

pub fn reroll_cost(state: &SimState) -> i32 {
    if state.shop.free_reroll || state.shop.spare_rerolls > 0 {
        return 0;
    }
    let w = shop_wave(state) as f32;
    let step = (w * 0.5).max(1.0);
    let mut cost = (w * 0.5).floor().max(1.0) + w * 0.5 + state.shop.rerolls as f32 * step;
    if state.items.has(Special::Haggle) {
        cost *= 0.5;
    }
    ((cost * price_mult(state)).round() as i32).max(1)
}

pub fn sell_value(state: &SimState, idx: u8) -> i32 {
    let full = price(state, ITEMS[idx as usize].price_base);
    ((full as f32 * state.items.sell_frac()).round() as i32).max(1)
}

fn tier_weights(wave: i32, luck: f32) -> [f32; 4] {
    let w = wave as f32;
    [
        (1.0 - w * 0.03).max(0.15),
        (0.25 + w * 0.03).min(0.8) * luck,
        ((w - 3.0) * 0.025).clamp(0.02, 0.5) * luck,
        ((w - 8.0) * 0.010).clamp(0.0, 0.22) * luck,
    ]
}

fn pick_weighted(state: &mut SimState, weights: &[f32]) -> Option<usize> {
    let total: f32 = weights.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut roll = state.rng.f32() * total;
    for (i, w) in weights.iter().enumerate() {
        roll -= w;
        if roll < 0.0 && *w > 0.0 {
            return Some(i);
        }
    }
    weights.iter().rposition(|w| *w > 0.0)
}

/// A random item the player can still take and that is not on the shelf already.
fn roll_item(state: &mut SimState, shelf: &[Slot], cursed: bool, luck_bonus: f32) -> Option<u8> {
    let luck = state.items.stats.value(Stat::Luck)
        * crate::sim::ships::luck_mult(state)
        * state.shop.luck.max(1.0)
        * luck_bonus;
    let tiers = tier_weights(shop_wave(state), luck);
    let weights: Vec<f32> = ITEMS
        .iter()
        .enumerate()
        .map(|(i, def)| {
            let i = i as u8;
            if def.cursed != cursed
                || state.items.stacks(i) >= def.max_stacks
                || shelf.iter().any(|s| s.offer == Offer::Item(i))
            {
                return 0.0;
            }
            let pull = def
                .tags
                .iter()
                .map(|&t| tag_count(&state.items.owned, t) as f32 * items::TAG_PULL)
                .fold(0.0, f32::max)
                .min(items::TAG_PULL_CAP);
            // Spread a tier's weight over its items.
            let peers = ITEMS.iter().filter(|o| o.tier == def.tier && o.cursed == cursed).count();
            let tier = if cursed { 1.0 } else { tiers[def.tier as usize - 1] };
            tier * (1.0 + pull) / peers as f32
        })
        .collect();
    pick_weighted(state, &weights).map(|i| i as u8)
}

fn offered(shelf: &[Slot], offer: &Offer) -> bool {
    shelf.iter().any(|s| s.offer == *offer)
}

fn roll_upgrade(state: &mut SimState, shelf: &[Slot]) -> Option<Offer> {
    let mut marks = Vec::new();
    let own = state.player.weapon_base.as_ref().unwrap_or(&state.player.current_weapon);
    for key in std::iter::once(&own.key).chain(state.player.weapon_mastery.keys()) {
        let mark = state.player.weapon_mastery.get(key).copied().unwrap_or(1);
        let offer = Offer::Mark(key.clone());
        if mark < MASTERY_MAX && !offered(shelf, &offer) && !marks.contains(&offer) {
            marks.push(offer);
        }
    }
    let ups: Vec<(Offer, f32)> = MUTATIONS
        .iter()
        .chain(CORES)
        .filter(|m| state.mutations.stacks_of(m.key) < max_stacks(m.key))
        .map(|m| {
            // Levels of what is already owned come up more often.
            let w = if state.mutations.stacks_of(m.key) > 0 { 3.0 } else { 1.0 };
            (Offer::Upgrade(m.key), w)
        })
        .filter(|(o, _)| !offered(shelf, o))
        .collect();
    if !marks.is_empty() && (ups.is_empty() || state.rng.f32() < 0.4) {
        let i = state.rng.index(marks.len());
        return Some(marks.swap_remove(i));
    }
    let weights: Vec<f32> = ups.iter().map(|u| u.1).collect();
    pick_weighted(state, &weights).map(|i| ups[i].0.clone())
}

fn repair_offer(state: &SimState) -> Offer {
    let hurt = state.player.hp * 10 < state.player.max_hp * 9;
    if hurt && !state.rules.vampire_hull {
        Offer::Repair
    } else {
        Offer::Reinforce
    }
}

fn roll_wild(state: &mut SimState, shelf: &[Slot]) -> Offer {
    let relics: Vec<&'static str> = relic_rewards()
        .map(|r| r.key)
        .filter(|k| !has_relic(&state.run_permanent_rewards, k))
        .filter(|k| state.rules.pickups_enabled || !matches!(*k, "relic_graviton" | "relic_salvage_mesh"))
        .collect();
    let kind = pick_weighted(
        state,
        &[
            if relics.is_empty() { 0.0 } else { 0.30 },
            if state.items.surge_pack.is_none() { 0.20 } else { 0.0 },
            0.25,
            0.25,
        ],
    );
    match kind {
        Some(0) => Offer::Relic(relics[state.rng.index(relics.len())]),
        Some(1) => {
            let a = state.rng.index(3) as u8;
            let b = (a + 1 + state.rng.index(2) as u8) % 3;
            Offer::Surges([a, b])
        }
        Some(3) => roll_item(state, shelf, true, 1.0).map_or(Offer::Crate, Offer::Item),
        _ => Offer::Crate,
    }
}

pub fn base_price(state: &SimState, offer: &Offer) -> i32 {
    match offer {
        Offer::Item(i) => ITEMS[*i as usize].price_base,
        Offer::Mark(key) => {
            let mark = state.player.weapon_mastery.get(key).copied().unwrap_or(1);
            PRICE_MARK + 8 * (mark as i32 - 1)
        }
        Offer::Upgrade(key) if CORES.iter().any(|c| c.key == *key) => PRICE_CORE,
        Offer::Upgrade(_) => PRICE_MUTATION,
        Offer::Repair => PRICE_REPAIR,
        Offer::Reinforce => PRICE_REINFORCE,
        Offer::Relic(_) => PRICE_RELIC,
        Offer::Surges(_) => PRICE_SURGES,
        Offer::Crate => PRICE_CRATE,
    }
}

fn slot(state: &SimState, offer: Offer) -> Slot {
    Slot { price: price(state, base_price(state, &offer)), offer, sold: false, locked: false }
}

/// Fills the shelf. Locked, unsold slots keep their offer and price.
fn stock(state: &mut SimState) {
    let old = std::mem::take(&mut state.shop.slots);
    let kept = |i: usize| old.get(i).filter(|s| s.locked && !s.sold).cloned();
    let mut shelf: Vec<Slot> = (0..SLOTS).filter_map(kept).collect();
    let mut slots = Vec::with_capacity(SLOTS);
    for i in 0..SLOTS {
        let next = kept(i).unwrap_or_else(|| {
            let offer = match i {
                3 => roll_upgrade(state, &shelf),
                4 => Some(repair_offer(state)),
                5 => Some(roll_wild(state, &shelf)),
                _ => None,
            }
            .or_else(|| roll_item(state, &shelf, false, 1.0).map(Offer::Item))
            .unwrap_or(Offer::Crate);
            let s = slot(state, offer);
            shelf.push(s.clone());
            s
        });
        slots.push(next);
    }
    // One offer always fits an ordinary purse.
    let limit = average_scrap(shop_wave(state));
    if !slots.iter().any(|s| s.price <= limit) {
        if let Some(i) = (0..SLOTS).find(|&i| !slots[i].locked) {
            slots[i] = slot(state, Offer::Surges([0, 1]));
        }
    }
    state.shop.slots = slots;
}

/// Called when the player arrives.
pub fn open(state: &mut SimState) {
    state.shop.rerolls = 0;
    state.shop.free_reroll = false;
    state.shop.visits += 1;
    let lucky = std::mem::take(&mut state.shop.luck_waiting);
    state.shop.luck = if lucky { SECTOR_LUCK } else { 1.0 };
    items::refresh_hull(state);
    stock(state);
}

fn is_open(state: &SimState) -> bool {
    state.pending_stop == Some(crate::sim::intermission::Stop::Shop)
}

pub fn can_buy(state: &SimState, i: usize) -> bool {
    state.shop.slots.get(i).is_some_and(|s| {
        !s.sold
            && s.price <= state.items.scrap
            && match &s.offer {
                Offer::Item(idx) => state.items.stacks(*idx) < ITEMS[*idx as usize].max_stacks,
                Offer::Mark(key) => {
                    state.player.weapon_mastery.get(key).copied().unwrap_or(1) < MASTERY_MAX
                }
                Offer::Upgrade(key) => state.mutations.stacks_of(key) < max_stacks(key),
                Offer::Repair => state.player.hp < state.player.max_hp,
                Offer::Relic(key) => !has_relic(&state.run_permanent_rewards, key),
                Offer::Surges(_) => state.items.surge_pack.is_none(),
                _ => true,
            }
    })
}

/// Buys slot `i`. `None` when it cannot be bought.
pub fn buy(state: &mut SimState, i: usize) -> Option<Vec<SimEvent>> {
    if !is_open(state) || !can_buy(state, i) {
        return None;
    }
    let bought = state.shop.slots[i].clone();
    state.items.scrap -= bought.price;
    state.shop.slots[i].sold = true;
    state.shop.slots[i].locked = false;
    let mut events = Vec::new();
    match bought.offer {
        Offer::Item(idx) => change_stacks(state, idx, true),
        Offer::Mark(key) => {
            let mark = state.player.weapon_mastery.entry(key).or_insert(1);
            *mark = (*mark + 1).min(MASTERY_MAX);
        }
        Offer::Upgrade(key) => {
            events = crate::sim::step::apply_mutation_choice(state, key);
        }
        Offer::Repair => {
            let heal = crate::sim::sectors::repair_amount(state, REPAIR_FRAC);
            state.player.hp = (state.player.hp + heal).min(state.player.max_hp);
        }
        Offer::Reinforce => {
            state.player.max_hp += REINFORCE_HULL;
            state.player.hp += REINFORCE_HULL;
        }
        Offer::Relic(key) => {
            events = crate::sim::step::apply_boss_perm_reward(state, key);
        }
        Offer::Surges(pack) => state.items.surge_pack = Some(pack),
        Offer::Crate => {
            // A crate is luckier than the shelf.
            if let Some(idx) = roll_item(state, &[], false, 1.5) {
                change_stacks(state, idx, true);
            }
        }
    }
    if state.shop.slots.iter().all(|s| s.sold) {
        state.shop.free_reroll = true;
    }
    Some(events)
}

pub fn reroll(state: &mut SimState) -> bool {
    let cost = reroll_cost(state);
    if !is_open(state) || cost > state.items.scrap {
        return false;
    }
    state.items.scrap -= cost;
    if state.shop.free_reroll {
        state.shop.free_reroll = false;
    } else if state.shop.spare_rerolls > 0 {
        state.shop.spare_rerolls -= 1;
    } else {
        state.shop.rerolls += 1;
    }
    stock(state);
    true
}

pub fn toggle_lock(state: &mut SimState, i: usize) -> bool {
    if !is_open(state) {
        return false;
    }
    match state.shop.slots.get_mut(i) {
        Some(s) if !s.sold => {
            s.locked = !s.locked;
            true
        }
        _ => false,
    }
}

pub fn sell(state: &mut SimState, idx: u8) -> bool {
    if !is_open(state) || state.items.stacks(idx) == 0 {
        return false;
    }
    let value = sell_value(state, idx);
    change_stacks(state, idx, false);
    state.items.scrap += value;
    true
}

/// Short name of an offer, for the card and the shopkeeper.
pub fn offer_name(offer: &Offer) -> String {
    match offer {
        Offer::Item(i) => ITEMS[*i as usize].name.to_string(),
        Offer::Mark(key) => try_get_weapon(key).map_or_else(|| key.clone(), |w| w.name),
        Offer::Upgrade(key) => mutation_def(key).map_or_else(|| key.to_string(), |m| m.title.to_string()),
        Offer::Repair => "Hull Repair".to_string(),
        Offer::Reinforce => "Hull Plating".to_string(),
        Offer::Relic(key) => PERM_REWARD_POOL
            .iter()
            .find(|r| r.key == *key)
            .map_or_else(|| key.to_string(), |r| r.title.to_string()),
        Offer::Surges(_) => "Surge Bundle".to_string(),
        Offer::Crate => "Mystery Crate".to_string(),
    }
}

/// Tier shown on the card, 1 to 4.
pub fn offer_tier(offer: &Offer) -> u8 {
    match offer {
        Offer::Item(i) => ITEMS[*i as usize].tier,
        other => {
            let base = match other {
                Offer::Relic(_) => PRICE_RELIC,
                Offer::Mark(_) | Offer::Upgrade(_) => PRICE_MUTATION,
                Offer::Reinforce => PRICE_REINFORCE,
                _ => PRICE_REPAIR,
            };
            TIER_PRICE.iter().filter(|&&p| p <= base).count().max(1) as u8
        }
    }
}

/// What the hangar gives a new run: spare rerolls and a common item.
pub fn start_run(state: &mut SimState) {
    state.shop.spare_rerolls = state.meta.shop_rerolls();
    if state.meta.starting_common_item() {
        let common: Vec<u8> = (0..ITEMS.len() as u8)
            .filter(|&i| ITEMS[i as usize].tier == 1 && !ITEMS[i as usize].cursed)
            .collect();
        let pick = common[state.rng.index(common.len())];
        change_stacks(state, pick, true);
    }
}
