//! Enemy cards, squads, posts and curved travel.
use plouto_rs::sim::ai_skill::ai_skill;
use plouto_rs::sim::enemy::{Enemy, EnemyRole};
use plouto_rs::sim::level::{enemy_stats, ENEMY_CLASSES};
use plouto_rs::sim::math::{arena_inside, Vec2};
use plouto_rs::sim::perception::{Perception, WorldRect};
use plouto_rs::sim::squads::*;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;
const ROOM: f32 = 900.0;

fn sees(player: Vec2, vel: Vec2) -> Perception {
    let far = Vec2::new(2_000.0, 2_000.0);
    Perception {
        player_pos: player,
        smoothed_vel: vel,
        intent_vel: vel,
        aim_dir: Vec2::new(1.0, 0.0),
        is_dashing: false,
        invulnerable_left: 0.0,
        boosting: false,
        hull_frac: 1.0,
        ultra_ready: false,
        on_screen_rect: WorldRect { min: -far, max: far },
        breathing_room_left: 0.0,
    }
}

fn crew(keys: &[&str], at: Vec2) -> Vec<Enemy> {
    keys.iter()
        .enumerate()
        .map(|(i, key)| {
            let mut e = Enemy::new(i as u64 + 1, at + Vec2::new(0.0, i as f32 * 30.0), 50, 90.0, key);
            e.spawn_index = i as i64;
            e
        })
        .collect()
}

fn plan(enemies: &mut [Enemy], state: &mut SquadState, seen: &Perception, seconds: f32) -> Vec<Option<Post>> {
    let skill = ai_skill("normal", 12);
    let mut posts = Vec::new();
    for i in 0..(seconds / DT).max(1.0) as usize {
        posts = plan_posts(enemies, state, seen, &skill, 12, ROOM, "circle", i as f32 * DT, DT);
    }
    posts
}

#[test]
fn every_enemy_has_a_card_a_known_class_and_usable_distances() {
    let roles = [
        EnemyRole::Chaser, EnemyRole::Ranged, EnemyRole::Sniper, EnemyRole::Bomber, EnemyRole::Tank, EnemyRole::Sentinel,
        EnemyRole::Charger, EnemyRole::Spitter, EnemyRole::Flyer, EnemyRole::Engineer, EnemyRole::Swarm,
        EnemyRole::Splitter, EnemyRole::Tether, EnemyRole::Burrower, EnemyRole::Harvester, EnemyRole::Conductor,
    ];
    for role in roles {
        assert!(enemy_card(role).is_some(), "{role:?} has no card in ENEMY_CARDS");
    }
    for card in ENEMY_CARDS {
        assert_eq!(EnemyRole::from_key(card.key), Some(card.role), "{}", card.key);
        assert!(ENEMY_CLASSES.iter().any(|c| c.key == card.class), "{} has an unknown class", card.key);
        assert!(card.band[0] < card.band[1] && card.press <= card.band[1], "{}", card.key);
        assert!(card.threat > 0 && card.share > 0.0, "{}", card.key);
        assert!(enemy_stats(card.key, 10, "normal").0 > 0, "{}", card.key);
    }
    for class in ENEMY_CLASSES {
        assert!(ENEMY_CARDS.iter().any(|c| c.class == class.key), "{} has no members", class.key);
    }
}

#[test]
fn a_wave_is_split_into_mixed_squads() {
    use EnemyRole::*;
    let roles = [Tank, Tank, Chaser, Chaser, Chaser, Chaser, Ranged, Ranged, Sniper, Sniper, Swarm, Bomber];
    let squads = muster(&roles);
    assert_eq!(squads[10], None, "swarms move as their own pack");
    let of = |s: u8| -> Vec<EnemyRole> {
        roles.iter().zip(&squads).filter(|(_, q)| **q == Some(s)).map(|(r, _)| *r).collect()
    };
    assert_eq!(squad_count(11), 2);
    for s in 0..2 {
        let crew = of(s);
        assert!((5..=6).contains(&crew.len()), "{crew:?}");
        assert!(crew.contains(&Tank) && crew.contains(&Ranged) && crew.contains(&Chaser), "{crew:?}");
    }
}

#[test]
fn formations_follow_from_the_duties_present() {
    use Duty::*;
    for (duties, expected) in [
        (vec![Vanguard, Gunner], Formation::Phalanx),
        (vec![Gunner, Marksman, Striker], Formation::Crossfire),
        (vec![Striker, Striker], Formation::Pincer),
        (vec![Skirmisher, Striker], Formation::Hunt),
        (vec![Controller, Striker], Formation::Net),
    ] {
        assert_eq!(choose_formation(&duties), expected, "{duties:?}");
    }
}

#[test]
fn tanks_stand_in_front_and_snipers_behind() {
    let mut enemies = crew(&["tank", "ranged", "sniper", "chaser"], Vec2::new(500.0, 0.0));
    let mut state = SquadState::new(Vec2::ZERO);
    let posts = plan(&mut enemies, &mut state, &sees(Vec2::ZERO, Vec2::ZERO), 0.5);
    let reach = |i: usize| posts[i].unwrap().pos.length();
    assert!(reach(0) < reach(1) && reach(1) < reach(2), "{:?}", [reach(0), reach(1), reach(2)]);
    for (i, e) in enemies.iter().enumerate() {
        let band = enemy_card(e.role).unwrap().band;
        assert!(reach(i) > band[0] - 45.0 && reach(i) < band[1] + 45.0, "{} at {}", e.behavior, reach(i));
    }
}

#[test]
fn squads_hold_different_sides_and_leave_a_way_out() {
    let keys = ["chaser", "ranged", "charger", "spitter"].repeat(4);
    let mut enemies = crew(&keys, Vec2::new(600.0, -200.0));
    let mut state = SquadState::new(Vec2::ZERO);
    let seen = sees(Vec2::ZERO, Vec2::new(150.0, 0.0));
    plan(&mut enemies, &mut state, &seen, 6.0);
    let mut sides: Vec<f32> = state.squads.iter().flatten().map(|s| s.bearing).collect();
    sides.sort_by(f32::total_cmp);
    assert_eq!(sides.len(), 3);
    let mut gaps: Vec<f32> = sides.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.push(sides[0] + std::f32::consts::TAU - sides[2]);
    assert!(gaps.iter().all(|g| g.to_degrees() > 70.0), "squads share a side: {gaps:?}");
    assert!(sides.iter().any(|a| a.abs() < 0.5), "one squad must cut off the way ahead: {sides:?}");
}

#[test]
fn only_some_squads_press_at_once() {
    let keys = ["chaser", "ranged", "charger", "spitter", "tank"].repeat(4);
    let mut enemies = crew(&keys, Vec2::new(500.0, 0.0));
    let mut state = SquadState::new(Vec2::ZERO);
    let skill = ai_skill("hard", 20);
    let (mut most, mut pressed) = (0, [false; MAX_SQUADS]);
    for frame in 0..(30.0 / DT) as usize {
        // The player keeps moving about, so nobody is squeezed for camping.
        let t = frame as f32 * DT;
        let player = Vec2::new((t * 0.8).cos(), (t * 0.8).sin()) * 260.0;
        let seen = sees(player, Vec2::new(0.0, 160.0));
        plan_posts(&mut enemies, &mut state, &seen, &skill, 20, ROOM, "circle", t, DT);
        let active = state.squads.iter().flatten().filter(|s| s.phase == Phase::Press).count();
        most = most.max(active);
        for (s, squad) in state.squads.iter().enumerate() {
            pressed[s] |= squad.as_ref().is_some_and(|q| q.phase == Phase::Press);
        }
    }
    assert_eq!(most, 2);
    assert!(pressed.iter().all(|p| *p), "every squad gets a turn: {pressed:?}");
}

#[test]
fn standing_still_tightens_the_ring() {
    let keys = ["ranged", "ranged", "spitter", "spitter"];
    let average = |seconds: f32| {
        let mut enemies = crew(&keys, Vec2::new(400.0, 0.0));
        let mut state = SquadState::new(Vec2::ZERO);
        let posts = plan(&mut enemies, &mut state, &sees(Vec2::ZERO, Vec2::ZERO), seconds);
        posts.iter().flatten().map(|p| p.pos.length()).sum::<f32>() / 4.0
    };
    assert!(average(7.0) < average(0.5) - 25.0, "{} then {}", average(0.5), average(7.0));
}

#[test]
fn travel_goes_around_the_player_not_through() {
    let post = Post { anchor: Vec2::ZERO, pos: Vec2::new(-240.0, 0.0), diving: false };
    let (mut pos, mut side) = (Vec2::new(300.0, 10.0), 0.0);
    let (mut nearest, mut last_side) = (f32::INFINITY, 0.0);
    for _ in 0..(14.0 / DT) as usize {
        pos += travel_velocity(pos, &post, 100.0, &mut side) * DT;
        nearest = nearest.min(pos.length());
        if side != 0.0 && last_side != 0.0 && (pos - post.pos).length() > 40.0 {
            assert_eq!(side, last_side, "changed its mind half-way");
        }
        last_side = side;
    }
    assert!(nearest > 200.0, "cut through at {nearest}");
    assert!((pos - post.pos).length() < 25.0, "ended at {pos:?}");
}

/// Runs a real wave and watches how enemies travel between attacks.
fn watch(map: &str, wave: i32) -> (f32, f32) {
    let mut state = SimState::new(RunSetup {
        seed: 77,
        map_type: map.to_string(),
        view_w: 1280,
        view_h: 720,
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = wave;
    let (mut straight, mut travel, mut sharpest) = (0.0, 0.0, 0.0_f32);
    let mut last: std::collections::BTreeMap<u64, Vec2> = Default::default();
    for frame in 0..(14.0 / DT) as usize {
        state.player.hp = state.player.max_hp;
        let t = frame as f32 * 0.01;
        let input = SimInput { move_dir: Vec2::new(t.cos(), t.sin()), ..SimInput::default() };
        step(&mut state, &input, DT);
        for e in &state.enemies {
            assert!(e.pos.x.is_finite() && arena_inside(e.pos, state.room_radius + 2.0, map), "{map} {}", e.behavior);
            let to = state.player.pos - e.pos;
            let v = e.vel.length();
            let travelling = v > 8.0 && v < e.speed * 1.45 && e.ai.squad.is_some();
            if travelling && to.length() > 170.0 {
                travel += 1.0;
                straight += f32::from(e.vel.dot(to) / (v * to.length()) > 0.92);
                if let Some(old) = last.get(&e.id) {
                    sharpest = sharpest.max((e.vel - *old).length() / DT);
                }
            }
            last.insert(e.id, e.vel);
        }
    }
    (straight / travel, sharpest)
}

#[test]
fn enemies_curve_in_smoothly_on_every_arena() {
    for map in ["circle", "donut", "cross", "diamond"] {
        let (straight, _) = watch(map, 14);
        assert!(straight < 0.50, "{map}: {:.0}% of travel was straight at the player", straight * 100.0);
    }
}

/// Two Mender Flyers used to hide behind each other and heal for ever.
#[test]
fn the_last_enemies_come_to_you() {
    use plouto_rs::sim::enemy::Enemy;
    use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
    let mut state = SimState::new(RunSetup { seed: 4, map_type: "circle".into(), ..RunSetup::default() });
    state.wave = 12;
    state.wave_active = true;
    for i in 0..2 {
        let mut e = Enemy::new(9_000 + i, Vec2::new(500.0, 60.0 * i as f32), 5_000, 190.0, "flyer");
        e.is_elite = true;
        e.elite_affix = "mender".into();
        state.enemies.push(e);
    }
    state.enemies[0].hp = 3_000;
    let health = |s: &SimState| s.enemies.iter().map(|e| e.hp).sum::<i32>();
    let mut hits = 0;
    for _ in 0..60 * 45 {
        state.player.hp = state.player.max_hp;
        let hp = state.player.hp;
        let before = health(&state);
        plouto_rs::sim::step::step(&mut state, &SimInput::default(), 1.0 / 60.0);
        hits += (state.player.hp < hp) as i32;
        assert!(health(&state) <= before, "nobody left to mend");
    }
    assert!(hits > 0, "they must attack");
    assert_eq!(state.enemies.len(), 2);
    assert!(state.enemies.iter().all(|e| e.ai.hurry > 0.5));
}
