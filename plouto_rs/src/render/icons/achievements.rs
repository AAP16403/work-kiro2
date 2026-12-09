//! 35 unique achievement inner sigils & Hangar skin unlock/status icons.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_8, PI, TAU};

use super::canvas::{IconCanvas, BACK_SLATE, CORE_WHITE};
use super::types::IconId;

pub fn draw(id: IconId, c: &mut IconCanvas<'_>) -> bool {
    let col = c.col;
    match id {
        IconId::SkinSelected => {
            c.circle(0.0, 0.0, 0.72, col, 0.25);
            c.ring(0.0, 0.0, 0.72, 0.12, col, 0.95);
            c.polyline(
                &[[-0.34, 0.02], [-0.08, -0.26], [0.38, 0.32]],
                0.16,
                false,
                CORE_WHITE,
                1.0,
            );
        }
        IconId::SkinUnlocked => {
            c.arc(-0.18, 0.28, 0.28, 0.2, PI, 0.13, col, 0.95);
            c.rrect(0.0, -0.22, 0.86, 0.66, 0.14, col, 0.32);
            c.rrect_outline(0.0, -0.22, 0.86, 0.66, 0.14, 0.12, CORE_WHITE, 0.95);
        }
        IconId::SkinLocked => {
            c.arc(0.0, 0.22, 0.28, 0.0, PI, 0.14, col, 0.95);
            c.rrect(0.0, -0.22, 0.88, 0.66, 0.14, col, 0.28);
            c.rrect_outline(0.0, -0.22, 0.88, 0.66, 0.14, 0.12, col, 0.95);
            c.circle(0.0, -0.22, 0.10, CORE_WHITE, 1.0);
        }
        IconId::UnlockScore => return super::hud_telemetry::draw(IconId::HudScore, c),
        IconId::UnlockWave => return super::hud_telemetry::draw(IconId::HudWave, c),
        IconId::UnlockBoss => return super::hud_telemetry::draw(IconId::HudNewHigh, c),
        IconId::UnlockKills => {
            c.ring(0.0, 0.0, 0.56, 0.12, col, 0.95);
            c.line(-0.82, 0.0, 0.82, 0.0, 0.11, col, 0.95);
            c.line(0.0, -0.82, 0.0, 0.82, 0.11, col, 0.95);
            c.circle(0.0, 0.0, 0.13, CORE_WHITE, 1.0);
        }
        IconId::UnlockAch => {
            c.poly_filled_stroked(
                &[[-0.44, 0.62], [0.44, 0.62], [0.32, 0.0], [-0.32, 0.0]],
                Some((col, 0.35)),
                Some((CORE_WHITE, 0.12, 0.98)),
            );
            c.line(0.0, 0.0, 0.0, -0.46, 0.15, col, 0.95);
            c.line(-0.36, -0.52, 0.36, -0.52, 0.15, CORE_WHITE, 0.98);
        }
        _ if is_ach_sigil(id) => {
            let oct = IconCanvas::regular_poly_pts(8, 0.86, FRAC_PI_8);
            c.poly_filled_stroked(&oct, Some((BACK_SLATE, 0.92)), Some((col, 0.11, 0.96)));
            draw_ach_sigil_inner(id, c);
        }
        _ => return false,
    }
    true
}

const fn is_ach_sigil(id: IconId) -> bool {
    matches!(
        id,
        IconId::AchFirstBlood
            | IconId::AchMassacre
            | IconId::AchEliteSlayer
            | IconId::AchCombo6x
            | IconId::AchComboMax
            | IconId::AchOverdrive
            | IconId::AchOverkill
            | IconId::AchGiantSlayer
            | IconId::AchBossHunter
            | IconId::AchBossbreaker
            | IconId::AchTripleThreat
            | IconId::AchEveryBoss
            | IconId::AchNoDamageWave
            | IconId::AchFlawlessFive
            | IconId::AchSurviveTenWaves
            | IconId::AchIntoTheDeep
            | IconId::AchDeepSpace
            | IconId::AchEdgeOfStars
            | IconId::AchMarathon
            | IconId::AchShieldWall
            | IconId::AchEndurance
            | IconId::AchCleanSweep
            | IconId::AchFiveDigits
            | IconId::AchStellarScore
            | IconId::AchDashMaster
            | IconId::AchScavenger
            | IconId::AchWorldTour
            | IconId::AchMutant
            | IconId::AchPurist
            | IconId::AchCenturion
            | IconId::AchExterminator
            | IconId::AchVeteran
            | IconId::AchDailyDriver
            | IconId::AchFiveThousand
            | IconId::AchOldHand
    )
}

fn draw_ach_sigil_inner(id: IconId, c: &mut IconCanvas<'_>) {
    let col = c.col;
    match id {
        IconId::AchFirstBlood => {
            c.poly_filled_stroked(
                &[[0.0, 0.52], [0.20, 0.0], [0.0, -0.48], [-0.20, 0.0]],
                Some((col, 0.90)),
                Some((CORE_WHITE, 0.08, 1.0)),
            );
        }
        IconId::AchMassacre => {
            c.circle(-0.22, 0.12, 0.16, col, 0.98);
            c.circle(0.22, 0.12, 0.16, col, 0.98);
            c.circle(0.0, -0.24, 0.20, CORE_WHITE, 1.0);
        }
        IconId::AchEliteSlayer => {
            c.poly_filled_stroked(
                &[
                    [-0.42, -0.28],
                    [0.42, -0.28],
                    [0.48, 0.28],
                    [0.0, 0.48],
                    [-0.48, 0.28],
                ],
                Some((col, 0.42)),
                Some((CORE_WHITE, 0.10, 0.98)),
            );
        }
        IconId::AchCombo6x | IconId::AchComboMax => {
            let n = if id == IconId::AchComboMax { 8 } else { 6 };
            for i in 0..n {
                let a = TAU * i as f32 / n as f32;
                c.line(
                    0.0,
                    0.0,
                    a.cos() * 0.54,
                    a.sin() * 0.54,
                    0.11,
                    if i % 2 == 1 { CORE_WHITE } else { col },
                    0.95,
                );
            }
            c.circle(0.0, 0.0, 0.15, CORE_WHITE, 1.0);
        }
        IconId::AchOverdrive | IconId::AchOverkill => {
            c.polyline(
                &[[-0.22, 0.48], [0.18, 0.06], [-0.12, -0.04], [0.26, -0.48]],
                0.15,
                false,
                CORE_WHITE,
                0.98,
            );
            if id == IconId::AchOverkill {
                c.ring(0.0, 0.0, 0.54, 0.09, col, 0.92);
            }
        }
        IconId::AchGiantSlayer
        | IconId::AchBossHunter
        | IconId::AchBossbreaker
        | IconId::AchTripleThreat
        | IconId::AchEveryBoss => {
            c.poly_filled_stroked(
                &[
                    [-0.46, -0.28],
                    [0.46, -0.28],
                    [0.52, 0.26],
                    [0.18, 0.02],
                    [0.0, 0.44],
                    [-0.18, 0.02],
                    [-0.52, 0.26],
                ],
                Some((col, 0.72)),
                Some((CORE_WHITE, 0.09, 0.98)),
            );
            if id == IconId::AchTripleThreat || id == IconId::AchEveryBoss {
                for ox in [-0.26_f32, 0.0, 0.26] {
                    c.circle(ox, -0.08, 0.075, CORE_WHITE, 1.0);
                }
            }
        }
        IconId::AchNoDamageWave
        | IconId::AchFlawlessFive
        | IconId::AchShieldWall
        | IconId::AchCleanSweep => {
            c.poly_filled_stroked(
                &[
                    [0.0, 0.50],
                    [0.44, 0.28],
                    [0.36, -0.16],
                    [0.0, -0.52],
                    [-0.36, -0.16],
                    [-0.44, 0.28],
                ],
                Some((col, 0.35)),
                Some((CORE_WHITE, 0.11, 0.98)),
            );
            if id == IconId::AchCleanSweep {
                c.line(-0.42, -0.32, 0.44, 0.36, 0.12, CORE_WHITE, 0.98);
            }
        }
        IconId::AchSurviveTenWaves
        | IconId::AchIntoTheDeep
        | IconId::AchDeepSpace
        | IconId::AchEdgeOfStars => {
            c.polyline(
                &[[-0.50, -0.12], [-0.20, 0.30], [0.08, -0.20], [0.48, 0.34]],
                0.14,
                false,
                CORE_WHITE,
                0.98,
            );
            if id == IconId::AchEdgeOfStars || id == IconId::AchDeepSpace {
                c.circle(0.46, 0.34, 0.11, CORE_WHITE, 1.0);
            }
        }
        IconId::AchMarathon | IconId::AchEndurance => {
            c.ring(0.0, 0.0, 0.46, 0.11, col, 0.95);
            c.line(0.0, 0.0, 0.0, 0.32, 0.12, CORE_WHITE, 0.98);
            c.line(0.0, 0.0, 0.28, 0.0, 0.11, CORE_WHITE, 0.98);
        }
        IconId::AchFiveDigits | IconId::AchStellarScore => {
            let star = IconCanvas::star_poly_pts(5, 0.56, 0.25, 0.314);
            c.poly_filled_stroked(&star, Some((col, 0.55)), Some((CORE_WHITE, 0.09, 0.98)));
        }
        IconId::AchDashMaster => {
            c.polyline(
                &[[-0.44, 0.30], [-0.12, 0.0], [-0.44, -0.30]],
                0.13,
                false,
                col,
                0.95,
            );
            c.polyline(
                &[[-0.04, 0.30], [0.32, 0.0], [-0.04, -0.30]],
                0.14,
                false,
                CORE_WHITE,
                0.98,
            );
        }
        IconId::AchScavenger => {
            c.line(-0.28, -0.08, -0.28, 0.28, 0.14, CORE_WHITE, 0.98);
            c.line(0.28, -0.08, 0.28, 0.28, 0.14, CORE_WHITE, 0.98);
            c.arc(0.0, -0.08, 0.28, PI, TAU, 0.14, col, 0.95);
        }
        IconId::AchWorldTour => {
            c.circle(-0.24, 0.24, 0.15, col, 0.95);
            c.ring(0.24, 0.24, 0.15, 0.09, CORE_WHITE, 0.98);
            c.poly_filled_stroked(
                &[
                    [-0.24, -0.08],
                    [-0.08, -0.24],
                    [-0.24, -0.40],
                    [-0.40, -0.24],
                ],
                Some((col, 0.95)),
                None,
            );
            c.line(0.14, -0.24, 0.36, -0.24, 0.14, CORE_WHITE, 0.98);
        }
        IconId::AchMutant => {
            for i in 0..3 {
                let a = FRAC_PI_2 + TAU * i as f32 / 3.0;
                c.ring(a.cos() * 0.24, a.sin() * 0.24, 0.20, 0.10, col, 0.95);
            }
            c.circle(0.0, 0.0, 0.11, CORE_WHITE, 1.0);
        }
        IconId::AchPurist => {
            c.poly_filled_stroked(
                &[[0.0, 0.48], [0.38, 0.0], [0.0, -0.48], [-0.38, 0.0]],
                Some((col, 0.30)),
                Some((CORE_WHITE, 0.12, 0.98)),
            );
        }
        IconId::AchDailyDriver => {
            c.rrect_outline(0.0, -0.04, 0.78, 0.74, 0.12, 0.10, col, 0.95);
            c.circle(0.0, -0.04, 0.16, CORE_WHITE, 1.0);
        }
        _ => {
            c.polyline(
                &[[-0.40, -0.16], [0.0, 0.28], [0.40, -0.16]],
                0.15,
                false,
                CORE_WHITE,
                0.98,
            );
            c.polyline(
                &[[-0.40, -0.42], [0.0, 0.02], [0.40, -0.42]],
                0.13,
                false,
                col,
                0.95,
            );
        }
    }
}
