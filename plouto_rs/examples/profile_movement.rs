//! Movement check: how enemies travel and where they stand around the player.
//! Usage: profile_movement [seeds] [trail.csv]
//! The optional file gets one line per enemy every 6 steps of a few waves, for plotting trails.
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::fmt::Write as _;

use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::state::{RunSetup, SimInput, SimState};
use plouto_rs::sim::step::step;

const DT: f32 = 1.0 / 60.0;
const WAVES: [i32; 8] = [3, 6, 9, 12, 14, 18, 23, 28];
/// Player styles: circling, standing still, and long straight runs.
const STYLES: [&str; 3] = ["circling", "still", "running"];

#[derive(Default, Clone, Copy)]
struct Tally {
    samples: f64,
    beeline: f64,
    sectors: f64,
    gap: f64,
    frames: f64,
    wobble: f64,
    moving: f64,
    near: f64,
    taken: f64,
    seconds: f64,
}

fn style_input(state: &SimState, frame: usize, style: &str) -> SimInput {
    let mut input = bot_input(state, frame);
    input.dash_pressed = false;
    input.ultra_pressed = false;
    // Enemies stay alive, so positions are measured over the same time everywhere.
    input.fire_held = false;
    input.move_dir = match style {
        "still" => Vec2::ZERO,
        "running" => {
            let leg = (frame / 150) as f32;
            let to_centre = -state.player.pos.normalized();
            let away = Vec2::new((leg * 2.4).cos(), (leg * 2.4).sin());
            if state.player.pos.length() > state.room_radius * 0.6 { to_centre } else { away }
        }
        _ => input.move_dir,
    };
    input
}

fn run(seed: u64, wave: i32, style: &str, mut trail: Option<&mut String>) -> Tally {
    let mut state = SimState::new(RunSetup { seed, view_w: 1280, view_h: 720, auto_shoot: false, ..RunSetup::default() });
    state.wave = wave;
    let mut t = Tally::default();
    let mut last_turn: BTreeMap<u64, (Vec2, f32)> = BTreeMap::new();
    for frame in 0..(17.0 / DT) as usize {
        let before = state.player.max_hp;
        state.player.hp = before;
        let input = style_input(&state, frame, style);
        step(&mut state, &input, DT);
        t.taken += (before - state.player.hp).max(0) as f64;
        t.seconds += DT as f64;
        if !state.wave_active {
            continue;
        }
        let player = state.player.pos;
        let mut angles: Vec<f32> = Vec::new();
        for e in state.enemies.iter().filter(|e| e.hp > 0 && e.behavior != "egg_sac") {
            let to = player - e.pos;
            let (d, v) = (to.length(), e.vel.length());
            angles.push((-to.y).atan2(-to.x));
            if let (Some(csv), 0) = (trail.as_deref_mut(), frame % 6) {
                let _ = writeln!(csv, "{style},{wave},{frame},{},{},{:.1},{:.1},{:.1},{:.1}", e.id, e.behavior, e.pos.x, e.pos.y, player.x, player.y);
            }
            t.near += f64::from(d < 330.0);
            // Attacks are meant to go straight; this measures travel between them.
            let committed = v > e.speed * 1.45 || v < 8.0;
            if !committed && d > 170.0 {
                t.samples += 1.0;
                t.beeline += f64::from(e.vel.dot(to) / (v * d) > 0.92);
            }
            if v >= 8.0 {
                let dir = e.vel * (1.0 / v);
                if let Some((old, turn)) = last_turn.get(&e.id).copied() {
                    let now = (old.x * dir.y - old.y * dir.x).atan2(old.dot(dir));
                    t.moving += 1.0;
                    // A wobble is a turn that flips direction from one step to the next.
                    t.wobble += f64::from(now * turn < 0.0 && now.abs().min(turn.abs()) > 0.02);
                    last_turn.insert(e.id, (dir, now));
                } else {
                    last_turn.insert(e.id, (dir, 0.0));
                }
            }
        }
        if angles.len() >= 3 && frame % 6 == 0 {
            angles.sort_by(f32::total_cmp);
            let mut gap = angles[0] + TAU - angles[angles.len() - 1];
            for pair in angles.windows(2) {
                gap = gap.max(pair[1] - pair[0]);
            }
            let mut used = [false; 8];
            angles.iter().for_each(|a| used[(((a + PI) / TAU * 8.0) as usize).min(7)] = true);
            t.frames += 1.0;
            t.gap += gap.to_degrees() as f64;
            t.sectors += used.iter().filter(|u| **u).count() as f64;
        }
    }
    t
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seeds: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(6);
    if let Some(path) = args.next() {
        let mut csv = String::new();
        for style in STYLES {
            for wave in [3, 9, 14, 23] {
                run(11, wave, style, Some(&mut csv));
            }
        }
        std::fs::write(path, csv).unwrap();
    }
    println!("player    wave  straight at player  sides held (of 8)  widest gap  wobbles/s  within 330  damage/s");
    for style in STYLES {
        for wave in WAVES {
            let parts: Vec<Tally> = std::thread::scope(|scope| {
                let jobs: Vec<_> = (0..seeds).map(|s| scope.spawn(move || run(100 + s, wave, style, None))).collect();
                jobs.into_iter().map(|j| j.join().unwrap()).collect()
            });
            let sum = |f: fn(&Tally) -> f64| parts.iter().map(f).sum::<f64>();
            println!(
                "{style:<9} {wave:>3}  {:>16.0}%  {:>17.1}  {:>8.0}\u{b0}  {:>9.2}  {:>9.0}%  {:>8.1}",
                100.0 * sum(|t| t.beeline) / sum(|t| t.samples).max(1.0),
                sum(|t| t.sectors) / sum(|t| t.frames).max(1.0),
                sum(|t| t.gap) / sum(|t| t.frames).max(1.0),
                60.0 * sum(|t| t.wobble) / sum(|t| t.moving).max(1.0),
                100.0 * sum(|t| t.near) / sum(|t| t.moving).max(1.0),
                sum(|t| t.taken) / sum(|t| t.seconds).max(1.0),
            );
        }
    }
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
