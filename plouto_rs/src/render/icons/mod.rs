//! Unified PLOUTO icon system combining spinning 3D `Mesh` objects (`models3d/icons`)
//! and normalized 2D analytical `SdfBatch` telemetry glyphs across all 220 slots.

mod achievements;
pub mod canvas;
mod hud_telemetry;
pub mod items;
pub mod mutations;
mod reticles;
mod systems;
pub mod types;
mod ui_input;

use crate::render::models3d::{draw_3d_icon, draw_title_crest_3d};
use crate::render::sdf::SdfBatch;
use crate::render::text::{AlignX, AlignY, FontId, TextBatch};
use crate::sim::skins::Palette;

use canvas::IconCanvas;
pub use types::{IconId, ALL_ICON_IDS};

/// Draws any of PLOUTO's 220 icons centered at `(cx, cy)`.
/// - 67 hero/world icons automatically render as spinning 3D `Mesh` objects (locking to a crisp
///   isometric hero angle at micro HUD sizes `radius <= 9.5` or when `reduce_motion` is true).
/// - 153 HUD, reticle, input, guide, and achievement sigil icons render via crisp analytical SDFs.
#[allow(clippy::too_many_arguments)]
pub fn draw_icon(
    id: IconId,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 3],
    opacity: f32,
    time: f32,
    reduce_motion: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let op = opacity.clamp(0.0, 1.0);
    if radius <= 0.5 || op <= 0.005 {
        return;
    }

    if id.is_3d() {
        draw_3d_icon(id, cx, cy, radius, color, time, reduce_motion, alpha, add);
        return;
    }

    let mut c = IconCanvas {
        alpha,
        add,
        cx,
        cy,
        r: radius * 0.94,
        col: color,
        opacity: op,
        time,
        reduce_motion,
    };
    c.backdrop_glow(1.12, 0.22);

    let _ = reticles::draw(id, &mut c)
        || hud_telemetry::draw(id, &mut c)
        || achievements::draw(id, &mut c)
        || systems::draw(id, &mut c)
        || ui_input::draw(id, &mut c);
}

/// Draws the Main Menu orbital Pod crest tinted by the equipped skin palette.
#[allow(clippy::too_many_arguments)]
pub fn draw_title_crest(
    cx: f32,
    cy: f32,
    radius: f32,
    time: f32,
    reduce_motion: bool,
    palette: Palette,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    draw_title_crest_3d(cx, cy, radius, time, reduce_motion, palette, alpha, add);
}

/// Draws a visual keyboard keycap, Xbox button, or touch control pill with crisp label text.
#[allow(clippy::too_many_arguments)]
pub fn draw_input_glyph_pill(
    id: IconId,
    label: &str,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 3],
    time: f32,
    reduce_motion: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    text: &mut TextBatch,
) {
    draw_icon(
        id,
        cx,
        cy,
        radius,
        color,
        1.0,
        time,
        reduce_motion,
        alpha,
        add,
    );
    if !label.is_empty() {
        let px = (radius * 0.62).clamp(8.0, 14.0);
        text.draw(
            label,
            FontId::Head,
            px,
            cx,
            cy,
            AlignX::Center,
            AlignY::Center,
            [240, 248, 255],
            245,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_220_icons_are_unique_and_emit_geometry() {
        assert_eq!(ALL_ICON_IDS.len(), 220);
        let uniq: HashSet<IconId> = ALL_ICON_IDS.iter().copied().collect();
        assert_eq!(uniq.len(), 220);
        assert_eq!(ALL_ICON_IDS.iter().filter(|id| id.is_3d()).count(), 67);

        for &id in ALL_ICON_IDS {
            let mut alpha = SdfBatch::default();
            let mut add = SdfBatch::default();
            draw_icon(
                id,
                64.0,
                64.0,
                22.0,
                [155, 205, 255],
                1.0,
                1.25,
                false,
                &mut alpha,
                &mut add,
            );
            assert!(
                !alpha.instances.is_empty() || !add.instances.is_empty(),
                "{id:?} emitted zero SDF/mesh geometry"
            );

            // Verify Reduced Motion / micro HUD angle lock also produces crisp non-empty geometry
            let mut rm_alpha = SdfBatch::default();
            let mut rm_add = SdfBatch::default();
            draw_icon(
                id,
                32.0,
                32.0,
                8.0,
                [120, 255, 140],
                1.0,
                3.7,
                true,
                &mut rm_alpha,
                &mut rm_add,
            );
            assert!(
                !rm_alpha.instances.is_empty(),
                "{id:?} emitted zero alpha geometry at micro/reduced-motion size"
            );
        }
    }

    #[test]
    fn catalog_mappings_cover_weapons_reticles_rewards_achievements_mutators_and_skins() {
        use crate::sim::achievements::{AchCategory, ACHIEVEMENTS};
        use crate::sim::mutators::MUTATORS;
        use crate::sim::rpg::{PERM_REWARD_POOL, TEMP_REWARD_POOL};
        use crate::sim::skins::{UnlockRule, SKINS};
        use crate::sim::weapons::WEAPONS;

        let wpn_icons: HashSet<IconId> =
            WEAPONS.iter().map(|w| IconId::from_weapon(w.key)).collect();
        assert_eq!(wpn_icons.len(), WEAPONS.len());
        assert!(wpn_icons.iter().all(|id| id.is_3d()));

        let ret_icons: HashSet<IconId> = WEAPONS
            .iter()
            .map(|w| IconId::reticle_from_weapon(w.key, w.projectile_type))
            .collect();
        assert_eq!(ret_icons.len(), WEAPONS.len());
        assert!(ret_icons.iter().all(|id| !id.is_3d()));

        let mut reward_icons = HashSet::new();
        for key in TEMP_REWARD_POOL
            .iter()
            .map(|r| r.key)
            .chain(PERM_REWARD_POOL.iter().map(|r| r.key))
        {
            let id = IconId::from_reward_key(key)
                .unwrap_or_else(|| panic!("missing icon for reward {key}"));
            assert!(id.is_3d(), "reward icon {id:?} should be 3D");
            assert!(reward_icons.insert(id), "duplicate icon for {key}");
        }
        assert_eq!(
            reward_icons.len(),
            TEMP_REWARD_POOL.len() + PERM_REWARD_POOL.len()
        );
        assert_ne!(
            IconId::from_reward_key("relic_soul_rivet"),
            IconId::from_reward_key("relic_aegis_relay")
        );

        let mut_icons: HashSet<IconId> = MUTATORS
            .iter()
            .map(|m| {
                IconId::from_mutator(m.id)
                    .unwrap_or_else(|| panic!("missing icon for mutator {}", m.id))
            })
            .collect();
        assert_eq!(mut_icons.len(), MUTATORS.len());
        assert!(mut_icons.iter().all(|id| id.is_3d()));

        let ach_icons: HashSet<IconId> = ACHIEVEMENTS
            .iter()
            .map(|a| {
                let id = IconId::from_achievement(a.id);
                assert_ne!(id, IconId::AchSecretLocked, "missing icon for {}", a.id);
                id
            })
            .collect();
        assert_eq!(ach_icons.len(), 35);
        assert_eq!(
            IconId::from_achievement("unknown_secret"),
            IconId::AchSecretLocked
        );
        for cat in AchCategory::ALL {
            let cat_id = match cat {
                AchCategory::Combat => IconId::AchCatCombat,
                AchCategory::Survival => IconId::AchCatSurvival,
                AchCategory::Bosses => IconId::AchCatBosses,
                AchCategory::Mastery => IconId::AchCatMastery,
                AchCategory::Career => IconId::AchCatCareer,
            };
            assert!(cat_id.is_3d());
        }

        assert_eq!(SKINS.len(), 12);
        for skin in SKINS {
            let unlock_icon = match skin.unlock {
                UnlockRule::Default => IconId::SkinUnlocked,
                UnlockRule::Score(_) => IconId::UnlockScore,
                UnlockRule::Wave(_) => IconId::UnlockWave,
                UnlockRule::Bosses(_) => IconId::UnlockBoss,
                UnlockRule::Kills(_) => IconId::UnlockKills,
                UnlockRule::Achievement(id) => {
                    assert_ne!(
                        IconId::from_achievement(id),
                        IconId::AchSecretLocked,
                        "skin {} references unmapped achievement {id}",
                        skin.id
                    );
                    IconId::UnlockAch
                }
            };
            let mut alpha = SdfBatch::default();
            let mut add = SdfBatch::default();
            draw_icon(
                unlock_icon,
                16.0,
                16.0,
                10.0,
                skin.palette.accent,
                1.0,
                0.0,
                true,
                &mut alpha,
                &mut add,
            );
            assert!(!alpha.instances.is_empty());
        }
    }
}
