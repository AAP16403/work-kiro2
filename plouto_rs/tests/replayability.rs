use plouto_rs::sim::archetypes::{get_archetype, ARCHETYPES};
use plouto_rs::sim::config::{MAP_CIRCLE, MAP_CROSS, MAP_DIAMOND, MAP_DONUT};
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::mutations::{
    enemy_xp_value, roll_mutation_offer, xp_threshold_for_level, MutationState, MutationTag,
    MUTATIONS, MUTATION_MAX_STACKS,
};
use plouto_rs::sim::mutators::{apply_mutators, normalize_selection, MUTATORS};
use plouto_rs::sim::objectives::{
    arena_speed_bonus, cross_surge_active_arm, diamond_ricochet_bonus, player_in_cross_surge,
    spawn_wave_objective, step_objective, ArenaObjective, CaptureRing, LootDrone,
    ObjectiveStepOutcome, CAPTURE_RING_FILL_SECONDS, DIAMOND_BOUNCE_DAMAGE_MULT,
};
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::{
    replay_and_verify, Recorder, RunChangeKind, SIMULATION_RULES_VERSION,
};
use plouto_rs::sim::rng::SimRng;
use plouto_rs::sim::score::OverdriveTier;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::{apply_mutation_choice, step};
use plouto_rs::ui::boss_reward::{BossRewardAction, BossRewardScreen, BossRewardStep};

fn base_state(map_type: &str, archetype: &str, mutators: Vec<&str>) -> SimState {
    SimState::new(RunSetup {
        seed: 42,
        map_type: map_type.to_string(),
        archetype_id: archetype.to_string(),
        mutator_ids: mutators.into_iter().map(str::to_string).collect(),
        auto_shoot: false,
        ..Default::default()
    })
}

#[test]
fn rules_version_bumped_for_replayability_overhaul() {
    assert_eq!(SIMULATION_RULES_VERSION, 28);
}

#[test]
fn xp_leveling_triggers_mutation_draft_fast_and_stacks_with_synergies() {
    assert_eq!(MUTATIONS.len(), 18);
    assert_eq!(xp_threshold_for_level(1), 60);
    assert!(enemy_xp_value("chaser", false, false) * 5 >= xp_threshold_for_level(1));

    let mut state = base_state(MAP_CIRCLE, "vanguard", vec![]);
    state.wave_active = true;
    // Place 5 low-HP chasers directly ahead so a single pass kills them for Level 2.
    for i in 0..5 {
        let mut e = Enemy::new(
            state.alloc_id(),
            Vec2::new(60.0 + i as f32 * 4.0, 0.0),
            1,
            0.0,
            "chaser",
        );
        e.hp = 1;
        e.max_hp = 1;
        state.enemies.push(e);
    }
    state.projectiles.push(Projectile::new(
        Vec2::new(20.0, 0.0),
        Vec2::new(600.0, 0.0),
        10,
        1.0,
        "player",
        "bolt",
    ));
    state.projectiles[0].pierce_left = 10;

    let input = SimInput::default();
    let mut draft_opened = false;
    for _ in 0..30 {
        let _ = step(&mut state, &input, 1.0 / 60.0);
        if state.pending_mutation_offer.is_some() {
            draft_opened = true;
            break;
        }
    }
    assert!(
        draft_opened,
        "5 chaser kills should trigger Wave 1 mutation draft"
    );
    let offer = state.pending_mutation_offer.clone().unwrap();
    assert_eq!(offer.options.len(), 3);

    // BossRewardScreen supports MutationDraft selection directly.
    let mut ui = BossRewardScreen::new();
    ui.open_mutation_draft(&offer, &state.mutations);
    assert_eq!(ui.step, BossRewardStep::MutationDraft);
    let act = ui.pick_index(0);
    let picked = match act {
        BossRewardAction::MutationPicked { key } => key,
        other => panic!("expected MutationPicked, got {other:?}"),
    };
    apply_mutation_choice(&mut state, picked);
    assert_eq!(state.mutations.stacks_of(picked), offer.rarities[0].levels());
    assert!(state.pending_mutation_offer.is_none());

    // Synergy bonus activates at 2 distinct mutations sharing a tag.
    let mut m = MutationState::default();
    m.add_stack("twin_barrels");
    assert!(!m.has_synergy(MutationTag::Ballistic));
    m.add_stack("piercing_core");
    assert!(m.has_synergy(MutationTag::Ballistic));
    assert!(m.projectile_speed_mult() > 1.1);
    assert!(m.crit_mult_bonus() > 0.05);

    // Max stack cap and deterministic roll exclude maxed picks.
    for _ in 0..5 {
        m.add_stack("twin_barrels");
    }
    assert_eq!(m.stacks_of("twin_barrels"), MUTATION_MAX_STACKS);
    let mut rng = SimRng::new(7);
    let rolled = roll_mutation_offer(&m, 5, &mut rng).unwrap();
    assert!(rolled.options.iter().all(|d| d.key != "twin_barrels"));
}

#[test]
fn overdrive_combo_tiers_grant_combat_power_and_reset_on_hull_hit() {
    let mut state = base_state(MAP_CIRCLE, "vanguard", vec![]);
    let base_fr = state.effective_player_fire_rate();
    let base_crit = state.effective_crit_chance();
    let base_spd = state.effective_player_speed();

    state.score.combo = 3.0;
    assert_eq!(state.score.overdrive_tier(), OverdriveTier::Overdrive);
    assert!(state.effective_player_fire_rate() < base_fr);

    state.score.combo = 5.5;
    assert_eq!(state.score.overdrive_tier(), OverdriveTier::Surge);
    assert!(state.effective_crit_chance() > base_crit);

    state.score.combo = 8.0;
    assert_eq!(state.score.overdrive_tier(), OverdriveTier::Fever);
    assert_eq!(OverdriveTier::Fever.extra_pierce(), 1);
    assert!(state.effective_player_speed() > base_spd);

    // Hull hit drops combo and exits Overdrive.
    state.score.on_player_hit();
    assert_eq!(state.score.overdrive_tier(), OverdriveTier::None);
}

#[test]
fn objectives_and_arena_shape_mechanics_work_deterministically() {
    // Capture ring fills inside and expires cleanly if abandoned.
    let mut obj = ArenaObjective::CaptureRing(CaptureRing {
        pos: Vec2::ZERO,
        radius: 70.0,
        progress: 0.0,
        elapsed: 0.0,
        ttl: 18.0,
    });
    let mut completed = false;
    for _ in 0..((CAPTURE_RING_FILL_SECONDS * 60.0) as usize + 5) {
        if matches!(
            step_objective(&mut obj, 1.0 / 60.0, Vec2::ZERO, 300.0, MAP_CIRCLE),
            ObjectiveStepOutcome::CaptureCompleted(_)
        ) {
            completed = true;
            break;
        }
    }
    assert!(completed);

    // Loot drone stays clamped inside arena and escapes after ttl.
    let mut drone = ArenaObjective::LootDrone(LootDrone {
        pos: Vec2::new(150.0, 0.0),
        vel: Vec2::new(0.0, 120.0),
        orbit_phase: 0.0,
        radius: 22.0,
        hp: 40,
        max_hp: 40,
        elapsed: 0.0,
        ttl: 1.0,
        hit_flash: 0.0,
    });
    let mut escaped = false;
    for _ in 0..70 {
        if matches!(
            step_objective(&mut drone, 1.0 / 60.0, Vec2::ZERO, 300.0, MAP_CIRCLE),
            ObjectiveStepOutcome::DroneEscaped(_)
        ) {
            escaped = true;
            break;
        }
    }
    assert!(escaped);

    // Wave 2 guarantees an objective spawn.
    let mut rng = SimRng::new(9);
    assert!(spawn_wave_objective(2, false, 300.0, MAP_CIRCLE, Vec2::ZERO, &mut rng).is_some());

    // Arena shape signature mechanics.
    assert!(arena_speed_bonus(MAP_CIRCLE, Vec2::new(260.0, 0.0), 300.0) > 1.1);
    assert!(arena_speed_bonus(MAP_DONUT, Vec2::new(150.0, 0.0), 300.0) > 1.1);
    assert_eq!(cross_surge_active_arm(0.0), 0);
    assert_eq!(cross_surge_active_arm(6.5), 1);
    assert!(player_in_cross_surge(
        MAP_CROSS,
        Vec2::new(180.0, 0.0),
        300.0,
        0.0
    ));
    assert!(!player_in_cross_surge(
        MAP_CROSS,
        Vec2::new(180.0, 0.0),
        300.0,
        6.5
    ));
    assert!(diamond_ricochet_bonus(MAP_DIAMOND));

    // Diamond wall bounce grants +1 bounce and boosts damage by 30%.
    let mut state = base_state(MAP_DIAMOND, "vanguard", vec![]);
    let start_dmg = 20;
    let mut shot = Projectile::new(
        Vec2::new(state.room_radius * 0.90, 0.0),
        Vec2::new(900.0, 0.0),
        start_dmg,
        2.0,
        "player",
        "bolt",
    );
    shot.pos = Vec2::new(state.room_radius * 0.95, 0.0);
    state.projectiles.push(shot);
    let mut bounced = false;
    for _ in 0..40 {
        let _ = step(&mut state, &SimInput::default(), 1.0 / 60.0);
        if state
            .projectiles
            .iter()
            .any(|p| p.bounces_taken >= 1 && p.diamond_boosted)
        {
            bounced = true;
            assert_eq!(
                state.projectiles[0].damage,
                ((start_dmg as f32) * DIAMOND_BOUNCE_DAMAGE_MULT).round() as i32
            );
            break;
        }
    }
    assert!(
        bounced,
        "diamond wall should bounce and empower player shots"
    );
}

#[test]
fn archetypes_and_expanded_mutators_apply_and_replay_deterministically() {
    assert_eq!(ARCHETYPES.len(), 5);
    assert_eq!(MUTATORS.len(), 10);

    let interceptor = base_state(MAP_CIRCLE, "interceptor", vec![]);
    assert_eq!(interceptor.player.dash_max_charges, 2);
    assert!(interceptor.player.speed > base_state(MAP_CIRCLE, "vanguard", vec![]).player.speed);

    let bulwark = base_state(MAP_CIRCLE, "bulwark", vec![]);
    assert!(bulwark.player.max_hp > 120);
    assert!(bulwark.player.shield >= 25);
    assert_eq!(bulwark.mutations.stacks_of("orbit_blades"), 1);

    let tactician = base_state(MAP_CIRCLE, "tactician", vec![]);
    assert_eq!(tactician.mutations.stacks_of("mini_drone"), 1);
    assert!(get_archetype("tactician").xp_mult > 1.2);

    let all_new = normalize_selection([
        "ricochet_chaos",
        "double_elites",
        "vampire_hull",
        "overclock",
        "apex_hunt",
    ]);
    assert_eq!(all_new.len(), 5);
    let rules = apply_mutators(&all_new);
    assert!(rules.ricochet_chaos);
    assert!(rules.elite_chance_mult >= 2.0);
    assert!(rules.vampire_hull);
    assert!((rules.overclock_mult - 1.25).abs() < 1e-4);
    assert_eq!(rules.boss_wave_every, 3);

    // Replay round-trip with non-default archetype + mutation pick stays deterministic.
    let mut state = base_state(MAP_CIRCLE, "lancer", vec!["overclock"]);
    let mut rec = Recorder::from_state(
        &state,
        plouto_rs::sim::config::SCREEN_W,
        plouto_rs::sim::config::SCREEN_H,
    );
    let input = SimInput {
        move_dir: Vec2::new(1.0, 0.0),
        aim_world: Vec2::new(200.0, 0.0),
        fire_held: true,
        ..Default::default()
    };
    for frame in 0..45 {
        let _ = step(&mut state, &input, 1.0 / 60.0);
        rec.push_frame_with_state(&input, &state);
        if frame == 20 {
            apply_mutation_choice(&mut state, "twin_barrels");
            rec.push_change(
                RunChangeKind::MutationPicked("twin_barrels".to_string()),
                &state,
            );
        }
    }
    let recording = rec.finalize(&state);
    let verify = replay_and_verify(&recording);
    assert!(
        verify.matches,
        "replay verification mismatch: {:?}",
        verify.error
    );
}
