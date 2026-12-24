//! Stops between waves: the shop, events and the choice of the next sector.
//!
//! Clearing a wave queues its stops (`queue_after_wave`). Once no reward or card draft is open,
//! `advance` opens the next one: `SimState::pending_stop` is set and `step` waits, exactly like it
//! does for a boss reward. The app shows the matching screen, applies the player's choices through
//! the sim (each one recorded as a `RunChangeKind`), and leaves with `close_stop`.
//!
//! Order after a boss: victory (wave 40), boss reward, card drafts, shop, sector choice.

use crate::sim::state::{SimEvent, SimState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Shop,
    Event,
    Sector,
}

/// Queues the stops that follow a cleared wave. `boss` is true when it was a boss wave.
pub fn queue_after_wave(state: &mut SimState, cleared_wave: i32, boss: bool) {
    if boss || cleared_wave % 5 == 3 {
        state.stops.push(Stop::Shop);
    }
    if boss {
        state.stops.push(Stop::Sector);
    } else if crate::sim::sectors::event_due(state) {
        state.stops.push(Stop::Event);
    }
}

// What sector rewards and events need from the shop.
pub fn scrap(state: &SimState) -> i32 {
    state.items.scrap
}

pub fn add_scrap(state: &mut SimState, amount: i32) {
    state.items.scrap = state.items.scrap.saturating_add(amount.max(0));
    state.items.earned = state.items.earned.saturating_add(amount.max(0));
}

/// False when there is not enough.
pub fn try_spend_scrap(state: &mut SimState, amount: i32) -> bool {
    let enough = state.items.scrap >= amount;
    if enough {
        state.items.scrap -= amount;
    }
    enough
}

/// One shop reroll is free.
pub fn add_free_reroll(state: &mut SimState) {
    state.shop.spare_rerolls = state.shop.spare_rerolls.saturating_add(1);
}

/// Rarer stock at the next shop.
pub fn add_shop_luck(state: &mut SimState) {
    state.shop.luck_waiting = true;
}

/// Prepares a stop. Returns false to skip it.
fn open(state: &mut SimState, stop: Stop, events: &mut Vec<SimEvent>) -> bool {
    let _ = events;
    match stop {
        Stop::Shop => {
            crate::sim::shop::open(state);
            true
        }
        Stop::Event => crate::sim::sectors::open_event(state),
        Stop::Sector => crate::sim::sectors::open_offers(state),
    }
}

/// True while the sim must wait for the player to choose something.
pub fn waiting(state: &SimState) -> bool {
    state.victory_pending
        || state.pending_boss_reward.is_some()
        || state.pending_mutation_offer.is_some()
        || state.pending_stop.is_some()
}

/// Opens the next queued stop when nothing else is open. Runs at the end of every step.
pub(crate) fn advance(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.game_over || state.player.hp <= 0 || state.wave_active {
        return;
    }
    while !waiting(state) && !state.stops.is_empty() {
        let stop = state.stops.remove(0);
        if open(state, stop, events) {
            state.pending_stop = Some(stop);
            events.push(SimEvent::StopOpened(stop));
        }
    }
}

/// The player leaves the open stop. The next wave waits its full countdown again.
pub fn close_stop(state: &mut SimState) {
    if state.pending_stop.take().is_some() {
        state.last_wave_clear = state.time;
    }
}
