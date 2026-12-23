//! Procedural effect materials for `SdfBatch`, shaded per pixel by `vfx.wgsl`.
//!
//! Positions and sizes are in screen pixels. `color` comes from `linear_rgba`; its alpha is the
//! overall opacity. `progress` runs from 0 (birth) to 1 (gone). `seed` is any number in 0..1 that
//! stays fixed for one effect, so neighbours do not look identical. Pass a frozen `time` for
//! reduced motion.
//!
//! Use the alpha batch for anything with body (fire, smoke, pools, comets, warnings, scorch) and
//! the additive batch for pure light (lightning, blast rings, stars, sigils, pillars, bubbles).

use crate::render::sdf::{SdfBatch, SdfInstance};
use crate::sim::config::{ISO_SCALE_X, ISO_SCALE_Y};

const GROUND_ASPECT: f32 = ISO_SCALE_Y / ISO_SCALE_X;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CometStyle {
    /// Player bolt: soft hot head.
    Friendly = 0,
    /// Enemy shot: white core, tinted shell and a dark rim.
    Hostile = 1,
    /// Churning plasma ball.
    Plasma = 2,
    /// Thin spark streak without a head.
    Spark = 3,
}

impl SdfBatch {
    fn vfx(&mut self, kind: u32, p0: [f32; 2], p1: [f32; 2], params: [f32; 4], color: [f32; 4]) {
        if color[3] > 0.002 {
            self.instances.push(SdfInstance {
                p0,
                p1,
                params,
                color,
                kind,
                _pad: [0; 3],
            });
        }
    }

    /// Boiling explosion cloud: white-hot, then tinted flame, then smoke that is eaten away.
    pub fn fireball(&mut self, at: [f32; 2], radius: f32, progress: f32, seed: f32, color: [f32; 4]) {
        let p = progress.clamp(0.0, 1.0);
        self.vfx(10, at, [radius; 2], [p, seed, 0.0, 0.0], color);
    }

    /// Lit smoke puff. Use dark, desaturated colours.
    pub fn smoke(&mut self, at: [f32; 2], radius: f32, progress: f32, seed: f32, color: [f32; 4]) {
        let p = progress.clamp(0.0, 1.0);
        self.vfx(11, at, [radius; 2], [p, seed, 0.0, 0.0], color);
    }

    /// Forked, flickering arc between two points.
    #[allow(clippy::too_many_arguments)]
    pub fn lightning(&mut self, a: [f32; 2], b: [f32; 2], width: f32, progress: f32, time: f32, seed: f32, color: [f32; 4]) {
        self.vfx(12, a, b, [progress.clamp(0.0, 1.0), time, seed, width], color);
    }

    /// Flowing energy beam. `strength` 0..1 fades it.
    #[allow(clippy::too_many_arguments)]
    pub fn energy_beam(&mut self, a: [f32; 2], b: [f32; 2], half_width: f32, strength: f32, time: f32, seed: f32, color: [f32; 4]) {
        self.vfx(13, a, b, [strength.clamp(0.0, 1.0), time, seed, half_width], color);
    }

    /// Projectile with a wispy tail. `tail` is the point where the tail ends.
    #[allow(clippy::too_many_arguments)]
    pub fn comet(&mut self, head: [f32; 2], tail: [f32; 2], radius: f32, style: CometStyle, time: f32, seed: f32, color: [f32; 4]) {
        self.vfx(14, head, tail, [time, seed, radius.max(0.5), style as u32 as f32], color);
    }

    /// Molten rock on the ground. `rx` is the horizontal radius; `growth` 0..1 spreads it.
    pub fn molten_pool(&mut self, at: [f32; 2], rx: f32, growth: f32, time: f32, seed: f32, color: [f32; 4]) {
        self.vfx(15, at, [rx, rx * GROUND_ASPECT], [time, seed, 0.0, growth], color);
    }

    /// Bubbling acid on the ground.
    pub fn acid_pool(&mut self, at: [f32; 2], rx: f32, growth: f32, time: f32, seed: f32, color: [f32; 4]) {
        self.vfx(15, at, [rx, rx * GROUND_ASPECT], [time, seed, 1.0, growth], color);
    }

    /// Flame rising from `base`.
    #[allow(clippy::too_many_arguments)]
    pub fn flame(&mut self, base: [f32; 2], half_width: f32, height: f32, strength: f32, time: f32, seed: f32, color: [f32; 4]) {
        self.vfx(16, base, [half_width, height], [time, seed, strength.clamp(0.0, 1.0), 0.0], color);
    }

    /// Ground shockwave light. Grow `rx` yourself; `thickness` 0.02 (thin) to 0.12 (heavy).
    #[allow(clippy::too_many_arguments)]
    pub fn blast_ring(&mut self, at: [f32; 2], rx: f32, progress: f32, thickness: f32, seed: f32, color: [f32; 4]) {
        // The front sits at 90% of the quad so its glow has room.
        let r = rx / 0.9;
        self.vfx(17, at, [r, r * GROUND_ASPECT], [progress.clamp(0.0, 1.0), 0.0, seed, thickness], color);
    }

    /// Turning magic circle on the ground; `fill` 0..1 lights up that share of the outer band.
    pub fn sigil(&mut self, at: [f32; 2], rx: f32, fill: f32, full: bool, time: f32, color: [f32; 4]) {
        let style = if full { 0.0 } else { 1.0 };
        self.vfx(18, at, [rx, rx * GROUND_ASPECT], [time, fill.clamp(0.0, 1.0), style, rx], color);
    }

    /// Danger area that fills from the centre; `flash` 0..1 is the final blink.
    pub fn danger_zone(&mut self, at: [f32; 2], rx: f32, progress: f32, flash: f32, time: f32, color: [f32; 4]) {
        self.vfx(19, at, [rx, rx * GROUND_ASPECT], [progress, time, flash.clamp(0.0, 1.0), rx], color);
    }

    /// Energy shield sphere. `hit` 1 -> 0 plays a ripple from `hit_angle` (screen radians).
    #[allow(clippy::too_many_arguments)]
    pub fn bubble(&mut self, at: [f32; 2], radius: f32, charge: f32, hit: f32, hit_angle: f32, time: f32, color: [f32; 4]) {
        self.vfx(20, at, [radius / 0.93; 2], [time, hit.clamp(0.0, 1.0), hit_angle, charge], color);
    }

    /// Swirling energy on the ground.
    pub fn vortex(&mut self, at: [f32; 2], rx: f32, spin: f32, time: f32, color: [f32; 4]) {
        self.vfx(21, at, [rx, rx * GROUND_ASPECT], [time, spin, 0.0, 0.0], color);
    }

    /// Black hole with an accretion disc.
    pub fn black_hole(&mut self, at: [f32; 2], rx: f32, spin: f32, time: f32, color: [f32; 4]) {
        self.vfx(21, at, [rx, rx * GROUND_ASPECT], [time, spin, 1.0, 0.0], color);
    }

    /// Sharp star flash. `streak` 0..1 lengthens the main ray.
    pub fn star_flash(&mut self, at: [f32; 2], radius: f32, progress: f32, rotation: f32, streak: f32, color: [f32; 4]) {
        let p = progress.clamp(0.0, 1.0);
        self.vfx(22, at, [radius; 2], [p, rotation, streak.clamp(0.0, 1.0), 0.0], color);
    }

    /// Shaft of light with rising motes, standing on `base`.
    pub fn light_pillar(&mut self, base: [f32; 2], half_width: f32, height: f32, time: f32, seed: f32, color: [f32; 4]) {
        self.vfx(23, base, [half_width, height], [time, seed, 0.0, 0.0], color);
    }

    /// Burn mark with cooling ember veins.
    pub fn scorch(&mut self, at: [f32; 2], rx: f32, progress: f32, glow: f32, seed: f32, color: [f32; 4]) {
        self.vfx(24, at, [rx, rx * GROUND_ASPECT], [progress.clamp(0.0, 1.0), seed, glow, 0.0], color);
    }
}
