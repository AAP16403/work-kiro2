//! The wave 40 win and endless mode.

use plouto_rs::save::progress::{end_run, load_progress, RunContext};
use plouto_rs::save::wins::{record_win, WinRecord};
use plouto_rs::sim::config::{SCREEN_H, SCREEN_W};
use plouto_rs::sim::meta::stardust_for_run;
use plouto_rs::sim::replay::{replay_and_verify_prepared, Recorder, RunChangeKind};
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::{apply_boss_perm_reward, apply_boss_temp_reward, step};
use plouto_rs::sim::victory::{self, depth, depth_mult, enter_endless, win_stardust};

const DT: f32 = 1.0 / 60.0;

fn state(mutators: &[&str]) -> SimState {
    SimState::new(RunSetup {
        seed: 11,
        mutator_ids: mutators.iter().map(|m| m.to_string()).collect(),
        ..RunSetup::default()
    })
}

/// Clears `wave` in one step.
fn clear_wave(sim: &mut SimState, wave: i32) -> Vec<SimEvent> {
    plouto_rs::sim::sectors::answer_stop(sim);
    sim.wave = wave;
    sim.wave_active = true;
    sim.enemies.clear();
    step(sim, &SimInput::default(), DT)
}

fn take_reward(sim: &mut SimState) -> (String, i32, String) {
    let offer = sim.pending_boss_reward.clone().expect("a boss reward");
    let (temp, perm) = (&offer.temp_options[0], &offer.perm_options[0]);
    apply_boss_temp_reward(sim, temp.key, temp.duration);
    apply_boss_perm_reward(sim, perm.key);
    (temp.key.to_string(), temp.duration, perm.key.to_string())
}

fn wins(events: &[SimEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, SimEvent::Victory))
        .count()
}

#[test]
fn the_win_comes_once_at_wave_forty_and_holds_the_reward() {
    let mut sim = state(&[]);
    assert_eq!(wins(&clear_wave(&mut sim, 35)), 0);
    take_reward(&mut sim);
    assert_eq!(wins(&clear_wave(&mut sim, 39)), 0);
    assert!(!sim.won);

    assert_eq!(wins(&clear_wave(&mut sim, 40)), 1);
    assert!(sim.won && sim.victory_pending && !sim.endless);
    assert!(sim.run_stats.won && !sim.run_stats.won_hard);
    assert!(sim.pending_boss_reward.is_none());

    // The sim waits for the answer.
    let time = sim.time;
    assert!(step(&mut sim, &SimInput::default(), DT).is_empty());
    assert_eq!(sim.time, time);

    enter_endless(&mut sim);
    assert!(sim.endless && !sim.victory_pending);
    assert_eq!(depth(&sim), 1);
    take_reward(&mut sim);
    assert!(enter_endless(&mut sim).is_empty(), "only answers a waiting win");

    assert_eq!(wins(&clear_wave(&mut sim, 45)), 0);
    assert!(sim.pending_boss_reward.is_some());
}

#[test]
fn a_mutator_that_moves_boss_waves_moves_the_win() {
    // Apex Hunt: a boss every third wave.
    let mut sim = state(&["apex_hunt"]);
    assert_eq!(wins(&clear_wave(&mut sim, 39)), 0);
    take_reward(&mut sim);
    assert_eq!(wins(&clear_wave(&mut sim, 40)), 0);
    assert_eq!(wins(&clear_wave(&mut sim, 42)), 1);
    assert_eq!(sim.win_wave, 42);
}

#[test]
fn endless_grows_every_five_waves() {
    let mut last = depth_mult(0);
    for d in 1..=9 {
        let m = depth_mult(d);
        assert!(m.hp > last.hp && m.damage > last.damage);
        assert!(m.speed <= 1.10 && m.extra_enemies <= 4);
        last = m;
    }

    let spawn = |endless: bool| {
        let mut sim = state(&[]);
        sim.wave = 51;
        sim.win_wave = 40;
        sim.won = endless;
        sim.endless = endless;
        sim.last_wave_clear = -100.0;
        let events = step(&mut sim, &SimInput::default(), DT);
        (sim, events)
    };
    let (normal, _) = spawn(false);
    let (deep, events) = spawn(true);
    assert_eq!(depth(&deep), 3);
    assert_eq!(deep.run_stats.depth, 3);
    assert!(events
        .iter()
        .any(|e| matches!(e, SimEvent::Banner { title, .. } if title == "DEPTH 3")));
    let health = |s: &SimState| {
        s.enemies.iter().map(|e| e.max_hp as f32).sum::<f32>() / s.enemies.len() as f32
    };
    assert!(health(&deep) > health(&normal) * 1.8);
    assert!(deep.enemies.len() >= normal.enemies.len());
    assert_eq!(victory::current_mult(&deep), depth_mult(3));
}

fn at_the_final_wave(sim: &mut SimState) {
    sim.wave = 40;
    sim.wave_active = true;
}

#[test]
fn a_recording_with_the_win_and_endless_replays() {
    let mut sim = state(&[]);
    let mut rec = Recorder::from_state(&sim, SCREEN_W, SCREEN_H);
    at_the_final_wave(&mut sim);
    let input = SimInput::default();
    let run = |sim: &mut SimState, rec: &mut Recorder, frames: usize| {
        for _ in 0..frames {
            if let Some(change) = plouto_rs::sim::sectors::answer_stop(sim) {
                rec.push_change(change, sim);
            }
            step(sim, &input, DT);
            rec.push_frame_with_state(&input, sim);
        }
    };
    run(&mut sim, &mut rec, 5);
    assert!(sim.victory_pending);
    enter_endless(&mut sim);
    rec.push_change(RunChangeKind::EnterEndless, &sim);
    let (temp, duration, perm) = take_reward(&mut sim);
    rec.push_reward_with_state(&temp, duration, "", &sim);
    rec.push_reward_with_state("", 0, &perm, &sim);
    run(&mut sim, &mut rec, 400);
    assert!(sim.wave_active && !sim.enemies.is_empty());

    let recording = rec.finalize(&sim);
    let result = replay_and_verify_prepared(&recording, at_the_final_wave);
    assert!(result.matches, "{:?} at {:?}", result.error, result.first_mismatch_frame);
}

#[test]
fn old_progress_files_have_an_empty_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.json");
    std::fs::write(&path, r#"{"best_wave": 12, "stardust": 7}"#).unwrap();
    let data = load_progress(&path);
    assert_eq!(data.best_wave, 12);
    assert_eq!(WinRecord::of(&data), WinRecord::default());
    assert!(WinRecord::of(&data).line().is_none());
}

#[test]
fn a_win_is_banked_once_and_survives_the_rest_of_the_run() {
    assert_eq!(
        [win_stardust("easy"), win_stardust("normal"), win_stardust("hard")],
        [75, 100, 150]
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.json");
    let mut sim = state(&[]);
    sim.time = 2000.0;
    clear_wave(&mut sim, 40);

    let banked = record_win(&sim.run_stats, sim.seed, "normal", &path).expect("saved");
    assert_eq!(banked.progress.stardust, 100);
    assert_eq!(banked.new_achievements, vec!["eclipse_fallen"]);

    // A saved run that is continued after the win reports it again: nothing more is paid.
    let again = record_win(&sim.run_stats, sim.seed, "normal", &path).expect("saved");
    assert_eq!(again.progress.stardust, 100);
    assert!(again.new_achievements.is_empty());

    // Later the player dies in endless, at Depth 2.
    let mut run = sim.run_stats.clone();
    run.kills = 800;
    run.depth = 2;
    run.finish(5000, 47, 2600.0, None);
    let summary = end_run(&run, &RunContext::default(), &path);
    assert!(summary.saved);
    assert_eq!(
        summary.progress.stardust,
        100 + stardust_for_run(47, 800, run.boss_kills)
    );
    let record = WinRecord::of(&load_progress(&path));
    assert_eq!((record.normal, record.total()), (1, 1));
    assert_eq!(record.fastest_s, 2000);
    assert_eq!(record.best_endless_wave, 47);
}
