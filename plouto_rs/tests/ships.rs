//! Ships, variants, mastery, hangar upgrades and the move from the old pod + skin files.
use std::time::Duration;

use plouto_rs::save::progress::{
    end_run, load_progress, loadout, mastery_level, save_progress, ship_is_unlocked,
    variant_is_unlocked, ProgressData, RunContext,
};
use plouto_rs::save::run_save::{decode, encode, Restore};
use plouto_rs::sim::achievements::RunStats;
use plouto_rs::sim::config::{SCREEN_H, SCREEN_W};
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::meta::{MetaUpgrades, META_COUNT, META_UPGRADES};
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::{replay_and_verify, state_hash, Recorder};
use plouto_rs::sim::ships::{self, SHIPS};
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;
use plouto_rs::ui::hangar::{HangarAction, HangarScreen};

const DT: f32 = 1.0 / 60.0;

fn setup(ship: &str, variant: &str) -> RunSetup {
    RunSetup {
        ship_id: ship.into(),
        variant_id: variant.into(),
        auto_shoot: false,
        ..RunSetup::default()
    }
}

/// A ship in an open arena with one far, very tough enemy so the wave never clears.
fn arena(ship: &str, variant: &str) -> SimState {
    let mut s = SimState::new(setup(ship, variant));
    s.wave_active = true;
    s.player.pos = Vec2::ZERO;
    enemy(&mut s, Vec2::new(0.0, 330.0), 1_000_000);
    s
}

fn enemy(s: &mut SimState, pos: Vec2, hp: i32) -> u64 {
    let id = s.alloc_id();
    let mut e = Enemy::new(id, pos, hp, 0.0, "chaser");
    e.hp = hp;
    e.max_hp = hp;
    s.enemies.push(e);
    id
}

fn run(s: &mut SimState, input: &SimInput, frames: usize) {
    for _ in 0..frames {
        s.pending_mutation_offer = None;
        s.pending_level_ups = 0;
        step(s, input, DT);
    }
}

fn shoot(s: &mut SimState, from: Vec2, pierce: i32) {
    let mut p = Projectile::new(from, Vec2::new(600.0, 0.0), 1_000, 1.0, "player", "bolt");
    p.pierce_left = pierce;
    s.projectiles.push(p);
}

/// Destroys `n` weak enemies one at a time, away from the ship.
fn kill(s: &mut SimState, n: usize) {
    for _ in 0..n {
        let id = enemy(s, Vec2::new(0.0, -200.0), 1);
        shoot(s, Vec2::new(-15.0, -200.0), 0);
        run(s, &SimInput::default(), 3);
        assert!(!s.enemies.iter().any(|e| e.id == id), "the shot should kill");
        s.powerups.clear();
    }
}

fn hp_of(s: &SimState, id: u64) -> i32 {
    s.enemies.iter().find(|e| e.id == id).map_or(0, |e| e.hp)
}

fn fire_held() -> SimInput {
    SimInput {
        fire_held: true,
        aim_world: Vec2::new(300.0, 0.0),
        ..Default::default()
    }
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.02, "{a} is not {b}");
}

#[test]
fn every_ship_has_four_distinct_variants() {
    assert_eq!(SHIPS.len(), 6);
    for ship in &SHIPS {
        assert_eq!(ship.base().id, ship.id);
        assert_eq!(ship.variants[0].id, ships::STANDARD);
        for (i, v) in ship.variants.iter().enumerate() {
            assert_eq!(ship.variant_index(v.id), i);
            assert!(!v.up.is_empty() && !v.down.is_empty());
        }
    }
}

#[test]
fn standard_variant_is_the_old_pod() {
    let s = SimState::new(setup("vanguard", "standard"));
    assert_eq!((s.player.max_hp, s.player.damage, s.player.shield), (100, 10, 0));
    assert!(s.run_skin.is_default());
}

#[test]
fn vanguard_variants() {
    let base = arena("vanguard", "standard");

    let mut ember = arena("vanguard", "ember");
    close(ember.player.speed / base.player.speed, 0.9);
    kill(&mut ember, 1);
    assert!(!ember.afterburn.segments.is_empty(), "a kill leaves fire");
    let burning = enemy(&mut ember, Vec2::new(0.0, -200.0), 500);
    run(&mut ember, &SimInput::default(), 40);
    assert!(hp_of(&ember, burning) < 500, "the fire burns");

    let mut verdant = arena("vanguard", "verdant");
    close(verdant.player_power() / base.player_power(), 0.9);
    verdant.player.hp = 50;
    kill(&mut verdant, 11);
    assert_eq!(verdant.player.hp, 50 + verdant.level * 3 - 3);
    let before = verdant.player.hp - (verdant.level - 1) * 3;
    kill(&mut verdant, 1);
    assert_eq!(verdant.player.hp - (verdant.level - 1) * 3, before + 4);

    let mut crimson = arena("vanguard", "crimson");
    assert_eq!(crimson.player.max_hp, 85);
    close(crimson.player_power(), base.player_power());
    crimson.player.hp = 1;
    assert!(crimson.player_power() > base.player_power() * 1.3);
}

#[test]
fn interceptor_variants() {
    let base = arena("interceptor", "standard");
    let dash = SimInput {
        dash_pressed: true,
        move_dir: Vec2::new(1.0, 0.0),
        ..Default::default()
    };

    let mut ghost = arena("interceptor", "ghost");
    assert_eq!(ghost.player.dash_max_charges, 3);
    let mut plain = base.clone();
    run(&mut plain, &dash, 1);
    run(&mut ghost, &dash, 1);
    assert!(ghost.player.dash_timer < plain.player.dash_timer - 0.03);
    ghost.player.shield = 50;
    run(&mut ghost, &SimInput::default(), 1);
    assert_eq!(ghost.player.shield, 0);

    let mut surge = arena("interceptor", "neon_surge");
    close(surge.player_power() / base.player_power(), 0.9);
    let path = enemy(&mut surge, Vec2::new(90.0, 0.0), 500);
    run(&mut surge, &dash, 1);
    assert!(hp_of(&surge, path) < 500);

    let frost = arena("interceptor", "frost");
    assert_eq!(frost.mutations.stacks_of("cryo_rounds"), 1);
    close(frost.player.fire_rate / base.player.fire_rate, 1.15);
}

#[test]
fn lancer_variants() {
    let base = arena("lancer", "standard");

    let shot_speed = |variant: &str| {
        let mut s = arena("lancer", variant);
        run(&mut s, &fire_held(), 1);
        s.projectiles[0].vel.length()
    };
    close(shot_speed("void") / shot_speed("standard"), 0.7);

    let mut void = arena("lancer", "void");
    enemy(&mut void, Vec2::new(150.0, 0.0), 5_000);
    let near = enemy(&mut void, Vec2::new(150.0, 70.0), 5_000);
    shoot(&mut void, Vec2::new(135.0, 0.0), 2);
    run(&mut void, &SimInput::default(), 2);
    let pulled = void.enemies.iter().find(|e| e.id == near).unwrap().pos.y;
    assert!(pulled < 50.0, "neighbour dragged in, y = {pulled}");

    let mut solar = arena("lancer", "solar");
    close(solar.player_power() / base.player_power(), 1.35);
    solar.player.move_vel = Vec2::new(200.0, 0.0);
    close(solar.player_power() / base.player_power(), 0.9);

    let mut storm = arena("lancer", "storm");
    assert_eq!(storm.current_archetype().base_pierce, 0);
    run(&mut storm, &fire_held(), 1);
    assert_eq!(storm.projectiles[0].pierce_left, 0);
    storm.projectiles.clear();
    let wall = storm.room_radius - 5.0;
    shoot(&mut storm, Vec2::new(wall, 0.0), 0);
    run(&mut storm, &SimInput::default(), 3);
    assert_eq!(storm.projectiles[0].bounces_taken, 1);
}

#[test]
fn bulwark_variants() {
    let base = arena("bulwark", "standard");

    let mut obsidian = arena("bulwark", "obsidian");
    assert!(obsidian.total_weapon_crit_chance(0.3) <= 0.0);
    close(
        obsidian.current_archetype().ram_damage_mult,
        base.current_archetype().ram_damage_mult * 3.0,
    );
    obsidian.player.shield = 0;
    enemy(&mut obsidian, Vec2::new(10.0, 0.0), 100_000);
    let boost = SimInput {
        boost_held: true,
        move_dir: Vec2::new(1.0, 0.0),
        ..Default::default()
    };
    // Ignore the contact damage itself: only the ram's refill is measured.
    obsidian.player.invincibility_timer = 1.0;
    run(&mut obsidian, &boost, 1);
    assert_eq!(obsidian.player.shield, 6);

    let mut frost = arena("bulwark", "frost");
    close(frost.player_power() / base.player_power(), 0.85);
    frost.player.shield = 0;
    run(&mut frost, &SimInput::default(), 60 * 3);
    assert_eq!(frost.player.shield, 0, "not before 4 s");
    run(&mut frost, &SimInput::default(), 60 * 10);
    assert_eq!(frost.player.shield, 40);

    let mut crimson = arena("bulwark", "crimson");
    close(crimson.player.speed / base.player.speed, 0.88);
    let near = enemy(&mut crimson, Vec2::new(100.0, 0.0), 500);
    crimson.mutations = Default::default();
    crimson.time = 1.0;
    crimson.projectiles.push(Projectile::new(
        Vec2::new(0.0, 0.0),
        Vec2::ZERO,
        10,
        1.0,
        "enemy",
        "bullet",
    ));
    run(&mut crimson, &SimInput::default(), 1);
    assert!(hp_of(&crimson, near) < 500, "a hit blasts nearby enemies");
}

#[test]
fn tactician_variants() {
    let base = arena("tactician", "standard");

    let neon = arena("tactician", "neon");
    assert_eq!(neon.mutations.stacks_of("mini_drone"), 2);
    close(neon.player_power() / base.player_power(), 0.85);

    let solar = arena("tactician", "solar");
    assert_eq!(solar.player.ultra_charges, 1);
    close(solar.current_archetype().xp_mult / base.current_archetype().xp_mult, 0.85);
    close(
        solar.current_archetype().ultra_charge_mult / base.current_archetype().ultra_charge_mult,
        1.3,
    );

    let mut storm = arena("tactician", "storm");
    close(storm.player.fire_rate / base.player.fire_rate, 1.1);
    storm.mutations = Default::default();
    kill(&mut storm, 7);
    let target = storm.enemies[0].id;
    let before = hp_of(&storm, target);
    kill(&mut storm, 1);
    assert!(hp_of(&storm, target) < before, "the 8th kill calls lightning");
}

#[test]
fn prospector_variants() {
    let base = arena("prospector", "standard");
    let vanguard = arena("vanguard", "standard");
    close(ships::scrap_mult(&base), 1.3);
    close(ships::luck_mult(&base), 1.35);
    close(ships::luck_mult(&vanguard), 1.0);
    assert!(base.player.damage < vanguard.player.damage);

    let mut solar = arena("prospector", "solar");
    assert_eq!(solar.player.max_hp, 85);
    let id = enemy(&mut solar, Vec2::new(0.0, -200.0), 1);
    solar.enemies.iter_mut().find(|e| e.id == id).unwrap().is_elite = true;
    shoot(&mut solar, Vec2::new(-15.0, -200.0), 0);
    run(&mut solar, &SimInput::default(), 3);
    let kinds: Vec<&str> = solar.powerups.iter().map(|p| p.kind.as_str()).collect();
    assert!(kinds.contains(&"heal") && kinds.contains(&"shield"), "{kinds:?}");

    let drift = |variant: &str| {
        let mut s = arena("prospector", variant);
        s.powerups.push(plouto_rs::sim::powerup::PowerUp::new(
            Vec2::new(150.0, 0.0),
            "heal",
            None,
        ));
        run(&mut s, &SimInput::default(), 10);
        150.0 - s.powerups.first().map_or(0.0, |p| p.pos.x)
    };
    assert!(drift("void") > drift("standard") + 5.0);
    close(arena("prospector", "void").player.speed / base.player.speed, 0.88);

    let mut verdant = arena("prospector", "verdant");
    close(verdant.player.fire_rate / base.player.fire_rate, 1.1);
    verdant.powerups.push(plouto_rs::sim::powerup::PowerUp::new(Vec2::ZERO, "magnet", None));
    run(&mut verdant, &SimInput::default(), 1);
    assert_eq!(verdant.player.shield, 8);
}

fn all_maxed() -> MetaUpgrades {
    let mut m = MetaUpgrades::default();
    let mut dust = 1_000_000;
    (0..META_COUNT).for_each(|i| while m.try_buy(i, &mut dust) {});
    m
}

#[test]
fn a_maxed_account_is_about_a_quarter_stronger_at_wave_one() {
    for ship in &SHIPS {
        let fresh = SimState::new(setup(ship.id, "standard"));
        let maxed = SimState::new(RunSetup {
            meta: all_maxed(),
            mastery: 10,
            ..setup(ship.id, "standard")
        });
        let offence = |s: &SimState| {
            s.player_power() * (1.0 + s.effective_crit_chance() + 0.1) / s.effective_player_fire_rate()
        };
        let hull = |s: &SimState| (s.player.max_hp + s.player.shield) as f32;
        let gain = (offence(&maxed) / offence(&fresh) * hull(&maxed) / hull(&fresh)).sqrt();
        assert!((1.15..=1.33).contains(&gain), "{}: {gain}", ship.id);
        assert!(maxed.run_skin.gold);
    }
}

#[test]
fn daily_ignores_variant_mastery_and_upgrades() {
    let daily = |variant: &str, mastery: u8, meta: MetaUpgrades| {
        let mut s = SimState::new(RunSetup {
            daily_date: Some("2026-12-23".into()),
            mastery,
            meta,
            ..setup("interceptor", variant)
        });
        run(&mut s, &fire_held(), 200);
        state_hash(&s)
    };
    assert_eq!(
        daily("standard", 1, MetaUpgrades::default()),
        daily("ghost", 10, all_maxed())
    );
}

#[test]
fn second_wind_revives_once() {
    let mut s = SimState::new(RunSetup {
        meta: all_maxed(),
        ..setup("vanguard", "standard")
    });
    s.wave_active = true;
    enemy(&mut s, Vec2::new(0.0, 330.0), 1_000_000);
    let hit = |s: &mut SimState| {
        s.player.hp = 1;
        s.player.shield = 0;
        s.player.invincibility_timer = 0.0;
        let at = s.player.pos;
        s.projectiles.push(Projectile::new(at, Vec2::ZERO, 50, 1.0, "enemy", "bullet"));
        // A heavy hit freezes the sim for a few frames.
        run(s, &SimInput::default(), 10);
    };
    hit(&mut s);
    assert_eq!(s.player.hp, s.player.max_hp * 3 / 10);
    assert!(!s.game_over);
    s.projectiles.clear();
    hit(&mut s);
    assert!(s.game_over);
}

fn bot(frame: usize) -> SimInput {
    let a = frame as f32 * 0.02;
    SimInput {
        move_dir: Vec2::new(a.cos(), a.sin()),
        aim_world: Vec2::new((a * 3.0).cos() * 200.0, (a * 3.0).sin() * 200.0),
        fire_held: true,
        dash_pressed: frame % 90 == 0,
        boost_held: frame % 200 < 40,
        ..Default::default()
    }
}

fn keep_alive(state: &mut SimState) {
    state.player.hp = state.player.max_hp.max(400);
}

#[test]
fn every_variant_replays_and_continues_from_a_save() {
    for ship in &SHIPS {
        for v in &ship.variants {
            let mut state = SimState::new(RunSetup {
                seed: 77,
                mastery: 8,
                meta: all_maxed(),
                auto_shoot: true,
                ..setup(ship.id, v.id)
            });
            let mut rec = Recorder::from_state(&state, SCREEN_W, SCREEN_H);
            for frame in 0..600 {
                keep_alive(&mut state);
                let input = bot(frame);
                step(&mut state, &input, DT);
                rec.push_frame(&input);
            }
            let saved = decode(&encode(&rec, &state)).expect("intact save");
            assert_eq!(saved.recording.variant, v.id);
            assert_eq!(saved.recording.mastery, 8);
            let mut restore = Restore::new(saved.recording);
            restore.before_step = Some(keep_alive);
            while !restore.advance(Duration::from_millis(5)) {}
            let (again, _) = restore
                .finish()
                .unwrap_or_else(|| panic!("{} {}: rebuilt state differs", ship.id, v.id));
            assert_eq!(state_hash(&again), state_hash(&state), "{} {}", ship.id, v.id);
        }
        // A plain recording replays too (no hull top-ups between steps).
        let mut state = SimState::new(setup(ship.id, ship.variants[1].id));
        let mut rec = Recorder::from_state(&state, SCREEN_W, SCREEN_H);
        for frame in 0..400 {
            let input = bot(frame);
            step(&mut state, &input, DT);
            rec.push_frame_with_state(&input, &state);
        }
        let result = replay_and_verify(&rec.finalize(&state));
        assert!(result.matches, "{}: {:?}", ship.id, result.error);
    }
}

fn progress_from(json: &str) -> ProgressData {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.json");
    std::fs::write(&path, json).unwrap();
    let first = load_progress(&path);
    // Saving and loading again changes nothing.
    assert!(save_progress(&path, &first));
    let again = load_progress(&path);
    assert_eq!(
        (&again.selected_ship, &again.selected_variant, &again.granted, again.stardust, again.meta),
        (&first.selected_ship, &first.selected_variant, &first.granted, first.stardust, first.meta),
    );
    again
}

#[test]
fn new_player_starts_with_two_ships() {
    let p = ProgressData::default();
    let open: Vec<&str> = SHIPS.iter().filter(|s| ship_is_unlocked(&p, s)).map(|s| s.id).collect();
    assert_eq!(open, ["vanguard", "interceptor"]);
    for ship in &SHIPS {
        assert!((1..4).all(|i| !variant_is_unlocked(&p, ship, i)));
    }
}

#[test]
fn old_files_keep_pod_skins_and_upgrades() {
    let p = progress_from(
        r#"{"version":1,"runs_played":9,"best_wave":12,"stardust":55,
            "selected_archetype":"interceptor","selected_skin":"ghost",
            "unlocked_skins":["classic","ghost","ember"],
            "meta_upgrades":{"hull":2,"reroll":1}}"#,
    );
    assert_eq!((p.selected_ship.as_str(), p.selected_variant.as_str()), ("interceptor", "ghost"));
    assert_eq!((p.stardust, p.meta.level(0), p.meta.level(5)), (55, 2, 1));
    for ship in &SHIPS[..5] {
        assert!(ship_is_unlocked(&p, ship), "{}", ship.id);
    }
    // Every variant that wears an earned skin is open: ghost, ember and (wave 10) frost.
    for (ship, variant) in [("interceptor", "ghost"), ("vanguard", "ember"), ("bulwark", "frost")] {
        let def = ships::ship(ship);
        assert!(variant_is_unlocked(&p, def, def.variant_index(variant)), "{ship} {variant}");
    }
    let lancer = ships::ship("lancer");
    assert!(!variant_is_unlocked(&p, lancer, lancer.variant_index("void")));

    // A skin that belongs to another ship's variant: the pod stays on Standard.
    let p = progress_from(
        r#"{"runs_played":3,"selected_archetype":"vanguard","selected_skin":"void",
            "unlocked_skins":["void"]}"#,
    );
    assert_eq!((p.selected_ship.as_str(), p.selected_variant.as_str()), ("vanguard", "standard"));
    assert!(variant_is_unlocked(&p, lancer, lancer.variant_index("void")));

    // Barely started, and a damaged selection.
    let p = progress_from(r#"{"selected_archetype":"tactician","selected_skin":"nope"}"#);
    assert_eq!(loadout(&p).0.id, "tactician");
    assert!(!ship_is_unlocked(&p, ships::ship("bulwark")));
}

#[test]
fn unlocks_and_mastery_pace_over_runs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.json");
    // A new player getting a little further each run.
    let waves = [4, 6, 7, 8, 9, 11, 11, 13, 14, 15];
    let mut unlocked_at = [0usize; 6];
    let mut level_at = [0usize; 11];
    for i in 0..30 {
        let mut stats = RunStats::new();
        stats.ship = "vanguard".into();
        stats.wave = *waves.get(i).unwrap_or(&16);
        stats.kills = stats.wave * 9;
        stats.boss_kills = (stats.wave - 1) / 5;
        let summary = end_run(&stats, &RunContext::default(), &path);
        for (n, ship) in SHIPS.iter().enumerate() {
            if unlocked_at[n] == 0 && ship_is_unlocked(&summary.progress, ship) {
                unlocked_at[n] = i + 1;
            }
        }
        let level = mastery_level(&summary.progress, "vanguard") as usize;
        for l in 1..=level {
            if level_at[l] == 0 {
                level_at[l] = i + 1;
            }
        }
        let gain = summary.mastery.expect("every run counts");
        assert_eq!(gain.ship, "vanguard");
        assert!(gain.to_xp > gain.from_xp);
    }
    assert!(unlocked_at.iter().all(|&r| r > 0 && r <= 5), "{unlocked_at:?}");
    assert!((2..=4).contains(&level_at[3]), "variant 2: {level_at:?}");
    assert!((6..=10).contains(&level_at[6]), "variant 3: {level_at:?}");
    assert!((13..=20).contains(&level_at[9]), "variant 4: {level_at:?}");
    assert!(level_at[10] > level_at[9]);
}

#[test]
fn respec_refunds_every_stardust() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.json");
    let data = ProgressData { stardust: 5_000, ..ProgressData::default() };
    save_progress(&path, &data);
    let mut screen = HangarScreen::new();
    screen.open(&path);
    screen.set_tab(plouto_rs::ui::hangar::HangarTab::Upgrades);
    for idx in [0, 0, 1, 8, 12] {
        screen.cursor = idx;
        let act = screen.on_nav(None, true, false, false, 1280, 720, Some(&path));
        assert_eq!(act, HangarAction::Bought(META_UPGRADES[idx].key.to_string()));
    }
    let spent = 5_000 - load_progress(&path).stardust;
    assert_eq!(spent, 50 + 150 + 50 + 1000 + 150);
    assert_eq!(screen.respec(Some(&path)), HangarAction::Moved, "asks first");
    assert_eq!(screen.respec(Some(&path)), HangarAction::Bought("respec".into()));
    let after = load_progress(&path);
    assert_eq!((after.stardust, after.meta), (5_000, MetaUpgrades::default()));
}

#[test]
fn locked_ships_and_variants_cannot_be_equipped() {
    let mut screen = HangarScreen::new();
    screen.open_with_progress(ProgressData::default());
    assert_eq!(screen.choose("lancer", 0, None), HangarAction::LockedRefused);
    assert_eq!(screen.choose("vanguard", 1, None), HangarAction::LockedRefused);
    assert_eq!(
        screen.choose("interceptor", 0, None),
        HangarAction::Equipped("interceptor".into(), "standard".into())
    );
}
