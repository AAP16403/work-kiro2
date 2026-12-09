//! Brand app crest, reward category seals, difficulty tiers, elite affixes,
//! non-hull guide symbols (eliminating letter fallbacks), and offscreen pointers.

use std::f32::consts::{PI, TAU};

use super::canvas::{IconCanvas, CORE_WHITE};
use super::types::IconId;

pub fn draw(id: IconId, c: &mut IconCanvas<'_>) -> bool {
    let col = c.col;
    match id {
        IconId::AppIcon => {
            c.rrect(0.0, 0.0, 1.72, 1.72, 0.36, [12, 26, 44], 0.98);
            c.rrect_outline(0.0, 0.0, 1.72, 1.72, 0.36, 0.08, [125, 229, 255], 0.92);
            c.circle(0.0, -0.05, 0.56, [33, 70, 102], 1.0);
            c.ring(0.0, -0.05, 0.56, 0.10, [125, 229, 255], 0.98);
            c.rrect(0.0, -0.06, 0.78, 0.44, 0.22, [7, 16, 28], 1.0);
            c.circle(-0.18, -0.06, 0.10, [111, 242, 255], 1.0);
            c.circle(0.18, -0.06, 0.10, [111, 242, 255], 1.0);
            c.line(0.32, 0.38, 0.56, 0.65, 0.11, [155, 205, 255], 0.98);
            c.circle(0.58, 0.67, 0.12, [255, 184, 56], 1.0);
        }
        IconId::CatOffense => {
            c.line(-0.56, -0.56, 0.56, 0.56, 0.16, col, 0.95);
            c.line(-0.56, 0.56, 0.56, -0.56, 0.16, col, 0.95);
            c.poly_filled_stroked(
                &[[0.0, 0.82], [0.26, 0.42], [-0.26, 0.42]],
                Some((CORE_WHITE, 0.98)),
                None,
            );
        }
        IconId::CatMobility => {
            c.polyline(
                &[[-0.62, 0.50], [-0.08, 0.0], [-0.62, -0.50]],
                0.18,
                false,
                col,
                0.95,
            );
            c.polyline(
                &[[0.04, 0.62], [0.64, 0.0], [0.04, -0.62]],
                0.20,
                false,
                CORE_WHITE,
                0.98,
            );
        }
        IconId::CatDefense => {
            c.poly_filled_stroked(
                &[
                    [0.0, 0.80],
                    [0.64, 0.48],
                    [0.54, -0.22],
                    [0.0, -0.80],
                    [-0.54, -0.22],
                    [-0.64, 0.48],
                ],
                Some((col, 0.28)),
                Some((col, 0.14, 0.96)),
            );
            c.line(0.0, -0.44, 0.0, 0.44, 0.14, CORE_WHITE, 0.98);
            c.line(-0.34, 0.06, 0.34, 0.06, 0.14, CORE_WHITE, 0.98);
        }
        IconId::CatUtility => {
            c.line(-0.46, -0.20, -0.46, 0.42, 0.18, col, 0.95);
            c.line(0.46, -0.20, 0.46, 0.42, 0.18, col, 0.95);
            c.arc(0.0, -0.20, 0.46, PI, TAU, 0.18, col, 0.95);
            c.line(-0.46, 0.56, -0.46, 0.66, 0.18, CORE_WHITE, 0.98);
            c.line(0.46, 0.56, 0.46, 0.66, 0.18, CORE_WHITE, 0.98);
        }
        IconId::CatUltra => {
            let pts = IconCanvas::star_poly_pts(4, 0.86, 0.32, 0.0);
            c.poly_filled_stroked(&pts, Some((col, 0.35)), Some((col, 0.13, 0.96)));
            c.circle(0.0, 0.0, 0.22, CORE_WHITE, 1.0);
        }
        IconId::CatRelic | IconId::GdRunRelics => {
            c.poly_filled_stroked(
                &[[0.0, 0.86], [0.64, 0.0], [0.0, -0.86], [-0.64, 0.0]],
                Some((col, 0.30)),
                Some((col, 0.14, 0.96)),
            );
            c.ring(0.0, 0.0, 0.30, 0.12, CORE_WHITE, 0.98);
        }
        IconId::DiffEasy => {
            c.polyline(
                &[[-0.48, -0.16], [0.0, 0.34], [0.48, -0.16]],
                0.20,
                false,
                col,
                0.98,
            );
        }
        IconId::DiffNormal => {
            c.polyline(
                &[[-0.48, -0.32], [0.0, 0.14], [0.48, -0.32]],
                0.18,
                false,
                col,
                0.92,
            );
            c.polyline(
                &[[-0.48, 0.08], [0.0, 0.54], [0.48, 0.08]],
                0.18,
                false,
                CORE_WHITE,
                0.98,
            );
        }
        IconId::DiffHard => {
            for dy in [-0.42_f32, -0.02, 0.38] {
                c.polyline(
                    &[[-0.48, dy], [0.0, dy + 0.36], [0.48, dy]],
                    0.16,
                    false,
                    if dy > 0.2 { CORE_WHITE } else { col },
                    0.98,
                );
            }
        }
        IconId::ElVolatile | IconId::GdEvents => {
            for i in 0..8 {
                let a = TAU * i as f32 / 8.0;
                c.line(
                    a.cos() * 0.22,
                    a.sin() * 0.22,
                    a.cos() * 0.82,
                    a.sin() * 0.82,
                    0.14,
                    if i % 2 == 1 { CORE_WHITE } else { col },
                    0.96,
                );
            }
            c.circle(0.0, 0.0, 0.26, CORE_WHITE, 1.0);
        }
        IconId::ElSwift => {
            c.polyline(
                &[[-0.68, 0.44], [-0.16, 0.0], [-0.68, -0.44]],
                0.15,
                false,
                col,
                0.95,
            );
            c.polyline(
                &[[0.02, 0.44], [0.56, 0.0], [0.02, -0.44]],
                0.16,
                false,
                CORE_WHITE,
                0.98,
            );
        }
        IconId::ElShielded => {
            c.ring(0.0, 0.0, 0.72, 0.14, col, 0.95);
            c.arc(0.0, 0.0, 0.44, -0.8, 0.8, 0.14, CORE_WHITE, 0.98);
            c.arc(0.0, 0.0, 0.44, PI - 0.8, PI + 0.8, 0.14, CORE_WHITE, 0.98);
        }
        IconId::ElSplitter => {
            c.circle(-0.42, 0.0, 0.26, col, 0.96);
            c.circle(0.42, 0.0, 0.26, col, 0.96);
            c.polyline(
                &[[-0.10, 0.22], [0.10, 0.02], [-0.10, -0.22]],
                0.12,
                false,
                CORE_WHITE,
                0.98,
            );
        }
        IconId::ElReflector => {
            c.poly_filled_stroked(
                &[[0.0, 0.74], [0.74, 0.0], [0.0, -0.74], [-0.74, 0.0]],
                Some((col, 0.25)),
                Some((col, 0.13, 0.96)),
            );
            c.line(-0.62, -0.36, 0.0, 0.30, 0.13, CORE_WHITE, 0.98);
            c.line(0.0, 0.30, 0.62, -0.36, 0.13, CORE_WHITE, 0.98);
        }
        IconId::ElMender => {
            c.rrect(0.0, 0.0, 0.34, 1.18, 0.08, col, 0.96);
            c.rrect(0.0, 0.0, 1.18, 0.34, 0.08, col, 0.96);
            c.circle(0.0, 0.0, 0.16, CORE_WHITE, 1.0);
        }
        IconId::ElWarden => {
            c.ring(0.0, 0.0, 0.74, 0.11, col, 0.95);
            c.poly_filled_stroked(
                &[[-0.44, -0.44], [0.44, -0.44], [0.44, 0.44], [-0.44, 0.44]],
                Some((col, 0.30)),
                Some((CORE_WHITE, 0.12, 0.98)),
            );
        }
        IconId::GdBossPersonas => {
            c.poly_filled_stroked(
                &[[-0.64, 0.16], [-0.20, 0.62], [-0.20, -0.46], [-0.64, -0.12]],
                Some((col, 0.42)),
                Some((col, 0.12, 0.96)),
            );
            c.poly_filled_stroked(
                &[[0.64, 0.16], [0.20, 0.62], [0.20, -0.46], [0.64, -0.12]],
                Some((CORE_WHITE, 0.42)),
                Some((CORE_WHITE, 0.12, 0.96)),
            );
        }
        IconId::GdMoveDash => return super::hud_telemetry::draw(IconId::AbDash, c),
        IconId::GdBoostUltra => return super::hud_telemetry::draw(IconId::AbBoost, c),
        IconId::GdComboWaves => return super::hud_telemetry::draw(IconId::HudCombo, c),
        IconId::GdHangar => {
            c.poly_filled_stroked(
                &[
                    [-0.74, 0.0],
                    [0.0, 0.68],
                    [0.74, 0.0],
                    [0.54, -0.58],
                    [-0.54, -0.58],
                ],
                Some((col, 0.25)),
                Some((col, 0.13, 0.96)),
            );
            c.circle(0.0, -0.06, 0.24, CORE_WHITE, 1.0);
        }
        IconId::GdDaily => return super::achievements::draw(IconId::AchDailyDriver, c),
        IconId::GdArenaShapes => {
            c.poly_filled_stroked(
                &[[-0.72, 0.16], [0.0, 0.62], [0.72, 0.16], [0.0, -0.32]],
                Some((col, 0.35)),
                Some((col, 0.12, 0.96)),
            );
            c.polyline(
                &[[-0.60, -0.22], [0.0, -0.68], [0.60, -0.22]],
                0.12,
                false,
                CORE_WHITE,
                0.96,
            );
        }
        IconId::OffscreenBoss => {
            c.poly_filled_stroked(
                &[[0.82, 0.0], [-0.42, 0.62], [-0.18, 0.0], [-0.42, -0.62]],
                Some((col, 0.42)),
                Some((col, 0.14, 0.98)),
            );
            c.circle(-0.18, 0.0, 0.16, CORE_WHITE, 1.0);
        }
        IconId::OffscreenSniper => {
            c.poly_filled_stroked(
                &[[0.86, 0.0], [-0.52, 0.34], [-0.52, -0.34]],
                Some((col, 0.36)),
                Some((col, 0.13, 0.98)),
            );
            c.line(-0.78, 0.0, 0.86, 0.0, 0.10, CORE_WHITE, 0.98);
        }
        IconId::OffscreenRare => {
            c.poly_filled_stroked(
                &[[0.0, 0.82], [0.66, 0.0], [0.0, -0.82], [-0.66, 0.0]],
                Some((col, 0.45)),
                Some((CORE_WHITE, 0.13, 0.98)),
            );
            c.circle(0.0, 0.0, 0.18, CORE_WHITE, 1.0);
        }
        _ => return false,
    }
    true
}
