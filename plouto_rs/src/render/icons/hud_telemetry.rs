//! Ability cluster, HUD vitals/score/combo, Boss personas, and Comms speaker portraits.

use std::f32::consts::{PI, TAU};

use super::canvas::{IconCanvas, BACK_SLATE, CORE_WHITE};
use super::types::IconId;

pub fn draw(id: IconId, c: &mut IconCanvas<'_>) -> bool {
    let col = c.col;
    match id {
        IconId::AbDash => {
            c.polyline(
                &[[-0.68, 0.46], [-0.22, 0.0], [-0.68, -0.46]],
                0.15,
                false,
                col,
                0.65,
            );
            c.poly_filled_stroked(
                &[[0.76, 0.0], [-0.08, 0.56], [0.14, 0.0], [-0.08, -0.56]],
                Some((col, 0.85)),
                Some((CORE_WHITE, 0.08, 1.0)),
            );
        }
        IconId::AbBoost => {
            c.poly_filled_stroked(
                &[
                    [0.12, 0.82],
                    [-0.40, 0.02],
                    [0.02, 0.02],
                    [-0.16, -0.82],
                    [0.44, -0.02],
                    [0.02, -0.02],
                ],
                Some((col, 0.90)),
                Some((CORE_WHITE, 0.08, 1.0)),
            );
        }
        IconId::AbBoostInf => {
            // Pure SDF geometry (guaranteed font-glyph independent for cursor & HUD tests).
            c.ring(-0.34, 0.0, 0.34, 0.15, col, 0.98);
            c.ring(0.34, 0.0, 0.34, 0.15, CORE_WHITE, 0.98);
        }
        IconId::AbUltraBeam => {
            c.ring(-0.52, 0.0, 0.26, 0.13, col, 0.95);
            c.line(-0.22, 0.0, 0.84, 0.0, 0.26, col, 0.92);
            c.add_line(-0.22, 0.0, 0.84, 0.0, 0.12, CORE_WHITE, 0.95);
        }
        IconId::AbUltraTri => {
            c.circle(-0.54, 0.0, 0.18, CORE_WHITE, 1.0);
            for a in [-0.46_f32, 0.0, 0.46] {
                let ex = a.cos() * 0.84;
                let ey = a.sin() * 0.84;
                c.line(-0.42, 0.0, ex, ey, 0.16, col, 0.95);
                c.add_line(-0.42, 0.0, ex, ey, 0.07, CORE_WHITE, 0.95);
            }
        }
        IconId::AbUltraShock => {
            c.circle(0.0, 0.0, 0.20, CORE_WHITE, 1.0);
            c.ring(0.0, 0.0, 0.48, 0.13, col, 0.95);
            c.arc(0.0, 0.0, 0.80, -0.9, 0.9, 0.13, col, 0.95);
            c.arc(0.0, 0.0, 0.80, PI - 0.9, PI + 0.9, 0.13, col, 0.95);
        }
        IconId::AbUltraWave => {
            for rr in [0.36_f32, 0.62, 0.86] {
                let stroke = if rr > 0.7 { 0.16 } else { 0.13 };
                let tint = if rr > 0.7 { CORE_WHITE } else { col };
                c.arc(-0.36, 0.0, rr, -0.78, 0.78, stroke, tint, 0.95);
            }
        }
        IconId::AbUltraCataclysm => {
            let star = IconCanvas::star_poly_pts(6, 0.88, 0.34, 0.0);
            c.poly_filled_stroked(&star, Some((col, 0.42)), Some((CORE_WHITE, 0.12, 0.98)));
            c.circle(0.0, 0.0, 0.24, CORE_WHITE, 1.0);
        }
        IconId::HudHull => {
            c.poly_filled_stroked(
                &[
                    [0.0, 0.42],
                    [0.38, 0.72],
                    [0.76, 0.34],
                    [0.0, -0.74],
                    [-0.76, 0.34],
                    [-0.38, 0.72],
                ],
                Some((col, 0.35)),
                Some((col, 0.14, 0.95)),
            );
            c.line(0.0, -0.24, 0.0, 0.22, 0.13, CORE_WHITE, 0.98);
            c.line(-0.22, 0.0, 0.22, 0.0, 0.13, CORE_WHITE, 0.98);
        }
        IconId::HudShield => {
            c.poly_filled_stroked(
                &[
                    [0.0, 0.78],
                    [0.64, 0.46],
                    [0.54, -0.22],
                    [0.0, -0.78],
                    [-0.54, -0.22],
                    [-0.64, 0.46],
                ],
                Some((col, 0.30)),
                Some((col, 0.14, 0.95)),
            );
            c.line(0.0, -0.46, 0.0, 0.46, 0.12, CORE_WHITE, 0.95);
        }
        IconId::HudWave => {
            c.polyline(
                &[
                    [-0.76, -0.24],
                    [-0.38, 0.36],
                    [0.0, -0.32],
                    [0.38, 0.36],
                    [0.76, -0.24],
                ],
                0.16,
                false,
                col,
                0.95,
            );
            c.circle(0.76, -0.24, 0.12, CORE_WHITE, 1.0);
        }
        IconId::HudScore => {
            let star = IconCanvas::star_poly_pts(5, 0.82, 0.36, 0.314);
            c.poly_filled_stroked(&star, Some((col, 0.35)), Some((col, 0.12, 0.95)));
            c.circle(0.0, 0.0, 0.16, CORE_WHITE, 1.0);
        }
        IconId::HudCombo => {
            c.polyline(
                &[[-0.35, 0.68], [0.22, 0.12], [-0.15, -0.08], [0.42, -0.68]],
                0.18,
                false,
                CORE_WHITE,
                0.98,
            );
            c.ring(0.0, 0.0, 0.78, 0.11, col, 0.80);
        }
        IconId::HudNewHigh => {
            c.poly_filled_stroked(
                &[
                    [-0.68, -0.48],
                    [0.68, -0.48],
                    [0.78, 0.36],
                    [0.32, -0.02],
                    [0.0, 0.64],
                    [-0.32, -0.02],
                    [-0.78, 0.36],
                ],
                Some((col, 0.45)),
                Some((CORE_WHITE, 0.13, 0.98)),
            );
            c.circle(0.0, 0.70, 0.10, CORE_WHITE, 1.0);
            c.circle(-0.78, 0.42, 0.09, CORE_WHITE, 1.0);
            c.circle(0.78, 0.42, 0.09, CORE_WHITE, 1.0);
        }
        IconId::BossAggro => {
            c.line(-0.62, 0.38, -0.10, 0.04, 0.18, col, 0.95);
            c.line(0.62, 0.38, 0.10, 0.04, 0.18, col, 0.95);
            c.poly_filled_stroked(
                &[[-0.44, -0.36], [0.44, -0.36], [0.26, -0.62], [-0.26, -0.62]],
                Some((CORE_WHITE, 0.95)),
                None,
            );
        }
        IconId::BossCautious => {
            c.ring(0.0, 0.0, 0.72, 0.12, col, 0.92);
            c.ring(0.0, 0.0, 0.36, 0.12, CORE_WHITE, 0.95);
            c.line(-0.84, 0.0, 0.84, 0.0, 0.09, col, 0.72);
        }
        IconId::BossTrickster => {
            c.poly_filled_stroked(
                &[[0.0, 0.78], [0.62, 0.0], [0.0, -0.78], [-0.62, 0.0]],
                Some((col, 0.30)),
                Some((col, 0.13, 0.95)),
            );
            c.circle(-0.22, 0.06, 0.11, CORE_WHITE, 1.0);
            c.circle(0.22, -0.06, 0.11, CORE_WHITE, 1.0);
        }
        IconId::BossEnraged | IconId::GdBossRage => {
            c.poly_filled_stroked(
                &[[0.0, 0.86], [0.76, -0.62], [-0.76, -0.62]],
                Some((col, 0.38)),
                Some((col, 0.14, 0.98)),
            );
            c.line(0.0, 0.34, 0.0, -0.14, 0.16, CORE_WHITE, 0.98);
            c.circle(0.0, -0.38, 0.11, CORE_WHITE, 1.0);
        }
        IconId::HudAutoOn | IconId::HudAutoOff => {
            let on = id == IconId::HudAutoOn;
            let a = if on { 0.95 } else { 0.45 };
            for oy in [-0.36_f32, 0.0, 0.36] {
                c.line(-0.66, oy, 0.22, oy, 0.15, col, a);
                c.circle(0.50, oy, 0.12, if on { CORE_WHITE } else { col }, a);
            }
            if !on {
                c.line(-0.70, 0.70, 0.70, -0.70, 0.15, [255, 110, 120], 0.95);
            }
        }
        IconId::HudPause => {
            c.rrect(-0.28, 0.0, 0.30, 1.12, 0.08, col, 0.98);
            c.rrect(0.28, 0.0, 0.30, 1.12, 0.08, col, 0.98);
        }
        IconId::CommsFlight | IconId::SetPodStyle => {
            c.circle(0.0, 0.0, 0.56, [24, 52, 82], 0.96);
            c.ring(0.0, 0.0, 0.58, 0.11, col, 0.95);
            c.rrect(0.0, 0.04, 0.64, 0.28, 0.14, BACK_SLATE, 0.98);
            c.circle(-0.16, 0.04, 0.09, CORE_WHITE, 1.0);
            c.circle(0.16, 0.04, 0.09, CORE_WHITE, 1.0);
        }
        IconId::CommsThreat => {
            c.poly_filled_stroked(
                &[[0.0, 0.74], [0.70, 0.0], [0.0, -0.74], [-0.70, 0.0]],
                Some((BACK_SLATE, 0.96)),
                Some((col, 0.14, 0.98)),
            );
            c.circle(0.0, 0.0, 0.18, CORE_WHITE, 1.0);
            c.line(-0.42, 0.26, -0.16, 0.06, 0.12, col, 0.95);
            c.line(0.42, 0.26, 0.16, 0.06, 0.12, col, 0.95);
        }
        IconId::CommsHull => {
            c.poly_filled_stroked(
                &[[0.0, 0.78], [0.74, -0.60], [-0.74, -0.60]],
                Some((col, 0.28)),
                Some((col, 0.14, 0.98)),
            );
            c.line(0.0, 0.28, 0.0, -0.16, 0.15, CORE_WHITE, 0.98);
            c.circle(0.0, -0.38, 0.10, CORE_WHITE, 1.0);
        }
        IconId::CommsSystems => {
            c.ring(0.0, 0.0, 0.52, 0.15, col, 0.95);
            for i in 0..6 {
                let a = TAU * i as f32 / 6.0;
                c.line(
                    a.cos() * 0.56,
                    a.sin() * 0.56,
                    a.cos() * 0.78,
                    a.sin() * 0.78,
                    0.16,
                    CORE_WHITE,
                    0.95,
                );
            }
        }
        IconId::CommsRelic => {
            c.poly_filled_stroked(
                &[
                    [0.0, 0.80],
                    [0.52, 0.16],
                    [0.38, -0.66],
                    [-0.38, -0.66],
                    [-0.52, 0.16],
                ],
                Some((col, 0.35)),
                Some((CORE_WHITE, 0.13, 0.98)),
            );
            c.circle(0.0, 0.0, 0.18, CORE_WHITE, 1.0);
        }
        IconId::CommsArena => {
            c.ring(0.0, 0.0, 0.72, 0.11, col, 0.92);
            c.arc(0.0, 0.0, 0.42, 0.2, 2.2, 0.13, CORE_WHITE, 0.95);
            c.arc(0.0, 0.0, 0.42, 3.3, 5.4, 0.13, CORE_WHITE, 0.95);
            c.circle(0.0, 0.0, 0.12, CORE_WHITE, 1.0);
        }
        _ => return false,
    }
    true
}
