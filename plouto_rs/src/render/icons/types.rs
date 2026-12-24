//! Strongly typed catalog of all 220 PLOUTO UI, world, and 3D icons.

/// Unified identifier covering every procedural 3D (`Mesh3d`) and 2D (`SdfBatch`) icon slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    // ── 1. Brand (2) ────────────────────────────────────────────────────────
    AppIcon,
    TitleCrest,

    // ── 2. Power-ups (17, 3D spinning) ─────────────────────────────────────
    PuHeal,
    PuShield,
    PuDamage,
    PuSpeed,
    PuFirerate,
    PuBoost,
    PuWeapon,
    PuDrone,
    PuMagnet,
    PuRicochet,
    PuHoming,
    PuChain,
    PuRepulsor,
    PuLaser,
    PuVortex,
    PuTimeSlow,
    PuUltra,

    // ── 3. Weapons (8, 3D spinning) & Custom Reticles (8, 2D SDF) ──────────
    WpnBasic,
    WpnHeavy,
    WpnRapid,
    WpnRailgun,
    WpnSpread,
    WpnPlasma,
    WpnFlak,
    WpnMortar,
    RetBasic,
    RetHeavy,
    RetRapid,
    RetRailgun,
    RetSpread,
    RetPlasma,
    RetFlak,
    RetMortar,

    // ── 4. Boss Rewards, Category Seals & Run Relics (28) ──────────────────
    CatOffense,
    CatMobility,
    CatDefense,
    CatUtility,
    CatUltra,
    CatRelic,
    TempOverdrive,
    TempHaste,
    TempRapidfire,
    TempMagnet,
    TempGuard,
    TempUltraFlux,
    TempBoostOverdrive,
    TempCritLens,
    PermDamage,
    PermSpeed,
    PermHp,
    PermFire,
    PermShield,
    PermUltra,
    PermDash,
    PermDoubleDash,
    PermBoostCap,
    PermCrit,
    RelicGraviton,
    RelicSoulRivet,
    RelicPhaseShard,
    RelicAegisRelay,

    // ── 5. Abilities & HUD Telemetry (28) ──────────────────────────────────
    AbDash,
    AbBoost,
    AbBoostInf,
    AbUltraBeam,
    AbUltraTri,
    AbUltraShock,
    AbUltraWave,
    AbUltraCataclysm,
    HudHull,
    HudShield,
    HudWave,
    HudScore,
    HudCombo,
    HudNewHigh,
    BossAggro,
    BossCautious,
    BossTrickster,
    BossEnraged,
    HudAutoOn,
    HudAutoOff,
    HudPause,
    CommsFlight,
    CommsThreat,
    CommsHull,
    CommsSystems,
    CommsRelic,
    CommsArena,
    ToastUnlock,

    // ── 6. Achievements & Hangar (49) ──────────────────────────────────────
    AchCatCombat,
    AchCatSurvival,
    AchCatBosses,
    AchCatMastery,
    AchCatCareer,
    AchSecretLocked,
    AchFirstBlood,
    AchMassacre,
    AchEliteSlayer,
    AchCombo6x,
    AchComboMax,
    AchOverdrive,
    AchOverkill,
    AchGiantSlayer,
    AchBossHunter,
    AchBossbreaker,
    AchTripleThreat,
    AchEveryBoss,
    AchNoDamageWave,
    AchFlawlessFive,
    AchSurviveTenWaves,
    AchIntoTheDeep,
    AchDeepSpace,
    AchEdgeOfStars,
    AchMarathon,
    AchShieldWall,
    AchEndurance,
    AchCleanSweep,
    AchFiveDigits,
    AchStellarScore,
    AchDashMaster,
    AchScavenger,
    AchWorldTour,
    AchMutant,
    AchPurist,
    AchCenturion,
    AchExterminator,
    AchVeteran,
    AchDailyDriver,
    AchFiveThousand,
    AchOldHand,
    SkinSelected,
    SkinUnlocked,
    SkinLocked,
    UnlockScore,
    UnlockWave,
    UnlockBoss,
    UnlockKills,
    UnlockAch,

    // ── 7. World Systems: Mutators, Arenas, Events & Difficulty (15) ──────
    MutGlassCannon,
    MutBulletHell,
    MutDrift,
    MutFrenzy,
    MutIronMan,
    ArenaCircle,
    ArenaDonut,
    ArenaCross,
    ArenaDiamond,
    EvMeteor,
    EvSolarFlare,
    EvNebula,
    DiffEasy,
    DiffNormal,
    DiffHard,

    // ── 8. Field Guide & Offscreen Indicators (20) ─────────────────────────
    ElVolatile,
    ElSwift,
    ElShielded,
    ElSplitter,
    ElReflector,
    ElMender,
    ElWarden,
    GdBossPersonas,
    GdBossRage,
    GdMoveDash,
    GdBoostUltra,
    GdComboWaves,
    GdHangar,
    GdDaily,
    GdArenaShapes,
    GdRunRelics,
    GdEvents,
    OffscreenBoss,
    OffscreenSniper,
    OffscreenRare,

    // ── 9. Navigation, Settings & Input Glyphs (45) ────────────────────────
    NavPlay,
    NavDaily,
    NavHangar,
    NavSettings,
    NavGuide,
    NavQuit,
    NavResume,
    NavRetry,
    NavBack,
    NavPrev,
    NavNext,
    SetDisplay,
    SetAutofire,
    SetPodStyle,
    SetGamepad,
    SetVibration,
    SetDeadzone,
    SetArenaScale,
    SetMusic,
    SetSfx,
    SetShake,
    SetFx,
    SetMotion,
    SetColorblind,
    SetContrast,
    InWasd,
    InArrows,
    InSpace,
    InShift,
    InQ,
    InEnter,
    InEsc,
    InLmb,
    InRmb,
    InPadLs,
    InPadRs,
    InPadDpad,
    InPadA,
    InPadB,
    InPadX,
    InPadY,
    InPadLbRb,
    InPadLtRt,
    InPadStart,
    InTouchSticks,
}

impl IconId {
    /// Returns true if this icon renders as a spinning 3D `Mesh3d` object (67 total).
    pub const fn is_3d(self) -> bool {
        matches!(
            self,
            Self::TitleCrest
                | Self::PuHeal
                | Self::PuShield
                | Self::PuDamage
                | Self::PuSpeed
                | Self::PuFirerate
                | Self::PuBoost
                | Self::PuWeapon
                | Self::PuDrone
                | Self::PuMagnet
                | Self::PuRicochet
                | Self::PuHoming
                | Self::PuChain
                | Self::PuRepulsor
                | Self::PuLaser
                | Self::PuVortex
                | Self::PuTimeSlow
                | Self::PuUltra
                | Self::WpnBasic
                | Self::WpnHeavy
                | Self::WpnRapid
                | Self::WpnRailgun
                | Self::WpnSpread
                | Self::WpnPlasma
                | Self::WpnFlak
                | Self::WpnMortar
                | Self::TempOverdrive
                | Self::TempHaste
                | Self::TempRapidfire
                | Self::TempMagnet
                | Self::TempGuard
                | Self::TempUltraFlux
                | Self::TempBoostOverdrive
                | Self::TempCritLens
                | Self::PermDamage
                | Self::PermSpeed
                | Self::PermHp
                | Self::PermFire
                | Self::PermShield
                | Self::PermUltra
                | Self::PermDash
                | Self::PermDoubleDash
                | Self::PermBoostCap
                | Self::PermCrit
                | Self::RelicGraviton
                | Self::RelicSoulRivet
                | Self::RelicPhaseShard
                | Self::RelicAegisRelay
                | Self::MutGlassCannon
                | Self::MutBulletHell
                | Self::MutDrift
                | Self::MutFrenzy
                | Self::MutIronMan
                | Self::ArenaCircle
                | Self::ArenaDonut
                | Self::ArenaCross
                | Self::ArenaDiamond
                | Self::EvMeteor
                | Self::EvSolarFlare
                | Self::EvNebula
                | Self::AchCatCombat
                | Self::AchCatSurvival
                | Self::AchCatBosses
                | Self::AchCatMastery
                | Self::AchCatCareer
                | Self::AchSecretLocked
                | Self::ToastUnlock
        )
    }

    pub fn from_powerup(kind: &str) -> Self {
        match kind {
            "heal" => Self::PuHeal,
            "shield" => Self::PuShield,
            "damage" => Self::PuDamage,
            "speed" => Self::PuSpeed,
            "firerate" => Self::PuFirerate,
            "boost" => Self::PuBoost,
            "weapon" => Self::PuWeapon,
            "drone" => Self::PuDrone,
            "magnet" => Self::PuMagnet,
            "ricochet" => Self::PuRicochet,
            "homing" => Self::PuHoming,
            "chain" => Self::PuChain,
            "repulsor" => Self::PuRepulsor,
            "laser" => Self::PuLaser,
            "vortex" => Self::PuVortex,
            "time_slow" => Self::PuTimeSlow,
            "ultra" => Self::PuUltra,
            _ => Self::PuUltra,
        }
    }

    pub fn from_weapon(key_or_name: &str) -> Self {
        let lower = key_or_name.to_ascii_lowercase();
        if lower.contains("heavy") || lower.contains("missile") {
            Self::WpnHeavy
        } else if lower.contains("rapid") {
            Self::WpnRapid
        } else if lower.contains("rail") {
            Self::WpnRailgun
        } else if lower.contains("spread") {
            Self::WpnSpread
        } else if lower.contains("plasma") {
            Self::WpnPlasma
        } else if lower.contains("flak") {
            Self::WpnFlak
        } else if lower.contains("mortar") {
            Self::WpnMortar
        } else {
            Self::WpnBasic
        }
    }

    pub fn reticle_from_weapon(key: &str, projectile_type: &str) -> Self {
        if key.eq_ignore_ascii_case("rapid") || key.eq_ignore_ascii_case("Rapid Fire") {
            return Self::RetRapid;
        }
        match projectile_type {
            "missile" => Self::RetHeavy,
            "railgun" => Self::RetRailgun,
            "spread" => Self::RetSpread,
            "plasma" => Self::RetPlasma,
            "flak" => Self::RetFlak,
            "mortar" => Self::RetMortar,
            _ => Self::RetBasic,
        }
    }

    pub fn from_reward_key(key: &str) -> Option<Self> {
        Some(match key {
            "temp_overdrive" => Self::TempOverdrive,
            "temp_haste" => Self::TempHaste,
            "temp_rapidfire" => Self::TempRapidfire,
            "temp_magnet" => Self::TempMagnet,
            "temp_guard" => Self::TempGuard,
            "temp_ultra_flux" => Self::TempUltraFlux,
            "temp_boost_overdrive" => Self::TempBoostOverdrive,
            "temp_crit_lens" => Self::TempCritLens,
            "temp_cold_front" => Self::PuTimeSlow,
            "temp_breach_rounds" => Self::WpnHeavy,
            "temp_static_wake" => Self::PuRepulsor,
            "temp_field_repairs" => Self::PuHeal,
            "temp_signal_lock" => Self::PuHoming,
            "temp_ramjet" => Self::PuDamage,
            "temp_long_fuse" => Self::PuWeapon,
            "temp_flux_screen" => Self::PuUltra,
            "temp_reserve_array" => Self::PuShield,
            "temp_slipdrive" => Self::MutDrift,
            "perm_damage" => Self::PermDamage,
            "perm_speed" => Self::PermSpeed,
            "perm_hp" => Self::PermHp,
            "perm_fire" => Self::PermFire,
            "perm_shield" => Self::PermShield,
            "perm_ultra" => Self::PermUltra,
            "perm_dash" => Self::PermDash,
            "perm_double_dash" => Self::PermDoubleDash,
            "perm_boost_cap" => Self::PermBoostCap,
            "perm_crit" => Self::PermCrit,
            "relic_graviton" => Self::RelicGraviton,
            "relic_soul_rivet" => Self::RelicSoulRivet,
            "relic_phase_shard" => Self::RelicPhaseShard,
            "relic_aegis_relay" => Self::RelicAegisRelay,
            "relic_deadeye" => Self::WpnRailgun,
            "relic_vector_jets" => Self::PuSpeed,
            "relic_counterweight" => Self::MutIronMan,
            "relic_feedback_coil" => Self::PuChain,
            "relic_impact_loom" => Self::AchCatSurvival,
            "relic_salvage_mesh" => Self::PuMagnet,
            "relic_pulse_capacitor" => Self::PuBoost,
            "relic_rangefinder" => Self::PuLaser,
            "relic_cold_start" => Self::PuRicochet,
            "relic_bounty_mark" => Self::AchCatCareer,
            _ => return None,
        })
    }

    pub fn from_category(cat: &str) -> Self {
        match cat {
            "OFFENSE" | "offense" => Self::CatOffense,
            "MOBILITY" | "mobility" => Self::CatMobility,
            "DEFENSE" | "defense" => Self::CatDefense,
            "UTILITY" | "utility" => Self::CatUtility,
            "ULTRA" | "ultra" => Self::CatUltra,
            "RELIC" | "relic" => Self::CatRelic,
            _ => Self::CatUltra,
        }
    }

    pub fn from_mutator(id: &str) -> Option<Self> {
        Some(match id {
            "glass_cannon" | "mut_glass_cannon" => Self::MutGlassCannon,
            "bullet_hell" | "mut_bullet_hell" => Self::MutBulletHell,
            "drift" | "mut_drift" => Self::MutDrift,
            "frenzy" | "mut_frenzy" => Self::MutFrenzy,
            "iron_man" | "mut_iron_man" => Self::MutIronMan,
            "ricochet_chaos" | "mut_ricochet_chaos" => Self::PuRicochet,
            "double_elites" | "mut_double_elites" => Self::AchCatCombat,
            "vampire_hull" | "mut_vampire_hull" => Self::RelicSoulRivet,
            "overclock" | "mut_overclock" => Self::PuSpeed,
            "apex_hunt" | "mut_apex_hunt" => Self::PuUltra,
            _ => return None,
        })
    }

    pub fn from_arena(shape: &str) -> Self {
        match shape {
            "donut" => Self::ArenaDonut,
            "cross" => Self::ArenaCross,
            "diamond" => Self::ArenaDiamond,
            _ => Self::ArenaCircle,
        }
    }

    pub fn from_difficulty(diff: &str) -> Self {
        match diff {
            "easy" => Self::DiffEasy,
            "hard" => Self::DiffHard,
            _ => Self::DiffNormal,
        }
    }

    pub fn from_achievement(id: &str) -> Self {
        match id {
            "first_blood" => Self::AchFirstBlood,
            "massacre" => Self::AchMassacre,
            "elite_slayer" => Self::AchEliteSlayer,
            "combo_6x" => Self::AchCombo6x,
            "combo_max" => Self::AchComboMax,
            "overdrive" => Self::AchOverdrive,
            "overkill" => Self::AchOverkill,
            "giant_slayer" => Self::AchGiantSlayer,
            "boss_hunter" => Self::AchBossHunter,
            "bossbreaker" => Self::AchBossbreaker,
            "triple_threat" => Self::AchTripleThreat,
            "every_boss" => Self::AchEveryBoss,
            "no_damage_wave" => Self::AchNoDamageWave,
            "flawless_five" => Self::AchFlawlessFive,
            "survive_ten_waves" => Self::AchSurviveTenWaves,
            "into_the_deep" => Self::AchIntoTheDeep,
            "deep_space" => Self::AchDeepSpace,
            "edge_of_stars" => Self::AchEdgeOfStars,
            "marathon" => Self::AchMarathon,
            "shield_wall" => Self::AchShieldWall,
            "endurance" => Self::AchEndurance,
            "clean_sweep" => Self::AchCleanSweep,
            "five_digits" => Self::AchFiveDigits,
            "stellar_score" => Self::AchStellarScore,
            "dash_master" => Self::AchDashMaster,
            "scavenger" => Self::AchScavenger,
            "world_tour" => Self::AchWorldTour,
            "mutant" => Self::AchMutant,
            "purist" => Self::AchPurist,
            "centurion" => Self::AchCenturion,
            "exterminator" => Self::AchExterminator,
            "veteran" => Self::AchVeteran,
            "daily_driver" => Self::AchDailyDriver,
            "five_thousand" => Self::AchFiveThousand,
            "old_hand" => Self::AchOldHand,
            "eclipse_fallen" => Self::AchEveryBoss,
            "hard_victory" => Self::AchOverkill,
            "depth_three" => Self::AchEdgeOfStars,
            _ => Self::AchSecretLocked,
        }
    }

    pub fn from_comms_speaker(speaker: &str) -> Self {
        if speaker.contains("THREAT") || speaker.contains("BOSS") || speaker.contains("HUNTER") {
            Self::CommsThreat
        } else if speaker.contains("HULL")
            || speaker.contains("DAMAGE")
            || speaker.contains("ALERT")
        {
            Self::CommsHull
        } else if speaker.contains("SYSTEM")
            || speaker.contains("POWER")
            || speaker.contains("OVERDRIVE")
        {
            Self::CommsSystems
        } else if speaker.contains("RELIC")
            || speaker.contains("CACHE")
            || speaker.contains("VAULT")
        {
            Self::CommsRelic
        } else if speaker.contains("ARENA")
            || speaker.contains("EVENT")
            || speaker.contains("SECTOR")
        {
            Self::CommsArena
        } else {
            Self::CommsFlight
        }
    }

    pub fn from_guide_key(key: &str) -> Option<Self> {
        Some(match key {
            "boss_personas" => Self::GdBossPersonas,
            "boss_rage" => Self::GdBossRage,
            "volatile" => Self::ElVolatile,
            "swift" => Self::ElSwift,
            "shielded" => Self::ElShielded,
            "splitter" => Self::ElSplitter,
            "reflector" => Self::ElReflector,
            "mender" => Self::ElMender,
            "warden" => Self::ElWarden,
            "move" => Self::GdMoveDash,
            "boost" => Self::GdBoostUltra,
            "combo" => Self::GdComboWaves,
            "hangar" => Self::GdHangar,
            "daily" => Self::GdDaily,
            "arena_shapes" | "sectors" => Self::GdArenaShapes,
            "run_relics" => Self::GdRunRelics,
            "events" => Self::GdEvents,
            _ => Self::from_mutator(key)?,
        })
    }
}

/// Complete array of all 220 semantic icons for contract validation & gallery tests.
pub const ALL_ICON_IDS: &[IconId] = &[
    IconId::AppIcon,
    IconId::TitleCrest,
    IconId::PuHeal,
    IconId::PuShield,
    IconId::PuDamage,
    IconId::PuSpeed,
    IconId::PuFirerate,
    IconId::PuBoost,
    IconId::PuWeapon,
    IconId::PuDrone,
    IconId::PuMagnet,
    IconId::PuRicochet,
    IconId::PuHoming,
    IconId::PuChain,
    IconId::PuRepulsor,
    IconId::PuLaser,
    IconId::PuVortex,
    IconId::PuTimeSlow,
    IconId::PuUltra,
    IconId::WpnBasic,
    IconId::WpnHeavy,
    IconId::WpnRapid,
    IconId::WpnRailgun,
    IconId::WpnSpread,
    IconId::WpnPlasma,
    IconId::WpnFlak,
    IconId::WpnMortar,
    IconId::RetBasic,
    IconId::RetHeavy,
    IconId::RetRapid,
    IconId::RetRailgun,
    IconId::RetSpread,
    IconId::RetPlasma,
    IconId::RetFlak,
    IconId::RetMortar,
    IconId::CatOffense,
    IconId::CatMobility,
    IconId::CatDefense,
    IconId::CatUtility,
    IconId::CatUltra,
    IconId::CatRelic,
    IconId::TempOverdrive,
    IconId::TempHaste,
    IconId::TempRapidfire,
    IconId::TempMagnet,
    IconId::TempGuard,
    IconId::TempUltraFlux,
    IconId::TempBoostOverdrive,
    IconId::TempCritLens,
    IconId::PermDamage,
    IconId::PermSpeed,
    IconId::PermHp,
    IconId::PermFire,
    IconId::PermShield,
    IconId::PermUltra,
    IconId::PermDash,
    IconId::PermDoubleDash,
    IconId::PermBoostCap,
    IconId::PermCrit,
    IconId::RelicGraviton,
    IconId::RelicSoulRivet,
    IconId::RelicPhaseShard,
    IconId::RelicAegisRelay,
    IconId::AbDash,
    IconId::AbBoost,
    IconId::AbBoostInf,
    IconId::AbUltraBeam,
    IconId::AbUltraTri,
    IconId::AbUltraShock,
    IconId::AbUltraWave,
    IconId::AbUltraCataclysm,
    IconId::HudHull,
    IconId::HudShield,
    IconId::HudWave,
    IconId::HudScore,
    IconId::HudCombo,
    IconId::HudNewHigh,
    IconId::BossAggro,
    IconId::BossCautious,
    IconId::BossTrickster,
    IconId::BossEnraged,
    IconId::HudAutoOn,
    IconId::HudAutoOff,
    IconId::HudPause,
    IconId::CommsFlight,
    IconId::CommsThreat,
    IconId::CommsHull,
    IconId::CommsSystems,
    IconId::CommsRelic,
    IconId::CommsArena,
    IconId::ToastUnlock,
    IconId::AchCatCombat,
    IconId::AchCatSurvival,
    IconId::AchCatBosses,
    IconId::AchCatMastery,
    IconId::AchCatCareer,
    IconId::AchSecretLocked,
    IconId::AchFirstBlood,
    IconId::AchMassacre,
    IconId::AchEliteSlayer,
    IconId::AchCombo6x,
    IconId::AchComboMax,
    IconId::AchOverdrive,
    IconId::AchOverkill,
    IconId::AchGiantSlayer,
    IconId::AchBossHunter,
    IconId::AchBossbreaker,
    IconId::AchTripleThreat,
    IconId::AchEveryBoss,
    IconId::AchNoDamageWave,
    IconId::AchFlawlessFive,
    IconId::AchSurviveTenWaves,
    IconId::AchIntoTheDeep,
    IconId::AchDeepSpace,
    IconId::AchEdgeOfStars,
    IconId::AchMarathon,
    IconId::AchShieldWall,
    IconId::AchEndurance,
    IconId::AchCleanSweep,
    IconId::AchFiveDigits,
    IconId::AchStellarScore,
    IconId::AchDashMaster,
    IconId::AchScavenger,
    IconId::AchWorldTour,
    IconId::AchMutant,
    IconId::AchPurist,
    IconId::AchCenturion,
    IconId::AchExterminator,
    IconId::AchVeteran,
    IconId::AchDailyDriver,
    IconId::AchFiveThousand,
    IconId::AchOldHand,
    IconId::SkinSelected,
    IconId::SkinUnlocked,
    IconId::SkinLocked,
    IconId::UnlockScore,
    IconId::UnlockWave,
    IconId::UnlockBoss,
    IconId::UnlockKills,
    IconId::UnlockAch,
    IconId::MutGlassCannon,
    IconId::MutBulletHell,
    IconId::MutDrift,
    IconId::MutFrenzy,
    IconId::MutIronMan,
    IconId::ArenaCircle,
    IconId::ArenaDonut,
    IconId::ArenaCross,
    IconId::ArenaDiamond,
    IconId::EvMeteor,
    IconId::EvSolarFlare,
    IconId::EvNebula,
    IconId::DiffEasy,
    IconId::DiffNormal,
    IconId::DiffHard,
    IconId::ElVolatile,
    IconId::ElSwift,
    IconId::ElShielded,
    IconId::ElSplitter,
    IconId::ElReflector,
    IconId::ElMender,
    IconId::ElWarden,
    IconId::GdBossPersonas,
    IconId::GdBossRage,
    IconId::GdMoveDash,
    IconId::GdBoostUltra,
    IconId::GdComboWaves,
    IconId::GdHangar,
    IconId::GdDaily,
    IconId::GdArenaShapes,
    IconId::GdRunRelics,
    IconId::GdEvents,
    IconId::OffscreenBoss,
    IconId::OffscreenSniper,
    IconId::OffscreenRare,
    IconId::NavPlay,
    IconId::NavDaily,
    IconId::NavHangar,
    IconId::NavSettings,
    IconId::NavGuide,
    IconId::NavQuit,
    IconId::NavResume,
    IconId::NavRetry,
    IconId::NavBack,
    IconId::NavPrev,
    IconId::NavNext,
    IconId::SetDisplay,
    IconId::SetAutofire,
    IconId::SetPodStyle,
    IconId::SetGamepad,
    IconId::SetVibration,
    IconId::SetDeadzone,
    IconId::SetArenaScale,
    IconId::SetMusic,
    IconId::SetSfx,
    IconId::SetShake,
    IconId::SetFx,
    IconId::SetMotion,
    IconId::SetColorblind,
    IconId::SetContrast,
    IconId::InWasd,
    IconId::InArrows,
    IconId::InSpace,
    IconId::InShift,
    IconId::InQ,
    IconId::InEnter,
    IconId::InEsc,
    IconId::InLmb,
    IconId::InRmb,
    IconId::InPadLs,
    IconId::InPadRs,
    IconId::InPadDpad,
    IconId::InPadA,
    IconId::InPadB,
    IconId::InPadX,
    IconId::InPadY,
    IconId::InPadLbRb,
    IconId::InPadLtRt,
    IconId::InPadStart,
    IconId::InTouchSticks,
];
