//! Boss break gauge. Sustained damage fills it; a full gauge breaks the boss, which cancels its
//! attack, leaves it helpless for a moment and makes it take bonus damage.

use crate::sim::enemy::Enemy;

pub const BREAK_SECONDS: f32 = 2.6;
pub const BREAK_DAMAGE_MULT: f32 = 1.35;
/// Share of the boss's max health that fills the first gauge.
pub const BREAK_THRESHOLD_FRAC: f32 = 0.20;
/// Each break makes the next gauge this much larger.
pub const BREAK_GROWTH: f32 = 1.30;
/// Seconds without damage before the gauge drains.
pub const BREAK_DECAY_DELAY: f32 = 2.5;
pub const BREAK_DECAY_PER_SECOND: f32 = 0.08;
/// Ultras already hit for a share of max health, so they add less to the gauge.
pub const BREAK_ULTRA_WEIGHT: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreakGauge {
    /// 0..1 fill, for the HUD.
    pub fill: f32,
    pub breaks: u32,
    pub idle: f32,
    pub broken_until: f32,
}

impl Default for BreakGauge {
    fn default() -> Self {
        Self {
            fill: 0.0,
            breaks: 0,
            idle: 0.0,
            broken_until: -1.0,
        }
    }
}

impl BreakGauge {
    pub fn is_broken(&self, now: f32) -> bool {
        now < self.broken_until
    }

    /// Remaining broken time as 0..1.
    pub fn broken_strength(&self, now: f32) -> f32 {
        ((self.broken_until - now) / BREAK_SECONDS).clamp(0.0, 1.0)
    }
}

/// Adds health damage to the gauge. Returns true on the hit that breaks the boss.
pub fn add_break_damage(boss: &mut Enemy, health_damage: i32, from_ultra: bool, now: f32) -> bool {
    if !boss.is_boss() || health_damage <= 0 || boss.hp <= 0 {
        return false;
    }
    let gauge = &mut boss.ai.break_gauge;
    if gauge.is_broken(now) {
        return false;
    }
    gauge.idle = 0.0;
    let max_hp = boss.ai.boss_max_hp.max(boss.max_hp).max(1) as f32;
    let threshold = max_hp * BREAK_THRESHOLD_FRAC * BREAK_GROWTH.powi(gauge.breaks.min(6) as i32);
    let weight = if from_ultra { BREAK_ULTRA_WEIGHT } else { 1.0 };
    gauge.fill += health_damage as f32 * weight / threshold;
    if gauge.fill < 1.0 {
        return false;
    }
    gauge.fill = 0.0;
    gauge.breaks += 1;
    gauge.broken_until = now + BREAK_SECONDS;
    true
}

pub fn tick_break_gauge(boss: &mut Enemy, dt: f32) {
    crate::sim::power::cool_boss(boss, dt);
    let gauge = &mut boss.ai.break_gauge;
    gauge.idle += dt;
    if gauge.idle > BREAK_DECAY_DELAY {
        gauge.fill = (gauge.fill - BREAK_DECAY_PER_SECOND * dt).max(0.0);
    }
}
