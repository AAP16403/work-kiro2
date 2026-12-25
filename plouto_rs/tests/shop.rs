//! The station shop: items, scrap, prices, the shelf, and saving in the middle of a visit.
use std::time::Duration;

use plouto_rs::save::run_save::{decode, encode, Restore};
use plouto_rs::sim::intermission::{close_stop, Stop};
use plouto_rs::sim::items::{self, item_index, Special, Stat, ITEMS, STAT_COUNT, TAGS};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::{replay_and_verify, state_hash, Recorder, RunChangeKind};
use plouto_rs::sim::shop::{self, Offer, SLOTS};
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::{
    apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, step,
};

const DT: f32 = 1.0 / 60.0;

fn fresh(seed: u64) -> SimState {
    SimState::new(RunSetup {
        seed,
        view_w: 1280,
        view_h: 720,
        ..RunSetup::default()
    })
}

fn at_shop(seed: u64, wave: i32, scrap: i32) -> SimState {
    let mut state = fresh(seed);
    state.wave = wave + 1;
    state.items.scrap = scrap;
    state.pending_stop = Some(Stop::Shop);
    shop::open(&mut state);
    state
}

fn give(state: &mut SimState, key: &str) {
    items::change_stacks(state, item_index(key).unwrap(), true);
}

/// Ends the running wave on the next step.
fn clear_wave(state: &mut SimState) {
    state.wave_active = true;
    state.enemies.clear();
    state.pending_splits.clear();
    step(state, &SimInput::default(), DT);
}

fn enemy_bullet(state: &mut SimState) {
    state.player.invincibility_timer = 0.0;
    state.projectiles.push(Projectile::new(
        state.player.pos,
        Vec2::ZERO,
        12,
        1.0,
        "enemy",
        "bullet",
    ));
}

/// The number in the game that each stat moves.
fn reading(state: &SimState, stat: Stat) -> f32 {
    let sheet = state.stat_sheet();
    match stat {
        Stat::Damage => state.player_power(),
        Stat::FireRate => sheet.shots_per_second,
        Stat::CritChance => state.effective_crit_chance(),
        Stat::CritDamage => state.effective_crit_mult(),
        Stat::MoveSpeed => state.effective_player_speed(),
        Stat::DashRecharge => 1.0 / state.effective_dash_cd_mult(),
        Stat::MaxHull => state.player.max_hp as f32,
        // Armour lowers damage taken.
        Stat::Armour => -state.items.stats.value(Stat::Armour),
        other => state.items.stats.value(other),
    }
}

#[test]
fn every_item_changes_what_its_card_says() {
    assert!(ITEMS.len() >= 48);
    let mut keys = std::collections::BTreeSet::new();
    let (mut trades, mut specials, mut cursed) = (0, 0, 0);
    for (i, def) in ITEMS.iter().enumerate() {
        assert!(keys.insert(def.key), "{} twice", def.key);
        assert!(plouto_rs::render::icons::items::has_item_icon(def.key), "{}", def.key);
        let base = fresh(1);
        let mut with = fresh(1);
        items::change_stacks(&mut with, i as u8, true);
        for &(stat, v) in def.mods {
            let (a, b) = (reading(&base, stat), reading(&with, stat));
            assert!((b - a) * v > 0.0, "{}: {stat:?} {a} -> {b}, card says {v}", def.key);
        }
        if def.mods.is_empty() {
            assert!(def.special != Special::None && !def.text.is_empty(), "{}", def.key);
            assert!(with.items.has(def.special));
        }
        items::change_stacks(&mut with, i as u8, false);
        assert_eq!(with.player.max_hp, base.player.max_hp, "{} leaves hull behind", def.key);
        assert_eq!(with.items.stats, base.items.stats);
        trades += usize::from(def.mods.iter().any(|m| m.1 < 0.0));
        specials += usize::from(def.special != Special::None);
        cursed += usize::from(def.cursed);
    }
    assert!(trades * 2 >= ITEMS.len(), "{trades} trade-offs");
    assert!(specials >= 10 && cursed >= 6);
    assert_eq!(STAT_COUNT, 20);
}

#[test]
fn sets_add_up_and_armour_and_speed_stay_bounded() {
    let mut state = fresh(2);
    for tag in TAGS {
        assert_eq!(tag.set_bonus().len(), 3);
    }
    let before = state.items.stats.raw(Stat::CritDamage);
    give(&mut state, "hot_rounds");
    give(&mut state, "hot_rounds");
    assert!(state.items.stats.raw(Stat::CritDamage) > before, "the third gunner point gives a bonus");
    for _ in 0..30 {
        give(&mut state, "iron_curse");
        give(&mut state, "jet_grease");
    }
    assert!(state.items.stats.value(Stat::Armour) >= 0.55);
    assert!(state.items.stats.value(Stat::MoveSpeed) <= 1.4);
}

#[test]
fn special_rules_do_what_they_say() {
    // First hit of the wave.
    let mut state = fresh(3);
    give(&mut state, "ablative_skin");
    state.last_wave_clear = -100.0;
    step(&mut state, &SimInput::default(), DT);
    assert!(state.items.block_ready);
    let hp = state.player.hp;
    enemy_bullet(&mut state);
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.hp, hp, "blocked");
    enemy_bullet(&mut state);
    step(&mut state, &SimInput::default(), DT);
    assert!(state.player.hp < hp, "only the first");

    // Wave pay, interest, shield and repair.
    let mut plain = fresh(3);
    plain.items.scrap = 200;
    clear_wave(&mut plain);
    assert_eq!(plain.items.scrap, 200 + items::SCRAP_WAVE_CLEAR + 1);
    let mut state = fresh(3);
    state.items.scrap = 1000;
    give(&mut state, "credit_chip");
    give(&mut state, "buffer_pack");
    give(&mut state, "patch_swarm");
    state.player.hp = 50;
    clear_wave(&mut state);
    let paid = state.items.scrap - 1000;
    let gain = state.items.stats.value(Stat::ScrapGain);
    let full = (items::SCRAP_WAVE_CLEAR + 1 + items::INTEREST_MAX) as f32;
    assert_eq!(paid, (full * gain).floor() as i32);
    assert_eq!(state.player.shield, 14);
    assert_eq!(state.player.hp, 50 + items::PATCH_HEAL);

    // Below half hull.
    let mut state = fresh(3);
    give(&mut state, "cornered_core");
    let calm = state.effective_player_fire_rate();
    state.player.hp = state.player.max_hp / 3;
    assert!(state.effective_player_fire_rate() < calm);

    // Money rules.
    let mut state = at_shop(3, 8, 0);
    let (full, reroll, sale) = (
        shop::price(&state, 22),
        shop::reroll_cost(&state),
        state.items.sell_frac(),
    );
    give(&mut state, "station_pass");
    give(&mut state, "haggle_bot");
    give(&mut state, "appraiser");
    assert!(shop::price(&state, 22) < full);
    assert!(shop::reroll_cost(&state) < reroll);
    assert!((sale, state.items.sell_frac()) == (items::SELL_FRAC, items::APPRAISER_FRAC));
}

#[test]
fn prices_and_rerolls_rise_as_stated() {
    for wave in [3, 8, 23, 38] {
        let state = at_shop(4, wave, 0);
        for base in items::TIER_PRICE {
            let (b, w) = (base as f32, wave as f32);
            assert_eq!(shop::price(&state, base), (b + w + b * 0.1 * w).round() as i32);
        }
    }
    let mut state = at_shop(4, 10, 100_000);
    let mut last = shop::reroll_cost(&state);
    assert_eq!(last, 10);
    for _ in 0..4 {
        assert!(shop::reroll(&mut state));
        assert!(shop::reroll_cost(&state) > last);
        last = shop::reroll_cost(&state);
    }
    shop::open(&mut state);
    assert_eq!(shop::reroll_cost(&state), 10, "reset at the next shop");
}

#[test]
fn shelf_lock_sell_reroll_and_buy_out() {
    let mut state = at_shop(5, 8, 100_000);
    assert_eq!(state.shop.slots.len(), SLOTS);
    for slot in &state.shop.slots[..3] {
        assert!(matches!(slot.offer, Offer::Item(_)));
    }
    assert!(shop::toggle_lock(&mut state, 1));
    let kept = state.shop.slots[1].clone();
    shop::reroll(&mut state);
    assert_eq!(state.shop.slots[1], kept);
    close_stop(&mut state);
    state.wave += 5;
    state.pending_stop = Some(Stop::Shop);
    shop::open(&mut state);
    assert_eq!(state.shop.slots[1], kept, "locked to the next shop, at the same price");

    for i in 0..SLOTS {
        let before = state.items.scrap;
        if shop::buy(&mut state, i).is_some() {
            assert!(state.items.scrap < before);
            assert!(shop::buy(&mut state, i).is_none(), "sold once");
        }
    }
    // A repair at full hull cannot be bought, so the shelf may keep it.
    if state.shop.slots.iter().all(|s| s.sold) {
        assert_eq!(shop::reroll_cost(&state), 0);
        let before = state.items.scrap;
        assert!(shop::reroll(&mut state));
        assert_eq!(state.items.scrap, before);
        assert!(shop::reroll_cost(&state) > 0);
    }
    state.items.scrap = 0;
    assert!((0..SLOTS).all(|i| !shop::can_buy(&state, i)));

    give(&mut state, "rivets");
    let idx = item_index("rivets").unwrap();
    let owned = state.items.stacks(idx);
    let value = shop::sell_value(&state, idx);
    let full = shop::price(&state, ITEMS[idx as usize].price_base);
    assert_eq!(value, (full as f32 * state.items.sell_frac()).round() as i32);
    assert!(shop::sell(&mut state, idx));
    assert_eq!((state.items.scrap, state.items.stacks(idx)), (value, owned - 1));
}

#[test]
fn no_duplicate_uniques_and_something_is_always_affordable() {
    for seed in 0..30 {
        let mut state = at_shop(seed, 3 + (seed as i32 % 8) * 5, 1_000_000);
        for _ in 0..25 {
            let cap = shop::average_scrap(shop::shop_wave(&state));
            assert!(state.shop.slots.iter().any(|s| s.price <= cap), "seed {seed}");
            let mut seen = Vec::new();
            for s in &state.shop.slots {
                if let Offer::Item(i) = s.offer {
                    assert!(!seen.contains(&i), "same item twice on a shelf");
                    seen.push(i);
                }
            }
            for i in 0..SLOTS {
                shop::buy(&mut state, i);
            }
            shop::reroll(&mut state);
        }
        for &(i, n) in &state.items.owned {
            assert!(n <= ITEMS[i as usize].max_stacks, "{}", ITEMS[i as usize].key);
        }
    }
}

// --- A bot that plays, shops and records. ---

fn keep_alive(state: &mut SimState) {
    state.player.hp = state.player.max_hp.max(400);
}

fn bot(state: &SimState, frame: usize) -> SimInput {
    let radial = state.player.pos.normalized();
    let orbit = if radial.length_squared() > 1e-6 {
        radial.perp()
    } else {
        Vec2::new(1.0, 0.0)
    };
    let aim_world = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0)
        .map(|e| e.pos)
        .min_by(|a, b| {
            (*a - state.player.pos)
                .length_squared()
                .total_cmp(&(*b - state.player.pos).length_squared())
        })
        .unwrap_or(state.player.pos + Vec2::new(100.0, 0.0));
    let to = aim_world - state.player.pos;
    let approach = if to.length() > 280.0 {
        to.normalized()
    } else if to.length() < 120.0 {
        -to.normalized()
    } else {
        Vec2::ZERO
    };
    let inward = if state.player.pos.length() > state.room_radius * 0.7 {
        -radial
    } else {
        Vec2::ZERO
    };
    SimInput {
        move_dir: (orbit * 0.78 + inward + approach).normalized(),
        aim_world,
        fire_held: true,
        dash_pressed: frame % 100 == 50,
        ultra_pressed: state.player.ultra_charges > 0 && state.player.ultra_cd_until <= state.time,
        ..SimInput::default()
    }
}

struct Run {
    state: SimState,
    rec: Recorder,
    frame: usize,
}

impl Run {
    fn choose(&mut self) {
        if let Some(offer) = self.state.pending_boss_reward.clone() {
            let t = offer.temp_options[0];
            apply_boss_temp_reward(&mut self.state, t.key, t.duration);
            self.rec.push_reward(t.key, t.duration, "");
            apply_boss_perm_reward(&mut self.state, offer.perm_options[0].key);
            self.rec.push_reward("", 0, offer.perm_options[0].key);
        }
        if let Some(offer) = self.state.pending_mutation_offer.clone() {
            apply_mutation_choice(&mut self.state, offer.options[0].key);
            self.rec.push_change(
                RunChangeKind::MutationPicked(offer.options[0].key.to_string()),
                &self.state,
            );
        }
    }

    fn change(&mut self, change: RunChangeKind) {
        self.rec.push_change(change, &self.state);
    }

    fn tick(&mut self) {
        let input = bot(&self.state, self.frame);
        step(&mut self.state, &input, DT);
        self.rec.push_frame(&input);
        self.frame += 1;
    }

    /// Plays until a shop opens, topping up hull only when `immortal`.
    fn to_shop(&mut self, immortal: bool) {
        for _ in 0..200_000 {
            self.choose();
            if immortal {
                keep_alive(&mut self.state);
            }
            self.tick();
            if self.state.pending_stop == Some(Stop::Shop) {
                return;
            }
            if self.state.pending_stop.is_some() {
                close_stop(&mut self.state);
                self.change(RunChangeKind::StopClosed);
            }
        }
        panic!(
            "no shop: wave {} hp {} over {} enemies {}",
            self.state.wave,
            self.state.player.hp,
            self.state.game_over,
            self.state.enemies.len()
        );
    }

    fn leave(&mut self) {
        close_stop(&mut self.state);
        self.change(RunChangeKind::StopClosed);
    }

    /// One of each choice.
    fn shop_around(&mut self) {
        assert!(shop::toggle_lock(&mut self.state, 0));
        self.change(RunChangeKind::ShopLock(0));
        for i in 1..SLOTS {
            if shop::buy(&mut self.state, i).is_some() {
                self.change(RunChangeKind::ShopBuy(i as u8));
            }
        }
        if shop::reroll(&mut self.state) {
            self.change(RunChangeKind::ShopReroll);
        }
        if let Some(&(idx, _)) = self.state.items.owned.first() {
            assert!(shop::sell(&mut self.state, idx));
            self.change(RunChangeKind::ShopSell(idx));
        }
    }
}

#[test]
fn income_buys_a_couple_of_things_at_each_visit() {
    let mut run = Run {
        state: fresh(7_100),
        rec: Recorder::from_state(&fresh(7_100), 1280, 720),
        frame: 0,
    };
    for _ in 0..5 {
        run.to_shop(true);
        let wave = shop::shop_wave(&run.state);
        let good = shop::price(&run.state, items::TIER_PRICE[1]);
        let buys = run.state.items.scrap as f32 / good as f32;
        println!("wave {wave}: {} scrap, a tier II item costs {good}", run.state.items.scrap);
        assert!((0.8..=6.0).contains(&buys), "wave {wave}: {buys} tier II items");
        for i in 0..SLOTS {
            shop::buy(&mut run.state, i);
        }
        run.leave();
    }
}

#[test]
fn a_shop_visit_saves_continues_and_replays() {
    let setup = fresh(7_200);
    let mut run = Run {
        state: setup.clone(),
        rec: Recorder::from_state(&setup, 1280, 720),
        frame: 0,
    };
    run.to_shop(false);
    run.shop_around();
    // Saved with the shop still open.
    let saved = decode(&encode(&run.rec, &run.state)).expect("intact save");
    let mut restore = Restore::new(saved.recording);
    while !restore.advance(Duration::from_millis(5)) {}
    let (state, _) = restore.finish().expect("same state");
    assert_eq!(state_hash(&state), state_hash(&run.state));
    assert_eq!(state.pending_stop, Some(Stop::Shop));
    assert_eq!(state.shop.slots, run.state.shop.slots);
    assert_eq!(state.items.scrap, run.state.items.scrap);

    run.leave();
    for _ in 0..600 {
        run.choose();
        run.tick();
    }
    let dir = tempfile::tempdir().unwrap();
    let recording = run
        .rec
        .save_to_file(&run.state, &dir.path().join("shop.json"))
        .unwrap();
    let check = replay_and_verify(&recording);
    assert!(check.matches, "{:?}", check.error);
}

/// Hangar upgrades, ships and sectors all reach into the shop.
#[test]
fn hangar_ship_and_sector_bonuses_reach_the_shop() {
    use plouto_rs::sim::intermission::{add_shop_luck, scrap, try_spend_scrap, Stop};
    use plouto_rs::sim::meta::{MetaUpgrades, META_UPGRADES};
    use plouto_rs::sim::shop;
    use plouto_rs::sim::state::{RunSetup, SimState};
    let level_of = |key: &str| {
        let mut meta = MetaUpgrades::default();
        let i = META_UPGRADES.iter().position(|d| d.key == key).unwrap();
        meta.0[i] = 1;
        SimState::new(RunSetup { meta, ..RunSetup::default() })
    };
    let plain = SimState::new(RunSetup::default());
    assert!(plain.items.owned.is_empty() && plain.shop.spare_rerolls == 0);

    let armed = level_of("armoury");
    assert_eq!(armed.items.owned.len(), 1);

    let mut spare = level_of("restock");
    spare.pending_stop = Some(Stop::Shop);
    shop::open(&mut spare);
    assert_eq!(shop::reroll_cost(&spare), 0);
    assert!(shop::reroll(&mut spare));
    assert!(shop::reroll_cost(&spare) > 0, "only one reroll is free");

    let mut broker = level_of("broker");
    shop::open(&mut broker);
    assert!(shop::price(&broker, 50) < shop::price(&plain, 50));
    shop::open(&mut broker);
    assert_eq!(shop::price(&broker, 50), shop::price(&plain, 50), "only the first shop is cheaper");

    let mut lucky = SimState::new(RunSetup::default());
    add_shop_luck(&mut lucky);
    shop::open(&mut lucky);
    assert!(lucky.shop.luck > 1.0);
    shop::open(&mut lucky);
    assert_eq!(lucky.shop.luck, 1.0);

    lucky.items.scrap = 10;
    assert!(!try_spend_scrap(&mut lucky, 11) && try_spend_scrap(&mut lucky, 4));
    assert_eq!(scrap(&lucky), 6);
}
