//! World effects of the power system: frost on chilled enemies, the Phase Ward, surge auras, and
//! the Stormcaller, Absolute Zero and Nova Bomb blasts.

use std::borrow::Cow;
use std::f32::consts::{SQRT_2, TAU};

use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::vfx::CometStyle;
use crate::sim::config::{powerup_color, ISO_SCALE_X, ISO_SCALE_Y};
use crate::sim::math::{to_iso_cam, Vec2};
use crate::sim::power::NOVA_RADIUS;
use crate::sim::state::{SimEvent, SimState};

// Event colours the sim uses for these three.
const STORM: [u8; 3] = [175, 170, 255];
const ZERO: [u8; 3] = [190, 240, 255];
const NOVA: [u8; 3] = [255, 170, 90];
const FROST_DEEP: [u8; 3] = [64, 138, 214];
const WARD_GOLD: [u8; 3] = [255, 226, 150];
const WHITE: [u8; 3] = [255, 255, 255];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Strike,
    Freeze,
    Nova,
}

#[derive(Debug, Clone, Copy)]
pub struct PowerFx {
    kind: Kind,
    pos: Vec2,
    radius: f32,
    born: f32,
}

impl PowerFx {
    fn ttl(&self) -> f32 {
        match self.kind {
            Kind::Strike => 0.45,
            Kind::Freeze => 0.9,
            Kind::Nova => 1.1,
        }
    }
}

fn hash(mut x: u32) -> f32 {
    x = x.wrapping_mul(0x9E37_79B1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA77);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}

fn ground_px(radius: f32) -> f32 {
    radius * SQRT_2 * ISO_SCALE_X
}

fn on_floor([x, y]: [f32; 2], rx: f32, angle: f32) -> [f32; 2] {
    [
        x + angle.cos() * rx,
        y + angle.sin() * rx * (ISO_SCALE_Y / ISO_SCALE_X),
    ]
}

/// Takes the three blasts out of the generic event effects so they can be drawn properly.
pub fn absorb<'a>(events: &'a [SimEvent], now: f32, out: &mut Vec<PowerFx>) -> Cow<'a, [SimEvent]> {
    out.retain(|fx| now - fx.born < fx.ttl() && now >= fx.born);
    // Absolute Zero and the Nova Bomb announce themselves with an arena pulse; their colours are
    // shared with other shockwaves, so those are only dropped next to their pulse.
    let mut blasts: Vec<(Vec2, [u8; 3])> = Vec::new();
    for ev in events {
        match ev {
            SimEvent::ArenaPulse { pos, radius, color } if *color == ZERO || *color == NOVA => {
                let kind = if *color == ZERO { Kind::Freeze } else { Kind::Nova };
                out.push(PowerFx { kind, pos: *pos, radius: *radius, born: now });
                blasts.push((*pos, *color));
            }
            SimEvent::TetherBeam { to, color, .. } if *color == STORM => {
                out.push(PowerFx { kind: Kind::Strike, pos: *to, radius: 78.0, born: now });
            }
            _ => {}
        }
    }
    let replaced = |ev: &SimEvent| match ev {
        SimEvent::TetherBeam { color, .. } => *color == STORM,
        SimEvent::Shockwave { pos, color, .. } => {
            *color == STORM
                || blasts
                    .iter()
                    .any(|(p, c)| c == color && (*p - *pos).length_squared() < 1.0)
        }
        _ => false,
    };
    if events.iter().any(replaced) {
        Cow::Owned(events.iter().filter(|e| !replaced(e)).cloned().collect())
    } else {
        Cow::Borrowed(events)
    }
}

/// A standing crystal: lit left face, deep right face, bright leading edge.
pub fn ice_shard(
    alpha: &mut SdfBatch,
    base: [f32; 2],
    tip: [f32; 2],
    half_width: f32,
    opacity: f32,
) {
    let (dx, dy) = (tip[0] - base[0], tip[1] - base[1]);
    let len = dx.hypot(dy).max(1e-3);
    let (nx, ny) = (-dy / len * half_width, dx / len * half_width);
    let waist = [base[0] + dx * 0.34, base[1] + dy * 0.34];
    let left = [waist[0] + nx, waist[1] + ny];
    let right = [waist[0] - nx, waist[1] - ny];
    let rim = [base, left, tip, right];
    alpha.polyline_closed(&rim, 2.2, linear_rgba_f([8, 30, 62], 0.85 * opacity, 1.0));
    alpha.triangle(base, left, tip, linear_rgba_f([206, 244, 255], 0.95 * opacity, 1.1));
    alpha.triangle(base, tip, right, linear_rgba_f(FROST_DEEP, 0.95 * opacity, 1.05));
    alpha.line(left[0], left[1], tip[0], tip[1], 1.1, linear_rgba_f(WHITE, opacity, 1.3));
}

/// Frost on a slowed enemy: rime on the floor, crystals round its foot and on its back, mist.
#[allow(clippy::too_many_arguments)]
pub fn draw_frost(
    id: u64,
    [sx, floor]: [f32; 2],
    cy: f32,
    r: f32,
    left: f32,
    clock: f32,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let a = (left / 0.35).clamp(0.0, 1.0);
    // Bosses are wide; their crystals stay close in rather than growing without limit.
    let r = r.min(26.0);
    let seed = id as u32;
    let rx = r * 1.35;
    alpha.ellipse_glow(sx, floor, rx * 1.3, rx * 0.72, 1.6, linear_rgba_f([150, 214, 255], 0.34 * a, 1.0));
    for i in 0..4u32 {
        let h = hash(seed.wrapping_mul(17).wrapping_add(i));
        let ang = TAU * (i as f32 + 0.6 * h) / 4.0 + hash(seed) * TAU;
        let foot = on_floor([sx, floor], rx * 0.92, ang);
        let tall = r * (0.45 + 0.4 * h);
        let tip = [foot[0] + ang.cos() * tall * 0.55, foot[1] + tall];
        ice_shard(alpha, foot, tip, r * 0.14 + 0.9, a);
    }
    // Two small spurs growing out of the hull.
    for (i, side) in [(0u32, -1.0_f32), (1, 1.0)] {
        let h = hash(seed.wrapping_add(91 + i));
        let root = [sx + side * r * 0.55, cy + r * (0.15 + 0.3 * h)];
        let tip = [root[0] + side * r * 0.45, root[1] + r * 0.55];
        ice_shard(alpha, root, tip, r * 0.13 + 0.8, a);
    }
    for i in 0..3u32 {
        let h = hash(seed.wrapping_add(7 * i + 3));
        let flow = (clock * 0.6 + h).fract();
        let at = [sx + (h - 0.5) * r * 2.2, cy - r * 0.5 + flow * r * 1.4];
        alpha.smoke(at, r * 0.42, 0.25 + 0.6 * flow, h, linear_rgba_f([170, 208, 235], 0.45 * a, 1.0));
    }
    let h = hash(seed.wrapping_add(55));
    add.star_flash(
        [sx + (h - 0.5) * r * 1.4, cy + r * 0.45],
        r * 0.75,
        (clock * 0.9 + h).fract(),
        0.4,
        0.2,
        linear_rgba_f(ZERO, 0.85 * a, 1.1),
    );
}

/// Flame tongues, sparks and wind streaks: one set for each running surge, more per tier.
pub fn draw_surge_aura(
    state: &SimState,
    [sx, sy]: [f32; 2],
    clock: f32,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let p = &state.player;
    let surges = [
        ("damage", p.surge_damage),
        ("firerate", p.surge_fire),
        ("speed", p.surge_speed),
    ];
    let feet = [sx, sy - 9.0];
    for (i, (kind, surge)) in surges.into_iter().enumerate() {
        let tier = surge.tier_at(state.time);
        if tier == 0 {
            continue;
        }
        // Fades over the last second so the end never comes as a surprise.
        let a = (surge.until - state.time).clamp(0.25, 1.0);
        let col = powerup_color(kind);
        let rx = 40.0 + i as f32 * 5.0;
        let base = clock * 1.6 + i as f32 * TAU / 3.0;
        alpha.ellipse_glow(feet[0], feet[1], rx * 1.35, rx * 0.8, 2.0, linear_rgba_f(col, (0.14 + 0.07 * tier as f32) * a, 1.0));
        // A short lit arc of the orbit under each runner.
        for k in 0..6 {
            let from = base - tier as f32 * 0.55 * k as f32 / 6.0;
            let (p0, p1) = (on_floor(feet, rx, from), on_floor(feet, rx, from - tier as f32 * 0.1));
            add.line(p0[0], p0[1], p1[0], p1[1], 3.4 - 0.4 * k as f32, linear_rgba_f(col, (0.6 - 0.08 * k as f32) * a, 1.0));
        }
        for k in 0..tier {
            let ang = base - k as f32 * 0.55;
            let at = on_floor(feet, rx, ang);
            let tail = on_floor(feet, rx, ang - 0.5);
            match kind {
                "damage" => {
                    alpha.flame(
                        [at[0], at[1] - 2.0],
                        5.5 + tier as f32,
                        17.0 + 5.0 * tier as f32,
                        0.9 * a,
                        clock,
                        k as f32 * 0.37,
                        linear_rgba_f(col, 0.9 * a, 1.1),
                    );
                }
                "firerate" => {
                    add.comet(at, tail, 3.8 + 0.5 * tier as f32, CometStyle::Friendly, clock, k as f32 * 0.21, linear_rgba_f(col, 0.85 * a, 1.1));
                }
                _ => {
                    add.comet(at, on_floor(feet, rx, ang - 0.9), 3.6, CometStyle::Spark, clock, 0.5, linear_rgba_f(col, a, 1.3));
                }
            }
        }
    }
    let tier = p.surge_speed.tier_at(state.time);
    let v = p.move_vel;
    if tier > 0 && v.length_squared() > 900.0 {
        let d = v.normalized();
        let (dx, dy) = ((d.x - d.y) * ISO_SCALE_X, (d.x + d.y) * -ISO_SCALE_Y);
        let len = dx.hypot(dy).max(1e-3);
        let (ux, uy) = (dx / len, dy / len);
        for side in [-1.0_f32, 1.0] {
            let head = [sx - ux * 24.0 - uy * 13.0 * side, sy - uy * 24.0 + ux * 13.0 * side];
            let reach = 18.0 + 11.0 * tier as f32;
            add.comet(head, [head[0] - ux * reach, head[1] - uy * reach], 2.6, CometStyle::Spark, clock, side, linear_rgba_f(powerup_color("speed"), 0.8, 1.2));
        }
    }
}

/// The Phase Ward: hard-light plates turning round the ship. `front` draws the near half.
pub fn draw_ward(
    state: &SimState,
    [sx, sy]: [f32; 2],
    clock: f32,
    front: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let left = state.player.aegis_until - state.time;
    if left <= 0.0 {
        return;
    }
    // Flickers through its last second; holds dim when motion is reduced.
    let a = if left >= 1.0 {
        1.0
    } else if state.runtime.reduce_motion {
        0.5
    } else if (left * 8.0).fract() < 0.45 {
        0.2
    } else {
        0.9
    };
    let col = powerup_color("aegis");
    if !front {
        alpha.ellipse_glow(sx, sy - 10.0, 52.0, 30.0, 2.0, linear_rgba_f(col, 0.22 * a, 1.0));
        add.sigil([sx, sy - 12.0], 46.0, 1.0, true, clock * 1.2, linear_rgba_f(WARD_GOLD, 0.24 * a, 1.0));
    }
    const PLATES: usize = 6;
    let wide = crate::render::models3d::ship_anchors(crate::render::models3d::player_look(state).hull).ward;
    let point = |ang: f32, up: f32| [sx + ang.cos() * 37.0 * wide, sy + ang.sin() * 14.0 * wide + up];
    for i in 0..PLATES {
        let mid = clock * 1.4 + i as f32 * TAU / PLATES as f32;
        if (mid.sin() < 0.0) != front {
            continue;
        }
        let (l, r) = (mid - 0.38, mid + 0.38);
        let shape = [point(mid, 25.0), point(r, 13.0), point(r, -10.0), point(mid, -21.0), point(l, -10.0), point(l, 13.0)];
        // Plates seen edge-on catch more light.
        let edge_on = mid.cos().abs();
        let glass = mix_rgb(col, WHITE, 0.2 + 0.4 * edge_on);
        let body = if front { 0.10 } else { 0.34 };
        alpha.polygon(&shape, linear_rgba_f(mix_rgb(col, [20, 60, 110], 0.35), (body + 0.22 * edge_on) * a, 1.0));
        alpha.triangle(shape[0], shape[5], shape[4], linear_rgba_f(glass, 0.18 * a, 1.0));
        alpha.polyline_closed(&shape, 1.6, linear_rgba_f(WARD_GOLD, 0.92 * a, 1.0));
        add.line(shape[5][0], shape[5][1], shape[0][0], shape[0][1], 1.8, linear_rgba_f(WHITE, 0.35 * a, 1.0));
    }
    if front {
        for i in 0..3 {
            let ang = -clock * 2.3 + i as f32 * TAU / 3.0;
            add.star_flash(point(ang, 25.0), 11.0, 0.2, ang, 0.2, linear_rgba_f(WARD_GOLD, a, 1.2));
        }
        add.bubble([sx, sy + 1.0], 40.0 * wide, 0.2, 0.0, 0.0, clock, linear_rgba_f(col, 0.28 * a, 1.0));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_power_fx(
    list: &[PowerFx],
    now: f32,
    reduce_motion: bool,
    cam: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    for fx in list {
        let age = now - fx.born;
        if age < 0.0 || age >= fx.ttl() {
            continue;
        }
        let t = age / fx.ttl();
        let (x, y) = to_iso_cam(fx.pos, cam, view_w, view_h, shake);
        let clock = if reduce_motion { 0.0 } else { now };
        let seed = hash((fx.born * 997.0) as u32 ^ (fx.pos.x * 7.0) as i32 as u32);
        match fx.kind {
            Kind::Strike => strike([x, y], ground_px(fx.radius), t, clock, seed, reduce_motion, alpha, add),
            Kind::Freeze => freeze([x, y], ground_px(fx.radius), t, seed, reduce_motion, alpha, add),
            Kind::Nova => nova([x, y], ground_px(fx.radius.min(NOVA_RADIUS)), t, clock, seed, reduce_motion, alpha, add),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn strike(
    at: [f32; 2],
    rx: f32,
    t: f32,
    clock: f32,
    seed: f32,
    calm: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let fade = 1.0 - t * t;
    let sky = [at[0] + (seed - 0.5) * 110.0, at[1] + 300.0];
    let knee = [(at[0] + sky[0]) * 0.5 + (seed - 0.3) * 46.0, at[1] + 135.0];
    let p = t * 0.75;
    let violet = [132, 112, 255];
    // A solid violet pass under the glowing one keeps the bolt sharp over bright fights.
    alpha.lightning(sky, knee, 1.6, p, clock, seed, linear_rgba_f(violet, 0.6, 1.0));
    alpha.lightning(knee, at, 2.0, p, clock, seed + 0.41, linear_rgba_f(violet, 0.65, 1.0));
    add.lightning(sky, knee, 1.0, p, clock, seed, linear_rgba_f(violet, 0.75, 1.0));
    add.lightning(knee, at, 1.3, p, clock, seed + 0.41, linear_rgba_f(violet, 0.85, 1.0));
    add.lightning(knee, [knee[0] + 62.0 * (seed - 0.5).signum(), at[1] + 46.0], 0.9, p, clock, seed + 0.77, linear_rgba_f(violet, 0.6, 1.0));
    for i in 0..5 {
        let ang = TAU * (i as f32 / 5.0) + seed * TAU;
        add.lightning(at, on_floor(at, rx * (0.75 + 0.25 * hash(i + 3)), ang), 0.9, t * 0.8, clock, seed + i as f32 * 0.19, linear_rgba_f(violet, 0.75 * fade, 1.0));
    }
    let grow = if calm { rx } else { rx * (0.35 + 0.65 * (t * 2.2).min(1.0)) };
    add.blast_ring(at, grow, t, 0.06, seed, linear_rgba_f([150, 130, 255], 0.9, 1.0));
    add.glow(at[0], at[1] + 8.0, 40.0, 1.8, linear_rgba_f(violet, 0.5 * fade, 1.0));
    add.star_flash([at[0], at[1] + 6.0], 44.0, t, seed * TAU, 0.6, linear_rgba_f([215, 210, 255], 0.9, 1.0));
}

#[allow(clippy::too_many_arguments)]
fn freeze(
    at: [f32; 2],
    rx: f32,
    t: f32,
    seed: f32,
    calm: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let spread = if calm { 1.0 } else { 1.0 - (1.0 - (t / 0.4).min(1.0)).powi(3) };
    let fade = ((1.0 - t) / 0.4).clamp(0.0, 1.0);
    let front = rx * spread;
    alpha.ellipse_glow(at[0], at[1], front, front * (ISO_SCALE_Y / ISO_SCALE_X), 0.8, linear_rgba_f([96, 170, 235], 0.22 * fade, 1.0));
    add.blast_ring(at, front.max(8.0), t, 0.07, seed, linear_rgba_f([130, 215, 255], 0.9, 1.0));
    // Frost creeps outward over the plates as long flat needles.
    for i in 0..18u32 {
        let h = hash(i * 19 + 4);
        let ang = TAU * (i as f32 + 0.4 * h) / 18.0;
        let reach = front * (0.5 + 0.34 * h);
        let root = on_floor(at, front * 0.14, ang);
        let (l, r) = (on_floor(at, reach * 0.42, ang - 0.09), on_floor(at, reach * 0.42, ang + 0.09));
        let tip = on_floor(at, reach, ang);
        alpha.triangle(root, l, tip, linear_rgba_f([190, 236, 255], 0.42 * fade, 1.0));
        alpha.triangle(root, tip, r, linear_rgba_f(FROST_DEEP, 0.42 * fade, 1.0));
    }
    // Two rings of crystals burst from the floor as the front passes them.
    for (ring, count, size) in [(0.42_f32, 11u32, 1.0_f32), (0.82, 22, 1.35)] {
        for i in 0..count {
            let h = hash(i * 31 + count);
            let ang = TAU * (i as f32 + 0.5 * h) / count as f32 + seed * TAU;
            let reach = rx * ring * (0.9 + 0.22 * hash(i * 7 + 5));
            if reach > front + 4.0 {
                continue;
            }
            let rise = if calm { 1.0 } else { ((front - reach) / (rx * 0.12)).clamp(0.0, 1.0) };
            let tall = (20.0 + 24.0 * h) * size * rise * (0.4 + 0.6 * fade);
            let foot = on_floor(at, reach, ang);
            ice_shard(alpha, foot, [foot[0] + ang.cos() * tall * 0.5, foot[1] + tall], 5.5 * size, fade);
            if i % 3 == 0 {
                ice_shard(alpha, foot, [foot[0] - tall * 0.34, foot[1] + tall * 0.55], 3.5 * size, fade);
            }
        }
    }
    for i in 0..14u32 {
        let h = hash(i + 71);
        let pos = on_floor(at, front * (0.55 + 0.4 * h), TAU * i as f32 / 14.0 + h);
        alpha.smoke([pos[0], pos[1] + 10.0 * t], 22.0 + 14.0 * h, 0.2 + 0.75 * t, h, linear_rgba_f([180, 220, 245], 0.32, 1.0));
        add.star_flash([pos[0], pos[1] + 26.0 * h], 13.0, t, h * TAU, 0.2, linear_rgba_f(ZERO, 0.9, 1.2));
    }
    add.star_flash([at[0], at[1] + 10.0], 80.0, (t * 2.0).min(1.0), 0.3, 0.5, linear_rgba_f(ZERO, 0.7, 1.0));
}

#[allow(clippy::too_many_arguments)]
fn nova(
    at: [f32; 2],
    rx: f32,
    t: f32,
    clock: f32,
    seed: f32,
    calm: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let spread = 1.0 - (1.0 - (t / 0.55).min(1.0)).powi(3);
    let spread = if calm { 0.85 } else { spread };
    let fade = (1.0 - t).clamp(0.0, 1.0);
    alpha.scorch(at, 120.0, t, 1.0, seed, linear_rgba_f(NOVA, 0.9, 1.1));
    add.ellipse_glow(at[0], at[1], rx * spread, rx * spread * 0.55, 1.8, linear_rgba_f([255, 110, 30], 0.09 * fade * fade, 1.0));
    add.blast_ring(at, (rx * spread).max(10.0), t, 0.055, seed, linear_rgba_f([255, 130, 40], 0.85, 1.0));
    add.blast_ring(at, (rx * spread * 0.62).max(8.0), (t * 1.3).min(1.0), 0.035, seed + 0.4, linear_rgba_f([255, 200, 100], 0.7, 1.0));
    // A wall of fire rolls out behind the shock front.
    for i in 0..22u32 {
        let h = hash(i * 13 + 2);
        let ang = TAU * (i as f32 + 0.5 * h) / 22.0;
        let pos = on_floor(at, rx * spread * (0.66 + 0.2 * h), ang);
        let p = (t * 1.25 + 0.12 * h).min(1.0);
        alpha.fireball([pos[0], pos[1] + 12.0], 20.0 + 18.0 * h, p, h, linear_rgba_f([255, 90, 34], 0.85, 0.85));
        let dir = [ang.cos(), ang.sin() * (ISO_SCALE_Y / ISO_SCALE_X)];
        let head = on_floor(at, rx * spread * (0.95 + 0.2 * h), ang + 0.1);
        add.comet(
            [head[0], head[1] + 8.0],
            [head[0] - dir[0] * 56.0 * fade, head[1] + 8.0 - dir[1] * 56.0 * fade],
            4.2,
            CometStyle::Spark,
            clock,
            h,
            linear_rgba_f([255, 190, 100], fade, 1.1),
        );
    }
    // The core: fireball, rising tongues and a white flash.
    // It thins quickly so the ship is never lost inside it.
    let core = (t * 1.6).min(1.0);
    alpha.fireball([at[0], at[1] + 18.0], 76.0, core, seed, linear_rgba_f([255, 110, 40], 0.85 * (1.0 - 0.5 * core), 0.85));
    for i in 0..6u32 {
        let h = hash(i + 41);
        let foot = on_floor(at, 46.0, TAU * i as f32 / 6.0 + seed);
        alpha.flame(foot, 14.0, (46.0 + 30.0 * h) * fade, fade * fade, clock, h, linear_rgba_f([255, 100, 36], fade, 0.9));
    }
    add.star_flash([at[0], at[1] + 18.0], 100.0, (t * 2.4).min(1.0), 0.0, 0.6, linear_rgba_f([255, 215, 150], 0.8, 1.0));
}
