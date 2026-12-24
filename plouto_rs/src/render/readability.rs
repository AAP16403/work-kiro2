//! The layer that keeps a fight readable: hostile shots, danger-zone rims and the player's
//! marker, drawn in screen space after everything in the world, so nothing can cover them.
//! Drawing only.

use std::f32::consts::{FRAC_PI_2, SQRT_2, TAU};

use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::sim::burrower;
use crate::sim::config::{ISO_SCALE_X, ISO_SCALE_Y};
use crate::sim::enemy::EnemySubState;
use crate::sim::math::{to_iso_cam, Vec2};
use crate::sim::splitter;
use crate::sim::state::SimState;
use crate::sim::tether;

/// The player's own colour: pure white on a dark edge. No enemy or danger zone uses it, and it
/// reads the same in every palette.
pub const PLAYER_MARK: [u8; 3] = [255, 255, 255];
const EDGE: [u8; 3] = [4, 8, 16];
const WARN: [u8; 3] = [255, 92, 48];
const ASPECT: f32 = ISO_SCALE_Y / ISO_SCALE_X;
/// World distance within which shots and effects can crowd the ship.
const CROWD_REACH: f32 = 130.0;
/// Shots and zone rims are redrawn on top only this close to the ship.
const OVERLAY_REACH: f32 = 260.0;

/// How crowded the space round the ship is: 0 with up to two things near, 1 from four on.
pub fn crowding(state: &SimState, player: Vec2) -> f32 {
    let near = |p: Vec2, extra: f32| {
        (p - player).length_squared() < (CROWD_REACH + extra) * (CROWD_REACH + extra)
    };
    let count = state.enemies.iter().filter(|e| !e.is_dead && e.hp > 0 && near(e.pos, e.radius)).count()
        + state.projectiles.iter().filter(|p| p.owner == "enemy" && near(p.pos, 0.0)).count()
        + state.traps.iter().filter(|t| near(t.pos, t.radius * 0.5)).count()
        + state.boss_meteors.iter().filter(|m| near(m.pos, m.radius * 0.5)).count();
    ((count as f32 - 2.0) / 2.0).clamp(0.0, 1.0)
}

/// Ground ring and hull rim of the player's ship. `ground` is the ship's screen position and
/// `level` runs from 0 (alone) to 1 (crowded).
pub fn player_marker(out: &mut SdfBatch, [x, y]: [f32; 2], level: f32) {
    let level = level.clamp(0.0, 1.0);
    let a = |lo: f32, hi: f32| (lo + (hi - lo) * level).round() as u8;
    let (cy, rx) = (y - 6.0, 39.0);
    let ry = rx * ASPECT;
    // Broken into arcs, so it cannot be mistaken for an enemy's footing ring or a blast. The far
    // side stays open: a line there would cross the hull.
    let span = TAU / 4.0 - 0.5;
    for k in [0, 2, 3] {
        let from = k as f32 * TAU / 4.0 + 0.25 - FRAC_PI_2 * 0.5;
        out.arc_aspect(x, cy, rx, 5.4 + 1.0 * level, from - 0.04, span + 0.08, ASPECT, linear_rgba(EDGE, a(150.0, 235.0), 1.0));
        out.arc_aspect(x, cy, rx, 2.4 + 0.8 * level, from, span, ASPECT, linear_rgba(PLAYER_MARK, a(165.0, 255.0), 1.0));
    }
    // A thin rim round the hull.
    out.ring(x, y + 5.0, 28.5, 26.0, 3.4, linear_rgba(EDGE, a(30.0, 130.0), 1.0));
    out.ring(x, y + 5.0, 27.0, 24.5, 1.5, linear_rgba(PLAYER_MARK, a(40.0, 150.0), 1.0));
    if level > 0.05 {
        // A small pointer over the ship while it is in a crowd.
        let tip = [x, cy + ry + 30.0];
        let wing = |s: f32| [tip[0] + s * 11.0, tip[1] + 13.0];
        out.triangle([tip[0], tip[1] - 4.0], [tip[0] - 15.0, tip[1] + 16.0], [tip[0] + 15.0, tip[1] + 16.0], linear_rgba(EDGE, (230.0 * level) as u8, 1.0));
        out.triangle(tip, wing(-1.0), wing(1.0), linear_rgba(PLAYER_MARK, (245.0 * level) as u8, 1.0));
    }
}

/// Brackets on the enemy the touch aim assist is shooting at. Not white: that is the ship's own.
const LOCK: [u8; 3] = [120, 255, 170];

pub fn aim_lock(out: &mut SdfBatch, [x, y]: [f32; 2], radius: f32) {
    let r = radius * 1.5 + 10.0;
    for k in 0..4 {
        let from = k as f32 * TAU / 4.0 + TAU / 8.0 - 0.32;
        out.arc_aspect(x, y + 4.0, r, 5.0, from - 0.05, 0.74, 1.0, linear_rgba(EDGE, 200, 1.0));
        out.arc_aspect(x, y + 4.0, r, 2.4, from, 0.64, 1.0, linear_rgba(LOCK, 250, 1.1));
    }
}

/// Redraws the rims of nearby hostile shots and danger zones above every effect.
#[allow(clippy::too_many_arguments)]
pub fn threats(
    out: &mut SdfBatch,
    state: &SimState,
    interp: f32,
    player: Vec2,
    cam: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
) {
    let colorblind = state.runtime.colorblind_palette;
    let tint = |own: [u8; 3]| if colorblind { own } else { mix_rgb(own, WARN, 0.6) };
    let screen = |p: Vec2| {
        let (x, y) = to_iso_cam(p, cam, view_w, view_h, shake);
        [x, y]
    };
    let close = |p: Vec2, r: f32| (p - player).length_squared() < (OVERLAY_REACH + r) * (OVERLAY_REACH + r);

    let zone = |out: &mut SdfBatch, at: Vec2, radius: f32, color: [u8; 3]| {
        if !close(at, radius) {
            return;
        }
        let [x, y] = screen(at);
        let rx = radius * SQRT_2 * ISO_SCALE_X;
        out.ring(x, y, rx, rx * ASPECT, 1.5, linear_rgba(color, 175, 1.0));
    };
    for t in &state.traps {
        let armed = t.t >= t.armed_delay;
        let live = match t.kind.as_str() {
            "slam_warn" | "womb_warn" => !armed,
            "acid_pool" | "molten_pool" | "mine" | "spike" | "spore_pod" | "nexus_stake" => true,
            "slam" | "womb_pulse" | "meteor" => !armed,
            _ => false,
        };
        if live {
            zone(out, t.pos, t.radius, tint([255, 150, 70]));
        }
    }
    for m in &state.boss_meteors {
        zone(out, m.pos, m.radius, tint(m.color));
    }
    for r in state.shock_rings.iter().filter(|r| r.delay <= 0.0 && !r.hit_done) {
        zone(out, r.center, r.radius, tint(r.color));
    }
    for e in state.enemies.iter().filter(|e| !e.is_dead && e.hp > 0) {
        match e.ai.sub_state {
            EnemySubState::SplitterWindup => zone(out, e.pos, splitter::SLAM_RADIUS, WARN),
            EnemySubState::BurrowMark => zone(out, e.pos, burrower::ERUPT_RADIUS, WARN),
            EnemySubState::TetherWindup if e.twin.laid => zone(out, tether::path_point(e, 0.0), 20.0, WARN),
            _ => {}
        }
    }

    for p in state.projectiles.iter().filter(|p| p.owner == "enemy") {
        // Lobbed shells already mark where they land.
        if matches!(p.projectile_type.as_str(), "egg_pod" | "slag_boulder") || !close(p.pos, 0.0) {
            continue;
        }
        let prev = p.prev_pos.unwrap_or(p.pos);
        let [x, y] = screen(prev + (p.pos - prev) * interp);
        out.ring(x, y, 8.6, 8.6, 2.0, linear_rgba(EDGE, 190, 1.0));
        out.ring(x, y, 7.2, 7.2, 1.2, linear_rgba(if colorblind { [255, 196, 60] } else { [255, 118, 92] }, 215, 1.0));
    }
}
