//! Levelling, surges, cards and boss armour: every upgrade must do what its text says.
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::math::{compute_room_radius, Vec2};
use plouto_rs::sim::mutations::{
    level_effect, max_stacks, mutation_def, roll_mutation_offer, xp_threshold_for_level,
    MutationState, MutationTag, Rarity, CORES, EVOLUTIONS, MUTATIONS,
};
use plouto_rs::sim::power::*;
use plouto_rs::sim::powerup::PowerUp;
use plouto_rs::sim::rng::SimRng;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::{apply_mutation_choice, step};

const DT: f32 = 1.0 / 60.0;

fn quiet_state() -> SimState {
    let mut state = SimState::new(RunSetup::default());
    state.auto_shoot = false;
    state.last_wave_clear = 1.0e6; // no waves during the test
    state
}

fn collect(state: &mut SimState, kind: &str, weapon: Option<&str>) {
    let pickup = PowerUp::new(state.player.pos, kind, weapon.map(str::to_string));
    state.powerups.push(pickup);
    step(state, &SimInput::default(), DT);
}

fn boss(max_hp: i32) -> Enemy {
    let mut boss = Enemy::new(9, Vec2::new(300.0, 0.0), max_hp, 0.0, "boss_thunder");
    boss.ai.boss_max_hp = max_hp;
    boss
}

#[test]
fn a_full_run_earns_a_full_build() {
    let to_level = |level| (1..level).map(xp_threshold_for_level).sum::<i32>();
    assert!(to_level(5) < 420, "early levels must come quickly");
    assert!((1..40).all(|l| xp_threshold_for_level(l + 1) > xp_threshold_for_level(l)));
}

#[test]
fn every_level_makes_the_ship_stronger() {
    let mut state = quiet_state();
    let (power, hull) = (state.player_power(), state.player.max_hp);
    collect(&mut state, "datacore", None);
    collect(&mut state, "datacore", None);
    collect(&mut state, "datacore", None);
    assert_eq!(state.level, 2);
    assert!(state.player_power() > power * (1.0 + LEVEL_DAMAGE) - 0.001);
    assert_eq!(state.player.max_hp, hull + LEVEL_HULL);
}

#[test]
fn surges_raise_their_tier_stack_time_and_then_end() {
    let mut state = quiet_state();
    let power = state.player_power();
    for tier in 1..=3 {
        collect(&mut state, "damage", None);
        let bonus = state.player_power() / power - 1.0;
        assert!((bonus - SURGE_DAMAGE[tier]).abs() < 0.001, "tier {tier}: {bonus}");
    }
    collect(&mut state, "damage", None);
    let left = state.player.surge_damage.until - state.time;
    assert!(left <= SURGE_SECONDS * TIMED_STACK_CAP + 0.01);
    state.time = state.player.surge_damage.until;
    assert!((state.player_power() - power).abs() < 0.001, "a surge must not be permanent");
}

#[test]
fn collecting_a_weapon_again_raises_its_mark() {
    let mut state = quiet_state();
    collect(&mut state, "weapon", Some("railgun"));
    let first = state.stat_sheet().hit_damage;
    assert_eq!(state.weapon_mark(), 1);
    collect(&mut state, "weapon", Some("railgun"));
    assert_eq!(state.weapon_mark(), 2);
    assert!((state.stat_sheet().hit_damage / first - (1.0 + MASTERY_DAMAGE)).abs() < 0.01);
    for _ in 0..8 {
        collect(&mut state, "weapon", Some("railgun"));
    }
    assert_eq!(state.weapon_mark(), MASTERY_MAX);
}

#[test]
fn killing_a_boss_upgrades_the_ships_own_gun() {
    let mut state = quiet_state();
    collect(&mut state, "weapon", Some("heavy"));
    let (name, mark) = upgrade_own_gun(&mut state).unwrap();
    assert_eq!((name.as_str(), mark), ("Basic Gun", 2));
    assert_eq!(state.weapon_mark(), 1, "the picked-up weapon keeps its own mark");
    while upgrade_own_gun(&mut state).is_some() {}
    assert_eq!(state.player.weapon_mastery["basic"], MASTERY_MAX);
}

#[test]
fn phase_ward_blocks_damage_and_nova_clears_shots() {
    let mut state = quiet_state();
    collect(&mut state, "aegis", None);
    assert!(state.player.aegis_until - state.time > AEGIS_SECONDS - 0.1);
    let shot = |at: Vec2| {
        plouto_rs::sim::projectile::Projectile::new(at, Vec2::new(1.0, 0.0), 20, 3.0, "enemy", "bullet")
    };
    let hull = state.player.hp;
    state.projectiles.push(shot(state.player.pos));
    step(&mut state, &SimInput::default(), DT);
    assert_eq!(state.player.hp, hull);
    state.projectiles.push(shot(state.player.pos + Vec2::new(200.0, 0.0)));
    collect(&mut state, "nova", None);
    assert!(state.projectiles.iter().all(|p| p.owner != "enemy"));
}

#[test]
fn every_card_explains_each_of_its_levels() {
    for def in MUTATIONS.iter().chain(CORES) {
        let mut seen = Vec::new();
        for level in 1..=max_stacks(def.key) {
            let text = level_effect(def.key, level);
            assert!(!text.is_empty(), "{} level {level} has no text", def.key);
            assert!(!seen.contains(&text), "{} level {level} changes nothing", def.key);
            seen.push(text);
        }
    }
    for evo in EVOLUTIONS {
        assert!(mutation_def(evo.base).is_some() && mutation_def(evo.catalyst).is_some());
    }
}

#[test]
fn every_core_rank_changes_the_ship() {
    for core in CORES {
        let mut state = quiet_state();
        state.wave_active = true;
        let read = |s: &SimState| {
            let sheet = s.stat_sheet();
            let values = (sheet.hit_damage, sheet.shots_per_second, sheet.crit_chance);
            format!("{values:?} {} {} {} {}", sheet.crit_mult, sheet.speed, sheet.max_hull, s.player.shield)
        };
        for rank in 1..=CORE_MAX_RANK {
            let before = read(&state);
            apply_mutation_choice(&mut state, core.key);
            assert_ne!(before, read(&state), "{} rank {rank} did nothing", core.key);
        }
    }
}

#[test]
fn drafts_offer_a_core_and_milestones_offer_better_cards() {
    let owned = MutationState::default();
    let mut rng = SimRng::new(5);
    let mut better = 0;
    for _ in 0..300 {
        let offer = roll_mutation_offer(&owned, &[0; 6], 4, &mut rng).unwrap();
        assert_eq!(offer.options.len(), 3);
        assert_eq!(offer.rarities.len(), 3);
        assert!(offer.options.iter().any(|m| m.tag == MutationTag::Core));
        better += offer.rarities.iter().filter(|r| **r > Rarity::Common).count();
        let milestone = roll_mutation_offer(&owned, &[0; 6], 10, &mut rng).unwrap();
        assert!(milestone.rarities.iter().all(|r| *r >= Rarity::Rare));
    }
    assert!((100..400).contains(&better), "{better} of 900 cards were better than common");
}

#[test]
fn a_rare_card_gives_two_levels_and_never_overflows() {
    for seed in 0..200 {
        let mut state = SimState::new(RunSetup { seed, ..RunSetup::default() });
        let mut rng = SimRng::new(seed);
        state.mutations.add_stack("cryo_rounds");
        let offer = roll_mutation_offer(&state.mutations, &state.families.all_points(), 9, &mut rng).unwrap();
        for (card, rarity) in offer.options.clone().into_iter().zip(offer.rarities.clone()) {
            let mut run = state.clone();
            run.pending_mutation_offer = Some(offer.clone());
            let before = run.mutations.stacks_of(card.key);
            apply_mutation_choice(&mut run, card.key);
            assert_eq!(run.mutations.stacks_of(card.key), before + rarity.levels());
        }
    }
}

#[test]
fn boss_armour_limits_bursts_but_not_steady_fire() {
    let mut target = boss(10_000);
    assert_eq!(soften_boss_hit(&mut target, 9_000), 500, "one hit is capped at 5%");

    let seconds_to_kill = |dps: f32| {
        let mut target = boss(10_000);
        let mut left = 10_000.0;
        let mut frames = 0;
        while left > 0.0 {
            cool_boss(&mut target, 0.1);
            left -= soften_boss_hit(&mut target, (dps * 0.1) as i32) as f32;
            frames += 1;
        }
        frames as f32 * 0.1
    };
    assert!((seconds_to_kill(300.0) - 33.3).abs() < 1.5, "a steady 3% per second is barely reduced");
    let (strong, huge) = (seconds_to_kill(1_000.0), seconds_to_kill(4_000.0));
    assert!(strong > 18.0, "a strong build took {strong:.1}s");
    assert!(huge < strong, "more damage must still be faster");
}

#[test]
fn stronger_builds_show_up_in_the_stat_sheet() {
    let mut state = quiet_state();
    let plain = state.stat_sheet();
    assert!(plain.damage_sources.is_empty());
    for key in ["core_power", "core_cadence", "core_precision", "twin_barrels"] {
        apply_mutation_choice(&mut state, key);
    }
    let built = state.stat_sheet();
    assert!(built.gun_dps > plain.gun_dps * 1.5);
    assert_eq!(built.projectiles, 2);
    assert!(built.damage_sources.iter().any(|(name, _)| *name == "Power Core"));
}

#[test]
fn executioner_and_cryo_help_against_the_right_targets() {
    let mut owned = MutationState::default();
    for _ in 0..3 {
        owned.add_stack("executioner");
    }
    let mut enemy = Enemy::new(1, Vec2::ZERO, 100, 50.0, "tank");
    assert_eq!(execute_bonus(&owned, &enemy), 0.0);
    enemy.hp = 30;
    assert_eq!(execute_bonus(&owned, &enemy), 0.50);
    let mut big = boss(1_000);
    big.hp = 300;
    assert_eq!(execute_bonus(&owned, &big), 0.25);
}

#[test]
fn aegis_weave_regrows_shield_only_while_safe() {
    let mut state = quiet_state();
    apply_mutation_choice(&mut state, "aegis_weave");
    for _ in 0..((WEAVE_DELAY + 12.0) / DT) as i32 {
        step(&mut state, &SimInput::default(), DT);
    }
    assert_eq!(state.player.shield, WEAVE_CAP[1]);
    state.player.shield = 0;
    state.player.last_hurt = state.time;
    for _ in 0..60 {
        step(&mut state, &SimInput::default(), DT);
    }
    assert_eq!(state.player.shield, 0);
}

#[test]
fn arena_size_setting_changes_the_arena() {
    let at = |size| compute_room_radius(1280, 720, size);
    assert!((at(1.4) / at(1.0) - 1.4).abs() < 0.01);
    assert!((at(0.75) / at(1.0) - 0.75).abs() < 0.01);
    assert!(at(1.0) > 850.0, "standard arena radius is {}", at(1.0));
}

#[test]
fn a_long_boss_fight_cracks_its_armour() {
    use plouto_rs::sim::power::{boss_crack_mult, BOSS_CRACK_AFTER, BOSS_CRACK_MAX};
    let mut target = boss(10_000);
    cool_boss(&mut target, BOSS_CRACK_AFTER);
    assert_eq!(boss_crack_mult(&target), 1.0);
    cool_boss(&mut target, 10.0);
    assert!(boss_crack_mult(&target) > 1.2);
    cool_boss(&mut target, 600.0);
    assert_eq!(boss_crack_mult(&target), BOSS_CRACK_MAX);
}

#[test]
fn enemies_hit_harder_in_the_second_half_of_a_run() {
    use plouto_rs::sim::power::wave_threat_mult;
    let early = wave_threat_mult(10) - wave_threat_mult(1);
    let late = wave_threat_mult(40) - wave_threat_mult(31);
    assert!(late > early * 2.0, "late waves climb faster: {early} then {late}");
    assert!((1.8..2.1).contains(&wave_threat_mult(40)));
}
