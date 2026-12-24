use std::collections::VecDeque;
use std::f32::consts::{SQRT_2, TAU};

use rand::Rng;

use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, TextBatch};
use crate::render::vfx::CometStyle;
use crate::sim::config::{BOMB_BLAST_RADIUS, ISO_SCALE_X, ISO_SCALE_Y};
use crate::sim::math::{dist, to_iso_cam, Vec2};
use crate::sim::state::SimEvent;
use crate::ui::theme::ui_scaled_font_px;

/// Live particle budget: above the soft cap new bursts are thinned, at the hard cap
/// faded pieces are evicted before anything new is admitted.
const POOL_SOFT: usize = 600;
const POOL_HARD: usize = 900;
const SHOCK_MAX: usize = 4;
const POPUP_MERGE_UNITS: f32 = 28.0;
const POPUP_MERGE_S: f32 = 0.18;
const POPUP_LIFT_STEP: f32 = 18.0;
const GOLD: [u8; 3] = [255, 215, 110];
/// Kick-up behind the moving ship; kept faint so a healthy hull never looks like it is burning.
const STEP_DUST_PX: f32 = 7.0;
const DUST_RGB: [u8; 3] = [120, 112, 130];
const BLAST_RGB: [u8; 3] = [255, 128, 45];

const MOTE_DRAG: f32 = 2.5;
const DASH_SAMPLE_S: f32 = 0.03;
const DASH_FADE_S: f32 = 0.30;
const DASH_MAX_SAMPLES: usize = 10;
/// Spark comets shaded per frame; the rest fall back to plain streaks.
const COMET_BUDGET: usize = 90;
/// Fresh flashes of one kind this close together (world units) count as a stack.
const STACK_REACH: f32 = 44.0;
/// World distance from the ship inside which stacked bright effects are dimmed.
const HERO_REACH: f32 = 120.0;
/// Bright pieces near the ship that show at full strength.
const HERO_FULL: usize = 5;

/// Most fresh pieces of one kind in one spot; past it, repeats are dropped.
fn stack_cap(kind: ParticleKind) -> Option<usize> {
    match kind {
        ParticleKind::Star | ParticleKind::Fireball | ParticleKind::Glow => Some(4),
        ParticleKind::Ring | ParticleKind::Pillar => Some(5),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleKind {
    /// Soft glowing mote with a short wake (trails, embers, droplets).
    Dot,
    /// Thin spark streak.
    Spark,
    /// Ground blast wave.
    Ring,
    Glow,
    Fireball,
    Smoke,
    Scorch,
    /// Lit glass or metal shard that tumbles and bounces.
    Shard,
    Star,
    /// Shield bubble ripple.
    Bubble,
    /// Lightning from `pos` to `pos + vel`.
    Arc,
    /// Energy beam from `pos` to `pos + vel`, `size` is its half width.
    Beam,
    /// Comet circling `pos`: `vel` is the start offset, `spin` the angle swept,
    /// `aspect` the share of the offset left at the end, `vz` the height gained.
    Swirl,
    Vortex,
    Sigil,
    Pillar,
    Flame,
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
    pub max_life: f32,
    pub color: [u8; 3],
    pub size: f32,
    pub decay: bool,
    pub kind: ParticleKind,
    pub delay: f32,
    /// Ring: ground squash. Star: main ray length. Swirl: final radius share.
    pub aspect: f32,
    pub grow: bool,
    /// Roll of a shard in radians.
    pub angle: f32,
    /// Shard spin in radians per second, or the angle a swirl sweeps.
    pub spin: f32,
    /// Downward pull on the height, in pixels per second squared.
    pub gravity: f32,
    /// Height above the floor in screen pixels, and its speed.
    pub z: f32,
    pub vz: f32,
    /// Fixed per piece so materials do not flicker between frames.
    pub seed: f32,
}

impl Particle {
    fn new(pos: Vec2, color: [u8; 3], life: f32, size: f32, kind: ParticleKind) -> Self {
        Self {
            pos,
            vel: Vec2::ZERO,
            life,
            max_life: life,
            color,
            size,
            decay: true,
            kind,
            delay: 0.0,
            aspect: 1.0,
            grow: true,
            angle: 0.0,
            spin: 0.0,
            gravity: 0.0,
            z: 0.0,
            vz: 0.0,
            seed: 0.0,
        }
    }

    fn after(mut self, delay: f32) -> Self {
        self.delay = delay.max(0.0);
        self.life += self.delay;
        self.max_life += self.delay;
        self
    }

    fn moving(mut self, vel: Vec2) -> Self {
        self.vel = vel;
        self
    }

    fn lifted(mut self, z: f32, vz: f32, gravity: f32) -> Self {
        self.z = z;
        self.vz = vz;
        self.gravity = gravity;
        self
    }
}

/// Live limit for the large materials, so a crowd kill cannot bury the screen.
fn kind_cap(kind: ParticleKind) -> Option<usize> {
    match kind {
        ParticleKind::Fireball => Some(36),
        ParticleKind::Smoke => Some(24),
        ParticleKind::Scorch => Some(10),
        ParticleKind::Flame => Some(16),
        ParticleKind::Star => Some(32),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct DissolveMote {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub color: [u8; 3],
    pub life: f32,
    pub max_life: f32,
}

#[derive(Debug, Clone)]
pub struct PopupItem {
    pub pos: Vec2,
    pub vel: Vec2,
    pub text: String,
    pub color: [u8; 3],
    pub life: f32,
    pub max_life: f32,
    pub big: bool,
    /// Screen-space offset that keeps label popups from stacking on each other.
    pub lift: f32,
    /// How many hits were folded into this number.
    pub merged: u32,
    /// Parsed value and whether it was written with a leading '+'.
    value: Option<(i64, bool)>,
}

/// Screen-space ripple for the distortion shader. Converted to screen space by the renderer.
#[derive(Debug, Clone)]
pub struct ScreenShock {
    pub pos: Vec2,
    pub age: f32,
    pub ttl: f32,
    pub max_radius: f32,
    pub strength: f32,
}

#[derive(Debug, Clone, Copy)]
enum Cue {
    BossChain { pos: Vec2, color: [u8; 3] },
    BossClimax { pos: Vec2, color: [u8; 3] },
    SignaturePulse { pos: Vec2, color: [u8; 3] },
    EvolutionBurst { pos: Vec2, color: [u8; 3] },
}

/// A delayed effect step, ticked down in `tick`.
#[derive(Debug, Clone, Copy)]
struct Scheduled {
    at: f32,
    cue: Cue,
}

#[derive(Debug, Clone)]
struct DashSample {
    pos: Vec2,
    dir: Vec2,
    born: f32,
    color: [u8; 3],
}

#[derive(Debug, Clone)]
struct TetherBeamFx {
    from: Vec2,
    to: Vec2,
    color: [u8; 3],
    life: f32,
    max_life: f32,
}

#[derive(Debug, Clone)]
pub struct BannerNotice {
    pub title: String,
    pub subtitle: String,
    pub color: [u8; 3],
    pub elapsed: f32,
    pub duration: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ScreenFlashState {
    pub hit_flash: f32,
    pub ultra_flash: f32,
    pub dash_pulse: f32,
    pub boost_pulse: f32,
    pub boss_flash: f32,
}

impl ScreenFlashState {
    pub fn tick(&mut self, dt: f32) {
        let f60 = (dt * 60.0).max(0.0);
        // Python decays: hit/ultra ~0.075/frame, dash 0.065/frame, boost 0.080/frame, boss 0.045/frame
        self.hit_flash = (self.hit_flash - 0.075 * f60).max(0.0);
        self.ultra_flash = (self.ultra_flash - 0.075 * f60).max(0.0);
        self.dash_pulse = (self.dash_pulse - 0.065 * f60).max(0.0);
        self.boost_pulse = (self.boost_pulse - 0.080 * f60).max(0.0);
        self.boss_flash = (self.boss_flash - 0.045 * f60).max(0.0);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

pub struct ParticleSystem {
    pub particles: Vec<Particle>,
    pub motes: Vec<DissolveMote>,
    pub popups: Vec<PopupItem>,
    /// Screen shockwaves, at most `SHOCK_MAX` alive at once.
    pub shocks: Vec<ScreenShock>,
    /// Extra distance from the shot origin to this ship's gun tip.
    pub muzzle_reach: f32,
    /// The player's ship, so stacked flashes round it can be held down.
    pub hero: Option<Vec2>,
    afterimages: VecDeque<DashSample>,
    tether_beams: Vec<TetherBeamFx>,
    scheduled: Vec<Scheduled>,
    last_dash_sample: f32,
    was_dashing: bool,
    /// Set from `reduce_motion` on every event batch: fewer pieces, no shocks.
    calm: bool,
    pub flashes: ScreenFlashState,
    pub banners: VecDeque<BannerNotice>,
    rng: rand::rngs::ThreadRng,
}

impl Default for ParticleSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// Parses popup text such as "12" or "+5"; labels like "CRIT" return None.
fn parse_number(s: &str) -> Option<(i64, bool)> {
    let t = s.trim();
    let plus = t.starts_with('+');
    t.trim_start_matches('+')
        .parse::<i64>()
        .ok()
        .map(|v| (v, plus))
}

/// Cheap integer hash mapped to [0, 1], used for arc jitter.
fn hash01(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0xffff) as f32 / 65535.0
}

fn shock_weight(s: &ScreenShock) -> f32 {
    s.strength * (1.0 - s.age / s.ttl).max(0.0)
}

impl ParticleSystem {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(POOL_HARD),
            motes: Vec::with_capacity(128),
            popups: Vec::with_capacity(64),
            shocks: Vec::with_capacity(SHOCK_MAX),
            muzzle_reach: 0.0,
            hero: None,
            afterimages: VecDeque::with_capacity(DASH_MAX_SAMPLES),
            tether_beams: Vec::with_capacity(16),
            scheduled: Vec::with_capacity(32),
            last_dash_sample: -10.0,
            was_dashing: false,
            calm: false,
            flashes: ScreenFlashState::default(),
            banners: VecDeque::with_capacity(4),
            rng: rand::thread_rng(),
        }
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.motes.clear();
        self.popups.clear();
        self.shocks.clear();
        self.afterimages.clear();
        self.tether_beams.clear();
        self.scheduled.clear();
        self.last_dash_sample = -10.0;
        self.was_dashing = false;
        self.flashes.clear();
        self.banners.clear();
    }

    /// Admits `count` new pieces under the pool budget. At the hard cap, pieces
    /// that are nearly spent go first; rings and glows are kept.
    fn capped_count(&mut self, count: usize) -> usize {
        if self.particles.len() >= POOL_HARD {
            self.particles
                .retain(|p| p.life > 0.2 * p.max_life || matches!(p.kind, ParticleKind::Ring));
        }
        let n = self.particles.len();
        if n >= POOL_HARD {
            return 0;
        }
        let c = if n >= POOL_SOFT {
            (count / 3).max(1)
        } else {
            count
        };
        c.min(POOL_HARD - n)
    }

    fn push_piece(&mut self, p: Particle) {
        // A dozen kills in one spot need not mean a dozen flashes there.
        if let Some(cap) = stack_cap(p.kind) {
            let stacked = self
                .particles
                .iter()
                .filter(|q| {
                    q.kind == p.kind
                        && q.life > 0.6 * q.max_life
                        && (q.delay - p.delay).abs() < 0.05
                        && (q.pos - p.pos).length_squared() < STACK_REACH * STACK_REACH
                })
                .count();
            if stacked >= cap {
                return;
            }
        }
        if let Some(cap) = kind_cap(p.kind) {
            let same = self.particles.iter().filter(|q| q.kind == p.kind).count();
            if same >= cap {
                // The most spent one makes room.
                let spent = self
                    .particles
                    .iter()
                    .enumerate()
                    .filter(|(_, q)| q.kind == p.kind)
                    .min_by(|a, b| (a.1.life / a.1.max_life).total_cmp(&(b.1.life / b.1.max_life)))
                    .map(|(i, _)| i);
                if let Some(i) = spent {
                    self.particles.swap_remove(i);
                }
            }
        }
        if self.capped_count(1) > 0 {
            self.particles.push(p);
        }
    }

    fn rand_unit(&mut self) -> Vec2 {
        let a = self.rng.gen_range(0.0..TAU);
        Vec2::new(a.cos(), a.sin())
    }

    fn push_shock(&mut self, pos: Vec2, max_radius: f32, strength: f32, ttl: f32) {
        if self.calm {
            return;
        }
        if self.shocks.len() >= SHOCK_MAX {
            let weakest = self
                .shocks
                .iter()
                .enumerate()
                .min_by(|a, b| shock_weight(a.1).total_cmp(&shock_weight(b.1)))
                .map(|(i, _)| i);
            if let Some(i) = weakest {
                self.shocks.swap_remove(i);
            }
        }
        self.shocks.push(ScreenShock {
            pos,
            age: 0.0,
            ttl: ttl.max(0.05),
            max_radius,
            strength,
        });
    }

    /// Radial burst. `direction` limits it to a cone of half-angle `spread_angle`.
    #[allow(clippy::too_many_arguments)]
    fn burst(
        &mut self,
        pos: Vec2,
        color: [u8; 3],
        count: usize,
        speed: f32,
        life: f32,
        size: f32,
        direction: Option<Vec2>,
        spread_angle: f32,
        kind: ParticleKind,
        decay: bool,
    ) {
        let count = self.capped_count(count);
        let base_ang = direction
            .filter(|d| d.length_squared() > 1e-8)
            .map(|d| d.y.atan2(d.x));
        for _ in 0..count {
            let ang = match base_ang {
                Some(b) => b + self.rng.gen_range(-spread_angle..=spread_angle),
                None => self.rng.gen_range(0.0..TAU),
            };
            let spd = speed * self.rng.gen_range(0.55..=1.25);
            let p_life = (life * self.rng.gen_range(0.75..=1.25)).max(0.05);
            let mut p = Particle::new(
                pos,
                color,
                p_life,
                (size * self.rng.gen_range(0.8..=1.2)).max(0.8),
                kind,
            );
            p.vel = Vec2::new(ang.cos() * spd, ang.sin() * spd);
            p.decay = decay;
            p.seed = self.rng.gen_range(0.0..1.0);
            self.particles.push(p);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit(
        &mut self,
        pos: Vec2,
        color: [u8; 3],
        count: usize,
        speed: f32,
        life: f32,
        size: f32,
        direction: Option<Vec2>,
        spread_angle: f32,
        decay: bool,
    ) {
        self.burst(
            pos,
            color,
            count,
            speed,
            life,
            size,
            direction,
            spread_angle,
            ParticleKind::Dot,
            decay,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit_sparks(
        &mut self,
        pos: Vec2,
        color: [u8; 3],
        count: usize,
        speed: f32,
        life: f32,
        size: f32,
        direction: Option<Vec2>,
        spread_angle: f32,
    ) {
        self.burst(
            pos,
            color,
            count,
            speed,
            life,
            size,
            direction,
            spread_angle,
            ParticleKind::Spark,
            true,
        );
    }

    /// Sharp star flash. Reduced motion gets a calm glow of the same colour instead.
    fn star(&mut self, pos: Vec2, color: [u8; 3], radius: f32, life: f32, streak: f32) {
        if self.calm {
            self.add_glow(pos, color, radius * 0.45, life * 1.6);
            return;
        }
        let mut p = Particle::new(pos, color, life, radius, ParticleKind::Star);
        p.aspect = streak;
        p.angle = self.rng.gen_range(0.0..TAU);
        self.push_piece(p);
    }

    fn piece(&mut self, pos: Vec2, color: [u8; 3], life: f32, size: f32, kind: ParticleKind) -> Particle {
        let mut p = Particle::new(pos, color, life.max(0.03), size, kind);
        p.seed = self.rng.gen_range(0.0..1.0);
        p
    }

    /// Lightning between two points.
    fn arc(&mut self, from: Vec2, to: Vec2, color: [u8; 3], width: f32, life: f32, delay: f32) {
        let p = self.piece(from, color, life, width, ParticleKind::Arc);
        self.push_piece(p.moving(to - from).after(delay));
    }

    fn beam(&mut self, from: Vec2, to: Vec2, color: [u8; 3], half_width: f32, life: f32, delay: f32) {
        let p = self.piece(from, color, life, half_width, ParticleKind::Beam);
        self.push_piece(p.moving(to - from).after(delay));
    }

    /// `count` overlapping fire clouds with their own seeds, offsets and start times.
    #[allow(clippy::too_many_arguments)]
    fn fire(&mut self, pos: Vec2, color: [u8; 3], count: usize, radius: f32, life: f32, spread: f32, delay: f32) {
        for i in 0..count {
            let off = self.rand_unit() * self.rng.gen_range(0.4..1.0) * spread;
            let (at, size) = if i == 0 {
                (pos, radius)
            } else {
                (pos + off, radius * self.rng.gen_range(0.55..0.8))
            };
            let ttl = life * self.rng.gen_range(0.85..1.15);
            let p = self.piece(at, color, ttl, size, ParticleKind::Fireball);
            let rise = self.rng.gen_range(8.0..26.0);
            let drift = self.rand_unit() * spread * 1.5;
            let p = p.moving(drift).lifted(radius * 0.15, rise, 0.0);
            self.push_piece(p.after(delay + i as f32 * 0.045));
        }
    }

    /// Spark comets thrown out and up, dragging and falling back to the floor.
    #[allow(clippy::too_many_arguments)]
    fn spray(&mut self, pos: Vec2, color: [u8; 3], count: usize, speed: f32, life: f32, size: f32, delay: f32) {
        let base = self.rng.gen_range(0.0..TAU);
        for i in 0..count {
            let a = base + i as f32 / count.max(1) as f32 * TAU + self.rng.gen_range(-0.4..0.4);
            let spd = speed * self.rng.gen_range(0.5..1.25);
            let ttl = life * self.rng.gen_range(0.6..1.3);
            let up = self.rng.gen_range(30.0..150.0);
            let width = size * self.rng.gen_range(0.8..1.2);
            let p = self.piece(pos, color, ttl, width, ParticleKind::Spark);
            let p = p.moving(Vec2::new(a.cos(), a.sin()) * spd).lifted(6.0, up, 380.0);
            self.push_piece(p.after(delay));
        }
    }

    fn smoke(&mut self, pos: Vec2, color: [u8; 3], count: usize, radius: f32, life: f32, delay: f32) {
        for i in 0..count {
            let off = self.rand_unit() * self.rng.gen_range(0.0..radius * 0.7);
            let size = radius * self.rng.gen_range(0.75..1.15);
            let ttl = life * self.rng.gen_range(0.8..1.2);
            let c = mix_rgb(color, DUST_RGB, 0.6);
            let p = self.piece(pos + off, c, ttl, size, ParticleKind::Smoke);
            let rise = self.rng.gen_range(14.0..38.0);
            let p = p.moving(off * 0.8).lifted(6.0, rise, 0.0);
            self.push_piece(p.after(delay + i as f32 * 0.05));
        }
    }

    /// Burn mark with cooling embers; `radius_px` is on screen.
    fn scorch(&mut self, pos: Vec2, color: [u8; 3], radius_px: f32, life: f32) {
        let p = self.piece(pos, color, life, radius_px, ParticleKind::Scorch);
        self.push_piece(p);
    }

    /// Lit shards thrown in a fountain.
    #[allow(clippy::too_many_arguments)]
    fn shards(&mut self, pos: Vec2, color: [u8; 3], count: usize, speed: f32, size: f32, up: f32, life: f32) {
        for _ in 0..count {
            let dir = self.rand_unit();
            let spd = speed * self.rng.gen_range(0.55..1.2);
            let ttl = life * self.rng.gen_range(0.75..1.2);
            let s = size * self.rng.gen_range(0.6..1.25);
            let c = mix_rgb(color, [255, 255, 255], self.rng.gen_range(0.0..0.3));
            let mut p = self.piece(pos, c, ttl, s, ParticleKind::Shard);
            p.angle = self.rng.gen_range(0.0..TAU);
            p.spin = self.rng.gen_range(-9.0..9.0);
            let vz = up * self.rng.gen_range(0.6..1.3);
            self.push_piece(p.moving(dir * spd).lifted(8.0, vz, 420.0));
        }
    }

    /// Comets circling `pos` from `radius` (world units) to `end` times that radius.
    #[allow(clippy::too_many_arguments)]
    fn swirl(
        &mut self,
        pos: Vec2,
        color: [u8; 3],
        count: usize,
        radius: f32,
        end: f32,
        sweep: f32,
        rise: f32,
        life: f32,
        size: f32,
        delay: f32,
    ) {
        let base = self.rng.gen_range(0.0..TAU);
        for i in 0..count {
            let a = base + i as f32 / count.max(1) as f32 * TAU + self.rng.gen_range(-0.25..0.25);
            let r = radius * self.rng.gen_range(0.7..1.15);
            let ttl = life * self.rng.gen_range(0.8..1.0);
            let mut p = self.piece(pos, color, ttl, size, ParticleKind::Swirl);
            p.vel = Vec2::new(a.cos(), a.sin()) * r;
            p.spin = sweep;
            p.aspect = end;
            p.vz = rise * self.rng.gen_range(0.6..1.2);
            self.push_piece(p.after(delay));
        }
    }

    pub fn add_ground_ring(
        &mut self,
        pos: Vec2,
        color: [u8; 3],
        world_radius: f32,
        ttl: f32,
        delay: f32,
        grow: bool,
    ) {
        let screen_r = world_radius * SQRT_2 * ISO_SCALE_X;
        let mut p = self.piece(pos, color, ttl.max(0.05), screen_r.max(2.0), ParticleKind::Ring);
        p.aspect = ISO_SCALE_Y / ISO_SCALE_X;
        p.grow = grow;
        self.push_piece(p.after(delay));
    }

    pub fn add_glow(&mut self, pos: Vec2, color: [u8; 3], radius: f32, ttl: f32) {
        let p = self.piece(pos, color, ttl.max(0.04), radius.max(2.0), ParticleKind::Glow);
        self.push_piece(p);
    }

    pub fn add_laser_beam(&mut self, start: Vec2, end: Vec2, color: [u8; 3]) {
        self.beam(start, end, color, 4.0, 0.28, 0.0);
        self.arc(start, end, color, 2.0, 0.24, 0.0);
        self.star(end, color, 24.0, 0.14, 0.4);
        let n = if self.calm { 3 } else { 7 };
        self.spray(end, color, n, 130.0, 0.3, 1.8, 0.0);
        let steps = ((dist(start, end) / 45.0) as usize).clamp(2, 10);
        for i in 0..steps {
            let at = start + (end - start) * ((i as f32 + 0.5) / steps as f32);
            let drift = self.rand_unit() * 34.0;
            let p = self.piece(at, color, 0.34, 1.7, ParticleKind::Dot);
            self.push_piece(p.moving(drift).after(0.04));
        }
    }

    pub fn burst_dissolve(
        &mut self,
        pos: Vec2,
        color: [u8; 3],
        count: usize,
        reach: f32,
        boost: f32,
    ) {
        let base_ang = self.rng.gen_range(0.0..TAU);
        for i in 0..count {
            let ang =
                base_ang + (i as f32 / count.max(1) as f32) * TAU + self.rng.gen_range(-0.22..0.22);
            let spd = (reach * 2.4 + 45.0) * boost * self.rng.gen_range(0.7..1.25);
            let life = self.rng.gen_range(0.28..0.52);
            self.motes.push(DissolveMote {
                pos,
                vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                radius: self.rng.gen_range(2.2..4.2) * boost.min(1.4),
                color: mix_rgb(color, [255, 255, 255], 0.25),
                life,
                max_life: life,
            });
        }
    }

    /// Adds a damage number or label. Numbers from rapid hits of one colour close together
    /// fold into the existing popup; labels stack upward so they never overlap.
    pub fn add_popup(&mut self, pos: Vec2, text: impl Into<String>, color: [u8; 3], big: bool) {
        let text = text.into();
        let value = parse_number(&text);
        if let Some((v, plus)) = value {
            let hit = self.popups.iter_mut().find(|pp| {
                pp.color == color
                    && pp.value.is_some()
                    && (pp.max_life - pp.life) < POPUP_MERGE_S
                    && dist(pp.pos, pos) <= POPUP_MERGE_UNITS
            });
            if let Some(pp) = hit {
                let (old, old_plus) = pp.value.unwrap_or((0, plus));
                let sum = old + v;
                pp.value = Some((sum, old_plus));
                pp.text = format!("{}{}", if old_plus && sum >= 0 { "+" } else { "" }, sum);
                pp.life = pp.max_life;
                pp.big |= big;
                pp.merged += 1;
                return;
            }
        }
        let lift = if value.is_some() {
            0.0
        } else {
            let near = self
                .popups
                .iter()
                .filter(|pp| {
                    pp.value.is_none() && (pp.max_life - pp.life) < 0.9 && dist(pp.pos, pos) < 70.0
                })
                .count();
            near as f32 * POPUP_LIFT_STEP
        };
        let max_life = if big { 0.95 } else { 0.72 };
        let jx = self.rng.gen_range(-24.0..24.0);
        let vy = if big { 78.0 } else { 58.0 };
        self.popups.push(PopupItem {
            pos,
            vel: Vec2::new(jx, vy),
            text,
            color,
            life: max_life,
            max_life,
            big,
            lift,
            merged: 0,
            value,
        });
    }

    pub fn push_banner(&mut self, title: String, subtitle: String, color: [u8; 3], duration: f32) {
        let dur = duration.max(1.2);
        // Replace oldest queued if > 3 to keep responsive
        if self.banners.len() >= 3 {
            self.banners.pop_front();
        }
        self.banners.push_back(BannerNotice {
            title,
            subtitle,
            color,
            elapsed: 0.0,
            duration: dur,
        });
    }

    pub fn track_dash(
        &mut self,
        t: f32,
        is_dashing: bool,
        pos: Vec2,
        dir: Vec2,
        trail_color: [u8; 3],
        enabled: bool,
        reduce_motion: bool,
    ) {
        if !enabled || reduce_motion {
            self.afterimages.clear();
            self.was_dashing = false;
            return;
        }
        if is_dashing && (!self.was_dashing || t - self.last_dash_sample >= DASH_SAMPLE_S) {
            if self.afterimages.len() >= DASH_MAX_SAMPLES {
                self.afterimages.pop_front();
            }
            self.afterimages.push_back(DashSample {
                pos,
                dir: if dir.length_squared() > 1e-6 {
                    dir.normalized()
                } else {
                    Vec2::new(1.0, 0.0)
                },
                born: t,
                color: trail_color,
            });
            self.last_dash_sample = t;
        }
        self.was_dashing = is_dashing;
        while let Some(front) = self.afterimages.front() {
            if t - front.born >= DASH_FADE_S {
                self.afterimages.pop_front();
            } else {
                break;
            }
        }
    }

    /// Boss death: a chain of small blasts across the body, then the climax at 0.95 s.
    fn boss_death(&mut self, pos: Vec2, color: [u8; 3]) {
        if !self.calm {
            for i in 0..8 {
                let off = self.rand_unit() * self.rng.gen_range(10.0..56.0);
                self.scheduled.push(Scheduled {
                    at: i as f32 * 0.11,
                    cue: Cue::BossChain {
                        pos: pos + off,
                        color,
                    },
                });
            }
        }
        self.scheduled.push(Scheduled {
            at: 0.95,
            cue: Cue::BossClimax { pos, color },
        });
    }

    fn boss_climax(&mut self, pos: Vec2, color: [u8; 3]) {
        let dens = if self.calm { 0.5 } else { 1.0 };
        let n = |base: f32| (base * dens).round().max(1.0) as usize;
        let hot = mix_rgb(color, GOLD, 0.45);
        self.star(pos, [255, 196, 115], 118.0, 0.28, 1.0);
        self.fire(pos, hot, 1, 58.0, 0.75, 0.0, 0.0);
        self.fire(pos, mix_rgb(color, [255, 80, 30], 0.4), n(5.0), 42.0, 0.85, 58.0, 0.06);
        self.add_ground_ring(pos, color, 150.0, 0.55, 0.0, true);
        self.add_ground_ring(pos, GOLD, 105.0, 0.45, 0.1, true);
        self.add_ground_ring(pos, color, 185.0, 0.6, 0.22, true);
        self.push_shock(pos, 280.0, 1.0, 0.75);
        self.spray(pos, [255, 215, 140], n(34.0), 290.0, 0.7, 2.8, 0.0);
        self.shards(pos, mix_rgb(color, GOLD, 0.3), n(26.0), 180.0, 8.0, 200.0, 1.3);
        self.smoke(pos, color, n(7.0), 46.0, 1.5, 0.22);
        self.scorch(pos, color, 120.0, 4.0);
        let pillar = self.piece(pos, hot, 0.7, 34.0, ParticleKind::Pillar);
        self.push_piece(pillar);
        self.swirl(pos, [255, 170, 90], n(14.0), 90.0, 1.5, 1.2, 70.0, 1.2, 2.2, 0.2);
    }

    /// One small chained blast on a boss body during its death sequence.
    fn boss_chain_blast(&mut self, pos: Vec2, color: [u8; 3]) {
        self.star(pos, [255, 225, 170], 38.0, 0.1, 0.5);
        self.fire(pos, mix_rgb(color, BLAST_RGB, 0.3), 2, 24.0, 0.42, 12.0, 0.0);
        self.spray(pos, [255, 210, 140], 6, 170.0, 0.4, 2.0, 0.0);
        self.add_ground_ring(pos, color, 30.0, 0.24, 0.0, true);
        self.smoke(pos, color, 1, 18.0, 0.8, 0.12);
    }

    /// Ordinary enemy death. `k` scales the piece counts and size: 1.0 small, about 1.6 for
    /// tank/bomber/elite, and about 2.2 for bosses. Each behaviour has its own signature.
    fn enemy_death(&mut self, pos: Vec2, color: [u8; 3], behavior: &str, k: f32) {
        let dens = if self.calm { 0.5 } else { 1.0 };
        let n = |base: f32| (base * dens).round().max(1.0) as usize;
        let heavy = k >= 1.5;

        match behavior {
            "swarm" => {
                // Small quick pop: these die in crowds.
                self.star(pos, color, 22.0, 0.08, 0.2);
                self.fire(pos, color, n(2.0), 15.0, 0.28, 8.0, 0.0);
                self.spray(pos, color, n(6.0), 140.0, 0.32, 2.3, 0.0);
                self.add_ground_ring(pos, color, 24.0, 0.2, 0.0, true);
            }
            "sniper" => {
                // Violet implosion, then one thin slash across the spot.
                let violet = mix_rgb(color, [170, 105, 255], 0.5);
                self.swirl(pos, violet, n(9.0), 46.0, 0.0, 1.6, 0.0, 0.16, 2.4, 0.0);
                self.add_glow(pos, violet, 22.0, 0.16);
                let a: f32 = self.rng.gen_range(-0.5..0.5);
                let dir = Vec2::new((a - TAU / 8.0).cos(), (a - TAU / 8.0).sin());
                self.beam(pos - dir * 70.0, pos + dir * 70.0, violet, 1.8, 0.26, 0.15);
                self.fire(pos, violet, n(2.0), 22.0, 0.4, 9.0, 0.15);
                self.spray(pos, [215, 180, 255], n(7.0), 210.0, 0.4, 2.0, 0.15);
                self.add_ground_ring(pos, violet, 42.0, 0.28, 0.15, true);
                self.smoke(pos, violet, 1, 17.0, 0.8, 0.24);
            }
            "spitter" | "egg_sac" => {
                // Wet splash: a stain and falling droplets.
                let egg = behavior == "egg_sac";
                self.star(pos, mix_rgb(color, [255, 255, 255], 0.35), 26.0, 0.09, 0.2);
                // A plain stain: anything that looks like a pool must mean a real hazard.
                self.scorch(pos, color, if egg { 40.0 } else { 34.0 }, 2.2);
                self.fire(pos, color, n(2.0), 18.0, 0.32, 10.0, 0.0);
                for _ in 0..n(if egg { 16.0 } else { 11.0 }) {
                    let dir = self.rand_unit();
                    let spd = self.rng.gen_range(35.0..120.0);
                    let up = self.rng.gen_range(70.0..190.0);
                    let size = self.rng.gen_range(1.8..3.6);
                    let ttl = self.rng.gen_range(0.45..0.75);
                    let p = self.piece(pos, color, ttl, size, ParticleKind::Dot);
                    self.push_piece(p.moving(dir * spd).lifted(6.0, up, 460.0));
                }
                self.add_ground_ring(pos, color, 34.0, 0.26, 0.0, true);
                self.smoke(pos, color, 1, 18.0, 0.9, 0.15);
            }
            "engineer" => {
                // The power cell shorts out in forked arcs.
                self.star(pos, [190, 245, 255], 36.0, 0.1, 0.4);
                self.fire(pos, color, n(2.0), 20.0, 0.36, 9.0, 0.0);
                let turn = self.rng.gen_range(0.0..TAU);
                for i in 0..n(6.0) {
                    // Spread around the circle, so they never clump into one thick claw.
                    let a = turn + i as f32 * TAU * 0.382 + self.rng.gen_range(-0.25..0.25);
                    let dir = Vec2::new(a.cos(), a.sin());
                    let reach = self.rng.gen_range(48.0..80.0);
                    let delay = if i < 4 { 0.0 } else { 0.11 };
                    self.arc(pos, pos + dir * reach, [90, 205, 255], 0.6, 0.26, delay);
                }
                self.spray(pos, [190, 245, 255], n(8.0), 200.0, 0.4, 1.8, 0.0);
                self.add_ground_ring(pos, color, 40.0, 0.26, 0.0, true);
                self.smoke(pos, color, 1, 17.0, 0.9, 0.18);
            }
            "bomber" => self.blast(pos, BOMB_BLAST_RADIUS * 0.6),
            "splitter" => {
                // The membrane bursts and the cells tear free.
                let pale = mix_rgb(color, [255, 255, 255], 0.45);
                self.star(pos, pale, 40.0, 0.11, 0.3);
                self.fire(pos, color, n(4.0), 30.0, 0.5, 16.0, 0.0);
                self.spray(pos, pale, n(14.0), 200.0, 0.45, 3.0, 0.0);
                self.shards(pos, color, n(6.0), 130.0, 7.0, 130.0, 0.8);
                self.smoke(pos, color, n(2.0), 22.0, 1.0, 0.12);
                self.add_ground_ring(pos, color, 50.0, 0.3, 0.0, true);
            }
            "tether" => {
                // The emitter discharges down the line it used to hold.
                self.star(pos, [225, 220, 255], 34.0, 0.1, 0.6);
                self.fire(pos, color, n(2.0), 20.0, 0.34, 10.0, 0.0);
                for i in 0..n(4.0) {
                    let a = i as f32 * TAU * 0.382 + 0.4;
                    let dir = Vec2::new(a.cos(), a.sin());
                    self.arc(pos, pos + dir * 62.0, color, 0.6, 0.24, 0.0);
                }
                self.spray(pos, mix_rgb(color, [255, 255, 255], 0.4), n(9.0), 200.0, 0.4, 2.2, 0.0);
                self.add_ground_ring(pos, color, 38.0, 0.26, 0.0, true);
            }
            "eruption" => {
                // Rubble and dust thrown up through the floor.
                self.fire(pos, [255, 150, 70], n(3.0), 26.0, 0.36, 14.0, 0.0);
                self.shards(pos, color, n(10.0), 150.0, 8.0, 200.0, 0.9);
                self.smoke(pos, color, n(4.0), 30.0, 1.2, 0.1);
                self.scorch(pos, [255, 140, 60], 56.0, 2.6);
            }
            "burrower" => {
                // The drill seizes and the plates fly off.
                self.star(pos, [255, 214, 160], 36.0, 0.1, 0.4);
                self.fire(pos, color, n(3.0), 24.0, 0.45, 13.0, 0.0);
                self.shards(pos, mix_rgb(color, [90, 60, 40], 0.4), n(9.0), 130.0, 8.0, 140.0, 1.0);
                self.spray(pos, [255, 200, 140], n(8.0), 180.0, 0.42, 2.2, 0.0);
                self.smoke(pos, color, n(2.0), 24.0, 1.1, 0.14);
                self.add_ground_ring(pos, color, 42.0, 0.28, 0.0, true);
            }
            "harvester" => {
                // The basket bursts and its salvage sparks out.
                self.star(pos, [240, 255, 190], 36.0, 0.1, 0.4);
                self.fire(pos, color, n(2.0), 20.0, 0.4, 11.0, 0.0);
                self.shards(pos, mix_rgb(color, [60, 80, 30], 0.4), n(7.0), 120.0, 7.0, 130.0, 0.9);
                self.spray(pos, [255, 244, 170], n(14.0), 220.0, 0.55, 2.4, 0.0);
                self.swirl(pos, color, n(8.0), 40.0, 1.4, 1.0, 40.0, 0.6, 2.4, 0.04);
                self.add_ground_ring(pos, color, 44.0, 0.3, 0.0, true);
            }
            "conductor" => {
                // A last chord: rings opening one after another.
                self.star(pos, [255, 246, 214], 44.0, 0.12, 0.7);
                self.fire(pos, color, n(2.0), 22.0, 0.4, 12.0, 0.0);
                for i in 0..3 {
                    self.add_ground_ring(pos, color, 30.0 + i as f32 * 22.0, 0.32, i as f32 * 0.09, true);
                }
                self.spray(pos, [255, 236, 170], n(12.0), 180.0, 0.6, 2.4, 0.0);
                self.smoke(pos, color, 1, 20.0, 1.0, 0.16);
            }
            "shard" => {
                self.star(pos, color, 24.0, 0.08, 0.25);
                self.fire(pos, color, n(2.0), 17.0, 0.3, 9.0, 0.0);
                self.spray(pos, mix_rgb(color, [255, 255, 255], 0.4), n(7.0), 160.0, 0.32, 2.4, 0.0);
                self.add_ground_ring(pos, color, 26.0, 0.2, 0.0, true);
            }
            "sentinel" => {
                // The projector overloads and its plating comes apart.
                let plate = mix_rgb(color, [60, 80, 130], 0.55);
                self.star(pos, [210, 250, 255], 42.0, 0.12, 0.6);
                self.fire(pos, color, n(3.0), 26.0, 0.55, 14.0, 0.0);
                self.shards(pos, plate, n(7.0), 110.0, 8.0, 130.0, 1.0);
                self.spray(pos, [190, 250, 255], n(10.0), 200.0, 0.45, 2.2, 0.0);
                self.smoke(pos, plate, n(2.0), 22.0, 1.1, 0.14);
                self.scorch(pos, color, 40.0, 3.0);
                self.add_ground_ring(pos, color, 44.0, 0.3, 0.0, true);
            }
            "tank" => {
                // Heavy hull: big slow fire, thick smoke and armour plates.
                let ember = mix_rgb(color, [255, 96, 32], 0.8);
                self.star(pos, [255, 190, 120], 46.0, 0.1, 0.5);
                self.fire(pos, ember, n(3.0), 36.0, 0.85, 28.0, 0.0);
                self.smoke(pos, color, n(4.0), 32.0, 1.6, 0.16);
                let plate = mix_rgb(color, [80, 95, 130], 0.6);
                self.shards(pos, plate, n(8.0), 105.0, 10.0, 130.0, 1.1);
                self.spray(pos, [255, 190, 100], n(10.0), 190.0, 0.55, 2.4, 0.0);
                self.scorch(pos, ember, 62.0, 3.5);
                self.add_ground_ring(pos, ember, 68.0, 0.38, 0.0, true);
                self.push_shock(pos, 110.0, 0.45, 0.3);
            }
            _ => {
                self.star(pos, mix_rgb(color, [255, 255, 255], 0.3), 30.0 * k, 0.09, 0.4);
                self.fire(pos, color, n(3.0), 24.0 * k, 0.58, 13.0 * k, 0.0);
                self.spray(pos, color, n(8.0 + 2.0 * k), 190.0, 0.55, 2.9, 0.0);
                self.spray(pos, [255, 225, 170], n(3.0), 130.0, 0.4, 2.2, 0.02);
                self.smoke(pos, color, if heavy { n(3.0) } else { 1 }, 17.0 * k, 0.95, 0.12);
                self.add_ground_ring(pos, color, 36.0 * k, 0.28, 0.0, true);
                if heavy {
                    self.shards(pos, color, n(6.0), 120.0, 6.0, 130.0, 0.9);
                    self.scorch(pos, color, 34.0 * k, 3.0);
                    self.push_shock(pos, 110.0, 0.45, 0.3);
                }
            }
        }
    }

    /// Classic orange explosion filling `radius` world units.
    fn blast(&mut self, pos: Vec2, radius: f32) {
        let dens = if self.calm { 0.5 } else { 1.0 };
        let n = |base: f32| (base * dens).round().max(1.0) as usize;
        let px = radius * SQRT_2 * ISO_SCALE_X;
        self.star(pos, [255, 196, 110], px * 0.95, 0.12, 0.7);
        self.fire(pos, BLAST_RGB, 1, px * 0.62, 0.55, 0.0, 0.0);
        self.fire(pos, [255, 90, 36], n(4.0), px * 0.46, 0.6, radius * 0.42, 0.03);
        self.spray(pos, [255, 170, 70], n(12.0), radius * 2.8, 0.55, 2.6, 0.0);
        self.smoke(pos, BLAST_RGB, n(3.0), px * 0.36, 1.3, 0.2);
        self.scorch(pos, BLAST_RGB, px * 0.85, 3.2);
        // The outer front stops exactly on the damage radius.
        self.add_ground_ring(pos, [255, 120, 48], radius, 0.34, 0.0, true);
        self.add_ground_ring(pos, [255, 200, 120], radius * 0.66, 0.28, 0.07, true);
        self.push_shock(pos, radius, 0.6, 0.32);
    }

    pub fn handle_sim_events(&mut self, events: &[SimEvent], reduce_motion: bool) {
        self.calm = reduce_motion;
        for ev in events {
            match ev {
                SimEvent::DamageResolved(_) | SimEvent::Victory | SimEvent::StopOpened(_) => {}
                SimEvent::PerfectDodge { pos } => {
                    // Cyan snap flash, a crisp ring and slow glitter left behind.
                    let cyan = [120, 235, 255];
                    self.star(*pos, cyan, 58.0, 0.2, 0.9);
                    self.add_ground_ring(*pos, cyan, 52.0, 0.3, 0.0, true);
                    self.add_ground_ring(*pos, [200, 250, 255], 32.0, 0.26, 0.05, true);
                    self.spray(*pos, cyan, if reduce_motion { 4 } else { 8 }, 150.0, 0.3, 1.8, 0.0);
                    if !reduce_motion {
                        for i in 0..10 {
                            let off = self.rand_unit() * self.rng.gen_range(10.0..38.0);
                            let size = self.rng.gen_range(6.0..11.0);
                            let p = self.piece(*pos + off, cyan, 0.3, size, ParticleKind::Star);
                            let rise = self.rng.gen_range(10.0..30.0);
                            self.push_piece(p.lifted(8.0, rise, 0.0).after(0.05 + i as f32 * 0.055));
                        }
                    }
                    self.push_shock(*pos, 90.0, 0.3, 0.3);
                }
                SimEvent::BossBroken { pos, color } => {
                    // The guard shatters like gold glass.
                    let glass = mix_rgb(GOLD, *color, 0.2);
                    self.star(*pos, [255, 214, 120], 92.0, 0.26, 1.0);
                    self.fire(*pos, glass, 1, 26.0, 0.3, 0.0, 0.0);
                    self.add_ground_ring(*pos, GOLD, 120.0, 0.5, 0.0, true);
                    self.add_ground_ring(*pos, [255, 240, 200], 72.0, 0.38, 0.06, true);
                    let n = if reduce_motion { 10 } else { 26 };
                    self.shards(*pos, glass, n, 190.0, 8.5, 160.0, 1.15);
                    self.spray(*pos, [255, 226, 140], n / 2, 250.0, 0.55, 2.2, 0.0);
                    if !reduce_motion {
                        for i in 0..7 {
                            let off = self.rand_unit() * self.rng.gen_range(30.0..90.0);
                            self.star_later(*pos + off, [255, 236, 180], 18.0, 0.18, 0.12 + i as f32 * 0.08);
                        }
                    }
                    self.push_shock(*pos, 240.0, 0.9, 0.6);
                }
                SimEvent::BossSignature { pos, color, .. } => {
                    // A sigil wakes under the boss and drinks energy, then releases it.
                    let mut s = self.piece(*pos, *color, 1.15, 96.0, ParticleKind::Sigil);
                    s.spin = 0.8;
                    self.push_piece(s);
                    let n = if reduce_motion { 6 } else { 10 };
                    for i in 0..3 {
                        let delay = i as f32 * 0.16;
                        self.swirl(*pos, *color, n, 150.0, 0.0, 2.2, 0.0, 0.8 - delay, 3.4, delay);
                    }
                    self.scheduled.push(Scheduled {
                        at: 0.8,
                        cue: Cue::SignaturePulse {
                            pos: *pos,
                            color: *color,
                        },
                    });
                }
                SimEvent::EvolutionForged { pos, color } => {
                    // Gold sigil and light shaft, comets spiralling up, then one bright star.
                    let s = self.piece(*pos, GOLD, 1.35, 66.0, ParticleKind::Sigil);
                    let mut s = s;
                    s.spin = 0.9;
                    self.push_piece(s);
                    let pillar = self.piece(*pos, GOLD, 1.2, 30.0, ParticleKind::Pillar);
                    self.push_piece(pillar.after(0.1));
                    let n = if reduce_motion { 5 } else { 9 };
                    for i in 0..3 {
                        let c = if i == 1 { [255, 244, 215] } else { GOLD };
                        self.swirl(*pos, c, n, 46.0, 0.3, 4.4, 110.0, 0.8, 2.8, i as f32 * 0.15);
                    }
                    self.scheduled.push(Scheduled {
                        at: 0.9,
                        cue: Cue::EvolutionBurst {
                            pos: *pos,
                            color: *color,
                        },
                    });
                }
                SimEvent::HitParticles { pos, color } => {
                    // One random heading per hit reads as a glancing strike.
                    let dir = self.rand_unit();
                    let hot = mix_rgb(*color, [255, 255, 255], 0.35);
                    self.star(*pos, hot, 28.0, 0.1, 0.4);
                    self.burst(*pos, hot, 4, 240.0, 0.24, 3.0, Some(dir), 0.7, ParticleKind::Spark, true);
                    self.burst(*pos, *color, 3, 130.0, 0.22, 2.4, Some(dir), 1.4, ParticleKind::Spark, true);
                }
                SimEvent::CritSpark(pos) => {
                    self.star(*pos, GOLD, 46.0, 0.18, 0.9);
                    self.star_later(*pos, [255, 244, 200], 24.0, 0.12, 0.05);
                    let n = if reduce_motion { 6 } else { 11 };
                    self.spray(*pos, GOLD, n, 250.0, 0.42, 3.4, 0.0);
                    self.add_ground_ring(*pos, GOLD, 26.0, 0.2, 0.0, true);
                }
                SimEvent::ShieldHit { pos, .. } => {
                    let mut b = self.piece(*pos, [110, 215, 255], 0.4, 30.0, ParticleKind::Bubble);
                    b.angle = self.rng.gen_range(0.0..TAU);
                    let hit = Vec2::new(b.angle.cos(), b.angle.sin());
                    self.push_piece(b);
                    self.burst(*pos + hit * 24.0, [150, 230, 255], 6, 150.0, 0.26, 1.8, Some(hit), 0.9, ParticleKind::Spark, true);
                }
                SimEvent::ShieldBlock { pos, normal, color } => {
                    self.star(*pos, [190, 250, 255], 20.0, 0.1, 0.5);
                    let n = if reduce_motion { 3 } else { 7 };
                    self.burst(*pos, *color, n, 190.0, 0.24, 2.0, Some(*normal), 1.0, ParticleKind::Spark, true);
                }
                SimEvent::ShieldBreak { pos, dir, color } => {
                    let color = *color;
                    let front = *pos + *dir * crate::sim::bulwark::ARC_RADIUS;
                    self.star(front, [220, 252, 255], 62.0, 0.2, 0.9);
                    self.push_shock(front, 90.0, 0.4, 0.28);
                    // Panes fall off all along the arc.
                    for k in -3i32..=3 {
                        let out = dir.rotated_deg(k as f32 * 20.0);
                        let at = *pos + out * crate::sim::bulwark::ARC_RADIUS;
                        self.shards(at, color, if reduce_motion { 1 } else { 3 }, 95.0, 7.5, 120.0, 0.8);
                        self.spray(at, [190, 250, 255], 3, 150.0, 0.4, 2.0, 0.0);
                    }
                    if !reduce_motion {
                        self.arc(front, *pos + dir.rotated_deg(75.0) * 60.0, color, 1.4, 0.2, 0.0);
                        self.arc(front, *pos + dir.rotated_deg(-75.0) * 60.0, color, 1.4, 0.2, 0.05);
                    }
                }
                SimEvent::WardAbsorb { pos } => {
                    let mut b = self.piece(*pos, [115, 190, 255], 0.26, 18.0, ParticleKind::Bubble);
                    b.angle = self.rng.gen_range(0.0..TAU);
                    self.push_piece(b);
                    self.emit_sparks(*pos, [115, 190, 255], 3, 105.0, 0.22, 1.8, None, TAU);
                }
                SimEvent::TetherBeam { from, to, color } => {
                    self.tether_beams.push(TetherBeamFx {
                        from: *from,
                        to: *to,
                        color: *color,
                        life: 0.36,
                        max_life: 0.36,
                    });
                    self.star(*to, *color, 20.0, 0.14, 0.3);
                    self.emit_sparks(*to, *color, 4, 120.0, 0.26, 1.8, None, TAU);
                }
                SimEvent::DeathExplosion {
                    pos,
                    color,
                    behavior,
                } => {
                    let b = behavior.as_str();
                    if b == "bomber_blast" {
                        self.blast(*pos, BOMB_BLAST_RADIUS);
                    } else if b.starts_with("boss_") {
                        self.enemy_death(*pos, *color, b, 2.2);
                    } else if matches!(b, "tank" | "bomber") || b.contains("elite") {
                        self.enemy_death(*pos, *color, b, 1.6);
                    } else {
                        self.enemy_death(*pos, *color, b, 1.0);
                    }
                }
                SimEvent::KillBurst { pos, color, big } => {
                    if *big {
                        self.star(*pos, *color, 54.0, 0.14, 0.7);
                        self.fire(*pos, *color, 2, 24.0, 0.4, 12.0, 0.0);
                        self.add_ground_ring(*pos, *color, 62.0, 0.38, 0.0, true);
                        let n = if reduce_motion { 6 } else { 12 };
                        self.swirl(*pos, *color, n, 34.0, 1.7, 1.0, 46.0, 0.75, 2.4, 0.04);
                        self.spray(*pos, *color, n, 180.0, 0.55, 2.2, 0.0);
                    } else {
                        self.emit_sparks(*pos, *color, 3, 130.0, 0.3, 1.8, None, TAU);
                    }
                }
                SimEvent::BossDeath(pos, color) => self.boss_death(*pos, *color),
                SimEvent::BossDeathFlash => {
                    if !reduce_motion {
                        self.flashes.boss_flash = 1.0;
                    }
                }
                SimEvent::BossTeleport { from, to, color } => {
                    // Space folds in at the start, a bolt links the two points, then it bursts.
                    let v = self.piece(*from, *color, 0.34, 58.0, ParticleKind::Vortex);
                    self.push_piece(v);
                    let n = if reduce_motion { 7 } else { 12 };
                    self.swirl(*from, *color, n, 64.0, 0.0, 2.6, 0.0, 0.24, 2.8, 0.0);
                    self.add_ground_ring(*from, *color, 56.0, 0.24, 0.0, false);
                    self.star_later(*from, *color, 40.0, 0.14, 0.2);
                    self.arc(*from, *to, *color, 2.6, 0.26, 0.04);
                    self.arc(*from, *to, [220, 248, 255], 1.2, 0.2, 0.08);
                    self.star_later(*to, [200, 240, 255], 64.0, 0.18, 0.08);
                    self.fire(*to, *color, 3, 30.0, 0.4, 16.0, 0.08);
                    self.add_ground_ring(*to, *color, 78.0, 0.38, 0.08, true);
                    self.spray(*to, *color, n + 4, 220.0, 0.45, 2.4, 0.08);
                }
                SimEvent::FlakDetonation(pos) => {
                    self.star(*pos, [255, 205, 120], 70.0, 0.12, 0.6);
                    self.fire(*pos, [255, 150, 50], 4, 30.0, 0.4, 30.0, 0.0);
                    let n = if reduce_motion { 8 } else { 14 };
                    self.spray(*pos, [255, 200, 100], n, 260.0, 0.34, 2.2, 0.0);
                    self.smoke(*pos, [255, 160, 70], 2, 24.0, 0.9, 0.16);
                    self.add_ground_ring(*pos, [255, 175, 80], 192.0 * 0.45, 0.3, 0.0, true);
                }
                SimEvent::Shockwave {
                    pos,
                    color,
                    max_radius,
                    ttl,
                } => {
                    self.add_ground_ring(*pos, *color, *max_radius, *ttl, 0.0, true);
                    self.add_ground_ring(*pos, *color, *max_radius * 0.66, *ttl, *ttl * 0.2, true);
                    self.star(*pos, *color, (*max_radius * 0.35).min(56.0), 0.14, 0.3);
                    let n = if reduce_motion { 6 } else { 12 };
                    self.swirl(*pos, *color, n, *max_radius * 0.35, 2.6, 0.5, 24.0, *ttl, 2.0, 0.0);
                }
                SimEvent::PickupCollection { pos, color } => {
                    let n = if reduce_motion { 5 } else { 9 };
                    self.swirl(*pos, *color, n, 46.0, 0.0, 3.2, 26.0, 0.36, 2.8, 0.0);
                    self.star_later(*pos, mix_rgb(*color, [255, 255, 255], 0.3), 30.0, 0.24, 0.26);
                    self.add_glow(*pos, *color, 24.0, 0.3);
                }
                SimEvent::PickupRing { pos, color } => {
                    self.add_ground_ring(*pos, *color, 40.0, 0.34, 0.0, true);
                }
                SimEvent::DashEffect { pos, dir, color } => {
                    let back = -(*dir);
                    self.star(*pos, *color, 34.0, 0.1, 0.6);
                    self.burst(*pos, *color, 6, 420.0, 0.28, 4.2, Some(back), 0.2, ParticleKind::Spark, true);
                    self.burst(*pos, [220, 248, 255], 4, 260.0, 0.22, 2.4, Some(back), 0.6, ParticleKind::Spark, true);
                    self.smoke(*pos, *color, 2, 14.0, 0.5, 0.02);
                }
                SimEvent::MuzzleFlash { pos, dir } => {
                    let pos = &(*pos + *dir * self.muzzle_reach);
                    // A lance of flame along the barrel and two short side sparks.
                    if !reduce_motion {
                        let mut s = self.piece(*pos, [255, 205, 110], 0.09, 36.0, ParticleKind::Star);
                        s.aspect = 1.0;
                        s.vel = *dir;
                        self.push_piece(s);
                    } else {
                        self.add_glow(*pos, [255, 214, 130], 10.0, 0.09);
                    }
                    self.burst(*pos, [255, 190, 90], 3, 340.0, 0.11, 5.0, Some(*dir), 0.14, ParticleKind::Spark, true);
                    self.burst(*pos, [255, 170, 80], 2, 120.0, 0.18, 1.6, Some(dir.perp()), 0.3, ParticleKind::Spark, true);
                    self.burst(*pos, [255, 170, 80], 1, 120.0, 0.18, 1.6, Some(-dir.perp()), 0.3, ParticleKind::Spark, true);
                }
                SimEvent::LaserBeamFx { start, end, color } => {
                    self.add_laser_beam(*start, *end, *color);
                }
                SimEvent::VortexSwirl { pos, time, radius } => {
                    let ang = time * 4.0;
                    let mut p = self.piece(*pos, [180, 140, 255], 0.4, 2.6, ParticleKind::Swirl);
                    p.vel = Vec2::new(ang.cos(), ang.sin()) * *radius;
                    p.aspect = 0.45;
                    p.spin = 1.4;
                    self.push_piece(p);
                }
                SimEvent::BoostFlame { pos, dir } => {
                    let back = -(*dir);
                    self.burst(*pos, [130, 220, 255], 2, 210.0, 0.16, 3.0, Some(back), 0.14, ParticleKind::Spark, true);
                    self.burst(*pos, [255, 140, 45], 2, 140.0, 0.28, 2.4, Some(back), 0.5, ParticleKind::Dot, true);
                    let f = self.piece(*pos, [255, 130, 40], 0.22, 7.0, ParticleKind::Flame);
                    self.push_piece(f.moving(back * 40.0));
                    if !reduce_motion && self.rng.gen_bool(0.25) {
                        self.smoke(*pos, [255, 150, 80], 1, 11.0, 0.55, 0.06);
                    }
                }
                SimEvent::StepDust { pos, dir } => {
                    let back = -(*dir);
                    let p = self.piece(*pos, DUST_RGB, 0.4, STEP_DUST_PX, ParticleKind::Smoke);
                    self.push_piece(p.moving(back * 40.0).lifted(2.0, 8.0, 0.0));
                }
                SimEvent::EliteAura { pos, color } => {
                    // Sent every step: only now and then, or the embers stack into columns.
                    if !self.rng.gen_bool(0.3) {
                        continue;
                    }
                    let off = self.rand_unit() * 18.0;
                    let p = self.piece(*pos + off, *color, 0.55, 2.0, ParticleKind::Dot);
                    self.push_piece(p.moving(off * 0.3).lifted(2.0, 26.0, 0.0));
                }
                SimEvent::RepulsorBlast {
                    pos,
                    stunned_positions,
                } => {
                    let ice = [150, 225, 255];
                    self.star(*pos, ice, 90.0, 0.16, 0.6);
                    self.add_ground_ring(*pos, ice, 220.0, 0.5, 0.0, true);
                    self.add_ground_ring(*pos, [215, 248, 255], 160.0, 0.44, 0.07, true);
                    let v = self.piece(*pos, ice, 0.36, 90.0, ParticleKind::Vortex);
                    self.push_piece(v);
                    let n = if reduce_motion { 10 } else { 20 };
                    self.swirl(*pos, ice, n, 30.0, 6.0, 0.9, 0.0, 0.45, 2.8, 0.0);
                    for sp in stunned_positions {
                        for _ in 0..3 {
                            let off = self.rand_unit() * 26.0;
                            self.arc(*sp - off, *sp + off, ice, 1.2, 0.34, 0.12);
                        }
                        self.star_later(*sp, ice, 24.0, 0.16, 0.12);
                    }
                }
                SimEvent::UltraFlash { pos, color, radius } => {
                    let r = (*radius).max(90.0);
                    self.star(*pos, *color, (r * 0.6).min(130.0), 0.22, 1.0);
                    self.fire(*pos, mix_rgb(*color, BLAST_RGB, 0.4), 2, 30.0, 0.4, 24.0, 0.0);
                    let pillar = self.piece(*pos, *color, 0.5, 38.0, ParticleKind::Pillar);
                    self.push_piece(pillar);
                    self.add_ground_ring(*pos, *color, *radius, 0.4, 0.0, true);
                    self.add_ground_ring(*pos, [255, 244, 210], *radius * 0.7, 0.36, 0.07, true);
                    self.add_ground_ring(*pos, *color, *radius * 0.4, 0.3, 0.12, true);
                    let n = if reduce_motion { 10 } else { 24 };
                    self.swirl(*pos, *color, n, 40.0, *radius / 40.0, 0.7, 30.0, 0.5, 3.0, 0.0);
                    self.push_shock(*pos, (*radius).max(200.0) * 1.2, 1.0, 0.5);
                }
                SimEvent::Popup {
                    pos,
                    text,
                    color,
                    big,
                } => {
                    self.add_popup(*pos, text.clone(), *color, *big);
                }
                SimEvent::Banner {
                    title,
                    subtitle,
                    color,
                    duration,
                } => {
                    self.push_banner(title.clone(), subtitle.clone(), *color, *duration);
                }
                SimEvent::ScreenFlashHit(s) => {
                    if !reduce_motion {
                        self.flashes.hit_flash = self.flashes.hit_flash.max(*s);
                    }
                }
                SimEvent::ScreenFlashUltra(s) => {
                    if !reduce_motion {
                        self.flashes.ultra_flash = self.flashes.ultra_flash.max(*s);
                    }
                }
                SimEvent::ScreenFlashBoost(s) => {
                    if !reduce_motion {
                        self.flashes.boost_pulse = self.flashes.boost_pulse.max(*s);
                    }
                }
                SimEvent::ScreenFlashDash(s) => {
                    if !reduce_motion {
                        self.flashes.dash_pulse = self.flashes.dash_pulse.max(*s);
                    }
                }
                SimEvent::Audio { .. }
                | SimEvent::AudioCue(_)
                | SimEvent::WaveCleared(_)
                | SimEvent::BossRewardOpened
                | SimEvent::MutationDraftOpened
                | SimEvent::ObjectiveCompleted { .. }
                | SimEvent::ArenaPulse { .. }
                | SimEvent::GameOver => {}
            }
        }
    }

    fn star_later(&mut self, pos: Vec2, color: [u8; 3], radius: f32, life: f32, delay: f32) {
        if self.calm {
            return;
        }
        let mut p = self.piece(pos, color, life, radius, ParticleKind::Star);
        p.aspect = 0.5;
        p.angle = self.rng.gen_range(0.0..TAU);
        self.push_piece(p.after(delay));
    }

    fn run_cue(&mut self, cue: Cue) {
        match cue {
            Cue::BossChain { pos, color } => self.boss_chain_blast(pos, color),
            Cue::BossClimax { pos, color } => self.boss_climax(pos, color),
            Cue::SignaturePulse { pos, color } => {
                self.star(pos, mix_rgb(color, [255, 255, 255], 0.3), 100.0, 0.2, 0.8);
                self.fire(pos, color, 4, 34.0, 0.45, 24.0, 0.0);
                self.add_ground_ring(pos, color, 120.0, 0.45, 0.0, true);
                self.add_ground_ring(pos, color, 80.0, 0.38, 0.07, true);
                let n = if self.calm { 9 } else { 18 };
                self.spray(pos, color, n, 280.0, 0.5, 2.6, 0.0);
                self.scorch(pos, color, 70.0, 2.4);
                self.push_shock(pos, 180.0, 0.6, 0.4);
            }
            Cue::EvolutionBurst { pos, color } => {
                self.star(pos, [255, 232, 160], 96.0, 0.3, 1.0);
                self.fire(pos, mix_rgb(color, GOLD, 0.6), 2, 28.0, 0.4, 14.0, 0.0);
                self.add_ground_ring(pos, GOLD, 90.0, 0.46, 0.0, true);
                let n = if self.calm { 12 } else { 24 };
                self.spray(pos, [255, 224, 130], n, 240.0, 0.6, 2.4, 0.0);
                self.push_shock(pos, 150.0, 0.5, 0.45);
            }
        }
    }

    pub fn tick(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.flashes.tick(dt);

        if let Some(front) = self.banners.front_mut() {
            front.elapsed += dt;
            if front.elapsed >= front.duration {
                self.banners.pop_front();
            }
        }

        let mut si = 0;
        while si < self.scheduled.len() {
            self.scheduled[si].at -= dt;
            if self.scheduled[si].at <= 0.0 {
                let cue = self.scheduled.swap_remove(si).cue;
                self.run_cue(cue);
            } else {
                si += 1;
            }
        }

        for s in &mut self.shocks {
            s.age += dt;
        }
        self.shocks.retain(|s| s.age < s.ttl);

        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.life -= dt;
            if p.life <= 0.0 {
                self.particles.swap_remove(i);
                continue;
            }
            let moves = matches!(
                p.kind,
                ParticleKind::Dot
                    | ParticleKind::Spark
                    | ParticleKind::Shard
                    | ParticleKind::Fireball
                    | ParticleKind::Smoke
                    | ParticleKind::Flame
                    | ParticleKind::Star
            );
            // Delayed pieces wait where they were born.
            if moves && p.life <= p.max_life - p.delay {
                // A muzzle star keeps `vel` as its barrel heading only.
                if p.kind != ParticleKind::Star {
                    p.pos += p.vel * dt;
                }
                if p.decay {
                    p.vel *= (1.0 - 2.6 * dt).max(0.0);
                }
                p.angle += p.spin * dt;
                p.z += p.vz * dt;
                p.vz -= p.gravity * dt;
                if p.gravity > 0.0 && p.z < 0.0 {
                    // Bounce on the floor, losing most of the energy.
                    p.z = 0.0;
                    p.vz *= -0.35;
                    p.vel *= 0.55;
                    p.spin *= 0.4;
                }
            }
            i += 1;
        }

        let mdt = dt.min(0.05);
        let drag = (1.0 - MOTE_DRAG * mdt).max(0.0);
        let mut mi = 0;
        while mi < self.motes.len() {
            let m = &mut self.motes[mi];
            m.life -= dt;
            if m.life <= 0.0 {
                self.motes.swap_remove(mi);
                continue;
            }
            m.pos += m.vel * mdt;
            m.vel *= drag;
            mi += 1;
        }

        let mut pi = 0;
        while pi < self.popups.len() {
            let pop = &mut self.popups[pi];
            pop.life -= dt;
            if pop.life <= 0.0 {
                self.popups.swap_remove(pi);
                continue;
            }
            pop.pos += pop.vel * dt;
            pop.vel.y -= 55.0 * dt;
            pop.vel.x *= (1.0 - 2.2 * dt).max(0.0);
            pi += 1;
        }

        let mut ti = 0;
        while ti < self.tether_beams.len() {
            self.tether_beams[ti].life -= dt;
            if self.tether_beams[ti].life <= 0.0 {
                self.tether_beams.swap_remove(ti);
            } else {
                ti += 1;
            }
        }
    }

    /// Burn marks lie on the floor, so they are drawn before any actor.
    pub fn draw_floor(
        &self,
        alpha_batch: &mut SdfBatch,
        cam_world: Vec2,
        view_w: f32,
        view_h: f32,
        shake: Vec2,
    ) {
        for p in &self.particles {
            if p.kind != ParticleKind::Scorch || p.life > p.max_life - p.delay {
                continue;
            }
            let (sx, sy) = to_iso_cam(p.pos, cam_world, view_w, view_h, shake);
            let cull = p.size + 32.0;
            if sx < -cull || sx > view_w + cull || sy < -cull || sy > view_h + cull {
                continue;
            }
            let prog = 1.0 - (p.life / (p.max_life - p.delay).max(0.01)).clamp(0.0, 1.0);
            alpha_batch.scorch([sx, sy], p.size, prog, 1.0, p.seed, linear_rgba_f(p.color, 1.0, 1.2));
        }
    }

    pub fn draw_world(
        &self,
        alpha_batch: &mut SdfBatch,
        add_batch: &mut SdfBatch,
        t: f32,
        cam_world: Vec2,
        view_w: f32,
        view_h: f32,
        shake: Vec2,
    ) {
        let screen = |at: Vec2| to_iso_cam(at, cam_world, view_w, view_h, shake);
        // Reduced motion freezes every material's inner movement.
        let time = if self.calm { 0.0 } else { t };
        let mut comets = 0;

        self.draw_dash(add_batch, t, time, &screen);

        let by_ship = |p: &Particle| {
            matches!(
                p.kind,
                ParticleKind::Star
                    | ParticleKind::Fireball
                    | ParticleKind::Glow
                    | ParticleKind::Ring
                    | ParticleKind::Pillar
            ) && self.hero.is_some_and(|h| (p.pos - h).length_squared() < HERO_REACH * HERO_REACH)
        };
        let stacked = self
            .particles
            .iter()
            .filter(|p| p.life <= p.max_life - p.delay && by_ship(p))
            .count();
        // Additive light adds up, so each piece of a stack is turned down.
        let dim = (HERO_FULL as f32 / stacked.max(1) as f32).clamp(0.35, 1.0);

        for p in &self.particles {
            if p.life > p.max_life - p.delay {
                continue;
            }
            let (sx, floor_y) = screen(p.pos);
            let sy = floor_y + p.z;
            let reach = match p.kind {
                ParticleKind::Arc | ParticleKind::Beam => p.vel.length(),
                ParticleKind::Swirl => p.vel.length() * p.aspect.max(1.0) + p.vz,
                ParticleKind::Pillar => p.size * 7.0,
                _ => p.size * 3.5,
            };
            let cull = reach + 32.0;
            if sx < -cull || sx > view_w + cull || sy < -cull || sy > view_h + cull {
                continue;
            }
            let ttl = (p.max_life - p.delay).max(0.01);
            let frac = (p.life / ttl).clamp(0.0, 1.0);
            let prog = 1.0 - frac;
            let k = if dim < 1.0 && by_ship(p) { dim } else { 1.0 };
            let col = |alpha: f32, hdr: f32| linear_rgba_f(p.color, alpha * k, hdr);
            match p.kind {
                ParticleKind::Dot | ParticleKind::Spark => {
                    let spark = p.kind == ParticleKind::Spark;
                    // The wake follows the path just travelled, height included.
                    // Flat motes are engine wakes: a longer tail melts them into a ribbon.
                    let lag = if spark {
                        0.075
                    } else if p.vz == 0.0 && p.gravity == 0.0 {
                        0.17
                    } else {
                        0.05
                    };
                    let (tx, ty) = screen(p.pos - p.vel * lag);
                    let (mut tx, mut ty) = (tx, ty + p.z - p.vz * lag);
                    let (dx, dy) = (tx - sx, ty - sy);
                    let len = (dx * dx + dy * dy).sqrt();
                    let min_len = p.size * if spark { 3.2 } else { 1.6 };
                    if len < min_len {
                        let (ux, uy) = if len > 0.1 { (dx / len, dy / len) } else { (0.0, -1.0) };
                        (tx, ty) = (sx + ux * min_len, sy + uy * min_len);
                    }
                    let a = (frac * 1.8).min(1.0);
                    comets += 1;
                    if comets > COMET_BUDGET {
                        add_batch.line(sx, sy, tx, ty, p.size * 0.7 * a, col(a * 0.8, 1.3));
                    } else if spark {
                        add_batch.comet([sx, sy], [tx, ty], p.size * (0.7 + 0.5 * frac), CometStyle::Spark, time, p.seed, col(a, 1.2));
                    } else {
                        add_batch.comet([sx, sy], [tx, ty], p.size * (0.55 + 0.45 * frac), CometStyle::Friendly, time, p.seed, col(a * 0.9, 1.0));
                    }
                }
                ParticleKind::Fireball => {
                    add_batch.fireball([sx, sy], p.size, prog, p.seed, col(0.8 * (frac * 3.0).min(1.0), 0.85));
                }
                ParticleKind::Smoke => {
                    // Real smoke covers what is behind it, but stays thin enough to read shots through.
                    alpha_batch.smoke([sx, sy], p.size * (0.6 + 0.8 * prog), prog, p.seed, col(if p.size == STEP_DUST_PX { 0.16 } else { 0.5 }, 0.8));
                }
                ParticleKind::Scorch => {}
                ParticleKind::Shard => {
                    draw_shard(add_batch, p, [sx, sy], (frac * 2.2).min(1.0), self.calm);
                }
                ParticleKind::Star => {
                    // A muzzle star points along its barrel; others keep their own roll.
                    let rot = if p.vel.length_squared() > 1e-6 {
                        let (hx, hy) = screen(p.pos + p.vel * 20.0);
                        -(hy - floor_y).atan2(hx - sx)
                    } else {
                        p.angle
                    };
                    add_batch.star_flash([sx, sy], p.size * (0.7 + 0.5 * prog), prog * 0.85, rot, p.aspect, col(1.0, 1.15));
                }
                ParticleKind::Bubble => {
                    add_batch.bubble([sx, sy], p.size * (0.92 + 0.12 * prog), 1.0, frac, p.angle, time, col(frac.sqrt(), 1.1));
                }
                ParticleKind::Arc => {
                    let (ex, ey) = screen(p.pos + p.vel);
                    add_batch.lightning([sx, sy], [ex, ey], p.size, if self.calm { prog * 0.6 } else { prog }, time, p.seed, col(1.0, 1.1));
                }
                ParticleKind::Beam => {
                    let (ex, ey) = screen(p.pos + p.vel);
                    add_batch.energy_beam([sx, sy], [ex, ey], p.size * (0.35 + 0.65 * frac), (frac * 1.6).min(1.0), time, p.seed, col(0.85, 0.95));
                }
                ParticleKind::Swirl => {
                    let at = |q: f32| {
                        let radius = 1.0 + (p.aspect - 1.0) * q * q;
                        let (sin, cos) = (p.spin * q).sin_cos();
                        let off = Vec2::new(
                            p.vel.x * cos - p.vel.y * sin,
                            p.vel.x * sin + p.vel.y * cos,
                        );
                        let (x, y) = screen(p.pos + off * radius);
                        [x, y + p.z + p.vz * q]
                    };
                    let a = (prog * 8.0).min(1.0) * (frac * 4.0).min(1.0);
                    comets += 1;
                    if comets <= COMET_BUDGET {
                        add_batch.comet(at(prog), at((prog - 0.17).max(0.0)), p.size, CometStyle::Friendly, time, p.seed, col(a, 1.1));
                    } else {
                        let (head, tail) = (at(prog), at((prog - 0.1).max(0.0)));
                        add_batch.line(head[0], head[1], tail[0], tail[1], p.size, col(a * 0.8, 1.3));
                    }
                }
                ParticleKind::Vortex => {
                    // Winds tighter as it closes.
                    let a = (prog * 6.0).min(1.0) * (frac * 3.0).min(1.0);
                    add_batch.vortex([sx, sy], p.size * (1.0 - 0.6 * prog), 5.0, time, col(a, 1.1));
                }
                ParticleKind::Sigil => {
                    let a = (prog * 7.0).min(1.0) * (frac * 4.0).min(1.0);
                    let grow = 0.7 + 0.3 * ease_out_cubic(prog * 4.0);
                    add_batch.sigil([sx, sy], p.size * grow, prog / p.spin.max(0.3) * 1.15, true, time, col(a, 1.0));
                }
                ParticleKind::Pillar => {
                    let a = (prog * 6.0).min(1.0) * (frac * 2.5).min(1.0);
                    add_batch.light_pillar([sx, sy], p.size, p.size * 5.5 * ease_out_cubic(prog * 3.0), time, p.seed, col(a, 1.0));
                }
                ParticleKind::Flame => {
                    let s = (frac * 1.5).min(1.0);
                    add_batch.flame([sx, sy - p.size * 0.5], p.size * (0.6 + 0.4 * frac), p.size * 2.4 * (0.5 + 0.5 * frac), s, time, p.seed, col(0.9, 1.0));
                }
                ParticleKind::Glow => {
                    let r = p.size * (0.65 + 0.45 * prog);
                    add_batch.glow(sx, sy, r, 2.0, col(frac * frac * 0.6, 1.2));
                }
                ParticleKind::Ring => {
                    let k = ease_out_cubic(if p.grow { prog } else { frac });
                    let rx = (p.size * (0.15 + 0.85 * k)).max(1.0);
                    // Keep the front a few pixels wide whatever the radius.
                    let thick = (5.0 / rx).clamp(0.022, 0.12);
                    add_batch.blast_ring([sx, sy], rx, prog * 0.82, thick, p.seed, col(0.72, 1.0));
                }
            }
        }

        // Enemy dissolve motes leave as short sparks.
        for m in &self.motes {
            let (sx, sy) = screen(m.pos);
            let cull = m.radius + 24.0;
            if sx < -cull || sx > view_w + cull || sy < -cull || sy > view_h + cull {
                continue;
            }
            let frac = (m.life / m.max_life).clamp(0.0, 1.0);
            let (tx, ty) = screen(m.pos - m.vel * 0.07);
            comets += 1;
            let color = linear_rgba_f(m.color, frac, 1.1);
            if comets <= COMET_BUDGET {
                add_batch.comet([sx, sy], [tx, ty], m.radius * 0.7, CometStyle::Spark, time, hash01(m.max_life.to_bits()), color);
            } else {
                add_batch.line(sx, sy, tx, ty, m.radius * 0.5 * frac, color);
            }
        }

        // Support and mender tethers: a flowing beam wrapped in a live arc.
        for beam in &self.tether_beams {
            let frac = (beam.life / beam.max_life.max(0.01)).clamp(0.0, 1.0);
            let (x0, y0) = screen(beam.from);
            let (x1, y1) = screen(beam.to);
            let seed = hash01(beam.from.x.to_bits() ^ beam.to.y.to_bits());
            add_batch.energy_beam([x0, y0], [x1, y1], 2.0 + 2.0 * frac, frac.sqrt(), time, seed, linear_rgba_f(beam.color, 0.75, 0.9));
            add_batch.lightning([x0, y0], [x1, y1], 1.5, (1.0 - frac) * 0.6, time, seed, linear_rgba_f(beam.color, frac, 1.1));
        }
    }

    /// The dash leaves a tapered ribbon of energy: one wide comet and two fine strands.
    fn draw_dash(
        &self,
        add_batch: &mut SdfBatch,
        t: f32,
        time: f32,
        screen: &impl Fn(Vec2) -> (f32, f32),
    ) {
        let mut live = self
            .afterimages
            .iter()
            .filter(|s| (0.0..DASH_FADE_S).contains(&(t - s.born)));
        let Some(oldest) = live.next() else {
            return;
        };
        let newest = live.next_back().unwrap_or(oldest);
        let frac = 1.0 - (t - newest.born).max(0.0) / DASH_FADE_S;
        let tail_frac = 1.0 - (t - oldest.born).max(0.0) / DASH_FADE_S;
        let tail = oldest.pos - newest.dir * (30.0 * tail_frac);
        let side = newest.dir.perp();
        let strands = [(0.0, 11.0, 1.0, CometStyle::Friendly), (9.0, 2.6, 0.8, CometStyle::Spark), (-10.0, 2.2, 0.65, CometStyle::Spark)];
        for (i, (offset, radius, length, style)) in strands.into_iter().enumerate() {
            let head = newest.pos + side * offset;
            let end = head + (tail + side * offset - head) * length;
            let (hx, hy) = screen(head);
            let (ex, ey) = screen(end);
            add_batch.comet([hx, hy], [ex, ey], radius * (0.35 + 0.65 * frac), style, time, i as f32 * 0.31, linear_rgba_f(newest.color, frac * 0.85, 1.1));
        }
    }

    pub fn draw_popups(
        &self,
        text_batch: &mut TextBatch,
        scale: f32,
        cam_world: Vec2,
        view_w: f32,
        view_h: f32,
        shake: Vec2,
    ) {
        for pop in &self.popups {
            let frac = (pop.life / pop.max_life).clamp(0.0, 1.0);
            let alpha = (frac * 1.4).min(1.0);
            let age = pop.max_life - pop.life;
            let (sx, sy) = to_iso_cam(pop.pos, cam_world, view_w, view_h, shake);
            let font = if pop.big { FontId::Head } else { FontId::Bold };
            let base_px = if pop.big { 18.0 } else { 14.0 };
            // Pop-in: back-out overshoot from 40% size over the first 0.14 s, then a bump per merged hit.
            let x = (age / 0.14).clamp(0.0, 1.0);
            let c1 = 1.701_58_f32;
            let c3 = c1 + 1.0;
            let back = 1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2);
            let pop_scale = (0.4 + 0.6 * back) * (1.0 + (pop.merged as f32 * 0.12).min(0.6));
            let px = ui_scaled_font_px(base_px, scale, base_px * 0.85, base_px * 1.5) * pop_scale;
            let mut y = sy + 14.0 + pop.lift;
            if pop.value.is_none() {
                let hero = self.hero.map(|h| {
                    let (x, y) = to_iso_cam(h, cam_world, view_w, view_h, shake);
                    [x, y]
                });
                // The wave banner sits from about 0.72 of the height up.
                let ceiling = (!self.banners.is_empty()).then(|| view_h * 0.72 - 58.0 * scale);
                y = callout_y([sx, y], pop.lift, hero, ceiling);
            }
            text_batch.draw_hdr(
                pop.text.as_str(),
                font,
                px,
                sx,
                y,
                AlignX::Center,
                AlignY::Center,
                pop.color,
                alpha,
                true,
            );
        }
    }
}

/// Screen height (y up) for a worded callout: one that would cover the ship drops under it,
/// and none climbs into the banner above `ceiling`.
pub fn callout_y([x, y]: [f32; 2], lift: f32, hero: Option<[f32; 2]>, ceiling: Option<f32>) -> f32 {
    let y = match hero {
        Some([hx, hy]) if (x - hx).abs() < 120.0 && y > hy - 36.0 && y < hy + 64.0 => {
            hy - 44.0 - lift
        }
        _ => y,
    };
    ceiling.map_or(y, |top| y.min(top))
}

/// Exponential ease-out cubic for cards/banners.
#[inline]
pub fn ease_out_cubic(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// A lit shard: two faces that trade brightness as it tumbles, with a bright leading edge.
fn draw_shard(batch: &mut SdfBatch, p: &Particle, at: [f32; 2], alpha: f32, calm: bool) {
    let (sin, cos) = p.angle.sin_cos();
    let s = p.size;
    let v = |along: f32, across: f32| {
        [
            at[0] + (cos * along - sin * across) * s,
            at[1] + (sin * along + cos * across) * s,
        ]
    };
    let (tip, left, back, right) = (v(1.5, 0.1), v(-0.1, 0.75), v(-1.0, -0.15), v(0.25, -0.5));
    // Light comes from the upper left.
    let lit = 0.5 + 0.5 * (p.angle * 1.7 + p.seed * TAU - 2.3).cos();
    let face = |k: f32| linear_rgba_f(p.color, alpha * (0.18 + 0.75 * k), 1.0);
    batch.triangle(tip, left, back, face(lit));
    batch.triangle(tip, back, right, face((1.0 - lit) * 0.55));
    let edge = linear_rgba_f(mix_rgb(p.color, [255, 255, 255], 0.55), alpha, 1.2);
    batch.line(tip[0], tip[1], left[0], left[1], 1.2, edge);
    if !calm && lit > 0.93 {
        batch.star_flash(tip, s * 1.6, 0.2, 0.0, 0.2, linear_rgba_f(p.color, alpha * 0.8, 1.1));
    }
}
