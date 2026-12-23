//! Emblems for the mutation and evolution draft cards. Each key has its own silhouette built from
//! the normalized icon canvas, in the card's tone plus a bright core and a dark slate shade.
use std::f32::consts::{PI, TAU};

use super::canvas::{IconCanvas, BACK_SLATE, CORE_WHITE};
use crate::render::sdf::SdfBatch;

/// Draws the emblem for a mutation or evolution `key`. Returns false for an unknown key.
/// `alpha` and `add` are the same batches the card uses; `time` drives the slow spin of the
/// moving parts, which holds still when `reduce_motion` is set.
#[allow(clippy::too_many_arguments)]
pub fn draw_mutation_icon(
    key: &str,
    cx: f32,
    cy: f32,
    r: f32,
    color: [u8; 3],
    time: f32,
    reduce_motion: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) -> bool {
    let draw: fn(&mut IconCanvas<'_>, f32) = match key {
        "twin_barrels" => twin_barrels,
        "chain_arc" => chain_arc,
        "dash_missiles" => phase_missiles,
        "ricochet_split" => prism_split,
        "orbit_blades" => orbital_blades,
        "piercing_core" => rail_core,
        "shock_nova" => pulse_nova,
        "magnet_surge" => tractor_core,
        "rapid_overclock" => hair_trigger,
        "volatile_kills" => detonator,
        "mini_drone" => wingman_pod,
        "ultra_dynamo" => core_dynamo,
        "evo_storm_lattice" => storm_lattice,
        "evo_bullet_tempest" => bullet_tempest,
        "evo_solar_halo" => solar_halo,
        "evo_singularity_lance" => singularity_lance,
        "evo_swarm_carrier" => swarm_carrier,
        "evo_phantom_drive" => phantom_drive,
        _ => return false,
    };
    let mut c = IconCanvas {
        alpha,
        add,
        cx,
        cy,
        r: r * 0.94,
        col: color,
        opacity: 1.0,
        time,
        reduce_motion,
    };
    c.backdrop_glow(1.12, 0.22);
    let spin = if reduce_motion { 0.0 } else { time };
    draw(&mut c, spin);
    true
}

fn tone(c: &IconCanvas<'_>) -> [u8; 3] {
    c.col
}

/// Thick arc in canvas units; `rad` is the radius, `w` the stroke width.
#[allow(clippy::too_many_arguments)]
fn arc(
    c: &mut IconCanvas<'_>,
    x: f32,
    y: f32,
    rad: f32,
    w: f32,
    start: f32,
    sweep: f32,
    rgb: [u8; 3],
    a: f32,
) {
    let p = c.pt(x, y);
    let col = c.rgba(rgb, a, 1.0);
    c.alpha
        .arc(p[0], p[1], rad * c.r, (w * c.r).max(0.9), start, sweep, col);
}

/// Soft additive glow at a canvas point.
fn glow(c: &mut IconCanvas<'_>, x: f32, y: f32, rad: f32, rgb: [u8; 3], a: f32) {
    let p = c.pt(x, y);
    let col = c.rgba(rgb, a, 1.4);
    c.add.glow(p[0], p[1], rad * c.r, 1.7, col);
}

/// Rotates `p` by `ang`, scales it, then moves it by `off`.
fn xf(p: [f32; 2], off: [f32; 2], ang: f32, sc: f32) -> [f32; 2] {
    let (s, co) = ang.sin_cos();
    [
        off[0] + (p[0] * co - p[1] * s) * sc,
        off[1] + (p[0] * s + p[1] * co) * sc,
    ]
}

fn twin_barrels(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    for y in [-0.28_f32, 0.28] {
        c.rrect(-0.05, y, 1.35, 0.22, 0.08, col, 1.0);
        c.line(-0.62, y, 0.52, y, 0.05, BACK_SLATE, 0.85);
        c.rrect(0.62, y, 0.12, 0.28, 0.03, CORE_WHITE, 1.0);
        c.add_line(0.72, y, 0.98, y, 0.1, col, 1.0);
    }
    c.rrect(-0.62, 0.0, 0.14, 0.86, 0.05, col, 1.0);
    glow(c, 0.98, 0.28, 0.2, col, 0.5);
    glow(c, 0.98, -0.28, 0.2, col, 0.5);
}

fn chain_arc(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let bolt = [[-0.55, 0.85], [0.05, 0.2], [-0.3, 0.1], [0.45, -0.85]];
    c.polyline(&bolt, 0.14, false, col, 1.0);
    c.polyline(&bolt, 0.04, false, CORE_WHITE, 1.0);
    c.circle(-0.55, 0.85, 0.14, col, 1.0);
    c.circle(0.45, -0.85, 0.14, col, 1.0);
    glow(c, 0.0, 0.0, 0.7, col, 0.25);
}

fn phase_missiles(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    // Nose-up rocket outline, tilted to fly up and to the right.
    let rocket = [
        [0.0, 0.5],
        [0.17, 0.15],
        [0.17, -0.4],
        [-0.17, -0.4],
        [-0.17, 0.15],
    ];
    let tilt = -PI * 0.25;
    for (off, sc) in [
        ([-0.3, -0.26], 0.72),
        ([0.3, 0.26], 0.72),
        ([0.0, 0.0], 0.9),
    ] {
        let pts: Vec<[f32; 2]> = rocket.iter().map(|&p| xf(p, off, tilt, sc)).collect();
        c.poly_filled_stroked(&pts, Some((col, 1.0)), None);
        let tail = xf([0.0, -0.46], off, tilt, sc);
        c.circle(tail[0], tail[1], 0.07, CORE_WHITE, 1.0);
    }
}

fn prism_split(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let prism = [[0.0, 0.6], [-0.5, -0.4], [0.5, -0.4]];
    c.poly_filled_stroked(&prism, Some((col, 0.35)), Some((col, 0.08, 1.0)));
    c.line(-0.95, 0.2, -0.22, 0.02, 0.1, CORE_WHITE, 1.0);
    c.line(0.22, 0.04, 0.95, 0.5, 0.1, col, 1.0);
    c.line(0.22, 0.04, 0.95, -0.5, 0.1, col, 1.0);
    glow(c, 0.0, 0.0, 0.5, col, 0.35);
}

fn orbital_blades(c: &mut IconCanvas<'_>, t: f32) {
    let col = tone(c);
    c.ring(0.0, 0.0, 0.7, 0.025, col, 0.35);
    for k in 0..3 {
        let start = t * 1.3 + k as f32 * (TAU / 3.0);
        arc(c, 0.0, 0.0, 0.7, 0.14, start, 0.9, col, 1.0);
        c.circle(
            0.7 * (start + 0.45).cos(),
            0.7 * (start + 0.45).sin(),
            0.09,
            CORE_WHITE,
            1.0,
        );
    }
    c.circle(0.0, 0.0, 0.14, CORE_WHITE, 1.0);
}

fn rail_core(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    c.line(-0.9, 0.0, 0.6, 0.0, 0.1, col, 1.0);
    let head = [[0.95, 0.0], [0.5, 0.26], [0.5, -0.26]];
    c.poly_filled_stroked(&head, Some((CORE_WHITE, 1.0)), None);
    c.ring(-0.4, 0.0, 0.32, 0.07, col, 1.0);
    c.ring(0.0, 0.0, 0.32, 0.07, col, 1.0);
    glow(c, 0.95, 0.0, 0.35, col, 0.6);
}

fn pulse_nova(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    c.circle(0.0, 0.0, 0.22, CORE_WHITE, 1.0);
    c.ring(0.0, 0.0, 0.5, 0.06, col, 1.0);
    c.ring(0.0, 0.0, 0.88, 0.04, col, 0.5);
    for k in 0..8 {
        let a = k as f32 * (TAU / 8.0);
        c.line(
            0.62 * a.cos(),
            0.62 * a.sin(),
            0.98 * a.cos(),
            0.98 * a.sin(),
            0.09,
            col,
            1.0,
        );
    }
    glow(c, 0.0, 0.0, 0.8, col, 0.3);
}

fn tractor_core(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    // Horseshoe magnet: the lower half of a ring, open upward.
    arc(c, 0.0, 0.1, 0.5, 0.2, PI, PI, col, 1.0);
    c.rrect(-0.5, 0.55, 0.22, 0.42, 0.04, col, 1.0);
    c.rrect(0.5, 0.55, 0.22, 0.42, 0.04, col, 1.0);
    c.rrect(-0.5, 0.86, 0.24, 0.16, 0.03, CORE_WHITE, 1.0);
    c.rrect(0.5, 0.86, 0.24, 0.16, 0.03, BACK_SLATE, 1.0);
    arc(c, 0.0, 0.1, 0.9, 0.04, PI * 0.15, PI * 0.7, col, 0.5);
    arc(c, 0.0, 0.1, 0.9, 0.04, PI * 1.15, PI * 0.7, col, 0.5);
}

fn hair_trigger(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    for (k, x) in [-0.62_f32, -0.12, 0.38].into_iter().enumerate() {
        let rgb = if k == 2 { CORE_WHITE } else { col };
        c.polyline(
            &[[x, 0.55], [x + 0.42, 0.0], [x, -0.55]],
            0.15,
            false,
            rgb,
            1.0,
        );
    }
    glow(c, 0.5, 0.0, 0.7, col, 0.3);
}

fn detonator(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    c.circle(-0.05, -0.15, 0.58, col, 1.0);
    c.circle(-0.05, -0.15, 0.44, BACK_SLATE, 0.9);
    c.circle(-0.22, 0.0, 0.1, CORE_WHITE, 1.0);
    c.line(0.3, 0.3, 0.7, 0.62, 0.08, col, 1.0);
    // Eight-point spark at the fuse tip.
    let star: Vec<[f32; 2]> = (0..16)
        .map(|k| {
            let a = k as f32 * (TAU / 16.0);
            let rad = if k % 2 == 0 { 0.34 } else { 0.14 };
            [0.74 + rad * a.cos(), 0.7 + rad * a.sin()]
        })
        .collect();
    c.poly_filled_stroked(&star, Some((CORE_WHITE, 1.0)), None);
}

fn wingman_pod(c: &mut IconCanvas<'_>, t: f32) {
    let col = tone(c);
    c.rrect(0.0, 0.0, 0.7, 0.36, 0.14, col, 1.0);
    c.circle(0.0, 0.0, 0.11, CORE_WHITE, 1.0);
    for (x, y) in [(-0.5_f32, 0.5_f32), (0.5, 0.5)] {
        c.line(x * 0.5, 0.18, x, y, 0.07, BACK_SLATE, 1.0);
        // Rotor blades turn with the spin.
        for k in 0..2 {
            let a = t * 6.0 + k as f32 * PI;
            c.line(
                x + 0.36 * a.cos(),
                y + 0.1 * a.sin(),
                x - 0.36 * a.cos(),
                y - 0.1 * a.sin(),
                0.08,
                CORE_WHITE,
                0.9,
            );
        }
    }
    glow(c, 0.0, 0.0, 0.6, col, 0.25);
}

fn core_dynamo(c: &mut IconCanvas<'_>, t: f32) {
    let col = tone(c);
    c.ring(0.0, 0.0, 0.55, 0.14, col, 1.0);
    for k in 0..6 {
        let a = t * 0.8 + k as f32 * (TAU / 6.0);
        c.line(
            0.55 * a.cos(),
            0.55 * a.sin(),
            0.9 * a.cos(),
            0.9 * a.sin(),
            0.18,
            col,
            1.0,
        );
    }
    c.circle(0.0, 0.0, 0.22, CORE_WHITE, 1.0);
    glow(c, 0.0, 0.0, 0.9, col, 0.2);
}

fn storm_lattice(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let hex: Vec<[f32; 2]> = (0..6)
        .map(|k| {
            let a = PI / 6.0 + k as f32 * (TAU / 6.0);
            [0.85 * a.cos(), 0.85 * a.sin()]
        })
        .collect();
    c.polyline(&hex, 0.07, true, col, 1.0);
    for p in &hex {
        c.line(0.0, 0.0, p[0], p[1], 0.04, col, 0.55);
    }
    c.polyline(
        &[[0.12, 0.72], [-0.34, -0.02], [0.06, -0.02], [-0.14, -0.72]],
        0.13,
        false,
        CORE_WHITE,
        1.0,
    );
    glow(c, 0.0, 0.0, 0.7, col, 0.3);
}

fn bullet_tempest(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    for k in 0..14 {
        let a = k as f32 * (TAU / 14.0);
        c.line(
            0.42 * a.cos(),
            0.42 * a.sin(),
            0.92 * a.cos(),
            0.92 * a.sin(),
            0.075,
            col,
            1.0,
        );
    }
    c.circle(0.0, 0.0, 0.16, CORE_WHITE, 1.0);
    glow(c, 0.0, 0.0, 0.5, col, 0.3);
}

fn solar_halo(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    for k in 0..8 {
        let a = k as f32 * (TAU / 8.0);
        let inner = 0.5;
        let outer = if k % 2 == 0 { 0.98 } else { 0.8 };
        c.line(
            inner * a.cos(),
            inner * a.sin(),
            outer * a.cos(),
            outer * a.sin(),
            0.1,
            col,
            1.0,
        );
    }
    c.circle(0.0, 0.0, 0.38, col, 1.0);
    c.circle(0.0, 0.0, 0.2, CORE_WHITE, 1.0);
    glow(c, 0.0, 0.0, 0.85, col, 0.35);
}

fn singularity_lance(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    c.circle(0.0, 0.0, 0.45, BACK_SLATE, 1.0);
    c.ring(0.0, 0.0, 0.45, 0.1, col, 1.0);
    c.ring(0.0, 0.0, 0.76, 0.04, col, 0.5);
    c.line(-0.95, 0.95, 0.95, -0.95, 0.12, CORE_WHITE, 1.0);
    glow(c, 0.0, 0.0, 0.75, col, 0.35);
}

fn swarm_carrier(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let hull = [[0.0, 0.6], [0.55, -0.4], [0.0, -0.15], [-0.55, -0.4]];
    c.poly_filled_stroked(&hull, Some((col, 1.0)), None);
    c.circle(0.0, 0.1, 0.1, CORE_WHITE, 1.0);
    for k in 0..5 {
        let a = PI * 0.5 + k as f32 * (TAU / 5.0);
        let (s, co) = a.sin_cos();
        let tip = [0.96 * co, 0.96 * s];
        let base = [0.7 * co, 0.7 * s];
        let side = [-s * 0.13, co * 0.13];
        let tri = [
            tip,
            [base[0] + side[0], base[1] + side[1]],
            [base[0] - side[0], base[1] - side[1]],
        ];
        c.poly_filled_stroked(&tri, Some((CORE_WHITE, 1.0)), None);
    }
}

fn phantom_drive(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let ship = [[0.0, 0.6], [0.5, -0.4], [0.0, -0.1], [-0.5, -0.4]];
    // Two fading afterimages trail the live ship along the dash line.
    for (off, a) in [([-0.62_f32, -0.2], 0.25_f32), ([-0.3, -0.1], 0.5)] {
        let pts: Vec<[f32; 2]> = ship
            .iter()
            .map(|&p| [p[0] + off[0], p[1] + off[1]])
            .collect();
        c.poly_filled_stroked(&pts, Some((col, a)), Some((col, 0.05, a)));
    }
    c.poly_filled_stroked(&ship, Some((CORE_WHITE, 1.0)), Some((col, 0.06, 1.0)));
    c.line(-0.9, -0.55, -0.6, -0.35, 0.05, col, 0.6);
    glow(c, 0.0, 0.0, 0.6, col, 0.25);
}
