//! Gorgon Juggernaut moveset: ground pounds, leap slams, fault lines and wall crashes.
use plouto_rs::sim::bosses::MAX_SHOCK_RINGS;
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::hazards::ShockRing;
use plouto_rs::sim::math::{arena_inside, Vec2};
use plouto_rs::sim::replay::state_hash;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;
const MAPS: [&str; 4] = ["circle", "donut", "cross", "diamond"];
/// `gun_idx` bit that marks the phase III roar as already spent.
const ROARED: usize = 1 << 8;

fn arena(map: &str, seed: u64) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed,
        map_type: map.to_string(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = 25;
    state.wave_active = true;
    state.player.hp = 1_000_000;
    state.player.max_hp = 1_000_000;
    state
}

/// A brute about to choose its next move, with no signature pending.
fn spawn(state: &mut SimState, phase: i32, pos: Vec2) {
    let id = state.next_entity_id;
    state.next_entity_id += 1;
    let mut boss = Enemy::new(id, pos, 3_000, 85.0, "boss_brute");
    boss.max_hp = 3_000;
    boss.hp = [2_900, 1_500, 500][phase as usize];
    boss.ai.boss_initialized = true;
    boss.ai.boss_max_hp = 3_000;
    boss.ai.phase = phase;
    boss.ai.rage = phase == 2;
    boss.ai.signature_cd = 999.0;
    boss.ai.gun_idx = ROARED;
    boss.ai.sub_state = EnemySubState::BruteChase;
    state.enemies.push(boss);
}

fn run(state: &mut SimState, seconds: f32, mut observe: impl FnMut(&mut SimState)) {
    for _ in 0..(seconds / DT) as usize {
        step(state, &SimInput::default(), DT);
        observe(state);
    }
}

/// Rings raised by one pound combo started next to the player.
fn pound_rings(phase: i32) -> usize {
    let mut state = arena("circle", 11);
    state.player.pos = Vec2::new(-90.0, 0.0);
    spawn(&mut state, phase, Vec2::new(60.0, 0.0));
    let mut rings = 0;
    for _ in 0..600 {
        step(&mut state, &SimInput::default(), DT);
        // Taking each ring as it appears counts it once.
        rings += state.shock_rings.drain(..).count();
        if state.enemies[0].ai.sub_state == EnemySubState::BruteRecover {
            return rings;
        }
    }
    panic!("the combo never finished");
}

#[test]
fn ground_pound_combo_grows_with_each_phase() {
    assert_eq!(pound_rings(0), 2);
    assert_eq!(pound_rings(1), 3);
    // Four pounds, the last one doubled.
    assert_eq!(pound_rings(2), 5);
}

#[test]
fn leaps_land_on_the_floor_of_every_map_and_never_touch_from_the_air() {
    for map in MAPS {
        for (boss_at, player_at) in [
            (Vec2::new(520.0, 0.0), Vec2::new(-520.0, 30.0)),
            (Vec2::new(0.0, 600.0), Vec2::new(600.0, 0.0)),
            (Vec2::new(-420.0, -100.0), Vec2::new(900.0, 900.0)),
        ] {
            let mut state = arena(map, 21);
            state.player.pos = player_at;
            spawn(&mut state, 2, boss_at);
            let radius = state.room_radius;
            let mut airborne = 0;
            let mut landings = 0;
            let mut was_airborne = false;
            run(&mut state, 4.5, |s| {
                let boss = &s.enemies[0];
                let flying = boss.ai.sub_state == EnemySubState::BruteLeap;
                if flying {
                    airborne += 1;
                    assert!(arena_inside(boss.ai.move_target, radius, map), "{map} marker off the floor");
                    // Drag the player under the body: nothing may hit from the air.
                    s.player.pos = boss.pos;
                    s.shock_rings.clear();
                    s.projectiles.clear();
                    s.traps.clear();
                    let hp = s.player.hp;
                    step(s, &SimInput::default(), DT);
                    if s.enemies[0].ai.sub_state == EnemySubState::BruteLeap {
                        assert_eq!(s.player.hp, hp, "{map} hit by an airborne brute");
                    }
                    s.player.pos = player_at;
                }
                let boss = &s.enemies[0];
                if was_airborne && boss.ai.sub_state != EnemySubState::BruteLeap {
                    landings += 1;
                    assert!(arena_inside(boss.pos, radius, map), "{map} landed outside: {:?}", boss.pos);
                }
                was_airborne = boss.ai.sub_state == EnemySubState::BruteLeap;
                assert!(arena_inside(boss.pos, radius + 1.0, map), "{map} left the arena");
            });
            assert!(airborne > 0 && landings >= 3, "{map}: phase III chains three leaps, saw {landings}");
        }
    }
}

/// An arena holding one ring around the origin and no enemies.
fn lone_ring(player_x: f32) -> SimState {
    let mut state = arena("circle", 31);
    state.wave_active = false;
    state.player.pos = Vec2::new(player_x, 0.0);
    state.shock_rings.push(ShockRing::new(1, "boss_brute", Vec2::ZERO, 420.0, 15));
    state
}

#[test]
fn standing_in_a_rings_path_is_hit_exactly_once() {
    let mut state = lone_ring(200.0);
    let before = state.player.hp;
    let mut hits = 0;
    let mut hp = before;
    run(&mut state, 2.5, |s| {
        if s.player.hp < hp {
            hits += 1;
        }
        hp = s.player.hp;
        s.player.pos = Vec2::new(200.0, 0.0);
    });
    assert_eq!(hits, 1);
    assert!(before > state.player.hp);
}

#[test]
fn dashing_through_a_ring_avoids_its_damage() {
    let mut state = lone_ring(200.0);
    let before = state.player.hp;
    let mut dashed = false;
    for _ in 0..150 {
        let front = state.shock_rings.first().map_or(0.0, |r| r.radius);
        let dash = !dashed && front > 140.0;
        dashed |= dash;
        let input = SimInput {
            dash_pressed: dash,
            move_dir: if dash { Vec2::new(-1.0, 0.0) } else { Vec2::ZERO },
            ..SimInput::default()
        };
        step(&mut state, &input, DT);
    }
    assert!(dashed);
    assert_eq!(state.player.hp, before);
}

#[test]
fn a_wall_crash_stuns_and_rattles_the_break_gauge() {
    let mut state = arena("circle", 41);
    let edge = state.room_radius - 90.0;
    state.player.pos = Vec2::new(0.0, 300.0);
    spawn(&mut state, 0, Vec2::new(edge, 0.0));
    let boss = &mut state.enemies[0];
    boss.ai.sub_state = EnemySubState::BruteCharge;
    boss.ai.sub_timer = 1.0;
    boss.ai.charge_dir = Vec2::new(1.0, 0.0);
    boss.ai.break_gauge.fill = 0.2;
    for _ in 0..60 {
        step(&mut state, &SimInput::default(), DT);
        if state.enemies[0].ai.sub_state == EnemySubState::BruteStun {
            break;
        }
    }
    let boss = &state.enemies[0];
    assert_eq!(boss.ai.sub_state, EnemySubState::BruteStun);
    assert!((boss.ai.sub_timer - 1.4).abs() < 1e-4);
    assert!((boss.ai.break_gauge.fill - 0.35).abs() < 1e-4);
    assert!(state.shock_rings.iter().any(|r| r.max_radius == 300.0 && r.delay > 0.0));
    assert_eq!(state.boss_meteors.len(), 3);

    // A nearly full gauge is not broken by the crash alone.
    let mut state = arena("circle", 42);
    spawn(&mut state, 0, Vec2::new(edge, 0.0));
    let boss = &mut state.enemies[0];
    boss.ai.sub_state = EnemySubState::BruteCharge;
    boss.ai.sub_timer = 1.0;
    boss.ai.charge_dir = Vec2::new(1.0, 0.0);
    boss.ai.break_gauge.fill = 0.95;
    run(&mut state, 0.6, |_| {});
    let gauge = state.enemies[0].ai.break_gauge;
    assert_eq!(gauge.breaks, 0);
    assert!((gauge.fill - 0.99).abs() < 1e-4);
}

#[test]
fn no_move_is_used_three_times_in_a_row() {
    for (seed, distance) in [(51u64, 120.0_f32), (52, 450.0)] {
        for phase in 0..=2 {
            let mut state = arena("circle", seed);
            spawn(&mut state, phase, Vec2::ZERO);
            let mut moves: Vec<usize> = Vec::new();
            let mut memory = state.enemies[0].ai.gun_idx;
            run(&mut state, 60.0, |s| {
                let boss = &s.enemies[0];
                if boss.ai.gun_idx != memory {
                    memory = boss.ai.gun_idx;
                    moves.push(memory & 0xf);
                }
                // Keep the range fixed so only the move choice varies.
                s.player.pos = boss.pos - boss.pos.normalized() * distance;
                if boss.pos.length_squared() < 1.0 {
                    s.player.pos = Vec2::new(distance, 0.0);
                }
            });
            assert!(moves.len() > 8, "brute barely acted: {moves:?}");
            assert!(
                moves.windows(3).all(|w| !(w[0] == w[1] && w[1] == w[2])),
                "phase {phase}: {moves:?}"
            );
        }
    }
}

#[test]
fn entering_phase_three_roars_harmlessly_then_leaps() {
    let mut state = arena("circle", 61);
    state.player.pos = Vec2::new(-90.0, 0.0);
    spawn(&mut state, 2, Vec2::new(60.0, 0.0));
    state.enemies[0].ai.gun_idx = 0;
    let mut roared = false;
    let mut leapt = false;
    run(&mut state, 1.5, |s| {
        roared |= s.shock_rings.iter().any(|r| r.damage == 0);
        leapt |= s.enemies[0].ai.sub_state == EnemySubState::BruteLeapWindup;
    });
    assert!(roared && leapt);
}

fn casting_worldbreaker() -> SimState {
    let mut state = arena("circle", 71);
    state.player.pos = Vec2::new(-260.0, 0.0);
    spawn(&mut state, 2, Vec2::new(60.0, 0.0));
    state.enemies[0].ai.signature_cd = 0.0;
    state.enemies[0].ai.sub_state = EnemySubState::None;
    state
}

#[test]
fn worldbreaker_raises_six_pounds_within_the_ring_cap() {
    // Six pounds, the third and sixth doubled.
    let mut rings = 0;
    run(&mut casting_worldbreaker(), 7.0, |s| {
        rings += s.shock_rings.drain(..).count();
        assert!(s.projectiles.iter().all(|p| p.owner != "enemy"), "no bullet rings any more");
    });
    assert_eq!(rings, 8);

    let mut most = 0;
    run(&mut casting_worldbreaker(), 8.0, |s| most = most.max(s.shock_rings.len()));
    assert!((4..=MAX_SHOCK_RINGS).contains(&most), "{most} rings live at once");
}

#[test]
fn the_fight_replays_identically() {
    let play = || {
        let mut state = arena("cross", 81);
        state.player.pos = Vec2::new(-200.0, 40.0);
        spawn(&mut state, 2, Vec2::new(200.0, 0.0));
        state.enemies[0].ai.signature_cd = 3.0;
        for frame in 0..1200 {
            let angle = frame as f32 * 0.02;
            let input = SimInput {
                move_dir: Vec2::new(angle.cos(), angle.sin()),
                dash_pressed: frame % 100 == 0,
                ..SimInput::default()
            };
            step(&mut state, &input, DT);
        }
        state_hash(&state)
    };
    assert_eq!(play(), play());
}

#[test]
fn a_shockwave_stings_less_the_farther_it_has_run() {
    let mut ring = plouto_rs::sim::hazards::ShockRing::new(1, "boss_brute", Vec2::ZERO, 420.0, 20);
    ring.radius = 100.0;
    assert_eq!(ring.front_damage(), 20, "full weight next to the blow");
    ring.radius = 265.0;
    let half_way = ring.front_damage();
    ring.radius = 420.0;
    let far = ring.front_damage();
    assert!(far < half_way && half_way < 20, "{half_way} then {far}");
    assert_eq!(far, 8);
}
