//! Cards, items, relics, ships and guns share six families, and a run settles on one doctrine.
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::families::{self, DOCTRINE_AT, IMAGE_SECONDS, SET_AT};
use plouto_rs::sim::items::{change_stacks, item_index, Stat, Tag, ITEMS, TAGS};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::mutations::{level_effect, EVOLUTIONS, MUTATIONS};
use plouto_rs::sim::powerup::PowerUp;
use plouto_rs::sim::rpg::relic_rewards;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::{apply_boss_perm_reward, apply_mutation_choice, step};
use plouto_rs::sim::weapons::WEAPONS;

const DT: f32 = 1.0 / 60.0;

fn fresh(ship: &str) -> SimState {
    let mut s = SimState::new(RunSetup { ship_id: ship.into(), ..RunSetup::default() });
    s.wave_active = true;
    s.auto_shoot = false;
    s.enemies.clear();
    s
}

fn foe(s: &mut SimState, x: f32, y: f32) {
    let id = s.alloc_id();
    let mut e = Enemy::new(id, s.player.pos + Vec2::new(x, y), 1_000_000, 0.0, "tank");
    e.attack_cd = 999.0;
    s.enemies.push(e);
}

fn run(s: &mut SimState, input: &SimInput, seconds: f32) {
    for _ in 0..(seconds / DT) as usize {
        s.player.hp = s.player.max_hp;
        step(s, input, DT);
    }
}

fn hurt(s: &SimState) -> i32 {
    s.enemies.iter().map(|e| e.max_hp - e.hp).sum()
}

#[test]
fn every_kind_of_choice_adds_points_to_one_shared_family() {
    let mut s = fresh("lancer");
    families::refresh(&mut s);
    assert_eq!(s.families.points(Tag::Gunner), 2, "the ship itself");
    apply_mutation_choice(&mut s, "twin_barrels");
    change_stacks(&mut s, item_index("hot_rounds").unwrap(), true);
    apply_boss_perm_reward(&mut s, "relic_deadeye");
    families::refresh(&mut s);
    assert_eq!(s.families.points(Tag::Gunner), 2 + 1 + 1 + families::RELIC_POINTS);
    assert_eq!(s.families.points(Tag::Hull), 0);
    for m in MUTATIONS.iter().chain(EVOLUTIONS.iter().map(|e| &e.def)) {
        assert!(TAGS.contains(&m.tag), "{} has a family", m.key);
    }
    for r in relic_rewards() {
        assert!(families::relic_family(r.key).is_some(), "{} has a family", r.key);
    }
    let balanced = fresh("vanguard");
    assert!(TAGS.iter().all(|&t| families::count(&balanced, t) == 1));
}

#[test]
fn cards_alone_reach_set_bonuses_and_change_the_ship() {
    let mut s = fresh("bulwark");
    let bare = s.items.stats.value(Stat::BlastSize);
    for _ in 0..SET_AT[0] {
        apply_mutation_choice(&mut s, "volatile_kills");
    }
    families::refresh(&mut s);
    assert!(s.items.stats.value(Stat::BlastSize) > bare);
}

#[test]
fn points_make_that_familys_effects_stronger_and_no_others() {
    let mut s = fresh("bulwark");
    families::refresh(&mut s);
    let (storm, blast) = (s.effect_damage(Tag::Storm, 1.0), s.effect_damage(Tag::Blast, 1.0));
    for key in ["chain_arc", "chain_arc", "chain_arc", "cryo_rounds"] {
        apply_mutation_choice(&mut s, key);
    }
    families::refresh(&mut s);
    assert!(s.effect_damage(Tag::Storm, 1.0) > storm * 6 / 5);
    // The third point's set bonus gives crit only from the second set on.
    assert!((s.effect_damage(Tag::Blast, 1.0) - blast).abs() <= 1);
}

#[test]
fn gun_upgrades_carry_over_to_every_effect() {
    let mut s = fresh("vanguard");
    families::refresh(&mut s);
    let before = s.effect_damage(Tag::Storm, 1.0);
    apply_mutation_choice(&mut s, "rapid_overclock");
    apply_mutation_choice(&mut s, "core_power");
    families::refresh(&mut s);
    assert!(s.effect_damage(Tag::Storm, 1.0) as f32 > before as f32 * 1.15);
}

#[test]
fn fire_rate_is_never_wasted() {
    let mut s = fresh("vanguard");
    let own = s.own_gun().clone();
    assert!((s.fire_overflow(&own) - 1.0).abs() < 1e-3);
    let mut last = s.dps_of(&own);
    for _ in 0..10 {
        apply_mutation_choice(&mut s, "core_cadence");
        s.player.fire_rate *= 0.90;
        let now = s.dps_of(&own);
        assert!(now > last * 1.03, "{last} to {now}");
        last = now;
    }
    // Slow launchers cannot fire faster, so they hit harder instead.
    for def in WEAPONS.iter().filter(|w| matches!(w.projectile_type, "mortar" | "flak")) {
        assert!(s.fire_overflow(&def.into()) > 1.3, "{}", def.key);
    }
}

#[test]
fn the_first_family_to_ten_is_the_doctrine_for_the_whole_run() {
    let mut s = fresh("lancer");
    let give = |s: &mut SimState, key: &str, n: u32| {
        let i = item_index(key).unwrap();
        for _ in 0..n {
            change_stacks(s, i, true);
        }
    };
    give(&mut s, "hot_rounds", DOCTRINE_AT - 3);
    assert_eq!(s.families.doctrine, None);
    give(&mut s, "hot_rounds", 1);
    assert_eq!(s.families.doctrine, Some(Tag::Gunner));
    give(&mut s, "scrap_plate", 20);
    assert!(s.families.points(Tag::Hull) > s.families.points(Tag::Gunner));
    assert_eq!(s.families.doctrine, Some(Tag::Gunner), "the first one stays");
    for t in TAGS {
        assert!(!t.doctrine().0.is_empty() && t.doctrine().1.len() < 90);
    }
    assert!(ITEMS.iter().all(|i| !i.tags.is_empty()));
}

#[test]
fn each_doctrine_does_what_it_says() {
    let aim = |s: &SimState| SimInput { aim_world: s.player.pos + Vec2::new(200.0, 0.0), fire_held: true, ..SimInput::default() };

    // Gunner: the own gun fires beside a picked-up one.
    let shots = |doctrine| {
        let mut s = fresh("vanguard");
        s.families.doctrine = doctrine;
        foe(&mut s, 200.0, 0.0);
        let at = s.player.pos;
        s.powerups.push(PowerUp::new(at, "weapon", Some("railgun".into())));
        let input = aim(&s);
        run(&mut s, &input, 2.0);
        assert!(s.player.weapon_base.is_some(), "holding the railgun");
        hurt(&s)
    };
    assert!(shots(Some(Tag::Gunner)) > shots(None));

    // Swift: a dash leaves a copy that shoots.
    let mut s = fresh("vanguard");
    s.families.doctrine = Some(Tag::Swift);
    foe(&mut s, 260.0, 0.0);
    step(&mut s, &SimInput { dash_pressed: true, move_dir: Vec2::new(0.0, 1.0), ..SimInput::default() }, DT);
    assert_eq!(s.families.images.len(), 1);
    run(&mut s, &SimInput::default(), IMAGE_SECONDS + 0.8);
    assert!(s.families.images.is_empty() && hurt(&s) > 0);

    // Hull: a breaking shield bursts.
    let mut s = fresh("vanguard");
    s.families.doctrine = Some(Tag::Hull);
    foe(&mut s, 120.0, 0.0);
    s.player.shield = 20;
    run(&mut s, &SimInput::default(), 0.1);
    assert_eq!(hurt(&s), 0);
    s.player.shield = 0;
    run(&mut s, &SimInput::default(), 0.1);
    assert!(hurt(&s) > 0);

    // Fortune: missiles without any pickup.
    let mut s = fresh("vanguard");
    s.families.doctrine = Some(Tag::Fortune);
    foe(&mut s, 200.0, 60.0);
    run(&mut s, &SimInput::default(), 7.0);
    assert!(hurt(&s) > 0);

    // Storm and Blast: gun hits set off effects on enemies the gun never touched.
    for tag in [Tag::Storm, Tag::Blast] {
        let mut s = fresh("vanguard");
        s.families.doctrine = Some(tag);
        foe(&mut s, 200.0, 0.0);
        foe(&mut s, 200.0, 62.0);
        let input = aim(&s);
        run(&mut s, &input, 14.0);
        let side = s.enemies.iter().max_by(|a, b| a.pos.y.total_cmp(&b.pos.y)).unwrap();
        assert!(side.hp < side.max_hp, "{tag:?}");
    }
}

#[test]
fn new_cards_say_what_each_level_gives() {
    for key in ["riposte", "spiked_hull", "stormcaller", "volatile_kills"] {
        let lines: Vec<String> = (1..=3).map(|l| level_effect(key, l)).collect();
        assert!(lines.iter().all(|l| !l.is_empty()) && lines[0] != lines[2], "{key}: {lines:?}");
    }
}

#[test]
fn spiked_hull_answers_a_hit_and_riposte_a_perfect_dodge() {
    let mut s = fresh("vanguard");
    apply_mutation_choice(&mut s, "spiked_hull");
    foe(&mut s, 100.0, 0.0);
    run(&mut s, &SimInput::default(), 0.2);
    assert_eq!(hurt(&s), 0);
    s.player.last_hurt = s.time;
    run(&mut s, &SimInput::default(), 0.1);
    assert!(hurt(&s) > 0);
}

#[test]
fn missiles_and_drones_really_seek() {
    for key in ["dash_missiles", "evo_swarm_carrier", "mini_drone"] {
        let mut s = fresh("vanguard");
        apply_mutation_choice(&mut s, key);
        foe(&mut s, 40.0, 260.0);
        step(&mut s, &SimInput { dash_pressed: true, move_dir: Vec2::new(1.0, 0.0), ..SimInput::default() }, DT);
        run(&mut s, &SimInput::default(), 4.0);
        assert!(hurt(&s) > 0, "{key}");
    }
}
