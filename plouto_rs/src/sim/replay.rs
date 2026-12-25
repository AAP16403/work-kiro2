use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::sim::archetypes::DEFAULT_ARCHETYPE_ID;
use crate::sim::config::RuntimeConfig;
use crate::sim::math::Vec2;
use crate::sim::meta::MetaUpgrades;
use crate::sim::state::{RunSetup, SimInput, SimState};
use crate::sim::step::{
    apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, reroll_mutation_offer,
    step,
};

pub const SIMULATION_RULES_VERSION: u32 = 31;
pub const REPLAY_CHECKPOINT_INTERVAL: usize = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayFrame {
    pub dx: f32,
    pub dy: f32,
    pub aim_x: f32,
    pub aim_y: f32,
    pub fire: bool,
    pub boost: bool,
    pub dash: bool,
    pub ultra: bool,
    #[serde(default)]
    pub ultra_held: bool,
}

impl From<&SimInput> for ReplayFrame {
    fn from(i: &SimInput) -> Self {
        Self {
            dx: i.move_dir.x,
            dy: i.move_dir.y,
            aim_x: i.aim_world.x,
            aim_y: i.aim_world.y,
            fire: i.fire_held,
            boost: i.boost_held,
            dash: i.dash_pressed,
            ultra: i.ultra_pressed,
            ultra_held: i.ultra_held,
        }
    }
}

impl From<&ReplayFrame> for SimInput {
    fn from(f: &ReplayFrame) -> Self {
        Self {
            move_dir: Vec2::new(f.dx, f.dy),
            aim_world: Vec2::new(f.aim_x, f.aim_y),
            fire_held: f.fire,
            boost_held: f.boost,
            dash_pressed: f.dash,
            ultra_pressed: f.ultra,
            ultra_held: f.ultra_held,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RewardChoiceRecord {
    pub frame: usize,
    pub temp_key: String,
    pub temp_duration: i32,
    pub perm_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunChange {
    pub frame: usize,
    pub change: RunChangeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RunChangeKind {
    ShopBuy(u8),
    ShopReroll,
    ShopLock(u8),
    ShopSell(u8),
    Resize { width: u32, height: u32 },
    AutoShoot(bool),
    MutationPicked(String),
    MutationRerolled,
    /// Display settings in force from here on (a run continued after changing them).
    Runtime(Box<RuntimeConfig>),
    /// The player carried on after winning.
    EnterEndless,
    /// The player left a stop between waves.
    StopClosed,
    /// The next sector was picked from the offers.
    SectorPicked(u8),
    /// A choice was made in an event.
    EventPicked(u8),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayCheckpoint {
    /// Number of fixed simulation steps completed when this state was captured.
    pub frame: usize,
    pub hash: String,
}

fn default_true() -> bool {
    true
}

fn default_ship_id() -> String {
    DEFAULT_ARCHETYPE_ID.to_string()
}

fn default_variant_id() -> String {
    crate::sim::ships::STANDARD.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recording {
    pub version: u32,
    #[serde(default)]
    pub rules_version: u32,
    #[serde(default)]
    pub daily_date: Option<String>,
    #[serde(default)]
    pub runtime: RuntimeConfig,
    #[serde(default)]
    pub changes: Vec<RunChange>,
    pub seed: u64,
    pub difficulty: String,
    pub map_type: String,
    #[serde(default = "default_ship_id", alias = "archetype")]
    pub ship: String,
    #[serde(default = "default_variant_id")]
    pub variant: String,
    #[serde(default)]
    pub mastery: u8,
    #[serde(default)]
    pub meta: MetaUpgrades,
    pub mutators: Vec<String>,
    pub view_w: u32,
    pub view_h: u32,
    pub arena_margin: f32,
    #[serde(default)]
    pub enable_obstacles: bool,
    #[serde(default)]
    pub enable_destructible_crates: bool,
    #[serde(default = "default_true")]
    pub auto_shoot: bool,
    pub frames: Vec<ReplayFrame>,
    pub rewards: Vec<RewardChoiceRecord>,
    #[serde(default)]
    pub checkpoints: Vec<ReplayCheckpoint>,
    pub final_hash: String,
}

fn state_hash_v2(state: &SimState) -> String {
    let payload = format!(
        "{:.4},{:.4},{},{},{},{},{},{}",
        state.player.pos.x,
        state.player.pos.y,
        state.player.hp,
        state.score.score,
        state.wave,
        state.enemies.len(),
        state.projectiles.len(),
        state.rng.state_fingerprint(),
    );
    let mut hasher = Sha256::new();
    hasher.update(payload.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Historical version-3 fingerprint retained for existing replay files.
fn state_hash_v3(state: &SimState) -> String {
    let mut payload = format!(
        "{:.4},{:.4},{},{},{},{},{},{},{}|",
        state.player.pos.x,
        state.player.pos.y,
        state.player.hp,
        state.score.score,
        state.wave,
        state.enemies.len(),
        state.projectiles.len(),
        state.rng.state_fingerprint(),
        state.runtime.enable_destructible_crates,
    );
    for obstacle in &state.obstacles {
        payload.push_str(&format!(
            "{:08x},{:08x},{:08x},{},{},{};",
            obstacle.pos.x.to_bits(),
            obstacle.pos.y.to_bits(),
            obstacle.radius.to_bits(),
            obstacle.kind,
            obstacle.hp,
            obstacle.max_hp,
        ));
    }
    let mut hasher = Sha256::new();
    hasher.update(payload.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Canonical version-4 fingerprint. Tuple order below is the schema order;
/// entity vectors retain simulation order. The only map held in SimState is
/// sorted explicitly before hashing so HashMap iteration cannot vary by process.
pub fn state_hash(state: &SimState) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"plouto-simulation-state-v4|");
    hasher.update(SIMULATION_RULES_VERSION.to_le_bytes());
    hasher.update(state.rng.state_fingerprint().as_bytes());

    let sections = [
        format!(
            "{:?}",
            (
                state.time,
                state.wave,
                &state.difficulty,
                &state.map_type,
                state.seed,
                &state.daily_date,
                &state.mutators,
                state.rules,
                &state.run_skin,
                &state.ship_id,
            )
        ),
        format!(
            "{:?}",
            (&state.runtime, state.auto_shoot, state.next_entity_id,)
        ),
        format!(
            "{:?}",
            (
                state.enemy_spawn_count,
                state.enemy_time,
                state.room_radius,
                state.arena_margin,
                state.layout_seed,
                state.layout_segment,
                &state.obstacles,
                &state.player,
                state.max_enemies,
            )
        ),
        format!(
            "{:?}",
            (
                &state.enemies,
                &state.projectiles,
                &state.powerups,
                &state.traps,
                &state.lasers,
                &state.thunders,
            )
        ),
        format!(
            "{:?}",
            (
                &state.arena_cages,
                &state.boss_meteors,
                &state.shock_rings,
                &state.phalanx_spears,
                &state.refraction_nodes,
                &state.gravity_fields,
                &state.ultra_waves,
                &state.pending_splits,
            )
        ),
        format!(
            "{:?}",
            (
                &state.drone,
                &state.chain,
                &state.repulsor,
                &state.afterburn.segments,
                state.afterburn.next_drop_at,
                &state.shards,
                &state.echo_rings,
                &state.swarm_brain,
                &state.arena_event,
                &state.pity,
            )
        ),
        format!(
            "{:?}",
            (
                &state.perception_mem,
                &state.squads,
                &state.director,
                &state.squad_tactics,
            )
        ),
        format!(
            "{:?}",
            (
                state.wave_active,
                state.last_wave_clear,
                state.enemy_combo_value,
                &state.enemy_combo_text,
                (state.wave_theme, state.wave_lull),
                state.hitstop,
                state.buffered_dash,
                state.buffered_ultra,
                state.shake,
                state.time_slow_was_on,
            )
        ),
        format!(
            "{:?}",
            (
                state.fanfare_stamp,
                state.shield_regen_carry,
                &state.active_temp_rewards,
                &state.temp_mods,
                &state.run_permanent_rewards,
                &state.last_reward_temp_key,
                &state.last_reward_perm_key,
            )
        ),
        format!(
            "{:?}",
            (
                state.dash_cd_mult,
                state.dash_cd_difficulty,
                state.incoming_damage_mult,
                (&state.pending_boss_reward, &state.stops, state.pending_stop),
                state.xp,
                state.xp_next,
                state.level,
                state.pending_level_ups,
                &state.pending_mutation_offer,
                &state.mutations,
            )
        ),
        format!(
            "{:?}",
            (
                &state.objective,
                state.arena_mechanic_timer,
                state.donut_pulse_warned,
                state.ultra_capacitor,
                state.vampire_kill_counter,
                state.shock_nova_counter,
                &state.score,
                &state.run_stats,
                &state.pending_reflects,
                &state.pending_player_damage,
                state.chain_hops_this_step,
                state.game_over,
            )
        ),
        format!(
            "{:?}",
            (
                &state.focus,
                &state.evolution,
                &state.families,
                state.meta,
                state.rerolls_left,
            )
        ),
        format!(
            "{:?}",
            (
                state.won,
                state.victory_pending,
                state.endless,
                state.win_wave,
                state.win_time,
            )
        ),
        format!("{:?}", state.sector),
        format!("{:?}", (&state.items, &state.shop)),
    ];
    for section in sections {
        hasher.update((section.len() as u64).to_le_bytes());
        hasher.update(section.as_bytes());
    }

    let mut afterburn_ticks: Vec<(u64, u32)> = state
        .afterburn
        .last_tick_by_enemy
        .iter()
        .map(|(&enemy_id, &tick)| (enemy_id, tick.to_bits()))
        .collect();
    afterburn_ticks.sort_unstable_by_key(|&(enemy_id, _)| enemy_id);
    hasher.update(format!("afterburn_ticks={afterburn_ticks:?}").as_bytes());
    hasher.update(
        format!(
            "ship={:?}",
            (
                &state.variant_id,
                state.mastery,
                state.ship_kills,
                state.ship_carry,
                state.revived,
            )
        )
        .as_bytes(),
    );
    format!("{:x}", hasher.finalize())
}

#[derive(Debug, Clone)]
pub struct Recorder {
    pub(crate) daily_date: Option<String>,
    pub(crate) runtime: RuntimeConfig,
    pub(crate) changes: Vec<RunChange>,
    pub seed: u64,
    pub difficulty: String,
    pub map_type: String,
    pub ship: String,
    pub variant: String,
    pub mastery: u8,
    pub mutators: Vec<String>,
    pub view_w: u32,
    pub view_h: u32,
    pub arena_margin: f32,
    pub meta: MetaUpgrades,
    pub enable_obstacles: bool,
    pub enable_destructible_crates: bool,
    pub auto_shoot: bool,
    pub frames: Vec<ReplayFrame>,
    pub rewards: Vec<RewardChoiceRecord>,
    pub checkpoints: Vec<ReplayCheckpoint>,
}

impl Recorder {
    pub fn from_state(state: &SimState, view_w: u32, view_h: u32) -> Self {
        Self {
            daily_date: state.daily_date.clone(),
            runtime: state.runtime.clone(),
            changes: Vec::new(),
            seed: state.seed,
            difficulty: state.difficulty.clone(),
            map_type: state.map_type.clone(),
            ship: state.ship_id.clone(),
            variant: state.variant_id.clone(),
            mastery: state.mastery,
            meta: state.meta,
            mutators: state.mutators.clone(),
            view_w,
            view_h,
            arena_margin: state.arena_margin,
            enable_obstacles: state.runtime.enable_obstacles,
            enable_destructible_crates: state.runtime.enable_destructible_crates,
            auto_shoot: state.auto_shoot,
            frames: Vec::with_capacity(4096),
            rewards: Vec::new(),
            checkpoints: Vec::new(),
        }
    }

    /// Carries on recording a run that was saved and rebuilt.
    pub fn resume(rec: Recording) -> Self {
        Self {
            daily_date: rec.daily_date,
            runtime: rec.runtime,
            changes: rec.changes,
            seed: rec.seed,
            difficulty: rec.difficulty,
            map_type: rec.map_type,
            ship: rec.ship,
            variant: rec.variant,
            mastery: rec.mastery,
            mutators: rec.mutators,
            view_w: rec.view_w,
            view_h: rec.view_h,
            arena_margin: rec.arena_margin,
            meta: rec.meta,
            enable_obstacles: rec.enable_obstacles,
            enable_destructible_crates: rec.enable_destructible_crates,
            auto_shoot: rec.auto_shoot,
            frames: rec.frames,
            rewards: rec.rewards,
            checkpoints: rec.checkpoints,
        }
    }

    pub fn push_frame(&mut self, input: &SimInput) {
        self.frames.push(ReplayFrame::from(input));
    }

    pub fn push_frame_with_state(&mut self, input: &SimInput, state: &SimState) {
        self.push_frame(input);
        if self.frames.len() % REPLAY_CHECKPOINT_INTERVAL == 0 {
            self.store_checkpoint(self.frames.len(), state_hash(state));
        }
    }

    /// Record events between steps, including multiple resizes while paused.
    /// A checkpoint at this boundary must reflect the last applied change.
    pub fn push_change(&mut self, change: RunChangeKind, state: &SimState) {
        let frame = self.frames.len();
        self.changes.push(RunChange { frame, change });
        if self.checkpoints.last().is_some_and(|cp| cp.frame == frame) {
            self.store_checkpoint(frame, state_hash(state));
        }
    }

    pub fn push_reward(&mut self, temp_key: &str, temp_duration: i32, perm_key: &str) {
        self.rewards.push(RewardChoiceRecord {
            frame: self.frames.len(),
            temp_key: temp_key.to_string(),
            temp_duration,
            perm_key: perm_key.to_string(),
        });
    }

    pub fn push_reward_with_state(
        &mut self,
        temp_key: &str,
        temp_duration: i32,
        perm_key: &str,
        state: &SimState,
    ) {
        self.push_reward(temp_key, temp_duration, perm_key);
        let frame = self.frames.len();
        if frame % REPLAY_CHECKPOINT_INTERVAL == 0 {
            self.store_checkpoint(frame, state_hash(state));
        }
    }

    fn store_checkpoint(&mut self, frame: usize, hash: String) {
        if let Some(checkpoint) = self.checkpoints.iter_mut().find(|item| item.frame == frame) {
            checkpoint.hash = hash;
        } else {
            self.checkpoints.push(ReplayCheckpoint { frame, hash });
            self.checkpoints.sort_unstable_by_key(|item| item.frame);
        }
    }

    pub fn finalize(mut self, state: &SimState) -> Recording {
        let final_hash = state_hash(state);
        self.store_checkpoint(self.frames.len(), final_hash.clone());
        Recording {
            daily_date: self.daily_date,
            runtime: self.runtime,
            changes: self.changes,
            version: 4,
            rules_version: SIMULATION_RULES_VERSION,
            seed: self.seed,
            difficulty: self.difficulty,
            map_type: self.map_type,
            ship: self.ship,
            variant: self.variant,
            mastery: self.mastery,
            meta: self.meta,
            mutators: self.mutators,
            view_w: self.view_w,
            view_h: self.view_h,
            arena_margin: self.arena_margin,
            enable_obstacles: self.enable_obstacles,
            enable_destructible_crates: self.enable_destructible_crates,
            auto_shoot: self.auto_shoot,
            frames: self.frames,
            rewards: self.rewards,
            checkpoints: self.checkpoints,
            final_hash,
        }
    }

    pub fn save_to_file(self, state: &SimState, path: &Path) -> Result<Recording, String> {
        let rec = self.finalize(state);
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(parent)
            .map_err(|e| format!("create replay file: {e}"))?;
        {
            let mut writer = BufWriter::new(&mut file);
            serde_json::to_writer_pretty(&mut writer, &rec)
                .map_err(|e| format!("serialize replay: {e}"))?;
            writer.flush().map_err(|e| format!("write replay: {e}"))?;
        }
        file.persist(path)
            .map_err(|e| format!("replace replay: {e}"))?;
        Ok(rec)
    }
}

pub fn load_recording(path: &Path) -> Result<Recording, String> {
    let file = File::open(path).map_err(|e| format!("open replay file: {e}"))?;
    let reader = BufReader::new(file);
    serde_json::from_reader(reader).map_err(|e| format!("parse replay: {e}"))
}

pub struct ReplayVerification {
    pub frames_run: usize,
    pub actual_hash: String,
    pub expected_hash: String,
    pub matches: bool,
    pub final_wave: i32,
    pub final_score: i32,
    pub first_mismatch_frame: Option<usize>,
    pub error: Option<String>,
}

/// The starting setup of a recorded run.
pub(crate) fn run_setup(rec: &Recording) -> RunSetup {
    let mut runtime = rec.runtime.clone();
    // Replay files may come from older builds that included arena obstacles. Keep every Rust
    // replay on the current open-arena rules, regardless of the recorded legacy setting.
    runtime.enable_obstacles = false;
    // Preserve this serialized bit for deterministic state hashes. With obstacles disabled it
    // cannot restore crates or other cover into the arena.
    runtime.enable_destructible_crates = rec.enable_destructible_crates;
    RunSetup {
        seed: rec.seed,
        daily_date: rec.daily_date.clone(),
        difficulty: rec.difficulty.clone(),
        map_type: rec.map_type.clone(),
        ship_id: rec.ship.clone(),
        variant_id: rec.variant.clone(),
        mastery: rec.mastery,
        mutator_ids: rec.mutators.clone(),
        view_w: rec.view_w,
        view_h: rec.view_h,
        arena_margin: rec.arena_margin,
        runtime,
        auto_shoot: rec.auto_shoot,
        meta: rec.meta,
    }
}

/// Repeats something that happened between two steps.
pub(crate) fn apply_change(state: &mut SimState, change: &RunChangeKind, arena_margin: f32) {
    match change {
        RunChangeKind::Resize { width, height } => {
            state.on_view_resized(*width, *height, arena_margin);
        }
        RunChangeKind::AutoShoot(enabled) => state.auto_shoot = *enabled,
        RunChangeKind::MutationPicked(key) => {
            apply_mutation_choice(state, key);
        }
        RunChangeKind::MutationRerolled => {
            reroll_mutation_offer(state);
        }
        RunChangeKind::Runtime(runtime) => state.runtime = (**runtime).clone(),
        RunChangeKind::StopClosed => crate::sim::intermission::close_stop(state),
        RunChangeKind::SectorPicked(i) => {
            crate::sim::sectors::choose_sector(state, usize::from(*i));
        }
        RunChangeKind::EventPicked(i) => {
            crate::sim::sectors::choose_event(state, usize::from(*i));
        }
        RunChangeKind::ShopBuy(slot) => {
            crate::sim::shop::buy(state, *slot as usize);
        }
        RunChangeKind::ShopReroll => {
            crate::sim::shop::reroll(state);
        }
        RunChangeKind::ShopLock(slot) => {
            crate::sim::shop::toggle_lock(state, *slot as usize);
        }
        RunChangeKind::ShopSell(item) => {
            crate::sim::shop::sell(state, *item);
        }
        RunChangeKind::EnterEndless => {
            crate::sim::victory::enter_endless(state);
        }
    }
}

pub(crate) fn apply_reward(state: &mut SimState, rw: &RewardChoiceRecord) {
    if !rw.temp_key.is_empty() {
        apply_boss_temp_reward(state, &rw.temp_key, rw.temp_duration);
    }
    if !rw.perm_key.is_empty() {
        apply_boss_perm_reward(state, &rw.perm_key);
    }
}

/// Deterministically execute a `Recording` at 60 Hz fixed dt and verify `state_hash`.
pub fn replay_and_verify(rec: &Recording) -> ReplayVerification {
    replay_and_verify_prepared(rec, |_| {})
}

/// `replay_and_verify` for a run that did not begin at wave 1: `prepare` edits the fresh state
/// before the first frame. Lets tests replay the late game.
pub fn replay_and_verify_prepared(
    rec: &Recording,
    prepare: impl FnOnce(&mut SimState),
) -> ReplayVerification {
    let invalid = |message: String| ReplayVerification {
        frames_run: 0,
        actual_hash: String::new(),
        expected_hash: rec.final_hash.clone(),
        matches: false,
        final_wave: 0,
        final_score: 0,
        first_mismatch_frame: None,
        error: Some(message),
    };
    if rec.version > 4 {
        return invalid(format!("unsupported replay format version {}", rec.version));
    }
    if rec.version >= 4 && rec.rules_version != SIMULATION_RULES_VERSION {
        return invalid(format!(
            "replay uses simulation rules {}, this build supports {}",
            rec.rules_version, SIMULATION_RULES_VERSION
        ));
    }
    if rec.version >= 4 && rec.final_hash.is_empty() {
        return invalid("replay has no final verification hash".to_string());
    }
    fn valid_order(mut frames: impl Iterator<Item = usize>, end: usize) -> bool {
        let mut previous = 0;
        frames.all(|frame| {
            let valid = frame >= previous && frame <= end;
            previous = frame;
            valid
        })
    }
    let end = rec.frames.len();
    if !valid_order(rec.checkpoints.iter().map(|cp| cp.frame), end)
        || !valid_order(rec.rewards.iter().map(|rw| rw.frame), end)
        || !valid_order(rec.changes.iter().map(|change| change.frame), end)
    {
        return invalid("replay events are not in valid frame order".to_string());
    }

    let mut state = SimState::new(run_setup(rec));
    prepare(&mut state);
    let fixed_dt = 1.0_f32 / 60.0_f32;
    let mut changes = rec.changes.iter().peekable();
    let mut rewards = rec.rewards.iter().peekable();
    let mut checkpoints = rec.checkpoints.iter().peekable();

    // Boundary zero handles edits before the very first step. The final boundary
    // also covers quitting while paused or partway through a reward selection.
    for completed in 0..=rec.frames.len() {
        if completed > 0 {
            let input = SimInput::from(&rec.frames[completed - 1]);
            step(&mut state, &input, fixed_dt);
        }
        while let Some(change) = changes.next_if(|c| c.frame == completed) {
            apply_change(&mut state, &change.change, rec.arena_margin);
        }
        while let Some(rw) = rewards.next_if(|rw| rw.frame == completed) {
            apply_reward(&mut state, rw);
        }
        while let Some(cp) = checkpoints.next_if(|cp| rec.version >= 4 && cp.frame == completed) {
            let actual = state_hash(&state);
            if actual != cp.hash {
                return ReplayVerification {
                    frames_run: completed,
                    actual_hash: actual,
                    expected_hash: cp.hash.clone(),
                    matches: false,
                    final_wave: state.wave,
                    final_score: state.score.score,
                    first_mismatch_frame: Some(completed),
                    error: None,
                };
            }
        }
    }

    let actual_hash = if rec.version >= 4 {
        state_hash(&state)
    } else if rec.version >= 3 {
        state_hash_v3(&state)
    } else {
        state_hash_v2(&state)
    };
    let matches = rec.final_hash.is_empty() || actual_hash == rec.final_hash;
    ReplayVerification {
        frames_run: rec.frames.len(),
        matches,
        actual_hash,
        expected_hash: rec.final_hash.clone(),
        final_wave: state.wave,
        final_score: state.score.score,
        first_mismatch_frame: if matches || rec.version < 4 {
            None
        } else {
            Some(rec.frames.len())
        },
        error: None,
    }
}
