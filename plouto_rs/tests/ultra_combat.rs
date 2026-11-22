use plouto_rs::sim::config::{
    ULTRA_BLAST_RADIUS, ULTRA_BOSS_TIER1_FRAC, ULTRA_BOSS_TIER3_FRAC, ULTRA_BOSS_TIER4_FRAC,
    ULTRA_DAMAGE_BASE, ULTRA_DAMAGE_MULT, ULTRA_HOLD_SECONDS,
};
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::hazards::{ArenaCage, GravityField, PhalanxSpear, RefractionNode, Trap};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::state::{DamageTarget, RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;

fn fresh_state() -> SimState {
    let mut setup = RunSetup::default();
    setup.seed = 0x554c_5452_415f_5445;
    let mut state = SimState::new(setup);
    state.player.damage = 10;
    state.player.ultra_charges = 1;
    state.player.ultra_cd_until = 0.0;
    state.auto_shoot = false;
    state
}

fn add_target(state: &mut SimState, id: u64, pos: Vec2) {
    state
        .enemies
        .push(Enemy::new(id, pos, 5_000, 0.0, "chaser"));
}

fn ultra_hits(events: &[SimEvent], target_id: u64) -> Vec<i32> {
    events
        .iter()
        .filter_map(|event| match event {
            SimEvent::DamageResolved(result)
                if result.source == "ultra" && result.target == DamageTarget::Enemy(target_id) =>
            {
                Some(result.raw_damage)
            }
            _ => None,
        })
        .collect()
}

fn fire_ultra(state: &mut SimState, aim: Vec2) -> Vec<SimEvent> {
    step(
        state,
        &SimInput {
            ultra_pressed: true,
            aim_world: aim,
            ..SimInput::default()
        },
        DT,
    )
}

#[test]
fn ultra_variants_apply_their_documented_damage_and_target_coverage() {
    let mut probe = fresh_state();
    let expected_raw = ULTRA_DAMAGE_BASE
        + (10.0 * ULTRA_DAMAGE_MULT) as i32
        + probe.player.current_weapon.rank * 28
        + probe.wave * 12;
    let _ = &mut probe;

    // Single piercing beam (Tier 1): full damage to every target it intersects.
    let mut state = fresh_state();
    let player = state.player.pos;
    add_target(&mut state, 1, player + Vec2::new(240.0, 0.0));
    add_target(&mut state, 2, player + Vec2::new(240.0, 80.0));
    let events = fire_ultra(&mut state, player + Vec2::new(1_000.0, 0.0));
    assert_eq!(ultra_hits(&events, 1), vec![expected_raw]);
    assert!(ultra_hits(&events, 2).is_empty());
    assert_eq!(state.player.ultra_charges, 0);
    assert!(state.player.ultra_cd_until > state.time);
    assert_eq!(state.run_stats.ultra_uses, 1);

    // Three-ray fan: the center and both flanks are separate, full-length lanes.
    let mut state = fresh_state();
    state.player.ultra_variant_idx = 1;
    let player = state.player.pos;
    let aim = Vec2::new(1.0, 0.0);
    for (id, angle) in [(11, -16.0), (12, 0.0), (13, 16.0)] {
        add_target(&mut state, id, player + aim.rotated_deg(angle) * 240.0);
    }
    let events = fire_ultra(&mut state, player + aim * 1_000.0);
    let fan_damage = ((expected_raw as f32) * 0.88) as i32;
    for id in [11, 12, 13] {
        assert_eq!(
            ultra_hits(&events, id),
            vec![fan_damage],
            "fan ray missed target {id}"
        );
    }

    // Pulse plus forward strike: radial coverage, a reinforced overlap, and a
    // beam-only extension each have an explicit, inspectable damage result.
    let mut state = fresh_state();
    state.player.ultra_variant_idx = 2;
    let player = state.player.pos;
    add_target(
        &mut state,
        21,
        player + Vec2::new(0.0, ULTRA_BLAST_RADIUS - 20.0),
    );
    add_target(&mut state, 22, player + Vec2::new(180.0, 0.0));
    add_target(&mut state, 23, player + Vec2::new(320.0, 0.0));
    add_target(
        &mut state,
        24,
        player + Vec2::new(0.0, ULTRA_BLAST_RADIUS + 80.0),
    );
    let events = fire_ultra(&mut state, player + Vec2::new(1_000.0, 0.0));
    let blast_damage = ((expected_raw as f32) * 0.70) as i32;
    let pulse_beam_damage = ((expected_raw as f32) * 0.48) as i32;
    assert_eq!(ultra_hits(&events, 21), vec![blast_damage]);
    assert_eq!(
        ultra_hits(&events, 22),
        vec![blast_damage, pulse_beam_damage]
    );
    assert_eq!(ultra_hits(&events, 23), vec![pulse_beam_damage]);
    assert!(ultra_hits(&events, 24).is_empty());
}

#[test]
fn ultra_two_charges_fire_immediately_and_allow_rapid_follow_up() {
    let mut state = fresh_state();
    state.player.ultra_charges = 2;
    state.player.ultra_variant_idx = 0;
    let player = state.player.pos;
    let mut boss = Enemy::new(
        90,
        player + Vec2::new(220.0, 0.0),
        10_000,
        0.0,
        "boss_brute",
    );
    boss.max_hp = 10_000;
    boss.ai.boss_max_hp = 10_000;
    boss.ai.boss_initialized = true;
    state.enemies.push(boss);

    // Zero-latency fire even if ultra_held is true when <= 2 charges are stocked!
    step(
        &mut state,
        &SimInput {
            ultra_pressed: true,
            ultra_held: true,
            aim_world: player + Vec2::new(500.0, 0.0),
            ..SimInput::default()
        },
        DT,
    );
    assert_eq!(state.player.ultra_charges, 1);
    assert!(!state.player.ultra_hold_armed);
    let dmg1 = 10_000 - state.enemies[0].hp;
    let min_boss_t1 = (10_000.0 * ULTRA_BOSS_TIER1_FRAC).round() as i32;
    assert!(
        dmg1 >= min_boss_t1,
        "Tier 1 Ultra must deal >= 30% boss HP ({min_boss_t1}), got {dmg1}"
    );
    // Micro-cooldown (~0.35s) allows firing the second stocked charge quickly!
    assert!(
        state.player.ultra_cd_until - state.time <= 0.5,
        "stocked second charge should use short micro-cooldown"
    );
    for _ in 0..24 {
        step(&mut state, &SimInput::default(), DT);
    }
    state.hitstop = 0.0;
    fire_ultra(&mut state, player + Vec2::new(500.0, 0.0));
    assert_eq!(state.player.ultra_charges, 0);
    assert!(state.enemies[0].hp <= 10_000 - min_boss_t1 * 2);
}

#[test]
fn ultra_three_charges_quick_tap_vs_hold_glintstone_crescent_wave() {
    // Part A: Quick tap (< 0.30s) at 3 charges spends 1 charge (Tier 1 Laser), keeping 2 charges.
    let mut tap_state = fresh_state();
    tap_state.player.ultra_charges = 3;
    let player = tap_state.player.pos;
    add_target(&mut tap_state, 1, player + Vec2::new(220.0, 0.0));

    step(
        &mut tap_state,
        &SimInput {
            ultra_pressed: true,
            ultra_held: true,
            aim_world: player + Vec2::new(500.0, 0.0),
            ..SimInput::default()
        },
        DT,
    );
    assert!(tap_state.player.ultra_hold_armed);
    assert_eq!(tap_state.player.ultra_charges, 3);
    // Release after 0.10s -> fires Tier 1 Laser and spends only 1 charge!
    for _ in 0..5 {
        step(
            &mut tap_state,
            &SimInput {
                ultra_held: true,
                aim_world: player + Vec2::new(500.0, 0.0),
                ..SimInput::default()
            },
            DT,
        );
    }
    step(
        &mut tap_state,
        &SimInput {
            ultra_held: false,
            aim_world: player + Vec2::new(500.0, 0.0),
            ..SimInput::default()
        },
        DT,
    );
    assert!(!tap_state.player.ultra_hold_armed);
    assert_eq!(tap_state.player.ultra_charges, 2);
    assert!(tap_state.ultra_waves.is_empty());

    // Part B: Holding >= 0.30s at 3 charges unleashes Tier 3 Glintstone Crescent Wave (spends 3).
    let mut wave_state = fresh_state();
    wave_state.player.ultra_charges = 3;
    let p = wave_state.player.pos;
    let mut boss = Enemy::new(
        50,
        p + Vec2::new(240.0, 0.0),
        10_000,
        0.0,
        "boss_abyss_gaze",
    );
    boss.max_hp = 10_000;
    boss.ai.boss_max_hp = 10_000;
    boss.ai.boss_initialized = true;
    boss.attack_cd = 99.0;
    wave_state.enemies.push(boss);
    wave_state.projectiles.push(Projectile::new(
        p + Vec2::new(140.0, 20.0),
        Vec2::new(-10.0, 0.0),
        10,
        5.0,
        "enemy",
        "bullet",
    ));
    wave_state.arena_cages.push(ArenaCage {
        owner_id: 50,
        source: "boss_abyss_gaze".to_string(),
        center: p,
        start_radius: 260.0,
        target_radius: 240.0,
        current_radius: 240.0,
        warn_total: 0.5,
        warn_left: 0.0,
        ttl: 8.0,
        contact_damage: 10,
    });

    let hold_steps = (ULTRA_HOLD_SECONDS / DT).ceil() as usize + 2;
    for i in 0..hold_steps {
        step(
            &mut wave_state,
            &SimInput {
                ultra_pressed: i == 0,
                ultra_held: true,
                aim_world: p + Vec2::new(600.0, 0.0),
                ..SimInput::default()
            },
            DT,
        );
    }
    assert_eq!(wave_state.player.ultra_charges, 0);
    assert!(
        !wave_state.ultra_waves.is_empty(),
        "Tier 3 hold must spawn UltraWave"
    );
    assert!(
        wave_state.arena_cages.is_empty(),
        "Tier 3 Glintstone Wave must shatter active ArenaCage"
    );

    // Let the Glintstone Crescent Wave sweep through projectile and boss
    for _ in 0..35 {
        wave_state.hitstop = 0.0;
        step(&mut wave_state, &SimInput::default(), DT);
    }
    assert!(
        wave_state.projectiles.iter().all(|pr| pr.owner != "enemy"),
        "UltraWave must cleave enemy projectiles in its sweep"
    );
    let boss_dmg = 10_000 - wave_state.enemies[0].hp;
    let min_t3 = (10_000.0 * ULTRA_BOSS_TIER3_FRAC).round() as i32;
    assert!(
        boss_dmg >= min_t3,
        "Tier 3 UltraWave must deal >= 38% boss HP ({min_t3}), got {boss_dmg}"
    );
}

#[test]
fn ultra_four_charges_hold_unleashes_arena_cataclysm_clearing_hazards_and_two_boss_bars() {
    let mut state = fresh_state();
    state.player.ultra_charges = 4;
    let p = state.player.pos;

    let mut boss = Enemy::new(
        77,
        p + Vec2::new(340.0, 0.0),
        12_000,
        0.0,
        "boss_eclipse_archon",
    );
    boss.max_hp = 12_000;
    boss.ai.boss_max_hp = 12_000;
    boss.ai.boss_initialized = true;
    boss.attack_cd = 99.0;
    state.enemies.push(boss);
    state.enemies.push(Enemy::new(
        78,
        p + Vec2::new(-300.0, 200.0),
        250,
        0.0,
        "tank",
    ));
    state.projectiles.push(Projectile::new(
        p + Vec2::new(-180.0, -140.0),
        Vec2::new(20.0, 0.0),
        10,
        5.0,
        "enemy",
        "bullet",
    ));
    state.traps.push(Trap::new(
        p + Vec2::new(80.0, 80.0),
        40.0,
        15,
        8.0,
        0.5,
        "mine",
    ));
    state.gravity_fields.push(GravityField {
        owner_id: 77,
        source: "boss_eclipse_archon".to_string(),
        center: p + Vec2::new(340.0, 0.0),
        pull_strength: 70.0,
        safe_angle_rad: 0.0,
        safe_half_arc_rad: 0.6,
        angular_vel_rad_s: 0.5,
        warn_total: 0.9,
        warn_left: 0.0,
        ttl: 5.0,
        outer_damage: 15,
        pulse_cd: 0.5,
    });
    state.refraction_nodes.push(RefractionNode {
        id: 500,
        owner_id: 77,
        source: "boss_laser".to_string(),
        pos: p + Vec2::new(150.0, 120.0),
        target_pos: p + Vec2::new(150.0, 120.0),
        hp: 100,
        max_hp: 100,
        radius: 18.0,
        ttl: 4.0,
        active_angles_deg: [0.0, 45.0, -45.0],
        fire_cd: 1.0,
        fired_beams: false,
    });
    state.phalanx_spears.push(PhalanxSpear {
        id: 501,
        owner_id: 77,
        source: "boss_womb_core".to_string(),
        pos: p + Vec2::new(200.0, -100.0),
        dir: Vec2::new(-1.0, 0.0),
        orbit_offset: Vec2::ZERO,
        stage_delay: 0.0,
        lock_total: 0.24,
        lock_left: 0.24,
        speed: 440.0,
        damage: 20,
        embed_as_stake: false,
        stake_target: Vec2::ZERO,
        launched: false,
        ttl: 3.0,
    });

    let hold_steps = (ULTRA_HOLD_SECONDS / DT).ceil() as usize + 2;
    for i in 0..hold_steps {
        step(
            &mut state,
            &SimInput {
                ultra_pressed: i == 0,
                ultra_held: true,
                aim_world: p + Vec2::new(500.0, 0.0),
                ..SimInput::default()
            },
            DT,
        );
    }

    assert_eq!(state.player.ultra_charges, 0);
    assert!(state.projectiles.iter().all(|pr| pr.owner != "enemy"));
    assert!(state.traps.is_empty());
    assert!(state.gravity_fields.is_empty());
    assert!(state.refraction_nodes.is_empty());
    assert!(state.phalanx_spears.is_empty());
    assert!(
        state
            .enemies
            .iter()
            .find(|e| e.id == 78)
            .is_none_or(|e| e.is_dead || e.hp <= 0),
        "Arena Cataclysm must obliterate surrounding non-boss enemies"
    );
    let boss_after = state.enemies.iter().find(|e| e.id == 77).unwrap();
    let dmg = 12_000 - boss_after.hp;
    let min_t4 = (12_000.0 * ULTRA_BOSS_TIER4_FRAC).round() as i32;
    assert!(
        dmg >= min_t4,
        "Tier 4 Arena Cataclysm must deal >= 67% boss HP ({min_t4}), got {dmg}"
    );
}
