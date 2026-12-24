//! Effects of the newer enemies, drawn with the shaded materials in `vfx.rs`.

use std::f32::consts::SQRT_2;

use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::sim::behaviors::VETERAN_WAVE;
use crate::sim::burrower;
use crate::sim::config::{enemy_color, ISO_SCALE_X};
use crate::sim::enemy::{swarm_formation_key, Enemy, EnemyRole, EnemySubState};
use crate::sim::math::Vec2;
use crate::sim::splitter;
use crate::sim::tether;
use crate::sim::state::SimState;

const WARN: [u8; 3] = [255, 92, 72];

pub(crate) struct Fx<'a> {
    pub state: &'a SimState,
    pub time: f32,
    pub still: bool,
    pub to_screen: &'a dyn Fn(Vec2) -> [f32; 2],
    pub alpha: &'a mut SdfBatch,
    pub add: &'a mut SdfBatch,
}

/// Screen radius of a circle of `r` world units on the floor.
fn floor_rx(r: f32) -> f32 {
    r * SQRT_2 * ISO_SCALE_X
}

impl Fx<'_> {
    fn zone(&mut self, at: Vec2, r: f32, progress: f32, color: [u8; 3]) {
        let hot = !self.still && progress > 0.8 && (self.time * 22.0).sin() > 0.0;
        self.alpha.danger_zone(
            (self.to_screen)(at),
            floor_rx(r) / 0.965,
            progress,
            if hot { 1.0 } else { 0.0 },
            if self.still { 0.0 } else { self.time },
            linear_rgba_f(color, 0.92, 1.0),
        );
    }

    /// Broken, glowing floor where something is digging.
    fn crack(&mut self, at: Vec2, size: f32, seed: f32) {
        let c = (self.to_screen)(at);
        let wobble = if self.still { 0.0 } else { self.time * 9.0 };
        self.alpha.scorch(c, 34.0 * size, 0.1, 1.0, seed, linear_rgba_f([255, 150, 70], 0.95, 1.0));
        for arm in 0..5 {
            let mut angle = arm as f32 * 1.2566 + seed * 6.0;
            let mut p = at;
            for seg in 0..3 {
                angle += (seed * 31.0 + (arm * 3 + seg) as f32 * 2.3 + wobble.sin() * 0.3).sin() * 0.9;
                let q = p + Vec2::new(angle.cos(), angle.sin()) * (17.0 - seg as f32 * 3.0) * size;
                let (a, b) = ((self.to_screen)(p), (self.to_screen)(q));
                let w = 5.5 - seg as f32 * 1.5;
                self.alpha.line(a[0], a[1], b[0], b[1], w, linear_rgba_f([10, 5, 4], 0.92, 1.0));
                self.add.line(a[0], a[1], b[0], b[1], w * 0.3, linear_rgba_f([255, 150, 70], 0.9, 1.3));
                p = q;
            }
        }
    }

    /// Flowing beam between two floor points, lifted to hull height.
    fn beam(&mut self, a: Vec2, b: Vec2, width: f32, strength: f32, color: [u8; 3], seed: f32) {
        let (mut p, mut q) = ((self.to_screen)(a), (self.to_screen)(b));
        p[1] += 8.0;
        q[1] += 8.0;
        let time = if self.still { 0.0 } else { self.time };
        self.add.energy_beam(p, q, width, strength, time, seed, linear_rgba_f(color, 0.85, 1.0));
    }
}

/// The marked ally of a Conductor burns gold, whatever it is.
fn led_glow(fx: &mut Fx<'_>, e: &Enemy) {
    let at = (fx.to_screen)(e.pos);
    let time = if fx.still { 0.0 } else { fx.time };
    let seed = (e.id % 61) as f32 / 61.0;
    let gold = linear_rgba_f([255, 214, 110], 0.75, 1.2);
    fx.add.flame([at[0], at[1] - 8.0], e.radius * 1.3, e.radius * 3.0, 0.8, time, seed, gold);
}

/// Late-wave Chasers, Flyers, Bombers and Swarmers wear a gold chevron; it burns while they are
/// on the second step of an attack.
fn veteran_mark(fx: &mut Fx<'_>, e: &Enemy, seed: f32) {
    let veteran = fx.state.wave >= VETERAN_WAVE
        && matches!(e.role, EnemyRole::Chaser | EnemyRole::Flyer | EnemyRole::Bomber | EnemyRole::Swarm);
    if !veteran {
        return;
    }
    let second = e.ai.encore > 0
        || (e.role == EnemyRole::Swarm
            && fx.state.swarm_brain.as_ref().is_some_and(|b| b.rebound[swarm_formation_key(e).0]));
    let at = (fx.to_screen)(e.pos);
    let time = if fx.still { 0.0 } else { fx.time };
    let k = if e.role == EnemyRole::Swarm { 0.65 } else { 1.0 };
    let top = [at[0], at[1] + 8.0 + e.radius * 2.0];
    let color = if second { [255, 248, 228] } else { [255, 196, 84] };
    let width = if second { 2.8 } else { 1.8 };
    for side in [-1.0_f32, 1.0] {
        let end = [top[0] + side * 9.0 * k, top[1] - 5.0 * k];
        fx.add.energy_beam(top, end, width * k, 1.0, time, seed, linear_rgba_f(color, 0.95, 1.2));
    }
    if second {
        fx.add.star_flash(top, 11.0 * k, 0.3, time * 6.0, 0.0, linear_rgba_f(color, 0.9, 1.3));
    }
}

/// Everything one enemy adds to the picture. Called once, before its model.
pub(crate) fn draw(fx: &mut Fx<'_>, e: &Enemy) {
    let colorblind = fx.state.runtime.colorblind_palette;
    let tint = enemy_color(e.role.key(), colorblind);
    let seed = (e.id % 83) as f32 / 83.0;
    if e.baton.led {
        led_glow(fx, e);
    }
    veteran_mark(fx, e, seed);
    match e.role {
        EnemyRole::Splitter => match e.ai.sub_state {
            EnemySubState::SplitterWindup => {
                let p = 1.0 - e.ai.sub_timer / splitter::SLAM_WINDUP_S;
                fx.zone(e.pos, splitter::SLAM_RADIUS, p, WARN);
            }
            EnemySubState::SplitterSlam => {
                let at = (fx.to_screen)(e.pos);
                let p = 1.0 - (e.ai.sub_timer / 0.18).clamp(0.0, 1.0);
                let rx = floor_rx(splitter::SLAM_RADIUS) * (0.5 + 0.5 * p);
                fx.add.blast_ring(at, rx, p * 0.6, 0.11, seed, linear_rgba_f(tint, 1.0, 1.4));
            }
            _ => {}
        },
        EnemyRole::Shard if splitter::can_rejoin(e) => {
            if e.brood.joining > 0.0 {
                fx.beam(e.pos, e.brood.meet, 3.2, 1.0, tint, seed);
                let at = (fx.to_screen)(e.brood.meet);
                let time = if fx.still { 0.0 } else { fx.time };
                fx.add.vortex(at, floor_rx(22.0), 3.0, time, linear_rgba_f(tint, 0.5, 1.0));
            } else if e.brood.age > splitter::REJOIN_AFTER_S - 1.6 {
                // They are about to find each other: faint strands to the next sibling.
                let next = fx
                    .state
                    .enemies
                    .iter()
                    .filter(|o| splitter::can_rejoin(o) && o.brood.id == e.brood.id && o.id > e.id)
                    .min_by_key(|o| o.id)
                    .map(|o| o.pos);
                if let Some(next) = next {
                    let on = if fx.still { 1.0 } else { 0.6 + 0.4 * (fx.time * 14.0).sin() };
                    fx.beam(e.pos, next, 1.6, 0.55 * on, mix_rgb(tint, [255, 255, 255], 0.3), seed);
                }
            }
        }
        EnemyRole::Burrower => {
            let buried = e.is_buried();
            if e.ai.sub_state == EnemySubState::BurrowMark {
                let p = 1.0 - e.ai.sub_timer / burrower::MARK_S;
                fx.crack(e.pos, 1.2, seed);
                fx.zone(e.pos, burrower::ERUPT_RADIUS, p, WARN);
            } else if buried {
                fx.crack(e.pos, 0.85, seed);
            } else if e.ai.sub_state == EnemySubState::BurrowDig {
                fx.crack(e.pos, 1.0 - e.ai.sub_timer / burrower::DIG_S, seed);
            } else if e.is_stunned(fx.state.time) {
                // Dazed on the surface: stars turning over its back.
                let at = (fx.to_screen)(e.pos);
                let turn = if fx.still { 0.0 } else { fx.time * 4.0 };
                for i in 0..3 {
                    let a = turn + i as f32 * 2.094;
                    let p = [at[0] + a.cos() * 18.0, at[1] + 30.0 + a.sin() * 6.0];
                    fx.add.star_flash(p, 7.0, 0.25, a, 0.0, linear_rgba_f([255, 226, 140], 0.95, 1.2));
                }
            }
        }
        EnemyRole::Harvester => {
            // A tractor thread to the pickup it wants, and a glint for each one aboard.
            if let (Some(to), true) = (e.haul.after, e.haul.flee <= 0.0) {
                if e.haul.cargo.len() < crate::sim::harvester::HOLD {
                    fx.beam(e.pos, to, 1.2, 0.35, tint, seed);
                }
            }
            let at = (fx.to_screen)(e.pos);
            let turn = if fx.still { 0.0 } else { fx.time * 2.6 };
            for (i, p) in e.haul.cargo.iter().enumerate() {
                let a = turn + i as f32 * 2.094;
                let q = [at[0] + a.cos() * 24.0, at[1] + 18.0 + a.sin() * 9.0];
                let col = crate::sim::config::powerup_color(&p.kind);
                fx.add.star_flash(q, 9.0, 0.2, a, 0.0, linear_rgba_f(col, 0.95, 1.2));
            }
        }
        EnemyRole::Conductor => {
            if let Some(o) = fx.state.enemies.iter().find(|o| o.id == e.baton.target && o.baton.led) {
                let (a, b) = (e.pos, o.pos);
                fx.beam(a, b, 1.8, 0.6, tint, seed);
                // Beats travel down the line toward the ally.
                for k in 0..3 {
                    let t = if fx.still { 0.0 } else { fx.time * 1.3 };
                    let u = (t + k as f32 / 3.0).fract();
                    let mut p = (fx.to_screen)(a + (b - a) * u);
                    p[1] += 8.0;
                    fx.add.star_flash(p, 6.0, 0.3, 0.8, 0.0, linear_rgba_f([255, 248, 214], 0.9, 1.3));
                }
            }
            if e.ai.sub_state == EnemySubState::ConductorWindup {
                let p = 1.0 - e.ai.sub_timer / crate::sim::conductor::NOTE_WINDUP_S;
                let at = (fx.to_screen)(e.pos);
                let time = if fx.still { 0.0 } else { fx.time };
                fx.add.sigil(at, floor_rx(34.0), p, false, time, linear_rgba_f(tint, 0.8, 1.2));
            }
        }
        EnemyRole::Tether => {
            if e.twin.enrage > 0.0 {
                let at = (fx.to_screen)(e.pos);
                let time = if fx.still { 0.0 } else { fx.time };
                let hot = linear_rgba_f([255, 110, 70], 0.9, 1.3);
                for i in 0..3 {
                    let a = time * 7.0 + i as f32 * 2.1 + seed * 6.0;
                    let p = [at[0] + a.cos() * 22.0, at[1] + 8.0 + a.sin() * 13.0];
                    let q = [at[0] + (a + 1.4).cos() * 20.0, at[1] + 8.0 + (a + 1.4).sin() * 12.0];
                    fx.add.lightning(p, q, 2.2, 0.2, time, seed + i as f32 * 0.2, hot);
                }
            }
            // The leader draws the pair's beam.
            if e.twin.partner <= e.id {
                return;
            }
            let Some(o) = fx.state.enemies.iter().find(|o| o.id == e.twin.partner) else { return };
            let (a, b) = (e.pos, o.pos);
            if (a - b).length() > tether::MAX_SPAN {
                return;
            }
            match e.ai.sub_state {
                EnemySubState::TetherWindup if e.twin.laid => {
                    // Where the beam is now, and where it will end.
                    let p = 1.0 - e.ai.sub_timer / tether::WINDUP_S;
                    fx.beam(a, b, 2.0 + 2.0 * p, 0.35 + 0.4 * p, WARN, seed);
                    let (ea, eb) = (tether::path_point(e, 0.0), tether::path_point(o, 0.0));
                    for k in 0..7 {
                        let at = |t: f32| ea + (eb - ea) * t;
                        let u = k as f32 / 7.0;
                        fx.beam(at(u), at(u + 0.07), 2.0, 0.3 + 0.5 * p, WARN, seed + u);
                    }
                    fx.zone(ea, 20.0, p, WARN);
                    fx.zone(eb, 20.0, p, WARN);
                }
                EnemySubState::TetherSweep => {
                    let hot = mix_rgb(tint, [255, 120, 90], 0.45);
                    fx.beam(a, b, 6.0, 0.75, hot, seed);
                    fx.beam(a, b, 2.0, 0.7, [255, 232, 220], seed + 0.3);
                }
                _ => fx.beam(a, b, 1.2, 0.22, tint, seed),
            }
        }
        _ => {}
    }
}
