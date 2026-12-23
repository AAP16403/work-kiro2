use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::math::{arena_inside, Vec2};
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::replay::state_hash;
use plouto_rs::sim::signature::signature_name;
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;
const MIN_TELEGRAPH: f32 = 0.7;

const ALL_BOSSES: [&str; 8] = [
    "boss_thunder",
    "boss_laser",
    "boss_trapmaster",
    "boss_swarmqueen",
    "boss_brute",
    "boss_abyss_gaze",
    "boss_womb_core",
    "boss_eclipse_archon",
];

fn new_boss_arena(map_type: &str, seed: u64) -> SimState {
    let setup = RunSetup {
        seed,
        difficulty: "normal".to_string(),
        map_type: map_type.to_string(),
        mutator_ids: vec![],
        auto_shoot: false,
        ..RunSetup::default()
    };
    let mut state = SimState::new(setup);
    state.wave = 10;
    state.wave_active = true;
    state.player.hp = 1_000_000;
    state.player.max_hp = 1_000_000;
    state.player.pos = Vec2::new(-220.0, 90.0);
    state
}

/// Spawns a boss at `pos` and pins its phase: 0 above 66% hp, 1 above 33%, 2 below.
fn spawn_boss(state: &mut SimState, behavior: &str, phase: i32) -> u64 {
    let id = state.next_entity_id;
    state.next_entity_id += 1;
    let mut boss = Enemy::new(id, Vec2::new(280.0, -110.0), 3_000, 85.0, behavior);
    boss.max_hp = 3_000;
    boss.attack_cd = 0.0;
    boss.ai.boss_initialized = true;
    boss.ai.boss_max_hp = 3_000;
    boss.ai.phase = phase;
    boss.hp = match phase {
        0 => 2_900,
        1 => 1_500,
        _ => 500,
    };
    state.enemies.push(boss);
    id
}

fn boss(state: &SimState, id: u64) -> &Enemy {
    state.enemies.iter().find(|e| e.id == id).expect("boss alive")
}

/// Steps until the boss starts its signature, returning the banner events of that frame.
fn run_until_cast(state: &mut SimState, id: u64, max_seconds: f32) -> Option<Vec<SimEvent>> {
    let frames = (max_seconds / DT) as usize;
    for _ in 0..frames {
        let events = step(state, &SimInput::default(), DT);
        if boss(state, id).ai.signature.is_some() {
            return Some(events);
        }
    }
    None
}

/// Runs a full signature and calls `observe` after every frame while the cast is live.
/// Returns the elapsed cast time in seconds.
fn run_cast(state: &mut SimState, id: u64, mut observe: impl FnMut(&SimState)) -> f32 {
    let mut frames = 0usize;
    while boss(state, id).ai.signature.is_some() {
        step(state, &SimInput::default(), DT);
        observe(state);
        frames += 1;
        assert!(frames < 9 * 60, "signature must finish within 9 s");
    }
    frames as f32 * DT
}

fn with_phase_two_boss(behavior: &str, seed: u64) -> (SimState, u64) {
    let mut state = new_boss_arena("circle", seed);
    let id = spawn_boss(&mut state, behavior, 2);
    (state, id)
}

#[test]
fn every_boss_casts_its_signature_in_phases_one_and_two_only() {
    for behavior in ALL_BOSSES {
        for phase in 0..=2 {
            let mut state = new_boss_arena("circle", 2100 + phase as u64);
            let id = spawn_boss(&mut state, behavior, phase);
            let started = run_until_cast(&mut state, id, 20.0).is_some();
            assert_eq!(started, phase >= 1, "{behavior} in phase {phase}");
        }
    }
}

#[test]
fn every_signature_finishes_within_nine_seconds() {
    for (idx, behavior) in ALL_BOSSES.iter().enumerate() {
        let (mut state, id) = with_phase_two_boss(behavior, 2200 + idx as u64);
        run_until_cast(&mut state, id, 10.0).expect("phase 2 boss casts");
        let secs = run_cast(&mut state, id, |_| {});
        assert!(secs < 9.0, "{behavior} cast took {secs:.2} s");
        assert!(boss(&state, id).attack_cd >= 1.0, "{behavior} must rest after a cast");
    }
}

#[test]
fn signature_hazards_stay_finite_and_inside_the_arena() {
    for (idx, behavior) in ALL_BOSSES.iter().enumerate() {
        let (mut state, id) = with_phase_two_boss(behavior, 2300 + idx as u64);
        let radius = state.room_radius;
        let map = state.map_type.clone();
        let inside = |p: Vec2| p.x.is_finite() && p.y.is_finite() && arena_inside(p, radius + 1.0, &map);
        run_until_cast(&mut state, id, 10.0).expect("phase 2 boss casts");
        assert!(inside(boss(&state, id).pos), "{behavior} starts inside the arena");
        run_cast(&mut state, id, |s| {
            for t in s.thunders.iter().filter(|t| t.source == *behavior) {
                assert!(inside(t.start) && inside(t.end), "{behavior} thunder left the arena");
            }
            for l in s.lasers.iter().filter(|l| l.source == *behavior) {
                assert!(inside(l.start) && inside(l.end), "{behavior} laser left the arena");
            }
            for m in s.boss_meteors.iter().filter(|m| m.source == *behavior) {
                assert!(inside(m.pos), "{behavior} meteor left the arena");
            }
            for p in s.projectiles.iter().filter(|p| p.source == *behavior) {
                assert!(p.pos.x.is_finite() && p.pos.y.is_finite(), "{behavior} bullet is not finite");
            }
        });
    }
}

#[test]
fn signature_hazards_respect_the_minimum_telegraph() {
    for (idx, behavior) in ALL_BOSSES.iter().enumerate() {
        let (mut state, id) = with_phase_two_boss(behavior, 2400 + idx as u64);
        run_until_cast(&mut state, id, 10.0).expect("phase 2 boss casts");
        run_cast(&mut state, id, |s| {
            for t in s.thunders.iter().filter(|t| t.source == *behavior) {
                assert!(t.warn >= MIN_TELEGRAPH, "{behavior} thunder warn {}", t.warn);
            }
            for l in s.lasers.iter().filter(|l| l.source == *behavior) {
                assert!(l.warn >= MIN_TELEGRAPH, "{behavior} laser warn {}", l.warn);
            }
            for m in s.boss_meteors.iter().filter(|m| m.source == *behavior) {
                assert!(m.warn_total >= MIN_TELEGRAPH, "{behavior} meteor warn {}", m.warn_total);
            }
        });
    }
}

#[test]
fn every_signature_has_a_name_shown_on_its_banner() {
    for (idx, behavior) in ALL_BOSSES.iter().enumerate() {
        let name = signature_name(behavior);
        assert!(!name.is_empty(), "{behavior} needs a name");
        let (mut state, id) = with_phase_two_boss(behavior, 2500 + idx as u64);
        let events = run_until_cast(&mut state, id, 10.0).expect("phase 2 boss casts");
        assert!(
            events.iter().any(|e| matches!(e, SimEvent::Banner { title, .. } if title == name)),
            "{behavior} banner shows its signature name"
        );
    }
}

#[test]
fn signatures_are_deterministic_for_the_same_seed() {
    for behavior in ALL_BOSSES {
        let run = || {
            let (mut state, _) = with_phase_two_boss(behavior, 2600);
            for _ in 0..(6 * 60) {
                step(&mut state, &SimInput::default(), DT);
            }
            state_hash(&state)
        };
        assert_eq!(run(), run(), "{behavior} must replay identically");
    }
}

#[test]
fn breaking_the_boss_cancels_its_signature() {
    for behavior in ALL_BOSSES {
        let (mut state, id) = with_phase_two_boss(behavior, 2700);
        run_until_cast(&mut state, id, 10.0).expect("phase 2 boss casts");
        // Stay in phase 2 while five 100-damage hits fill the break gauge (threshold 480).
        state.enemies.iter_mut().find(|e| e.id == id).expect("boss").hp = 800;
        for _ in 0..120 {
            if boss(&state, id).ai.break_gauge.breaks > 0 {
                break;
            }
            let shot = Projectile::new(boss(&state, id).pos, Vec2::ZERO, 100, 0.2, "player", "bullet");
            state.projectiles.push(shot);
            step(&mut state, &SimInput::default(), DT);
        }
        let broken = boss(&state, id);
        assert!(broken.ai.break_gauge.breaks > 0, "{behavior} must break under heavy damage");
        assert!(broken.ai.signature.is_none(), "{behavior} break must cancel the cast");
        for _ in 0..(2 * 60) {
            step(&mut state, &SimInput::default(), DT);
            assert!(boss(&state, id).ai.signature.is_none(), "{behavior} must not recast while broken");
        }
    }
}

#[test]
fn killing_the_boss_mid_cast_stops_its_hazards() {
    for behavior in ALL_BOSSES {
        let (mut state, id) = with_phase_two_boss(behavior, 2800);
        run_until_cast(&mut state, id, 10.0).expect("phase 2 boss casts");
        state.enemies.iter_mut().find(|e| e.id == id).expect("boss").hp = 0;
        for _ in 0..(3 * 60) {
            step(&mut state, &SimInput::default(), DT);
        }
        assert!(state.enemies.iter().all(|e| e.id != id), "{behavior} boss removed");
        let live_hazards = state.thunders.iter().filter(|t| t.source == *behavior).count()
            + state.lasers.iter().filter(|l| l.source == *behavior).count()
            + state.boss_meteors.iter().filter(|m| m.source == *behavior).count();
        assert_eq!(live_hazards, 0, "{behavior} hazards from the dead boss expire");
    }
}
