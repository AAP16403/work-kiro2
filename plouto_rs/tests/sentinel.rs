//! The Sentinel and its front shield, driven through the live `step()`.

use plouto_rs::sim::bulwark::{self, ARC_HALF};
use plouto_rs::sim::config::PLAYER_SPEED;
use plouto_rs::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use plouto_rs::sim::level::{plan_wave, ENEMY_CLASSES};
use plouto_rs::sim::math::{arena_inside, clamp_entity_to_map, Vec2};
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::rng::SimRng;
use plouto_rs::sim::squads::{enemy_card, wrap_pi, Duty};
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;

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
    let mut e = Enemy::new(id, pos, 100_000, 60.0, behavior);
    e.spawn_index = state.enemy_spawn_count;
    state.enemy_spawn_count += 1;
    state.enemies.push(e);
    id
}

fn get(state: &SimState, id: u64) -> &Enemy {
    state.enemies.iter().find(|e| e.id == id).expect("alive")
}

fn get_mut(state: &mut SimState, id: u64) -> &mut Enemy {
    state.enemies.iter_mut().find(|e| e.id == id).expect("alive")
}

/// A frozen Sentinel 230 units to the right of the player, shield facing the player.
fn standoff() -> (SimState, u64) {
    let mut state = arena("circle", 5, 12);
    state.player.pos = Vec2::new(-230.0, 0.0);
    let id = add(&mut state, "sentinel", Vec2::ZERO);
    get_mut(&mut state, id).stun_until = 1.0e6;
    step(&mut state, &SimInput::default(), DT);
    assert!(bulwark::is_up(get(&state, id)));
    (state, id)
}

fn shot(from: Vec2, to: Vec2, speed: f32, damage: i32) -> Projectile {
    let vel = (to - from).normalized() * speed;
    Projectile::new(from, vel, damage, 2.0, "player", "bullet")
}

/// Runs until every player shot is gone and returns the events.
fn fly(state: &mut SimState) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..120 {
        events.extend(step(state, &SimInput::default(), DT));
        if !state.projectiles.iter().any(|p| p.owner == "player") {
            break;
        }
    }
    events
}

#[test]
fn front_shots_stop_on_the_shield() {
    let (mut state, id) = standoff();
    let full = get(&state, id).bulwark.hp;
    state.projectiles.push(shot(Vec2::new(-200.0, 0.0), Vec2::ZERO, 500.0, 20));
    let events = fly(&mut state);
    let e = get(&state, id);
    assert_eq!(e.hp, e.max_hp, "body untouched");
    assert_eq!(e.bulwark.hp, full - 20);
    assert!(events.iter().any(|e| matches!(e, SimEvent::ShieldBlock { .. })));
    assert!(!events.iter().any(|e| matches!(e, SimEvent::Popup { .. })), "no damage number");
}

#[test]
fn fast_shots_do_not_skip_through() {
    let (mut state, id) = standoff();
    state.projectiles.push(shot(Vec2::new(-200.0, 0.0), Vec2::ZERO, 30_000.0, 20));
    fly(&mut state);
    assert_eq!(get(&state, id).hp, get(&state, id).max_hp);
}

#[test]
fn shots_from_behind_hurt_the_body() {
    let (mut state, id) = standoff();
    let full = get(&state, id).bulwark.hp;
    state.projectiles.push(shot(Vec2::new(200.0, 0.0), Vec2::ZERO, 500.0, 20));
    fly(&mut state);
    assert!(get(&state, id).hp < get(&state, id).max_hp);
    assert_eq!(get(&state, id).bulwark.hp, full);
}

#[test]
fn a_shot_starting_behind_the_shield_is_never_eaten() {
    let (mut state, id) = standoff();
    let full = get(&state, id).bulwark.hp;
    // Starts between the body and the shield and flies out through it.
    state.projectiles.push(shot(Vec2::new(-30.0, 30.0), Vec2::new(-200.0, 30.0), 500.0, 20));
    for _ in 0..20 {
        step(&mut state, &SimInput::default(), DT);
    }
    assert_eq!(get(&state, id).bulwark.hp, full);
    assert!(state.projectiles.iter().any(|p| p.pos.x < -100.0));
}

#[test]
fn an_ally_behind_is_protected() {
    let (mut state, id) = standoff();
    let ally = add(&mut state, "ranged", Vec2::new(75.0, 20.0));
    get_mut(&mut state, ally).stun_until = 1.0e6;
    step(&mut state, &SimInput::default(), DT);
    assert!(get(&state, ally).bulwark.covered);
    state.projectiles.push(shot(state.player.pos + Vec2::new(12.0, 0.0), Vec2::new(75.0, 20.0), 500.0, 20));
    fly(&mut state);
    assert_eq!(get(&state, ally).hp, get(&state, ally).max_hp);
    assert!(get(&state, id).bulwark.hp < get(&state, id).bulwark.max);
}

#[test]
fn the_shield_breaks_staggers_shoves_and_reforms() {
    let (mut state, id) = standoff();
    get_mut(&mut state, id).stun_until = -1.0;
    let squad = get(&state, id).ai.squad;
    let ally = add(&mut state, "ranged", Vec2::new(60.0, 40.0));
    get_mut(&mut state, ally).ai.squad = squad;
    let before = (get(&state, ally).pos - get(&state, id).pos).length();
    let max = get(&state, id).bulwark.max;
    get_mut(&mut state, id).bulwark.hp = 10;
    state.projectiles.push(shot(Vec2::new(-200.0, 0.0), Vec2::ZERO, 900.0, 20));
    let mut events = Vec::new();
    while !events.iter().any(|e| matches!(e, SimEvent::ShieldBreak { .. })) {
        events.extend(step(&mut state, &SimInput::default(), DT));
    }
    let e = get(&state, id);
    assert!(!bulwark::is_up(e) && e.is_stunned(state.time + 1.8) && !e.is_stunned(state.time + 2.1));
    assert!((get(&state, ally).pos - e.pos).length() > before + 20.0);
    // Wide open while broken.
    state.projectiles.push(shot(Vec2::new(-200.0, 0.0), get(&state, id).pos, 900.0, 20));
    fly(&mut state);
    assert!(get(&state, id).hp < get(&state, id).max_hp);
    for _ in 0..(6.2 / DT) as usize {
        step(&mut state, &SimInput::default(), DT);
    }
    let e = get(&state, id);
    assert!(bulwark::is_up(e));
    assert_eq!(e.bulwark.hp, max);
}

#[test]
fn piercing_shots_go_through_at_half_damage() {
    let (mut state, id) = standoff();
    let full = get(&state, id).bulwark.hp;
    let mut p = shot(Vec2::new(-200.0, 0.0), Vec2::ZERO, 900.0, 40);
    p.projectile_type = "railgun".to_string();
    p.pierce_left = 3;
    state.projectiles.push(p);
    let events = fly(&mut state);
    let e = get(&state, id);
    assert_eq!(e.bulwark.hp, full - 40);
    let dealt = events.iter().find_map(|ev| match ev {
        SimEvent::DamageResolved(r) => Some(r.raw_damage),
        _ => None,
    });
    assert_eq!(dealt, Some(20));
    assert!(e.hp < e.max_hp);
}

#[test]
fn ultra_ignores_the_shield() {
    let (mut state, id) = standoff();
    let full = get(&state, id).bulwark.hp;
    state.player.ultra_charges = 1;
    let input = SimInput {
        ultra_pressed: true,
        aim_world: Vec2::ZERO,
        ..SimInput::default()
    };
    step(&mut state, &input, DT);
    for _ in 0..60 {
        step(&mut state, &SimInput::default(), DT);
    }
    assert!(get(&state, id).hp < get(&state, id).max_hp);
    assert_eq!(get(&state, id).bulwark.hp, full);
}

#[test]
fn walking_round_it_at_230_units_gets_behind_the_shield() {
    let mut state = arena("circle", 9, 12);
    state.player.pos = Vec2::new(-230.0, 0.0);
    let id = add(&mut state, "sentinel", Vec2::ZERO);
    get_mut(&mut state, id).attack_cd = 1.0e6;
    let mut angle = std::f32::consts::PI;
    let mut behind_at = None;
    for frame in 0..(10.0 / DT) as usize {
        angle += PLAYER_SPEED / 230.0 * DT;
        state.player.pos = Vec2::new(angle.cos(), angle.sin()) * 230.0;
        get_mut(&mut state, id).pos = Vec2::ZERO;
        step(&mut state, &SimInput::default(), DT);
        let off = wrap_pi(angle - get(&state, id).bulwark.facing).abs();
        if off > ARC_HALF + 0.05 {
            behind_at = Some(frame as f32 * DT);
            break;
        }
    }
    let t = behind_at.expect("never got round it");
    assert!((2.0..7.0).contains(&t), "{t}");
    // And a shot from there reaches the body.
    get_mut(&mut state, id).stun_until = 1.0e6;
    state.projectiles.push(shot(state.player.pos * 0.9, Vec2::ZERO, 2000.0, 20));
    fly(&mut state);
    assert!(get(&state, id).hp < get(&state, id).max_hp);
}

#[test]
fn a_standing_player_is_tracked() {
    let mut state = arena("circle", 9, 12);
    state.player.pos = Vec2::new(-230.0, 0.0);
    let id = add(&mut state, "sentinel", Vec2::ZERO);
    step(&mut state, &SimInput::default(), DT);
    state.player.pos = Vec2::new(230.0, 0.0);
    for _ in 0..(4.0 / DT) as usize {
        state.player.pos = Vec2::new(230.0, 0.0);
        get_mut(&mut state, id).pos = Vec2::ZERO;
        step(&mut state, &SimInput::default(), DT);
    }
    assert!(wrap_pi(get(&state, id).bulwark.facing).abs() < 0.1);
}

#[test]
fn waves_introduce_it_late_and_keep_it_rare() {
    let class = ENEMY_CLASSES.iter().find(|c| c.key == "sentinels").unwrap();
    assert_eq!((class.unlock_wave, class.weight), (11, 0.8));
    let mut twice = false;
    for wave in 1..=60 {
        for seed in 0..60 {
            let plan = plan_wave(wave, "hard", 30, 1.5, None, &mut SimRng::new(seed));
            let n = plan.behavior_counts.get("sentinel").copied().unwrap_or(0);
            let cap = if wave < 11 { 0 } else if wave <= 20 { 1 } else { 2 };
            assert!(n <= cap, "wave {wave}: {n}");
            twice |= n == 2;
        }
    }
    assert!(twice);
    let first = plan_wave(11, "normal", 20, 1.0, None, &mut SimRng::new(1));
    assert_eq!(first.behavior_counts.get("sentinel"), Some(&1));
    assert!(first.intro_hint.is_some_and(|h| h.contains("SENTINEL")));
    let new_kinds = ["engineer", "tank", "sniper", "spitter", "flyer", "bomber", "swarm"];
    assert!(new_kinds.iter().all(|k| !first.behavior_counts.contains_key(*k)));
}

#[test]
fn guns_take_posts_in_the_shadow_of_the_shield() {
    let card = enemy_card(EnemyRole::Sentinel).unwrap();
    assert_eq!(card.duty, Duty::Vanguard);
    for map in MAPS {
        let mut state = arena(map, 21, 12);
        let at = |s: &SimState, x: f32, y: f32| {
            clamp_entity_to_map(s.player.pos + Vec2::new(x, y), s.room_radius, 20.0, &s.map_type)
        };
        let s_pos = at(&state, 60.0, 170.0);
        let id = add(&mut state, "sentinel", s_pos);
        let g_pos = at(&state, -90.0, 220.0);
        let gun = add(&mut state, "ranged", g_pos);
        get_mut(&mut state, gun).speed = 110.0;
        let home = state.player.pos;
        let mut covered = 0;
        for _ in 0..(8.0 / DT) as usize {
            state.player.pos = home;
            step(&mut state, &SimInput::default(), DT);
            covered += u32::from(get(&state, gun).bulwark.covered);
        }
        assert!(covered > 60, "{map}: covered for {covered} steps");
        assert!(get(&state, id).bulwark.max > 0);
    }
}

#[test]
fn it_bashes_with_a_warning_and_never_pins_in_every_arena() {
    for map in MAPS {
        let mut state = arena(map, 31, 12);
        let pos = clamp_entity_to_map(
            state.player.pos + Vec2::new(0.0, 120.0),
            state.room_radius,
            20.0,
            map,
        );
        let id = add(&mut state, "sentinel", pos);
        get_mut(&mut state, id).attack_cd = 0.0;
        let (mut warned, mut opened) = (0.0, false);
        let mut hp = state.player.hp;
        let mut hit_times = Vec::new();
        for frame in 0..(14.0 / DT) as usize {
            step(&mut state, &SimInput::default(), DT);
            let e = get(&state, id);
            if e.ai.sub_state == EnemySubState::SentinelBashWindup {
                warned += DT;
            }
            opened |= e.bulwark.open > 0.0;
            if state.player.hp < hp {
                assert!(hp - state.player.hp <= 24, "{map}: moderate damage");
                hit_times.push(frame as f32 * DT);
                hp = state.player.hp;
            }
            assert!(arena_inside(state.player.pos, state.room_radius, map), "{map}");
        }
        assert!(warned >= 0.55, "{map}: warned {warned}");
        assert!(opened, "{map}: no punish window");
        assert!((1..=4).contains(&hit_times.len()), "{map}: {hit_times:?}");
        // Never twice in a row: the player always has time to leave.
        assert!(hit_times.windows(2).all(|w| w[1] - w[0] > 4.0), "{map}: {hit_times:?}");
    }
}

#[test]
fn it_plants_for_a_shooter_from_wave_16_only() {
    for (wave, plants) in [(15, false), (16, true)] {
        let (mut state, id) = standoff();
        state.wave = wave;
        get_mut(&mut state, id).stun_until = -1.0;
        let gun = add(&mut state, "ranged", Vec2::new(80.0, 0.0));
        let g = get_mut(&mut state, gun);
        g.stun_until = 1.0e6;
        g.ai.sub_state = EnemySubState::RangedWindup;
        step(&mut state, &SimInput::default(), DT);
        assert_eq!(get(&state, id).bulwark.plant > 0.0, plants, "wave {wave}");
    }
}
