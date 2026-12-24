use crate::sim::math::Vec2;

#[derive(Debug, Clone)]
pub struct Trap {
    pub pos: Vec2,
    pub radius: f32,
    pub damage: i32,
    pub ttl: f32,
    pub armed_delay: f32,
    pub kind: String,
    pub t: f32,
    pub landed: bool,
    pub source: String,
}

impl Trap {
    pub fn new(
        pos: Vec2,
        radius: f32,
        damage: i32,
        ttl: f32,
        armed_delay: f32,
        kind: &str,
    ) -> Self {
        Self {
            pos,
            radius,
            damage,
            ttl,
            armed_delay,
            kind: kind.to_string(),
            t: 0.0,
            landed: false,
            source: String::new(),
        }
    }

    pub fn with_source(mut self, source: &str) -> Self {
        self.source = source.to_string();
        self
    }
}

#[derive(Debug, Clone)]
pub struct LaserBeam {
    pub id: u64,
    pub start: Vec2,
    pub end: Vec2,
    pub damage: i32,
    pub thickness: f32,
    pub ttl: f32,
    pub warn: f32,
    pub t: f32,
    pub color: [u8; 3],
    pub owner: String,
    pub hit_done: bool,
    pub source: String,
}

impl LaserBeam {
    pub fn new(
        start: Vec2,
        end: Vec2,
        damage: i32,
        thickness: f32,
        ttl: f32,
        warn: f32,
        color: [u8; 3],
        owner: &str,
    ) -> Self {
        Self {
            id: 0,
            start,
            end,
            damage,
            thickness,
            ttl,
            warn,
            t: 0.0,
            color,
            owner: owner.to_string(),
            hit_done: false,
            source: String::new(),
        }
    }

    pub fn with_id(mut self, id: u64) -> Self {
        self.id = id;
        self
    }

    pub fn with_source(mut self, source: &str) -> Self {
        self.source = source.to_string();
        self
    }
}

#[derive(Debug, Clone)]
pub struct ThunderLine {
    pub start: Vec2,
    pub end: Vec2,
    pub damage: i32,
    pub thickness: f32,
    pub ttl: f32,
    pub warn: f32,
    pub warning_start: f32,
    pub t: f32,
    pub color: [u8; 3],
    pub owner: String,
    pub hit_done: bool,
    pub source: String,
}

impl ThunderLine {
    pub fn new(
        start: Vec2,
        end: Vec2,
        damage: i32,
        thickness: f32,
        ttl: f32,
        warn: f32,
        color: [u8; 3],
        owner: &str,
    ) -> Self {
        Self {
            start,
            end,
            damage,
            thickness,
            ttl,
            warn,
            warning_start: 0.0,
            t: 0.0,
            color,
            owner: owner.to_string(),
            hit_done: false,
            source: String::new(),
        }
    }

    pub fn with_source(mut self, source: &str) -> Self {
        self.source = source.to_string();
        self
    }

    pub fn with_warning_start(mut self, start: f32) -> Self {
        self.warning_start = start.clamp(0.0, self.warn);
        self
    }
}

/// Ocular Abyss: movement-only containment ring that tightens player space while
/// allowing all player shots, beams, mortars, and Ultras to pass unobstructed.
/// It never pulls anyone in, and a dash breaks out of it.
#[derive(Debug, Clone)]
pub struct ArenaCage {
    pub owner_id: u64,
    pub source: String,
    pub center: Vec2,
    pub start_radius: f32,
    pub target_radius: f32,
    pub current_radius: f32,
    pub warn_total: f32,
    pub warn_left: f32,
    pub ttl: f32,
    /// Set once the player was outside, or dashed through the wall. The cage then ignores them.
    pub escaped: bool,
}

/// Ocular Abyss: telegraphed radial void meteor strike inside/around the cage.
#[derive(Debug, Clone)]
pub struct BossMeteor {
    pub owner_id: u64,
    pub source: String,
    pub pos: Vec2,
    pub radius: f32,
    pub damage: i32,
    pub warn_total: f32,
    pub warn_left: f32,
    pub color: [u8; 3],
}

/// Radius a ground shockwave starts from.
pub const SHOCK_RING_START: f32 = 24.0;

/// Ground shockwave: a ring that expands from an impact and hits only as its front passes.
/// The player dashes through the front or outruns it past `max_radius`.
#[derive(Debug, Clone)]
pub struct ShockRing {
    pub owner_id: u64,
    pub source: String,
    pub center: Vec2,
    pub radius: f32,
    pub speed: f32,
    pub max_radius: f32,
    /// Thickness of the damaging front.
    pub band: f32,
    pub damage: i32,
    /// Seconds until the ring starts to expand.
    pub delay: f32,
    pub color: [u8; 3],
    pub hit_done: bool,
}

impl ShockRing {
    pub fn new(owner_id: u64, source: &str, center: Vec2, max_radius: f32, damage: i32) -> Self {
        Self {
            owner_id,
            source: source.to_string(),
            center,
            radius: SHOCK_RING_START,
            speed: 230.0,
            max_radius,
            band: 20.0,
            damage,
            delay: 0.0,
            color: [255, 150, 80],
            hit_done: false,
        }
    }

    pub fn with_delay(mut self, delay: f32) -> Self {
        self.delay = delay;
        self
    }

    pub fn with_speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }

    pub fn with_color(mut self, color: [u8; 3]) -> Self {
        self.color = color;
        self
    }

    /// Damage the front deals now: full close to the blow, fading to under half at full reach.
    pub fn front_damage(&self) -> i32 {
        const FULL_UNTIL: f32 = 110.0;
        const AT_REACH: f32 = 0.4;
        let span = (self.max_radius - FULL_UNTIL).max(1.0);
        let far = ((self.radius - FULL_UNTIL) / span).clamp(0.0, 1.0);
        ((self.damage as f32 * (1.0 - far * (1.0 - AT_REACH))).round() as i32).max(1)
    }

    /// True while the front overlaps a circle at `pos`.
    pub fn front_touches(&self, pos: Vec2, radius: f32) -> bool {
        self.delay <= 0.0
            && ((pos - self.center).length() - self.radius).abs() <= self.band * 0.5 + radius
    }
}

/// Origin Nexus: floating crystal spear hovering on an arc -> crisp lock rail -> launch.
#[derive(Debug, Clone)]
pub struct PhalanxSpear {
    pub id: u64,
    pub owner_id: u64,
    pub source: String,
    pub pos: Vec2,
    pub dir: Vec2,
    pub orbit_offset: Vec2,
    pub stage_delay: f32,
    pub lock_total: f32,
    pub lock_left: f32,
    pub speed: f32,
    pub damage: i32,
    pub embed_as_stake: bool,
    pub stake_target: Vec2,
    pub launched: bool,
    pub ttl: f32,
}

/// Prisma Overlord: destructible hovering prism crystal that refracts beams into 3 lanes.
#[derive(Debug, Clone)]
pub struct RefractionNode {
    pub id: u64,
    pub owner_id: u64,
    pub source: String,
    pub pos: Vec2,
    pub target_pos: Vec2,
    pub hp: i32,
    pub max_hp: i32,
    pub radius: f32,
    pub ttl: f32,
    pub active_angles_deg: [f32; 3],
    pub fire_cd: f32,
    pub fired_beams: bool,
}

/// Eclipse Archon: Totality black-hole pull + rotating bright Safe-Corona wedge.
#[derive(Debug, Clone)]
pub struct GravityField {
    pub owner_id: u64,
    pub source: String,
    pub center: Vec2,
    pub pull_strength: f32,
    pub safe_angle_rad: f32,
    pub safe_half_arc_rad: f32,
    pub angular_vel_rad_s: f32,
    pub warn_total: f32,
    pub warn_left: f32,
    pub ttl: f32,
    pub outer_damage: i32,
    pub pulse_cd: f32,
}

/// Player Tier-3 Ultra: Glintstone-style sweeping crescent energy wave.
#[derive(Debug, Clone)]
pub struct UltraWave {
    pub pos: Vec2,
    pub dir: Vec2,
    pub speed: f32,
    pub half_width: f32,
    pub damage: i32,
    pub boss_damage_frac: f32,
    pub ttl: f32,
    pub max_ttl: f32,
    pub hit_ids: Vec<u64>,
}

/// Delayed elite splitter spawn so splitlings never cause frame-0 contact damage.
#[derive(Debug, Clone)]
pub struct PendingSplit {
    pub pos: Vec2,
    pub offsets: [Vec2; 2],
    pub behavior: String,
    pub hp: i32,
    pub speed: f32,
    pub attack_mult: f32,
    pub delay_left: f32,
    pub total_delay: f32,
}
