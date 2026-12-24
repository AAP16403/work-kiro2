//! Each regular enemy has its own move. Everything here drives the live `step()`.

use plouto_rs::sim::config::MAX_ACTIVE_CONSTRUCTIONS;
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::hazards::Trap;
use plouto_rs::sim::math::{arena_inside, clamp_entity_to_map, point_segment_distance_sq, Vec2};
use plouto_rs::sim::replay::state_hash;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;
const MAPS: [&str; 4] = ["circle", "donut", "cross", "diamond"];
const MIN_WARNING: f32 = 0.35;

fn arena(map: &str, seed: u64, wave: i32) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed,
        map_type: map.to_string(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = wave;
    state.wave_active = true;
    state.player.hp = 100_000;
    state.player.max_hp = 100_000;
    // A spot that is floor on all four maps.
    state.player.pos = Vec2::new(0.0, -state.room_radius * 0.6);
    state.player.invincibility_timer = 0.0;
    state
}

fn add(state: &mut SimState, behavior: &str, offset: Vec2) -> u64 {
    let id = state.alloc_id();
    // Turn the offset until it lands on floor, so every map gets the same distance.
    let (center, radius, map) = (state.player.pos, state.room_radius, state.map_type.clone());
    let pos = (0..24)
        .map(|i| center + offset.rotated_deg(i as f32 * 15.0))
        .find(|&p| clamp_entity_to_map(p, radius, 40.0, &map) == p)
        .unwrap_or_else(|| clamp_entity_to_map(center + offset, radius, 40.0, &map));
    let mut enemy = Enemy::new(id, pos, 100_000, 110.0, behavior);
    enemy.spawn_index = state.enemy_spawn_count;
    state.enemy_spawn_count += 1;
    state.enemies.push(enemy);
    id
}

/// Steps with a stationary player for up to `seconds`; returns the time `seen` first holds.
fn run_until(state: &mut SimState, seconds: f32, mut seen: impl FnMut(&SimState) -> bool) -> f32 {
    let home = state.player.pos;
    for frame in 0..(seconds / DT) as usize {
        state.player.pos = home;
        step(state, &SimInput::default(), DT);
        if seen(state) {
            return frame as f32 * DT;
        }
    }
    panic!("move not performed within {seconds}s on {}", state.map_type);
}

fn shot_by<'a>(state: &'a SimState, source: &'a str) -> impl Iterator<Item = &'a str> {
    state
        .projectiles
        .iter()
        .filter(move |p| p.source == source)
        .map(|p| p.projectile_type.as_str())
}

fn traps_of(state: &SimState, kind: &str) -> usize {
    state.traps.iter().filter(|t| t.kind == kind).count()
}

fn enemy(state: &SimState, id: u64) -> &Enemy {
    state.enemies.iter().find(|e| e.id == id).expect("alive")
}

/// Runs a chaser until it blinks; returns (distance on arrival, seconds from arrival to lunge).
fn first_blink(state: &mut SimState, id: u64) -> (f32, f32) {
    let mut previous = enemy(state, id).pos;
    let mut distance = 0.0;
    run_until(state, 12.0, |s| {
        let e = enemy(s, id);
        let jumped = (e.pos - previous).length() > 40.0;
        previous = e.pos;
        if jumped {
            distance = (e.pos - s.player.pos).length();
            assert!(arena_inside(e.pos, s.room_radius, &s.map_type));
        }
        jumped
    });
    assert_eq!(
        state.enemies.iter().filter(|e| e.id == id).count(),
        1,
        "blinking must not collide with the player"
    );
    let warning = run_until(state, 2.0, |s| enemy(s, id).ai.lunge_t > 0.0);
    (distance, warning)
}

#[test]
fn chaser_phases_beside_or_behind_and_winds_up_before_lunging() {
    for map in MAPS {
        let mut state = arena(map, 11, 6);
        let id = add(&mut state, "chaser", Vec2::new(0.0, 250.0));
        let (distance, warning) = first_blink(&mut state, id);
        assert!(
            (70.0..=90.0).contains(&distance),
            "{map}: arrived {distance}"
        );
        assert!(warning >= MIN_WARNING, "{map}: warning {warning}");
    }
}

#[test]
fn every_third_chaser_attack_is_a_plain_lunge_and_blinks_are_rationed() {
    let mut state = arena("circle", 12, 6);
    let id = add(&mut state, "chaser", Vec2::new(0.0, 200.0));
    let home = enemy(&state, id).pos;
    let player = state.player.pos;
    let (mut attacks, mut winding, mut jumped) = (Vec::new(), false, false);
    let mut previous = home;
    for _ in 0..1800 {
        step(&mut state, &SimInput::default(), DT);
        // Put it back at mid range between attacks so each one starts from the same spot.
        let e = &mut state.enemies[0];
        jumped |= (e.pos - previous).length() > 40.0;
        if e.ai.lunge_windup > 0.0 {
            winding = true;
        } else if winding && e.ai.lunge_t > 0.0 {
            winding = false;
            attacks.push(jumped);
            jumped = false;
        } else if e.ai.lunge_t <= 0.0 {
            e.pos = home;
        }
        previous = e.pos;
        // Step aside from each lunge: a chaser that connects is spent.
        let dodging = e.ai.lunge_t > 0.0;
        state.player.pos = player + Vec2::new(if dodging { 150.0 } else { 0.0 }, 0.0);
    }
    assert!(attacks.len() >= 6, "{attacks:?}");
    for (i, blinked) in attacks.iter().enumerate() {
        assert_eq!(*blinked, i % 3 != 2, "attack {i} of {attacks:?}");
    }

    let mut pack = arena("circle", 13, 12);
    for i in 0..8 {
        add(
            &mut pack,
            "chaser",
            Vec2::new(150.0, 0.0).rotated_deg(i as f32 * 45.0),
        );
    }
    let mut blink_times: Vec<f32> = Vec::new();
    for _ in 0..1200 {
        // Only this pack: a cleared wave brings the next one.
        if !pack.wave_active || pack.wave != 12 {
            break;
        }
        let before: Vec<(u64, f32)> = pack.enemies.iter().map(|e| (e.id, e.ai.role_cd)).collect();
        step(&mut pack, &SimInput::default(), DT);
        for e in &pack.enemies {
            if before.iter().any(|&(id, cd)| id == e.id && e.ai.role_cd > cd + 1.0 && e.ai.role_cd > 3.0) {
                blink_times.push(pack.enemy_time);
            }
        }
    }
    assert!(!blink_times.is_empty());
    for window in blink_times.windows(3) {
        assert!(window[2] - window[0] >= 0.99, "{blink_times:?}");
    }
}

#[test]
fn charger_leaves_a_burning_road_and_is_dazed_by_the_wall() {
    for map in MAPS {
        let mut state = arena(map, 21, 8);
        let id = add(&mut state, "charger", Vec2::new(150.0, 0.0));
        run_until(&mut state, 12.0, |s| traps_of(s, "fire_trail") >= 2);
        let mut most = 0;
        for _ in 0..90 {
            step(&mut state, &SimInput::default(), DT);
            most = most.max(traps_of(&state, "fire_trail"));
            for t in &state.traps {
                assert!(arena_inside(t.pos, state.room_radius, map), "{map}");
            }
            if state.enemies.iter().all(|e| e.id != id) {
                break;
            }
        }
        assert!(most <= 9, "{map}: {most} pieces from one charge");
    }

    // Player hugging the wall: the lane ends on it, so the charge ends in a long stop.
    let mut state = arena("circle", 22, 8);
    state.player.pos = Vec2::new(state.room_radius - 40.0, 0.0);
    let id = add(&mut state, "charger", Vec2::new(-180.0, 0.0));
    let side = Vec2::new(0.0, 200.0);
    run_until(&mut state, 12.0, |s| {
        enemy(s, id).ai.sub_state == EnemySubState::ChargerCharging
    });
    // Step out of the lane and wait for the crash.
    state.player.pos += side;
    run_until(&mut state, 2.0, |s| {
        enemy(s, id).ai.sub_state == EnemySubState::ChargerCooldown
    });
    assert!(enemy(&state, id).ai.state_timer.unwrap() > 1.1);
}

#[test]
fn flyer_strafes_past_and_drops_slow_darts() {
    for map in MAPS {
        let mut state = arena(map, 31, 8);
        let id = add(&mut state, "flyer", Vec2::new(0.0, 170.0));
        run_until(&mut state, 12.0, |s| {
            enemy(s, id).ai.sub_state == EnemySubState::FlyerWindup
        });
        let (from, to) = (enemy(&state, id).pos, enemy(&state, id).ai.dash_target);
        let miss = point_segment_distance_sq(state.player.pos, from, to).sqrt();
        assert!((60.0..=80.0).contains(&miss), "{map}: passes {miss} away");
        assert!(arena_inside(to, state.room_radius, map), "{map}");
        let warning = run_until(&mut state, 2.0, |s| shot_by(s, "flyer").next().is_some());
        assert!(warning >= MIN_WARNING, "{map}: warning {warning}");
        let mut darts = 1;
        let mut seen = state.projectiles.len();
        for _ in 0..90 {
            step(&mut state, &SimInput::default(), DT);
            let now = shot_by(&state, "flyer").count();
            darts += now.saturating_sub(seen);
            seen = now;
        }
        assert_eq!(darts, 6, "{map}");
    }
}

#[test]
fn ranged_throws_a_disc_and_waits_for_it() {
    for map in MAPS {
        let mut state = arena(map, 41, 8);
        let id = add(&mut state, "ranged", Vec2::new(180.0, 0.0));
        run_until(&mut state, 12.0, |s| {
            enemy(s, id).ai.sub_state == EnemySubState::RangedWindup
        });
        let warning = run_until(&mut state, 2.0, |s| shot_by(s, "ranged").next().is_some());
        assert!(warning >= MIN_WARNING, "{map}: warning {warning}");
        assert_eq!(
            shot_by(&state, "ranged").collect::<Vec<_>>(),
            ["boomerang_lance"]
        );
        for _ in 0..600 {
            step(&mut state, &SimInput::default(), DT);
            assert!(shot_by(&state, "ranged").count() <= 1, "{map}");
        }
    }
}

#[test]
fn spitter_lays_delayed_acid_and_spits_once_between_lobs() {
    for map in MAPS {
        let mut state = arena(map, 51, 8);
        add(&mut state, "spitter", Vec2::new(200.0, 0.0));
        run_until(&mut state, 12.0, |s| traps_of(s, "acid_pool") > 0);
        for t in &state.traps {
            assert!(t.armed_delay - t.t >= MIN_WARNING);
            assert!(arena_inside(t.pos, state.room_radius, map), "{map}");
        }
        run_until(&mut state, 6.0, |s| shot_by(s, "spitter").count() == 1);
    }

    // A crowd of them never exceeds the pool cap.
    let mut state = arena("circle", 52, 12);
    for i in 0..8 {
        add(
            &mut state,
            "spitter",
            Vec2::new(200.0, 0.0).rotated_deg(i as f32 * 45.0),
        );
    }
    for _ in 0..1500 {
        step(&mut state, &SimInput::default(), DT);
        assert!(traps_of(&state, "acid_pool") <= 9);
    }
}

#[test]
fn role_hazards_leave_room_in_the_shared_trap_cap() {
    let mut state = arena("circle", 53, 12);
    for i in 0..MAX_ACTIVE_CONSTRUCTIONS - 2 {
        let pos = Vec2::new(-300.0 + i as f32 * 40.0, 300.0);
        state
            .traps
            .push(Trap::new(pos, 20.0, 5, 60.0, 0.5, "molten_pool"));
    }
    add(&mut state, "spitter", Vec2::new(200.0, 0.0));
    add(&mut state, "charger", Vec2::new(-150.0, 0.0));
    for _ in 0..600 {
        step(&mut state, &SimInput::default(), DT);
        assert_eq!(traps_of(&state, "acid_pool"), 0);
        assert_eq!(traps_of(&state, "fire_trail"), 0);
    }
}

#[test]
fn tank_stomps_up_close_and_shells_from_afar() {
    for map in MAPS {
        let mut state = arena(map, 61, 8);
        let id = add(&mut state, "tank", Vec2::new(130.0, 0.0));
        run_until(&mut state, 12.0, |s| {
            enemy(s, id).ai.sub_state == EnemySubState::TankWindup
        });
        let warning = run_until(&mut state, 2.0, |s| !s.shock_rings.is_empty());
        assert!(warning >= 0.55, "{map}: warning {warning}");
        assert_eq!(state.shock_rings[0].max_radius, 190.0);

        let mut far = arena(map, 62, 8);
        add(&mut far, "tank", Vec2::new(300.0, 0.0));
        run_until(&mut far, 12.0, |s| shot_by(s, "tank").next().is_some());
        assert!(far.shock_rings.is_empty());
    }
}

#[test]
fn engineer_fences_its_mines_with_a_warning() {
    for map in MAPS {
        let mut state = arena(map, 71, 8);
        add(&mut state, "engineer", Vec2::new(240.0, 0.0));
        // Two of its mines, away from the player so neither is tripped.
        for x in [-60.0, 60.0] {
            let pos = state.player.pos + Vec2::new(x, 90.0);
            state.traps.push(Trap::new(pos, 28.0, 16, 10.0, 0.7, "mine"));
        }
        run_until(&mut state, 12.0, |s| {
            s.lasers.iter().any(|l| l.source == "engineer")
        });
        let fence = state.lasers.iter().find(|l| l.source == "engineer").unwrap();
        assert!((fence.end - fence.start).length() <= 230.0);
        assert!(fence.warn - fence.t >= MIN_WARNING);
        assert_eq!(fence.damage, 9);
    }
}

#[test]
fn bomber_alternates_single_bombs_and_carpets() {
    for map in MAPS {
        let mut state = arena(map, 81, 8);
        add(&mut state, "bomber", Vec2::new(250.0, 0.0));
        run_until(&mut state, 12.0, |s| shot_by(s, "bomber").count() == 1);
        state.projectiles.clear();
        run_until(&mut state, 8.0, |s| shot_by(s, "bomber").count() == 3);
        let mut fuses: Vec<f32> = state.projectiles.iter().map(|p| p.ttl).collect();
        fuses.sort_by(f32::total_cmp);
        assert!(fuses[0] >= MIN_WARNING);
        assert!((fuses[1] - fuses[0] - 0.22).abs() < 1e-3);
        assert!((fuses[2] - fuses[1] - 0.22).abs() < 1e-3);
    }
}

#[test]
fn sniper_follows_a_miss_with_one_quick_shot() {
    let mut state = arena("circle", 91, 8);
    let id = add(&mut state, "sniper", Vec2::new(300.0, 0.0));
    run_until(&mut state, 12.0, |s| {
        let e = enemy(s, id);
        e.ai.sub_state == EnemySubState::SniperWindup && e.ai.sub_timer < 0.2
    });
    // Leave the locked beam so the first shot misses.
    let home = state.player.pos;
    state.player.pos = home + Vec2::new(0.0, 90.0);
    run_until(&mut state, 2.0, |s| {
        enemy(s, id).ai.sub_state == EnemySubState::SniperRecover
    });
    run_until(&mut state, 3.0, |s| {
        let e = enemy(s, id);
        e.ai.sub_state == EnemySubState::SniperWindup && e.ai.role_n == 2
    });
    let aim = enemy(&state, id).ai.sub_timer;
    assert!((MIN_WARNING..=0.55).contains(&aim), "{aim}");
    // Standing still or not, there is no third shot in the same cycle.
    run_until(&mut state, 2.0, |s| {
        enemy(s, id).ai.sub_state == EnemySubState::SniperRecover
    });
    assert_eq!(enemy(&state, id).ai.role_n, 0);
}

#[test]
fn egg_sac_leaves_acid_when_it_hatches() {
    let mut state = arena("circle", 95, 8);
    let id = add(&mut state, "egg_sac", Vec2::new(250.0, 0.0));
    state.enemies[0].ai.hatch_timer = 0.1;
    run_until(&mut state, 2.0, |s| s.enemies.iter().all(|e| e.id != id));
    assert_eq!(traps_of(&state, "acid_pool"), 1);
    assert!(state.traps[0].armed_delay - state.traps[0].t >= MIN_WARNING);
}

#[test]
fn mixed_roster_is_deterministic_and_stays_in_the_arena() {
    const ROSTER: [&str; 18] = [
        "chaser", "ranged", "sniper", "bomber", "tank", "charger", "spitter", "flyer", "engineer",
        "swarm", "egg_sac", "sentinel", "splitter", "shard", "tether", "burrower", "harvester", "conductor",
    ];
    for map in MAPS {
        let simulate = || {
            let mut state = arena(map, 99, 10);
            for (i, role) in ROSTER.iter().enumerate() {
                let offset = Vec2::new(220.0, 0.0).rotated_deg(i as f32 * 32.7);
                add(&mut state, role, offset);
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
                assert!(state.traps.len() <= MAX_ACTIVE_CONSTRUCTIONS);
                if frame % 90 == 0 {
                    hashes.push(state_hash(&state));
                }
            }
            hashes
        };
        assert_eq!(simulate(), simulate(), "{map}");
    }
}
