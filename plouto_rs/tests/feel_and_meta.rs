//! Perfect Dodge, boss break gauge, permanent upgrades and draft rerolls.
use plouto_rs::save::progress::{load_progress, save_progress, ProgressData};
use plouto_rs::sim::dodge::FOCUS_ENEMY_SCALE;
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::meta::{stardust_for_run, MetaUpgrades, META_COUNT, META_UPGRADES};
use plouto_rs::sim::mutations::roll_mutation_offer;
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::{replay_and_verify, Recorder, RunChangeKind};
use plouto_rs::sim::stagger::{add_break_damage, tick_break_gauge, BREAK_SECONDS};
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::{reroll_mutation_offer, step};

const DT: f32 = 1.0 / 60.0;

fn dash_right() -> SimInput {
    SimInput {
        move_dir: Vec2::new(1.0, 0.0),
        aim_world: Vec2::new(500.0, 0.0),
        dash_pressed: true,
        ..SimInput::default()
    }
}

fn quiet_state() -> SimState {
    let mut state = SimState::new(RunSetup {
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave_active = true;
    state
        .enemies
        .push(Enemy::new(900, Vec2::new(-420.0, 300.0), 5000, 0.0, "tank"));
    state
}

fn dodged(state: &mut SimState) -> usize {
    let mut count = 0;
    for i in 0..14 {
        let input = if i == 0 { dash_right() } else { SimInput::default() };
        count += step(state, &input, DT)
            .iter()
            .filter(|e| matches!(e, SimEvent::PerfectDodge { .. }))
            .count();
    }
    count
}

#[test]
fn dashing_through_a_shot_rewards_once_and_slows_enemies() {
    let mut state = quiet_state();
    for x in [40.0, 60.0, 80.0] {
        state.projectiles.push(Projectile::new(
            Vec2::new(x, 0.0),
            Vec2::new(-20.0, 0.0),
            10,
            3.0,
            "enemy",
            "bolt",
        ));
    }
    let hp = state.player.hp;
    assert_eq!(dodged(&mut state), 1);
    assert_eq!(state.focus.perfect_dodges, 1);
    assert_eq!(state.player.dash_charges, state.player.dash_max_charges);
    assert_eq!(state.player.hp, hp);
    let before = (state.time, state.enemy_time);
    step(&mut state, &SimInput::default(), DT);
    let ratio = (state.enemy_time - before.1) / (state.time - before.0);
    assert!((ratio - FOCUS_ENEMY_SCALE).abs() < 0.02, "ratio {ratio}");
}

#[test]
fn an_ordinary_dash_or_the_players_own_shot_gives_nothing() {
    let mut state = quiet_state();
    state.projectiles.push(Projectile::new(
        Vec2::new(50.0, 0.0),
        Vec2::ZERO,
        10,
        3.0,
        "player",
        "bolt",
    ));
    assert_eq!(dodged(&mut state), 0);
    assert!(!state.focus.is_active(state.time));
}

#[test]
fn break_gauge_fills_breaks_grows_and_drains() {
    let mut boss = Enemy::new(1, Vec2::ZERO, 1000, 80.0, "boss_brute");
    boss.ai.boss_max_hp = 1000;
    assert!(!add_break_damage(&mut boss, 199, false, 0.0));
    assert!(add_break_damage(&mut boss, 2, false, 0.0));
    assert!(boss.ai.break_gauge.is_broken(BREAK_SECONDS - 0.1));
    assert!(!add_break_damage(&mut boss, 900, false, 1.0));
    assert!(!add_break_damage(&mut boss, 210, false, 5.0));
    let fill = boss.ai.break_gauge.fill;
    assert!(fill > 0.7 && fill < 1.0);
    for _ in 0..600 {
        tick_break_gauge(&mut boss, DT);
    }
    assert!(boss.ai.break_gauge.fill < fill - 0.5);
    let mut mob = Enemy::new(2, Vec2::ZERO, 1000, 80.0, "tank");
    assert!(!add_break_damage(&mut mob, 900, false, 0.0));
}

#[test]
fn upgrades_cost_stardust_cap_out_and_survive_a_save() {
    let mut dust = 50;
    let mut meta = MetaUpgrades::default();
    assert!(meta.try_buy(0, &mut dust));
    assert_eq!((meta.level(0), dust), (1, 0));
    assert!(!meta.try_buy(0, &mut dust));
    dust = 1_000_000;
    for i in 0..META_COUNT {
        while meta.try_buy(i, &mut dust) {}
        assert_eq!(meta.level(i), META_UPGRADES[i].max_level);
        assert!(meta.next_cost(i).is_none());
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.json");
    let data = ProgressData {
        stardust: 77,
        meta,
        ..ProgressData::default()
    };
    assert!(save_progress(&path, &data));
    let loaded = load_progress(&path);
    assert_eq!((loaded.stardust, loaded.meta), (77, meta));
    assert_eq!(stardust_for_run(1, 0, 0), 0);
    assert!(stardust_for_run(12, 150, 2) > stardust_for_run(6, 60, 1));
}

#[test]
fn upgrades_apply_to_normal_runs_but_not_to_the_daily() {
    let meta = MetaUpgrades([5, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0]);
    let base = SimState::new(RunSetup::default());
    let run = SimState::new(RunSetup {
        meta,
        ..RunSetup::default()
    });
    assert_eq!(run.player.max_hp, base.player.max_hp + 15);
    assert_eq!(run.player.hp, run.player.max_hp);
    assert!(run.player_power() > base.player_power());
    assert_eq!(run.rerolls_left, 4);
    let daily = SimState::new(RunSetup {
        meta,
        daily_date: Some("2026-12-22".into()),
        ..RunSetup::default()
    });
    assert_eq!(daily.player.max_hp, base.player.max_hp);
    assert_eq!(daily.rerolls_left, base.rerolls_left);
}

#[test]
fn a_recorded_run_with_upgrades_and_a_reroll_replays_exactly() {
    let mut state = SimState::new(RunSetup {
        seed: 5,
        meta: MetaUpgrades([2, 1, 1, 0, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0]),
        ..RunSetup::default()
    });
    let mut rec = Recorder::from_state(&state, 980, 620);
    let mut rerolled = false;
    for frame in 0..5400 {
        if state.pending_mutation_offer.is_some() {
            if !rerolled {
                let left = state.rerolls_left;
                assert!(reroll_mutation_offer(&mut state));
                assert_eq!(state.rerolls_left, left - 1);
                rec.push_change(RunChangeKind::MutationRerolled, &state);
                rerolled = true;
            }
            let key = state.pending_mutation_offer.as_ref().unwrap().options[0].key;
            plouto_rs::sim::step::apply_mutation_choice(&mut state, key);
            rec.push_change(RunChangeKind::MutationPicked(key.to_string()), &state);
        }
        let t = frame as f32 * 0.02;
        let aim = state
            .enemies
            .first()
            .map_or(Vec2::new(200.0, 0.0), |e| e.pos);
        let input = SimInput {
            move_dir: Vec2::new(t.cos(), t.sin()),
            aim_world: aim,
            fire_held: true,
            dash_pressed: frame % 90 == 0,
            ..SimInput::default()
        };
        step(&mut state, &input, DT);
        rec.push_frame_with_state(&input, &state);
        if state.game_over || state.pending_boss_reward.is_some() {
            break;
        }
    }
    assert!(rerolled, "the bot should reach a draft");
    let recording = rec.finalize(&state);
    let result = replay_and_verify(&recording);
    assert!(result.matches, "{:?}", result.first_mismatch_frame);
}

#[test]
fn rerolls_need_an_open_draft_and_a_charge() {
    let mut state = SimState::new(RunSetup::default());
    assert!(!reroll_mutation_offer(&mut state));
    state.pending_mutation_offer = roll_mutation_offer(&state.mutations, &state.families.all_points(), 2, &mut state.rng);
    assert!(reroll_mutation_offer(&mut state));
    assert!(!reroll_mutation_offer(&mut state));
}

fn caged(player: Vec2) -> SimState {
    let mut state = quiet_state();
    state.player.pos = player;
    state.arena_cages.push(plouto_rs::sim::hazards::ArenaCage {
        owner_id: 900,
        source: "boss_abyss_gaze".into(),
        center: Vec2::ZERO,
        start_radius: 300.0,
        target_radius: 220.0,
        current_radius: 300.0,
        warn_total: 0.3,
        warn_left: 0.3,
        ttl: 5.0,
        escaped: false,
    });
    state
}

#[test]
fn a_closing_cage_never_drags_in_a_player_outside() {
    let mut state = caged(Vec2::new(262.0, 0.0));
    let hp = state.player.hp;
    for _ in 0..60 {
        step(&mut state, &SimInput::default(), DT);
    }
    assert!((state.player.pos - Vec2::new(262.0, 0.0)).length() < 1.0);
    assert!(state.arena_cages[0].escaped);
    assert_eq!(state.player.hp, hp);
}

#[test]
fn walking_stops_at_the_cage_wall_unhurt_and_a_dash_breaks_out() {
    let mut state = caged(Vec2::new(150.0, 0.0));
    let walk = SimInput {
        move_dir: Vec2::new(1.0, 0.0),
        ..SimInput::default()
    };
    let hp = state.player.hp;
    for _ in 0..90 {
        step(&mut state, &walk, DT);
    }
    assert!(state.player.pos.length() <= 220.0);
    assert_eq!(state.player.hp, hp);
    step(&mut state, &dash_right(), DT);
    for _ in 0..12 {
        step(&mut state, &walk, DT);
    }
    assert!(state.player.pos.length() > 235.0, "{:?}", state.player.pos);
    assert!(state.arena_cages[0].escaped);
}

#[test]
fn a_ground_shockwave_hits_once_and_can_be_dashed_through() {
    let ring = || {
        plouto_rs::sim::hazards::ShockRing::new(900, "boss_brute", Vec2::new(-120.0, 0.0), 420.0, 12)
    };
    let mut still = quiet_state();
    still.shock_rings.push(ring());
    let hp = still.player.hp;
    for _ in 0..120 {
        step(&mut still, &SimInput::default(), DT);
    }
    assert!(still.player.hp < hp && still.player.hp >= hp - 14);

    let mut dasher = quiet_state();
    dasher.shock_rings.push(ring());
    let mut dodged = false;
    for _ in 0..120 {
        let front = dasher.shock_rings.first().map_or(0.0, |r| r.radius);
        let input = if (96.0..=102.0).contains(&front) {
            SimInput {
                move_dir: Vec2::new(-1.0, 0.0),
                dash_pressed: true,
                ..SimInput::default()
            }
        } else {
            SimInput::default()
        };
        dodged |= step(&mut dasher, &input, DT)
            .iter()
            .any(|e| matches!(e, SimEvent::PerfectDodge { .. }));
    }
    assert_eq!(dasher.player.hp, hp);
    assert!(dodged);
}

#[test]
fn every_permanent_reward_and_hangar_level_changes_something() {
    use plouto_rs::sim::rpg::PERM_REWARD_POOL;
    use plouto_rs::sim::step::apply_boss_perm_reward;
    let stats = |s: &SimState| {
        format!("{:?}{}{:?}", s.player, s.dash_cd_mult, s.meta.rerolls())
    };
    for reward in PERM_REWARD_POOL.iter().filter(|r| r.key.starts_with("perm_")) {
        let mut state = SimState::new(RunSetup::default());
        let before = stats(&state);
        apply_boss_perm_reward(&mut state, reward.key);
        assert_ne!(before, stats(&state), "{} does nothing", reward.key);
    }
    for (i, def) in META_UPGRADES.iter().enumerate() {
        for level in 0..def.max_level {
            let mut meta = MetaUpgrades::default();
            let run = |lv: u8, meta: &mut MetaUpgrades| {
                meta.0[i] = lv;
                let s = SimState::new(RunSetup {
                    meta: *meta,
                    ..RunSetup::default()
                });
                let hangar = (
                    meta.xp_mult(),
                    meta.ultra_charge_mult(),
                    meta.luck_mult(),
                    meta.revives(),
                    meta.starting_common_item(),
                    meta.broker(),
                    meta.shop_rerolls(),
                    meta.charts(),
                );
                format!("{}{}{hangar:?}", stats(&s), s.player_power())
            };
            let low = run(level, &mut meta);
            let high = run(level + 1, &mut meta);
            assert_ne!(low, high, "{} level {} does nothing", def.key, level + 1);
        }
    }
}

#[test]
fn chain_lightning_killing_a_boss_mid_hit_does_not_lose_the_active_shot() {
    let mut state = quiet_state();
    (0..3).for_each(|_| {
        state.mutations.add_stack("chain_arc");
    });
    state.enemies.clear();
    let mut boss = Enemy::new(700, Vec2::new(150.0, 40.0), 1, 0.0, "boss_brute");
    boss.ai.boss_initialized = true;
    boss.ai.boss_max_hp = 1000;
    state.enemies.push(boss);
    state
        .enemies
        .push(Enemy::new(701, Vec2::new(100.0, 0.0), 400, 0.0, "tank"));
    // The boss's own shots sit ahead of the player's shot in the list and vanish with it.
    for i in 0..12 {
        state.projectiles.push(
            Projectile::new(
                Vec2::new(-300.0, i as f32 * 20.0),
                Vec2::ZERO,
                5,
                9.0,
                "enemy",
                "plasma",
            )
            .with_source("boss_brute"),
        );
    }
    let mut shot = Projectile::new(
        Vec2::new(92.0, 0.0),
        Vec2::new(300.0, 0.0),
        10,
        2.0,
        "player",
        "bolt",
    );
    shot.is_crit = true;
    shot.pierce_left = 3;
    state.projectiles.push(shot);
    for _ in 0..4 {
        step(&mut state, &SimInput::default(), DT);
    }
    assert!(state.enemies.iter().all(|e| e.id != 700), "the arc should kill the boss");
    assert!(state.projectiles.iter().all(|p| p.owner != "__active_player__"));
    assert!(state.projectiles.iter().any(|p| p.owner == "player"));
}
