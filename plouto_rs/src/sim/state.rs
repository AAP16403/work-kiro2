use crate::sim::achievements::RunStats;
use crate::sim::archetypes::{
    apply_archetype_to_player, scaled_archetype_max_hp, ArchetypeDef, DEFAULT_ARCHETYPE_ID,
};
use crate::sim::behaviors::SwarmBrain;
use crate::sim::config::{
    enemy_radius, projectile_radius, RuntimeConfig, ARENA_MARGIN_DEFAULT, CRIT_CHANCE_BASE,
    CRIT_MULT_BASE, MAP_DONUT, PLAYER_HP, PLAYER_RADIUS, ROOM_RADIUS_DEFAULT, SCREEN_H, SCREEN_W,
    SHAKE_CAP,
};
use crate::sim::director::AttackDirectorState;
use crate::sim::dodge::FocusState;
use crate::sim::drone::DroneState;
use crate::sim::enemy::Enemy;
use crate::sim::events::ArenaEvent;
use crate::sim::evolution::EvolutionState;
use crate::sim::hazards::{
    ArenaCage, BossMeteor, GravityField, LaserBeam, PendingSplit, PhalanxSpear, RefractionNode,
    ShockRing,
    ThunderLine, Trap, UltraWave,
};
use crate::sim::layout::Obstacle;
use crate::sim::level::{difficulty_mods, UltraPityTracker};
use crate::sim::math::{clamp_entity_to_map, compute_room_radius, Vec2};
use crate::sim::meta::MetaUpgrades;
use crate::sim::mutations::{xp_threshold_for_level, MutationOffer, MutationState};
use crate::sim::mutators::{
    apply_mutators, combined_score_multiplier, normalize_selection, scaled_max_hp, RunRules,
};
use crate::sim::objectives::{arena_speed_bonus, player_in_cross_surge, ArenaObjective};
use crate::sim::perception::PerceptionMemory;
use crate::sim::player::Player;
use crate::sim::powerup::PowerUp;
use crate::sim::projectile::Projectile;
use crate::sim::rng::SimRng;
use crate::sim::rpg::{
    recompute_temp_mods, ActiveTempReward, PermRewardDef, TempMods, TempRewardDef,
};
use crate::sim::score::ScoreTracker;
use crate::sim::ships;
use crate::sim::skins::RunSkin;
use crate::sim::specials::{AfterburnSystem, ChainSystem, EchoRing, RepulsorSystem, ShardPool};
use crate::sim::squads::SquadState;
use crate::sim::tactics::SquadTacticState;
use crate::sim::weapons::get_weapon_for_wave;

#[derive(Debug, Clone, Default)]
pub struct SimInput {
    pub move_dir: Vec2,
    pub aim_world: Vec2,
    pub fire_held: bool,
    pub boost_held: bool,
    pub dash_pressed: bool,
    pub ultra_pressed: bool,
    pub ultra_held: bool,
}

#[derive(Debug, Clone)]
pub struct BossRewardOffer {
    pub temp_options: Vec<&'static TempRewardDef>,
    pub perm_options: Vec<&'static PermRewardDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageTarget {
    Player,
    Enemy(u64),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageRejection {
    NonPositive,
    Invulnerable,
    MissingTarget,
    SupersededByStrongerSameStepHit,
}

/// A single, resolved damage application. The adjusted amount is pre-shield;
/// shield and health amounts describe where it actually landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageResult {
    pub source: &'static str,
    pub target: DamageTarget,
    pub raw_damage: i32,
    pub adjusted_damage: i32,
    pub shield_damage: i32,
    pub health_damage: i32,
    pub rejected: Option<DamageRejection>,
    pub killed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingPlayerDamage {
    pub source: &'static str,
    pub raw_damage: i32,
    pub grace_seconds: f32,
}

#[derive(Debug, Clone)]
pub struct PendingReflect {
    pub pos: Vec2,
    pub dir: Vec2,
    pub damage: i32,
    pub delay_left: f32,
}

/// Event stream emitted deterministically by `sim::step()` so audio, particles, popups, HUD, and
/// advanced shader FX react without coupling simulation math to rendering state.
#[derive(Debug, Clone)]
pub enum SimEvent {
    DamageResolved(DamageResult),
    Audio {
        clip: &'static str,
        volume: f32,
        pitch_jitter: f32,
        min_gap: f32,
    },
    AudioCue(&'static str),
    Banner {
        title: String,
        subtitle: String,
        color: [u8; 3],
        duration: f32,
    },
    Popup {
        pos: Vec2,
        text: String,
        color: [u8; 3],
        big: bool,
    },
    HitParticles {
        pos: Vec2,
        color: [u8; 3],
    },
    CritSpark(Vec2),
    /// A shot stopped or slowed by a Sentinel's shield.
    ShieldBlock {
        pos: Vec2,
        normal: Vec2,
        color: [u8; 3],
    },
    /// A Sentinel's shield shattering.
    ShieldBreak {
        pos: Vec2,
        dir: Vec2,
        color: [u8; 3],
    },
    ShieldHit {
        pos: Vec2,
        absorbed: i32,
    },
    WardAbsorb {
        pos: Vec2,
    },
    TetherBeam {
        from: Vec2,
        to: Vec2,
        color: [u8; 3],
    },
    DeathExplosion {
        pos: Vec2,
        color: [u8; 3],
        behavior: String,
    },
    KillBurst {
        pos: Vec2,
        color: [u8; 3],
        big: bool,
    },
    BossDeath(Vec2, [u8; 3]),
    BossDeathFlash,
    BossTeleport {
        from: Vec2,
        to: Vec2,
        color: [u8; 3],
    },
    FlakDetonation(Vec2),
    Shockwave {
        pos: Vec2,
        color: [u8; 3],
        max_radius: f32,
        ttl: f32,
    },
    PickupCollection {
        pos: Vec2,
        color: [u8; 3],
    },
    PickupRing {
        pos: Vec2,
        color: [u8; 3],
    },
    DashEffect {
        pos: Vec2,
        dir: Vec2,
        color: [u8; 3],
    },
    MuzzleFlash {
        pos: Vec2,
        dir: Vec2,
    },
    LaserBeamFx {
        start: Vec2,
        end: Vec2,
        color: [u8; 3],
    },
    VortexSwirl {
        pos: Vec2,
        time: f32,
        radius: f32,
    },
    BoostFlame {
        pos: Vec2,
        dir: Vec2,
    },
    StepDust {
        pos: Vec2,
        dir: Vec2,
    },
    EliteAura {
        pos: Vec2,
        color: [u8; 3],
    },
    RepulsorBlast {
        pos: Vec2,
        stunned_positions: Vec<Vec2>,
    },
    UltraFlash {
        pos: Vec2,
        color: [u8; 3],
        radius: f32,
    },
    ScreenFlashHit(f32),
    ScreenFlashUltra(f32),
    ScreenFlashBoost(f32),
    ScreenFlashDash(f32),
    WaveCleared(i32),
    BossRewardOpened,
    /// The final boss is down; the sim waits for `victory::enter_endless`.
    Victory,
    /// A stop between waves opened (shop, event or sector choice).
    StopOpened(crate::sim::intermission::Stop),
    MutationDraftOpened,
    ObjectiveCompleted {
        pos: Vec2,
        label: &'static str,
    },
    ArenaPulse {
        pos: Vec2,
        radius: f32,
        color: [u8; 3],
    },
    /// The player dashed through a threat; a short Focus slow-down follows.
    PerfectDodge {
        pos: Vec2,
    },
    /// A boss's break gauge filled.
    BossBroken {
        pos: Vec2,
        color: [u8; 3],
    },
    /// A boss started its signature attack.
    BossSignature {
        pos: Vec2,
        name: &'static str,
        color: [u8; 3],
    },
    /// A mutation evolved.
    EvolutionForged {
        pos: Vec2,
        color: [u8; 3],
    },
    GameOver,
}

#[derive(Debug, Clone)]
pub struct RunSetup {
    pub seed: u64,
    pub difficulty: String,
    pub map_type: String,
    pub ship_id: String,
    pub variant_id: String,
    /// Mastery level of the ship, 1-10.
    pub mastery: u8,
    pub mutator_ids: Vec<String>,
    pub daily_date: Option<String>,
    pub view_w: u32,
    pub view_h: u32,
    pub arena_margin: f32,
    pub auto_shoot: bool,
    pub runtime: RuntimeConfig,
    /// Hangar upgrades. Ignored for Daily Challenge runs.
    pub meta: MetaUpgrades,
}

impl Default for RunSetup {
    fn default() -> Self {
        Self {
            seed: 1,
            difficulty: "normal".to_string(),
            map_type: "circle".to_string(),
            ship_id: DEFAULT_ARCHETYPE_ID.to_string(),
            variant_id: ships::STANDARD.to_string(),
            mastery: 1,
            mutator_ids: Vec::new(),
            daily_date: None,
            view_w: SCREEN_W,
            view_h: SCREEN_H,
            arena_margin: ARENA_MARGIN_DEFAULT,
            auto_shoot: true,
            runtime: RuntimeConfig::default(),
            meta: MetaUpgrades::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SimState {
    pub time: f32,
    /// Accumulated enemy-local clock. Time Slow scales this while player time continues.
    pub enemy_time: f32,
    pub wave: i32,
    pub difficulty: String,
    pub map_type: String,
    pub seed: u64,
    pub daily_date: Option<String>,
    pub mutators: Vec<String>,
    pub rules: RunRules,
    pub run_skin: RunSkin,
    pub ship_id: String,
    pub variant_id: String,
    pub mastery: u8,
    /// Hull stats of the ship and variant.
    pub ship_stats: ArchetypeDef,
    /// Kills counted by every-Nth ship rules.
    pub ship_kills: u32,
    /// Fraction of shield carried between steps by the recharge rule.
    pub ship_carry: f32,
    /// The hangar revive has been used.
    pub revived: bool,
    pub runtime: RuntimeConfig,
    pub auto_shoot: bool,

    pub rng: SimRng,
    pub next_entity_id: u64,
    pub enemy_spawn_count: i64,

    pub room_radius: f32,
    pub arena_margin: f32,
    pub layout_seed: u64,
    pub layout_segment: i32,
    pub obstacles: Vec<Obstacle>,

    pub player: Player,
    pub max_enemies: usize,
    pub enemies: Vec<Enemy>,
    pub projectiles: Vec<Projectile>,
    pub powerups: Vec<PowerUp>,
    pub traps: Vec<Trap>,
    pub lasers: Vec<LaserBeam>,
    pub thunders: Vec<ThunderLine>,
    pub arena_cages: Vec<ArenaCage>,
    pub boss_meteors: Vec<BossMeteor>,
    pub shock_rings: Vec<ShockRing>,
    pub phalanx_spears: Vec<PhalanxSpear>,
    pub refraction_nodes: Vec<RefractionNode>,
    pub gravity_fields: Vec<GravityField>,
    pub ultra_waves: Vec<UltraWave>,
    pub pending_splits: Vec<PendingSplit>,

    pub drone: DroneState,
    pub chain: ChainSystem,
    pub repulsor: RepulsorSystem,
    pub afterburn: AfterburnSystem,
    pub shards: ShardPool,
    pub echo_rings: Vec<EchoRing>,
    pub swarm_brain: Option<SwarmBrain>,
    pub perception_mem: PerceptionMemory,
    pub squads: SquadState,
    pub director: AttackDirectorState,
    pub squad_tactics: SquadTacticState,
    pub arena_event: Option<ArenaEvent>,
    pub pity: UltraPityTracker,

    pub wave_active: bool,
    pub last_wave_clear: f32,
    pub enemy_combo_value: i32,
    pub enemy_combo_text: String,
    /// Theme of the last themed wave, so it is not repeated.
    pub wave_theme: u8,
    /// Seconds since the last enemy fell, and how many were left then.
    pub wave_lull: f32,
    pub wave_lull_count: usize,

    pub hitstop: f32,
    // Edge inputs survive hitstop, which pauses simulation time.
    pub(crate) buffered_dash: Option<(Vec2, f32)>,
    pub(crate) buffered_ultra: bool,
    pub shake: f32,
    pub time_slow_was_on: bool,
    pub fanfare_stamp: Option<f32>,

    pub shield_regen_carry: f32,
    pub active_temp_rewards: Vec<ActiveTempReward>,
    pub temp_mods: TempMods,
    pub run_permanent_rewards: Vec<String>,
    pub last_reward_temp_key: String,
    pub last_reward_perm_key: String,
    pub dash_cd_mult: f32,
    pub dash_cd_difficulty: f32,
    pub incoming_damage_mult: f32,
    pub pending_boss_reward: Option<BossRewardOffer>,
    /// Stops still to come before the next wave, and the one that is open.
    pub stops: Vec<crate::sim::intermission::Stop>,
    pub pending_stop: Option<crate::sim::intermission::Stop>,
    /// The route and the current sector's rule. See `sim/sectors.rs`.
    pub sector: crate::sim::sectors::SectorState,
    /// Scrap and items, and the shop shelf that sells them.
    pub items: crate::sim::items::ItemState,
    pub shop: crate::sim::shop::ShopState,

    pub xp: i32,
    pub xp_next: i32,
    pub level: i32,
    pub pending_level_ups: u32,
    pub pending_mutation_offer: Option<MutationOffer>,
    pub mutations: MutationState,
    pub objective: Option<ArenaObjective>,
    pub arena_mechanic_timer: f32,
    pub donut_pulse_warned: bool,
    pub ultra_capacitor: f32,
    pub vampire_kill_counter: u32,
    pub shock_nova_counter: u32,

    pub focus: FocusState,
    pub evolution: EvolutionState,
    pub families: crate::sim::families::FamilyState,
    pub meta: MetaUpgrades,
    pub rerolls_left: u8,

    pub score: ScoreTracker,
    pub run_stats: RunStats,
    pub pending_reflects: Vec<PendingReflect>,
    pub(crate) pending_player_damage: Vec<PendingPlayerDamage>,
    pub(crate) chain_hops_this_step: u8,
    pub game_over: bool,

    // See `sim/victory.rs`.
    pub won: bool,
    pub victory_pending: bool,
    pub endless: bool,
    pub win_wave: i32,
    pub win_time: f32,
}

impl SimState {
    pub fn new(mut setup: RunSetup) -> Self {
        // Interior cover has been removed from the Rust game. Force this off here
        // as well as in defaults so legacy settings and replay files cannot restore it.
        setup.runtime.enable_obstacles = false;
        let mut rng = SimRng::new(setup.seed);
        let difficulty = setup.difficulty.to_ascii_lowercase();
        let mutators = normalize_selection(setup.mutator_ids.iter().map(String::as_str));
        let rules = apply_mutators(&mutators);
        let mods = difficulty_mods(&difficulty);

        // Daily Challenge flies the plain hull: no variant, mastery or hangar upgrades.
        let daily = setup.daily_date.is_some();
        let ship = ships::ship(&setup.ship_id);
        let variant = if daily { 0 } else { ship.variant_index(&setup.variant_id) };
        let mastery = if daily {
            1
        } else {
            setup.mastery.clamp(1, ships::MASTERY_MAX_LEVEL)
        };
        let run_skin = RunSkin::from_skin_id(ship.variants[variant].look)
            .with_gold_trim(mastery >= ships::MASTERY_MAX_LEVEL);
        let arch = ships::stats(ship, variant);

        let room_radius = if setup.view_w > 0 && setup.view_h > 0 {
            compute_room_radius(setup.view_w, setup.view_h, setup.arena_margin)
        } else {
            ROOM_RADIUS_DEFAULT
        };

        let layout_seed = rng.range_i32(0, 1_000_000_000) as u64;
        let obstacles = Vec::new();

        let base_hp = scaled_archetype_max_hp(PLAYER_HP, &arch);
        let max_hp = scaled_max_hp(base_hp, &rules);
        let spawn_pos = if setup.map_type == MAP_DONUT {
            Vec2::new(0.0, -(room_radius * 0.68))
        } else {
            Vec2::ZERO
        };
        let mut player = Player::new(spawn_pos, max_hp);
        apply_archetype_to_player(&mut player, &arch);
        let meta = if setup.daily_date.is_some() {
            MetaUpgrades::default()
        } else {
            setup.meta
        };
        meta.apply_to_player(&mut player);
        player.current_weapon = get_weapon_for_wave(1, &mut rng);

        let mut mutations = MutationState::default();
        if let Some(key) = arch.starting_mutation {
            mutations.add_stack(key);
        }

        let incoming_damage_mult = match difficulty.as_str() {
            "easy" => 0.85,
            "hard" => 1.15,
            _ => 1.0,
        };

        let score_mult = combined_score_multiplier(&mutators);

        let mut run_stats = RunStats::default();
        run_stats.ship = ship.id.to_string();

        let mut state = Self {
            time: 0.0,
            enemy_time: 0.0,
            wave: 1,
            difficulty: difficulty.clone(),
            map_type: setup.map_type,
            seed: setup.seed,
            daily_date: setup.daily_date,
            mutators,
            rules,
            run_skin,
            ship_id: ship.id.to_string(),
            variant_id: ship.variants[variant].id.to_string(),
            mastery,
            ship_stats: arch,
            ship_kills: 0,
            ship_carry: 0.0,
            revived: false,
            runtime: setup.runtime,
            auto_shoot: setup.auto_shoot,
            rng,
            next_entity_id: 1,
            enemy_spawn_count: 0,
            room_radius,
            arena_margin: setup.arena_margin,
            layout_seed,
            layout_segment: 0,
            obstacles,
            player,
            max_enemies: mods.max_enemies,
            enemies: Vec::with_capacity(32),
            projectiles: Vec::with_capacity(128),
            powerups: Vec::with_capacity(16),
            traps: Vec::with_capacity(16),
            lasers: Vec::with_capacity(16),
            thunders: Vec::with_capacity(8),
            arena_cages: Vec::with_capacity(2),
            boss_meteors: Vec::with_capacity(16),
            shock_rings: Vec::with_capacity(8),
            phalanx_spears: Vec::with_capacity(16),
            refraction_nodes: Vec::with_capacity(4),
            gravity_fields: Vec::with_capacity(2),
            ultra_waves: Vec::with_capacity(2),
            pending_splits: Vec::with_capacity(4),
            drone: DroneState::new(),
            chain: ChainSystem::new(),
            repulsor: RepulsorSystem::new(),
            afterburn: AfterburnSystem::new(),
            shards: ShardPool::new(),
            echo_rings: Vec::with_capacity(8),
            swarm_brain: None,
            perception_mem: PerceptionMemory::new(max_hp, setup.view_w, setup.view_h),
            squads: SquadState::new(spawn_pos),
            director: AttackDirectorState::default(),
            squad_tactics: SquadTacticState::default(),
            arena_event: None,
            pity: UltraPityTracker::default(),
            wave_active: false,
            last_wave_clear: 0.0,
            enemy_combo_value: 0,
            enemy_combo_text: String::new(),
            wave_theme: 0,
            wave_lull: 0.0,
            wave_lull_count: 0,
            hitstop: 0.0,
            buffered_dash: None,
            buffered_ultra: false,
            shake: 0.0,
            time_slow_was_on: false,
            fanfare_stamp: None,
            shield_regen_carry: 0.0,
            active_temp_rewards: Vec::new(),
            temp_mods: recompute_temp_mods(&[]),
            run_permanent_rewards: Vec::new(),
            last_reward_temp_key: String::new(),
            last_reward_perm_key: String::new(),
            dash_cd_mult: arch.dash_cd_mult,
            dash_cd_difficulty: mods.dash_cd,
            incoming_damage_mult,
            pending_boss_reward: None,
            stops: Vec::new(),
            pending_stop: None,
            sector: crate::sim::sectors::SectorState::new(setup.seed),
            items: Default::default(),
            shop: Default::default(),
            xp: 0,
            xp_next: xp_threshold_for_level(1),
            level: 1,
            pending_level_ups: 0,
            pending_mutation_offer: None,
            mutations,
            objective: None,
            arena_mechanic_timer: 0.0,
            donut_pulse_warned: false,
            ultra_capacitor: 0.0,
            vampire_kill_counter: 0,
            shock_nova_counter: 0,
            focus: FocusState::default(),
            evolution: EvolutionState::default(),
            families: Default::default(),
            meta,
            rerolls_left: meta.rerolls(),
            score: ScoreTracker::new(&difficulty, score_mult),
            run_stats,
            pending_reflects: Vec::with_capacity(4),
            pending_player_damage: Vec::with_capacity(4),
            chain_hops_this_step: 0,
            game_over: false,
            won: false,
            victory_pending: false,
            endless: false,
            win_wave: 0,
            win_time: 0.0,
        };
        ships::apply_start(&mut state);
        crate::sim::shop::start_run(&mut state);
        state
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        id
    }

    /// Base damage after every multiplier except weapon mastery. 10 is a fresh ship.
    pub fn player_power(&self) -> f32 {
        let cross_dmg = if player_in_cross_surge(
            &self.map_type,
            self.player.pos,
            self.room_radius,
            self.arena_mechanic_timer,
        ) {
            1.10
        } else {
            1.0
        };
        let dmg = (self.player.damage as f32)
            * self.temp_mods.damage
            * self.rules.player_damage_mult
            * cross_dmg;
        self.damage_sources()
            .iter()
            .fold(dmg, |total, (_, mult)| total * mult)
            .max(1.0)
    }

    pub fn effective_player_damage(&self) -> i32 {
        (self.player_power() + 0.5).floor() as i32
    }

    pub fn effective_player_speed(&self) -> f32 {
        let arena_spd = arena_speed_bonus(&self.map_type, self.player.pos, self.room_radius);
        (self.player.speed
            * self.power_speed_mult()
            * self.temp_mods.speed
            * self.score.overdrive_tier().speed_mult()
            * arena_spd
            * self.items.stats.value(crate::sim::items::Stat::MoveSpeed))
            .min(crate::sim::power::PLAYER_SPEED_CAP)
            * self.rules.overclock_mult
    }

    pub fn effective_player_fire_rate(&self) -> f32 {
        self.raw_player_fire_rate().max(crate::sim::config::FIRE_RATE_MIN)
    }

    /// Fire interval before the floor, so what is past it can become damage.
    pub fn raw_player_fire_rate(&self) -> f32 {
        let cross_fire = if player_in_cross_surge(
            &self.map_type,
            self.player.pos,
            self.room_radius,
            self.arena_mechanic_timer,
        ) {
            0.85
        } else {
            1.0
        };
        self.player.fire_rate
            * self.temp_mods.fire_rate
            * self.mutations.fire_interval_mult()
            * self.score.overdrive_tier().fire_interval_mult()
            * cross_fire
            / self.cadence_mult()
            / self.item_fire_rate()
            / self.rules.overclock_mult.max(0.1)
    }

    pub fn effective_crit_chance(&self) -> f32 {
        if ships::never_crits(self) {
            return -1.0;
        }
        self.player.crit_chance_bonus
            + self.core_crit_chance()
            + self.temp_mods.crit_chance
            + self.score.overdrive_tier().crit_chance_bonus()
            + self.items.stats.value(crate::sim::items::Stat::CritChance)
    }

    pub fn effective_crit_mult(&self) -> f32 {
        self.player.crit_mult_bonus
            + self.core_crit_mult()
            + self.temp_mods.crit_mult
            + self.items.stats.value(crate::sim::items::Stat::CritDamage)
    }

    pub fn current_archetype(&self) -> &ArchetypeDef {
        &self.ship_stats
    }

    pub fn effective_dash_cd_mult(&self) -> f32 {
        self.dash_cd_mult
            * self.temp_mods.dash_cd_mult
            * self.core_dash_mult()
            * self.items.stats.value(crate::sim::items::Stat::DashRecharge)
    }

    /// Weapon crit chance + player/reward bonuses (does not include base weapon crit twice).
    pub fn total_weapon_crit_chance(&self, weapon_crit: f32) -> f32 {
        let _ = CRIT_CHANCE_BASE;
        let _ = CRIT_MULT_BASE;
        (weapon_crit + self.effective_crit_chance()).clamp(0.0, 0.85)
    }

    pub fn has_infinite_boost(&self) -> bool {
        self.temp_mods.boost_inf || self.time < self.player.infinite_boost_until
    }

    pub fn add_shake(&mut self, amount: f32, limit: Option<f32>) {
        if amount <= 0.0 {
            return;
        }
        let cap = limit.unwrap_or(SHAKE_CAP).min(SHAKE_CAP);
        // Many same-frame pellets, fragments, and nearby deaths represent one
        // impact cluster. Keep the strongest impulse so small effects cannot
        // stack over a more important hit; `limit` still bounds that source.
        let impulse = amount.min(cap);
        self.shake = self.shake.max(impulse).min(SHAKE_CAP);
    }

    #[inline]
    pub fn player_radius(&self) -> f32 {
        PLAYER_RADIUS
    }

    #[inline]
    pub fn enemy_radius_of(behavior: &str) -> f32 {
        enemy_radius(behavior)
    }

    #[inline]
    pub fn projectile_radius_of(ptype: &str) -> f32 {
        projectile_radius(ptype)
    }

    pub fn ultra_variant_name(&self) -> &'static str {
        match self.player.ultra_variant_idx % 3 {
            0 => "Beam",
            1 => "Tri-Beam",
            _ => "Shockwave",
        }
    }

    /// Update room radius on resize or arena margin change and immediately clamp active entities inside.
    pub fn on_view_resized(&mut self, view_w: u32, view_h: u32, arena_margin: f32) {
        self.arena_margin = arena_margin;
        self.room_radius = compute_room_radius(view_w, view_h, arena_margin);
        self.perception_mem.view_w = view_w;
        self.perception_mem.view_h = view_h;
        let p_pad = PLAYER_RADIUS * 2.0 + 4.0;
        self.player.pos =
            clamp_entity_to_map(self.player.pos, self.room_radius, p_pad, &self.map_type);
        for e in &mut self.enemies {
            e.pos = clamp_entity_to_map(e.pos, self.room_radius, e.radius + 6.0, &self.map_type);
            e.prev_pos = e.pos;
        }
        for pu in &mut self.powerups {
            pu.pos = clamp_entity_to_map(pu.pos, self.room_radius, 12.0, &self.map_type);
        }
        for tr in &mut self.traps {
            tr.pos = clamp_entity_to_map(tr.pos, self.room_radius, 10.0, &self.map_type);
        }
    }
}
