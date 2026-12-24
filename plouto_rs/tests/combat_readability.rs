use plouto_rs::render::particles::{callout_y, ParticleKind, ParticleSystem};
use plouto_rs::render::readability::{crowding, player_marker, PLAYER_MARK};
use plouto_rs::render::sdf::SdfBatch;
use plouto_rs::sim::config::enemy_color;
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::state::{RunSetup, SimEvent, SimState};
use plouto_rs::ui::hud::{seconds_left, HudState, SHIELD_DOWN_SECONDS};

const ENEMIES: [&str; 24] = [
    "bomber", "chaser", "ranged", "charger", "swarm", "tank", "spitter", "flyer", "engineer",
    "sniper", "sentinel", "splitter", "tether", "burrower", "harvester", "conductor",
    "boss_thunder", "boss_laser", "boss_trapmaster", "boss_swarmqueen", "boss_brute",
    "boss_abyss_gaze", "boss_womb_core", "boss_eclipse_archon",
];

#[test]
fn no_enemy_wears_the_player_marker_colour() {
    for colorblind in [false, true] {
        for kind in ENEMIES {
            assert_ne!(enemy_color(kind, colorblind), PLAYER_MARK, "{kind}");
        }
    }
}

#[test]
fn the_marker_is_quiet_alone_and_stronger_in_a_crowd() {
    let mut sim = SimState::new(RunSetup::default());
    let at = sim.player.pos;
    assert_eq!(crowding(&sim, at), 0.0);
    for i in 0..4 {
        let id = sim.alloc_id();
        sim.enemies.push(Enemy::new(id, at + Vec2::new(40.0, i as f32 * 10.0), 10, 20.0, "chaser"));
        let level = crowding(&sim, at);
        assert_eq!(level > 0.0, i >= 2, "{i}: {level}");
    }
    assert_eq!(crowding(&sim, at), 1.0);

    let strongest = |level: f32| {
        let mut batch = SdfBatch::default();
        player_marker(&mut batch, [100.0, 100.0], level);
        assert!(!batch.instances.is_empty());
        batch.instances.len()
    };
    // The pointer above the ship only shows in a crowd.
    assert!(strongest(1.0) > strongest(0.0));
}

#[test]
fn a_running_timer_never_reads_zero() {
    assert_eq!(seconds_left(0.3), 1);
    assert_eq!(seconds_left(0.0), 1);
    assert_eq!(seconds_left(6.2), 7);
}

#[test]
fn a_broken_shield_raises_a_cue_that_times_out() {
    let mut sim = SimState::new(RunSetup::default());
    let mut hud = HudState::new();
    sim.player.shield = 20;
    hud.update(&sim, 0.016);
    assert_eq!(hud.shield_down, 0.0);
    sim.player.shield = 0;
    hud.update(&sim, 0.016);
    assert_eq!(hud.shield_down, SHIELD_DOWN_SECONDS);
    for _ in 0..200 {
        hud.update(&sim, 0.016);
    }
    assert_eq!(hud.shield_down, 0.0);
    // A new shield clears the cue at once.
    sim.player.shield = 10;
    hud.update(&sim, 0.016);
    sim.player.shield = 0;
    hud.update(&sim, 0.016);
    sim.player.shield = 30;
    hud.update(&sim, 0.016);
    assert_eq!(hud.shield_down, 0.0);
}

#[test]
fn callouts_stay_off_the_ship_and_under_the_banner() {
    let ship = Some([640.0, 360.0]);
    assert!(callout_y([640.0, 370.0], 0.0, ship, None) < 360.0 - 36.0);
    assert_eq!(callout_y([900.0, 370.0], 0.0, ship, None), 370.0);
    assert_eq!(callout_y([640.0, 600.0], 0.0, ship, Some(480.0)), 480.0);
}

#[test]
fn a_pile_of_kills_does_not_stack_a_pile_of_flashes() {
    let mut one = ParticleSystem::new();
    let mut many = ParticleSystem::new();
    let kill = || SimEvent::KillBurst { pos: Vec2::ZERO, color: [255, 80, 80], big: true };
    one.handle_sim_events(&[kill()], false);
    many.handle_sim_events(&(0..20).map(|_| kill()).collect::<Vec<_>>(), false);
    let count = |p: &ParticleSystem, kind| p.particles.iter().filter(|q| q.kind == kind).count();
    // A single kill keeps everything it had.
    assert_eq!(count(&one, ParticleKind::Star), 1);
    assert_eq!(count(&one, ParticleKind::Ring), 1);
    assert!(count(&many, ParticleKind::Star) <= 4);
    assert!(count(&many, ParticleKind::Ring) <= 5);
}

#[test]
fn a_new_run_does_not_report_the_old_shield() {
    let mut sim = SimState::new(RunSetup::default());
    let mut hud = HudState::new();
    sim.player.shield = 30;
    hud.update(&sim, 0.016);
    hud.reset();
    sim.player.shield = 0;
    hud.update(&sim, 0.016);
    assert_eq!(hud.shield_down, 0.0);
}
