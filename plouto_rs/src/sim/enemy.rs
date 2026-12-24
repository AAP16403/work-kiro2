use crate::sim::bulwark::Bulwark;
use crate::sim::conductor::Baton;
use crate::sim::harvester::Haul;
use crate::sim::config::enemy_radius;
use crate::sim::math::Vec2;
use crate::sim::signature::SignatureCast;
use crate::sim::splitter::Brood;
use crate::sim::tether::Twin;
use crate::sim::stagger::BreakGauge;
use std::f32::consts::TAU;

/// Player-facing identity shared by boss banners, the HUD, and the field guide.
pub fn boss_title(behavior: &str) -> String {
    let name = match behavior {
        "boss_thunder" => "STORM SOVEREIGN",
        "boss_laser" => "PRISMA OVERLORD",
        "boss_trapmaster" => "FORGE WARDEN",
        "boss_swarmqueen" => "BROOD MATRIARCH",
        "boss_brute" => "GORGON JUGGERNAUT",
        "boss_abyss_gaze" => "OCULAR ABYSS",
        "boss_womb_core" => "ORIGIN NEXUS",
        "boss_eclipse_archon" => "ECLIPSE ARCHON",
        _ => {
            let stripped = behavior.strip_prefix("boss_").unwrap_or(behavior);
            return stripped.replace('_', " ").to_ascii_uppercase();
        }
    };
    name.to_string()
}

pub const RUN_KEY_STEP: i64 = 7919;
pub const SWARM_SLOTS: i64 = 127;
pub const SWARM_RANKS: i64 = 97;
pub const WOMB_PULSE_TELEGRAPH: f32 = 0.52;
pub const TRAPMASTER_TELEGRAPH: f32 = 0.72;
pub const ABYSS_GAZE_TELEGRAPH: f32 = 0.68;
pub const SWARMQUEEN_TELEGRAPH: f32 = 0.78;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossPersona {
    Aggressive,
    Cautious,
    Trickster,
}

impl BossPersona {
    pub fn as_str(self) -> &'static str {
        match self {
            BossPersona::Aggressive => "aggressive",
            BossPersona::Cautious => "cautious",
            BossPersona::Trickster => "trickster",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyRole {
    Chaser,
    Ranged,
    Sniper,
    Bomber,
    Tank,
    Charger,
    Spitter,
    Flyer,
    Engineer,
    Swarm,
    EggSac,
    Boss,
    Sentinel,
    Splitter,
    Shard,
    Tether,
    Burrower,
    Harvester,
    Conductor,
}

impl EnemyRole {
    pub fn from_key(behavior: &str) -> Option<Self> {
        match behavior {
            "chaser" => Some(Self::Chaser),
            "ranged" => Some(Self::Ranged),
            "sniper" => Some(Self::Sniper),
            "bomber" => Some(Self::Bomber),
            "tank" => Some(Self::Tank),
            "charger" => Some(Self::Charger),
            "spitter" => Some(Self::Spitter),
            "flyer" => Some(Self::Flyer),
            "engineer" => Some(Self::Engineer),
            "swarm" => Some(Self::Swarm),
            "sentinel" => Some(Self::Sentinel),
            "splitter" => Some(Self::Splitter),
            "shard" => Some(Self::Shard),
            "tether" => Some(Self::Tether),
            "burrower" => Some(Self::Burrower),
            "harvester" => Some(Self::Harvester),
            "conductor" => Some(Self::Conductor),
            "egg_sac" => Some(Self::EggSac),
            s if s == "boss" || s.starts_with("boss_") => Some(Self::Boss),
            _ => None,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Chaser => "chaser",
            Self::Ranged => "ranged",
            Self::Sniper => "sniper",
            Self::Bomber => "bomber",
            Self::Tank => "tank",
            Self::Charger => "charger",
            Self::Spitter => "spitter",
            Self::Flyer => "flyer",
            Self::Engineer => "engineer",
            Self::Swarm => "swarm",
            Self::Sentinel => "sentinel",
            Self::Splitter => "splitter",
            Self::Shard => "shard",
            Self::Tether => "tether",
            Self::Burrower => "burrower",
            Self::Harvester => "harvester",
            Self::Conductor => "conductor",
            Self::EggSac => "egg_sac",
            Self::Boss => "boss",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Chaser => 0,
            Self::Ranged => 1,
            Self::Sniper => 2,
            Self::Bomber => 3,
            Self::Tank => 4,
            Self::Charger => 5,
            Self::Spitter => 6,
            Self::Flyer => 7,
            Self::Engineer => 8,
            Self::Swarm => 9,
            Self::EggSac => 10,
            Self::Boss => 11,
            Self::Sentinel => 12,
            Self::Splitter => 13,
            Self::Shard => 14,
            Self::Tether => 15,
            Self::Burrower => 16,
            Self::Harvester => 17,
            Self::Conductor => 18,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AttackPhase {
    Idle,
    Windup { frac: f32 },
    Active,
    Recover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnemySubState {
    #[default]
    None,
    // Charger
    ChargerRepositioning,
    ChargerWindup,
    ChargerCharging,
    ChargerCooldown,
    // Flyer
    FlyerCircling,
    FlyerWindup,
    FlyerDashing,
    // Sniper
    SniperWindup,
    SniperRecover,
    // Common ranged volleys
    RangedWindup,
    SpitterWindup,
    EngineerWindup,
    BomberWindup,
    TankWindup,
    SentinelBashWindup,
    SentinelBashing,
    SplitterWindup,
    SplitterSlam,
    TetherWindup,
    TetherSweep,
    TetherShot,
    BurrowDig,
    BurrowUnder,
    BurrowMark,
    BurrowErupt,
    HarvesterWindup,
    ConductorWindup,
    // Boss Thunder
    ThunderStalk,
    ThunderTeleportOut,
    ThunderTeleportIn,
    ThunderWindup,
    ThunderAttack,
    ThunderCageWindup,
    ThunderSpiralAttack,
    ThunderClapWindup,
    ThunderStormFront,
    // Origin Nexus
    WombPulseTelegraph,
    NexusPhalanxWindup,
    NexusPhalanxCascade,
    NexusStakesWindup,
    NexusArteryWindup,
    NexusSystole,
    NexusDiastole,
    // Boss Laser
    LaserReposition,
    LaserMoving,
    LaserCharge,
    LaserAttack,
    LaserWingWindup,
    LaserRefractDeploy,
    LaserPrismWindup,
    LaserLensWindup,
    // Boss Brute
    BruteChase,
    BruteTelegraph,
    BruteCharge,
    BruteStun,
    BruteRecover,
    BruteSeismicWindup,
    BruteBoulderWindup,
    /// Raises both fists; each pound sends out a shockwave ring.
    BrutePoundWindup,
    /// Crouches while a landing marker locks on.
    BruteLeapWindup,
    /// Airborne; no contact damage until it lands.
    BruteLeap,
    // Eclipse Archon
    EclipseOrbit,
    EclipseCharge,
    EclipseBurst,
    EclipseEscape,
    EclipseLanceWindup,
    EclipseTotalityWindup,
    EclipseTotalityActive,
    EclipseNightfall,
    EclipseCorona,
    // Brood Matriarch
    QueenBroodTelegraph,
    QueenSwarmTelegraph,
    QueenVolleyTelegraph,
    QueenEggArtilleryWindup,
    QueenRallyWindup,
    QueenSwoopWindup,
    QueenSwoopDash,
    QueenSilkWindup,
    QueenShriekWindup,
    // Forge Warden and Ocular Abyss
    TrapmasterTelegraph,
    TrapmasterSlagWindup,
    TrapmasterSummonTelegraph,
    TrapmasterLane,
    TrapmasterAnvilWindup,
    AbyssTelegraph,
    AbyssCageWindup,
    AbyssMeteorRain,
    AbyssScissorWindup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackDenialReason {
    SameTypeStagger,
    CommitmentBudget,
}

#[derive(Debug, Clone)]
pub struct EnemyAi {
    pub attack_mult: f32,
    pub forward_lock_t: f32,
    pub formation_bias: Option<f32>,
    pub formation_slot: Option<u16>,
    pub slot_bias: Option<f32>,
    pub squad_rank: Option<f32>,
    pub reflect_cd_left: f32,
    pub boost_ram_ready_at: f32,
    pub dodge_active_left: f32,
    pub dodge_cooldown_left: f32,
    pub dodge_direction: Vec2,
    pub attack_denied_t: f32,
    pub attack_denial_reason: Option<AttackDenialReason>,
    /// Attack scheduler timestamps measured against `SimState::enemy_time`.
    pub last_attack_started_at: f32,
    pub last_forced_attack_started_at: f32,
    pub mender_cd: f32,
    pub mender_pulse: f32,
    pub sniper_aim: Vec2,

    // Core AI v2 fields
    pub heading: Vec2,
    pub accel_vec: Vec2,
    pub last_seen_intent: Vec2,
    /// Intent shown before the latest snapshot, and the enemy seconds left in the ramp from it
    /// to `last_seen_intent` (aim steps ease instead of jumping). `aim_intent_ready` stays false
    /// until the first snapshot, which is taken without a ramp.
    pub aim_intent_prev: Vec2,
    pub aim_intent_blend_t: f32,
    pub aim_intent_ready: bool,
    pub retarget_left: f32,
    pub aimed_at_t: f32,
    pub director_granted: bool,
    pub squad: Option<u8>,
    /// Way round the player it is travelling (-1, 0 or 1).
    pub travel_side: f32,
    /// Fixed-size projectile threat reaction tracker: (proj_hash, seen_time), 0 = empty.
    pub threat_seen: [(u64, f32); 8],

    // Generic sub-state machine & timers
    pub sub_state: EnemySubState,
    pub state_timer: Option<f32>,
    pub sub_timer: f32,
    /// Full length of the active windup in the same remaining-time units as `sub_timer`,
    /// so `attack_phase()` fractions start at 0 for every volley, including follow-up shots.
    pub windup_span: f32,

    // Chaser lunge
    pub lunge_cd: Option<f32>,
    pub lunge_t: f32,
    pub lunge_windup: f32,
    pub lunge_dir: Vec2,
    pub orbit_sign: Option<f32>,
    /// Orbit flip ramp: tangential weight multiplier in [0, 1]; `orbit_flip_pending` means the
    /// weight is easing to zero before `orbit_sign` swaps and eases back in.
    pub orbit_gain: f32,
    pub orbit_flip_pending: bool,
    /// Enemy seconds left in the post-lunge pursuit ease-in (0 = none).
    pub post_lunge_t: f32,

    // Charger / Flyer / Brute dash & charge
    pub charger_dashing: bool,
    pub charge_target: Vec2,
    pub charge_dir: Vec2,
    pub dash_target: Vec2,

    // Ranged / Spitter
    pub burst_left: i32,
    pub burst_gap: f32,
    pub relocate_t: f32,
    pub strafe_sign: Option<f32>,
    pub volley_mode: i32,

    // Tank
    pub brace_t: Option<f32>,
    pub push_t: f32,
    pub turret_dir: Vec2,
    pub burst_shots_left: u8,

    // Charger miss-brake
    pub charge_brake_t: f32,

    // Engineer support pulse & bolt fallback
    pub support_cd: f32,
    pub support_pulse: f32,
    pub engineer_bolt_mode: bool,

    // Active elite state (Swift Slipstream, Shielded Aegis Recharge, Warden Bulwark Pulse)
    pub elite_action_cd: f32,
    pub shield_max: i32,
    pub shield_regen_idle: f32,
    pub shield_channel_left: f32,

    // Egg sac
    pub hatch_timer: f32,
    pub max_hatch_timer: f32,

    // Telegraph laser id
    pub telegraph_beam_id: Option<u64>,

    // Boss fields
    pub boss_initialized: bool,
    pub boss_max_hp: i32,
    pub boss_phase_recovery_left: f32,
    pub persona: BossPersona,
    pub phase: i32,
    pub gun_idx: usize,
    pub thunder_projectile_cycle: usize,
    pub rage: bool,
    pub move_target: Vec2,
    pub summon_targets: [Vec2; 3],
    pub summon_target_count: u8,
    pub laser_tick: f32,
    pub break_gauge: BreakGauge,
    /// Recent damage as a share of max health; high values mean the boss is armouring up.
    pub burst_heat: f32,
    /// Extra speed of the last enemies of a wave, see `squads::rouse_stragglers`.
    pub hurry: f32,
    /// A Mender with nobody else to mend; it fights instead.
    pub lone_mender: bool,
    /// Seconds a boss has been fought.
    pub fight_time: f32,
    pub signature: Option<SignatureCast>,
    /// Enemy-time seconds until a phase III boss repeats its signature. Negative = not scheduled.
    pub signature_cd: f32,

    /// Unique role move (blink, carpet, fence and so on): cooldown, running timer and step count.
    pub role_cd: f32,
    pub role_t: f32,
    pub role_n: u8,
    /// Set while a late-wave second step of an attack is running.
    pub encore: u8,
}

impl Default for EnemyAi {
    fn default() -> Self {
        Self {
            attack_mult: 1.0,
            forward_lock_t: 0.0,
            formation_bias: None,
            formation_slot: None,
            slot_bias: None,
            squad_rank: None,
            reflect_cd_left: 0.0,
            boost_ram_ready_at: 0.0,
            dodge_active_left: 0.0,
            dodge_cooldown_left: 0.0,
            dodge_direction: Vec2::ZERO,
            attack_denied_t: 0.0,
            attack_denial_reason: None,
            last_attack_started_at: -1_000.0,
            last_forced_attack_started_at: -1_000.0,
            mender_cd: 0.0,
            mender_pulse: 0.0,
            sniper_aim: Vec2::ZERO,
            heading: Vec2::new(1.0, 0.0),
            accel_vec: Vec2::ZERO,
            last_seen_intent: Vec2::ZERO,
            aim_intent_prev: Vec2::ZERO,
            aim_intent_blend_t: 0.0,
            aim_intent_ready: false,
            retarget_left: 0.0,
            aimed_at_t: 0.0,
            director_granted: false,
            squad: None,
            travel_side: 0.0,
            threat_seen: [(0, 0.0); 8],
            sub_state: EnemySubState::None,
            state_timer: None,
            sub_timer: 0.0,
            windup_span: 1.0,
            lunge_cd: None,
            lunge_t: 0.0,
            lunge_windup: 0.0,
            lunge_dir: Vec2::new(1.0, 0.0),
            orbit_sign: None,
            orbit_gain: 1.0,
            orbit_flip_pending: false,
            post_lunge_t: 0.0,
            charger_dashing: false,
            charge_target: Vec2::ZERO,
            charge_dir: Vec2::new(1.0, 0.0),
            dash_target: Vec2::ZERO,
            burst_left: 0,
            burst_gap: 0.0,
            relocate_t: 0.0,
            strafe_sign: None,
            volley_mode: 0,
            brace_t: None,
            push_t: 0.0,
            turret_dir: Vec2::new(1.0, 0.0),
            burst_shots_left: 0,
            charge_brake_t: 0.0,
            support_cd: 2.2,
            support_pulse: 0.0,
            engineer_bolt_mode: false,
            elite_action_cd: 0.0,
            shield_max: 0,
            shield_regen_idle: 0.0,
            shield_channel_left: 0.0,
            hatch_timer: 4.0,
            max_hatch_timer: 4.0,
            telegraph_beam_id: None,
            boss_initialized: false,
            boss_max_hp: 0,
            boss_phase_recovery_left: 0.0,
            persona: BossPersona::Aggressive,
            phase: 0,
            gun_idx: 0,
            thunder_projectile_cycle: 0,
            rage: false,
            move_target: Vec2::ZERO,
            summon_targets: [Vec2::ZERO; 3],
            summon_target_count: 0,
            laser_tick: 0.0,
            break_gauge: BreakGauge::default(),
            burst_heat: 0.0,
            hurry: 0.0,
            lone_mender: false,
            fight_time: 0.0,
            signature: None,
            signature_cd: -1.0,
            role_cd: 0.0,
            role_t: 0.0,
            role_n: 0,
            encore: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Enemy {
    pub id: u64,
    pub spawn_index: i64,
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    pub hp: i32,
    pub max_hp: i32,
    pub speed: f32,
    pub behavior: String,
    pub role: EnemyRole,
    pub radius: f32,
    pub t: f32,
    pub attack_cd: f32,
    pub seed: f32,
    pub is_elite: bool,
    pub elite_affix: String,
    pub shield: i32,
    pub hit_flash_timer: f32,
    pub stun_until: f32,
    /// Slowed (bosses: weakened) by Cryo Rounds until this time.
    pub chill_until: f32,
    pub vortex_acc: f32,
    pub is_dead: bool,
    pub ai: EnemyAi,
    /// The front shield of a Sentinel; all zero for everyone else.
    pub bulwark: Bulwark,
    /// Family of a Splitter or shard.
    pub brood: Brood,
    /// Link between Tether Twins.
    pub twin: Twin,
    /// What a Harvester carries.
    pub haul: Haul,
    /// Who a Conductor leads, and whether this enemy is led.
    pub baton: Baton,
}

impl Enemy {
    pub fn new(id: u64, pos: Vec2, hp: i32, speed: f32, behavior: &str) -> Self {
        Self {
            id,
            spawn_index: -1,
            pos,
            prev_pos: pos,
            vel: Vec2::ZERO,
            hp,
            max_hp: hp,
            speed,
            behavior: behavior.to_string(),
            role: EnemyRole::from_key(behavior).unwrap_or(EnemyRole::Chaser),
            radius: enemy_radius(behavior),
            t: 0.0,
            attack_cd: 0.0,
            seed: 0.0,
            is_elite: false,
            elite_affix: String::new(),
            shield: 0,
            hit_flash_timer: 0.0,
            stun_until: -1.0,
            chill_until: -1.0,
            vortex_acc: 0.0,
            is_dead: false,
            ai: EnemyAi::default(),
            bulwark: Bulwark::default(),
            brood: Brood::default(),
            twin: Twin::default(),
            haul: Haul::default(),
            baton: Baton::default(),
        }
    }

    pub fn is_boss(&self) -> bool {
        self.role == EnemyRole::Boss || self.behavior.starts_with("boss_")
    }

    /// Under the floor: nothing can hit it or touch it.
    pub fn is_buried(&self) -> bool {
        matches!(
            self.ai.sub_state,
            EnemySubState::BurrowUnder | EnemySubState::BurrowMark | EnemySubState::BurrowErupt
        )
    }

    pub fn is_chilled(&self, now: f32) -> bool {
        now < self.chill_until
    }

    pub fn is_stunned(&self, now: f32) -> bool {
        now < self.stun_until
    }

    pub fn attack_phase(&self) -> AttackPhase {
        match self.role {
            EnemyRole::Chaser => {
                if self.ai.lunge_windup > 0.0 {
                    AttackPhase::Windup {
                        frac: (1.0 - self.ai.lunge_windup / 0.22).clamp(0.0, 1.0),
                    }
                } else if self.ai.lunge_t > 0.0 {
                    AttackPhase::Active
                } else {
                    AttackPhase::Idle
                }
            }
            EnemyRole::Charger => match self.ai.sub_state {
                EnemySubState::ChargerWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.state_timer.unwrap_or(0.0) / 0.5).clamp(0.0, 1.0),
                },
                EnemySubState::ChargerCharging => AttackPhase::Active,
                EnemySubState::ChargerCooldown => AttackPhase::Recover,
                _ => AttackPhase::Idle,
            },
            EnemyRole::Flyer => match self.ai.sub_state {
                EnemySubState::FlyerWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.state_timer.unwrap_or(0.0) / 0.45).clamp(0.0, 1.0),
                },
                EnemySubState::FlyerDashing => AttackPhase::Active,
                _ => AttackPhase::Idle,
            },
            EnemyRole::Sniper => match self.ai.sub_state {
                EnemySubState::SniperWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / 0.92).clamp(0.0, 1.0),
                },
                EnemySubState::SniperRecover => AttackPhase::Recover,
                _ => AttackPhase::Idle,
            },
            EnemyRole::Ranged => match self.ai.sub_state {
                EnemySubState::RangedWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / self.ai.windup_span.max(1e-3)).clamp(0.0, 1.0),
                },
                _ => AttackPhase::Idle,
            },
            EnemyRole::Spitter => match self.ai.sub_state {
                EnemySubState::SpitterWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / 0.38).clamp(0.0, 1.0),
                },
                _ => AttackPhase::Idle,
            },
            EnemyRole::Engineer => match self.ai.sub_state {
                EnemySubState::EngineerWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / self.ai.windup_span.max(1e-3)).clamp(0.0, 1.0),
                },
                _ => AttackPhase::Idle,
            },
            EnemyRole::Bomber => match self.ai.sub_state {
                EnemySubState::BomberWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / 0.60).clamp(0.0, 1.0),
                },
                _ => AttackPhase::Idle,
            },
            EnemyRole::Tank => match self.ai.sub_state {
                EnemySubState::TankWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / self.ai.windup_span.max(1e-3)).clamp(0.0, 1.0),
                },
                _ => AttackPhase::Idle,
            },
            EnemyRole::Boss => match self.ai.sub_state {
                EnemySubState::ThunderWindup
                | EnemySubState::ThunderCageWindup
                | EnemySubState::ThunderClapWindup
                | EnemySubState::LaserPrismWindup
                | EnemySubState::LaserLensWindup
                | EnemySubState::WombPulseTelegraph
                | EnemySubState::NexusPhalanxWindup
                | EnemySubState::NexusStakesWindup
                | EnemySubState::NexusArteryWindup
                | EnemySubState::NexusSystole
                | EnemySubState::NexusDiastole
                | EnemySubState::QueenSilkWindup
                | EnemySubState::QueenShriekWindup
                | EnemySubState::LaserCharge
                | EnemySubState::LaserWingWindup
                | EnemySubState::LaserRefractDeploy
                | EnemySubState::BruteTelegraph
                | EnemySubState::BruteSeismicWindup
                | EnemySubState::BruteBoulderWindup
                | EnemySubState::BrutePoundWindup
                | EnemySubState::BruteLeapWindup
                | EnemySubState::EclipseCharge
                | EnemySubState::EclipseLanceWindup
                | EnemySubState::EclipseTotalityWindup
                | EnemySubState::QueenBroodTelegraph
                | EnemySubState::QueenSwarmTelegraph
                | EnemySubState::QueenVolleyTelegraph
                | EnemySubState::QueenEggArtilleryWindup
                | EnemySubState::QueenRallyWindup
                | EnemySubState::QueenSwoopWindup
                | EnemySubState::TrapmasterTelegraph
                | EnemySubState::TrapmasterSlagWindup
                | EnemySubState::TrapmasterSummonTelegraph
                | EnemySubState::TrapmasterAnvilWindup
                | EnemySubState::AbyssTelegraph
                | EnemySubState::AbyssCageWindup
                | EnemySubState::AbyssScissorWindup => AttackPhase::Windup { frac: 0.5 },
                EnemySubState::ThunderAttack
                | EnemySubState::ThunderSpiralAttack
                | EnemySubState::ThunderStormFront
                | EnemySubState::LaserAttack
                | EnemySubState::BruteCharge
                | EnemySubState::BruteLeap
                | EnemySubState::EclipseBurst
                | EnemySubState::EclipseTotalityActive
                | EnemySubState::EclipseNightfall
                | EnemySubState::EclipseCorona
                | EnemySubState::TrapmasterLane
                | EnemySubState::QueenSwoopDash
                | EnemySubState::AbyssMeteorRain
                | EnemySubState::NexusPhalanxCascade => AttackPhase::Active,
                EnemySubState::BruteStun | EnemySubState::BruteRecover => AttackPhase::Recover,
                _ => AttackPhase::Idle,
            },
            EnemyRole::Swarm | EnemyRole::EggSac | EnemyRole::Shard => AttackPhase::Idle,
            EnemyRole::Tether => match self.ai.sub_state {
                EnemySubState::TetherWindup | EnemySubState::TetherShot => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / self.ai.windup_span.max(1e-3)).clamp(0.0, 1.0),
                },
                EnemySubState::TetherSweep => AttackPhase::Active,
                _ => AttackPhase::Idle,
            },
            EnemyRole::Burrower => match self.ai.sub_state {
                EnemySubState::BurrowDig | EnemySubState::BurrowMark => AttackPhase::Windup {
                    frac: (1.0
                        - self.ai.sub_timer
                            / if self.ai.sub_state == EnemySubState::BurrowDig { 0.45 } else { 0.8 })
                    .clamp(0.0, 1.0),
                },
                EnemySubState::BurrowUnder | EnemySubState::BurrowErupt => AttackPhase::Active,
                _ => AttackPhase::Idle,
            },
            EnemyRole::Harvester | EnemyRole::Conductor => match self.ai.sub_state {
                EnemySubState::HarvesterWindup | EnemySubState::ConductorWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / self.ai.windup_span.max(1e-3)).clamp(0.0, 1.0),
                },
                _ => AttackPhase::Idle,
            },
            EnemyRole::Splitter => match self.ai.sub_state {
                EnemySubState::SplitterWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / self.ai.windup_span.max(1e-3)).clamp(0.0, 1.0),
                },
                EnemySubState::SplitterSlam => AttackPhase::Active,
                _ => AttackPhase::Idle,
            },
            EnemyRole::Sentinel => match self.ai.sub_state {
                EnemySubState::SentinelBashWindup => AttackPhase::Windup {
                    frac: (1.0 - self.ai.sub_timer / self.ai.windup_span.max(1e-3)).clamp(0.0, 1.0),
                },
                EnemySubState::SentinelBashing => AttackPhase::Active,
                _ => AttackPhase::Idle,
            },
        }
    }
}

/// Assign deterministic per-run spawn index and derived swarm keys without relying on memory addresses.
pub fn assign_run_keys(enemy: &mut Enemy, enemy_spawn_count: &mut i64) {
    if enemy.spawn_index < 0 {
        let idx = *enemy_spawn_count;
        *enemy_spawn_count = idx + 1;
        enemy.spawn_index = idx;
    }
    if enemy.ai.slot_bias.is_none() {
        let m = (enemy.spawn_index * RUN_KEY_STEP).rem_euclid(SWARM_SLOTS);
        enemy.ai.slot_bias = Some((m as f32 / SWARM_SLOTS as f32) * TAU);
    }
    if enemy.ai.squad_rank.is_none() {
        let m = (enemy.spawn_index * RUN_KEY_STEP).rem_euclid(SWARM_RANKS);
        enemy.ai.squad_rank = Some(m as f32 / SWARM_RANKS as f32);
    }
}

/// Stable swarm subgroup and lane derived from the run key, so casualties do
/// not cause surviving fighters to jump to newly numbered formation slots.
pub fn swarm_formation_key(enemy: &Enemy) -> (usize, usize) {
    let spawn_key = if enemy.spawn_index >= 0 {
        enemy.spawn_index
    } else {
        enemy.id as i64
    };
    let slot = (spawn_key.rem_euclid(SWARM_SLOTS) * RUN_KEY_STEP).rem_euclid(SWARM_SLOTS) as usize;
    (slot % 3, slot / 3)
}

/// Deterministic order bias in `[0, 1)` used to assign formation arcs cleanly.
pub fn unit_order_bias(enemy: &mut Enemy) -> f32 {
    if let Some(b) = enemy.ai.formation_bias {
        return b;
    }
    let m = (enemy.spawn_index.max(0) * RUN_KEY_STEP).rem_euclid(997);
    let b = (m as f32) / 997.0;
    enemy.ai.formation_bias = Some(b);
    b
}
