//! What is one card, item or relic worth? Plays runs to a wave, copies the game, hands the copy one
//! extra choice, and compares how fast the same bot wins and how much it is hurt.
//!
//! profile_choices [seeds]           every card, item and relic at waves 14, 20, 28 and 30
//! profile_choices focus [seeds]     whole runs that build toward one family
//! profile_choices ships [seeds]     every ship variant over whole runs to wave 30
#[path = "profile_progression.rs"]
#[allow(dead_code)]
mod bot;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use plouto_rs::sim::items::{self, Tag, ITEMS, TAGS};
use plouto_rs::sim::mutations::{max_stacks, CORES, EVOLUTIONS, MUTATIONS};
use plouto_rs::sim::rpg::{has_relic, relic_rewards};
use plouto_rs::sim::state::{DamageTarget, RunSetup, SimEvent, SimState};
use plouto_rs::sim::step::{apply_boss_perm_reward, apply_mutation_choice, step};

const DT: f32 = 1.0 / 60.0;
const WAVES: [i32; 4] = [14, 20, 28, 30];

#[derive(Clone)]
enum Choice {
    Nothing,
    Card(&'static str),
    Item(u8),
    Relic(&'static str),
    /// Replaces the run's doctrine.
    Doctrine(Option<Tag>),
}

impl Choice {
    fn name(&self) -> String {
        match self {
            Choice::Nothing => "-".into(),
            Choice::Card(k) => format!("card  {k}"),
            Choice::Item(i) => format!("item{} {}{}", ITEMS[*i as usize].tier, ITEMS[*i as usize].key, if ITEMS[*i as usize].cursed { " (cursed)" } else { "" }),
            Choice::Relic(k) => format!("relic {k}"),
            Choice::Doctrine(t) => format!("doctrine {}", t.map_or("none", |t| t.label())),
        }
    }

    /// False when the build already has all of it.
    fn give(&self, s: &mut SimState) -> bool {
        match self {
            Choice::Nothing => true,
            Choice::Card(k) => {
                let room = s.mutations.stacks_of(k) < max_stacks(k);
                if room {
                    apply_mutation_choice(s, k);
                }
                room
            }
            Choice::Item(i) => {
                let room = s.items.stacks(*i) < ITEMS[*i as usize].max_stacks;
                if room {
                    items::change_stacks(s, *i, true);
                }
                room
            }
            Choice::Doctrine(t) => {
                s.families.doctrine = *t;
                true
            }
            Choice::Relic(k) => {
                let room = !has_relic(&s.run_permanent_rewards, k);
                if room {
                    apply_boss_perm_reward(s, k);
                }
                room
            }
        }
    }
}

/// Plays on until `done`; returns seconds of fighting and damage taken as a share of the hull.
fn play(s: &mut SimState, pick: &mut usize, done: &dyn Fn(&SimState) -> bool, limit: usize) -> (f32, f32) {
    let (mut seconds, mut hurt) = (0.0, 0.0);
    for frame in 0..limit {
        bot::settle(s, pick);
        if done(s) || s.game_over {
            break;
        }
        let input = bot::bot_input(s, frame);
        let active = s.wave_active;
        for e in step(s, &input, DT) {
            if let SimEvent::DamageResolved(hit) = e {
                if hit.target == DamageTarget::Player {
                    hurt += (hit.health_damage + hit.shield_damage) as f32 / s.player.max_hp.max(1) as f32;
                }
            }
        }
        if active {
            seconds += DT;
        }
    }
    (seconds, hurt)
}

/// Runs `job` for every index on all cores.
fn spread<T: Send>(jobs: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let out = Mutex::new(Vec::with_capacity(jobs));
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get().saturating_sub(2).max(2));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= jobs {
                    return;
                }
                let r = job(i);
                out.lock().unwrap().push((i, r));
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

fn choices(seeds: usize) {
    let starts: Vec<Vec<(SimState, usize)>> = spread(seeds, |i| {
        let mut s = SimState::new(RunSetup { seed: 9_000 + i as u64, view_w: 1280, view_h: 720, ..RunSetup::default() });
        let mut pick = i * 13 + 1;
        WAVES
            .iter()
            .map(|&w| {
                play(&mut s, &mut pick, &|s| s.wave >= w && s.wave_active, 200_000);
                (s.clone(), pick)
            })
            .collect()
    });
    let mut list = vec![Choice::Nothing];
    list.extend(TAGS.map(|t| Choice::Doctrine(Some(t))));
    list.push(Choice::Doctrine(None));
    list.extend(MUTATIONS.iter().chain(CORES).map(|m| Choice::Card(m.key)));
    list.extend(EVOLUTIONS.iter().map(|e| Choice::Card(e.def.key)));
    list.extend(relic_rewards().map(|r| Choice::Relic(r.key)));
    list.extend((0..ITEMS.len() as u8).map(Choice::Item));

    let jobs = list.len() * seeds;
    let results: Vec<Vec<Option<(f32, f32)>>> = spread(jobs, |j| {
        let (choice, seed) = (&list[j / seeds], j % seeds);
        starts[seed]
            .iter()
            .map(|(start, pick)| {
                let mut s = start.clone();
                let mut pick = *pick;
                let wave = s.wave;
                choice.give(&mut s).then(|| play(&mut s, &mut pick, &|s| s.wave > wave || !s.wave_active, 60 * 150))
            })
            .collect()
    });
    // Paired with the same seed and wave without the choice: geometric mean of the ratios.
    let base = &results[..seeds];
    let mut rows = Vec::new();
    for (c, choice) in list.iter().enumerate().skip(1) {
        let mut wave = (0.0f32, 0);
        let mut boss = (0.0f32, 0);
        let mut hurt = (0.0f32, 0.0f32);
        for seed in 0..seeds {
            for w in 0..WAVES.len() {
                let (Some(a), Some(b)) = (results[c * seeds + seed][w], base[seed][w]) else { continue };
                let gain = (b.0.max(0.5) / a.0.max(0.5)).ln();
                let side = if WAVES[w] % 5 == 0 { &mut boss } else { &mut wave };
                side.0 += gain;
                side.1 += 1;
                hurt.0 += a.1;
                hurt.1 += b.1;
            }
        }
        let pct = |(sum, n): (f32, i32)| if n == 0 { 0.0 } else { ((sum / n as f32).exp() - 1.0) * 100.0 };
        rows.push((choice.name(), pct(wave), pct(boss), (hurt.0 / hurt.1.max(0.01) - 1.0) * 100.0, wave.1 + boss.1));
    }
    rows.sort_by(|a, b| (b.1 + b.2 * 1.5).total_cmp(&(a.1 + a.2 * 1.5)));
    println!("{:<34} {:>10} {:>10} {:>12}  n", "one more of", "waves", "bosses", "damage taken");
    for (name, wave, boss, hurt, n) in rows {
        println!("{name:<34} {wave:>+9.0}% {boss:>+9.0}% {hurt:>+11.0}%  {n}");
    }
}

fn ships(seeds: usize) {
    use plouto_rs::sim::ships::SHIPS;
    let list: Vec<(usize, usize)> = (0..SHIPS.len()).flat_map(|a| (0..4).map(move |b| (a, b))).collect();
    let runs = spread(list.len() * seeds, |j| {
        let (ship, variant) = list[j / seeds];
        let mut s = SimState::new(RunSetup {
            seed: 9_000 + (j % seeds) as u64,
            view_w: 1280,
            view_h: 720,
            ship_id: SHIPS[ship].id.to_string(),
            variant_id: SHIPS[ship].variants[variant].id.to_string(),
            ..RunSetup::default()
        });
        let mut pick = (j % seeds) * 13 + 1;
        let mut by_stage = BTreeMap::new();
        for w in [10, 20, 30] {
            by_stage.insert(w, play(&mut s, &mut pick, &|s| s.wave > w, 60 * 1500));
        }
        by_stage
    });
    println!("seconds of fighting and hulls lost, by stage\n{:<26} {:>14} {:>14} {:>14}", "ship", "1-10", "11-20", "21-30");
    for (l, &(ship, variant)) in list.iter().enumerate() {
        let mine = &runs[l * seeds..(l + 1) * seeds];
        let cell = |w: i32| {
            let mut t: Vec<f32> = mine.iter().map(|r| r[&w].0).collect();
            t.sort_by(f32::total_cmp);
            let h = mine.iter().map(|r| r[&w].1).sum::<f32>() / seeds as f32;
            format!("{:>5.0}s {:>5.1}h", t[t.len() / 2], h)
        };
        println!("{:<26} {:>14} {:>14} {:>14}", format!("{} {}", SHIPS[ship].id, SHIPS[ship].variants[variant].id), cell(10), cell(20), cell(30));
    }
}

/// Runs that build toward one family against runs that pick at random.
fn focus(seeds: usize) {
    let kinds: Vec<Option<Tag>> = std::iter::once(None).chain(TAGS.map(Some)).collect();
    let runs = spread(kinds.len() * seeds, |j| {
        bot::PREFER.set(kinds[j / seeds]);
        let mut s = SimState::new(RunSetup { seed: 9_000 + (j % seeds) as u64, view_w: 1280, view_h: 720, ..RunSetup::default() });
        let mut pick = (j % seeds) * 13 + 1;
        let mut doctrine_wave = 0;
        let cells: Vec<(f32, f32)> = [10, 20, 30, 40]
            .iter()
            .map(|&w| {
                let cell = play(&mut s, &mut pick, &|s| s.wave > w || s.victory_pending, 60 * 1500);
                if doctrine_wave == 0 && s.families.doctrine.is_some() {
                    doctrine_wave = w;
                }
                cell
            })
            .collect();
        bot::PREFER.set(None);
        (cells, s.families.doctrine.map_or("-", |t| t.label()), doctrine_wave)
    });
    println!("{:<10} {:>14} {:>14} {:>14} {:>14}  doctrines", "builds", "1-10", "11-20", "21-30", "31-40");
    for (k, kind) in kinds.iter().enumerate() {
        let mine = &runs[k * seeds..(k + 1) * seeds];
        let cell = |i: usize| {
            let mut t: Vec<f32> = mine.iter().map(|r| r.0[i].0).collect();
            t.sort_by(f32::total_cmp);
            format!("{:>5.0}s {:>5.1}h", t[t.len() / 2], mine.iter().map(|r| r.0[i].1).sum::<f32>() / seeds as f32)
        };
        let mut names: BTreeMap<&str, usize> = BTreeMap::new();
        mine.iter().for_each(|r| *names.entry(r.1).or_default() += 1);
        println!("{:<10} {:>14} {:>14} {:>14} {:>14}  {names:?}", kind.map_or("random", |t| t.label()), cell(0), cell(1), cell(2), cell(3));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "focus") {
        focus(args.get(1).and_then(|a| a.parse().ok()).unwrap_or(8));
    } else if args.first().is_some_and(|a| a == "ships") {
        ships(args.get(1).and_then(|a| a.parse().ok()).unwrap_or(8));
    } else {
        choices(args.first().and_then(|a| a.parse().ok()).unwrap_or(12));
    }
}
