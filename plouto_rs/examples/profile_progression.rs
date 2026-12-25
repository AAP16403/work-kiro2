//! Balance check: full runs by a simple bot that picks cards at random. Prints how strong the player
//! is, how long waves and bosses last, and how much damage the bot takes.
//! Usage: profile_progression [seeds] [difficulty]
use std::collections::BTreeMap;

use plouto_rs::sim::intermission::Stop;
use plouto_rs::sim::items::{Tag, ITEMS};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::mutations::mutation_def;
use plouto_rs::sim::shop;
use plouto_rs::sim::state::{DamageTarget, RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::{apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, step};

const DT: f32 = 1.0 / 60.0;
const LAST_WAVE: i32 = 40;

#[derive(Default, Clone)]
struct WaveRow {
    seconds: f32,
    level: i32,
    power: f32,
    dps: f32,
    hull: i32,
    taken: i32,
    doctrine: Option<&'static str>,
    points: u32,
    /// Health taken off enemies by source.
    dealt: BTreeMap<&'static str, i64>,
    /// Damage and hits by source.
    sources: BTreeMap<&'static str, (i32, i32)>,
    boss: Option<(String, i32)>,
    /// At a shop that followed this wave: scrap on arrival, things bought, median price.
    shop: Option<(i32, i32, i32)>,
}

thread_local! {
    /// Family this thread's bot builds toward. `None` picks at random.
    pub static PREFER: std::cell::Cell<Option<Tag>> = const { std::cell::Cell::new(None) };
}

fn offer_family(offer: &shop::Offer) -> Option<Tag> {
    match offer {
        shop::Offer::Item(i) => ITEMS[*i as usize].tags.first().copied(),
        shop::Offer::Upgrade(k) => mutation_def(k).map(|m| m.tag),
        shop::Offer::Relic(k) => plouto_rs::sim::families::relic_family(k),
        _ => None,
    }
}

/// Shops like a casual player: random affordable offers until nothing fits.
fn visit_shop(state: &mut SimState, pick: &mut usize) -> (i32, i32, i32) {
    let scrap = state.items.scrap;
    let mut prices: Vec<i32> = state.shop.slots.iter().map(|s| s.price).collect();
    prices.sort_unstable();
    let mut bought = 0;
    loop {
        let open: Vec<usize> = (0..shop::SLOTS).filter(|&i| shop::can_buy(state, i)).collect();
        if open.is_empty() {
            break;
        }
        *pick = pick.wrapping_mul(31).wrapping_add(17) % 1_000_003;
        let wanted = PREFER.get().and_then(|f| {
            open.iter().copied().find(|&i| offer_family(&state.shop.slots[i].offer) == Some(f))
        });
        shop::buy(state, wanted.unwrap_or(open[*pick % open.len()]));
        bought += 1;
    }
    (scrap, bought, prices[prices.len() / 2])
}

/// Tops up the hull, since the bot measures damage instead of dying, and answers every open choice
/// at random. Returns what it bought if a shop was open.
pub fn settle(state: &mut SimState, pick: &mut usize) -> Option<(i32, i32, i32)> {
    state.player.hp = state.player.max_hp.max(400);
    if let Some(offer) = state.pending_boss_reward.clone() {
        *pick += 1;
        if let Some(t) = offer.temp_options.get(*pick % offer.temp_options.len().max(1)) {
            apply_boss_temp_reward(state, t.key, t.duration);
        }
        if let Some(p) = offer.perm_options.get(*pick % offer.perm_options.len().max(1)) {
            apply_boss_perm_reward(state, p.key);
        }
    }
    if let Some(offer) = state.pending_mutation_offer.clone() {
        *pick += 1;
        let evolution = offer.options.iter().find(|m| m.key.starts_with("evo_"));
        let wanted = offer.options.iter().find(|m| PREFER.get() == Some(m.tag));
        let card = evolution.or(wanted).unwrap_or(&offer.options[*pick * 7 % offer.options.len()]);
        apply_mutation_choice(state, card.key);
    }
    let visit = (state.pending_stop == Some(Stop::Shop)).then(|| visit_shop(state, pick));
    plouto_rs::sim::sectors::answer_stop(state);
    visit
}

fn run(seed: u64, difficulty: &str) -> BTreeMap<i32, WaveRow> {
    let mut state = SimState::new(RunSetup {
        seed,
        difficulty: difficulty.to_string(),
        view_w: 1280,
        view_h: 720,
        ..RunSetup::default()
    });
    let mut rows: BTreeMap<i32, WaveRow> = BTreeMap::new();
    let mut pick = seed as usize;
    for frame in 0..120_000 {
        if state.wave > LAST_WAVE {
            break;
        }
        let visit = settle(&mut state, &mut pick);
        if let Some(visit) = visit {
            rows.entry(state.wave - 1).or_default().shop = Some(visit);
        }
        let wave = state.wave;
        let was_active = state.wave_active;
        let input = bot_input(&state, frame);
        let events = step(&mut state, &input, DT);
        let row = rows.entry(wave).or_default();
        if state.wave_active {
            if !was_active {
                let sheet = state.stat_sheet();
                row.level = state.level;
                row.power = state.player_power();
                row.dps = sheet.gun_dps;
                row.hull = state.player.max_hp;
                row.doctrine = state.families.doctrine.map(|t| t.label());
                row.points = state.families.all_points().into_iter().max().unwrap_or(0);
                row.boss = state
                    .enemies
                    .iter()
                    .find(|e| e.is_boss())
                    .map(|b| (b.behavior.clone(), b.max_hp));
            }
            row.seconds += DT;
            // A wave this long means an enemy nobody can reach.
            if (row.seconds / 60.0).floor() != ((row.seconds - DT) / 60.0).floor() && row.seconds > 170.0 {
                let left: Vec<_> = state.enemies.iter().map(|e| (&e.behavior, e.hp, e.max_hp, e.pos, e.ai.phase.clone())).collect();
                eprintln!("STUCK seed {seed} wave {wave} {:.0}s {} player {:?} {left:?}", row.seconds, state.map_type, state.player.pos);
            }
        }
        for event in &events {
            if let SimEvent::DamageResolved(hit) = event {
                if matches!(hit.target, DamageTarget::Enemy(_)) {
                    *row.dealt.entry(hit.source).or_default() += i64::from(hit.health_damage);
                }
                if hit.target == DamageTarget::Player {
                    let damage = hit.health_damage + hit.shield_damage;
                    row.taken += damage;
                    if damage > 0 {
                        let from = row.sources.entry(hit.source).or_default();
                        from.0 += damage;
                        from.1 += 1;
                    }
                }
            }
        }
        if state.game_over {
            break;
        }
    }
    rows
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seeds: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(12);
    let difficulty = args.next().unwrap_or_else(|| "normal".to_string());
    let runs: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..seeds)
            .map(|s| scope.spawn({ let d = difficulty.clone(); move || run(7_000 + s, &d) }))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!("{difficulty}, {seeds} runs. Each cell: lowest / middle / highest");
    println!("wave  level        power          gun dps          hull  seconds           damage taken");
    for wave in 1..=LAST_WAVE {
        let rows: Vec<&WaveRow> = runs.iter().filter_map(|r| r.get(&wave)).collect();
        if rows.is_empty() || !(wave % 5 == 0 || wave <= 4 || wave % 5 == 3) {
            continue;
        }
        let spread = |f: &dyn Fn(&WaveRow) -> f32, digits: usize| {
            let mut v: Vec<f32> = rows.iter().map(|r| f(r)).collect();
            v.sort_by(f32::total_cmp);
            format!("{:.digits$}/{:.digits$}/{:.digits$}", v[0], v[v.len() / 2], v[v.len() - 1])
        };
        println!(
            "{wave:>4}  {:<11}  {:<13}  {:<15}  {:>4}  {:<16}  {:<13} {}",
            spread(&|r| r.level as f32, 0),
            spread(&|r| r.power, 0),
            spread(&|r| r.dps, 0),
            rows[rows.len() / 2].hull,
            spread(&|r| r.seconds, 0),
            spread(&|r| r.taken as f32, 0),
            rows[0].boss.as_ref().map_or(String::new(), |(b, hp)| format!("{b} {hp}")),
        );
    }
    doctrine_report(&runs);
    source_report(&runs);
    threat_report(&runs);
    shop_report(&runs);
}

/// When runs settle on a doctrine, and which.
fn doctrine_report(runs: &[BTreeMap<i32, WaveRow>]) {
    let mut first: Vec<(i32, &str)> = runs
        .iter()
        .filter_map(|r| r.iter().find_map(|(w, row)| Some((*w, row.doctrine?))))
        .collect();
    first.sort_unstable();
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    first.iter().for_each(|(_, k)| *kinds.entry(k).or_default() += 1);
    let wave = |q: usize| first.get(first.len() * q / 4).map_or(0, |f| f.0);
    println!("\ndoctrine in {} of {} runs, at wave {} / {} / {}: {kinds:?}", first.len(), runs.len(), wave(1), wave(2), wave(3));
    for w in [10, 20, 30, 40] {
        let mut p: Vec<u32> = runs.iter().filter_map(|r| Some(r.get(&w)?.points)).collect();
        p.sort_unstable();
        if !p.is_empty() {
            println!("  most points in one family at wave {w}: {} / {} / {}", p[0], p[p.len() / 2], p[p.len() - 1]);
        }
    }
}

/// What the bot's damage came from, by stage of the run.
fn source_report(runs: &[BTreeMap<i32, WaveRow>]) {
    println!("\ndamage dealt by source");
    for (from, to) in [(1, 10), (11, 20), (21, 30), (31, 40)] {
        let mut sum: BTreeMap<&str, i64> = BTreeMap::new();
        for (_, row) in runs.iter().flat_map(|r| r.range(from..=to)) {
            for (name, dealt) in &row.dealt {
                *sum.entry(name).or_default() += dealt;
            }
        }
        let all = sum.values().sum::<i64>().max(1) as f32;
        let mut top: Vec<_> = sum.into_iter().collect();
        top.sort_by_key(|(_, v)| -v);
        let top: Vec<String> = top.iter().take(12).map(|(k, v)| format!("{k} {:.0}%", 100.0 * *v as f32 / all)).collect();
        println!("{from:>3}-{to}: {}", top.join(", "));
    }
}

/// How dangerous each wave is: damage taken as a share of the hull, and what dealt it.
fn threat_report(runs: &[BTreeMap<i32, WaveRow>]) {
    println!("\nwave  damage taken, % of hull (middle / upper quarter)   hits   main sources");
    for wave in 1..=LAST_WAVE {
        let rows: Vec<&WaveRow> = runs.iter().filter_map(|r| r.get(&wave)).collect();
        if rows.is_empty() {
            continue;
        }
        let mut share: Vec<f32> = rows.iter().map(|r| 100.0 * r.taken as f32 / r.hull.max(1) as f32).collect();
        share.sort_by(f32::total_cmp);
        let mut from: BTreeMap<&str, (i32, i32)> = BTreeMap::new();
        for (name, (damage, hits)) in rows.iter().flat_map(|r| &r.sources) {
            let e = from.entry(name).or_default();
            e.0 += damage;
            e.1 += hits;
        }
        let hits: i32 = from.values().map(|v| v.1).sum();
        let mut top: Vec<_> = from.into_iter().collect();
        top.sort_by_key(|(_, v)| -v.0);
        let n = rows.len() as i32;
        let top: Vec<String> = top.iter().take(4).map(|(k, v)| format!("{k} {} ({}x{})", v.0 / n, v.1 / n, v.0 / v.1.max(1))).collect();
        println!("{wave:>4}  {:>4.0} / {:>4.0}   {:>3}   {}", share[share.len() / 2], share[share.len() * 3 / 4], hits / n, top.join(", "));
    }
}

fn shop_report(runs: &[BTreeMap<i32, WaveRow>]) {
    println!("\nshop after wave: scrap on arrival / things bought / middle price (middle run)");
    for wave in 1..=LAST_WAVE {
        let mut v: Vec<(i32, i32, i32)> = runs.iter().filter_map(|r| r.get(&wave)?.shop).collect();
        if v.is_empty() {
            continue;
        }
        let mid = |f: &dyn Fn(&(i32, i32, i32)) -> i32| {
            let mut x: Vec<i32> = v.iter().map(f).collect();
            x.sort_unstable();
            x[x.len() / 2]
        };
        println!("{wave:>4}  {:>5}  {:>3}  {:>4}", mid(&|s| s.0), mid(&|s| s.1), mid(&|s| s.2));
        v.clear();
    }
}

pub fn bot_input(state: &SimState, frame: usize) -> SimInput {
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
