use std::f32::consts::TAU;

use plouto_rs::sim::config::{MAP_CIRCLE, MAP_CROSS, MAP_DIAMOND, MAP_DONUT, ROOM_RADIUS_DEFAULT};
use plouto_rs::sim::locomotion::route_point;
use plouto_rs::sim::math::{
    arena_inside, clamp_entity_to_map, donut_pit_radius, point_segment_distance, Vec2,
};

/// Clearance (body pad) used by every routing test in this file.
const PAD: f32 = 16.0;

/// Deterministic polar grid: `radii` evenly spaced radii in [r_min, r_max],
/// each sampled at 24 fixed angles. No RNG, so the same points every run.
fn polar_grid(r_min: f32, r_max: f32, radii: usize) -> Vec<Vec2> {
    let mut pts = Vec::with_capacity(radii * 24);
    for ri in 0..radii {
        let t = if radii > 1 {
            ri as f32 / (radii - 1) as f32
        } else {
            0.0
        };
        let r = r_min + (r_max - r_min) * t;
        for ai in 0..24 {
            let a = ai as f32 * TAU / 24.0;
            pts.push(Vec2::new(r * a.cos(), r * a.sin()));
        }
    }
    pts
}

#[test]
fn donut_route_never_crosses_pit() {
    let r = ROOM_RADIUS_DEFAULT;
    let pit_r = donut_pit_radius(r, PAD);
    // Outside-the-pit points that still sit on the floor (inside the outer rim).
    let pts = polar_grid(pit_r + 1.0, r - 1.0, 10);

    for &from in &pts {
        for &to in &pts {
            for spawn_index in 0..2i64 {
                let wp = route_point(from, to, MAP_DONUT, r, PAD, spawn_index);
                assert!(
                    wp.x.is_finite() && wp.y.is_finite(),
                    "non-finite waypoint: from={from:?} to={to:?} wp={wp:?}"
                );
                assert!(
                    arena_inside(wp, r, MAP_DONUT),
                    "waypoint left the Donut floor: from={from:?} to={to:?} wp={wp:?}"
                );

                let d_first = point_segment_distance(Vec2::ZERO, from, wp);
                assert!(
                    d_first >= pit_r - 0.5,
                    "from->wp leg enters Donut pit (dist {d_first}): from={from:?} to={to:?} wp={wp:?} spawn={spawn_index}"
                );
                // The wp->to leg is not asserted here: the enemy re-plans every tick, so only
                // the step it takes now must stay out of the pit. See the trajectory test below.
            }
        }
    }
}

/// Follows route_point tick by tick (re-planning from the new position each time), the way
/// the simulation does, and checks that the enemy never steps into the pit and still makes
/// progress toward its target.
#[test]
fn donut_replanned_trajectory_avoids_pit_and_arrives() {
    let r = ROOM_RADIUS_DEFAULT;
    let pit_r = donut_pit_radius(r, PAD);
    let pts = polar_grid(pit_r + 1.0, r - 1.0, 10);
    const STEP: f32 = 8.0;
    const MAX_STEPS: usize = 400;

    let mut failures = Vec::new();
    for &start in &pts {
        for &goal in &pts {
            if (goal - start).length() < 20.0 {
                continue;
            }
            let mut pos = start;
            let mut reached = false;
            for _ in 0..MAX_STEPS {
                let wp = route_point(pos, goal, MAP_DONUT, r, PAD, 0);
                let to_wp = wp - pos;
                let len = to_wp.length();
                let next = if len <= STEP {
                    wp
                } else {
                    pos + to_wp * (STEP / len)
                };
                let d = point_segment_distance(Vec2::ZERO, pos, next);
                if d < pit_r - 0.5 {
                    failures.push(format!(
                        "entered pit: start={start:?} goal={goal:?} at={pos:?}"
                    ));
                    break;
                }
                pos = next;
                if (pos - goal).length() < STEP {
                    reached = true;
                    break;
                }
            }
            if !reached && failures.len() < 8 && !failures.iter().any(|f| f.contains("entered pit"))
            {
                failures.push(format!(
                    "no arrival within {MAX_STEPS} steps: start={start:?} goal={goal:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} trajectory failures, first: {:?}",
        failures.len(),
        failures.first()
    );
}

#[test]
fn cross_route_first_leg_inside_cross() {
    let r = ROOM_RADIUS_DEFAULT;

    // Vertical arm: narrow in x (well inside the arm half-width), long in y.
    // Horizontal arm: the mirror image. Coordinates are fractions of the room
    // radius so the samples stay clear of the arm edges.
    let mut vertical_arm = Vec::new();
    let mut horizontal_arm = Vec::new();
    for &fx in &[-0.2f32, -0.1, 0.0, 0.1, 0.2] {
        for &fy in &[0.6f32, 0.75, 0.95] {
            for sign in [-1.0f32, 1.0] {
                vertical_arm.push(Vec2::new(fx * r, sign * fy * r));
                horizontal_arm.push(Vec2::new(sign * fy * r, fx * r));
            }
        }
    }

    let mut pairs: Vec<(Vec2, Vec2)> = Vec::new();
    for &a in &vertical_arm {
        for &b in &horizontal_arm {
            pairs.push((a, b));
            pairs.push((b, a));
        }
    }

    for (from, to) in pairs {
        let wp = route_point(from, to, MAP_CROSS, r, PAD, 0);
        assert!(
            arena_inside(wp, r, MAP_CROSS),
            "waypoint left the Cross: from={from:?} to={to:?} wp={wp:?}"
        );

        for (leg_name, a, b) in [("from->wp", from, wp), ("wp->to", wp, to)] {
            for step in 0..=30 {
                let t = step as f32 / 30.0;
                let p = a + (b - a) * t;
                assert!(
                    arena_inside(p, r, MAP_CROSS),
                    "{leg_name} sample {step} left the Cross: from={from:?} to={to:?} wp={wp:?} p={p:?}"
                );
            }
        }
    }
}

#[test]
fn circle_and_diamond_route_identity() {
    let r = ROOM_RADIUS_DEFAULT;
    let pts = polar_grid(0.0, r - 1.0, 6);

    for map in [MAP_CIRCLE, MAP_DIAMOND] {
        for &from in &pts {
            for &to in &pts {
                for spawn_index in 0..2i64 {
                    let wp = route_point(from, to, map, r, PAD, spawn_index);
                    assert_eq!(
                        wp, to,
                        "map {map} should not reroute: from={from:?} to={to:?} spawn={spawn_index}"
                    );
                }
            }
        }
    }
}

#[test]
fn donut_clamp_uses_pit_radius() {
    let r = ROOM_RADIUS_DEFAULT;
    let pit_r = donut_pit_radius(r, PAD);
    // Mirror clamp_entity_to_map: the pit side is capped at (outer - 2).
    let outer_r = (r - PAD).max(r * 0.55);
    let expected = pit_r.min(outer_r - 2.0);

    let dirs: Vec<Vec2> = (0..8)
        .map(|i| {
            let a = i as f32 * TAU / 8.0;
            Vec2::new(a.cos(), a.sin())
        })
        .collect();

    for &dir in &dirs {
        for &len in &[0.25 * pit_r, 0.5 * pit_r, pit_r - 1.0] {
            let p = dir * len;
            let c = clamp_entity_to_map(p, r, PAD, MAP_DONUT);
            assert!(
                (c.length() - expected).abs() < 1e-3,
                "pit clamp radius {} != expected {expected}: p={p:?} c={c:?}",
                c.length()
            );
            assert!(
                c.normalized().dot(dir) > 0.999,
                "pit clamp changed direction: p={p:?} c={c:?}"
            );
        }
    }

    // Zero input resolves to the pit edge on +x, never NaN.
    let c0 = clamp_entity_to_map(Vec2::ZERO, r, PAD, MAP_DONUT);
    assert!(c0.x.is_finite() && c0.y.is_finite());
    assert!((c0.length() - expected).abs() < 1e-3, "zero clamp: {c0:?}");
}

// arrival_factor_is_monotonic: not written. No public arrival helper exists in
// plouto_rs/src/sim (arrival is only the Kinematics::arrive_slow_r field and the
// private integrate_batch path), so the test would have to invent an API.

/// A ranged enemy next to an imminent meteor warning should ease away from it: the
/// distance grows over the dodge window, and no single tick moves it faster than its
/// speed allows (the old code teleported the position).
#[test]
fn ranged_enemy_eases_away_from_meteor_warning_without_snapping() {
    use plouto_rs::sim::config::EVENT_METEOR_WARN;
    use plouto_rs::sim::enemy::Enemy;
    use plouto_rs::sim::events::{ArenaEvent, MeteorShower, MeteorZone};
    use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
    use plouto_rs::sim::step::step;

    let mut state = SimState::new(RunSetup {
        seed: 303,
        ..RunSetup::default()
    });
    // Player far away so its own AI does not dominate the enemy's motion.
    state.player.pos = Vec2::new(-600.0, -400.0);
    let zone = Vec2::new(0.0, 0.0);
    state.enemies.clear();
    state
        .enemies
        .push(Enemy::new(1, Vec2::new(40.0, 0.0), 50, 80.0, "ranged"));
    // Impact in about 0.45 s, inside the dodge window.
    let delay = 0.45 - EVENT_METEOR_WARN;
    state.arena_event = Some(ArenaEvent::MeteorShower(MeteorShower {
        wave: state.wave,
        elapsed: 0.0,
        zones: vec![MeteorZone {
            pos: zone,
            delay,
            elapsed: 0.0,
            hit_done: false,
            live_left: 0.25,
        }],
    }));

    let dt = 1.0 / 60.0;
    let input = SimInput::default();
    let start = (state.enemies[0].pos - zone).length();
    let mut max_step = 0.0_f32;
    for _ in 0..12 {
        let before = state.enemies[0].pos;
        step(&mut state, &input, dt);
        max_step = max_step.max((state.enemies[0].pos - before).length());
    }
    let end = (state.enemies[0].pos - zone).length();
    assert!(
        end > start + 2.0,
        "enemy did not ease away from the meteor warning: start {start:.2}, end {end:.2}"
    );
    assert!(
        max_step <= 2.5 * 80.0 * dt + 0.5,
        "enemy jumped {max_step:.2} units in one tick (speed 80 allows about {:.2})",
        80.0 * dt
    );
}
