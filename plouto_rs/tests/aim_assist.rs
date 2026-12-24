//! On touch, the game aims while the aiming thumb is on Boost, Dash or Ultra.
use plouto_rs::input::aim_assist::{Aim, AimAssist, Buttons};
use plouto_rs::input::touch::TouchSample;
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;
const RIGHT: Vec2 = Vec2 { x: 1.0, y: 0.0 };
const BOOST: Buttons = Buttons { boost: true, dash: false, ultra: false };
const DASH: Buttons = Buttons { boost: false, dash: true, ultra: false };
const ULTRA: Buttons = Buttons { boost: false, dash: false, ultra: true };

fn arena(foes: &[(&str, f32, f32)]) -> SimState {
    let mut s = SimState::new(RunSetup::default());
    s.player.pos = Vec2::ZERO;
    s.wave_active = true;
    s.enemies.clear();
    for &(kind, x, y) in foes {
        let id = s.alloc_id();
        s.enemies.push(Enemy::new(id, Vec2::new(x, y), 500, 50.0, kind));
    }
    s
}

/// Holds `buttons` for `steps` with the aim stick free and returns the last aim.
fn hold(assist: &mut AimAssist, s: &SimState, buttons: Buttons, steps: usize) -> Option<Aim> {
    let mut facing = RIGHT;
    let mut last = None;
    for _ in 0..steps {
        last = assist.update(s, &TouchSample::default(), buttons, facing, DT);
        facing = last.map_or(facing, |a| a.dir);
    }
    last
}

fn towards(aim: Option<Aim>, x: f32, y: f32) -> bool {
    aim.is_some_and(|a| a.dir.dot(Vec2::new(x, y).normalized()) > 0.999)
}

#[test]
fn boost_and_dash_swing_the_aim_to_the_nearest_enemy() {
    let s = arena(&[("tank", -200.0, 100.0), ("tank", 500.0, 0.0)]);
    for buttons in [BOOST, DASH] {
        let mut assist = AimAssist::default();
        assert!(!towards(hold(&mut assist, &s, buttons, 1), -200.0, 100.0), "it turns, it does not snap");
        assert!(towards(hold(&mut assist, &s, buttons, 15), -200.0, 100.0), "{buttons:?}");
        assert_eq!(assist.target(), Some(s.enemies[0].id));
    }
}

#[test]
fn the_player_keeps_the_aim_without_a_button_and_whenever_the_stick_is_touched() {
    let s = arena(&[("tank", -200.0, 100.0)]);
    let mut assist = AimAssist::default();
    assert_eq!(hold(&mut assist, &s, Buttons::default(), 5), None);
    assert!(hold(&mut assist, &s, BOOST, 5).is_some());
    let stick = TouchSample { aim_dir: Some(RIGHT), ..TouchSample::default() };
    assert_eq!(assist.update(&s, &stick, BOOST, RIGHT, DT), None);
    assert_eq!(assist.target(), None);
}

#[test]
fn the_aim_stays_on_briefly_after_the_button() {
    let s = arena(&[("tank", -200.0, 100.0)]);
    let mut assist = AimAssist::default();
    hold(&mut assist, &s, BOOST, 10);
    assert!(hold(&mut assist, &s, Buttons::default(), 15).is_some(), "the thumb is still on its way back");
    assert_eq!(hold(&mut assist, &s, Buttons::default(), 15), None);
}

#[test]
fn it_does_not_flicker_between_two_enemies_or_chase_what_cannot_be_hit() {
    let mut s = arena(&[("tank", 200.0, 0.0), ("tank", 0.0, 210.0)]);
    let mut assist = AimAssist::default();
    hold(&mut assist, &s, BOOST, 5);
    let first = assist.target();
    s.enemies[0].pos.x = 230.0;
    hold(&mut assist, &s, BOOST, 5);
    assert_eq!(assist.target(), first, "a little closer is no reason to switch");
    s.enemies[1].pos.y = 90.0;
    hold(&mut assist, &s, BOOST, 5);
    assert_eq!(assist.target(), Some(s.enemies[1].id), "much closer is");

    let mut s = arena(&[("burrower", 100.0, 0.0), ("tank", 0.0, 300.0)]);
    s.enemies[0].ai.sub_state = EnemySubState::BurrowUnder;
    let mut assist = AimAssist::default();
    hold(&mut assist, &s, BOOST, 5);
    assert_eq!(assist.target(), Some(s.enemies[1].id));

    assert_eq!(hold(&mut AimAssist::default(), &arena(&[]), BOOST, 5), None, "nothing to shoot");
}

#[test]
fn ultra_takes_the_line_with_the_most_on_it_at_once() {
    // One close enemy behind, four in a row to the upper left.
    let row = [("tank", 90.0, -90.0), ("tank", -150.0, 150.0), ("tank", -220.0, 220.0), ("tank", -300.0, 300.0)];
    let aim = hold(&mut AimAssist::default(), &arena(&row), ULTRA, 1);
    assert!(towards(aim, -1.0, 1.0), "{aim:?}");
    // A boss outweighs the row.
    let mut with_boss = row.to_vec();
    with_boss.push(("boss_brute", 0.0, -400.0));
    let aim = hold(&mut AimAssist::default(), &arena(&with_boss), ULTRA, 1);
    assert!(towards(aim, 0.0, -1.0), "{aim:?}");
}

#[test]
fn a_tapped_or_released_ultra_really_hits() {
    // Three charges make Ultra wait for the release, one step after the finger has left.
    for charges in [1, 3] {
        let mut s = arena(&[("tank", -260.0, 180.0)]);
        s.player.ultra_charges = charges;
        s.auto_shoot = false;
        let before = s.enemies[0].hp;
        let mut assist = AimAssist::default();
        for frame in 0..12 {
            let held = frame < 4;
            let buttons = Buttons { ultra: held, ..Buttons::default() };
            let aim = assist.update(&s, &TouchSample::default(), buttons, RIGHT, DT);
            let input = SimInput {
                aim_world: aim.map_or(s.player.pos + RIGHT * 260.0, |a| a.point),
                ultra_pressed: frame == 0,
                ultra_held: held,
                ..SimInput::default()
            };
            step(&mut s, &input, DT);
        }
        let left = s.enemies.first().map_or(0, |e| e.hp);
        assert!(left < before, "{charges} charges: {left} of {before}");
    }
}
