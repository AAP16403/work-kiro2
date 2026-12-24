//! Sectors: offers, rules, rewards, events, arena changes, saving and replays.
use std::time::Duration;

use plouto_rs::save::run_save::{decode, encode, Restore};
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::intermission::Stop;
use plouto_rs::sim::math::{arena_inside, Vec2};
use plouto_rs::sim::replay::{replay_and_verify_prepared, state_hash, Recorder};
use plouto_rs::sim::sectors::{
    self, def, roll_offers, Reward, Rule, SectorRules, EVENT_COUNT, SECTORS,
};
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::{
    apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, step,
};

const DT: f32 = 1.0 / 60.0;
const SHAPES: [&str; 4] = ["circle", "donut", "cross", "diamond"];

fn fresh(seed: u64, map: &str) -> SimState {
    SimState::new(RunSetup {
        seed,
        map_type: map.to_string(),
        view_w: 1280,
        view_h: 720,
        ..RunSetup::default()
    })
}

fn kind_with(rule: Rule) -> u8 {
    SECTORS.iter().position(|d| d.rule == rule).unwrap() as u8
}

fn kind_paying(reward: Reward) -> u8 {
    SECTORS.iter().position(|d| d.reward == reward).unwrap() as u8
}

/// Puts the run in a sector as the choice screen would.
fn enter(state: &mut SimState, kind: u8) {
    state.sector.kind = kind;
    state.sector.number = 1;
    state.sector.rules = SectorRules::of(def(kind).rule);
    sectors::enter_arena(state, def(kind).shape);
}

/// Starts wave `wave` and returns once its enemies are in.
fn start_wave(state: &mut SimState, wave: i32) {
    state.wave = wave;
    state.wave_active = false;
    state.enemies.clear();
    state.last_wave_clear = state.time - 10.0;
    step(state, &SimInput::default(), DT);
    assert!(state.wave_active);
}

fn bot(state: &SimState, frame: usize) -> SimInput {
    let radial = state.player.pos.normalized();
    let orbit = if radial.length_squared() > 0.0 { radial.perp() } else { Vec2::new(1.0, 0.0) };
    let inward = if state.player.pos.length() > state.room_radius * 0.72 { -radial } else { Vec2::ZERO };
    let target = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0)
        .map(|e| e.pos)
        .min_by(|a, b| (*a - state.player.pos).length().total_cmp(&(*b - state.player.pos).length()));
    let aim = target.unwrap_or(state.player.pos + Vec2::new(100.0, 0.0));
    let to = aim - state.player.pos;
    let gap = if to.length() > 280.0 { to.normalized() } else if to.length() < 120.0 { -to.normalized() } else { Vec2::ZERO };
    SimInput {
        move_dir: (orbit * 0.8 + inward + gap).normalized(),
        aim_world: aim,
        fire_held: true,
        dash_pressed: frame % 100 == 50,
        ultra_pressed: state.player.ultra_charges > 0,
        ..SimInput::default()
    }
}

fn keep_alive(state: &mut SimState) {
    state.player.hp = state.player.max_hp.max(400);
}

/// Answers every open choice and records it.
fn answer(state: &mut SimState, rec: Option<&mut Recorder>) {
    let mut rec = rec;
    if let Some(offer) = state.pending_boss_reward.clone() {
        let (t, p) = (offer.temp_options[0], offer.perm_options[0]);
        apply_boss_temp_reward(state, t.key, t.duration);
        apply_boss_perm_reward(state, p.key);
        if let Some(r) = rec.as_deref_mut() {
            r.push_reward(t.key, t.duration, p.key);
        }
    }
    if let Some(key) = state.pending_mutation_offer.as_ref().map(|o| o.options[0].key) {
        apply_mutation_choice(state, key);
        if let Some(r) = rec.as_deref_mut() {
            r.push_change(
                plouto_rs::sim::replay::RunChangeKind::MutationPicked(key.to_string()),
                state,
            );
        }
    }
    if let Some(change) = sectors::answer_stop(state) {
        if let Some(r) = rec {
            r.push_change(change, state);
        }
    }
}

#[test]
fn offers_follow_the_rules() {
    let mut hidden_seen = false;
    for seed in 0..600u64 {
        let mut done = vec![0u8];
        for number in 1..12u32 {
            let offers = roll_offers(seed, number, &done, 5);
            assert_eq!(offers, roll_offers(seed, number, &done, 5), "same seed, same offers");
            assert_eq!(offers.len(), 3);
            let kinds: Vec<u8> = offers.iter().map(|o| o.kind).collect();
            assert!(kinds[0] != kinds[1] && kinds[1] != kinds[2] && kinds[0] != kinds[2]);
            assert!(kinds.iter().all(|&k| k > 0));
            let recent = &done[done.len().saturating_sub(2)..];
            assert!(kinds.iter().all(|k| !recent.contains(k)), "seed {seed} sector {number}");
            assert!(kinds.iter().any(|&k| def(k).shape != def(kinds[0]).shape));
            assert!(offers.iter().any(|o| !o.hidden && def(o.kind).threat == 1));
            let hidden = offers.iter().filter(|o| o.hidden).count();
            assert!(hidden <= 1 && (number >= 3 || hidden == 0));
            hidden_seen |= hidden == 1;
            done.push(kinds[(seed as usize + number as usize) % 3]);
        }
    }
    assert!(hidden_seen);
    for d in &SECTORS[1..] {
        assert_eq!(d.reward.value(), d.threat, "{}: more threat pays more", d.name);
        assert!(!d.rule_text.is_empty());
    }
    assert!(SECTORS.len() >= 17);
}

#[test]
fn rules_change_the_waves() {
    // (wave, total, of the favoured class, elites, hull, speed)
    let sample = |kind: u8| {
        let (mut total, mut snipers, mut elites, mut hull, mut speed) = (0, 0, 0, 0.0, 0.0);
        for seed in 0..40 {
            let mut s = fresh(seed, "circle");
            enter(&mut s, kind);
            start_wave(&mut s, 12);
            total += s.enemies.len();
            snipers += s.enemies.iter().filter(|e| e.behavior == "sniper").count();
            elites += s.enemies.iter().filter(|e| e.is_elite).count();
            hull += s.enemies.iter().filter(|e| e.behavior == "chaser" && !e.is_elite).map(|e| e.max_hp as f32).next().unwrap_or(0.0);
            speed += s.enemies.iter().filter(|e| e.behavior == "chaser" && !e.is_elite).map(|e| e.speed).next().unwrap_or(0.0);
        }
        (total, snipers, elites, hull, speed)
    };
    let home = sample(0);
    let deck = sample(kind_with(Rule::Favor("marksmen")));
    assert!(deck.1 > deck.0 / 2 && deck.1 > home.1 * 2, "snipers {} of {}", deck.1, deck.0);
    assert!(sample(kind_with(Rule::Elites)).2 > home.2 * 3 / 2);
    let fast = sample(kind_with(Rule::Fast));
    assert!(fast.4 > home.4 && fast.3 < home.3);
    let few = sample(kind_with(Rule::Few));
    assert!(few.0 < home.0 * 4 / 5, "{} of {}", few.0, home.0);
    assert!(few.3 > home.3 * 1.2);
}

#[test]
fn rules_add_their_hazards() {
    for (rule, name) in [(Rule::Meteors, "meteor_shower"), (Rule::Flares, "solar_flare")] {
        for wave in [6, 7, 8, 9, 10] {
            let mut s = fresh(3, "circle");
            enter(&mut s, kind_with(rule));
            start_wave(&mut s, wave);
            assert_eq!(s.arena_event.as_ref().map(|e| e.kind_name()), Some(name));
        }
    }
    let mut s = fresh(3, "circle");
    enter(&mut s, kind_with(Rule::WarFront));
    assert_eq!(s.squads.tempo, 2.0);

    // Fallen enemies leave acid that goes away again.
    let mut s = fresh(3, "circle");
    enter(&mut s, kind_with(Rule::Acid));
    sectors::on_kill(&mut s, 1, Vec2::new(200.0, 0.0), false, &mut Vec::new());
    assert!(s.traps.iter().any(|t| t.kind == "acid_pool" && t.ttl < 4.0 && t.armed_delay > 0.5));

    // Repairs are halved; new hull from a level is not.
    let mut s = fresh(3, "circle");
    enter(&mut s, kind_with(Rule::DryDock));
    s.player.hp = 70;
    sectors::on_step(&mut s, (50, 100), &mut Vec::new());
    assert_eq!(s.player.hp, 60);
    s.player.max_hp = 110;
    s.player.hp = 60;
    sectors::on_step(&mut s, (50, 100), &mut Vec::new());
    assert_eq!(s.player.hp, 60);

    // A slow wave calls the hunter once.
    let mut s = fresh(3, "donut");
    enter(&mut s, kind_with(Rule::Hunted));
    start_wave(&mut s, 7);
    let before = s.enemies.len();
    s.time += sectors::HUNTER_AFTER_S + 1.0;
    let mut events = Vec::new();
    let before_hull = (s.player.hp, s.player.max_hp);
    sectors::on_step(&mut s, before_hull, &mut events);
    let before_hull = (s.player.hp, s.player.max_hp);
    sectors::on_step(&mut s, before_hull, &mut events);
    assert_eq!(s.enemies.len(), before + 1);
    assert!(s.enemies.last().unwrap().is_elite);
}

#[test]
fn rewards_pay_what_the_card_says() {
    let pay = |reward: Reward| {
        let mut s = fresh(5, "circle");
        enter(&mut s, kind_paying(reward));
        s.player.hp = 40;
        let before = s.clone();
        for wave in 0..5 {
            sectors::on_wave_clear(&mut s, wave == 4);
        }
        assert!(!s.sector.paid.is_empty(), "{reward:?}");
        (before, s)
    };
    let (a, b) = pay(Reward::Repair);
    assert_eq!(b.player.hp, a.player.hp + 25);
    let (a, b) = pay(Reward::Reroll);
    assert_eq!(b.shop.spare_rerolls, a.shop.spare_rerolls + 1);
    let (a, b) = pay(Reward::Scrap);
    assert_eq!(b.items.scrap, a.items.scrap + 40);
    let (_, b) = pay(Reward::Luck);
    assert!(b.shop.luck_waiting);
    let (_, b) = pay(Reward::Pick);
    assert_eq!(b.pending_level_ups, 1);
    let (_, b) = pay(Reward::Stardust);
    assert_eq!(b.run_stats.bonus_stardust, 40);
    let (a, b) = pay(Reward::Relic);
    assert_eq!(b.run_permanent_rewards.len(), a.run_permanent_rewards.len() + 1);
    let (_, mut b) = pay(Reward::Epic);
    step(&mut b, &SimInput::default(), DT);
    let offer = b.pending_mutation_offer.expect("the bonus draft");
    assert!(offer.rarities.contains(&plouto_rs::sim::mutations::Rarity::Epic));

    let mut s = fresh(5, "circle");
    enter(&mut s, kind_paying(Reward::Drops));
    let had = s.powerups.len();
    start_wave(&mut s, 6);
    assert!(s.powerups.len() > had);
}

#[test]
fn every_event_pays_out_as_shown() {
    for id in 0..EVENT_COUNT {
        let mut base = fresh(9, "circle");
        base.player.hp = 60;
        base.items.scrap = 100;
        base.pending_stop = Some(Stop::Event);
        base.sector.event = Some(id);
        let view = sectors::event_view(&base, id);
        assert!(view.choices.len() >= 2);
        for (i, choice) in view.choices.iter().enumerate() {
            let mut s = base.clone();
            sectors::choose_event(&mut s, i);
            if !choice.enabled {
                assert_eq!(s.pending_stop, Some(Stop::Event));
                continue;
            }
            assert_eq!(s.pending_stop, None, "event {id} choice {i}");
            assert!(s.player.hp > 0 && s.player.hp <= s.player.max_hp);
            let relics = |s: &SimState| s.run_permanent_rewards.len();
            match (id, i) {
                (0, 0) => assert!(s.player.max_hp == 80 && relics(&s) == 1),
                (1, 0) => assert!(s.items.scrap < 100 && relics(&s) <= 1),
                (2, 0) => assert!(s.sector.drone_waves == 3 && s.player.drone_until > s.time),
                (2, 1) => assert_eq!(s.items.scrap, 130),
                (3, 0) => {
                    assert!(s.sector.bounty);
                    start_wave(&mut s, 3);
                    let champion = s.sector.champion.expect("champion");
                    assert!(s.enemies.iter().any(|e| e.id == champion && e.is_elite));
                    let drops = s.powerups.len();
                    sectors::on_kill(&mut s, champion, Vec2::ZERO, false, &mut Vec::new());
                    assert_eq!(s.powerups.len(), drops + 3);
                }
                (4, 0) => assert_eq!(s.player.hp, 90),
                (4, 1) => assert_eq!(s.player.max_hp, 115),
                (5, 0) => assert!(s.player.hp == 45 && s.player.ultra_charges == base.player.ultra_charges + 1),
                (6, 0) => assert!(s.level == 2 && s.sector.tough_next),
                (7, 0) => assert!(s.player.hp == 40 && s.run_stats.bonus_stardust == 25),
                (8, 0) => assert_eq!(s.player.shield, base.player.shield + 40),
                (8, 1) => assert_eq!(s.rerolls_left, base.rerolls_left + 2),
                _ => assert_eq!(state_hash_without_stop(&s), state_hash_without_stop(&base), "{id}: leave does nothing"),
            }
        }
    }
}

fn state_hash_without_stop(s: &SimState) -> (i32, i32, i32, usize, u8) {
    (s.player.hp, s.player.max_hp, s.player.shield, s.run_permanent_rewards.len(), s.rerolls_left)
}

#[test]
fn the_arena_can_change_between_any_two_shapes() {
    for from in SHAPES {
        for to in SHAPES {
            let mut s = fresh(4, from);
            start_wave(&mut s, 9);
            for f in 0..240 {
                answer(&mut s, None);
                keep_alive(&mut s);
                let input = bot(&s, f);
                step(&mut s, &input, DT);
            }
            s.player.pos = Vec2::new(s.room_radius, s.room_radius);
            s.powerups.push(plouto_rs::sim::powerup::PowerUp::new(
                Vec2::new(-s.room_radius, 0.0),
                "heal",
                None,
            ));
            sectors::enter_arena(&mut s, to);
            assert!(s.enemies.is_empty() && s.traps.is_empty() && s.projectiles.is_empty());
            assert!(arena_inside(s.player.pos, s.room_radius, to), "{from} to {to}");
            assert!(s.powerups.iter().all(|p| arena_inside(p.pos, s.room_radius, to)));
            start_wave(&mut s, 11);
            for f in 0..600 {
                answer(&mut s, None);
                keep_alive(&mut s);
                let input = bot(&s, f);
                step(&mut s, &input, DT);
                assert!(arena_inside(s.player.pos, s.room_radius + 1.0, to), "{from} to {to}");
                for e in &s.enemies {
                    assert!(arena_inside(e.pos, s.room_radius + e.radius, to), "{from} to {to}: {}", e.behavior);
                }
            }
        }
    }
}

#[test]
fn every_boss_fights_on_every_shape() {
    let results: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = SHAPES
            .iter()
            .map(|&shape| {
                scope.spawn(move || {
                    let mut out = Vec::new();
                    for wave in (5..=40).step_by(5) {
                        let mut s = fresh(21, shape);
                        s.player.damage = 60 + wave * 25;
                        start_wave(&mut s, wave);
                        let boss = s.enemies.iter().find(|e| e.is_boss()).expect("boss").clone();
                        let mut f = 0;
                        while s.wave == wave && f < 60 * 240 {
                            answer(&mut s, None);
                            keep_alive(&mut s);
                            let input = bot(&s, f);
                            step(&mut s, &input, DT);
                            f += 1;
                            for e in s.enemies.iter().filter(|e: &&Enemy| e.is_boss()) {
                                assert!(arena_inside(e.pos, s.room_radius + e.radius, shape), "{} left the {shape}", e.behavior);
                            }
                        }
                        out.push(format!("{} {shape} {} {:.0}s", wave, boss.behavior, f as f32 * DT));
                        assert!(s.wave > wave, "{} could not be beaten on {shape}", boss.behavior);
                    }
                    out
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    println!("{}", results.join("\n"));
}

/// A seed whose first sector holds an event.
fn event_seed() -> u64 {
    (1..).find(|&seed| fresh(seed, "circle").sector.event_after > 0).unwrap()
}

#[test]
fn saves_continue_at_an_event_and_a_sector_choice() {
    let mut state = fresh(event_seed(), "circle");
    let mut rec = Recorder::from_state(&state, 1280, 720);
    let mut frame = 0;
    for stop in [Stop::Event, Stop::Sector] {
        while state.pending_stop != Some(stop) {
            answer(&mut state, Some(&mut rec));
            keep_alive(&mut state);
            let input = bot(&state, frame);
            step(&mut state, &input, DT);
            rec.push_frame(&input);
            frame += 1;
            assert!(frame < 100_000, "never reached {stop:?}");
        }
        let saved = decode(&encode(&rec, &state)).expect("intact save");
        let mut restore = Restore::new(saved.recording);
        restore.before_step = Some(keep_alive);
        while !restore.advance(Duration::from_millis(5)) {}
        let (again, _) = restore.finish().expect("rebuilt state matches");
        assert_eq!(state_hash(&again), state_hash(&state));
        assert_eq!(again.pending_stop, Some(stop));
    }
}

#[test]
fn a_run_with_choices_replays() {
    let sturdy = |s: &mut SimState| {
        s.player.max_hp = 100_000;
        s.player.hp = 100_000;
    };
    let mut state = fresh(event_seed(), "circle");
    let mut rec = Recorder::from_state(&state, 1280, 720);
    sturdy(&mut state);
    let mut frame = 0;
    while state.sector.number < 2 || frame % 600 != 0 {
        answer(&mut state, Some(&mut rec));
        let input = bot(&state, frame);
        step(&mut state, &input, DT);
        rec.push_frame(&input);
        frame += 1;
        assert!(frame < 200_000);
    }
    let result = replay_and_verify_prepared(&rec.finalize(&state), sturdy);
    assert!(result.matches, "{:?} at {:?}", result.error, result.first_mismatch_frame);
}

#[test]
fn full_runs_reach_the_last_sector() {
    std::thread::scope(|scope| {
        for seed in 0..6u64 {
            scope.spawn(move || {
                let mut s = fresh(100 + seed, SHAPES[seed as usize % 4]);
                let mut frame = 0;
                while s.wave <= 40 && frame < 200_000 {
                    answer(&mut s, None);
                    if s.victory_pending {
                        break;
                    }
                    keep_alive(&mut s);
                    let input = bot(&s, frame);
                    step(&mut s, &input, DT);
                    frame += 1;
                }
                assert!(s.won, "seed {seed} stopped at wave {}", s.wave);
                assert_eq!(s.sector.number, 7, "eight sectors");
            });
        }
    });
}
