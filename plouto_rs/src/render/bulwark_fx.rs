//! The Sentinel's shield: a curved wall of hexagon panes standing on the arc that stops shots.
//! It dims as it weakens, cracks spread across it, and it flashes when struck.

use crate::render::sdf::{linear_rgba, linear_rgba_f, mix_rgb, SdfBatch};
use crate::sim::bulwark::{self, ARC_HALF, ARC_RADIUS};
use crate::sim::config::{ISO_SCALE_X, ISO_SCALE_Y};
use crate::render::vfx::CometStyle;
use crate::sim::enemy::{Enemy, EnemySubState};
use crate::sim::math::Vec2;

/// Panes across the arc and up the wall.
const COLS: i32 = 6;
const ROWS: i32 = 3;
/// Screen height of the wall in pixels.
const HEIGHT: f32 = 40.0;

struct Wall {
    centre: [f32; 2],
    facing: f32,
    /// Screen direction the wall faces.
    push: (f32, f32),
}

impl Wall {
    /// `u` runs -1..1 across the arc and `v` 0..1 up the wall.
    fn at(&self, u: f32, v: f32) -> [f32; 2] {
        let a = self.facing + u.clamp(-1.0, 1.0) * ARC_HALF;
        let (s, c) = a.sin_cos();
        // The same isometric projection as the ground, so the wall sits on the blocking arc.
        let x = (c - s) * ARC_RADIUS * ISO_SCALE_X;
        let y = (c + s) * ARC_RADIUS * ISO_SCALE_Y;
        // The top edge dips toward the ends, which rounds the silhouette.
        let h = HEIGHT * (1.0 - 0.22 * u * u);
        // Screen y points up in the world pass, so height adds.
        [self.centre[0] + x, self.centre[1] + y + v * h]
    }
}

/// True when the wall stands farther from the camera than its carrier and is drawn first.
pub(crate) fn behind_carrier(e: &Enemy) -> bool {
    e.bulwark.facing.sin() + e.bulwark.facing.cos() > 0.0
}

/// Draws the shield of one Sentinel. `centre` is the ground point under it on screen.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    e: &Enemy,
    centre: [f32; 2],
    time: f32,
    colorblind: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let b = &e.bulwark;
    if !bulwark::carries_shield(e.role) || b.max <= 0 {
        return;
    }
    let tint = crate::sim::config::enemy_color("sentinel", colorblind);
    let (fs, fc) = b.facing.sin_cos();
    let push = Vec2::new((fc - fs) * ISO_SCALE_X, (fc + fs) * ISO_SCALE_Y);
    let len = (push.x * push.x + push.y * push.y).sqrt().max(1e-3);
    let wall = Wall { centre, facing: b.facing, push: (push.x / len, push.y / len) };
    let seed = (e.id % 83) as f32 / 83.0;

    if !bulwark::is_up(e) {
        // Lowered or reforming: only the emitters' faint foot line, which fills as it returns.
        let back = if b.down > 0.0 { 1.0 - b.down / bulwark::REFORM_S } else { 0.6 };
        for i in 0..8 {
            let u0 = -1.0 + i as f32 * 0.25;
            if (i as f32 + 0.5) / 8.0 <= back {
                add.energy_beam(wall.at(u0, 0.0), wall.at(u0 + 0.2, 0.0), 1.6, 0.45, time, seed, linear_rgba_f(tint, 0.7, 1.0));
            }
        }
        return;
    }

    let health = (b.hp as f32 / b.max as f32).clamp(0.0, 1.0);
    let flash = b.flash.clamp(0.0, 1.0);
    let planted = if b.plant > 0.0 { 1.0 } else { 0.0 };
    // Weak shields shift toward a warning white-rose and flicker.
    let weak = (1.0 - health * 1.6).clamp(0.0, 1.0);
    let body = mix_rgb(mix_rgb(tint, [255, 120, 170], weak * 0.75), [255, 255, 255], flash * 0.55);
    let flicker = 1.0 - weak * 0.25 * (0.5 + 0.5 * (time * 23.0 + seed * 9.0).sin());
    let strength = (0.55 + 0.45 * health + planted * 0.12) * flicker;

    let clear = if behind_carrier(e) { 1.0 } else { 0.5 };
    // A bash is announced by the wall charging up, and trails as it rushes.
    let charge = match e.ai.sub_state {
        EnemySubState::SentinelBashWindup => {
            1.0 - (e.ai.sub_timer / bulwark::BASH_WINDUP_S).clamp(0.0, 1.0)
        }
        EnemySubState::SentinelBashing => 1.0,
        _ => 0.0,
    };
    let body = mix_rgb(body, [255, 196, 84], charge * 0.85);
    if e.ai.sub_state == EnemySubState::SentinelBashing {
        for u in [-0.85_f32, -0.3, 0.3, 0.85] {
            let head = wall.at(u, 0.5);
            let tail = [head[0] - wall.push.0 * 46.0, head[1] - wall.push.1 * 46.0];
            add.comet(head, tail, 3.4, CometStyle::Spark, time, seed + u, linear_rgba_f(body, 0.9, 1.1));
        }
    }

    // Hexagon panes, pointy top, offset every other row.
    let du = 2.0 / COLS as f32;
    let dv = 1.0 / ROWS as f32;
    for row in 0..ROWS {
        let odd = row % 2;
        for col in 0..COLS - odd {
            let u = -1.0 + du * (col as f32 + 0.5 + odd as f32 * 0.5);
            let v = dv * (row as f32 + 0.5);
            let hex = [
                wall.at(u, v + dv * 0.62),
                wall.at(u + du * 0.46, v + dv * 0.31),
                wall.at(u + du * 0.46, v - dv * 0.31),
                wall.at(u, v - dv * 0.62),
                wall.at(u - du * 0.46, v - dv * 0.31),
                wall.at(u - du * 0.46, v + dv * 0.31),
            ];
            // Each pane catches the light differently; the middle of the wall is brightest.
            let shimmer = 0.5 + 0.5 * (time * 2.2 + u * 3.0 + row as f32 * 1.7).sin();
            // Panes toward the camera stay clear so the craft reads through them.
            let fill = (0.07 + 0.05 * shimmer + 0.07 * u.abs() + flash * 0.22 + charge * 0.12)
                * strength * clear;
            alpha.polygon(&hex, linear_rgba_f(mix_rgb(body, [20, 40, 110], 0.35), fill, 1.0));
            add.polygon(&hex, linear_rgba_f(body, fill * 0.12, 1.0));
            for k in 0..6 {
                let (p, q) = (hex[k], hex[(k + 1) % 6]);
                alpha.line(p[0], p[1], q[0], q[1], 1.2, linear_rgba_f(body, (0.5 + flash * 0.4) * strength * (0.4 + 0.6 * clear), 1.0));
            }
        }
    }

    // Flowing rims along the top and foot, and the two end posts.
    let white = mix_rgb(body, [255, 255, 255], 0.45);
    for i in 0..8 {
        let u0 = -1.0 + i as f32 * 0.25;
        add.energy_beam(wall.at(u0, 1.04), wall.at(u0 + 0.25, 1.04), 2.0, strength, time, seed, linear_rgba_f(white, 0.7, 0.9));
        add.energy_beam(wall.at(u0, -0.02), wall.at(u0 + 0.25, -0.02), 1.5, strength * 0.8, time, seed + 0.4, linear_rgba_f(body, 0.6, 0.85));
    }
    for u in [-1.0_f32, 1.0] {
        add.energy_beam(wall.at(u, -0.02), wall.at(u, 1.04), 1.7, strength, time, seed + u * 0.1, linear_rgba_f(white, 0.65, 0.9));
    }

    // Cracks: more, and longer, as health falls.
    let cracks = if health > 0.75 { 0 } else if health > 0.5 { 1 } else if health > 0.25 { 2 } else { 4 };
    const CRACKS: [[(f32, f32); 4]; 4] = [
        [(-0.30, 0.95), (-0.16, 0.68), (-0.27, 0.45), (-0.10, 0.20)],
        [(0.62, 0.10), (0.44, 0.36), (0.52, 0.58), (0.30, 0.82)],
        [(-0.92, 0.30), (-0.68, 0.46), (-0.60, 0.30), (-0.40, 0.42)],
        [(0.05, 0.02), (0.14, 0.40), (0.00, 0.62), (0.16, 0.98)],
    ];
    for line in CRACKS.iter().take(cracks) {
        for k in 0..3 {
            let (p, q) = (wall.at(line[k].0, line[k].1), wall.at(line[k + 1].0, line[k + 1].1));
            alpha.line(p[0], p[1], q[0], q[1], 2.8, linear_rgba([6, 8, 26], 215, 1.0));
            add.line(p[0] + 1.3, p[1], q[0] + 1.3, q[1], 1.1, linear_rgba([255, 244, 250], 235, 1.5));
        }
        // A short branch off the middle joint.
        let (p, q) = (wall.at(line[1].0, line[1].1), wall.at(line[1].0 + 0.14, line[1].1 + 0.08));
        add.line(p[0], p[1], q[0], q[1], 0.9, linear_rgba([255, 230, 245], 220, 1.3));
    }
    if flash > 0.0 {
        add.star_flash(wall.at(0.0, 0.5), 20.0 * flash + 6.0, 1.0 - flash, 0.4, 0.2, linear_rgba_f(white, flash, 1.2));
    }
}
