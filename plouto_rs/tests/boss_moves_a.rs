//! Storm Sovereign and Prisma Overlord: the space-control and movement attacks.
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::state::{DamageTarget, RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Player {
    Stands,
    Circles,
    /// Stands outside every warned area.
    Away,
}

/// A boss just about to start the attack `gun_idx`, with the player 300 away.
fn arena(behavior: &str, phase: i32, gun_idx: usize) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed: 4100,
        difficulty: "normal".into(),
        map_type: "circle".into(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = if behavior == "boss_thunder" { 5 } else { 10 };
    state.wave_active = true;
    state.player.hp = 1_000_000;
    state.player.max_hp = 1_000_000;
    state.player.pos = Vec2::new(-300.0, 0.0);
    let id = state.next_entity_id;
    state.next_entity_id += 1;
    let mut boss = Enemy::new(id, Vec2::ZERO, 3_000, 80.0, behavior);
    boss.ai.boss_initialized = true;
    boss.ai.boss_max_hp = 3_000;
    boss.ai.phase = phase;
    boss.hp = [2_900, 1_500, 1_200][phase as usize];
    if phase == 2 {
        boss.hp = 900;
        boss.ai.rage = true;
    }
    boss.ai.signature_cd = 1_000.0;
    boss.ai.gun_idx = gun_idx;
    if behavior == "boss_thunder" {
        boss.ai.sub_state = EnemySubState::ThunderStalk;
        boss.ai.sub_timer = 0.01;
    } else {
        boss.ai.sub_state = EnemySubState::LaserMoving;
        boss.ai.move_target = Vec2::ZERO;
    }
    // The boss waits one second, so the player is already moving when it attacks.
    boss.stun_until = 1.0;
    state.enemies.push(boss);
    state
}

fn sub_state(state: &SimState) -> EnemySubState {
    state.enemies[0].ai.sub_state
}

fn input(state: &SimState, player: Player) -> SimInput {
    let mut input = SimInput::default();
    if player == Player::Circles {
        let p = state.player.pos - state.enemies[0].pos;
        let out = p.normalized();
        // Tangent, with a small pull back to the 300 orbit.
        input.move_dir = out.perp() + out * ((300.0 - p.length()) / 60.0);
    }
    input
}

/// Runs for `seconds` and returns how often `source` hit the player. The boss is held still in
/// its attack afterwards, so later attacks cannot add hits.
fn hits(behavior: &str, phase: i32, gun_idx: usize, player: Player, seconds: f32, source: &str) -> u32 {
    let mut state = arena(behavior, phase, gun_idx);
    let mut count = 0;
    let mut started = false;
    for _ in 0..((seconds + 1.0) / DT) as usize {
        // Leave once the warnings are down: they were aimed at the old position.
        if player == Player::Away && started {
            state.player.pos = Vec2::new(-90.0, 620.0);
        }
        let drive = input(&state, player);
        let events = step(&mut state, &drive, DT);
        count += events
            .iter()
            .filter(|e| {
                matches!(e, SimEvent::DamageResolved(hit)
                    if hit.target == DamageTarget::Player && hit.source == source)
            })
            .count() as u32;
        // Freeze the boss once its attack has been laid down.
        let idle = matches!(
            sub_state(&state),
            EnemySubState::ThunderStalk
                | EnemySubState::LaserMoving
                | EnemySubState::LaserReposition
        );
        if !idle {
            started = true;
        } else if started {
            state.enemies[0].stun_until = state.time + 1.0;
        }
    }
    assert!(started, "{behavior} never attacked");
    count
}

/// The attacks are used in a normal fight, from phase I on.
#[test]
fn every_new_attack_appears_in_a_real_fight() {
    for (behavior, wanted) in [
        (
            "boss_thunder",
            [EnemySubState::ThunderClapWindup, EnemySubState::ThunderStormFront],
        ),
        (
            "boss_laser",
            [EnemySubState::LaserPrismWindup, EnemySubState::LaserLensWindup],
        ),
    ] {
        for phase in 0..=2 {
            let mut state = arena(behavior, phase, 0);
            let mut seen = [false; 2];
            for _ in 0..(30.0 / DT) as usize {
                let drive = input(&state, Player::Circles);
                step(&mut state, &drive, DT);
                for i in 0..2 {
                    seen[i] |= sub_state(&state) == wanted[i];
                }
            }
            assert_eq!(seen, [true; 2], "{behavior} phase {phase}");
        }
    }
}

/// (boss, gun_idx, damage source, seconds for the attack to resolve)
const ATTACKS: [(&str, usize, &str, f32); 4] = [
    ("boss_thunder", 2, "ground shockwave", 3.6),
    ("boss_thunder", 3, "void meteor", 2.4),
    ("boss_laser", 2, "enemy laser", 2.6),
    ("boss_laser", 3, "void meteor", 2.4),
];

/// gun_idx 2 and 3 are thunderclap and storm front; phase III has the spiral before them.
fn index(behavior: &str, gun_idx: usize, phase: i32) -> usize {
    if behavior == "boss_thunder" && phase == 2 {
        gun_idx + 1
    } else {
        gun_idx
    }
}

#[test]
fn new_attacks_hit_a_still_player_at_most_twice() {
    for (behavior, gun, source, secs) in ATTACKS {
        for phase in 0..=2 {
            let n = hits(behavior, phase, index(behavior, gun, phase), Player::Stands, secs, source);
            assert!((1..=2).contains(&n), "{behavior} {gun} phase {phase}: {n} hits");
        }
    }
}

#[test]
fn new_attacks_reach_a_circling_player() {
    for (behavior, gun, source, secs) in ATTACKS {
        for phase in 0..=2 {
            let n = hits(behavior, phase, index(behavior, gun, phase), Player::Circles, secs, source);
            assert!((1..=2).contains(&n), "{behavior} {gun} phase {phase}: {n} hits");
        }
    }
}

#[test]
fn new_attacks_miss_a_player_outside_the_warning() {
    for (behavior, gun, source, secs) in ATTACKS {
        for phase in 0..=2 {
            let n = hits(behavior, phase, index(behavior, gun, phase), Player::Away, secs, source);
            assert_eq!(n, 0, "{behavior} {gun} phase {phase}");
        }
    }
}

#[test]
fn a_dash_carries_the_player_through_a_thunderclap_ring() {
    let mut state = arena("boss_thunder", 0, 2);
    let mut hit = false;
    let mut dashed = false;
    for _ in 0..(4.0 / DT) as usize {
        let mut drive = SimInput::default();
        if let Some(ring) = state.shock_rings.first() {
            let gap = state.player.pos.length() - ring.radius;
            if !dashed && gap < 30.0 {
                dashed = true;
                drive.move_dir = Vec2::new(1.0, 0.0);
                drive.dash_pressed = true;
            }
        }
        hit |= step(&mut state, &drive, DT).iter().any(|e| {
            matches!(e, SimEvent::DamageResolved(h)
                if h.source == "ground shockwave" && h.rejected.is_none())
        });
    }
    assert!(dashed && !hit);
}
