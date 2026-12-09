//! Custom weapon-specific 2D aim reticles (`RetBasic`..`RetMortar`).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6, PI, TAU};

use super::canvas::{IconCanvas, CORE_WHITE};
use super::types::IconId;

pub fn draw(id: IconId, c: &mut IconCanvas<'_>) -> bool {
    let col = c.col;
    match id {
        IconId::RetBasic => {
            c.ring(0.0, 0.0, 0.44, 0.11, col, 0.9);
            for k in 0..4 {
                let a = FRAC_PI_2 * k as f32;
                c.line(
                    a.cos() * 0.56,
                    a.sin() * 0.56,
                    a.cos() * 0.90,
                    a.sin() * 0.90,
                    0.11,
                    col,
                    0.95,
                );
            }
            c.circle(0.0, 0.0, 0.11, CORE_WHITE, 1.0);
        }
        IconId::RetHeavy => {
            for (sx, sy) in [(1.0_f32, 1.0_f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                c.polyline(
                    &[
                        [sx * 0.42, sy * 0.78],
                        [sx * 0.78, sy * 0.78],
                        [sx * 0.78, sy * 0.42],
                    ],
                    0.13,
                    false,
                    col,
                    0.95,
                );
            }
            c.ring(0.0, 0.0, 0.24, 0.09, CORE_WHITE, 0.95);
        }
        IconId::RetRapid => {
            let spin = if c.reduce_motion { 0.0 } else { c.time * 2.2 };
            for i in 0..4 {
                let a = spin + FRAC_PI_2 * i as f32;
                c.line(
                    a.cos() * 0.32,
                    a.sin() * 0.32,
                    a.cos() * 0.86,
                    a.sin() * 0.86,
                    0.13,
                    col,
                    0.95,
                );
            }
            c.circle(0.0, 0.0, 0.12, CORE_WHITE, 1.0);
        }
        IconId::RetRailgun => {
            c.line(-0.92, 0.0, 0.92, 0.0, 0.09, col, 0.78);
            c.line(0.0, -0.92, 0.0, 0.92, 0.09, col, 0.78);
            c.line(-0.56, 0.56, -0.20, 0.20, 0.12, CORE_WHITE, 0.95);
            c.line(0.56, -0.56, 0.20, -0.20, 0.12, CORE_WHITE, 0.95);
            c.circle(0.0, 0.0, 0.13, CORE_WHITE, 1.0);
        }
        IconId::RetSpread => {
            c.arc(0.0, 0.0, 0.74, -0.55, 0.55, 0.13, col, 0.95);
            c.arc(0.0, 0.0, 0.74, PI - 0.55, PI + 0.55, 0.13, col, 0.95);
            c.arc(
                0.0,
                0.0,
                0.44,
                FRAC_PI_2 - 0.60,
                FRAC_PI_2 + 0.60,
                0.11,
                CORE_WHITE,
                0.95,
            );
            c.circle(0.0, 0.0, 0.10, CORE_WHITE, 1.0);
        }
        IconId::RetPlasma => {
            let rot = if c.reduce_motion { 0.0 } else { c.time * 1.4 };
            for i in 0..3 {
                let a = rot + TAU * i as f32 / 3.0;
                c.arc(0.0, 0.0, 0.72, a - 0.35, a + 0.35, 0.12, col, 0.92);
                c.circle(a.cos() * 0.38, a.sin() * 0.38, 0.11, CORE_WHITE, 1.0);
            }
        }
        IconId::RetFlak => {
            c.ring(0.0, 0.0, 0.74, 0.10, col, 0.85);
            for i in 0..6 {
                let a =
                    0.25 + FRAC_PI_3 * i as f32 + if i % 2 == 0 { 0.0 } else { FRAC_PI_6 * 0.1 };
                c.circle(a.cos() * 0.36, a.sin() * 0.36, 0.085, CORE_WHITE, 0.95);
            }
        }
        IconId::RetMortar => {
            c.ring(0.0, 0.0, 0.82, 0.10, col, 0.84);
            c.ring(0.0, 0.0, 0.44, 0.10, CORE_WHITE, 0.92);
            for (dx, dy) in [(0.0_f32, 1.0_f32), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)] {
                c.line(dx * 0.30, dy * 0.30, dx * 0.96, dy * 0.96, 0.12, col, 0.95);
            }
            c.circle(0.0, 0.0, 0.10, CORE_WHITE, 1.0);
        }
        _ => return false,
    }
    true
}
