//! Frame limit: which present mode to use and when the next frame is due.

use std::time::{Duration, Instant};

/// The last stretch before a frame is due is spun, because OS timers wake late.
pub const SPIN: Duration = Duration::from_micros(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameLimit {
    #[default]
    VSync,
    Fps60,
    Fps120,
    Fps144,
    Fps240,
    Unlimited,
}

pub const FRAME_LIMITS: [(FrameLimit, &str, &str); 6] = [
    (FrameLimit::VSync, "vsync", "VSync"),
    (FrameLimit::Fps60, "60", "60"),
    (FrameLimit::Fps120, "120", "120"),
    (FrameLimit::Fps144, "144", "144"),
    (FrameLimit::Fps240, "240", "240"),
    (FrameLimit::Unlimited, "unlimited", "Unlimited"),
];

impl FrameLimit {
    pub fn from_setting(value: &str) -> Self {
        FRAME_LIMITS
            .iter()
            .find(|l| l.1.eq_ignore_ascii_case(value.trim()))
            .map_or(Self::VSync, |l| l.0)
    }

    pub fn as_str(self) -> &'static str {
        FRAME_LIMITS[self as usize].1
    }

    /// Time between frames for the numbered limits.
    pub fn period(self) -> Option<Duration> {
        let fps = match self {
            FrameLimit::VSync | FrameLimit::Unlimited => return None,
            FrameLimit::Fps60 => 60,
            FrameLimit::Fps120 => 120,
            FrameLimit::Fps144 => 144,
            FrameLimit::Fps240 => 240,
        };
        Some(Duration::from_nanos(1_000_000_000 / fps))
    }

    /// VSync waits for the display; the rest present without waiting where offered.
    pub fn present_mode(self, offered: &[wgpu::PresentMode]) -> wgpu::PresentMode {
        use wgpu::PresentMode::{Fifo, Immediate, Mailbox};
        if self == FrameLimit::VSync {
            return Fifo;
        }
        [Mailbox, Immediate]
            .into_iter()
            .find(|m| offered.contains(m))
            .unwrap_or(Fifo)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Sleep until then, handling input as it arrives.
    Wait(Instant),
    /// Spin until then (at most `SPIN`), then draw.
    Draw(Instant),
}

#[derive(Debug, Default)]
pub struct FramePacer {
    due: Option<Instant>,
}

impl FramePacer {
    pub fn poll(&mut self, now: Instant, period: Duration) -> Pace {
        let due = self.due.unwrap_or(now).min(now + period);
        if now + SPIN < due {
            return Pace::Wait(due - SPIN);
        }
        // Keep the beat, but never try to catch up on frames that were missed.
        let next = due + period;
        self.due = Some(if next < now { now + period } else { next });
        Pace::Draw(due)
    }

    /// When to wake for the frame after a drawn one.
    pub fn wake(&self) -> Option<Instant> {
        self.due.map(|d| d - SPIN)
    }
}
