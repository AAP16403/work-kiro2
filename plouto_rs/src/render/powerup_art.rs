use std::f32::consts::{PI, TAU};

use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::vfx::CometStyle;
use crate::render::text::{AlignX, AlignY, FontId, TextBatch};
use crate::sim::config::{powerup_color, ISO_SCALE_X, ISO_SCALE_Y};
use crate::sim::math::{to_iso_cam, Vec2};
use crate::sim::powerup::is_rare_powerup;
use crate::ui::theme::ui_scaled_font_px;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerupTier {
    Core,
    Tactical,
    Rare,
}

#[derive(Debug, Clone, Copy)]
pub struct PowerupMeta {
    pub key: &'static str,
    pub name: &'static str,
    pub short_code: &'static str,
    pub category: &'static str,
    pub tier: PowerupTier,
    pub what: &'static str,
    pub deal: &'static str,
    pub lore: &'static str,
}

pub const POWERUP_CATALOG: &[PowerupMeta] = &[
    PowerupMeta {
        key: "heal",
        name: "Repair Core",
        short_code: "HP+",
        category: "Vital",
        tier: PowerupTier::Core,
        what: "Restores missing hull integrity immediately on pickup.",
        deal: "Keep scanning waves whenever hull drops below half.",
        lore: "Nanite solder capsule jettisoned from foundry drones.",
    },
    PowerupMeta {
        key: "shield",
        name: "Aegis Shell",
        short_code: "SHD",
        category: "Defense",
        tier: PowerupTier::Core,
        what: "Adds absorptive barrier layers over your hull.",
        deal: "Absorbs incoming hits cleanly before hull damage starts.",
        lore: "Layered hard-light plating tuned to ship capacitance.",
    },
    PowerupMeta {
        key: "damage",
        name: "Damage Surge",
        short_code: "DMG",
        category: "Offense",
        tier: PowerupTier::Core,
        what: "+20% damage. Grab more for +35% (II) and +50% (III).",
        deal: "Each repeat adds 12 s, up to 24 s. Grab the next one before it ends.",
        lore: "Unshielded accelerator coils swapped into the breech.",
    },
    PowerupMeta {
        key: "speed",
        name: "Speed Surge",
        short_code: "SPD",
        category: "Mobility",
        tier: PowerupTier::Core,
        what: "+15% move speed. Grab more for +25% (II) and +35% (III).",
        deal: "Each repeat adds 12 s, up to 24 s. Use it to outrun chargers.",
        lore: "Vectored ion vernier nozzles calibrated for tight arcs.",
    },
    PowerupMeta {
        key: "firerate",
        name: "Fire Surge",
        short_code: "ROF",
        category: "Offense",
        tier: PowerupTier::Core,
        what: "+20% fire speed. Grab more for +35% (II) and +50% (III).",
        deal: "Each repeat adds 12 s, up to 24 s. Heavy guns keep a minimum reload.",
        lore: "Magnetic autoloader rails overclocked past spec.",
    },
    PowerupMeta {
        key: "boost",
        name: "Infinite Fuel",
        short_code: "BST",
        category: "Mobility",
        tier: PowerupTier::Tactical,
        what: "Refills Boost, grants infinite Boost for 6 seconds, and restores up to 20 shield.",
        deal: "Use the overdrive window to cross danger or escape a crowded lane. Repeats add time, up to double.",
        lore: "Zero-point deuterium cell burning cold white-amber.",
    },
    PowerupMeta {
        key: "weapon",
        name: "Weapon Pod",
        short_code: "WPN",
        category: "Arsenal",
        tier: PowerupTier::Tactical,
        what: "Equips a timed special weapon in place of your gun.",
        deal: "Same weapon again: MK II to V (+12% damage each), up to double time.",
        lore: "Drop-rigged ordnance crate unlocked at proximity.",
    },
    PowerupMeta {
        key: "drone",
        name: "Wingman Drone",
        short_code: "DRN",
        category: "Companion",
        tier: PowerupTier::Tactical,
        what: "Deploys an autonomous orbiting escort that auto-fires.",
        deal: "Doubles pressure on flankers while you focus dodging. Repeats add time, up to double.",
        lore: "Semi-sentient patrol micro-craft slaved to your transponder.",
    },
    PowerupMeta {
        key: "magnet",
        name: "Gravity Magnet",
        short_code: "MAG",
        category: "Utility",
        tier: PowerupTier::Tactical,
        what: "Expands pickup pull radius and acceleration cleanly.",
        deal: "Vacuum drops across wide arenas without detouring. Repeats add time, up to double.",
        lore: "Attractive graviton loop focusing stray salvage.",
    },
    PowerupMeta {
        key: "ricochet",
        name: "Ricochet Lens",
        short_code: "RIC",
        category: "Projectile",
        tier: PowerupTier::Tactical,
        what: "Shots bounce off arena bounds and strike fresh targets.",
        deal: "Deadly inside tight corridors, Diamond apexes, and swarms. Repeats add time, up to double.",
        lore: "Phase-reflective muzzle prism bending kinetic slugs.",
    },
    PowerupMeta {
        key: "homing",
        name: "Seeker Lock",
        short_code: "HOM",
        category: "Projectile",
        tier: PowerupTier::Tactical,
        what: "Bends outgoing projectiles smoothly toward nearby foes.",
        deal: "Converts spray weapons into relentless pursuit swarms. Repeats add time, up to double.",
        lore: "Micro-gyroscopic guidance firmware flashed live.",
    },
    PowerupMeta {
        key: "chain",
        name: "Arc Coil",
        short_code: "ARC",
        category: "Elemental",
        tier: PowerupTier::Tactical,
        what: "Discharges high-voltage lightning between clustered foes.",
        deal: "Melts egg sacs and swarm packs in chain reactions. Repeats add time, up to double.",
        lore: "Capacitor totem salvaged from Thunder-class cruisers.",
    },
    PowerupMeta {
        key: "repulsor",
        name: "Pulse Repulsor",
        short_code: "REP",
        category: "Defense",
        tier: PowerupTier::Tactical,
        what: "Stores periodic radial shockwaves that blast enemies back.",
        deal: "Breaks surround traps and buys breathing room on cooldown.",
        lore: "Omnidirectional grav-thumper originally fitted on tugs.",
    },
    PowerupMeta {
        key: "laser",
        name: "Ion Beam",
        short_code: "LSR",
        category: "Rare Tech",
        tier: PowerupTier::Rare,
        what: "Fires broad piercing beam pulses on a dedicated quick cooldown for a short pickup window.",
        deal: "Cuts cleanly through lined-up mobs and shields alike. Repeats add time, up to double.",
        lore: "Focusing crystal borrowed from orbital cutters.",
    },
    PowerupMeta {
        key: "vortex",
        name: "Singularity",
        short_code: "VTX",
        category: "Rare Tech",
        tier: PowerupTier::Rare,
        what: "Surrounds your craft with a wide damaging gravity well for a short pickup window.",
        deal: "Shreds swarms that try to hug your hull mid-kite. Repeats add time, up to double.",
        lore: "Contained micro-singularity stabilized by magnetic rings.",
    },
    PowerupMeta {
        key: "time_slow",
        name: "Chrono Field",
        short_code: "CHR",
        category: "Rare Tech",
        tier: PowerupTier::Rare,
        what: "Dilates enemy movement and projectile speeds temporarily.",
        deal: "Turn bullet-hell boss barrages into crisp dodging lanes. Repeats add time, up to double.",
        lore: "Tachyon brake core warping local reference frames.",
    },
    PowerupMeta {
        key: "ultra",
        name: "Nova Charge",
        short_code: "ULT",
        category: "Ultimate",
        tier: PowerupTier::Rare,
        what: "Grants an Ultra charge ready for devastating bursts.",
        deal: "Hold or tap Ultra at boss phases and panic swarms.",
        lore: "Prismatic singularity core humming at super-critical load.",
    },
    PowerupMeta {
        key: "nova",
        name: "Nova Bomb",
        short_code: "NOVA",
        category: "Ultimate",
        tier: PowerupTier::Rare,
        what: "Blasts every foe around you and erases all enemy shots.",
        deal: "Fires the moment you touch it. Save it on the floor for a crowded moment.",
        lore: "A star's last second, bottled for emergencies.",
    },
    PowerupMeta {
        key: "aegis",
        name: "Phase Ward",
        short_code: "WARD",
        category: "Defense",
        tier: PowerupTier::Rare,
        what: "You cannot be hurt for 3.5 s.",
        deal: "The ward flickers in its last second. Get to open space before then.",
        lore: "Hull shifted half a step out of local space.",
    },
    PowerupMeta {
        key: "datacore",
        name: "Data Core",
        short_code: "DATA",
        category: "Growth",
        tier: PowerupTier::Rare,
        what: "Grants 40% of a level in XP at once.",
        deal: "A free step toward your next card pick. Worth a detour.",
        lore: "Flight records of a ship that got further than you.",
    },
    PowerupMeta {
        key: "apex",
        name: "Apex Core",
        short_code: "APEX",
        category: "Ultimate",
        tier: PowerupTier::Rare,
        what: "Damage, fire and speed surges all at tier III.",
        deal: "+50% damage, +50% fire speed, +35% move speed. Go on the attack.",
        lore: "The foundry's master core. Three crowns in one shell.",
    },
];

pub fn powerup_meta(kind: &str) -> &'static PowerupMeta {
    POWERUP_CATALOG
        .iter()
        .find(|m| m.key == kind)
        .unwrap_or(&POWERUP_CATALOG[0])
}

#[inline]
pub fn tier_label(tier: PowerupTier) -> &'static str {
    match tier {
        PowerupTier::Core => "CORE",
        PowerupTier::Tactical => "TACTICAL",
        PowerupTier::Rare => "RARE",
    }
}

const GOLD: [u8; 3] = [255, 204, 86];
const WINDOW: [u8; 3] = [9, 14, 28];

/// Faceted capsule with the emblem of its effect, shared by world drops, HUD badges and Guide rows.
#[allow(clippy::too_many_arguments)]
pub fn draw_powerup_emblem(
    kind: &str,
    cx: f32,
    cy: f32,
    r: f32,
    col: [u8; 3],
    fade: f32,
    motion_t: f32,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    draw_gem(kind, None, [cx, cy], r, col, fade, motion_t, alpha_batch, add_batch);
}

/// The silhouette says the tier before the emblem is read: round, cut, or spiked and gold.
fn gem_outline(tier: PowerupTier, [cx, cy]: [f32; 2], r: f32, turn: f32) -> Vec<[f32; 2]> {
    let shape: &[(f32, f32)] = match tier {
        PowerupTier::Core => &[
            (0.45, 1.05),
            (0.95, 0.55),
            (0.95, -0.55),
            (0.45, -1.05),
            (-0.45, -1.05),
            (-0.95, -0.55),
            (-0.95, 0.55),
            (-0.45, 1.05),
        ],
        PowerupTier::Tactical => &[
            (0.0, 1.22),
            (1.06, 0.62),
            (1.06, -0.62),
            (0.0, -1.22),
            (-1.06, -0.62),
            (-1.06, 0.62),
        ],
        PowerupTier::Rare => &[
            (0.0, 1.45),
            (0.70, 0.86),
            (1.27, 0.0),
            (0.70, -0.86),
            (0.0, -1.45),
            (-0.70, -0.86),
            (-1.27, 0.0),
            (-0.70, 0.86),
        ],
    };
    shape
        .iter()
        .map(|&(x, y)| [cx + x * r * turn, cy + y * r])
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn draw_gem(
    kind: &str,
    weapon: Option<&str>,
    at: [f32; 2],
    r: f32,
    col: [u8; 3],
    fade: f32,
    motion_t: f32,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let f = fade.clamp(0.0, 1.0);
    if f <= 0.005 || r <= 1.0 {
        return;
    }
    let tier = powerup_meta(kind).tier;
    let [cx, cy] = at;
    // Narrowing and a travelling light read as a slow turn.
    let turn = 1.0 - 0.10 * (motion_t * 1.7).sin().powi(2);
    let light = 2.2 + (motion_t * 1.7).sin() * 1.3;
    let rim = gem_outline(tier, at, r, turn);
    alpha.polygon(
        &gem_outline(tier, at, r + (r * 0.13).max(1.4), turn),
        linear_rgba_f([4, 6, 14], 0.92 * f, 1.0),
    );
    for i in 0..rim.len() {
        let (a, b) = (rim[i], rim[(i + 1) % rim.len()]);
        let normal = ((a[1] + b[1]) * 0.5 - cy).atan2((a[0] + b[0]) * 0.5 - cx);
        let lit = 0.5 + 0.5 * (normal - light).cos();
        let shade = mix_rgb(
            mix_rgb(col, [6, 8, 20], 0.62),
            mix_rgb(col, [255, 255, 255], 0.35),
            lit * lit,
        );
        alpha.triangle(at, a, b, linear_rgba_f(shade, f, 1.05));
    }
    let window = gem_outline(tier, at, r * 0.76, turn);
    alpha.polygon(&window, linear_rgba_f(mix_rgb(WINDOW, col, 0.10), 0.96 * f, 1.0));
    alpha.glow(cx, cy, r * 0.95, 1.6, linear_rgba_f(col, 0.42 * f, 1.0));
    let edge = if tier == PowerupTier::Rare {
        GOLD
    } else {
        mix_rgb(col, [255, 255, 255], 0.5)
    };
    alpha.polyline_closed(&rim, (r * 0.09).max(0.9), linear_rgba_f(edge, f, 1.15));

    let glyph = Glyph {
        cx,
        cy,
        s: r * 0.70,
        ink: linear_rgba_f(mix_rgb(col, [255, 255, 255], 0.62), f, 1.15),
        tone: linear_rgba_f(col, f, 1.15),
        dark: linear_rgba_f(WINDOW, f, 1.0),
    };
    glyph.draw(kind, weapon, alpha);

    let sparkle = [cx - r * 0.62 * turn, cy + r * 0.72];
    add.star_flash(
        sparkle,
        r * 0.62,
        0.25,
        0.0,
        0.2,
        linear_rgba_f(edge, 0.55 * f, 1.0),
    );
}

/// Bold emblem drawn in units of `s`, y up.
struct Glyph {
    cx: f32,
    cy: f32,
    s: f32,
    ink: [f32; 4],
    tone: [f32; 4],
    dark: [f32; 4],
}

impl Glyph {
    fn p(&self, x: f32, y: f32) -> [f32; 2] {
        [self.cx + x * self.s, self.cy + y * self.s]
    }

    fn poly(&self, b: &mut SdfBatch, pts: &[(f32, f32)], color: [f32; 4]) {
        let v: Vec<[f32; 2]> = pts.iter().map(|&(x, y)| self.p(x, y)).collect();
        b.polygon(&v, color);
    }

    fn rect(&self, b: &mut SdfBatch, x0: f32, y0: f32, x1: f32, y1: f32, color: [f32; 4]) {
        self.poly(b, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], color);
    }

    fn line(&self, b: &mut SdfBatch, a: (f32, f32), c: (f32, f32), w: f32, color: [f32; 4]) {
        let (p, q) = (self.p(a.0, a.1), self.p(c.0, c.1));
        b.line(p[0], p[1], q[0], q[1], (w * self.s).max(0.9), color);
    }

    fn disc(&self, b: &mut SdfBatch, x: f32, y: f32, r: f32, color: [f32; 4]) {
        let p = self.p(x, y);
        b.circle(p[0], p[1], r * self.s, color);
    }

    /// Arrow head pointing along `dir` with its tip at `tip`.
    fn head(&self, b: &mut SdfBatch, tip: (f32, f32), dir: (f32, f32), size: f32, color: [f32; 4]) {
        let len = dir.0.hypot(dir.1).max(1e-3);
        let (ux, uy) = (dir.0 / len, dir.1 / len);
        let back = (tip.0 - ux * size, tip.1 - uy * size);
        self.poly(
            b,
            &[
                tip,
                (back.0 - uy * size * 0.75, back.1 + ux * size * 0.75),
                (back.0 + uy * size * 0.75, back.1 - ux * size * 0.75),
            ],
            color,
        );
    }

    /// Arc of radius `r` from angle `a0` sweeping `sweep` radians.
    fn curve(&self, b: &mut SdfBatch, r: f32, a0: f32, sweep: f32, w: f32, color: [f32; 4]) {
        let mut last = (a0.cos() * r, a0.sin() * r);
        for i in 1..=8 {
            let a = a0 + sweep * i as f32 / 8.0;
            let next = (a.cos() * r, a.sin() * r);
            self.line(b, last, next, w, color);
            last = next;
        }
    }

    fn draw(&self, kind: &str, weapon: Option<&str>, b: &mut SdfBatch) {
        let (ink, tone, dark) = (self.ink, self.tone, self.dark);
        match kind {
            "heal" => {
                self.rect(b, -0.30, -0.85, 0.30, 0.85, ink);
                self.rect(b, -0.85, -0.30, 0.85, 0.30, ink);
            }
            "shield" => {
                let outer = [(0.0, 0.92), (0.82, 0.60), (0.66, -0.34), (0.0, -0.95), (-0.66, -0.34), (-0.82, 0.60)];
                self.poly(b, &outer, ink);
                self.poly(b, &outer.map(|(x, y)| (x * 0.60, y * 0.60)), dark);
                self.poly(b, &[(0.0, 0.55), (0.0, -0.58), (-0.40, -0.20), (-0.49, 0.36)], tone);
            }
            "damage" => {
                // Upright blade over a crossguard.
                self.poly(b, &[(0.0, 1.0), (0.30, 0.55), (0.22, -0.28), (-0.22, -0.28), (-0.30, 0.55)], ink);
                self.rect(b, -0.70, -0.50, 0.70, -0.28, tone);
                self.rect(b, -0.14, -0.98, 0.14, -0.50, ink);
            }
            "speed" => {
                for x in [-0.55, 0.15] {
                    self.line(b, (x - 0.15, 0.68), (x + 0.45, 0.0), 0.32, ink);
                    self.line(b, (x + 0.45, 0.0), (x - 0.15, -0.68), 0.32, ink);
                }
            }
            "firerate" => {
                for (x, lift) in [(-0.58, -0.10), (0.0, 0.14), (0.58, -0.10)] {
                    self.rect(b, x - 0.20, lift - 0.70, x + 0.20, lift + 0.42, ink);
                    self.poly(b, &[(x - 0.20, lift + 0.42), (x, lift + 0.84), (x + 0.20, lift + 0.42)], tone);
                }
                self.rect(b, -0.80, -0.55, 0.80, -0.40, dark);
            }
            "boost" => {
                self.poly(
                    b,
                    &[(0.10, 1.0), (0.45, 0.35), (0.70, -0.25), (0.42, -0.82), (-0.05, -0.98), (-0.52, -0.76), (-0.70, -0.22), (-0.45, 0.30), (-0.30, -0.05), (-0.05, 0.45)],
                    ink,
                );
                self.poly(b, &[(0.06, 0.05), (0.32, -0.45), (0.0, -0.76), (-0.28, -0.45)], tone);
            }
            "drone" => {
                for side in [-1.0, 1.0] {
                    self.line(b, (0.0, -0.05), (side * 0.72, 0.22), 0.18, tone);
                    self.line(b, (side * 0.40, 0.52), (side * 1.0, 0.38), 0.16, ink);
                    self.line(b, (side * 0.72, 0.22), (side * 0.71, 0.45), 0.14, ink);
                }
                self.disc(b, 0.0, -0.15, 0.48, ink);
                self.disc(b, 0.0, -0.18, 0.21, dark);
                self.disc(b, 0.0, -0.18, 0.11, tone);
                self.line(b, (0.0, -0.58), (0.0, -0.95), 0.16, tone);
            }
            "magnet" => {
                for i in 0..10 {
                    let a0 = PI + PI * i as f32 / 10.0;
                    let a1 = PI + PI * (i + 1) as f32 / 10.0;
                    let at = |a: f32, r: f32| (a.cos() * r, a.sin() * r - 0.10);
                    self.poly(b, &[at(a0, 0.82), at(a1, 0.82), at(a1, 0.36), at(a0, 0.36)], tone);
                }
                for side in [-1.0_f32, 1.0] {
                    let (x0, x1) = (side * 0.36, side * 0.82);
                    self.rect(b, x0.min(x1), -0.10, x0.max(x1), 0.42, tone);
                    self.rect(b, x0.min(x1), 0.52, x0.max(x1), 0.90, ink);
                }
            }
            "ricochet" => {
                self.line(b, (-0.90, -0.78), (0.90, -0.78), 0.20, tone);
                self.line(b, (-0.85, 0.70), (-0.05, -0.55), 0.22, ink);
                self.line(b, (-0.05, -0.55), (0.55, 0.42), 0.22, ink);
                self.head(b, (0.86, 0.90), (0.6, 0.97), 0.58, ink);
            }
            "homing" => {
                self.curve(b, 0.72, 0.0, TAU, 0.17, tone);
                for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    self.line(b, (x * 0.48, y * 0.48), (x * 1.0, y * 1.0), 0.19, ink);
                }
                self.disc(b, 0.0, 0.0, 0.24, ink);
            }
            "chain" => {
                self.poly(b, &[(0.18, 1.02), (-0.55, -0.05), (0.02, -0.05)], ink);
                self.poly(b, &[(-0.18, -1.02), (0.55, 0.12), (-0.02, 0.12)], ink);
                self.poly(b, &[(0.18, 1.02), (0.02, -0.05), (-0.02, 0.12)], ink);
                self.disc(b, -0.68, 0.55, 0.17, tone);
                self.disc(b, 0.68, -0.55, 0.17, tone);
            }
            "repulsor" => {
                self.disc(b, 0.0, 0.0, 0.34, tone);
                self.disc(b, 0.0, 0.0, 0.18, ink);
                for dir in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let tip = (dir.0 * 1.10, dir.1 * 1.10);
                    self.head(b, tip, dir, 0.60, ink);
                }
            }
            "laser" => {
                // Emitter, thick beam, burst where it lands.
                self.rect(b, -1.0, -0.55, -0.52, 0.55, tone);
                self.rect(b, -0.52, -0.30, 0.55, 0.30, ink);
                self.rect(b, -0.52, -0.07, 0.55, 0.07, tone);
                for (dx, dy) in [(1.0, 0.0), (0.45, 0.9), (0.45, -0.9), (-0.45, 0.9), (-0.45, -0.9)] {
                    self.line(b, (0.55, 0.0), (0.55 + dx * 0.55, dy * 0.70), 0.15, ink);
                }
                self.disc(b, 0.55, 0.0, 0.34, ink);
            }
            "vortex" => {
                for arm in 0..3 {
                    let a0 = TAU * arm as f32 / 3.0;
                    let at = |k: f32| {
                        let (r, a) = (0.20 + 0.80 * k, a0 + 2.3 * k);
                        (a.cos() * r, a.sin() * r)
                    };
                    for i in 0..6 {
                        let (k0, k1) = (i as f32 / 6.0, (i + 1) as f32 / 6.0);
                        self.line(b, at(k0), at(k1), 0.34 * (1.0 - k0 * 0.75), ink);
                    }
                }
                self.disc(b, 0.0, 0.0, 0.26, tone);
                self.disc(b, 0.0, 0.0, 0.13, dark);
            }
            "time_slow" => {
                self.rect(b, -0.66, 0.74, 0.66, 0.96, tone);
                self.rect(b, -0.66, -0.96, 0.66, -0.74, tone);
                self.poly(b, &[(-0.54, 0.74), (0.54, 0.74), (0.07, 0.0), (-0.07, 0.0)], ink);
                self.poly(b, &[(-0.07, 0.0), (0.07, 0.0), (0.54, -0.74), (-0.54, -0.74)], ink);
                self.poly(b, &[(-0.27, 0.38), (0.27, 0.38), (0.0, 0.0)], dark);
            }
            "nova" => {
                // Iron bomb with a lit fuse and a molten heart.
                self.disc(b, -0.10, -0.18, 0.78, ink);
                self.disc(b, -0.10, -0.18, 0.60, dark);
                for (x, h) in [(-0.40, 0.22), (-0.10, 0.52), (0.20, 0.26)] {
                    self.poly(b, &[(x - 0.20, -0.42), (x, -0.20 + h), (x + 0.20, -0.42)], tone);
                }
                self.disc(b, -0.10, -0.42, 0.24, ink);
                self.poly(b, &[(0.16, 0.56), (0.44, 0.32), (0.66, 0.56), (0.40, 0.80)], ink);
                self.line(b, (0.50, 0.66), (0.74, 0.86), 0.14, tone);
                for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (-0.6, 0.6), (0.6, -0.6)] {
                    self.line(b, (0.78, 0.90), (0.78 + dx * 0.36, 0.90 + dy * 0.36), 0.11, ink);
                }
            }
            "aegis" => {
                // Ship sealed inside a hard-light hexagon.
                let hex: [(f32, f32); 6] =
                    [(0.0, 1.12), (0.96, 0.56), (0.96, -0.56), (0.0, -1.12), (-0.96, -0.56), (-0.96, 0.56)];
                self.poly(b, &hex, ink);
                self.poly(b, &hex.map(|(x, y)| (x * 0.76, y * 0.76)), dark);
                self.poly(b, &[(0.0, 0.62), (0.48, -0.42), (0.0, -0.18)], ink);
                self.poly(b, &[(0.0, 0.62), (0.0, -0.18), (-0.48, -0.42)], tone);
            }
            "datacore" => {
                for k in [-0.34, 0.0, 0.34] {
                    self.line(b, (k, -1.0), (k, 1.0), 0.14, tone);
                    self.line(b, (-1.0, k), (1.0, k), 0.14, tone);
                }
                self.rect(b, -0.70, -0.70, 0.70, 0.70, ink);
                self.rect(b, -0.52, -0.52, 0.52, 0.52, dark);
                self.poly(b, &[(0.0, 0.44), (0.40, 0.0), (0.0, -0.44), (-0.40, 0.0)], tone);
                self.poly(b, &[(0.0, 0.44), (0.0, 0.0), (-0.40, 0.0)], ink);
            }
            "apex" => {
                // Crown set with one gem for each surge.
                let gold = [ink, tone];
                self.poly(b, &[(-0.90, -0.40), (-1.04, 0.66), (-0.42, 0.04)], gold[0]);
                self.poly(b, &[(-0.90, -0.40), (-0.42, 0.04), (0.0, -0.40)], gold[1]);
                self.poly(b, &[(-0.46, -0.40), (0.0, 1.06), (0.46, -0.40)], gold[0]);
                self.poly(b, &[(0.0, -0.40), (0.42, 0.04), (0.90, -0.40)], gold[1]);
                self.poly(b, &[(0.90, -0.40), (0.42, 0.04), (1.04, 0.66)], gold[0]);
                self.rect(b, -0.92, -0.86, 0.92, -0.40, gold[0]);
                for (x, kind) in [(-0.50, "damage"), (0.0, "firerate"), (0.50, "speed")] {
                    let gem = linear_rgba_f(powerup_color(kind), ink[3], 1.2);
                    self.disc(b, x, -0.63, 0.22, dark);
                    self.disc(b, x, -0.63, 0.15, gem);
                }
            }
            "ultra" => {
                for i in 0..8 {
                    let a = TAU * i as f32 / 8.0 + PI * 0.5;
                    let long = if i % 2 == 0 { 1.12 } else { 0.72 };
                    let side = |d: f32| ((a + d).cos() * 0.34, (a + d).sin() * 0.34);
                    self.poly(b, &[(a.cos() * long, a.sin() * long), side(0.9), (0.0, 0.0), side(-0.9)], ink);
                }
                self.disc(b, 0.0, 0.0, 0.30, tone);
                self.disc(b, 0.0, 0.0, 0.14, ink);
            }
            _ => self.weapon(weapon.unwrap_or("basic"), b),
        }
    }

    /// Side view of the gun inside a weapon pod, muzzle to the right.
    fn weapon(&self, key: &str, b: &mut SdfBatch) {
        let (ink, tone, dark) = (self.ink, self.tone, self.dark);
        let grip = |b: &mut SdfBatch, x: f32| {
            self.poly(b, &[(x, -0.05), (x + 0.36, -0.05), (x + 0.18, -0.82), (x - 0.20, -0.82)], tone);
        };
        match key {
            "heavy" => {
                grip(b, -0.45);
                self.rect(b, -0.95, -0.12, 0.45, 0.55, ink);
                self.rect(b, 0.45, -0.24, 1.0, 0.68, tone);
                self.rect(b, -0.70, 0.08, 0.20, 0.32, dark);
            }
            "rapid" => {
                grip(b, -0.62);
                self.rect(b, -0.95, -0.22, -0.20, 0.62, ink);
                for y in [-0.12, 0.20, 0.52] {
                    self.rect(b, -0.20, y - 0.09, 1.02, y + 0.09, ink);
                }
                self.rect(b, 0.55, -0.26, 0.72, 0.66, tone);
            }
            "railgun" => {
                grip(b, -0.62);
                self.rect(b, -0.98, -0.12, -0.30, 0.52, ink);
                self.rect(b, -0.30, 0.36, 1.05, 0.56, ink);
                self.rect(b, -0.30, -0.16, 1.05, 0.04, ink);
                for x in [-0.05, 0.35, 0.75] {
                    self.rect(b, x, 0.04, x + 0.14, 0.36, tone);
                }
            }
            "spread" => {
                for (dx, dy) in [(0.85, 0.62), (1.0, 0.0), (0.85, -0.62)] {
                    self.line(b, (-0.55, 0.0), (-0.55 + dx, dy), 0.16, tone);
                    self.head(b, (-0.35 + dx * 1.35, dy * 1.35), (dx, dy), 0.46, ink);
                }
                self.disc(b, -0.66, 0.0, 0.30, ink);
            }
            "plasma" => {
                self.curve(b, 0.86, 0.5, 2.3, 0.17, tone);
                self.curve(b, 0.86, 0.5 + PI, 2.3, 0.17, tone);
                self.disc(b, 0.0, 0.0, 0.56, tone);
                self.disc(b, -0.06, 0.06, 0.38, ink);
            }
            "flak" => {
                for i in 0..8 {
                    let a = TAU * i as f32 / 8.0;
                    self.line(b, (a.cos() * 0.45, a.sin() * 0.45), (a.cos() * 0.78, a.sin() * 0.78), 0.14, tone);
                    self.disc(b, a.cos() * 0.92, a.sin() * 0.92, 0.15, ink);
                }
                self.disc(b, 0.0, 0.0, 0.32, ink);
            }
            "mortar" => {
                self.line(b, (-0.45, -0.55), (0.30, 0.35), 0.52, ink);
                self.line(b, (0.18, 0.21), (0.34, 0.40), 0.70, tone);
                self.line(b, (-0.30, -0.45), (-0.85, -0.90), 0.18, tone);
                self.line(b, (-0.20, -0.35), (0.35, -0.90), 0.18, tone);
                self.disc(b, 0.70, 0.78, 0.27, ink);
            }
            _ => {
                grip(b, -0.45);
                self.rect(b, -0.85, -0.10, 0.60, 0.50, ink);
                self.rect(b, 0.60, 0.04, 1.0, 0.38, tone);
                self.rect(b, -0.60, 0.50, -0.30, 0.68, tone);
            }
        }
    }
}

/// A floating capsule over its floor sigil, under a shaft of light.
#[allow(clippy::too_many_arguments)]
pub fn draw_powerup_pickup(
    pos: Vec2,
    kind: &str,
    weapon: Option<&str>,
    fade: f32,
    col: [u8; 3],
    player_pos: Vec2,
    cam_world: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    motion_t: f32,
    enable_edges: bool,
    enable_glow: bool,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    ui_text: &mut TextBatch,
    ui_scale: f32,
) {
    let meta = powerup_meta(kind);
    let rare = is_rare_powerup(kind) || meta.tier == PowerupTier::Rare;
    let calm = motion_t == 0.0;
    let phase = pos.x * 0.04 + pos.y * 0.03;
    let seed = (phase * 0.37).rem_euclid(1.0);
    let bob = (motion_t * 3.8 + phase).sin() * 3.0;
    let (sx, floor) = to_iso_cam(pos, cam_world, view_w, view_h, shake);
    let apex = kind == "apex";
    let r = match meta.tier {
        _ if apex => 19.0,
        PowerupTier::Core => 15.0,
        PowerupTier::Tactical => 15.5,
        PowerupTier::Rare => 16.0,
    };
    let sy = floor + 30.0 + bob;
    let accent = if rare { GOLD } else { col };

    alpha_batch.ellipse(
        sx,
        floor,
        r * 0.9,
        r * 0.9 * (ISO_SCALE_Y / ISO_SCALE_X),
        0.0,
        linear_rgba_f([0, 0, 0], 0.45 * fade, 1.0),
    );
    if enable_edges {
        add_batch.sigil(
            [sx, floor],
            if rare { 27.0 } else { 21.0 },
            if rare { 1.0 } else { 0.0 },
            rare,
            motion_t + phase,
            linear_rgba_f(col, if apex { 0.0 } else if rare { 0.34 } else { 0.42 } * fade, 1.0),
        );
    }
    // The Apex Core keeps its own light low so the crown stays readable.
    let dim = if apex { 0.45 } else { 1.0 };
    if enable_glow {
        // Starts behind the capsule's crown so the emblem stays clean.
        add_batch.light_pillar(
            [sx, sy + r * 1.1],
            if rare { 17.0 } else { 11.0 },
            if rare { 104.0 } else { 60.0 },
            motion_t,
            seed,
            linear_rgba_f(col, if rare { 0.50 } else { 0.38 } * dim * fade, 1.0),
        );
        if rare {
            add_batch.light_pillar(
                [sx, sy + r * 1.1],
                6.0,
                132.0,
                motion_t * 1.3,
                (seed + 0.5).fract(),
                linear_rgba_f(GOLD, 0.45 * dim * fade, 1.0),
            );
        }
    }

    // Short streak toward the ship once it is close enough to be pulled.
    let to_player = player_pos - pos;
    let dist = to_player.length();
    if dist < 210.0 && dist > 34.0 {
        let (px, py) = to_iso_cam(player_pos, cam_world, view_w, view_h, shake);
        let (dx, dy) = (px - sx, py - sy);
        let len = dx.hypot(dy).max(1.0);
        let reach = len.min(46.0);
        let near = ((210.0 - dist) / 176.0).clamp(0.0, 1.0);
        alpha_batch.comet(
            [sx + dx / len * reach, sy + dy / len * reach],
            [sx, sy],
            3.0 + near * 1.5,
            CometStyle::Spark,
            motion_t,
            seed,
            linear_rgba_f(col, (0.35 + 0.55 * near) * fade, 1.1),
        );
    }

    if apex {
        draw_apex_throne([sx, sy], floor, r, fade, motion_t, alpha_batch, add_batch);
    }

    draw_gem(
        kind,
        weapon,
        [sx, sy],
        r,
        col,
        fade,
        motion_t,
        alpha_batch,
        add_batch,
    );

    draw_signature(kind, [sx, sy], r, col, fade, motion_t, alpha_batch, add_batch);

    if rare && !apex {
        for k in 0..3 {
            let a = motion_t * 2.1 + phase + TAU * k as f32 / 3.0;
            let at = [sx + a.cos() * r * 1.75, sy + a.sin() * r * 0.62];
            if calm {
                add_batch.circle(at[0], at[1], 1.5, linear_rgba_f(accent, 0.8 * fade, 1.2));
            } else {
                add_batch.star_flash(at, 7.5, 0.15, a, 0.3, linear_rgba_f(accent, 0.9 * fade, 1.1));
            }
        }
    }

    if enable_edges && (rare || dist < 160.0) {
        let label = match weapon {
            Some(key) => key.to_uppercase(),
            None => meta.short_code.to_string(),
        };
        ui_text.draw(
            &label,
            FontId::Bold,
            ui_scaled_font_px(9.5, ui_scale, 8.5, 12.5),
            sx,
            sy + r * 1.45 + 5.0,
            AlignX::Center,
            AlignY::Bottom,
            mix_rgb(col, [255, 255, 255], 0.55),
            ((if rare { 235.0 } else { 195.0 }) * fade) as u8,
            true,
        );
    }
}

/// Behind the Apex Core: turning rays, a wide seal and two more shafts of light.
fn draw_apex_throne(
    [sx, sy]: [f32; 2],
    floor: f32,
    r: f32,
    fade: f32,
    motion_t: f32,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    add.sigil([sx, floor], 46.0, 1.0, true, -motion_t * 0.8, linear_rgba_f(GOLD, 0.34 * fade, 1.0));
    for (dx, kind) in [(-20.0, "damage"), (20.0, "speed")] {
        add.light_pillar([sx + dx * 1.3, floor], 6.0, 96.0, motion_t, 0.3 + dx * 0.01, linear_rgba_f(powerup_color(kind), 0.34 * fade, 1.0));
    }
    alpha.glow(sx, sy, r * 3.0, 1.8, linear_rgba_f(GOLD, 0.30 * fade, 1.0));
    for i in 0..10 {
        let a = motion_t * 0.5 + TAU * i as f32 / 10.0;
        let reach = r * if i % 2 == 0 { 2.7 } else { 2.0 };
        let side = |d: f32| [sx + (a + d).cos() * r * 0.9, sy + (a + d).sin() * r * 0.9];
        alpha.triangle(
            side(-0.14),
            [sx + a.cos() * reach, sy + a.sin() * reach],
            side(0.14),
            linear_rgba_f([236, 168, 52], 0.85 * fade, 1.0),
        );
    }
}

/// The extra motion that tells the four special pickups apart from across the arena.
#[allow(clippy::too_many_arguments)]
fn draw_signature(
    kind: &str,
    [sx, sy]: [f32; 2],
    r: f32,
    col: [u8; 3],
    fade: f32,
    motion_t: f32,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let orbit = |k: f32, n: f32, speed: f32, wide: f32| {
        let a = motion_t * speed + TAU * k / n + 0.6;
        ([sx + a.cos() * r * wide, sy + a.sin() * r * wide * 0.42], a)
    };
    match kind {
        "nova" => {
            // Fire licking out from under the shell.
            for (i, dx) in [-0.95_f32, 0.95, -0.55, 0.55].into_iter().enumerate() {
                let tall = if i < 2 { 1.7 } else { 1.0 };
                alpha.flame(
                    [sx + dx * r, sy - r * 0.9],
                    r * 0.36,
                    r * tall,
                    0.95,
                    motion_t,
                    i as f32 * 0.29,
                    linear_rgba_f([255, 120, 50], 0.95 * fade, 1.1),
                );
            }
        }
        "aegis" => {
            add.bubble([sx, sy], r * 1.75, 1.0, 0.0, 0.0, motion_t, linear_rgba_f(col, 0.85 * fade, 1.0));
        }
        "datacore" => {
            for k in 0..4 {
                let (at, _) = orbit(k as f32, 4.0, 1.6, 1.75);
                let rise = (motion_t * 0.9 + k as f32 * 0.25).fract() * r * 1.4 - r * 0.7;
                let (x, y) = (at[0], at[1] + rise);
                alpha.quad([x, y + 4.6], [x + 3.8, y], [x, y - 4.6], [x - 3.8, y], linear_rgba_f([6, 20, 26], 0.9 * fade, 1.0));
                alpha.quad([x, y + 3.2], [x + 2.6, y], [x, y], [x - 2.6, y], linear_rgba_f([225, 255, 245], fade, 1.2));
                alpha.quad([x, y], [x + 2.6, y], [x, y - 3.2], [x - 2.6, y], linear_rgba_f(col, fade, 1.1));
                add.line(x, y - 4.0, x, y - 14.0, 1.6, linear_rgba_f(col, 0.55 * fade, 1.2));
            }
        }
        "apex" => {
            for (k, surge) in ["damage", "firerate", "speed"].into_iter().enumerate() {
                let tone = powerup_color(surge);
                let (at, a) = orbit(k as f32, 3.0, 2.0, 2.1);
                let tail = [sx + (a - 0.8).cos() * r * 2.1, sy + (a - 0.8).sin() * r * 2.1 * 0.42];
                add.comet(at, tail, 4.0, CometStyle::Friendly, motion_t, k as f32 * 0.3, linear_rgba_f(tone, 0.9 * fade, 1.1));
                let [x, y] = at;
                alpha.quad([x, y + 7.0], [x + 5.2, y], [x, y - 7.0], [x - 5.2, y], linear_rgba_f([10, 8, 14], fade, 1.0));
                alpha.quad([x, y + 5.4], [x + 3.9, y], [x, y], [x - 3.9, y], linear_rgba_f(mix_rgb(tone, [255, 255, 255], 0.45), fade, 1.2));
                alpha.quad([x, y], [x + 3.9, y], [x, y - 5.4], [x - 3.9, y], linear_rgba_f(tone, fade, 1.1));
            }
            add.star_flash([sx, sy + r * 1.75], 14.0, 0.2, 0.0, 0.5, linear_rgba_f([255, 244, 200], fade, 1.0));
        }
        _ => {}
    }
}
