use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::replay::SIMULATION_RULES_VERSION;
use plouto_rs::sim::state::{DamageTarget, RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;
use plouto_rs::sim::weapons::get_weapon;

fn main() {
    println!("rules,seed,player,seconds,damage_taken,boss_hp,boss_max_hp");
    for seed in [90000, 90001, 90002] {
        for moving in [false, true] {
            let mut state = SimState::new(RunSetup {
                seed,
                ..RunSetup::default()
            });
            state.wave = 5;
            state.last_wave_clear = -100.0;
            state.player.pos = Vec2::new(state.room_radius * 0.86, 0.0);
            state.player.current_weapon = get_weapon("railgun");
            state.player.hp = 1000;
            state.player.max_hp = 1000;
            let mut damage_taken = 0;
            let mut max_hp = 0;
            let mut hp = 0;
            for _ in 0..(60 * 40) {
                let aim = state
                    .enemies
                    .iter()
                    .find(|enemy| enemy.is_boss())
                    .map_or(Vec2::ZERO, |enemy| enemy.pos);
                let angle = state.time * 0.91;
                let goal = Vec2::new(angle.cos(), angle.sin()) * (state.room_radius * 0.86);
                let input = SimInput {
                    aim_world: aim,
                    move_dir: if moving {
                        (goal - state.player.pos).normalized()
                    } else {
                        Vec2::ZERO
                    },
                    fire_held: true,
                    ..SimInput::default()
                };
                for event in step(&mut state, &input, 1.0 / 60.0) {
                    if let SimEvent::DamageResolved(hit) = event {
                        if hit.target == DamageTarget::Player && hit.rejected.is_none() {
                            damage_taken += hit.health_damage + hit.shield_damage;
                        }
                    }
                }
                if let Some(boss) = state.enemies.iter().find(|enemy| enemy.is_boss()) {
                    max_hp = boss.max_hp;
                    hp = boss.hp;
                } else if max_hp > 0 {
                    hp = 0;
                    break;
                }
            }
            let player = if moving { "moving" } else { "stationary" };
            println!(
                "{SIMULATION_RULES_VERSION},{seed},{player},{:.2},{damage_taken},{hp},{max_hp}",
                state.time
            );
        }
    }
}
