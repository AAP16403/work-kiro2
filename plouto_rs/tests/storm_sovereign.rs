use plouto_rs::sim::bosses::{thunder_cage_fan, thunder_cage_lanes, thunder_tripwire_segments};
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::math::{clamp_entity_to_map, point_segment_distance_sq, Vec2};
use plouto_rs::sim::state::{DamageTarget, RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;

fn encounter(map_type: &str) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed: 90000,
        difficulty: "normal".into(),
        map_type: map_type.into(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = 5;
    state.last_wave_clear = -100.0;
    state.player.hp = 10_000;
    state.player.max_hp = 10_000;
    state.player.pos = clamp_entity_to_map(
        Vec2::new(state.room_radius * 0.96, 0.0),
        state.room_radius,
        22.0,
        map_type,
    );
    step(&mut state, &SimInput::default(), DT);
    state
}

fn boss(state: &SimState) -> &Enemy {
    state.enemies.iter().find(|enemy| enemy.is_boss()).unwrap()
}

#[test]
fn opening_rotation_alternates_and_uses_a_separate_projectile_counter() {
    let mut state = encounter("circle");
    let mut previous = EnemySubState::None;
    let mut moves = Vec::new();
    let mut orientations = Vec::new();
    for _ in 0..1200 {
        step(&mut state, &SimInput::default(), DT);
        let current = boss(&state).ai.sub_state;
        if current == EnemySubState::ThunderCageWindup && current != previous {
            moves.push("cage");
            orientations.push(boss(&state).ai.volley_mode);
        } else if current == EnemySubState::ThunderWindup && current != previous {
            moves.push("tripwire");
        }
        if moves.len() == 4 {
            break;
        }
        previous = current;
    }
    assert_eq!(moves, ["cage", "tripwire", "cage", "tripwire"]);
    assert_eq!(orientations, [0, 1]);
    // Thunderclap and storm front sit between the two pairs.
    assert_eq!(boss(&state).ai.gun_idx, 6);
    assert_eq!(boss(&state).ai.thunder_projectile_cycle, 1);
}

#[test]
fn final_phase_rotates_through_cage_tripwire_and_spiral() {
    let mut state = encounter("circle");
    let thunder = state
        .enemies
        .iter_mut()
        .find(|enemy| enemy.is_boss())
        .unwrap();
    thunder.hp = thunder.max_hp / 4;
    let mut previous = EnemySubState::None;
    let mut moves = Vec::new();
    for _ in 0..1200 {
        step(&mut state, &SimInput::default(), DT);
        let current = boss(&state).ai.sub_state;
        if current != previous
            && matches!(
                current,
                EnemySubState::ThunderCageWindup
                    | EnemySubState::ThunderWindup
                    | EnemySubState::ThunderSpiralAttack
            )
        {
            moves.push(current);
        }
        if moves.len() == 4 {
            break;
        }
        previous = current;
    }
    assert_eq!(
        moves,
        [
            EnemySubState::ThunderCageWindup,
            EnemySubState::ThunderWindup,
            EnemySubState::ThunderSpiralAttack,
            EnemySubState::ThunderCageWindup,
        ]
    );
}

#[test]
fn cage_warning_geometry_matches_emitted_lightning_and_fan_in_every_phase() {
    for (phase, count, spread) in [(0, 3, 72.0), (1, 4, 90.0), (2, 6, 108.0)] {
        let mut state = encounter("circle");
        let boss = state
            .enemies
            .iter_mut()
            .find(|enemy| enemy.is_boss())
            .unwrap();
        boss.hp = (boss.max_hp as f32 * [1.0, 0.55, 0.25][phase]) as i32;
        // Hold the signature back: this test is about the regular cage attack.
        boss.ai.phase = phase as i32;
        boss.ai.signature_cd = 26.0;
        for _ in 0..240 {
            step(&mut state, &SimInput::default(), DT);
            if self::boss(&state).ai.sub_state == EnemySubState::ThunderCageWindup {
                break;
            }
        }
        let committed = self::boss(&state).clone();
        assert_eq!(committed.ai.sub_state, EnemySubState::ThunderCageWindup);
        let lanes: Vec<_> = thunder_cage_lanes(&committed, state.room_radius).collect();
        assert_eq!(lanes.len(), count);
        let parallel: Vec<_> = lanes.iter().filter(|lane| !lane.crosscut).collect();
        let first = parallel[0];
        let last = parallel[parallel.len() - 1];
        let frontage = point_segment_distance_sq(last.start, first.start, first.end).sqrt();
        assert!(frontage >= state.room_radius * 0.55);
        assert!(lanes.iter().any(
            |lane| lane.crosscut && (lane.end - lane.start).length() >= 2.0 * state.room_radius
        ));
        let (shots, degrees, speed, ttl) =
            thunder_cage_fan(&committed, state.room_radius, state.wave);
        assert_eq!(degrees, spread);
        for _ in 0..60 {
            step(&mut state, &SimInput::default(), DT);
            if !state.thunders.is_empty() {
                break;
            }
        }
        assert_eq!(state.thunders.len(), lanes.len());
        for (line, lane) in state.thunders.iter().zip(lanes) {
            assert_eq!(
                (line.start, line.end, line.warn),
                (lane.start, lane.end, lane.warn)
            );
            assert!(line.warn - line.warning_start >= 0.17);
        }
        if phase == 2 {
            assert!(state.thunders[5].warning_start > state.thunders[4].warning_start);
        }
        assert_eq!(state.projectiles.len(), shots as usize);
        for (index, projectile) in state.projectiles.iter().enumerate() {
            let degrees = spread * (index as f32 / (shots - 1) as f32 - 0.5);
            let expected = committed.ai.charge_dir.rotated_deg(degrees) * speed;
            assert!((projectile.vel - expected).length() < 0.02);
            assert!((projectile.ttl + DT - ttl).abs() < 0.002);
        }
    }
}

#[test]
fn a_stationary_target_near_the_rim_is_hit_but_the_marked_gap_is_safe() {
    for map in ["circle", "donut", "cross", "diamond"] {
        let mut state = encounter(map);
        let target = state.player.pos;
        let mut line_hit = false;
        for _ in 0..180 {
            let events = step(&mut state, &SimInput::default(), DT);
            line_hit |= events.iter().any(|event| matches!(event, SimEvent::DamageResolved(hit)
                if hit.target == DamageTarget::Player && hit.source == "thunder line" && hit.rejected.is_none()));
        }
        assert!(line_hit, "{map} rim target {target:?}");
    }

    let mut state = encounter("circle");
    state.player.pos = Vec2::new(state.room_radius * 0.62, 0.0);
    while boss(&state).ai.sub_state != EnemySubState::ThunderCageWindup {
        step(&mut state, &SimInput::default(), DT);
        assert!(state.time < 3.0);
    }
    let committed = boss(&state).clone();
    let lanes: Vec<_> = thunder_cage_lanes(&committed, state.room_radius).collect();
    let lane = lanes[0];
    let side = (lane.end - lane.start).normalized().perp();
    let gap = committed.ai.move_target + side * 38.0 + side.perp() * 38.0;
    for _ in 0..25 {
        let delta = gap - state.player.pos;
        if delta.length_squared() < 8.0_f32.powi(2) {
            break;
        }
        step(
            &mut state,
            &SimInput {
                move_dir: delta.normalized(),
                ..SimInput::default()
            },
            DT,
        );
        assert!(
            state.thunders.is_empty(),
            "player should reach the gap before release"
        );
    }
    assert!(lanes.iter().all(|lane| point_segment_distance_sq(
        state.player.pos,
        lane.start,
        lane.end
    ) > 25.0_f32.powi(2)));
    for _ in 0..78 {
        let events = step(&mut state, &SimInput::default(), DT);
        assert!(!events
            .iter()
            .any(|event| matches!(event, SimEvent::DamageResolved(hit)
            if hit.source == "thunder line" && hit.rejected.is_none())));
    }
}

#[test]
fn tripwire_preview_links_are_the_same_segments_that_electrify() {
    let mut state = encounter("circle");
    for _ in 0..720 {
        step(&mut state, &SimInput::default(), DT);
        if boss(&state).ai.sub_state == EnemySubState::ThunderWindup {
            break;
        }
    }
    assert_eq!(boss(&state).ai.sub_state, EnemySubState::ThunderWindup);
    let expected: Vec<_> = thunder_tripwire_segments(boss(&state)).collect();
    assert!(!expected.is_empty());
    for _ in 0..60 {
        step(&mut state, &SimInput::default(), DT);
        if !state.thunders.is_empty() {
            break;
        }
    }
    let actual: Vec<_> = state
        .thunders
        .iter()
        .map(|line| (line.start, line.end))
        .collect();
    assert_eq!(actual, expected);
}
