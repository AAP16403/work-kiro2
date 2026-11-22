use plouto_rs::sim::config::{ELITE_SPLIT_COUNT, MAX_ACTIVE_CONSTRUCTIONS};
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::hazards::Trap;
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::perception::{Perception, WorldRect};
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;
use plouto_rs::sim::tactics::{
    choose_bomber_corner_drop, evaluate_squad_tactics, SquadPermutation, SquadTacticState,
};

const DT: f32 = 1.0 / 60.0;

fn arena_state(seed: u64) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed,
        difficulty: "normal".to_string(),
        map_type: "circle".to_string(),
        auto_shoot: false,
        ..RunSetup::default()
    });
    state.wave = 12;
    state.wave_active = true;
    state.player.hp = 100_000;
    state.player.max_hp = 100_000;
    state.player.pos = Vec2::ZERO;
    state
}

fn full_perception(player_pos: Vec2, vel: Vec2) -> Perception {
    Perception {
        player_pos,
        smoothed_vel: vel,
        intent_vel: vel,
        aim_dir: Vec2::new(1.0, 0.0),
        is_dashing: false,
        invulnerable_left: 0.0,
        boosting: false,
        hull_frac: 1.0,
        ultra_ready: false,
        on_screen_rect: WorldRect {
            min: Vec2::new(-800.0, -800.0),
            max: Vec2::new(800.0, 800.0),
        },
        breathing_room_left: 0.0,
    }
}

#[test]
fn all_twelve_squad_permutations_activate_deterministically() {
    let cases: [(&[&str], SquadPermutation); 12] = [
        (&["tank", "sniper"], SquadPermutation::PhalanxScreen),
        (&["bomber", "sniper"], SquadPermutation::FlushAndExecute),
        (&["ranged", "spitter"], SquadPermutation::KillboxCrossfire),
        (&["charger", "bomber"], SquadPermutation::AnvilAndHammer),
        (&["engineer", "charger"], SquadPermutation::MinefieldFunnel),
        (&["tank", "engineer"], SquadPermutation::MobileBastion),
        (&["engineer", "bomber"], SquadPermutation::ZoneDenialGrid),
        (
            &["tank", "swarm", "swarm"],
            SquadPermutation::BreachAndFlood,
        ),
        (&["flyer", "charger"], SquadPermutation::ScissorsDive),
        (&["swarm", "swarm", "ranged"], SquadPermutation::PinAndPelt),
        (&["flyer", "spitter"], SquadPermutation::HighLowPinch),
        (&["chaser", "ranged"], SquadPermutation::FlushAndFire),
    ];

    let perception = full_perception(Vec2::ZERO, Vec2::new(80.0, 0.0));
    for (i, (roles, expected)) in cases.into_iter().enumerate() {
        let enemies: Vec<Enemy> = roles
            .iter()
            .enumerate()
            .map(|(j, role)| {
                let mut e = Enemy::new(
                    10 + i as u64 * 10 + j as u64,
                    Vec2::new(200.0 + j as f32 * 45.0, j as f32 * 25.0),
                    100,
                    80.0,
                    role,
                );
                e.spawn_index = j as i64;
                e
            })
            .collect();
        let mut tactic_state = SquadTacticState::default();
        let ctx = evaluate_squad_tactics(
            &enemies,
            &perception,
            &mut tactic_state,
            760.0,
            "circle",
            DT,
        );
        assert!(
            ctx.has(expected),
            "Roles {:?} must activate {:?}; active={:?}",
            roles,
            expected,
            tactic_state.active
        );
    }
}

#[test]
fn tank_engages_at_mid_range_and_fires_two_round_burst_during_surge() {
    let mut state = arena_state(1001);
    // Distance 270u: previously Tank never fired until < 150u!
    let mut tank = Enemy::new(state.alloc_id(), Vec2::new(270.0, 0.0), 400, 50.0, "tank");
    tank.attack_cd = 0.0;
    tank.ai.push_t = 0.72; // Armored Surge active -> 2-round burst!
    tank.ai.brace_t = Some(3.0);
    state.enemies.push(tank);

    let mut tank_shots = 0usize;
    let mut prev_proj = 0usize;
    for _ in 0..95 {
        step(&mut state, &SimInput::default(), DT);
        if state.projectiles.len() > prev_proj {
            tank_shots += state.projectiles[prev_proj..]
                .iter()
                .filter(|p| p.source == "tank")
                .count();
            prev_proj = state.projectiles.len();
        }
    }
    assert!(
        tank_shots >= 2,
        "Tank at 270u during Armored Surge must engage and fire a 2-round suppression burst (got {tank_shots})"
    );
}

#[test]
fn mender_elite_holds_backline_escort_cover_instead_of_rushing_melee() {
    let mut state = arena_state(2002);
    state.player.pos = Vec2::ZERO;
    // Injured frontline Tank at 190u, Mender elite behind it at 270u
    let mut tank = Enemy::new(state.alloc_id(), Vec2::new(190.0, 0.0), 300, 35.0, "tank");
    tank.max_hp = 500;
    tank.hp = 240;
    tank.attack_cd = 99.0;
    state.enemies.push(tank);

    let mut mender = Enemy::new(
        state.alloc_id(),
        Vec2::new(270.0, 15.0),
        180,
        95.0,
        "ranged",
    );
    mender.is_elite = true;
    mender.elite_affix = "mender".to_string();
    mender.attack_cd = 99.0;
    let mender_id = mender.id;
    state.enemies.push(mender);

    let mut min_dist = f32::INFINITY;
    for _ in 0..90 {
        step(&mut state, &SimInput::default(), DT);
        let m = state.enemies.iter().find(|e| e.id == mender_id).unwrap();
        min_dist = min_dist.min((m.pos - state.player.pos).length());
    }
    assert!(
        min_dist >= 150.0,
        "Mender elite must hold backline escort behind injured ally instead of rushing player (min_dist={min_dist:.1})"
    );
}

#[test]
fn bomber_corner_drop_targets_open_escape_pocket_away_from_cornering_squad() {
    // Player is at (0, 0) moving +Y while frontline allies crowd the +X and -Y quadrants.
    // Open escape space is toward (-X, +Y); bomber drop should shift into the open escape side!
    let player_pos = Vec2::ZERO;
    let perception = full_perception(player_pos, Vec2::new(0.0, 60.0));
    let mut e1 = Enemy::new(1, Vec2::new(110.0, -30.0), 100, 80.0, "tank");
    let mut e2 = Enemy::new(2, Vec2::new(90.0, -90.0), 100, 80.0, "charger");
    let mut e3 = Enemy::new(3, Vec2::new(160.0, 40.0), 100, 80.0, "bomber");
    e1.spawn_index = 0;
    e2.spawn_index = 1;
    e3.spawn_index = 2;
    let enemies = [e1, e2, e3];
    let mut tstate = SquadTacticState::default();
    let ctx = evaluate_squad_tactics(&enemies, &perception, &mut tstate, 760.0, "circle", DT);
    let drop = choose_bomber_corner_drop(
        Vec2::new(0.0, 40.0),
        &perception,
        &ctx,
        1.25,
        760.0,
        "circle",
        0.5,
    );
    assert!(
        drop.x < 10.0 && drop.y > 20.0,
        "Bomber drop should cut off the open (-X, +Y) escape pocket away from +X/-Y allies; got {:?}",
        drop
    );
}

#[test]
fn engineer_fires_arc_bolt_fallback_after_initial_cap_retry_pause() {
    let mut state = arena_state(3003);
    for k in 0..MAX_ACTIVE_CONSTRUCTIONS {
        state.traps.push(Trap::new(
            Vec2::new(-320.0 + k as f32 * 40.0, 260.0),
            28.0,
            16,
            60.0,
            0.7,
            "mine",
        ));
    }
    let mut eng = Enemy::new(
        state.alloc_id(),
        Vec2::new(220.0, 0.0),
        120,
        65.0,
        "engineer",
    );
    eng.attack_cd = 0.0;
    state.enemies.push(eng);

    // Tick 1: respects cap contract (no immediate EngineerWindup, attack_cd > 0.7)
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.enemies[0].ai.sub_state, EnemySubState::None);
    assert!(state.enemies[0].attack_cd > 0.7);

    // After the 0.85s pause, Engineer fires a telegraphed Arc-Bolt while traps remain capped!
    let mut saw_bolt = false;
    for _ in 0..110 {
        step(&mut state, &SimInput::default(), DT);
        if state.projectiles.iter().any(|p| p.source == "engineer") {
            saw_bolt = true;
            break;
        }
    }
    assert!(
        saw_bolt,
        "Engineer must fall back to a telegraphed Arc-Bolt when traps remain capped"
    );
}

#[test]
fn active_elites_execute_swift_slipstream_shielded_aegis_recharge_and_splitter_delay() {
    // 1. Shielded Aegis Recharge: undamaged for 3.5s -> channels 0.80s -> restores shield,
    //    and any hit during channel interrupts the recharge!
    let mut sh_state = arena_state(4004);
    let mut sh = Enemy::new(
        sh_state.alloc_id(),
        Vec2::new(240.0, 0.0),
        200,
        60.0,
        "ranged",
    );
    sh.is_elite = true;
    sh.elite_affix = "shielded".to_string();
    sh.shield = 0;
    sh.ai.shield_max = 100;
    sh.attack_cd = 99.0;
    sh_state.enemies.push(sh);

    let mut saw_channel = false;
    for _ in 0..230 {
        step(&mut sh_state, &SimInput::default(), DT);
        if sh_state.enemies[0].ai.shield_channel_left > 0.0 {
            saw_channel = true;
            break;
        }
    }
    assert!(
        saw_channel,
        "Shielded elite must start Aegis Recharge channel after 3.5s undamaged"
    );

    // Clone to test interruption by hit vs full channel completion
    let mut interrupt_state = sh_state.clone();
    let epos = interrupt_state.enemies[0].pos;
    interrupt_state.projectiles.push(Projectile::new(
        epos - Vec2::new(15.0, 0.0),
        Vec2::new(900.0, 0.0),
        10,
        1.0,
        "player",
        "bullet",
    ));
    step(&mut interrupt_state, &SimInput::default(), DT);
    assert_eq!(
        interrupt_state.enemies[0].ai.shield_channel_left, 0.0,
        "Taking damage must interrupt Shielded Aegis Recharge channel"
    );
    assert_eq!(interrupt_state.enemies[0].shield, 0);

    // Let un-interrupted channel finish -> restores +35% of shield_max!
    for _ in 0..60 {
        step(&mut sh_state, &SimInput::default(), DT);
    }
    assert!(
        sh_state.enemies[0].shield >= 35,
        "Completed Aegis Recharge must restore >= 35% shield (got {})",
        sh_state.enemies[0].shield
    );

    // 2. Swift Slipstream Step: triggers rapid lateral burst when aimed at.
    let mut sw_state = arena_state(4005);
    let mut sw = Enemy::new(
        sw_state.alloc_id(),
        Vec2::new(200.0, 0.0),
        150,
        90.0,
        "ranged",
    );
    sw.is_elite = true;
    sw.elite_affix = "swift".to_string();
    sw.attack_cd = 99.0;
    sw_state.enemies.push(sw);
    step(
        &mut sw_state,
        &SimInput {
            aim_world: Vec2::new(200.0, 0.0),
            ..SimInput::default()
        },
        DT,
    );
    assert!(
        sw_state.enemies[0].ai.elite_action_cd > 2.5,
        "Swift elite aimed at within 320u must trigger Slipstream Step"
    );

    // 3. Splitter 0.35s delayed mitosis fracture
    let mut sp_state = arena_state(4006);
    let mut sp = Enemy::new(
        sp_state.alloc_id(),
        Vec2::new(160.0, 0.0),
        20,
        80.0,
        "chaser",
    );
    sp.max_hp = 100;
    sp.is_elite = true;
    sp.elite_affix = "splitter".to_string();
    sp_state.enemies.push(sp);
    sp_state.projectiles.push(Projectile::new(
        Vec2::new(145.0, 0.0),
        Vec2::new(900.0, 0.0),
        50,
        1.0,
        "player",
        "bullet",
    ));
    step(&mut sp_state, &SimInput::default(), DT);
    assert_eq!(sp_state.pending_splits.len(), 1);
    sp_state.hitstop = 0.0;
    for _ in 0..24 {
        step(&mut sp_state, &SimInput::default(), DT);
    }
    let children = sp_state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && !e.is_elite && e.behavior == "chaser")
        .count();
    assert_eq!(children, ELITE_SPLIT_COUNT);
}
