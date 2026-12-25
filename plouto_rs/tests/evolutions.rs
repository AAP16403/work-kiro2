use plouto_rs::render::icons::mutations::draw_mutation_icon;
use plouto_rs::render::sdf::SdfBatch;
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::evolution;
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::mutations::{
    evolution_available, mutation_def, roll_mutation_offer, MutationState, EVOLUTIONS, MUTATIONS,
    MUTATION_MAX_STACKS,
};
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::state_hash;
use plouto_rs::sim::rng::SimRng;
use plouto_rs::sim::state::{RunSetup, SimEvent, SimState};

fn fresh_state(seed: u64) -> SimState {
    let mut state = SimState::new(RunSetup {
        seed,
        ..RunSetup::default()
    });
    state.wave_active = true;
    state
}

fn max_out(mutations: &mut MutationState, key: &str, stacks: u8) {
    for _ in 0..stacks {
        mutations.add_stack(key);
    }
}

/// Gives the player every stack an evolution needs, without taking it.
fn ready(state: &mut SimState, evo_key: &str) {
    let evo = EVOLUTIONS
        .iter()
        .find(|e| e.def.key == evo_key)
        .expect("evolution exists");
    max_out(&mut state.mutations, evo.base, MUTATION_MAX_STACKS);
    max_out(&mut state.mutations, evo.catalyst, 1);
}

fn add_enemy(state: &mut SimState, id: u64, pos: Vec2) {
    let mut enemy = Enemy::new(id, pos, 10_000, 0.0, "swarm");
    enemy.ai.hatch_timer = 100.0;
    state.enemies.push(enemy);
}

fn enemy_hp(state: &SimState, id: u64) -> i32 {
    state.enemies.iter().find(|e| e.id == id).expect("enemy").hp
}

#[test]
fn evolution_needs_maxed_base_and_catalyst() {
    let evo = EVOLUTIONS
        .iter()
        .find(|e| e.def.key == "evo_storm_lattice")
        .unwrap();
    let mut m = MutationState::default();
    max_out(&mut m, evo.base, MUTATION_MAX_STACKS - 1);
    m.add_stack(evo.catalyst);
    assert!(!evolution_available(&m, evo), "base below max");

    m.add_stack(evo.base);
    assert!(evolution_available(&m, evo), "maxed base with catalyst");

    let mut no_catalyst = MutationState::default();
    max_out(&mut no_catalyst, evo.base, MUTATION_MAX_STACKS);
    assert!(!evolution_available(&no_catalyst, evo), "missing catalyst");

    m.add_stack("evo_storm_lattice");
    assert!(!evolution_available(&m, evo), "already taken");
}

#[test]
fn evolutions_are_single_ownership_and_count_for_their_tag() {
    let mut m = MutationState::default();
    assert_eq!(m.add_stack("evo_phantom_drive"), 1);
    assert_eq!(m.add_stack("evo_phantom_drive"), 1);
    assert_eq!(m.stacks_of("evo_phantom_drive"), 1);

    // Ordinary mutations still stack up to their own cap.
    assert_eq!(m.add_stack("twin_barrels"), 1);
    assert_eq!(m.add_stack("twin_barrels"), 2);
    let blast = plouto_rs::sim::families::card_points(&m, plouto_rs::sim::items::Tag::Blast);
    assert_eq!(blast, plouto_rs::sim::families::EVOLUTION_POINTS, "the evolution counts toward its family");
}

#[test]
fn mutation_table_is_complete_and_lookup_finds_evolutions() {
    assert_eq!(MUTATIONS.len(), 20);
    assert_eq!(EVOLUTIONS.len(), 8);
    for evo in EVOLUTIONS {
        assert!(mutation_def(evo.def.key).is_some(), "{}", evo.def.key);
        assert!(mutation_def(evo.base).is_some(), "base {}", evo.base);
        assert!(
            mutation_def(evo.catalyst).is_some(),
            "catalyst {}",
            evo.catalyst
        );
    }
}

#[test]
fn ready_evolution_is_always_offered_first() {
    let mut m = MutationState::default();
    max_out(&mut m, "twin_barrels", MUTATION_MAX_STACKS);
    max_out(&mut m, "rapid_overclock", 1);
    let mut rng = SimRng::new(7);
    let offer = roll_mutation_offer(&m, &[0; 6], 4, &mut rng).expect("offer");
    assert_eq!(offer.options[0].key, "evo_bullet_tempest");
}

#[test]
fn ready_evolution_is_offered_when_every_mutation_is_maxed() {
    let mut m = MutationState::default();
    for mutation in MUTATIONS {
        max_out(&mut m, mutation.key, MUTATION_MAX_STACKS);
    }
    // Every mutation is maxed, so every evolution is ready and the pool of plain mutations is empty.
    let mut rng = SimRng::new(3);
    let offer = roll_mutation_offer(&m, &[0; 6], 5, &mut rng).expect("evolutions still offered");
    assert_eq!(offer.options.len(), 3);
    assert!(offer.options.iter().all(|o| o.key.starts_with("evo_")));
}

#[test]
fn storm_lattice_strikes_the_nearest_foes() {
    let mut state = fresh_state(11);
    ready(&mut state, "evo_storm_lattice");
    state.mutations.add_stack("evo_storm_lattice");
    add_enemy(&mut state, 9001, Vec2::new(120.0, 0.0));
    let mut events = Vec::new();
    evolution::tick(&mut state, 0.0, &mut events);
    assert!(enemy_hp(&state, 9001) < 10_000, "lightning hit the enemy");
    assert!(events
        .iter()
        .any(|e| matches!(e, SimEvent::TetherBeam { .. })));
}

#[test]
fn solar_halo_burns_enemies_and_clears_bullets_inside_its_radius() {
    let mut state = fresh_state(12);
    ready(&mut state, "evo_solar_halo");
    state.mutations.add_stack("evo_solar_halo");
    let center = state.player.pos;
    add_enemy(&mut state, 9002, center + Vec2::new(60.0, 0.0));
    state.projectiles.push(Projectile::new(
        center + Vec2::new(30.0, 0.0),
        Vec2::new(40.0, 0.0),
        5,
        3.0,
        "enemy",
        "bullet",
    ));
    let mut events = Vec::new();
    evolution::tick(&mut state, 0.0, &mut events);
    assert!(enemy_hp(&state, 9002) < 10_000);
    assert!(state.projectiles.iter().all(|p| p.owner != "enemy"));
}

#[test]
fn swarm_carrier_launches_five_homing_missiles() {
    let mut state = fresh_state(13);
    ready(&mut state, "evo_swarm_carrier");
    state.mutations.add_stack("evo_swarm_carrier");
    let before = state.projectiles.len();
    let mut events = Vec::new();
    evolution::tick(&mut state, 0.0, &mut events);
    let fired: Vec<_> = state.projectiles[before..].iter().collect();
    assert_eq!(fired.len(), 5);
    assert!(fired.iter().all(|p| p.homing_left > 0.0));
}

#[test]
fn bullet_tempest_adds_a_ring_on_every_eighth_pull() {
    let mut state = fresh_state(14);
    ready(&mut state, "evo_bullet_tempest");
    state.mutations.add_stack("evo_bullet_tempest");
    let mut events = Vec::new();
    let mut counts = Vec::new();
    for _ in 0..8 {
        let mut shots = vec![Projectile::new(
            Vec2::new(0.0, 0.0),
            Vec2::new(500.0, 0.0),
            10,
            1.0,
            "player",
            "bullet",
        )];
        evolution::on_player_shots(
            &mut state,
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            &mut shots,
            &mut events,
        );
        counts.push(shots.len());
    }
    assert!(counts[..7].iter().all(|&n| n == 1));
    assert_eq!(counts[7], 15, "eighth pull adds the 14-way ring");
}

#[test]
fn singularity_lance_adds_a_piercing_bolt_on_every_seventh_shot() {
    let mut state = fresh_state(15);
    ready(&mut state, "evo_singularity_lance");
    state.mutations.add_stack("evo_singularity_lance");
    let mut events = Vec::new();
    let mut last_extra = None;
    for _ in 0..7 {
        let mut shots = vec![Projectile::new(
            Vec2::new(0.0, 0.0),
            Vec2::new(500.0, 0.0),
            10,
            1.0,
            "player",
            "bullet",
        )];
        evolution::on_player_shots(
            &mut state,
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            &mut shots,
            &mut events,
        );
        if shots.len() == 2 {
            last_extra = Some(shots[1].clone());
        }
    }
    let bolt = last_extra.expect("seventh shot adds a bolt");
    assert_eq!(bolt.pierce_left, 99);
    assert!(bolt.damage as f32 > state.gun_hit(state.own_gun()), "heavier than one bolt");
}

#[test]
fn phantom_drive_detonates_the_afterimage_where_the_dash_started() {
    let mut state = fresh_state(16);
    ready(&mut state, "evo_phantom_drive");
    state.mutations.add_stack("evo_phantom_drive");
    let start = state.player.pos;
    add_enemy(&mut state, 9003, start + Vec2::new(0.0, 80.0));
    let mut events = Vec::new();
    evolution::on_dash(&mut state, &mut events);
    evolution::tick(&mut state, 0.2, &mut events);
    assert_eq!(enemy_hp(&state, 9003), 10_000, "not yet detonated");
    evolution::tick(&mut state, 0.3, &mut events);
    assert!(enemy_hp(&state, 9003) < 10_000, "detonated after 0.45 s");
}

#[test]
fn forging_is_announced_once() {
    let mut state = fresh_state(17);
    state.mutations.add_stack("evo_phantom_drive");
    let mut events = Vec::new();
    evolution::tick(&mut state, 0.016, &mut events);
    evolution::tick(&mut state, 0.016, &mut events);
    let forged = events
        .iter()
        .filter(|e| matches!(e, SimEvent::EvolutionForged { .. }))
        .count();
    assert_eq!(forged, 1);
}

#[test]
fn same_seed_and_inputs_give_the_same_state_hash() {
    let run = || {
        let mut state = fresh_state(99);
        ready(&mut state, "evo_storm_lattice");
        state.mutations.add_stack("evo_storm_lattice");
        ready(&mut state, "evo_swarm_carrier");
        state.mutations.add_stack("evo_swarm_carrier");
        add_enemy(&mut state, 9004, Vec2::new(90.0, 40.0));
        let mut events = Vec::new();
        for _ in 0..120 {
            evolution::tick(&mut state, 1.0 / 60.0, &mut events);
        }
        state_hash(&state)
    };
    assert_eq!(run(), run());
}

#[test]
fn every_mutation_and_evolution_has_an_emblem() {
    let mut batch = SdfBatch::default();
    let mut add = SdfBatch::default();
    for key in MUTATIONS
        .iter()
        .map(|m| m.key)
        .chain(EVOLUTIONS.iter().map(|e| e.def.key))
    {
        assert!(
            draw_mutation_icon(
                key,
                0.0,
                0.0,
                40.0,
                [255, 200, 120],
                0.5,
                false,
                &mut batch,
                &mut add
            ),
            "emblem for {key}"
        );
    }
    assert!(!draw_mutation_icon(
        "not_a_mutation",
        0.0,
        0.0,
        40.0,
        [255, 200, 120],
        0.0,
        true,
        &mut batch,
        &mut add
    ));
}
