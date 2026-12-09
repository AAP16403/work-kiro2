//! UI navigation actions, Settings row icons, and visual input glyphs
//! (Keyboard keycaps, Mouse LMB/RMB, Xbox buttons/sticks/triggers, Touch sticks).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::canvas::{IconCanvas, CORE_WHITE};
use super::types::IconId;

pub fn draw(id: IconId, c: &mut IconCanvas<'_>) -> bool {
    let col = c.col;
    let dark_cap = [20, 38, 64];
    match id {
        IconId::NavPlay | IconId::NavResume => {
            c.poly_filled_stroked(
                &[[0.68, 0.0], [-0.48, 0.64], [-0.48, -0.64]],
                Some((col, 0.85)),
                Some((CORE_WHITE, 0.10, 0.98)),
            );
        }
        IconId::NavDaily => {
            c.rrect_outline(0.0, -0.08, 1.24, 1.12, 0.18, 0.12, col, 0.95);
            c.line(-0.34, 0.68, -0.34, 0.38, 0.13, CORE_WHITE, 0.98);
            c.line(0.34, 0.68, 0.34, 0.38, 0.13, CORE_WHITE, 0.98);
            c.poly_filled_stroked(
                &[[0.0, 0.22], [0.24, -0.08], [0.0, -0.38], [-0.24, -0.08]],
                Some((CORE_WHITE, 0.95)),
                None,
            );
        }
        IconId::NavHangar => return super::systems::draw(IconId::GdHangar, c),
        IconId::NavSettings => {
            c.ring(0.0, 0.0, 0.48, 0.18, col, 0.95);
            for i in 0..6 {
                let a = TAU * i as f32 / 6.0;
                c.line(
                    a.cos() * 0.54,
                    a.sin() * 0.54,
                    a.cos() * 0.80,
                    a.sin() * 0.80,
                    0.20,
                    CORE_WHITE,
                    0.98,
                );
            }
        }
        IconId::NavGuide => {
            c.poly_filled_stroked(
                &[[-0.70, 0.52], [0.0, 0.36], [0.0, -0.56], [-0.70, -0.40]],
                Some((col, 0.28)),
                Some((col, 0.12, 0.96)),
            );
            c.poly_filled_stroked(
                &[[0.70, 0.52], [0.0, 0.36], [0.0, -0.56], [0.70, -0.40]],
                Some((col, 0.28)),
                Some((CORE_WHITE, 0.12, 0.96)),
            );
        }
        IconId::NavQuit => {
            c.line(-0.52, -0.52, 0.52, 0.52, 0.19, col, 0.98);
            c.line(-0.52, 0.52, 0.52, -0.52, 0.19, CORE_WHITE, 0.98);
        }
        IconId::NavRetry => {
            c.arc(0.0, 0.0, 0.60, 0.4, TAU - 0.5, 0.16, col, 0.95);
            c.poly_filled_stroked(
                &[[0.76, 0.26], [0.36, 0.56], [0.26, 0.12]],
                Some((CORE_WHITE, 0.98)),
                None,
            );
        }
        IconId::NavBack => {
            c.line(-0.62, 0.0, 0.62, 0.0, 0.16, col, 0.95);
            c.polyline(
                &[[-0.12, 0.48], [-0.62, 0.0], [-0.12, -0.48]],
                0.16,
                false,
                CORE_WHITE,
                0.98,
            );
        }
        IconId::NavPrev => c.polyline(
            &[[0.28, 0.54], [-0.34, 0.0], [0.28, -0.54]],
            0.18,
            false,
            CORE_WHITE,
            0.98,
        ),
        IconId::NavNext => c.polyline(
            &[[-0.28, 0.54], [0.34, 0.0], [-0.28, -0.54]],
            0.18,
            false,
            CORE_WHITE,
            0.98,
        ),

        IconId::SetDisplay => {
            c.rrect_outline(0.0, 0.10, 1.46, 0.96, 0.14, 0.13, col, 0.95);
            c.line(0.0, -0.40, 0.0, -0.68, 0.16, col, 0.95);
            c.line(-0.42, -0.70, 0.42, -0.70, 0.14, CORE_WHITE, 0.98);
        }
        IconId::SetAutofire => return super::hud_telemetry::draw(IconId::HudAutoOn, c),
        IconId::SetGamepad => {
            c.rrect(0.0, 0.06, 1.32, 0.68, 0.30, col, 0.25);
            c.rrect_outline(0.0, 0.06, 1.32, 0.68, 0.30, 0.12, col, 0.95);
            c.line(-0.36, 0.06, -0.16, 0.06, 0.11, CORE_WHITE, 0.98);
            c.line(-0.26, -0.04, -0.26, 0.16, 0.11, CORE_WHITE, 0.98);
            c.circle(0.32, 0.14, 0.08, CORE_WHITE, 1.0);
            c.circle(0.42, 0.02, 0.08, col, 1.0);
        }
        IconId::SetVibration => {
            c.rrect(0.0, 0.0, 0.66, 0.98, 0.14, col, 0.35);
            c.rrect_outline(0.0, 0.0, 0.66, 0.98, 0.14, 0.11, col, 0.95);
            c.arc(-0.52, 0.0, 0.32, 2.3, 4.0, 0.12, CORE_WHITE, 0.95);
            c.arc(0.52, 0.0, 0.32, -0.8, 0.8, 0.12, CORE_WHITE, 0.95);
        }
        IconId::SetDeadzone => {
            c.ring(0.0, 0.0, 0.72, 0.11, col, 0.95);
            c.ring(0.0, 0.0, 0.32, 0.11, CORE_WHITE, 0.98);
            c.circle(0.0, 0.0, 0.12, CORE_WHITE, 1.0);
        }
        IconId::SetArenaScale => {
            c.rrect_outline(0.0, 0.0, 1.24, 1.24, 0.12, 0.12, col, 0.95);
            c.polyline(
                &[[-0.44, 0.12], [-0.44, 0.44], [-0.12, 0.44]],
                0.12,
                false,
                CORE_WHITE,
                0.98,
            );
            c.polyline(
                &[[0.44, -0.12], [0.44, -0.44], [0.12, -0.44]],
                0.12,
                false,
                CORE_WHITE,
                0.98,
            );
        }
        IconId::SetMusic => {
            c.line(-0.26, -0.32, -0.26, 0.56, 0.13, col, 0.95);
            c.line(0.42, -0.22, 0.42, 0.64, 0.13, col, 0.95);
            c.line(-0.26, 0.56, 0.42, 0.64, 0.16, CORE_WHITE, 0.98);
            c.circle(-0.40, -0.36, 0.18, col, 0.98);
            c.circle(0.28, -0.26, 0.18, CORE_WHITE, 1.0);
        }
        IconId::SetSfx => {
            c.poly_filled_stroked(
                &[
                    [-0.64, 0.22],
                    [-0.32, 0.22],
                    [0.08, 0.58],
                    [0.08, -0.58],
                    [-0.32, -0.22],
                    [-0.64, -0.22],
                ],
                Some((col, 0.92)),
                None,
            );
            c.arc(0.18, 0.0, 0.36, -0.75, 0.75, 0.13, CORE_WHITE, 0.98);
            c.arc(0.22, 0.0, 0.64, -0.75, 0.75, 0.13, col, 0.95);
        }
        IconId::SetShake => {
            c.rrect(-0.14, 0.08, 0.96, 0.86, 0.14, col, 0.28);
            c.rrect_outline(0.12, -0.08, 0.96, 0.86, 0.14, 0.12, CORE_WHITE, 0.96);
        }
        IconId::SetFx => {
            let star = IconCanvas::star_poly_pts(4, 0.82, 0.24, 0.0);
            c.poly_filled_stroked(&star, Some((col, 0.45)), Some((CORE_WHITE, 0.11, 0.98)));
            c.circle(0.56, 0.54, 0.10, CORE_WHITE, 1.0);
        }
        IconId::SetMotion => {
            c.ring(0.0, 0.0, 0.66, 0.12, col, 0.95);
            c.rrect(-0.18, 0.0, 0.20, 0.62, 0.06, CORE_WHITE, 0.98);
            c.rrect(0.18, 0.0, 0.20, 0.62, 0.06, CORE_WHITE, 0.98);
        }
        IconId::SetColorblind => {
            c.arc(0.0, -0.22, 0.66, 0.15, PI - 0.15, 0.14, col, 0.95);
            c.circle(-0.34, 0.08, 0.24, [255, 145, 55], 0.95);
            c.circle(0.34, 0.08, 0.24, [60, 215, 255], 0.95);
        }
        IconId::SetContrast => {
            c.ring(0.0, 0.0, 0.70, 0.13, col, 0.95);
            c.sector(0.0, 0.0, 0.64, -FRAC_PI_2, FRAC_PI_2, CORE_WHITE, 0.92);
        }

        // Visual keycaps & Xbox/Touch controls
        IconId::InWasd | IconId::InArrows => {
            let caps = [[0.0, 0.34], [-0.54, -0.24], [0.0, -0.24], [0.54, -0.24]];
            for [kx, ky] in caps {
                c.rrect(kx, ky, 0.48, 0.48, 0.10, dark_cap, 0.95);
                c.rrect_outline(kx, ky, 0.48, 0.48, 0.10, 0.08, col, 0.92);
                c.circle(kx, ky, 0.09, CORE_WHITE, 0.95);
            }
        }
        IconId::InSpace | IconId::InShift | IconId::InEnter | IconId::InEsc | IconId::InQ => {
            let w = match id {
                IconId::InSpace => 1.56,
                IconId::InShift => 1.44,
                IconId::InQ => 0.96,
                _ => 1.28,
            };
            let h = if id == IconId::InQ { 0.86 } else { 0.64 };
            c.rrect(0.0, 0.0, w, h, 0.15, dark_cap, 0.95);
            c.rrect_outline(0.0, 0.0, w, h, 0.15, 0.10, col, 0.96);
            c.line(-w * 0.24, 0.0, w * 0.24, 0.0, 0.11, CORE_WHITE, 0.95);
        }
        IconId::InLmb | IconId::InRmb => {
            let left = id == IconId::InLmb;
            c.rrect(0.0, 0.0, 0.96, 1.38, 0.44, [16, 30, 50], 0.96);
            c.rrect_outline(0.0, 0.0, 0.96, 1.38, 0.44, 0.11, col, 0.95);
            c.rrect(
                if left { -0.22 } else { 0.22 },
                0.28,
                0.36,
                0.52,
                0.18,
                col,
                0.96,
            );
            c.line(-0.46, -0.02, 0.46, -0.02, 0.08, col, 0.6);
            c.line(0.0, 0.66, 0.0, -0.02, 0.08, CORE_WHITE, 0.8);
        }
        IconId::InPadA | IconId::InPadB | IconId::InPadX | IconId::InPadY => {
            c.circle(0.0, 0.0, 0.72, col, 0.25);
            c.ring(0.0, 0.0, 0.72, 0.13, col, 0.98);
            c.circle(0.0, 0.0, 0.24, CORE_WHITE, 0.95);
        }
        IconId::InPadLs | IconId::InPadRs => {
            c.ring(0.0, 0.0, 0.72, 0.12, col, 0.95);
            c.circle(0.0, 0.0, 0.44, col, 0.34);
            c.circle(0.0, 0.0, 0.16, CORE_WHITE, 0.98);
        }
        IconId::InPadDpad => {
            c.rrect(0.0, 0.0, 0.42, 1.24, 0.10, col, 0.38);
            c.rrect(0.0, 0.0, 1.24, 0.42, 0.10, col, 0.38);
            c.rrect_outline(0.0, 0.0, 0.42, 1.24, 0.10, 0.09, CORE_WHITE, 0.95);
        }
        IconId::InPadLbRb | IconId::InPadLtRt => {
            c.rrect(0.0, 0.0, 1.48, 0.72, 0.24, col, 0.24);
            c.rrect_outline(0.0, 0.0, 1.48, 0.72, 0.24, 0.11, col, 0.95);
            c.line(-0.36, 0.0, 0.36, 0.0, 0.12, CORE_WHITE, 0.95);
        }
        IconId::InPadStart => {
            c.rrect(0.0, 0.0, 1.12, 0.72, 0.32, dark_cap, 0.95);
            c.rrect_outline(0.0, 0.0, 1.12, 0.72, 0.32, 0.10, col, 0.95);
            for dy in [-0.18_f32, 0.0, 0.18] {
                c.line(-0.28, dy, 0.28, dy, 0.10, CORE_WHITE, 0.98);
            }
        }
        IconId::InTouchSticks => {
            c.ring(-0.44, 0.0, 0.42, 0.11, col, 0.95);
            c.circle(-0.44, 0.0, 0.18, CORE_WHITE, 0.98);
            c.ring(0.44, 0.0, 0.42, 0.11, col, 0.95);
            c.circle(0.44, 0.0, 0.18, CORE_WHITE, 0.98);
        }
        _ => return false,
    }
    true
}
