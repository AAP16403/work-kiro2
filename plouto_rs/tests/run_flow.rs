//! Contracts spanning fixed-step input, wave settlement, and recorded runs.
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::powerup::PowerUp;
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::{
    load_recording, replay_and_verify, Recorder, RunChangeKind, REPLAY_CHECKPOINT_INTERVAL,
};
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::{apply_boss_perm_reward, apply_boss_temp_reward, step};

const DT: f32 = 1.0 / 60.0;

fn fresh() -> SimState {
    SimState::new(RunSetup {
        auto_shoot: false,
        ..RunSetup::default()
    })
}

#[test]
fn final_boon_wave_pays_out_before_expiry() {
    let mut state = fresh();
    state.player.hp = 50;
    state.wave_active = true;
    apply_boss_temp_reward(&mut state, "temp_field_repairs", 1);
    apply_boss_temp_reward(&mut state, "temp_cold_front", 1);
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.hp, 58);
    assert!(state.active_temp_rewards.is_empty());
    assert!((state.enemy_time - DT * 0.86).abs() < 1e-5);

    state.wave_active = true;
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.hp, 58);
    assert!((state.enemy_time - DT * 1.86).abs() < 1e-5);
}

#[test]
fn salvage_bonuses_extend_the_weapon_timer_and_respect_the_shield_cap() {
    let mut state = fresh();
    state.player.shield = plouto_rs::sim::config::SHIELD_MAX - 1;
    apply_boss_temp_reward(&mut state, "temp_long_fuse", 3);
    apply_boss_perm_reward(&mut state, "relic_salvage_mesh");
    apply_boss_perm_reward(&mut state, "relic_salvage_mesh");
    assert_eq!(state.run_permanent_rewards, ["relic_salvage_mesh"]);
    state.powerups.push(PowerUp::new(
        state.player.pos,
        "weapon",
        Some("heavy".into()),
    ));
    step(&mut state, &SimInput::default(), DT);
    assert!((state.player.weapon_until - state.time - 10.0).abs() < 1e-5);
    assert_eq!(state.player.shield, plouto_rs::sim::config::SHIELD_MAX);

    state.time = state.player.weapon_until;
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.current_weapon.key, "basic");
}

#[test]
fn static_wake_clears_only_nearby_enemy_shots_when_a_dash_ends() {
    let mut state = fresh();
    apply_boss_temp_reward(&mut state, "temp_static_wake", 2);
    state.player.is_dashing = true;
    state.player.dash_timer = DT * 0.5;
    for (x, owner) in [(45.0, "enemy"), (180.0, "enemy"), (45.0, "player")] {
        state.projectiles.push(Projectile::new(
            Vec2::new(x, 0.0),
            Vec2::ZERO,
            1,
            2.0,
            owner,
            "bullet",
        ));
    }
    step(&mut state, &SimInput::default(), DT);
    let hostile: Vec<_> = state
        .projectiles
        .iter()
        .filter(|p| p.owner == "enemy")
        .collect();
    assert_eq!(hostile.len(), 1);
    assert!(hostile[0].pos.x > 100.0);
    assert!(state
        .projectiles
        .iter()
        .any(|p| p.owner == "player" && p.pos.x == 45.0));
}

#[test]
fn wave_milestone_gun_drops_and_expires_back_to_basic() {
    let mut state = fresh();
    state.wave_active = true;
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.wave, 2);
    assert_eq!(state.player.current_weapon.key, "basic");
    assert_eq!(state.player.weapon_until, 0.0);
    let drop = state
        .powerups
        .iter_mut()
        .find(|p| p.kind == "weapon" && p.weapon_key.as_deref() == Some("heavy"))
        .expect("Wave 2 should drop Heavy Cannon");
    drop.pos = state.player.pos;

    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.current_weapon.key, "heavy");
    assert_eq!(state.player.weapon_until, state.time + 8.0);
    state.time = state.player.weapon_until;
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.current_weapon.key, "basic");
    assert_eq!(state.player.weapon_until, 0.0);
}

#[test]
fn brief_inputs_during_hitstop_are_delivered_once_with_original_dash_direction() {
    let mut state = fresh();
    state.hitstop = 2.0 * DT;
    state.player.ultra_charges = 3;
    let press = SimInput {
        move_dir: Vec2::new(0.0, 1.0),
        dash_pressed: true,
        ultra_pressed: true,
        ultra_held: true,
        ..SimInput::default()
    };
    step(&mut state, &press, DT);
    assert_eq!(state.time, 0.0);
    assert_eq!(state.player.ultra_charges, 3);
    for _ in 0..20 {
        step(&mut state, &SimInput::default(), DT);
    }
    assert_eq!(state.run_stats.dashes, 1);
    assert_eq!(state.player.dash_direction, press.move_dir);
    assert_eq!(state.run_stats.ultra_uses, 1);
    assert_eq!(state.player.ultra_charges, 2);
}

#[test]
fn dash_buffer_catches_a_near_recharge_and_expires_before_a_late_one() {
    for (cooldown, expected) in [(DT, 1), (0.08, 1), (0.25, 0)] {
        let mut state = fresh();
        state.player.dash_charges = 0;
        state.player.dash_cooldown = cooldown;
        let input = SimInput {
            dash_pressed: true,
            aim_world: Vec2::new(-50.0, 0.0),
            ..SimInput::default()
        };
        step(&mut state, &input, DT);
        for _ in 0..25 {
            step(&mut state, &SimInput::default(), DT);
        }
        assert_eq!(state.run_stats.dashes, expected);
        if expected == 1 {
            assert_eq!(state.player.dash_direction, Vec2::new(-1.0, 0.0));
        }
    }
}

#[test]
fn analog_motion_is_proportional_and_capped() {
    let distance = |strength| {
        let mut state = fresh();
        let input = SimInput {
            move_dir: Vec2::new(strength, 0.0),
            ..SimInput::default()
        };
        step(&mut state, &input, DT);
        state.player.pos.x
    };
    let full = distance(1.0);
    assert!(full > 0.0);
    assert!((distance(0.5) - full * 0.5).abs() < 1e-5);
    assert_eq!(distance(4.0), full);
}

#[test]
fn lethal_final_hit_precedes_pickups_relic_healing_and_boss_rewards() {
    let mut state = fresh();
    state.wave_active = true;
    state.wave = 5;
    state.player.hp = 1;
    state.player.shield = 0;
    state.run_permanent_rewards.push("relic_soul_rivet".into());
    state
        .powerups
        .push(PowerUp::new(state.player.pos, "heal", None));
    state.projectiles.push(Projectile::new(
        state.player.pos,
        Vec2::ZERO,
        2,
        1.0,
        "enemy",
        "bullet",
    ));
    let events = step(&mut state, &SimInput::default(), DT);
    assert!(state.game_over);
    assert_eq!(state.wave, 5);
    assert_eq!(state.score.score, 0);
    assert_eq!(state.run_stats.waves_cleared, 0);
    assert_eq!(state.run_stats.pickups, 0);
    assert!(state.pending_boss_reward.is_none());
    assert!(!events
        .iter()
        .any(|e| matches!(e, SimEvent::WaveCleared(_) | SimEvent::BossRewardOpened)));
}

#[test]
fn safe_intermission_removes_enemy_fire_but_keeps_player_shots_and_loot() {
    let mut state = fresh();
    state.wave_active = true;
    let pos = Vec2::new(140.0, 0.0);
    state.powerups.push(PowerUp::new(pos, "heal", None));
    for owner in ["enemy", "player"] {
        state
            .projectiles
            .push(Projectile::new(pos, Vec2::ZERO, 12, 1.0, owner, "bullet"));
    }
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.wave, 2);
    assert!(!state.wave_active);
    assert_eq!(state.projectiles.len(), 1);
    assert_eq!(state.projectiles[0].owner, "player");
    assert!(state.powerups.iter().any(|p| p.kind == "heal"));
}

#[test]
fn recorded_daily_run_survives_settings_resizes_autofire_and_partial_reward() {
    let mut setup = RunSetup {
        daily_date: Some("2026-12-18".into()),
        view_w: 1280,
        view_h: 720,
        ..RunSetup::default()
    };
    setup.runtime.reduce_motion = true;
    setup.runtime.shake_scale = 0.25;
    setup.runtime.use_player_art = false;
    let mut state = SimState::new(setup);
    let mut recorder = Recorder::from_state(&state, 1280, 720);
    for i in 0..=REPLAY_CHECKPOINT_INTERVAL {
        if i == 0 || i == REPLAY_CHECKPOINT_INTERVAL {
            state.auto_shoot = !state.auto_shoot;
            recorder.push_change(RunChangeKind::AutoShoot(state.auto_shoot), &state);
            for (width, height) in [(900, 560), (1152, 648)] {
                state.on_view_resized(width, height, state.arena_margin);
                recorder.push_change(RunChangeKind::Resize { width, height }, &state);
            }
        }
        let input = SimInput {
            move_dir: Vec2::new(0.25, -0.5),
            aim_world: Vec2::new(98.0, -25.0),
            ..SimInput::default()
        };
        step(&mut state, &input, DT);
        recorder.push_frame_with_state(&input, &state);
    }
    apply_boss_temp_reward(&mut state, "temp_overdrive", 1);
    recorder.push_reward_with_state("temp_overdrive", 1, "", &state);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.json");
    recorder.save_to_file(&state, &path).unwrap();
    let mut rec = load_recording(&path).unwrap();
    let verified = replay_and_verify(&rec);
    assert!(
        verified.matches,
        "divergence at {:?}",
        verified.first_mismatch_frame
    );
    let original_frame = rec.changes[0].frame;
    rec.changes[0].frame = rec.frames.len() + 1;
    assert!(replay_and_verify(&rec).error.is_some());
    rec.changes[0].frame = original_frame;
    rec.final_hash.clear();
    assert!(!replay_and_verify(&rec).matches);
}

#[test]
fn recap_uses_the_lethal_hit_and_never_claims_an_unsaved_record() {
    use plouto_rs::render::sdf::SdfBatch;
    use plouto_rs::render::text::TextBatch;
    use plouto_rs::save::scores::SubmitOutcome;
    use plouto_rs::ui::screens::{GameOverAction, GameOverScreen};

    let mut state = fresh();
    state.player.hp = 4;
    state.player.shield = 2;
    for amount in [4, 11] {
        state.projectiles.push(Projectile::new(
            state.player.pos,
            Vec2::ZERO,
            amount,
            1.0,
            "enemy",
            "bullet",
        ));
    }
    let events = step(&mut state, &SimInput::default(), DT);
    assert!(state.game_over);
    let mut screen = GameOverScreen::new();
    let outcome = SubmitOutcome {
        is_new_best: true,
        rank: 1,
        points_to_next: None,
        saved: false,
    };
    screen.open(
        30,
        1,
        state.time,
        0,
        1.0,
        &outcome,
        &[],
        None,
        &[],
        &[],
        false,
    );
    screen.set_final_hit(&events);
    screen.save_notice = Some("Could not save high score");
    screen.update(DT, 800, 520, false, true);
    assert_eq!(screen.on_confirm_key(), GameOverAction::Retry);
    let mut text = TextBatch::default();
    screen.draw(
        &mut SdfBatch::default(),
        &mut SdfBatch::default(),
        &mut text,
        800,
        520,
        true,
    );
    let contains = |needle: &str| text.items.iter().any(|t| t.text.contains(needle));
    assert!(contains("enemy projectile"));
    assert!(contains("9 hull damage"));
    assert!(contains("Could not save high score"));
    assert!(!contains("NEW HIGH SCORE"));
    assert!(!contains("NEW #1"));
}

#[test]
fn extreme_existing_score_cannot_overflow_the_rank_gap() {
    use plouto_rs::save::scores::submit_score;
    use plouto_rs::sim::score::ScoreTracker;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scores.json");
    let mut record = ScoreTracker::new("normal", 1.0);
    record.score = i32::MAX;
    assert!(submit_score(&path, &mut record, 100, None).saved);
    let mut next = ScoreTracker::new("normal", 1.0);
    let result = submit_score(&path, &mut next, 1, None);
    assert_eq!(result.rank, 2);
    assert_eq!(result.points_to_next, Some(i32::MAX));
}
