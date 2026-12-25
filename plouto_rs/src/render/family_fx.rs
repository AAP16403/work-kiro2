//! How the families look: the Afterimage copies, each doctrine's marks on the ship, the Riposte,
//! Spiked Hull, Aftershock, Bastion and Thunderhead effects, and the bending trails of seeking
//! shots. Drawing only.

use std::borrow::Cow;
use std::collections::HashMap;
use std::f32::consts::{PI, SQRT_2, TAU};

use crate::render::models3d::{draw_player_ship, player_look, ship_anchors};
use crate::render::player_art::PLAYER_ART_SCALE;
use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::vfx::CometStyle;
use crate::sim::config::{ISO_SCALE_X, ISO_SCALE_Y};
use crate::sim::families::IMAGE_SECONDS;
use crate::sim::items::Tag;
use crate::sim::math::{to_iso_cam, Vec2};
use crate::sim::state::{SimEvent, SimState};

// Event colours the sim uses.
const ECHO: [u8; 3] = [255, 150, 95];
const RIPOSTE: [u8; 3] = [120, 245, 225];
const SPIKES: [u8; 3] = [190, 225, 150];
const BASTION: [u8; 3] = [160, 210, 130];
const THUNDER: [u8; 3] = [190, 180, 255];

pub const JACKPOT_GOLD: [u8; 3] = [255, 206, 64];
pub const IMAGE_TEAL: [u8; 3] = [60, 220, 200];
const ASPECT: f32 = ISO_SCALE_Y / ISO_SCALE_X;
/// Positions kept per seeking shot.
const TRAIL_POINTS: usize = 11;
const MAX_FX: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Echo,
    Riposte,
    Spikes,
    Burst,
    Thunder,
}

#[derive(Debug, Clone, Copy)]
pub struct FamilyFx {
    kind: Kind,
    pos: Vec2,
    radius: f32,
    born: f32,
}

impl FamilyFx {
    fn ttl(&self) -> f32 {
        match self.kind {
            Kind::Echo => 0.5,
            Kind::Riposte => 0.34,
            Kind::Spikes => 0.3,
            Kind::Burst => 0.6,
            Kind::Thunder => 0.55,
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
    [x + angle.cos() * rx, y + angle.sin() * rx * ASPECT]
}

/// Takes the family events out of the generic effects so they get their own look.
pub fn absorb<'a>(events: Cow<'a, [SimEvent]>, now: f32, out: &mut Vec<FamilyFx>) -> Cow<'a, [SimEvent]> {
    out.retain(|fx| now >= fx.born && now - fx.born < fx.ttl());
    let mine = |ev: &SimEvent| match ev {
        SimEvent::Shockwave { pos, color, max_radius, .. } => {
            let kind = match *color {
                ECHO => Kind::Echo,
                RIPOSTE => Kind::Riposte,
                SPIKES => Kind::Spikes,
                BASTION => Kind::Burst,
                _ => return None,
            };
            Some(FamilyFx { kind, pos: *pos, radius: *max_radius, born: now })
        }
        SimEvent::TetherBeam { to, color, .. } if *color == THUNDER => {
            Some(FamilyFx { kind: Kind::Thunder, pos: *to, radius: 60.0, born: now })
        }
        _ => None,
    };
    if !events.iter().any(|e| mine(e).is_some()) {
        return events;
    }
    let mut rest = Vec::with_capacity(events.len());
    for ev in events.iter() {
        match mine(ev) {
            Some(fx) => out.push(fx),
            None => rest.push(ev.clone()),
        }
    }
    let extra = out.len().saturating_sub(MAX_FX);
    out.drain(..extra);
    Cow::Owned(rest)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_fx(
    list: &[FamilyFx],
    now: f32,
    calm: bool,
    colorblind: bool,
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
        let clock = if calm { 0.0 } else { now };
        let seed = hash((fx.born * 997.0) as u32 ^ (fx.pos.x * 7.0) as i32 as u32);
        let at = [x, y];
        match fx.kind {
            Kind::Echo => echo(at, ground_px(fx.radius), t, seed, calm, colorblind, alpha),
            Kind::Riposte => riposte([x, y - 8.0], ground_px(fx.radius), t, seed, calm, alpha, add),
            Kind::Spikes => spikes([x, y - 6.0], t, seed, calm, alpha),
            Kind::Burst => burst(at, ground_px(fx.radius), t, seed, calm, alpha, add),
            Kind::Thunder => thunder(at, t, clock, seed, alpha, add),
        }
    }
}

/// The second blast: a dark ember cloud with no white flash.
#[allow(clippy::too_many_arguments)]
fn echo(at: [f32; 2], rx: f32, t: f32, seed: f32, calm: bool, colorblind: bool, alpha: &mut SdfBatch) {
    let (deep, ember) = if colorblind { ([74, 44, 16], [176, 112, 40]) } else { ([70, 8, 10], [150, 30, 20]) };
    let fade = 1.0 - t * t;
    let grow = if calm { 0.9 } else { 0.45 + 0.55 * (t * 2.0).min(1.0) };
    alpha.scorch(at, rx * 0.8, t, 0.8, seed, linear_rgba_f(ember, 0.7, 1.0));
    alpha.ellipse_glow(at[0], at[1], rx * grow, rx * grow * ASPECT, 0.7, linear_rgba_f(deep, 0.5 * fade, 1.0));
    for i in 0..5u32 {
        let h = hash(i * 23 + 7);
        let p = on_floor(at, rx * 0.5 * grow * h.max(0.3), TAU * i as f32 / 5.0 + seed * TAU);
        alpha.fireball([p[0], p[1] + 8.0], rx * (0.2 + 0.12 * h), 0.32 + 0.66 * t, h, linear_rgba_f(ember, 0.8 * fade, 0.8));
    }
    alpha.ring(at[0], at[1], rx * grow, rx * grow * ASPECT, 4.5 * fade, linear_rgba_f(deep, 0.85 * fade, 1.0));
}

/// A blade sweeping once round the ship, with the thin line of the cut it leaves.
fn riposte(at: [f32; 2], rx: f32, t: f32, seed: f32, calm: bool, alpha: &mut SdfBatch, add: &mut SdfBatch) {
    let fade = (1.0 - t).clamp(0.0, 1.0).sqrt();
    let head = if calm { TAU } else { (t / 0.55).min(1.0) * TAU };
    let start = seed * TAU;
    let tip = start + head;
    const PARTS: usize = 14;
    // The blade: widest just behind its edge, thinning back along the swing.
    let span = if calm { TAU } else { head.min(2.6) };
    for k in 0..PARTS {
        let u = k as f32 / PARTS as f32;
        let from = tip - span * (k + 1) as f32 / PARTS as f32;
        let w = 15.0 * (1.0 - u) * fade + 1.0;
        let step = span / PARTS as f32 + 0.02;
        alpha.arc_aspect(at[0], at[1], rx - w * 0.5, w, from, step, ASPECT, linear_rgba_f(IMAGE_TEAL, (1.0 - u * 0.8) * 0.75 * fade, 1.0));
    }
    // The cut itself: a hard, thin edge.
    let cut = if calm { TAU } else { head };
    alpha.arc_aspect(at[0], at[1], rx + 1.0, 5.0, start, cut, ASPECT, linear_rgba_f([4, 34, 34], 0.7 * fade, 1.0));
    alpha.arc_aspect(at[0], at[1], rx, 2.2, start, cut, ASPECT, linear_rgba_f([215, 255, 248], fade, 1.2));
    if !calm && t < 0.6 {
        let p = on_floor(at, rx, tip);
        add.star_flash(p, 26.0, t, tip, 0.8, linear_rgba_f(RIPOSTE, 0.9, 1.1));
    }
}

/// Short spikes that thrust out of the hull and are gone.
fn spikes(at: [f32; 2], t: f32, seed: f32, calm: bool, alpha: &mut SdfBatch) {
    let out = if calm { 1.0 } else { (t / 0.25).min(1.0) };
    let fade = ((1.0 - t) / 0.45).min(1.0);
    for i in 0..12 {
        let ang = TAU * i as f32 / 12.0 + seed;
        let long = if i % 2 == 0 { 34.0 } else { 23.0 };
        let base = 26.0;
        let tip = on_floor(at, base + long * out, ang);
        let (l, r) = (on_floor(at, base, ang - 0.19), on_floor(at, base, ang + 0.19));
        alpha.polyline_closed(&[l, tip, r], 3.0, linear_rgba_f([20, 34, 14], 0.85 * fade, 1.0));
        alpha.triangle(l, tip, r, linear_rgba_f(SPIKES, fade, 1.0));
        let mid = on_floor(at, base, ang);
        alpha.line(mid[0], mid[1], tip[0], tip[1], 1.4, linear_rgba_f([245, 255, 225], fade, 1.2));
    }
}

fn hexagon([x, y]: [f32; 2], r: f32, turn: f32) -> [[f32; 2]; 6] {
    std::array::from_fn(|i| {
        let a = PI * 0.5 + turn + i as f32 * TAU / 6.0;
        [x + a.cos() * r, y + a.sin() * r]
    })
}

/// The Bastion plate breaking: its cells fly outward behind a heavy ring.
fn burst(at: [f32; 2], rx: f32, t: f32, seed: f32, calm: bool, alpha: &mut SdfBatch, add: &mut SdfBatch) {
    let spread = if calm { 0.85 } else { 1.0 - (1.0 - (t / 0.6).min(1.0)).powi(3) };
    let fade = (1.0 - t).clamp(0.0, 1.0);
    add.blast_ring(at, (rx * spread).max(20.0), t, 0.055, seed, linear_rgba_f(BASTION, 0.6, 1.0));
    for i in 0..16u32 {
        let h = hash(i * 17 + 3);
        let ang = TAU * (i as f32 + 0.4 * h) / 16.0 + seed;
        let p = on_floor([at[0], at[1] + 10.0 * fade], 26.0 + (rx - 34.0) * spread * (0.75 + 0.25 * h), ang);
        let cell = hexagon(p, 9.0 + 4.0 * h, if calm { 0.0 } else { t * (h - 0.5) * 7.0 });
        alpha.polygon(&cell, linear_rgba_f([78, 120, 62], 0.75 * fade, 1.0));
        alpha.polyline_closed(&cell, 1.8, linear_rgba_f([226, 255, 196], fade, 1.2));
    }
    add.star_flash([at[0], at[1] + 6.0], 56.0, (t * 2.4).min(1.0), 0.0, 0.5, linear_rgba_f([220, 255, 190], 0.6, 1.0));
}

/// A small dark cloud over the struck enemy and a forked bolt out of it.
fn thunder(at: [f32; 2], t: f32, clock: f32, seed: f32, alpha: &mut SdfBatch, add: &mut SdfBatch) {
    let fade = (1.0 - t * t * t).clamp(0.0, 1.0);
    let cloud = [at[0] + (seed - 0.5) * 16.0, at[1] + 78.0];
    const PUFFS: [(f32, f32, f32); 4] = [(-20.0, -2.0, 12.0), (-5.0, 6.0, 17.0), (13.0, 3.0, 14.0), (25.0, -3.0, 9.0)];
    // Soft smoke, lit from inside while the bolt burns: no outline, so it stays weather, not an icon.
    let lit = (1.0 - t * 2.2).max(0.0);
    for (k, (dx, dy, r)) in PUFFS.into_iter().enumerate() {
        let p = [cloud[0] + dx, cloud[1] + dy];
        let age = 0.25 + 0.5 * t;
        alpha.smoke(p, r * 2.1, age, seed + k as f32 * 0.23, linear_rgba_f([38, 30, 70], 0.95 * fade, 1.0));
        add.glow(p[0], p[1] - 4.0, r * 1.3, 1.6, linear_rgba_f(THUNDER, 0.30 * lit, 1.0));
    }
    if t < 0.7 {
        let p = t * 0.8;
        let foot = [at[0], at[1] + 8.0];
        let violet = [146, 126, 255];
        let knee = [(cloud[0] + at[0]) * 0.5 + (seed - 0.3) * 26.0, at[1] + 40.0];
        alpha.lightning(cloud, knee, 1.6, p, clock, seed, linear_rgba_f(violet, 0.85, 1.0));
        alpha.lightning(knee, foot, 1.8, p, clock, seed + 0.4, linear_rgba_f(violet, 0.85, 1.0));
        add.lightning(cloud, knee, 1.0, p, clock, seed, linear_rgba_f([225, 218, 255], 0.9, 1.1));
        add.lightning(knee, foot, 1.2, p, clock, seed + 0.4, linear_rgba_f([225, 218, 255], 0.9, 1.1));
        for side in [-1.0_f32, 1.0] {
            add.lightning(knee, [knee[0] + side * 30.0, at[1] + 12.0], 0.8, p, clock, seed + 0.2 * side, linear_rgba_f(violet, 0.8, 1.0));
        }
        add.star_flash(foot, 30.0, t, seed * TAU, 0.3, linear_rgba_f(THUNDER, 0.85, 1.0));
    }
}

/// The dash copies: see-through teal hulls with scan lines, never the white marker.
#[allow(clippy::too_many_arguments)]
pub fn draw_images(
    state: &SimState,
    aim: Vec2,
    time: f32,
    cam: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    if state.families.images.is_empty() {
        return;
    }
    let calm = state.runtime.reduce_motion;
    let teal = if state.runtime.colorblind_palette { [90, 180, 255] } else { IMAGE_TEAL };
    let look = player_look(state);
    let mut glints = SdfBatch::default();
    for image in &state.families.images {
        let (x, y) = to_iso_cam(image.pos, cam, view_w, view_h, shake);
        let a = (image.left / 0.7).clamp(0.0, 1.0) * (0.6 + 0.4 * (image.left / IMAGE_SECONDS).clamp(0.0, 1.0));
        let facing = state
            .enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0 && !e.is_buried())
            .map(|e| e.pos - image.pos)
            .filter(|d| d.length_squared() < 520.0 * 520.0)
            .min_by(|p, q| p.length_squared().total_cmp(&q.length_squared()))
            .unwrap_or(aim)
            .normalized();
        let rx = 25.0;
        alpha.ellipse_glow(x, y - 12.0, rx * 1.2, rx * 1.2 * ASPECT, 1.2, linear_rgba_f(teal, 0.16 * a, 1.0));
        for k in 0..6 {
            let from = k as f32 * TAU / 6.0 + time * 1.5;
            alpha.arc_aspect(x, y - 12.0, rx, 1.6, from, 0.55, ASPECT, linear_rgba_f(teal, 0.8 * a, 1.0));
        }
        let first = alpha.instances.len();
        glints.clear();
        draw_player_ship(
            look, alpha, &mut glints, [x, y], facing, Vec2::ZERO, PLAYER_ART_SCALE, 0.0, 0.0, 0.0, 1.0,
            false, false, false, 0, false, true, &state.run_skin.palette,
        );
        // Turn the ship's own model into a see-through copy of one colour, keeping its shading.
        let tint = linear_rgba_f(teal, 1.0, 1.0);
        for i in &mut alpha.instances[first..] {
            let lum = 0.3 * i.color[0] + 0.6 * i.color[1] + 0.1 * i.color[2];
            for c in 0..3 {
                i.color[c] = tint[c] * (0.25 + 1.3 * lum).min(1.15);
            }
            i.color[3] *= 0.42 * a;
            if !calm {
                // Bands of light run up the copy.
                i.color[3] *= 0.75 + 0.45 * (i.p0[1] * 0.42 - time * 11.0).sin().max(-0.6);
            }
        }
        if image.flick() {
            let (tx, ty) = to_iso_cam(image.pos + facing * 26.0, cam, view_w, view_h, shake);
            add.star_flash([tx, ty], 17.0, 0.25, (ty - y).atan2(tx - x), 0.8, linear_rgba_f(teal, a, 1.2));
        }
    }
}

/// A quiet glow of the doctrine's family under the ship, far weaker than the white marker.
pub fn draw_aura(state: &SimState, [x, y]: [f32; 2], alpha: &mut SdfBatch) {
    if let Some(tag) = state.families.doctrine {
        alpha.ellipse_glow(x, y - 10.0, 56.0, 56.0 * ASPECT, 1.3, linear_rgba_f(tag.color(), 0.2, 1.0));
    }
}

/// Doctrine marks drawn over the ship: Bastion's plate, Thunderhead's charge and the second barrel.
#[allow(clippy::too_many_arguments)]
pub fn draw_ship_marks(
    state: &SimState,
    [x, y]: [f32; 2],
    aim: Vec2,
    time: f32,
    cam: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    if state.player.hp <= 0 {
        return;
    }
    match state.families.doctrine {
        Some(Tag::Hull) if state.player.shield > 0 => {
            plate([x, y], ship_anchors(player_look(state).hull).shield * PLAYER_ART_SCALE, alpha)
        }
        Some(Tag::Storm) => {
            let charge = state.families.thunder_charge().clamp(0.0, 1.0);
            let (cy, rx) = (y - 8.0, 49.0);
            let violet = Tag::Storm.color();
            alpha.arc_aspect(x, cy, rx, 1.4, 0.0, TAU, ASPECT, linear_rgba_f(violet, 0.18, 1.0));
            if charge > 0.0 {
                alpha.arc_aspect(x, cy, rx, 3.2, -PI * 0.5, TAU * charge, ASPECT, linear_rgba_f(violet, 0.75, 1.0));
                let end = on_floor([x, cy], rx, -PI * 0.5 + TAU * charge);
                add.glow(end[0], end[1], 7.0, 1.6, linear_rgba_f([220, 214, 255], 0.8, 1.0));
            }
        }
        Some(Tag::Gunner) if state.player.weapon_base.is_some() && aim.length_squared() > 1e-6 => {
            if state.time - state.player.last_shot > 0.3 {
                return;
            }
            let aim = aim.normalized();
            let side = Vec2::new(-aim.y, aim.x) * 9.0;
            let screen = |p: Vec2| {
                let (px, py) = to_iso_cam(state.player.pos + p, cam, view_w, view_h, shake);
                let (ox, oy) = to_iso_cam(state.player.pos, cam, view_w, view_h, shake);
                [x + (px - ox) * 1.3, y + (py - oy) * 1.3]
            };
            // Carried outboard on a short strut, clear of the hull and shield.
            let (root, mouth) = (screen(side * 3.4 - aim * 8.0), screen(side * 3.4 + aim * 30.0));
            let (hull, mount) = (screen(side * 1.6), screen(side * 3.4 + aim * 2.0));
            alpha.line(hull[0], hull[1], mount[0], mount[1], 4.0, linear_rgba_f([48, 26, 8], 0.9, 1.0));
            let gold = Tag::Gunner.color();
            alpha.line(root[0], root[1], mouth[0], mouth[1], 9.0, linear_rgba_f([48, 26, 8], 0.95, 1.0));
            alpha.line(root[0], root[1], mouth[0], mouth[1], 4.6, linear_rgba_f(gold, 1.0, 1.0));
            add.glow(mouth[0], mouth[1], 11.0, 1.6, linear_rgba_f(gold, 0.9, 1.1));
            add.star_flash(mouth, 12.0, 0.3, time * 3.0, 0.2, linear_rgba_f([255, 236, 190], 0.8, 1.0));
        }
        _ => {}
    }
}

/// Bastion: a steady ring of honeycomb cells just outside the shield.
fn plate([x, y]: [f32; 2], radius: f32, alpha: &mut SdfBatch) {
    const CELL: f32 = 6.5;
    let (w, h) = (CELL * 3.0_f32.sqrt(), CELL * 1.5);
    let reach = (radius * 1.2 / h) as i32 + 1;
    for row in -reach..=reach {
        for col in -reach..=reach {
            let p = [(col as f32 + 0.5 * (row & 1) as f32) * w, row as f32 * h];
            let d = p[0].hypot(p[1]) / radius;
            if !(0.9..1.18).contains(&d) {
                continue;
            }
            let cell = hexagon([x + p[0], y + p[1]], CELL - 0.4, 0.0);
            // Lit from the upper left, like the rest of the ship.
            let lit = 0.5 + 0.5 * (p[1] - p[0]) / (radius * 1.6);
            alpha.polygon(&cell, linear_rgba_f(BASTION, 0.06 + 0.12 * lit, 1.0));
            alpha.polyline_closed(&cell, 1.3, linear_rgba_f(mix_rgb(BASTION, [255, 255, 255], 0.25), 0.3 + 0.4 * lit, 1.0));
        }
    }
}

/// Recent positions of seeking shots, so their trails follow the curve they really flew.
/// Shots have no ids; a shot's previous position is exactly where it was last step.
#[derive(Debug, Default)]
pub struct Trails {
    paths: HashMap<(u32, u32), Vec<Vec2>>,
    next: HashMap<(u32, u32), Vec<Vec2>>,
}

fn trail_colour(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "jackpot" => JACKPOT_GOLD,
        "afterimage" => IMAGE_TEAL,
        "phase_missile" => [110, 245, 215],
        "swarm_carrier" => [255, 150, 90],
        "wingman" => [206, 140, 255],
        _ => return None,
    })
}

fn key(p: Vec2) -> (u32, u32) {
    (p.x.to_bits(), p.y.to_bits())
}

impl Trails {
    pub fn clear(&mut self) {
        self.paths.clear();
    }

    pub fn record(&mut self, state: &SimState) {
        self.next.clear();
        for p in &state.projectiles {
            if p.owner != "player" || trail_colour(&p.weapon_name).is_none() {
                continue;
            }
            let prev = p.prev_pos.unwrap_or(p.pos);
            let mut path = self.paths.remove(&key(prev)).unwrap_or_else(|| vec![prev]);
            if path.len() == TRAIL_POINTS {
                path.remove(0);
            }
            path.push(p.pos);
            self.next.insert(key(p.pos), path);
        }
        std::mem::swap(&mut self.paths, &mut self.next);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        state: &SimState,
        interp: f32,
        cam: Vec2,
        view_w: f32,
        view_h: f32,
        shake: Vec2,
        alpha: &mut SdfBatch,
        add: &mut SdfBatch,
    ) {
        for p in &state.projectiles {
            let Some(col) = trail_colour(&p.weapon_name).filter(|_| p.owner == "player") else {
                continue;
            };
            let Some(path) = self.paths.get(&key(p.pos)) else {
                continue;
            };
            let screen = |at: Vec2| {
                let (x, y) = to_iso_cam(at, cam, view_w, view_h, shake);
                [x, y]
            };
            let gold = p.weapon_name == "jackpot";
            let width = match p.weapon_name.as_str() {
                "jackpot" => 6.5,
                "afterimage" | "wingman" => 2.6,
                _ => 4.0,
            };
            // The last point is the end of this step; the head is drawn part way there.
            let prev = p.prev_pos.unwrap_or(p.pos);
            let mut from = screen(prev + (p.pos - prev) * interp);
            let n = path.len() - 1;
            for (i, &at) in path[..n].iter().enumerate().rev() {
                let k = (i + 1) as f32 / n as f32;
                let to = screen(at);
                alpha.line(from[0], from[1], to[0], to[1], width * k + 0.6, linear_rgba_f(col, 0.7 * k, 1.0));
                if gold {
                    add.line(from[0], from[1], to[0], to[1], width * k * 0.45, linear_rgba_f([255, 240, 170], 0.7 * k, 1.1));
                    if i % 3 == 0 && !state.runtime.reduce_motion {
                        add.comet(to, [to[0], to[1] - 6.0], 2.0, CometStyle::Spark, state.time, hash(i as u32), linear_rgba_f(JACKPOT_GOLD, k, 1.2));
                    }
                }
                from = to;
            }
        }
    }
}
