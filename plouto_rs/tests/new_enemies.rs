//! The five newer enemies, the late-wave upgrades and wave themes, driven through `step()`.

use plouto_rs::sim::burrower;
use plouto_rs::sim::conductor;
use plouto_rs::sim::harvester;
use plouto_rs::sim::level::plan_wave_after;
use plouto_rs::sim::rng::SimRng;
use plouto_rs::sim::waves;
use plouto_rs::sim::powerup::PowerUp;
use plouto_rs::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use plouto_rs::sim::math::{arena_inside, clamp_entity_to_map, Vec2};
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::state_hash;
use plouto_rs::sim::splitter;
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;
use plouto_rs::sim::tether;

const DT: f32 = 1.0 / 60.0;
const MAPS: [&str; 4] = ["circle", "donut", "cross", "diamond"];

fn arena(map: &str, seed: u64, wave: i32) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed,
        map_type: map.to_string(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = wave;
    state.wave_active = true;
    state.runtime.enable_obstacles = false;
    state.player.hp = 100_000;
    state.player.max_hp = 100_000;
    state.player.pos = Vec2::new(0.0, -state.room_radius * 0.6);
    state.player.invincibility_timer = 0.0;
    state
}

fn add(state: &mut SimState, behavior: &str, pos: Vec2) -> u64 {
    let id = state.alloc_id();
    let mut e = Enemy::new(id, pos, 100_000, 90.0, behavior);
    e.spawn_index = state.enemy_spawn_count;
    state.enemy_spawn_count += 1;
    state.enemies.push(e);
    id
}

/// A spot inside every arena, `dx, dy` from the player.
fn near(state: &SimState, dx: f32, dy: f32) -> Vec2 {
    clamp_entity_to_map(state.player.pos + Vec2::new(dx, dy), state.room_radius, 24.0, &state.map_type)
}

fn get(state: &SimState, id: u64) -> &Enemy {
    state.enemies.iter().find(|e| e.id == id).expect("alive")
}

fn get_mut(state: &mut SimState, id: u64) -> &mut Enemy {
    state.enemies.iter_mut().find(|e| e.id == id).expect("alive")
}

fn count(state: &SimState, role: EnemyRole) -> usize {
    state.enemies.iter().filter(|e| e.role == role).count()
}

fn run(state: &mut SimState, seconds: f32) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..(seconds / DT) as usize {
        events.extend(step(state, &SimInput::default(), DT));
    }
    events
}

/// Destroys one enemy with a real player shot.
fn destroy(state: &mut SimState, id: u64) {
    for _ in 0..90 {
        let Some(e) = state.enemies.iter_mut().find(|e| e.id == id) else { return };
        e.hp = 1;
        let at = e.pos;
        state.projectiles.push(Projectile::new(at, Vec2::new(1.0, 0.0), 50, 1.0, "player", "bullet"));
        // A level-up would hold the sim for a card choice.
        state.pending_mutation_offer = None;
        step(state, &SimInput::default(), DT);
    }
    panic!("could not destroy it");
}

#[test]
fn a_splitter_breaks_rejoins_and_runs_out() {
    for map in MAPS {
        let mut state = arena(map, 3, 14);
        let at = near(&state, 0.0, 260.0);
        let id = add(&mut state, "splitter", at);
        destroy(&mut state, id);
        assert_eq!(count(&state, EnemyRole::Shard), 3, "{map}");
        run(&mut state, splitter::REJOIN_AFTER_S - 0.3);
        assert_eq!(count(&state, EnemyRole::Splitter), 0, "{map}: rejoined early");
        run(&mut state, 3.0);
        assert_eq!(count(&state, EnemyRole::Splitter), 1, "{map}: never rejoined");
        assert_eq!(count(&state, EnemyRole::Shard), 0, "{map}");
        let small = state.enemies.iter().find(|e| e.role == EnemyRole::Splitter).unwrap();
        assert!(small.radius < 18.0 && small.max_hp < 100_000, "{map}");
        assert!(arena_inside(small.pos, state.room_radius, map), "{map}");
        let small = small.id;
        destroy(&mut state, small);
        assert_eq!(count(&state, EnemyRole::Shard), 2, "{map}");
        run(&mut state, splitter::REJOIN_AFTER_S + 3.0);
        assert_eq!(count(&state, EnemyRole::Splitter), 0, "{map}: the last pieces must not rejoin");
    }
}

#[test]
fn a_lone_shard_does_not_rejoin_and_shards_are_capped() {
    let mut state = arena("circle", 4, 14);
    let id = add(&mut state, "splitter", Vec2::new(0.0, 0.0));
    destroy(&mut state, id);
    run(&mut state, 0.6);
    let shards: Vec<u64> = state.enemies.iter().map(|e| e.id).collect();
    destroy(&mut state, shards[0]);
    destroy(&mut state, shards[1]);
    run(&mut state, 9.0);
    assert_eq!(count(&state, EnemyRole::Splitter), 0);
    for i in 0..5 {
        let id = add(&mut state, "splitter", Vec2::new(-200.0 + 90.0 * i as f32, 0.0));
        destroy(&mut state, id);
    }
    assert!(count(&state, EnemyRole::Shard) <= splitter::MAX_SHARDS);
}

#[test]
fn a_slam_warns_first_and_is_left_on_foot_or_by_dash() {
    let mut state = arena("circle", 5, 14);
    let at = near(&state, 0.0, 70.0);
    let id = add(&mut state, "splitter", at);
    get_mut(&mut state, id).attack_cd = 0.0;
    let (mut warned, mut hit_at, hp) = (0.0, None, state.player.hp);
    for frame in 0..(3.0 / DT) as usize {
        step(&mut state, &SimInput::default(), DT);
        if get(&state, id).ai.sub_state == EnemySubState::SplitterWindup {
            warned += DT;
        }
        if state.player.hp < hp && hit_at.is_none() {
            hit_at = Some(frame);
        }
    }
    assert!(warned >= 0.55 && hit_at.is_some(), "warned {warned}, {hit_at:?}");
    // Walking away during the warning is enough.
    let mut state = arena("circle", 5, 14);
    let at = near(&state, 0.0, 70.0);
    let id = add(&mut state, "splitter", at);
    get_mut(&mut state, id).attack_cd = 0.0;
    let hp = state.player.hp;
    for _ in 0..(3.0 / DT) as usize {
        let warning = get(&state, id).ai.sub_state == EnemySubState::SplitterWindup;
        let input = SimInput {
            move_dir: if warning { Vec2::new(-1.0, 0.0) } else { Vec2::ZERO },
            ..SimInput::default()
        };
        step(&mut state, &input, DT);
        if get(&state, id).ai.sub_state == EnemySubState::SplitterSlam {
            break;
        }
    }
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.hp, hp);
    let _ = state_hash(&state);
}

fn twins(map: &str) -> (SimState, u64, u64) {
    let mut state = arena(map, 8, 17);
    let (a, b) = (near(&state, -190.0, 110.0), near(&state, 190.0, 110.0));
    let (a, b) = (add(&mut state, "tether", a), add(&mut state, "tether", b));
    // Give them a step to pair before either wants to attack.
    for e in &mut state.enemies {
        e.attack_cd = 1.0;
    }
    (state, a, b)
}

#[test]
fn the_beam_warns_sweeps_once_and_a_dash_goes_through() {
    for map in MAPS {
        let (mut state, a, b) = twins(map);
        step(&mut state, &SimInput::default(), DT);
        assert_eq!(get(&state, a).twin.partner, b);
        get_mut(&mut state, a).attack_cd = 0.0;
        let (mut warned, mut hits, mut hp) = (0.0, 0, state.player.hp);
        for _ in 0..(4.0 / DT) as usize {
            step(&mut state, &SimInput::default(), DT);
            let e = get(&state, a);
            if e.ai.sub_state == EnemySubState::TetherWindup {
                warned += DT;
                assert_eq!(state.player.hp, hp, "{map}: hurt during the warning");
            }
            hits += u32::from(state.player.hp < hp);
            hp = state.player.hp;
            assert!(arena_inside(get(&state, b).pos, state.room_radius, map), "{map}");
        }
        assert!(warned >= 0.8, "{map}: warned {warned}");
        assert_eq!(hits, 1, "{map}");
        assert!(state.enemies.iter().all(|e| e.ai.sub_state == EnemySubState::None), "{map}: a twin kept sweeping");
        // Invulnerable, as during a dash, is safe.
        let (mut state, a, _) = twins(map);
        step(&mut state, &SimInput::default(), DT);
        get_mut(&mut state, a).attack_cd = 0.0;
        let hp = state.player.hp;
        for _ in 0..(3.0 / DT) as usize {
            state.player.invincibility_timer = 0.1;
            step(&mut state, &SimInput::default(), DT);
        }
        assert_eq!(state.player.hp, hp, "{map}");
    }
}

#[test]
fn breaking_one_twin_enrages_the_other_for_a_while() {
    let (mut state, a, b) = twins("circle");
    step(&mut state, &SimInput::default(), DT);
    destroy(&mut state, a);
    step(&mut state, &SimInput::default(), DT);
    assert!(get(&state, b).twin.enrage > tether::ENRAGE_S - 0.2);
    run(&mut state, tether::ENRAGE_S + 0.1);
    assert_eq!(get(&state, b).twin.enrage, 0.0);
    assert_eq!(get(&state, b).twin.partner, 0);
}

#[test]
fn a_burrower_cannot_be_hit_below_marks_a_ring_and_lies_stunned() {
    for map in MAPS {
        let mut state = arena(map, 12, 19);
        let at = near(&state, 40.0, 240.0);
        let id = add(&mut state, "burrower", at);
        get_mut(&mut state, id).attack_cd = 0.0;
        let (mut under, mut marked, mut hp, mut hit, mut stunned) = (false, 0.0, state.player.hp, false, false);
        for _ in 0..(5.0 / DT) as usize {
            let e = get(&state, id);
            if e.is_buried() && !under {
                under = true;
                let (pos, full) = (e.pos, e.hp);
                state.projectiles.push(Projectile::new(pos, Vec2::new(1.0, 0.0), 50, 0.5, "player", "bullet"));
                step(&mut state, &SimInput::default(), DT);
                assert_eq!(get(&state, id).hp, full, "{map}: hit while buried");
            }
            step(&mut state, &SimInput::default(), DT);
            let e = get(&state, id);
            if e.ai.sub_state == EnemySubState::BurrowMark {
                marked += DT;
            }
            if state.player.hp < hp {
                assert!(marked >= burrower::MARK_S - 0.05, "{map}: unmarked hit after {marked}");
                hit = true;
                hp = state.player.hp;
            }
            stunned |= under && !e.is_buried() && e.is_stunned(state.time);
            assert!(arena_inside(e.pos, state.room_radius, map), "{map}");
        }
        assert!(under && hit && stunned, "{map}: under {under} hit {hit} stunned {stunned}");
        // A dash-length step away from the ring is safe: walk off once it is marked.
        let mut state = arena(map, 12, 19);
        let at = near(&state, 40.0, 240.0);
        let id = add(&mut state, "burrower", at);
        get_mut(&mut state, id).attack_cd = 0.0;
        let hp = state.player.hp;
        let mut dashed = false;
        for _ in 0..(4.0 / DT) as usize {
            let e = get(&state, id);
            let marking = e.ai.sub_state == EnemySubState::BurrowMark;
            let away = -state.player.pos.normalized();
            let input = SimInput {
                move_dir: if marking { away } else { Vec2::ZERO },
                dash_pressed: marking && !dashed,
                ..SimInput::default()
            };
            dashed |= marking;
            step(&mut state, &input, DT);
        }
        assert!(dashed);
        assert_eq!(state.player.hp, hp, "{map}");
    }
}

#[test]
fn a_harvester_steals_far_pickups_only_and_pays_back_with_interest() {
    for map in MAPS {
        let mut state = arena(map, 14, 22);
        let at = near(&state, 0.0, 260.0);
        let id = add(&mut state, "harvester", at);
        get_mut(&mut state, id).attack_cd = 1.0e6;
        let close = near(&state, 60.0, 20.0);
        let far = near(&state, -60.0, 300.0);
        // Out of the magnet's reach, but inside the guard.
        state.powerups.push(PowerUp::new(close, "damage", None));
        state.powerups[0].pos = state.player.pos + Vec2::new(0.0, harvester::GUARD - 10.0);
        state.powerups.push(PowerUp::new(far, "speed", None));
        run(&mut state, 5.0);
        let e = get(&state, id);
        assert_eq!(e.haul.cargo.len(), 1, "{map}");
        assert_eq!(e.haul.cargo[0].kind, "speed", "{map}");
        let before = state.powerups.len();
        destroy(&mut state, id);
        assert!(state.powerups.len() >= before + 2, "{map}: {} then {}", before, state.powerups.len());
        assert!(state.powerups.iter().any(|p| p.kind == "speed"), "{map}");
        assert!(state.powerups.iter().all(|p| arena_inside(p.pos, state.room_radius, map)), "{map}");
    }
}

#[test]
fn a_conductor_hurries_one_ally_until_the_line_breaks() {
    let mut state = arena("circle", 15, 25);
    let (c, ally) = (near(&state, 0.0, 330.0), near(&state, 120.0, 250.0));
    let c = add(&mut state, "conductor", c);
    let ally = add(&mut state, "ranged", ally);
    for id in [c, ally] {
        get_mut(&mut state, id).stun_until = 1.0e6;
    }
    run(&mut state, 0.2);
    assert_eq!(get(&state, c).baton.target, ally);
    assert!(get(&state, ally).baton.led);
    let far = get(&state, c).pos + Vec2::new(conductor::RANGE + 40.0, 0.0);
    get_mut(&mut state, ally).pos = far;
    step(&mut state, &SimInput::default(), DT);
    assert!(!get(&state, ally).baton.led);
    // Its cooldown drains faster while led.
    let drain = |led: bool| {
        let mut state = arena("circle", 15, 25);
        let at = near(&state, 120.0, 250.0);
        let ally = add(&mut state, "ranged", at);
        get_mut(&mut state, ally).attack_cd = 30.0;
        if led {
            let c = near(&state, 0.0, 330.0);
            let c = add(&mut state, "conductor", c);
            get_mut(&mut state, c).attack_cd = 1.0e6;
        }
        run(&mut state, 3.0);
        30.0 - get(&state, ally).attack_cd
    };
    assert!(drain(true) > drain(false) * 1.25, "{} {}", drain(true), drain(false));
}

#[test]
fn a_note_follows_slowly_and_one_shot_destroys_it() {
    let mut state = arena("circle", 16, 25);
    let at = near(&state, 0.0, 300.0);
    let id = add(&mut state, "conductor", at);
    get_mut(&mut state, id).attack_cd = 0.0;
    let mut warned = 0.0;
    for _ in 0..(2.0 / DT) as usize {
        step(&mut state, &SimInput::default(), DT);
        if get(&state, id).ai.sub_state == EnemySubState::ConductorWindup {
            warned += DT;
        }
        if state.projectiles.iter().any(|p| p.projectile_type == conductor::NOTE) {
            break;
        }
    }
    assert!(warned >= 0.6, "{warned}");
    let note = state.projectiles.iter().find(|p| p.projectile_type == conductor::NOTE).expect("a note");
    assert!(note.vel.length() < 130.0);
    let at = note.pos;
    state.projectiles.push(Projectile::new(at, Vec2::new(0.0, 1.0), 5, 1.0, "player", "bullet"));
    get_mut(&mut state, id).stun_until = 1.0e6;
    run(&mut state, 0.05);
    assert!(!state.projectiles.iter().any(|p| p.projectile_type == conductor::NOTE));
}

#[test]
fn themed_waves_hold_five_kinds_and_never_repeat() {
    for difficulty in ["easy", "normal", "hard"] {
        for seed in 0..80 {
            let mut rng = SimRng::new(seed);
            let mut last = 0;
            let mut seen = std::collections::BTreeSet::new();
            for wave in (11..=60).filter(|w| w % 5 != 0) {
                let plan = plan_wave_after(wave, difficulty, 24, 1.0, None, last, &mut rng);
                assert!(plan.behavior_counts.len() <= waves::MAX_KINDS, "{wave}: {:?}", plan.behavior_counts);
                for (kind, &n) in &plan.behavior_counts {
                    assert!(waves::unlock_wave(kind) <= wave, "{kind} before its wave {wave}");
                    assert!(kind != "tether" || n % 2 == 0, "a lone twin on wave {wave}: {n}");
                }
                if plan.theme != 0 {
                    assert_ne!(plan.theme, last, "seed {seed} wave {wave}");
                    assert!(waves::theme_name(plan.theme).is_some());
                    seen.insert(plan.theme);
                    last = plan.theme;
                }
            }
            assert!(seen.len() >= 4, "seed {seed}: {seen:?}");
        }
    }
    for (wave, new) in [(13, "splitter"), (16, "tether"), (18, "burrower"), (21, "harvester"), (24, "conductor")] {
        let plan = plan_wave_after(wave, "normal", 24, 1.0, None, 0, &mut SimRng::new(1));
        assert!(plan.behavior_counts.contains_key(new), "{wave}");
        assert_eq!(plan.behavior_counts.len(), 3, "{wave} teaches one thing");
        assert!(plan.intro_hint.is_some(), "{wave}");
    }
}

#[test]
fn late_chasers_flyers_and_bombers_take_a_second_step() {
    for (role, wave, second) in [
        ("chaser", 19, false),
        ("chaser", 22, true),
        ("flyer", 19, false),
        ("flyer", 22, true),
        ("bomber", 19, false),
        ("bomber", 22, true),
    ] {
        let mut state = arena("circle", 21, wave);
        let at = near(&state, 30.0, 200.0);
        let id = add(&mut state, role, at);
        let mut seen = false;
        for _ in 0..(25.0 / DT) as usize {
            state.player.pos = Vec2::new(0.0, -state.room_radius * 0.3);
            step(&mut state, &SimInput::default(), DT);
            let Some(e) = state.enemies.iter().find(|e| e.id == id) else {
                // A chaser that reaches the player is spent.
                break;
            };
            seen |= e.ai.encore > 0 || state.projectiles.iter().any(|p| p.weapon_name == "skip");
        }
        assert_eq!(seen, second, "{role} on wave {wave}");
    }
}

#[test]
fn late_swarms_dive_twice() {
    for (wave, twice) in [(19, false), (22, true)] {
        let mut state = arena("circle", 22, wave);
        for i in 0..9 {
            let at = near(&state, -120.0 + 30.0 * i as f32, 150.0);
            add(&mut state, "swarm", at);
        }
        let mut seen = false;
        for _ in 0..(20.0 / DT) as usize {
            state.player.pos = Vec2::new(0.0, 0.0);
            state.player.invincibility_timer = 1.0;
            step(&mut state, &SimInput::default(), DT);
            seen |= state.swarm_brain.as_ref().is_some_and(|b| b.rebound.iter().any(|&r| r));
        }
        assert_eq!(seen, twice, "wave {wave}");
    }
}

#[test]
fn the_new_enemies_replay_the_same_on_every_arena() {
    for map in MAPS {
        let play = || {
            let mut state = arena(map, 77, 26);
            for (i, role) in ["splitter", "tether", "tether", "burrower", "harvester", "conductor", "ranged"].iter().enumerate() {
                let at = near(&state, -200.0 + 66.0 * i as f32, 230.0);
                add(&mut state, role, at);
            }
            let mut hashes = Vec::new();
            for frame in 0..900 {
                let turn = (frame / 120) as f32 * 90.0;
                let input = SimInput {
                    move_dir: Vec2::new(1.0, 0.0).rotated_deg(turn),
                    dash_pressed: frame % 100 == 99,
                    ..SimInput::default()
                };
                step(&mut state, &input, DT);
                for e in &state.enemies {
                    assert!(arena_inside(e.pos, state.room_radius, map), "{map} {}", e.behavior);
                }
                if frame % 90 == 0 {
                    hashes.push(state_hash(&state));
                }
            }
            hashes
        };
        assert_eq!(play(), play(), "{map}");
    }
}

#[test]
fn a_favoured_class_takes_its_share_without_breaking_the_rules() {
    for class in ["frontline", "gunline", "twins", "swarmers", "mitosis"] {
        for seed in 0..60 {
            let (_, mut counts) = waves::compose(27, 20, 0, &mut SimRng::new(seed));
            let total: usize = counts.values().sum();
            waves::favour(&mut counts, 27, class, 0.6);
            assert_eq!(counts.values().sum::<usize>(), total, "{class} {seed}: {counts:?}");
            assert!(counts.len() <= waves::MAX_KINDS, "{class} {seed}: {counts:?}");
            assert!(counts.get("tether").map_or(true, |n| n % 2 == 0), "{class} {seed}: {counts:?}");
            let got: usize = plouto_rs::sim::squads::ENEMY_CARDS
                .iter()
                .filter(|c| c.class == class)
                .filter_map(|c| counts.get(c.key))
                .sum();
            assert!(got >= 11, "{class} {seed}: {counts:?}");
        }
    }
}
