//! Brood Matriarch and Origin Nexus: Silk Snare, Brood Shriek, Artery Burst and Systole.
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;
const HP: i32 = 1_000_000;
/// Boss to player distance, the range a circling player keeps.
const RANGE: f32 = 300.0;

const QUEEN: &str = "boss_swarmqueen";
const WOMB: &str = "boss_womb_core";
const MOVES: [(&str, usize, EnemySubState); 4] = [
    (QUEEN, 3, EnemySubState::QueenSilkWindup),
    (QUEEN, 4, EnemySubState::QueenShriekWindup),
    (WOMB, 3, EnemySubState::NexusArteryWindup),
    (WOMB, 4, EnemySubState::NexusSystole),
];

fn arena(behavior: &str, phase: i32) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed: 4_242,
        difficulty: "normal".to_string(),
        map_type: "circle".to_string(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = if behavior == QUEEN { 20 } else { 35 };
    state.wave_active = true;
    state.player.hp = HP;
    state.player.max_hp = HP;
    state.player.pos = Vec2::new(-RANGE * 0.5, 0.0);
    let id = state.next_entity_id;
    state.next_entity_id += 1;
    let mut boss = Enemy::new(id, Vec2::new(RANGE * 0.5, 0.0), 3_000, 0.0, behavior);
    boss.max_hp = 3_000;
    boss.hp = [2_900, 1_500, 500][phase as usize];
    boss.ai.boss_initialized = true;
    boss.ai.boss_max_hp = 3_000;
    boss.ai.phase = phase;
    boss.ai.rage = phase >= 2;
    // Keep the signature set piece out of the way.
    boss.ai.signature_cd = 1_000.0;
    state.enemies.push(boss);
    state
}

/// Arena with the boss committed to one move and its signature pushed back.
fn cast(behavior: &str, phase: i32, slot: usize, expected: EnemySubState) -> SimState {
    let mut state = arena(behavior, phase);
    state.enemies[0].ai.gun_idx = slot;
    state.enemies[0].attack_cd = 0.0;
    for _ in 0..90 {
        step(&mut state, &SimInput::default(), DT);
        if state.enemies[0].ai.sub_state == expected {
            return state;
        }
    }
    panic!("{behavior} phase {phase} never started {expected:?}");
}

/// Runs the move to its end plus the travel time of its hazards, blocking further attacks.
/// `drive` returns the input for the frame and may move the player.
fn resolve(state: &mut SimState, mut drive: impl FnMut(&mut SimState) -> SimInput) -> i32 {
    for _ in 0..(5 * 60) {
        if state.enemies[0].ai.sub_state == EnemySubState::None {
            state.enemies[0].attack_cd = 100.0;
        }
        let input = drive(state);
        step(state, &input, DT);
    }
    HP - state.player.hp
}

#[test]
fn every_new_move_hits_a_still_player_at_most_twice() {
    for (behavior, slot, sub) in MOVES {
        for phase in 0..=2 {
            let mut state = cast(behavior, phase, slot, sub);
            let mut hits = 0;
            let mut last = HP;
            let taken = resolve(&mut state, |s| {
                if s.player.hp < last {
                    hits += 1;
                    last = s.player.hp;
                }
                SimInput::default()
            });
            assert!(taken > 0, "{behavior} {sub:?} phase {phase} missed a still player");
            assert!(hits <= 2, "{behavior} {sub:?} phase {phase} hit {hits} times");
        }
    }
}

#[test]
fn silk_and_arteries_miss_a_player_beside_the_lines() {
    for (behavior, slot, sub) in [MOVES[0], MOVES[2]] {
        for phase in 0..=1 {
            let mut state = cast(behavior, phase, slot, sub);
            let origin = state.enemies[0].pos;
            // Stand in a gap of every line: scan angles at the same range for the widest clearance.
            let lines: Vec<(Vec2, Vec2)> = state.thunders.iter().map(|t| (t.start, t.end)).collect();
            assert!(!lines.is_empty());
            let clearance = |p: Vec2| {
                lines
                    .iter()
                    .map(|&(a, b)| {
                        let ab = b - a;
                        let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                        (p - a - ab * t).length()
                    })
                    .fold(f32::MAX, f32::min)
            };
            let start = state.player.pos - origin;
            let safe = (-60..=60)
                .map(|d| origin + start.rotated_deg(d as f32))
                .filter(|&p| clearance(p) > 30.0)
                .min_by(|a, b| {
                    let da = (*a - state.player.pos).length();
                    da.total_cmp(&(*b - state.player.pos).length())
                })
                .expect("a gap near the player");
            let walk = (safe - state.player.pos).length();
            assert!(walk < 175.0 * 0.5, "{behavior} gap is {walk} away");
            state.player.pos = safe;
            assert_eq!(resolve(&mut state, |_| SimInput::default()), 0, "{behavior} phase {phase}");
        }
    }
}

#[test]
fn shriek_rings_can_be_dashed_through() {
    for phase in 0..=1 {
        let mut state = cast(QUEEN, phase, 4, EnemySubState::QueenShriekWindup);
        let taken = resolve(&mut state, |s| {
            let p = s.player.pos;
            let close = s.shock_rings.iter().any(|r| {
                let gap = (p - r.center).length() - r.radius;
                r.delay <= 0.0 && !r.hit_done && gap > 0.0 && gap < 30.0
            });
            let toward = s.enemies[0].pos - p;
            let mut input = SimInput::default();
            if close {
                input.move_dir = toward.normalized();
                input.dash_pressed = true;
            }
            input
        });
        assert_eq!(taken, 0, "phase {phase}");
    }
}

#[test]
fn systole_is_avoided_by_moving_in_then_stepping_back_out() {
    for phase in 0..=2 {
        let mut state = cast(WOMB, phase, 4, EnemySubState::NexusSystole);
        let taken = resolve(&mut state, |s| {
            let boss = s.enemies[0].pos;
            let from = s.player.pos - boss;
            let want = match s.enemies[0].ai.sub_state {
                EnemySubState::NexusSystole => 125.0,
                EnemySubState::NexusDiastole => 185.0,
                _ => from.length(),
            };
            let mut input = SimInput::default();
            if (from.length() - want).abs() > 4.0 {
                input.move_dir = from.normalized() * (want - from.length()).signum();
            }
            input
        });
        assert_eq!(taken, 0, "phase {phase}");
    }
}

#[test]
fn new_moves_appear_in_a_real_fight_from_phase_one() {
    for behavior in [QUEEN, WOMB] {
        let mut state = arena(behavior, 0);
        let mut seen = Vec::new();
        for frame in 0..(40 * 60) {
            // Circle the boss at range.
            let a = frame as f32 * DT * 0.55;
            state.player.pos = state.enemies[0].pos + Vec2::new(a.cos(), a.sin()) * RANGE;
            step(&mut state, &SimInput::default(), DT);
            seen.push(state.enemies[0].ai.sub_state);
        }
        for (_, _, sub) in MOVES.iter().filter(|m| m.0 == behavior) {
            assert!(seen.contains(sub), "{behavior} never used {sub:?}");
        }
    }
}
