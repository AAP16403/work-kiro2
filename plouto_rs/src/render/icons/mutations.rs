//! Emblems for the mutation and evolution draft cards. Each key has its own silhouette built from
//! the normalized icon canvas, in the card's tone plus a bright core and a dark slate shade.
use std::f32::consts::{PI, TAU};

use super::canvas::{IconCanvas, BACK_SLATE, CORE_WHITE};
use crate::render::sdf::{mix_rgb, SdfBatch};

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
        "executioner" => executioner,
        "slipstream" => slipstream,
        "cryo_rounds" => cryo_rounds,
        "stormcaller" => stormcaller,
        "aegis_weave" => aegis_weave,
        "scavenger" => scavenger,
        "evo_absolute_zero" => absolute_zero,
        "evo_reaper_protocol" => reaper_protocol,
        "riposte" => riposte,
        "spiked_hull" => spiked_hull,
        "core_power" => core_power,
        "core_cadence" => core_cadence,
        "core_precision" => core_precision,
        "core_hull" => core_hull,
        "core_thruster" => core_thruster,
        "core_barrier" => core_barrier,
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

// ---------------------------------------------------------------------------
// Faceted pieces shared by the newer emblems: a dark seat, then one lit facet per edge.
// ---------------------------------------------------------------------------

/// Light comes from the upper left.
fn shade(rgb: [u8; 3], nx: f32, ny: f32) -> [u8; 3] {
    let lit = 0.5 + 0.5 * (ny.atan2(nx) - 2.2).cos();
    mix_rgb(mix_rgb(rgb, BACK_SLATE, 0.5), mix_rgb(rgb, CORE_WHITE, 0.55), lit)
}

/// Faceted solid. `pts` must be visible from their average point.
fn solid(c: &mut IconCanvas<'_>, pts: &[[f32; 2]], rgb: [u8; 3]) {
    let n = pts.len() as f32;
    let mid = pts
        .iter()
        .fold([0.0, 0.0], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]);
    c.polyline(pts, 0.15, true, BACK_SLATE, 1.0);
    let centre = c.pt(mid[0], mid[1]);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let tone = shade(
            rgb,
            (a[0] + b[0]) * 0.5 - mid[0],
            (a[1] + b[1]) * 0.5 - mid[1],
        );
        let (pa, pb) = (c.pt(a[0], a[1]), c.pt(b[0], b[1]));
        let col = c.rgba(tone, 1.0, 1.05);
        c.alpha.triangle(centre, pa, pb, col);
    }
}

/// Curved blade between two edges with the same number of points.
fn blade(c: &mut IconCanvas<'_>, outer: &[[f32; 2]], inner: &[[f32; 2]], rgb: [u8; 3]) {
    let rim: Vec<[f32; 2]> = outer.iter().chain(inner.iter().rev()).copied().collect();
    c.polyline(&rim, 0.15, true, BACK_SLATE, 1.0);
    for i in 0..outer.len() - 1 {
        let k = i as f32 / (outer.len() - 1) as f32;
        let tone = mix_rgb(mix_rgb(rgb, CORE_WHITE, 0.45), mix_rgb(rgb, BACK_SLATE, 0.3), k);
        let q = [
            c.pt(outer[i][0], outer[i][1]),
            c.pt(outer[i + 1][0], outer[i + 1][1]),
            c.pt(inner[i + 1][0], inner[i + 1][1]),
            c.pt(inner[i][0], inner[i][1]),
        ];
        let col = c.rgba(tone, 1.0, 1.05);
        c.alpha.quad(q[0], q[1], q[2], q[3], col);
    }
    // Honed edge.
    for pair in outer.windows(2) {
        c.line(pair[0][0], pair[0][1], pair[1][0], pair[1][1], 0.06, CORE_WHITE, 0.95);
    }
}

fn hexagon(rad: f32) -> [[f32; 2]; 6] {
    std::array::from_fn(|i| {
        let a = PI * 0.5 + i as f32 * TAU / 6.0;
        [a.cos() * rad, a.sin() * rad]
    })
}

/// The socket every core sits in: bevelled hexagon around a dark window.
fn core_socket(c: &mut IconCanvas<'_>) {
    let col = tone(c);
    solid(c, &hexagon(1.04), col);
    let window: Vec<[f32; 2]> = hexagon(0.80).to_vec();
    c.poly_filled_stroked(&window, Some((mix_rgb(BACK_SLATE, col, 0.14), 1.0)), None);
    glow(c, 0.0, 0.0, 0.85, col, 0.35);
}

fn mirrored(half: &[[f32; 2]]) -> Vec<[f32; 2]> {
    half.iter()
        .copied()
        .chain(half.iter().rev().map(|p| [-p[0], p[1]]))
        .collect()
}

fn core_power(c: &mut IconCanvas<'_>, _t: f32) {
    core_socket(c);
    let star = [
        [0.0, 0.72],
        [0.17, 0.17],
        [0.60, 0.0],
        [0.17, -0.17],
        [0.0, -0.72],
        [-0.17, -0.17],
        [-0.60, 0.0],
        [-0.17, 0.17],
    ];
    let rgb = c.core_tint(0.75);
    solid(c, &star, rgb);
    c.circle(0.0, 0.0, 0.13, CORE_WHITE, 1.0);
}

fn core_cadence(c: &mut IconCanvas<'_>, _t: f32) {
    core_socket(c);
    for x in [-0.46_f32, 0.08] {
        c.polyline(&[[x, 0.44], [x + 0.40, 0.0], [x, -0.44]], 0.21, false, CORE_WHITE, 1.0);
        c.circle(x + 0.40, 0.0, 0.105, CORE_WHITE, 1.0);
    }
}

fn core_precision(c: &mut IconCanvas<'_>, _t: f32) {
    core_socket(c);
    c.ring(0.0, 0.0, 0.40, 0.13, CORE_WHITE, 1.0);
    for (x, y) in [(1.0_f32, 0.0_f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        c.line(x * 0.34, y * 0.34, x * 0.68, y * 0.68, 0.15, CORE_WHITE, 1.0);
    }
    c.circle(0.0, 0.0, 0.11, CORE_WHITE, 1.0);
}

fn core_hull(c: &mut IconCanvas<'_>, _t: f32) {
    core_socket(c);
    c.rrect(0.0, 0.0, 0.34, 1.08, 0.06, CORE_WHITE, 1.0);
    c.rrect(0.0, 0.0, 1.08, 0.34, 0.06, CORE_WHITE, 1.0);
}

fn core_thruster(c: &mut IconCanvas<'_>, _t: f32) {
    core_socket(c);
    let rgb = c.core_tint(0.8);
    solid(
        c,
        &[[0.0, 0.68], [0.52, -0.08], [0.0, 0.10], [-0.52, -0.08]],
        rgb,
    );
    c.line(0.0, -0.12, 0.0, -0.64, 0.19, CORE_WHITE, 1.0);
    c.line(-0.29, -0.24, -0.29, -0.46, 0.13, CORE_WHITE, 0.9);
    c.line(0.29, -0.24, 0.29, -0.46, 0.13, CORE_WHITE, 0.9);
}

fn core_barrier(c: &mut IconCanvas<'_>, _t: f32) {
    core_socket(c);
    let rgb = c.core_tint(0.7);
    solid(c, &mirrored(&[[0.0, 0.64], [0.52, 0.46], [0.40, -0.22], [0.0, -0.66]]), rgb);
    c.line(0.0, 0.36, 0.0, -0.34, 0.12, BACK_SLATE, 0.8);
}

fn executioner(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    // A headsman's axe, leaning into the swing.
    let lean = |p: [f32; 2]| xf(p, [-0.08, 0.0], 0.55, 1.0);
    let (top, butt) = (lean([-0.12, 0.90]), lean([-0.12, -1.06]));
    c.line(top[0], top[1], butt[0], butt[1], 0.30, BACK_SLATE, 1.0);
    c.line(top[0], top[1], butt[0], butt[1], 0.17, [196, 164, 140], 1.0);
    let spike = [[-0.18, 0.62], [-0.68, 0.36], [-0.18, 0.12]].map(lean);
    solid(c, &spike, mix_rgb(col, BACK_SLATE, 0.25));
    let head = [
        [-0.20, 0.68],
        [0.24, 0.66],
        [0.62, 1.00],
        [0.90, 0.56],
        [0.94, 0.10],
        [0.70, -0.46],
        [0.30, 0.02],
        [-0.20, 0.04],
    ]
    .map(lean);
    solid(c, &head, col);
    let edge = [[0.62, 0.98], [0.89, 0.55], [0.92, 0.10], [0.69, -0.43]].map(lean);
    c.polyline(&edge, 0.09, false, CORE_WHITE, 1.0);
    let grip = lean([-0.12, -0.78]);
    solid(c, &hexagon(0.15).map(|p| [p[0] + grip[0], p[1] + grip[1]]), col);
    glow(c, 0.45, 0.2, 0.65, col, 0.28);
}

fn slipstream(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    for (y, tail, w) in [(0.52_f32, -0.72_f32, 0.12_f32), (0.0, -1.02, 0.15), (-0.52, -0.72, 0.12)] {
        let head = 0.10 - y.abs() * 0.5;
        let streak = [c.pt(tail, y), c.pt(head, y + w), c.pt(head, y - w)];
        let paint = c.rgba(col, 0.95, 1.1);
        c.alpha.triangle(streak[0], streak[1], streak[2], paint);
        glow(c, head - 0.2, y, 0.3, col, 0.3);
    }
    let rgb = c.core_tint(0.45);
    solid(c, &[[1.02, 0.0], [0.02, 0.78], [0.30, 0.0], [0.02, -0.78]], rgb);
}

fn cryo_rounds(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let tilt = |p: [f32; 2]| xf(p, [0.08, 0.08], -PI * 0.25, 1.0);
    // Ice slug flying up and to the right, seated in a metal case.
    let slug = [[0.0, 1.02], [0.33, 0.55], [0.33, -0.08], [-0.33, -0.08], [-0.33, 0.55]].map(tilt);
    solid(c, &slug, col);
    let tip = tilt([0.0, 1.0]);
    let foot = tilt([-0.09, -0.02]);
    c.line(tip[0], tip[1], foot[0], foot[1], 0.07, CORE_WHITE, 0.9);
    let case = [[0.34, -0.14], [0.34, -0.72], [-0.34, -0.72], [-0.34, -0.14]].map(tilt);
    solid(c, &case, mix_rgb(col, BACK_SLATE, 0.45));
    let rim = [[0.42, -0.72], [0.42, -0.94], [-0.42, -0.94], [-0.42, -0.72]].map(tilt);
    solid(c, &rim, mix_rgb(col, BACK_SLATE, 0.2));
    for (at, ang, size) in [([-0.66_f32, 0.34], 0.55_f32, 0.34_f32), ([0.44, -0.66], -2.15, 0.30)] {
        let shard = [[0.0, 1.0], [0.34, 0.0], [0.0, -0.45], [-0.34, 0.0]]
            .map(|p| xf(p, at, ang, size));
        solid(c, &shard, mix_rgb(col, CORE_WHITE, 0.4));
    }
    glow(c, 0.45, 0.45, 0.55, col, 0.4);
}

fn stormcaller(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let cloud = mix_rgb(col, BACK_SLATE, 0.22);
    let puffs = [(-0.50_f32, 0.40_f32, 0.34_f32), (-0.02, 0.58, 0.44), (0.48, 0.42, 0.36)];
    for (x, y, r) in puffs {
        c.circle(x, y, r + 0.08, BACK_SLATE, 1.0);
    }
    for (x, y, r) in puffs {
        c.circle(x, y, r, cloud, 1.0);
        c.circle(x - r * 0.18, y + r * 0.22, r * 0.62, mix_rgb(col, CORE_WHITE, 0.3), 1.0);
    }
    c.rrect(0.0, 0.29, 1.34, 0.34, 0.16, cloud, 1.0);
    // Bolt: two sharp slabs.
    let hot = mix_rgb(col, CORE_WHITE, 0.75);
    let top = [c.pt(0.02, 0.22), c.pt(0.42, 0.22), c.pt(-0.38, -0.38), c.pt(-0.02, -0.26)];
    let low = [c.pt(-0.08, -0.22), c.pt(0.30, -0.22), c.pt(-0.30, -1.04), c.pt(-0.04, -0.34)];
    c.polyline(&[[0.22, 0.20], [-0.22, -0.30], [0.10, -0.30], [-0.30, -1.02]], 0.30, false, BACK_SLATE, 0.9);
    let paint = c.rgba(hot, 1.0, 1.2);
    c.alpha.quad(top[0], top[1], top[3], top[2], paint);
    c.alpha.triangle(top[2], top[1], low[1], paint);
    c.alpha.triangle(low[0], low[1], low[2], paint);
    glow(c, -0.1, -0.4, 0.6, col, 0.5);
}

fn aegis_weave(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let shield = mirrored(&[[0.0, 0.98], [0.86, 0.70], [0.70, -0.28], [0.0, -1.0]]);
    solid(c, &shield, col);
    let window: Vec<[f32; 2]> = shield.iter().map(|p| [p[0] * 0.70, p[1] * 0.70]).collect();
    c.poly_filled_stroked(&window, Some((BACK_SLATE, 1.0)), None);
    // Plaited bands: the ones drawn last pass over.
    let pale = mix_rgb(col, CORE_WHITE, 0.6);
    for off in [-0.22_f32, 0.22] {
        c.line(-0.38 + off, -0.26, 0.20 + off, 0.42, 0.13, col, 1.0);
    }
    for off in [-0.22_f32, 0.22] {
        c.line(0.38 + off, -0.26, -0.20 + off, 0.42, 0.20, BACK_SLATE, 1.0);
        c.line(0.38 + off, -0.26, -0.20 + off, 0.42, 0.12, pale, 1.0);
    }
    glow(c, 0.0, 0.1, 0.6, col, 0.3);
}

fn scavenger(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    c.line(0.0, 1.0, 0.0, 0.68, 0.15, col, 1.0);
    for side in [-1.0_f32, 1.0] {
        let jaw = [[0.16 * side, 0.60], [0.74 * side, 0.24], [0.74 * side, -0.26], [0.40 * side, -0.62]];
        c.polyline(&jaw, 0.26, false, BACK_SLATE, 1.0);
        for pair in jaw.windows(2) {
            c.line(pair[0][0], pair[0][1], pair[1][0], pair[1][1], 0.17, mix_rgb(col, CORE_WHITE, 0.15), 1.0);
        }
        c.circle(0.74 * side, 0.24, 0.10, CORE_WHITE, 1.0);
    }
    solid(c, &hexagon(0.24).map(|p| [p[0], p[1] + 0.58]), col);
    let loot = mix_rgb(col, CORE_WHITE, 0.55);
    solid(c, &[[0.0, 0.10], [0.40, -0.34], [0.0, -0.96], [-0.40, -0.34]], loot);
    glow(c, 0.0, -0.4, 0.55, col, 0.45);
}

fn absolute_zero(c: &mut IconCanvas<'_>, t: f32) {
    let col = tone(c);
    let turn = t * 0.25;
    let pale = mix_rgb(col, CORE_WHITE, 0.55);
    for k in 0..6 {
        let a = PI * 0.5 + turn + k as f32 * TAU / 6.0;
        let at = |p: [f32; 2]| xf(p, [0.0, 0.0], a, 1.0);
        let arm = [[0.20, 0.10], [0.76, 0.08], [1.04, 0.0], [0.76, -0.08], [0.20, -0.10]].map(at);
        solid(c, &arm, pale);
        for side in [-1.0_f32, 1.0] {
            let (from, to) = (at([0.52, 0.0]), at([0.76, 0.27 * side]));
            c.line(from[0], from[1], to[0], to[1], 0.11, pale, 1.0);
        }
    }
    solid(c, &hexagon(0.36), col);
    c.circle(0.0, 0.0, 0.12, CORE_WHITE, 1.0);
    glow(c, 0.0, 0.0, 0.95, col, 0.4);
}

fn reaper_protocol(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    c.line(0.30, 0.74, 0.62, -0.98, 0.23, BACK_SLATE, 1.0);
    c.line(0.30, 0.74, 0.62, -0.96, 0.12, [188, 176, 190], 1.0);
    c.line(0.50, -0.14, 0.14, -0.30, 0.12, [188, 176, 190], 1.0);
    let outer = [[0.40, 0.92], [0.02, 1.02], [-0.40, 0.86], [-0.74, 0.54], [-0.92, 0.10], [-0.94, -0.36]];
    let inner = [[0.36, 0.52], [0.04, 0.58], [-0.28, 0.48], [-0.56, 0.24], [-0.76, -0.04], [-0.94, -0.36]];
    blade(c, &outer, &inner, col);
    solid(c, &hexagon(0.26).map(|p| [p[0] + 0.34, p[1] + 0.70]), col);
    c.circle(0.34, 0.70, 0.10, CORE_WHITE, 1.0);
    glow(c, 0.34, 0.70, 0.42, col, 0.8);
}

fn riposte(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    // The cut: a blade that thickens round the circle to its leading tip.
    let at = |k: usize, rad: f32| {
        let a = -PI * 0.15 + k as f32 / 9.0 * TAU * 0.82;
        [a.cos() * rad, a.sin() * rad]
    };
    let outer: [[f32; 2]; 10] = std::array::from_fn(|k| at(9 - k, 1.04));
    let inner: [[f32; 2]; 10] = std::array::from_fn(|k| at(9 - k, 1.02 - 0.36 * (1.0 - (9 - k) as f32 / 10.0).min(1.0) * (k as f32 * 0.6).min(1.0)));
    blade(c, &outer, &inner, col);
    let ship = [[0.0, 0.52], [0.36, -0.36], [0.0, -0.18], [-0.36, -0.36]].map(|p| xf(p, [0.0, -0.02], -PI * 0.2, 1.0));
    let rgb = c.core_tint(0.45);
    solid(c, &ship, rgb);
    let tip = at(9, 0.9);
    glow(c, tip[0], tip[1], 0.45, col, 0.6);
    glow(c, 0.0, 0.0, 0.45, col, 0.25);
}

fn spiked_hull(c: &mut IconCanvas<'_>, _t: f32) {
    let col = tone(c);
    let pale = mix_rgb(col, CORE_WHITE, 0.45);
    for k in 0..6 {
        let a = PI / 3.0 * k as f32 + PI / 6.0 + PI * 0.5;
        let spike = [[0.52, 0.22], [1.10, 0.0], [0.52, -0.22]].map(|p| xf(p, [0.0, 0.0], a, 1.0));
        solid(c, &spike, pale);
    }
    solid(c, &hexagon(0.70), col);
    let window: Vec<[f32; 2]> = hexagon(0.45).to_vec();
    c.poly_filled_stroked(&window, Some((mix_rgb(BACK_SLATE, col, 0.2), 1.0)), None);
    solid(c, &hexagon(0.26), col);
    c.circle(0.0, 0.0, 0.09, CORE_WHITE, 1.0);
    glow(c, 0.0, 0.0, 0.8, col, 0.3);
}
