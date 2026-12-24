//! The record of won runs, kept under the "wins" key of `progress.json`. Old files have no such
//! key and read as all zero.
//!
//! A win is banked the moment the final boss falls (`record_win`), so it survives a later death,
//! a quit or a closed game. The run itself still settles once through `progress::end_run`.

use serde_json::{Map, Value};
use std::path::Path;

use crate::save::atomic::value_to_i64;
use crate::save::progress::{
    evaluate_achievements, is_readable_or_absent, load_progress,
    save_progress, ProgressData,
};
use crate::sim::achievements::{get_achievement, AchCondition, RunStats};
use crate::sim::victory::win_stardust;

const KEY: &str = "wins";
/// The run that was banked last, so continuing a saved, already won run never pays twice.
const LAST_KEY: &str = "last_banked_win";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WinRecord {
    pub easy: i32,
    pub normal: i32,
    pub hard: i32,
    /// Seconds of the fastest win; 0 before the first one.
    pub fastest_s: i32,
    /// Furthest wave reached in endless; 0 if never played.
    pub best_endless_wave: i32,
}

impl WinRecord {
    pub fn of(data: &ProgressData) -> Self {
        let Some(Value::Object(map)) = data.extra.get(KEY) else {
            return Self::default();
        };
        let get = |key: &str| {
            map.get(key)
                .and_then(value_to_i64)
                .map_or(0, |v| v.clamp(0, i32::MAX as i64) as i32)
        };
        Self {
            easy: get("easy"),
            normal: get("normal"),
            hard: get("hard"),
            fastest_s: get("fastest_s"),
            best_endless_wave: get("best_endless_wave"),
        }
    }

    fn store(self, data: &mut ProgressData) {
        let map: Map<String, Value> = [
            ("easy", self.easy),
            ("normal", self.normal),
            ("hard", self.hard),
            ("fastest_s", self.fastest_s),
            ("best_endless_wave", self.best_endless_wave),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), Value::from(v)))
        .collect();
        data.extra.insert(KEY.to_string(), Value::Object(map));
    }

    pub fn total(self) -> i32 {
        self.easy.saturating_add(self.normal).saturating_add(self.hard)
    }

    /// One line for the menu and Hangar; `None` before the first win.
    pub fn line(self) -> Option<String> {
        if self.total() == 0 {
            return None;
        }
        let mut out = format!(
            "Wins: Easy {}  ·  Normal {}  ·  Hard {}  ·  Fastest {}",
            self.easy,
            self.normal,
            self.hard,
            clock(self.fastest_s)
        );
        if self.best_endless_wave > 0 {
            out.push_str(&format!("  ·  Endless wave {}", self.best_endless_wave));
        }
        Some(out)
    }
}

pub fn clock(seconds: i32) -> String {
    format!("{}:{:02}", seconds.max(0) / 60, seconds.max(0) % 60)
}

/// Remembers the furthest endless wave of a settled run.
pub fn note_endless(data: &mut ProgressData, run: &RunStats) {
    if run.depth <= 0 {
        return;
    }
    let mut record = WinRecord::of(data);
    record.best_endless_wave = record.best_endless_wave.max(run.wave);
    record.store(data);
}

pub struct BankedWin {
    pub progress: ProgressData,
    pub new_achievements: Vec<&'static str>,
}

/// Saves a win: the count, the fastest time, the Stardust bonus and the win achievements.
/// Banking the same run again changes nothing. Returns `None` when nothing could be written.
pub fn record_win(run: &RunStats, seed: u64, difficulty: &str, path: &Path) -> Option<BankedWin> {
    if !run.won || !is_readable_or_absent(path) {
        return None;
    }
    let mut data = load_progress(path);
    let id = Value::from(format!("{seed:x}-{:x}", run.win_time_s.to_bits()));
    if data.extra.get(LAST_KEY) == Some(&id) {
        return Some(BankedWin {
            progress: data,
            new_achievements: Vec::new(),
        });
    }
    data.extra.insert(LAST_KEY.to_string(), id);
    let mut record = WinRecord::of(&data);
    let count = match difficulty {
        "easy" => &mut record.easy,
        "hard" => &mut record.hard,
        _ => &mut record.normal,
    };
    *count = count.saturating_add(1);
    let seconds = (run.win_time_s as i32).max(1);
    if record.fastest_s == 0 || seconds < record.fastest_s {
        record.fastest_s = seconds;
    }
    record.store(&mut data);
    data.stardust = data.stardust.saturating_add(win_stardust(difficulty));

    // Only the win achievements: the rest wait for the run to end.
    let before = data.achievements.clone();
    evaluate_achievements(run, &mut data);
    let is_win = |id: &str| {
        get_achievement(id).is_some_and(|a| {
            matches!(a.cond, AchCondition::RunAtLeast("won" | "won_hard", _))
        })
    };
    data.achievements
        .retain(|id| before.contains(id) || is_win(id));
    let new_achievements = data.achievements[before.len()..]
        .iter()
        .filter_map(|id| get_achievement(id).map(|a| a.id))
        .collect();
    save_progress(path, &data).then_some(BankedWin {
        progress: data,
        new_achievements,
    })
}
