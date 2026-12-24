//! A run saved in the middle. The game is deterministic, so the file holds the recording so far
//! and continuing replays it; `SimState` is never written out.
//!
//! Layout (all integers little endian):
//! `PLSV` · format · header length · header (rules, crate version, summary) · header SHA-256
//! · body (recording, final state hash) · SHA-256 of everything before it.
//! The header has its own checksum so a damaged or outdated file can still pay out its Stardust.
//! Keep the header layout when the format number changes.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::save::progress::{load_progress, save_progress};
use crate::sim::config::RuntimeConfig;
use crate::sim::meta::{stardust_for_run, MetaUpgrades};
use crate::sim::replay::{
    apply_change, apply_reward, run_setup, state_hash, Recorder, Recording, ReplayFrame,
    RewardChoiceRecord, RunChange, RunChangeKind, SIMULATION_RULES_VERSION,
};
use crate::sim::state::{SimInput, SimState};
use crate::sim::step::step;

pub const FILE_NAME: &str = "saved_run.bin";
const MAGIC: &[u8; 4] = b"PLSV";
const FORMAT: u32 = 1;
const SUM: usize = 32;
const FRAME_BYTES: usize = 17;

/// What the menu shows and what a run that cannot be continued pays out from.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub wave: i32,
    pub level: i32,
    /// Archetype id.
    pub ship: String,
    pub difficulty: String,
    pub map: String,
    pub score: i32,
    pub time: f32,
    pub kills: i32,
    pub bosses: i32,
    pub daily: Option<String>,
}

impl Summary {
    pub fn of(state: &SimState) -> Self {
        Self {
            wave: state.wave,
            level: state.level,
            ship: state.ship_id.clone(),
            difficulty: state.difficulty.clone(),
            map: state.map_type.clone(),
            score: state.score.score,
            time: state.time,
            kills: state.run_stats.kills,
            bosses: state.run_stats.boss_kills,
            daily: state.daily_date.clone(),
        }
    }

    pub fn stardust(&self) -> i32 {
        stardust_for_run(self.wave, self.kills, self.bosses)
    }
}

#[derive(Debug, Clone)]
pub struct Saved {
    pub summary: Summary,
    pub crate_version: String,
    pub recording: Recording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Damaged,
    OtherVersion,
    /// A Daily Challenge from an earlier UTC date.
    DailyOver,
}

#[derive(Debug, Clone)]
pub struct Unusable {
    pub reason: Reason,
    pub summary: Option<Summary>,
}

// --- encoding ---------------------------------------------------------------

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }
    fn str(&mut self, v: &str) {
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v.as_bytes());
    }
    fn opt_str(&mut self, v: Option<&str>) {
        self.u8(u8::from(v.is_some()));
        if let Some(v) = v {
            self.str(v);
        }
    }
    fn checksum(&mut self, from: usize) {
        let sum = Sha256::digest(&self.0[from..]);
        self.0.extend_from_slice(&sum);
    }
    fn runtime(&mut self, v: &RuntimeConfig) {
        self.str(&serde_json::to_string(v).unwrap_or_default());
    }

    /// The one place a change between steps is written. Add new kinds here and in
    /// `Reader::change`, with the next free tag.
    fn change(&mut self, change: &RunChangeKind) {
        match change {
            RunChangeKind::Resize { width, height } => {
                self.u8(0);
                self.u32(*width);
                self.u32(*height);
            }
            RunChangeKind::AutoShoot(on) => {
                self.u8(1);
                self.u8(u8::from(*on));
            }
            RunChangeKind::MutationPicked(key) => {
                self.u8(2);
                self.str(key);
            }
            RunChangeKind::MutationRerolled => self.u8(3),
            RunChangeKind::Runtime(runtime) => {
                self.u8(4);
                self.runtime(runtime);
            }
            RunChangeKind::EnterEndless => self.u8(5),
            RunChangeKind::StopClosed => self.u8(6),
            RunChangeKind::SectorPicked(i) => {
                self.u8(7);
                self.u8(*i);
            }
            RunChangeKind::EventPicked(i) => {
                self.u8(8);
                self.u8(*i);
            }
            RunChangeKind::ShopBuy(slot) => {
                self.u8(20);
                self.u8(*slot);
            }
            RunChangeKind::ShopReroll => self.u8(21),
            RunChangeKind::ShopLock(slot) => {
                self.u8(22);
                self.u8(*slot);
            }
            RunChangeKind::ShopSell(item) => {
                self.u8(23);
                self.u8(*item);
            }
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.0.len() {
            return None;
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(self.u32()? as i32)
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }
    fn str(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
    fn opt_str(&mut self) -> Option<Option<String>> {
        Some(match self.u8()? {
            0 => None,
            _ => Some(self.str()?),
        })
    }
    fn runtime(&mut self) -> Option<RuntimeConfig> {
        serde_json::from_str(&self.str()?).ok()
    }
    fn change(&mut self) -> Option<RunChangeKind> {
        Some(match self.u8()? {
            0 => RunChangeKind::Resize {
                width: self.u32()?,
                height: self.u32()?,
            },
            1 => RunChangeKind::AutoShoot(self.u8()? != 0),
            2 => RunChangeKind::MutationPicked(self.str()?),
            3 => RunChangeKind::MutationRerolled,
            4 => RunChangeKind::Runtime(Box::new(self.runtime()?)),
            5 => RunChangeKind::EnterEndless,
            6 => RunChangeKind::StopClosed,
            7 => RunChangeKind::SectorPicked(self.u8()?),
            8 => RunChangeKind::EventPicked(self.u8()?),
            20 => RunChangeKind::ShopBuy(self.u8()?),
            21 => RunChangeKind::ShopReroll,
            22 => RunChangeKind::ShopLock(self.u8()?),
            23 => RunChangeKind::ShopSell(self.u8()?),
            _ => return None,
        })
    }
}

fn frame_bytes(f: &ReplayFrame) -> [u8; FRAME_BYTES] {
    let mut out = [0; FRAME_BYTES];
    for (i, v) in [f.dx, f.dy, f.aim_x, f.aim_y].into_iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_bits().to_le_bytes());
    }
    out[16] = u8::from(f.fire)
        | u8::from(f.boost) << 1
        | u8::from(f.dash) << 2
        | u8::from(f.ultra) << 3
        | u8::from(f.ultra_held) << 4;
    out
}

fn frame_from(b: &[u8]) -> ReplayFrame {
    let float = |i: usize| f32::from_bits(u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]));
    let flag = |bit: u8| b[16] & (1 << bit) != 0;
    ReplayFrame {
        dx: float(0),
        dy: float(4),
        aim_x: float(8),
        aim_y: float(12),
        fire: flag(0),
        boost: flag(1),
        dash: flag(2),
        ultra: flag(3),
        ultra_held: flag(4),
    }
}

/// The whole file for the run recorded by `rec`, whose current state is `state`.
pub fn encode(rec: &Recorder, state: &SimState) -> Vec<u8> {
    let mut w = Writer(Vec::with_capacity(rec.frames.len() * FRAME_BYTES + 4096));
    w.0.extend_from_slice(MAGIC);
    w.u32(FORMAT);
    let mut head = Writer(Vec::new());
    head.u32(SIMULATION_RULES_VERSION);
    head.str(env!("CARGO_PKG_VERSION"));
    let s = Summary::of(state);
    head.i32(s.wave);
    head.i32(s.level);
    head.str(&s.ship);
    head.str(&s.difficulty);
    head.str(&s.map);
    head.i32(s.score);
    head.f32(s.time);
    head.i32(s.kills);
    head.i32(s.bosses);
    head.opt_str(s.daily.as_deref());
    w.u32(head.0.len() as u32);
    w.0.extend_from_slice(&head.0);
    w.checksum(0);

    w.u64(rec.seed);
    w.opt_str(rec.daily_date.as_deref());
    w.runtime(&rec.runtime);
    for text in [&rec.difficulty, &rec.map_type, &rec.ship, &rec.variant] {
        w.str(text);
    }
    w.u8(rec.mastery);
    w.u32(rec.meta.0.len() as u32);
    w.0.extend_from_slice(&rec.meta.0);
    w.u32(rec.mutators.len() as u32);
    rec.mutators.iter().for_each(|m| w.str(m));
    w.u32(rec.view_w);
    w.u32(rec.view_h);
    w.f32(rec.arena_margin);
    w.u8(u8::from(rec.enable_obstacles));
    w.u8(u8::from(rec.enable_destructible_crates));
    w.u8(u8::from(rec.auto_shoot));
    w.u32(rec.frames.len() as u32);
    for f in &rec.frames {
        w.0.extend_from_slice(&frame_bytes(f));
    }
    w.u32(rec.changes.len() as u32);
    for c in &rec.changes {
        w.u32(c.frame as u32);
        w.change(&c.change);
    }
    w.u32(rec.rewards.len() as u32);
    for r in &rec.rewards {
        w.u32(r.frame as u32);
        w.str(&r.temp_key);
        w.i32(r.temp_duration);
        w.str(&r.perm_key);
    }
    w.str(&state_hash(state));
    w.checksum(0);
    w.0
}

/// Format, header bytes and where the body starts, when the header checksum holds.
fn split_header(bytes: &[u8]) -> Option<(u32, &[u8], usize)> {
    let mut r = Reader(bytes);
    if r.take(4)? != MAGIC {
        return None;
    }
    let format = r.u32()?;
    let len = r.u32()? as usize;
    let head = r.take(len)?;
    let end = 12 + len;
    (r.take(SUM)? == Sha256::digest(&bytes[..end]).as_slice()).then_some((format, head, end + SUM))
}

fn whole_file_ok(bytes: &[u8]) -> bool {
    bytes.len() > SUM && {
        let (data, sum) = bytes.split_at(bytes.len() - SUM);
        sum == Sha256::digest(data).as_slice()
    }
}

fn read_header(r: &mut Reader) -> Option<(u32, String, Summary)> {
    Some((
        r.u32()?,
        r.str()?,
        Summary {
            wave: r.i32()?,
            level: r.i32()?,
            ship: r.str()?,
            difficulty: r.str()?,
            map: r.str()?,
            score: r.i32()?,
            time: r.f32()?,
            kills: r.i32()?,
            bosses: r.i32()?,
            daily: r.opt_str()?,
        },
    ))
}

fn read_recording(r: &mut Reader) -> Option<Recording> {
    let seed = r.u64()?;
    let daily_date = r.opt_str()?;
    let runtime = r.runtime()?;
    let (difficulty, map_type, ship, variant) = (r.str()?, r.str()?, r.str()?, r.str()?);
    let mastery = r.u8()?;
    let mut meta = MetaUpgrades::default();
    let n = r.u32()? as usize;
    for (i, level) in r.take(n)?.iter().enumerate() {
        *meta.0.get_mut(i)? = *level;
    }
    // Counts come from the file: never reserve from them before the bytes are there.
    let mutators = (0..r.u32()?).map(|_| r.str()).collect::<Option<Vec<_>>>()?;
    let (view_w, view_h, arena_margin) = (r.u32()?, r.u32()?, r.f32()?);
    let enable_obstacles = r.u8()? != 0;
    let enable_destructible_crates = r.u8()? != 0;
    let auto_shoot = r.u8()? != 0;
    let count = r.u32()? as usize;
    let frames = r
        .take(count.checked_mul(FRAME_BYTES)?)?
        .chunks_exact(FRAME_BYTES)
        .map(frame_from)
        .collect();
    let changes = (0..r.u32()?)
        .map(|_| {
            Some(RunChange {
                frame: r.u32()? as usize,
                change: r.change()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let rewards = (0..r.u32()?)
        .map(|_| {
            Some(RewardChoiceRecord {
                frame: r.u32()? as usize,
                temp_key: r.str()?,
                temp_duration: r.i32()?,
                perm_key: r.str()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Recording {
        version: 4,
        rules_version: SIMULATION_RULES_VERSION,
        daily_date,
        runtime,
        changes,
        seed,
        difficulty,
        map_type,
        ship,
        variant,
        mastery,
        meta,
        mutators,
        view_w,
        view_h,
        arena_margin,
        enable_obstacles,
        enable_destructible_crates,
        auto_shoot,
        frames,
        rewards,
        checkpoints: Vec::new(),
        final_hash: r.str()?,
    })
}

pub fn decode(bytes: &[u8]) -> Result<Saved, Unusable> {
    let damaged = |summary| Unusable {
        reason: Reason::Damaged,
        summary,
    };
    let Some((format, head, body)) = split_header(bytes) else {
        return Err(damaged(None));
    };
    let Some((rules, crate_version, summary)) = read_header(&mut Reader(head)) else {
        return Err(damaged(None));
    };
    if format != FORMAT || rules != SIMULATION_RULES_VERSION {
        return Err(Unusable {
            reason: Reason::OtherVersion,
            summary: Some(summary),
        });
    }
    if !whole_file_ok(bytes) || body > bytes.len() - SUM {
        return Err(damaged(Some(summary)));
    }
    match read_recording(&mut Reader(&bytes[body..bytes.len() - SUM])) {
        Some(recording) => Ok(Saved {
            summary,
            crate_version,
            recording,
        }),
        None => Err(damaged(Some(summary))),
    }
}

// --- files ------------------------------------------------------------------

pub fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("bak")
}

/// Atomically replaces the saved run. The previous file becomes the backup if it is intact.
pub fn write(path: &Path, rec: &Recorder, state: &SimState) -> bool {
    write_bytes(path, &encode(rec, state))
}

fn write_bytes(path: &Path, bytes: &[u8]) -> bool {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    let Ok(mut file) = tempfile::NamedTempFile::new_in(parent) else {
        return false;
    };
    if file.write_all(bytes).is_err() || file.as_file().sync_all().is_err() {
        return false;
    }
    if fs::read(path).is_ok_and(|old| whole_file_ok(&old)) {
        // A failed rename only costs the backup; the new save still goes in.
        let _ = fs::rename(path, backup_path(path));
    }
    file.persist(path).is_ok()
}

/// Deletes the saved run and its backup. True when neither is left.
pub fn remove(path: &Path) -> bool {
    for file in [backup_path(path), path.to_path_buf()] {
        let _ = fs::remove_file(file);
    }
    !path.exists() && !backup_path(path).exists()
}

#[derive(Debug, Clone)]
pub enum Found {
    Nothing,
    /// `from_backup`: the newest file was damaged or missing.
    Ready {
        saved: Box<Saved>,
        from_backup: bool,
    },
    /// There is a saved run, but it cannot be continued.
    Dead(Unusable),
}

fn read(path: &Path) -> Option<Result<Saved, Unusable>> {
    path.exists().then(|| match fs::read(path) {
        Ok(bytes) => decode(&bytes),
        Err(_) => Err(Unusable {
            reason: Reason::Damaged,
            summary: None,
        }),
    })
}

/// Looks for a run to continue on UTC date `today`.
pub fn find(path: &Path, today: &str) -> Found {
    let ready = |saved: Saved, from_backup| {
        if saved.summary.daily.as_deref().is_some_and(|d| d != today) {
            Found::Dead(Unusable {
                reason: Reason::DailyOver,
                summary: Some(saved.summary),
            })
        } else {
            Found::Ready {
                saved: Box::new(saved),
                from_backup,
            }
        }
    };
    let newest = read(path);
    match newest {
        Some(Ok(saved)) => ready(saved, false),
        Some(Err(bad)) if bad.reason == Reason::OtherVersion => Found::Dead(bad),
        newest => match (newest, read(&backup_path(path))) {
            (_, Some(Ok(saved))) => ready(saved, true),
            (Some(Err(a)), Some(Err(b))) => Found::Dead(Unusable {
                reason: a.reason,
                summary: a.summary.or(b.summary),
            }),
            (Some(Err(bad)), None) | (None, Some(Err(bad))) => Found::Dead(bad),
            _ => Found::Nothing,
        },
    }
}

/// Ends a saved run without continuing it: removes it and pays its Stardust, once. The files go
/// first, so a payment can never repeat. Returns the Stardust paid.
pub fn pay_out(path: &Path, progress_path: &Path, summary: Option<&Summary>) -> i32 {
    if !remove(path) {
        return 0;
    }
    pay(progress_path, summary)
}

/// Adds a dead run's Stardust to the progress file. Only call once its files are gone.
pub fn pay(progress_path: &Path, summary: Option<&Summary>) -> i32 {
    let amount = summary.map_or(0, Summary::stardust);
    if amount <= 0 || (progress_path.exists() && fs::File::open(progress_path).is_err()) {
        return 0;
    }
    let mut progress = load_progress(progress_path);
    progress.stardust = progress.stardust.saturating_add(amount);
    if save_progress(progress_path, &progress) {
        amount
    } else {
        0
    }
}

// --- rebuilding ---------------------------------------------------------------

/// Rebuilds a saved run a slice at a time, so the window stays responsive.
pub struct Restore {
    rec: Recording,
    state: SimState,
    frame: usize,
    change: usize,
    reward: usize,
    /// Test hook run before every step, for bots that keep their ship alive.
    pub before_step: Option<fn(&mut SimState)>,
}

impl Restore {
    pub fn new(recording: Recording) -> Self {
        let state = SimState::new(run_setup(&recording));
        Self {
            rec: recording,
            state,
            frame: 0,
            change: 0,
            reward: 0,
            before_step: None,
        }
    }

    pub fn progress(&self) -> f32 {
        self.frame as f32 / self.rec.frames.len().max(1) as f32
    }

    /// Runs for about `budget`. True once every frame has been replayed.
    pub fn advance(&mut self, budget: Duration) -> bool {
        let started = Instant::now();
        loop {
            // Events between steps, in the order `replay_and_verify` applies them.
            while let Some(c) = self.rec.changes.get(self.change) {
                if c.frame != self.frame {
                    break;
                }
                apply_change(&mut self.state, &c.change, self.rec.arena_margin);
                self.change += 1;
            }
            while let Some(r) = self.rec.rewards.get(self.reward) {
                if r.frame != self.frame {
                    break;
                }
                apply_reward(&mut self.state, r);
                self.reward += 1;
            }
            let Some(frame) = self.rec.frames.get(self.frame) else {
                return true;
            };
            let input = SimInput::from(frame);
            if let Some(hook) = self.before_step {
                hook(&mut self.state);
            }
            step(&mut self.state, &input, 1.0 / 60.0);
            self.frame += 1;
            if self.frame % 64 == 0 && started.elapsed() >= budget {
                return false;
            }
        }
    }

    /// The rebuilt run and its recorder, or `None` if it does not match what was saved.
    pub fn finish(self) -> Option<(SimState, Recorder)> {
        (self.frame == self.rec.frames.len() && state_hash(&self.state) == self.rec.final_hash)
            .then(|| (self.state, Recorder::resume(self.rec)))
    }
}
