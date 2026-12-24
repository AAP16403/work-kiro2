//! Ultra is a rare resource. These limits come from player feedback that it refilled by itself.
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::{
    apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, step,
};

/// Plays waves 1 to `last` with a sturdy bot and returns (charges gained, waves cleared).
fn charges_gained(seed: u64, dynamo: usize, last: i32) -> (i32, i32) {
    let mut state = SimState::new(RunSetup {
        seed,
        ..RunSetup::default()
    });
    state.player.max_hp = 1_000_000;
    state.player.hp = 1_000_000;
    (0..dynamo).for_each(|_| {
        state.mutations.add_stack("ultra_dynamo");
    });
    let mut gained = 0;
    for frame in 0..120_000 {
        if state.wave > last {
            break;
        }
        plouto_rs::sim::intermission::close_stop(&mut state);
        if let Some(offer) = state.pending_boss_reward.clone() {
            let temp = offer.temp_options.iter().find(|r| r.key != "temp_ultra_flux");
            if let Some(r) = temp {
                apply_boss_temp_reward(&mut state, r.key, r.duration);
            }
            if let Some(r) = offer.perm_options.iter().find(|r| r.key != "perm_ultra") {
                apply_boss_perm_reward(&mut state, r.key);
            }
        }
        let card = state
            .pending_mutation_offer
            .as_ref()
            .map(|o| o.options.iter().find(|m| m.key != "ultra_dynamo").unwrap_or(&o.options[0]).key);
        if let Some(key) = card {
            apply_mutation_choice(&mut state, key);
        }
        plouto_rs::sim::sectors::answer_stop(&mut state);
        // This bot does not dodge; it measures Ultra income, not survival.
        state.player.hp = state.player.max_hp;
        let me = state.player.pos;
        let target = state
            .enemies
            .iter()
            .map(|e| e.pos)
            .min_by(|a, b| (*a - me).length_squared().total_cmp(&(*b - me).length_squared()));
        let aim = target.unwrap_or(Vec2::new(200.0, 0.0));
        // Stand still for the last enemy: circling it can go on for ever.
        let roam = if state.enemies.len() > 1 { 1.0 } else { 0.0 };
        let orbit = Vec2::new((state.time * 0.7).cos(), (state.time * 0.7).sin());
        // Spend every charge at once, so a full stock never hides income.
        state.player.ultra_charges = 0;
        step(
            &mut state,
            &SimInput {
                move_dir: (orbit * 0.7 + (aim - me).normalized() * 0.5).normalized() * roam,
                aim_world: aim,
                fire_held: true,
                dash_pressed: frame % 100 == 0,
                ..SimInput::default()
            },
            1.0 / 60.0,
        );
        gained += state.player.ultra_charges;
    }
    (gained, state.wave - 1)
}

fn assert_rare(dynamo: usize, max_per_wave: f32) {
    let (mut gained, mut waves) = (0, 0);
    for seed in [11, 12, 13] {
        let (g, w) = charges_gained(seed, dynamo, 12);
        gained += g;
        waves += w;
    }
    let rate = gained as f32 / waves.max(1) as f32;
    println!("dynamo {dynamo}: {gained} charges in {waves} waves = {rate:.2} per wave");
    assert!(waves >= 30, "the bot should clear its waves, got {waves}");
    assert!(rate <= max_per_wave, "{rate:.2} charges per wave");
    assert!(rate >= 0.10, "Ultra should still be earned sometimes, got {rate:.2}");
}

#[test]
fn ultra_is_rare_in_an_ordinary_run() {
    assert_rare(0, 0.40);
}

#[test]
fn ultra_is_still_rare_with_a_maxed_dynamo() {
    assert_rare(3, 0.50);
}
