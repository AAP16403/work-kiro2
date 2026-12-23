//! Forge Warden's SLAG LANE / ANVIL RING and Eclipse Archon's NIGHTFALL / CORONA RING.
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::math::{arena_inside, Vec2};
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;

fn arena(behavior: &str, phase: i32, gun_idx: usize) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed: 4100 + gun_idx as u64,
        difficulty: "normal".to_string(),
        map_type: "circle".to_string(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = if behavior == "boss_trapmaster" { 15 } else { 40 };
    state.wave_active = true;
    state.player.hp = 1_000_000;
    state.player.max_hp = 1_000_000;
    state.player.pos = Vec2::new(-100.0, 0.0);
    let mut boss = Enemy::new(77, Vec2::new(200.0, 0.0), 3_000, 85.0, behavior);
    boss.max_hp = 3_000;
    boss.attack_cd = 0.0;
    boss.ai.boss_initialized = true;
    boss.ai.boss_max_hp = 3_000;
    boss.ai.phase = phase;
    boss.hp = [2_900, 1_500, 500][phase as usize];
    boss.ai.gun_idx = gun_idx as _;
    boss.ai.signature_cd = 1_000.0;
    state.enemies.push(boss);
    state
}

/// Steps once; returns true if the named source hurt the player.
fn hurt(state: &mut SimState, input: &SimInput, source: &str) -> bool {
    step(state, input, DT).iter().any(|e| {
        matches!(e, SimEvent::DamageResolved(r) if r.source == source && r.health_damage + r.shield_damage > 0)
    })
}

/// A player who never moves is hit by the attack within `seconds`.
fn standing_still_is_hit(mut state: SimState, source: &str, seconds: f32) -> bool {
    (0..(seconds / DT) as usize).any(|_| hurt(&mut state, &SimInput::default(), source))
}

/// Nearest point outside every warned meteor.
fn safe_spot(state: &SimState) -> Vec2 {
    let from = state.player.pos;
    for r in 1..60 {
        for a in 0..48 {
            let ang = a as f32 / 48.0 * std::f32::consts::TAU;
            let p = from + Vec2::new(ang.cos(), ang.sin()) * (r as f32 * 6.0);
            if arena_inside(p, state.room_radius - 30.0, "circle")
                && state
                    .boss_meteors
                    .iter()
                    .all(|m| (p - m.pos).length() > m.radius + 14.0)
            {
                return p;
            }
        }
    }
    panic!("no safe ground");
}

/// Walks (no dash) out of the first marked zone and waits for it to resolve.
fn walking_out_avoids(mut state: SimState) {
    for _ in 0..90 {
        step(&mut state, &SimInput::default(), DT);
        if !state.boss_meteors.is_empty() {
            break;
        }
    }
    assert!(!state.boss_meteors.is_empty(), "no zone was marked");
    let goal = safe_spot(&state);
    let first_wave = state
        .boss_meteors
        .iter()
        .map(|m| m.warn_left)
        .fold(f32::MAX, f32::min);
    for _ in 0..(first_wave / DT) as usize + 4 {
        let to = goal - state.player.pos;
        let input = SimInput {
            move_dir: if to.length() > 4.0 {
                to.normalized()
            } else {
                Vec2::ZERO
            },
            ..SimInput::default()
        };
        assert!(
            !hurt(&mut state, &input, "void meteor"),
            "walking out was not enough"
        );
    }
}

/// Dashing through the ring front avoids it.
fn dashing_through_avoids(mut state: SimState) {
    let mut seen = false;
    for _ in 0..180 {
        let mut input = SimInput::default();
        if let Some(ring) = state.shock_rings.first() {
            seen = true;
            let gap = (state.player.pos - ring.center).length() - ring.radius;
            if gap > 0.0 && gap < 30.0 && !state.player.is_dashing {
                input.dash_pressed = true;
                input.move_dir = (ring.center - state.player.pos).normalized();
            }
        }
        assert!(
            !hurt(&mut state, &input, "ground shockwave"),
            "the dash did not clear the ring"
        );
    }
    assert!(seen);
}

#[test]
fn slag_lane_hits_a_standing_player_and_can_be_walked_out_of() {
    for phase in 0..=2 {
        let make = || arena("boss_trapmaster", phase, 2);
        assert!(standing_still_is_hit(make(), "void meteor", 3.0));
        walking_out_avoids(make());
    }
}

#[test]
fn anvil_ring_hits_a_standing_player_and_can_be_dashed() {
    let make = || arena("boss_trapmaster", 0, 3);
    assert!(standing_still_is_hit(make(), "ground shockwave", 3.0));
    dashing_through_avoids(make());
}

#[test]
fn nightfall_hits_a_standing_player_and_can_be_walked_out_of() {
    for phase in 0..=2 {
        let make = || arena("boss_eclipse_archon", phase, 2);
        assert!(standing_still_is_hit(make(), "void meteor", 3.0));
        walking_out_avoids(make());
    }
}

#[test]
fn corona_ring_hits_a_standing_player_and_can_be_dashed() {
    let make = || arena("boss_eclipse_archon", 0, 4);
    assert!(standing_still_is_hit(make(), "ground shockwave", 3.0));
    dashing_through_avoids(make());
}

/// A circling player in a long fight: every new attack shows up and the boss never idles long.
fn fight(behavior: &str, phase: i32, wanted: &[EnemySubState], max_idle: f32) {
    let mut state = arena(behavior, phase, 0);
    let hp = state.enemies[0].hp;
    let mut seen = Vec::new();
    let (mut idle, mut worst) = (0.0_f32, 0.0_f32);
    for _ in 0..(60.0 / DT) as usize {
        state.enemies.retain(|e| e.id == 77);
        state.enemies[0].hp = hp;
        let rel = state.player.pos - state.enemies[0].pos;
        let tangent = Vec2::new(-rel.y, rel.x).normalized();
        let radial = rel.normalized() * ((300.0 - rel.length()) / 100.0);
        let centre = state.player.pos * (-(state.player.pos.length() - 450.0).max(0.0) / 100.0);
        let input = SimInput {
            move_dir: (tangent + radial + centre.normalized() * centre.length().min(2.0))
                .normalized(),
            ..SimInput::default()
        };
        step(&mut state, &input, DT);
        let boss = &state.enemies[0];
        let sub = boss.ai.sub_state;
        if !seen.contains(&sub) {
            seen.push(sub);
        }
        let resting = boss.ai.signature.is_none()
            && boss.ai.boss_phase_recovery_left <= 0.0
            && matches!(
                sub,
                EnemySubState::None | EnemySubState::EclipseOrbit | EnemySubState::EclipseEscape
            );
        idle = if resting { idle + DT } else { 0.0 };
        worst = worst.max(idle);
    }
    for s in wanted {
        assert!(seen.contains(s), "{behavior} p{phase} never used {s:?}");
    }
    assert!(
        worst <= max_idle + 3.0 * DT,
        "{behavior} p{phase} idled {worst:.2} s"
    );
}

#[test]
fn both_bosses_use_new_attacks_without_long_pauses() {
    for (phase, limit) in [(0, 1.6), (1, 1.4), (2, 1.4)] {
        fight(
            "boss_trapmaster",
            phase,
            &[
                EnemySubState::TrapmasterLane,
                EnemySubState::TrapmasterAnvilWindup,
            ],
            limit,
        );
        fight(
            "boss_eclipse_archon",
            phase,
            &[
                EnemySubState::EclipseNightfall,
                EnemySubState::EclipseCorona,
            ],
            limit,
        );
    }
}
