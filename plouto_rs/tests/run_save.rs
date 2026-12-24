//! Saving a run in the middle and continuing it.
use std::time::{Duration, Instant};

use plouto_rs::save::progress::load_progress;
use plouto_rs::save::run_save::{
    self, backup_path, decode, encode, Found, Reason, Restore, Summary,
};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::mutators::MUTATORS;
use plouto_rs::sim::replay::{state_hash, Recorder, RunChangeKind, SIMULATION_RULES_VERSION};
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::{
    apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, reroll_mutation_offer,
    step,
};

const DT: f32 = 1.0 / 60.0;
const TODAY: &str = "2026-12-23";

/// The bot would rather measure than die. The restore runs the same hook before every step.
fn keep_alive(state: &mut SimState) {
    state.player.hp = state.player.max_hp.max(400);
}

#[derive(Clone)]
struct Run {
    state: SimState,
    rec: Recorder,
    frame: usize,
    pick: usize,
}

impl Run {
    fn new(setup: RunSetup) -> Self {
        let state = SimState::new(setup);
        let rec = Recorder::from_state(&state, 1280, 720);
        Self {
            state,
            rec,
            frame: 0,
            pick: 1,
        }
    }

    fn choose_boon(&mut self) {
        let offer = self.state.pending_boss_reward.clone().unwrap();
        self.pick += 1;
        let t = offer.temp_options[self.pick % offer.temp_options.len()];
        apply_boss_temp_reward(&mut self.state, t.key, t.duration);
        self.rec.push_reward(t.key, t.duration, "");
    }

    fn choose_upgrade(&mut self) {
        let offer = self.state.pending_boss_reward.clone().unwrap();
        let p = offer.perm_options[self.pick % offer.perm_options.len()];
        apply_boss_perm_reward(&mut self.state, p.key);
        self.rec.push_reward("", 0, p.key);
    }

    fn choose_card(&mut self) {
        let offer = self.state.pending_mutation_offer.clone().unwrap();
        self.pick += 1;
        let card = offer
            .options
            .iter()
            .find(|m| m.key.starts_with("evo_"))
            .unwrap_or(&offer.options[self.pick * 7 % offer.options.len()]);
        apply_mutation_choice(&mut self.state, card.key);
        self.rec.push_change(
            RunChangeKind::MutationPicked(card.key.to_string()),
            &self.state,
        );
    }

    fn choose(&mut self) {
        if self.state.pending_stop.is_some() {
            plouto_rs::sim::intermission::close_stop(&mut self.state);
            self.rec.push_change(RunChangeKind::StopClosed, &self.state);
        }
        if self.state.pending_boss_reward.is_some() {
            self.choose_boon();
            self.choose_upgrade();
        }
        if self.state.pending_mutation_offer.is_some() {
            self.choose_card();
        }
        if let Some(change) = plouto_rs::sim::sectors::answer_stop(&mut self.state) {
            self.rec.push_change(change, &self.state);
        }
    }

    /// One step, leaving whatever it offered open.
    fn tick(&mut self) {
        keep_alive(&mut self.state);
        let input = bot_input(&self.state, self.frame);
        step(&mut self.state, &input, DT);
        self.rec.push_frame(&input);
        self.frame += 1;
    }

    fn play(&mut self, frames: usize) {
        for _ in 0..frames {
            self.choose();
            self.tick();
        }
    }

    fn play_until(&mut self, what: &str, stop: impl Fn(&SimState) -> bool) {
        for _ in 0..200_000 {
            self.choose();
            self.tick();
            if stop(&self.state) {
                return;
            }
        }
        panic!("never reached {what}");
    }
}

fn rebuild(bytes: &[u8]) -> (SimState, Recorder) {
    let saved = decode(bytes).expect("intact save");
    let mut restore = Restore::new(saved.recording);
    restore.before_step = Some(keep_alive);
    while !restore.advance(Duration::from_millis(5)) {}
    restore
        .finish()
        .expect("rebuilt state matches the saved hash")
}

/// Saves here, continues in a copy, then plays both for 20 seconds.
fn check_continue(run: &Run, label: &str) {
    let (state, rec) = rebuild(&encode(&run.rec, &run.state));
    assert_eq!(state_hash(&state), state_hash(&run.state), "{label}");
    let mut original = run.clone();
    let mut restored = Run {
        state,
        rec,
        frame: run.frame,
        pick: run.pick,
    };
    for second in 0..20 {
        original.play(60);
        restored.play(60);
        assert_eq!(
            state_hash(&original.state),
            state_hash(&restored.state),
            "{label}: diverged {second} s after continuing"
        );
    }
    // And the continued run can be saved again.
    let (again, _) = rebuild(&encode(&restored.rec, &restored.state));
    assert_eq!(state_hash(&again), state_hash(&restored.state), "{label}");
}

fn setup(seed: u64, map: &str) -> RunSetup {
    RunSetup {
        seed,
        map_type: map.to_string(),
        view_w: 1280,
        view_h: 720,
        ..RunSetup::default()
    }
}

#[test]
fn continues_mid_wave_and_on_open_choices() {
    let mut run = Run::new(setup(7_001, "circle"));
    run.play(500);
    check_continue(&run, "mid-wave");

    run.play_until("a card", |s| s.pending_mutation_offer.is_some());
    check_continue(&run, "open card");
    if reroll_mutation_offer(&mut run.state) {
        run.rec
            .push_change(RunChangeKind::MutationRerolled, &run.state);
        check_continue(&run, "rerolled card");
    }

    run.play_until("a boss reward", |s| s.pending_boss_reward.is_some());
    check_continue(&run, "open boss reward");
    run.choose_boon();
    check_continue(&run, "boon taken, upgrade open");
}

#[test]
fn continues_after_a_resize_and_a_settings_change() {
    let mut run = Run::new(setup(7_002, "circle"));
    run.play(400);
    let margin = run.state.arena_margin;
    run.state.on_view_resized(832, 390, margin);
    run.rec.push_change(
        RunChangeKind::Resize {
            width: 832,
            height: 390,
        },
        &run.state,
    );
    run.play(300);
    run.state.runtime.reduce_motion = true;
    run.state.runtime.colorblind_palette = true;
    run.rec.push_change(
        RunChangeKind::Runtime(Box::new(run.state.runtime.clone())),
        &run.state,
    );
    run.play(300);
    check_continue(&run, "resize and settings");
}

#[test]
fn continues_with_mutators() {
    let mut chosen = setup(7_003, "circle");
    chosen.mutator_ids = MUTATORS.iter().take(3).map(|m| m.id.to_string()).collect();
    let mut run = Run::new(chosen);
    run.play(1_500);
    check_continue(&run, "mutators");
}

#[test]
fn continues_on_every_arena_shape() {
    for map in ["circle", "donut", "cross", "diamond"] {
        let mut run = Run::new(setup(7_004, map));
        run.play(900);
        check_continue(&run, map);
    }
}

fn short_run() -> Run {
    let mut run = Run::new(setup(7_005, "circle"));
    run.play(1_800);
    assert!(run.state.run_stats.kills > 8, "the bot should be killing");
    run
}

#[test]
fn inputs_are_stored_bit_for_bit() {
    let mut run = Run::new(setup(1, "circle"));
    let odd = [
        f32::NAN,
        -0.0,
        f32::MIN_POSITIVE / 2.0,
        1.0 / 3.0,
        f32::INFINITY,
    ];
    for i in 0..32u8 {
        let v = odd[usize::from(i) % odd.len()];
        run.rec.push_frame(&SimInput {
            move_dir: Vec2::new(v, odd[usize::from(i + 1) % odd.len()]),
            aim_world: Vec2::new(12345.678, -v),
            fire_held: i & 1 != 0,
            boost_held: i & 2 != 0,
            dash_pressed: i & 4 != 0,
            ultra_pressed: i & 8 != 0,
            ultra_held: i & 16 != 0,
        });
    }
    let back = decode(&encode(&run.rec, &run.state)).unwrap().recording;
    assert_eq!(back.rules_version, SIMULATION_RULES_VERSION);
    assert_eq!(back.frames.len(), run.rec.frames.len());
    let bits = |f: &plouto_rs::sim::replay::ReplayFrame| {
        (
            [f.dx, f.dy, f.aim_x, f.aim_y].map(f32::to_bits),
            [f.fire, f.boost, f.dash, f.ultra, f.ultra_held],
        )
    };
    for (a, b) in run.rec.frames.iter().zip(&back.frames) {
        assert_eq!(bits(a), bits(b));
    }
}

#[test]
fn thirty_minutes_stay_small_and_quick() {
    let mut run = Run::new(setup(2, "circle"));
    let input = SimInput::default();
    for _ in 0..30 * 60 * 60 {
        run.rec.push_frame(&input);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(run_save::FILE_NAME);
    assert!(run_save::write(&path, &run.rec, &run.state));
    let started = Instant::now();
    // The second write also checks the old file and keeps it as the backup.
    assert!(run_save::write(&path, &run.rec, &run.state));
    let took = started.elapsed();
    let size = std::fs::metadata(&path).unwrap().len();
    println!("30 minutes: {size} bytes, saved in {took:?}");
    assert!(size < 3_000_000);
    assert!(backup_path(&path).exists());
    assert!(took < Duration::from_millis(250), "{took:?}");
}

/// A version 1 header with another rules number, correctly checksummed.
fn older_rules(bytes: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut old = bytes.to_vec();
    let len = u32::from_le_bytes(old[8..12].try_into().unwrap()) as usize;
    old[12..16].copy_from_slice(&(SIMULATION_RULES_VERSION - 1).to_le_bytes());
    let sum = Sha256::digest(&old[..12 + len]);
    old[12 + len..12 + len + 32].copy_from_slice(&sum);
    old
}

#[test]
fn damaged_truncated_and_old_files_never_panic() {
    let run = short_run();
    let bytes = encode(&run.rec, &run.state);
    let summary = Summary::of(&run.state);

    for cut in (0..bytes.len()).step_by(997).chain([bytes.len() - 1]) {
        let bad = decode(&bytes[..cut]).unwrap_err();
        assert_eq!(bad.reason, Reason::Damaged, "cut at {cut}");
        assert!(bad.summary.is_none() || bad.summary.as_ref() == Some(&summary));
    }
    for at in (0..bytes.len()).step_by(311) {
        let mut flipped = bytes.clone();
        flipped[at] ^= 0x40;
        assert!(decode(&flipped).is_err(), "flip at {at}");
    }
    let old = decode(&older_rules(&bytes)).unwrap_err();
    assert_eq!(old.reason, Reason::OtherVersion);
    assert_eq!(old.summary, Some(summary));
    assert!(decode(b"").is_err() && decode(b"{\"version\":1}").is_err());

    // A save whose replay does not reach the stored hash is refused.
    let mut wrong = decode(&bytes).unwrap().recording;
    wrong.final_hash = "0".into();
    let mut restore = Restore::new(wrong);
    restore.before_step = Some(keep_alive);
    while !restore.advance(Duration::from_secs(1)) {}
    assert!(restore.finish().is_none());
}

#[test]
fn backup_takes_over_from_a_damaged_save() {
    let mut run = short_run();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(run_save::FILE_NAME);
    assert!(matches!(run_save::find(&path, TODAY), Found::Nothing));
    assert!(run_save::write(&path, &run.rec, &run.state));
    let first_wave = run.state.wave;
    run.play(2_400);
    assert!(run_save::write(&path, &run.rec, &run.state));

    std::fs::write(&path, b"junk").unwrap();
    let Found::Ready { saved, from_backup } = run_save::find(&path, TODAY) else {
        panic!("backup should continue");
    };
    assert!(from_backup);
    assert_eq!(saved.summary.wave, first_wave);
    // A damaged file never replaces the good backup.
    assert!(run_save::write(&path, &run.rec, &run.state));
    assert!(decode(&std::fs::read(backup_path(&path)).unwrap()).is_ok());
}

#[test]
fn a_run_that_cannot_continue_pays_once() {
    let run = short_run();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(run_save::FILE_NAME);
    let progress = dir.path().join("progress.json");
    let expected = Summary::of(&run.state).stardust();
    assert!(expected > 0);

    std::fs::write(&path, older_rules(&encode(&run.rec, &run.state))).unwrap();
    std::fs::write(backup_path(&path), encode(&run.rec, &run.state)).unwrap();
    let Found::Dead(dead) = run_save::find(&path, TODAY) else {
        panic!("an older save cannot continue");
    };
    assert_eq!(dead.reason, Reason::OtherVersion);
    let paid = run_save::pay_out(&path, &progress, dead.summary.as_ref());
    assert_eq!(paid, expected);
    assert!(matches!(run_save::find(&path, TODAY), Found::Nothing));
    assert_eq!(load_progress(&progress).stardust, expected);
}

#[test]
fn a_daily_continues_only_on_its_date() {
    let mut chosen = setup(3, "circle");
    chosen.daily_date = Some(TODAY.to_string());
    let mut run = Run::new(chosen);
    run.play(600);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(run_save::FILE_NAME);
    assert!(run_save::write(&path, &run.rec, &run.state));
    assert!(matches!(run_save::find(&path, TODAY), Found::Ready { .. }));
    let Found::Dead(dead) = run_save::find(&path, "2026-12-24") else {
        panic!("yesterday's Daily cannot continue");
    };
    assert_eq!(dead.reason, Reason::DailyOver);
}

#[test]
fn a_forty_wave_run_reports_size_and_rebuild_time() {
    let mut run = Run::new(setup(7_000, "circle"));
    run.play_until("wave 41", |s| s.wave > 40 || s.game_over);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(run_save::FILE_NAME);
    let started = Instant::now();
    assert!(run_save::write(&path, &run.rec, &run.state));
    let saved_in = started.elapsed();
    let bytes = std::fs::read(&path).unwrap();
    let started = Instant::now();
    let (state, _) = rebuild(&bytes);
    let rebuilt_in = started.elapsed();
    println!(
        "wave {}: {} frames ({:.1} min), {} bytes, saved in {saved_in:?}, rebuilt in {rebuilt_in:?}",
        run.state.wave,
        run.rec.frames.len(),
        run.rec.frames.len() as f32 / 3600.0,
        bytes.len(),
    );
    assert_eq!(state_hash(&state), state_hash(&run.state));
    assert!(bytes.len() < 3_000_000);
}

fn bot_input(state: &SimState, frame: usize) -> SimInput {
    let radial = state.player.pos.normalized();
    let orbit = if radial.length_squared() > 1.0e-6 {
        radial.perp()
    } else {
        Vec2::new((state.time * 0.7).cos(), (state.time * 0.7).sin())
    };
    let edge_steer = if state.player.pos.length() > state.room_radius * 0.72 {
        -radial
    } else {
        Vec2::ZERO
    };
    let nearest = state
        .enemies
        .iter()
        .filter(|enemy| !enemy.is_dead && enemy.hp > 0)
        .min_by(|a, b| {
            (a.pos - state.player.pos)
                .length_squared()
                .total_cmp(&(b.pos - state.player.pos).length_squared())
        });
    let (aim_world, dodge, approach) = if let Some(enemy) = nearest {
        let to_enemy = enemy.pos - state.player.pos;
        let away = -to_enemy.normalized();
        let approach_range = if state.player.current_weapon.projectile_type == "flak" {
            175.0
        } else {
            280.0
        };
        (
            enemy.pos
                + enemy.vel
                    * (to_enemy.length() / state.player.current_weapon.projectile_speed.max(1.0))
                        .min(0.6),
            if to_enemy.length() < 118.0 {
                away * 0.8
            } else {
                Vec2::ZERO
            },
            if to_enemy.length() > approach_range {
                to_enemy.normalized() * 0.85
            } else {
                Vec2::ZERO
            },
        )
    } else {
        (
            state.player.pos + Vec2::new(180.0, 0.0),
            Vec2::ZERO,
            Vec2::ZERO,
        )
    };
    // Fetch pickups like a player would, unless something is too close.
    let fetch = state
        .powerups
        .iter()
        .map(|p| p.pos - state.player.pos)
        .filter(|d| d.length() < 420.0)
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .map_or(Vec2::ZERO, |d| d.normalized() * 1.4);
    let movement = (orbit * 0.78 + edge_steer + dodge + approach + fetch).normalized();
    SimInput {
        move_dir: movement,
        aim_world,
        fire_held: true,
        dash_pressed: frame % 100 == 0 && frame > 0,
        ultra_pressed: state.player.ultra_charges > 0 && state.player.ultra_cd_until <= state.time,
        ..SimInput::default()
    }
}
