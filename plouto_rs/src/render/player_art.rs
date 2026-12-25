use std::collections::VecDeque;
use std::f32::consts::TAU;

use crate::render::models3d::{
    draw_player_ship, draw_pod_ghost, ship_anchors, Look,
};
use crate::render::sdf::{linear_rgba, linear_rgba_f, mix_rgb, SdfBatch, SdfInstance};
use crate::render::vfx::CometStyle;
use crate::sim::config::SHIELD_MAX;
use crate::sim::math::Vec2;
use crate::sim::skins::{Palette, LEGACY_GLOW2};

pub const DISSOLVE_S: f32 = 0.9;
pub(crate) const PLAYER_ART_SCALE: f32 = 1.34;
const BODY_A: f32 = 16.8;
const BOB_AMP: f32 = 1.5;
const BREATH_RATE: f32 = 2.6;
const BREATH_AMP: f32 = 0.03;
const BANK_PX: f32 = 2.2;
const BANK_STIFF: f32 = 60.0;
const GAZE_X: f32 = 1.9;
const GAZE_Y: f32 = 1.5;
const GAZE_STIFF: f32 = 220.0;
const STAGGER_PX: f32 = 3.0;
const STAGGER_STIFF: f32 = 700.0;
const BLINK_PERIOD: f32 = 3.0;
const BLINK_CLOSED_S: f32 = 0.12;
const WORRY_HP_FRAC: f32 = 0.30;
const GHOST_N: usize = 5;
const GHOST_STEP_S: f32 = 0.035;
const GHOST_LIFE_S: f32 = 0.30;
const SHIELD_CYAN: [u8; 3] = [90, 205, 255];
const HULL_HIT_RED: [u8; 3] = [255, 100, 72];
const HIT_RIPPLE_S: f32 = 0.38;
const SHIELD_BREAK_S: f32 = 0.45;
const GHOST_ALPHA: f32 = 0.42;
/// Screen pixels of kickback per point of weapon recoil, before the hull's own factor.
const KICK_PX: f32 = 0.55;

#[derive(Debug, Clone, Default)]
struct Spring2D {
    pos: Vec2,
    vel: Vec2,
}

impl Spring2D {
    fn step(&mut self, target: Vec2, stiffness: f32, dt: f32) -> Vec2 {
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return self.pos;
        }
        // Exact critically damped motion. Adding up small steps instead overshoots further each
        // frame below about 32 FPS, which threw the ship off screen after a few quick hits.
        let rate = stiffness.sqrt();
        let offset = self.pos - target;
        let drift = (self.vel + offset * rate) * dt;
        let decay = (-rate * dt).exp();
        self.pos = target + (offset + drift) * decay;
        self.vel = (self.vel - drift * rate) * decay;
        self.pos
    }

    fn reset(&mut self) {
        self.pos = Vec2::ZERO;
        self.vel = Vec2::ZERO;
    }
}

#[derive(Debug, Clone)]
struct GhostSnapshot {
    sx: f32,
    sy: f32,
    yaw: f32,
    color: [u8; 3],
    born: f32,
}

pub struct PlayerVisualState {
    /// Which ship to draw, and the weapon recoil that kicks it; set by the world renderer.
    pub look: Look,
    pub recoil: f32,
    bank: Spring2D,
    gaze: Spring2D,
    stagger: Spring2D,
    ghosts: VecDeque<GhostSnapshot>,
    last_ghost_t: f32,
    was_dashing: bool,
    was_hit: bool,
    pub dead_elapsed: f32,
    was_dead: bool,
    last_t: Option<f32>,
    hold_aim: Vec2,
    hold_boosting: bool,
    model_yaw: f32,
    last_shield: i32,
    /// 1 -> 0 ripple on the shield, or a red flare on the bare hull.
    hit: f32,
    hit_on_hull: bool,
    /// 1 -> 0 while a broken shield blows apart.
    shatter: f32,
}

impl Default for PlayerVisualState {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerVisualState {
    pub fn new() -> Self {
        Self {
            look: Look::default(),
            recoil: 0.0,
            bank: Spring2D::default(),
            gaze: Spring2D::default(),
            stagger: Spring2D::default(),
            ghosts: VecDeque::with_capacity(GHOST_N),
            last_ghost_t: -10.0,
            was_dashing: false,
            was_hit: false,
            dead_elapsed: 0.0,
            was_dead: false,
            last_t: None,
            hold_aim: Vec2::new(1.0, 0.0),
            hold_boosting: false,
            model_yaw: 0.0,
            last_shield: 0,
            hit: 0.0,
            hit_on_hull: false,
            shatter: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.bank.reset();
        self.gaze.reset();
        self.stagger.reset();
        self.ghosts.clear();
        self.last_ghost_t = -10.0;
        self.was_dashing = false;
        self.was_hit = false;
        self.dead_elapsed = 0.0;
        self.was_dead = false;
        self.last_t = None;
        self.hold_aim = Vec2::new(1.0, 0.0);
        self.hold_boosting = false;
        self.model_yaw = 0.0;
        self.last_shield = 0;
        self.hit = 0.0;
        self.hit_on_hull = false;
        self.shatter = 0.0;
    }

    #[inline]
    pub fn death_fade(&self, alive: bool, enable_death_fade: bool) -> f32 {
        if alive {
            1.0
        } else if !enable_death_fade {
            0.0
        } else {
            (1.0 - self.dead_elapsed / DISSOLVE_S).clamp(0.0, 1.0)
        }
    }

    /// Bubble charged by the shield amount, rippling on hits and bursting when it breaks.
    #[allow(clippy::too_many_arguments)]
    fn draw_shield(
        &self,
        alpha: &mut SdfBatch,
        add: &mut SdfBatch,
        at: [f32; 2],
        aim: Vec2,
        shield: i32,
        time: f32,
        opacity: f32,
        reduce_motion: bool,
    ) {
        let radius = ship_anchors(self.look.hull).shield * PLAYER_ART_SCALE;
        let time = if reduce_motion { 0.0 } else { time };
        let ripple = if reduce_motion { 0.0 } else { self.hit };
        let facing = crate::sim::math::to_iso_vec(aim);
        // Incoming fire is nearly always from what the ship is shooting at.
        let angle = facing.y.atan2(facing.x);
        if shield > 0 {
            let charge = (shield as f32 / SHIELD_MAX as f32).clamp(0.0, 1.0);
            add.bubble(
                at,
                radius,
                charge,
                ripple,
                angle,
                time,
                linear_rgba_f(SHIELD_CYAN, (0.55 + 0.35 * charge + 0.1 * self.hit) * opacity, 1.0),
            );
            if ripple > 0.0 && !self.hit_on_hull {
                add.star_flash(
                    [at[0] + angle.cos() * radius, at[1] + angle.sin() * radius],
                    30.0,
                    1.0 - ripple,
                    angle,
                    0.5,
                    linear_rgba_f(SHIELD_CYAN, 1.0, 1.2),
                );
            }
        } else if self.hit_on_hull && self.hit > 0.0 {
            add.bubble(
                at,
                radius * 0.85,
                0.0,
                ripple,
                angle,
                time,
                linear_rgba_f(HULL_HIT_RED, self.hit * 0.8, 1.0),
            );
            if !reduce_motion {
                let point = [at[0] + angle.cos() * 22.0, at[1] + angle.sin() * 22.0];
                add.star_flash(
                    point,
                    26.0,
                    1.0 - self.hit,
                    angle,
                    0.5,
                    linear_rgba_f([255, 170, 90], 1.0, 1.1),
                );
            }
        }
        if self.shatter > 0.0 {
            let gone = 1.0 - self.shatter;
            add.bubble(
                at,
                radius * (1.0 + 0.45 * gone),
                1.0,
                if reduce_motion { 0.0 } else { self.shatter },
                angle + std::f32::consts::PI,
                time,
                linear_rgba_f(SHIELD_CYAN, self.shatter * self.shatter, 1.2),
            );
            if !reduce_motion {
                for k in 0..10 {
                    let a = k as f32 * TAU / 10.0 + 0.3;
                    let reach = radius * (1.0 + gone * (0.7 + 0.3 * (k % 3) as f32));
                    let head = [at[0] + a.cos() * reach, at[1] + a.sin() * reach];
                    let tail = [head[0] - a.cos() * 14.0, head[1] - a.sin() * 14.0];
                    alpha.comet(
                        head,
                        tail,
                        3.2,
                        CometStyle::Spark,
                        time,
                        k as f32 * 0.1,
                        linear_rgba_f(SHIELD_CYAN, self.shatter, 1.2),
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        alpha_batch: &mut SdfBatch,
        add_batch: &mut SdfBatch,
        sx: f32,
        sy: f32,
        real_t: f32,
        motion_t: f32,
        move_vel: Vec2,
        aim_dir: Vec2,
        hp_frac: f32,
        alive: bool,
        shield: i32,
        is_dashing: bool,
        dash_dir: Vec2,
        is_boosting: bool,
        laser_active: bool,
        damage_flash: f32,
        invinc_timer: f32,
        use_pod_art: bool,
        enable_death_fade: bool,
        reduce_motion: bool,
        pal: &Palette,
        ship_pal: &Palette,
    ) {
        let dt = match self.last_t {
            Some(prev) => (real_t - prev).clamp(0.0, 0.05),
            None => 0.016,
        };
        self.last_t = Some(real_t);

        let aim = if aim_dir.length_squared() > 1e-6 {
            aim_dir.normalized()
        } else {
            Vec2::new(1.0, 0.0)
        };

        if alive {
            self.dead_elapsed = 0.0;
            self.was_dead = false;
            self.hold_aim = aim;
            self.hold_boosting = is_boosting;
            let target_yaw = aim.y.atan2(aim.x);
            if reduce_motion {
                self.model_yaw = target_yaw;
            } else {
                let error = (target_yaw - self.model_yaw + std::f32::consts::PI).rem_euclid(TAU)
                    - std::f32::consts::PI;
                // Keep a little visual ease, but track the firing heading within a few frames.
                let follow = 1.0 - (-42.0 * dt).exp();
                self.model_yaw = (self.model_yaw + error * follow).rem_euclid(TAU);
            }
        } else {
            if !self.was_dead {
                self.was_dead = true;
            }
            self.dead_elapsed += dt;
        }

        let fade = self.death_fade(alive, enable_death_fade);
        if fade <= 0.005 {
            return;
        }

        // Legacy retro triangle ship fallback
        if !use_pod_art {
            draw_legacy_ship(
                alpha_batch,
                add_batch,
                sx,
                sy,
                if alive { aim } else { self.hold_aim },
                if alive {
                    is_boosting
                } else {
                    self.hold_boosting
                },
                if reduce_motion { 0.0 } else { motion_t },
                shield,
                laser_active,
                damage_flash,
                invinc_timer,
                motion_t,
                fade,
                ship_pal,
            );
            return;
        }

        // Invincibility flicker
        let flicker_alpha = if alive && invinc_timer > 0.0 && ((real_t * 22.0) as i32) % 2 == 0 {
            0.52
        } else {
            1.0
        };

        // Ground drop shadow
        let hull = ship_anchors(self.look.hull);
        let body_a = BODY_A * PLAYER_ART_SCALE * hull.shadow;
        alpha_batch.ellipse(
            sx,
            sy - 17.5,
            body_a * 1.15 * fade,
            6.5 * fade,
            0.0,
            linear_rgba_f([4, 6, 12], 0.45 * fade, 1.0),
        );

        if !alive {
            let p = (self.dead_elapsed / DISSOLVE_S).clamp(0.0, 1.0);
            draw_death(alpha_batch, add_batch, [sx, sy], p, pal, reduce_motion);
            return;
        }

        // Update spring physics (suppressed cleanly if reduce_motion)
        let speed_mag = move_vel.length().max(1.0);
        let bank_target = if !reduce_motion && move_vel.length() > 10.0 {
            let norm_v = Vec2::new(move_vel.x / speed_mag, move_vel.y / speed_mag);
            let iso_v = crate::sim::math::to_iso_vec(norm_v);
            Vec2::new(iso_v.x * BANK_PX, iso_v.y * BANK_PX * 0.65)
        } else {
            Vec2::ZERO
        };
        let bank_off = if reduce_motion {
            Vec2::ZERO
        } else {
            self.bank.step(bank_target, BANK_STIFF, dt) * hull.bank
        };

        let gaze_target = if reduce_motion {
            Vec2::ZERO
        } else {
            let iso_aim = crate::sim::math::to_iso_vec(aim);
            Vec2::new(iso_aim.x * GAZE_X, iso_aim.y * GAZE_Y)
        };
        let gaze_off = self.gaze.step(gaze_target, GAZE_STIFF, dt);

        let is_hit = damage_flash > 0.0;
        if is_hit && !self.was_hit && !reduce_motion {
            let push_world = if dash_dir.length_squared() > 0.1 {
                -dash_dir.normalized()
            } else {
                Vec2::new(-aim.x, -aim.y)
            };
            let push = crate::sim::math::to_iso_vec(push_world);
            self.stagger.vel += push * (STAGGER_PX * 16.0);
        }
        let absorbed = shield < self.last_shield;
        if absorbed || (is_hit && !self.was_hit) {
            self.hit = 1.0;
            self.hit_on_hull = !absorbed;
        } else {
            self.hit = (self.hit - dt / HIT_RIPPLE_S).max(0.0);
        }
        self.shatter = if shield <= 0 && self.last_shield > 0 {
            1.0
        } else {
            (self.shatter - dt / SHIELD_BREAK_S).max(0.0)
        };
        self.last_shield = shield;
        self.was_hit = is_hit;
        let stagger_off = if reduce_motion {
            Vec2::ZERO
        } else {
            self.stagger.step(Vec2::ZERO, STAGGER_STIFF, dt)
        };

        // Dash ghost trail tracking
        if !reduce_motion
            && is_dashing
            && (!self.was_dashing || real_t - self.last_ghost_t >= GHOST_STEP_S)
        {
            if self.ghosts.len() >= GHOST_N {
                self.ghosts.pop_front();
            }
            self.ghosts.push_back(GhostSnapshot {
                sx: sx + bank_off.x,
                sy: sy + bank_off.y,
                yaw: self.model_yaw,
                color: pal.trail,
                born: real_t,
            });
            self.last_ghost_t = real_t;
        }
        self.was_dashing = is_dashing;
        while let Some(front) = self.ghosts.front() {
            if real_t - front.born >= GHOST_LIFE_S {
                self.ghosts.pop_front();
            } else {
                break;
            }
        }

        // Dash: a ribbon back to the oldest afterimage, then the ship-shaped ghosts on it.
        if let (Some(oldest), Some(newest)) = (self.ghosts.front(), self.ghosts.back()) {
            let strength = (1.0 - (real_t - newest.born) / GHOST_LIFE_S).clamp(0.0, 1.0);
            alpha_batch.comet(
                [sx, sy],
                [oldest.sx, oldest.sy],
                13.0,
                CometStyle::Friendly,
                motion_t,
                0.37,
                linear_rgba_f(newest.color, 0.75 * strength, 1.15),
            );
        }
        for g in &self.ghosts {
            let frac = (1.0 - (real_t - g.born) / GHOST_LIFE_S).clamp(0.0, 1.0);
            draw_pod_ghost(
                self.look.hull,
                alpha_batch,
                [g.sx, g.sy],
                Vec2::new(g.yaw.cos(), g.yaw.sin()),
                PLAYER_ART_SCALE,
                0.0,
                mix_rgb(g.color, [220, 250, 255], frac * 0.5),
                frac * GHOST_ALPHA,
            );
        }

        // Hover bob and a restrained breathing scale keep the pod alive between inputs.
        let bob = if reduce_motion {
            0.0
        } else {
            (motion_t * 3.8).sin() * BOB_AMP * hull.bob
        };
        let breath = if reduce_motion {
            0.0
        } else {
            (motion_t * BREATH_RATE).sin() * BREATH_AMP
        };

        let kick = if reduce_motion {
            Vec2::ZERO
        } else {
            crate::sim::math::to_iso_vec(aim) * -(self.recoil.min(8.0) * KICK_PX * hull.recoil)
        };
        let px = sx + bank_off.x + stagger_off.x + kick.x;
        let py = sy + bob + bank_off.y + stagger_off.y + kick.y;

        // Render the pod artwork as a real faceted 3D mesh. Its heading follows aim through
        // a damped angular spring, while banking and pitch respond to movement and boost.
        let model_facing = Vec2::new(self.model_yaw.cos(), self.model_yaw.sin());
        let lateral_speed = move_vel.dot(model_facing.perp());
        let turn = (aim.y.atan2(aim.x) - self.model_yaw + std::f32::consts::PI).rem_euclid(TAU)
            - std::f32::consts::PI;
        let roll = if reduce_motion {
            0.0
        } else {
            // Lean with sideways drift and into a turn still being caught up.
            ((-lateral_speed / move_vel.length().max(1.0) * 0.24 - turn * 0.55) * hull.bank).clamp(-0.4, 0.4)
        };
        // Keep the face aligned to the model's +X front. Only movement adds pitch,
        // so aim direction controls when the real 3D face turns out of view.
        let pitch_motion = if reduce_motion {
            0.0
        } else if is_dashing {
            0.18
        } else if is_boosting {
            0.12
        } else {
            (move_vel.length() / 320.0 * 0.09).clamp(0.0, 0.09)
        };
        let pitch = pitch_motion;
        let model_body = if is_hit {
            mix_rgb(pal.body, [255, 255, 255], 0.75)
        } else {
            pal.body
        };
        let mut model_palette = *pal;
        model_palette.body = model_body;
        let blink_phase = motion_t.rem_euclid(BLINK_PERIOD);
        let model_scale = PLAYER_ART_SCALE * if is_dashing { 1.0 } else { 1.0 + breath };
        let first_face = alpha_batch.instances.len();
        draw_player_ship(
            self.look,
            alpha_batch,
            add_batch,
            [px, py],
            model_facing,
            gaze_off,
            model_scale,
            roll,
            pitch,
            motion_t,
            flicker_alpha,
            !reduce_motion && blink_phase > BLINK_PERIOD - BLINK_CLOSED_S,
            hp_frac <= WORRY_HP_FRAC,
            is_boosting,
            0,
            laser_active,
            reduce_motion,
            &model_palette,
        );

        if is_dashing && !reduce_motion && dash_dir.length_squared() > 1e-4 {
            let along = crate::sim::math::to_iso_vec(dash_dir.normalized()).normalized();
            stretch(&mut alpha_batch.instances[first_face..], [px, py], along, 1.24, 0.84);
        }
        if hp_frac < WORRY_HP_FRAC {
            // Burn where this hull's damage point sits at the current heading.
            let [dx, dy, dz] = hull.damage;
            let (s, c) = self.model_yaw.sin_cos();
            let (wx, wy) = (dx * c - dy * s, dx * s + dy * c);
            let at = [
                px + (wx - wy) * crate::sim::config::ISO_SCALE_X * PLAYER_ART_SCALE,
                py + ((wx + wy) * crate::sim::config::ISO_SCALE_Y + dz * 0.82) * PLAYER_ART_SCALE,
            ];
            draw_damage(alpha_batch, add_batch, at[0] + 13.0, at[1] - 9.0, motion_t, reduce_motion);
        }
        self.draw_shield(
            alpha_batch,
            add_batch,
            [px, py],
            aim,
            shield,
            motion_t,
            flicker_alpha,
            reduce_motion,
        );
    }
}

/// Squash and stretch the pod's mesh triangles along the dash direction.
fn stretch(instances: &mut [SdfInstance], center: [f32; 2], axis: Vec2, along: f32, across: f32) {
    let map = |p: [f32; 2]| {
        let (dx, dy) = (p[0] - center[0], p[1] - center[1]);
        let a = (dx * axis.x + dy * axis.y) * along;
        let b = (dy * axis.x - dx * axis.y) * across;
        [
            center[0] + a * axis.x - b * axis.y,
            center[1] + a * axis.y + b * axis.x,
        ]
    };
    // Kind 4 is a triangle: its corners are p0, p1 and params.xy.
    for i in instances.iter_mut().filter(|i| i.kind == 4) {
        i.p0 = map(i.p0);
        i.p1 = map(i.p1);
        let c = map([i.params[0], i.params[1]]);
        i.params[0] = c[0];
        i.params[1] = c[1];
    }
}

/// A badly damaged hull smokes and shorts out; reduced motion keeps a still wisp.
fn draw_damage(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    x: f32,
    y: f32,
    t: f32,
    reduce_motion: bool,
) {
    for k in 0..3 {
        let life = if reduce_motion {
            0.2 + 0.25 * k as f32
        } else {
            (t * 0.75 + k as f32 / 3.0).fract()
        };
        let drift = (k as f32 - 1.0) * 6.0 - life * 16.0;
        alpha.smoke(
            [x - 4.0 + drift, y + 16.0 + life * 34.0],
            11.0 + life * 14.0,
            life,
            k as f32 * 0.31,
            linear_rgba_f([92, 82, 92], 1.0, 1.0),
        );
    }
    alpha.flame(
        [x - 13.0, y + 9.0],
        7.0,
        19.0,
        1.0,
        if reduce_motion { 0.0 } else { t },
        0.42,
        linear_rgba_f([255, 130, 45], 0.9, 1.0),
    );
    if reduce_motion {
        return;
    }
    for k in 0..2 {
        let cycle = t * 1.9 + k as f32 * 0.47;
        let window = cycle.fract() / 0.4;
        if window >= 1.0 {
            continue;
        }
        let a = (cycle.floor() + k as f32 * 3.0) * 2.4;
        // Kinked in short links: one long chord reads as a straight stick at this size.
        let mut from = [x + a.cos() * 6.0, y + a.sin() * 5.0];
        for link in 1..=3 {
            let reach = 6.0 + link as f32 * 8.0;
            let kink = a + if link % 2 == 0 { -0.45 } else { 0.55 };
            let to = [x + kink.cos() * reach, y + kink.sin() * reach * 0.8];
            add.lightning(
                from,
                to,
                0.8,
                window * 0.6,
                t,
                k as f32 * 0.5 + link as f32 * 0.17,
                linear_rgba_f([255, 170, 70], 0.95, 1.0),
            );
            from = to;
        }
    }
}

/// Death: flash, a main blast with two secondaries, a ground wave, flying hull and smoke.
/// Everything has faded out by `p == 1`.
fn draw_death(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    [x, y]: [f32; 2],
    p: f32,
    pal: &Palette,
    reduce_motion: bool,
) {
    let fade = 1.0 - p * p;
    let floor = y - 14.0;
    alpha.scorch([x, floor], 40.0, p * 0.6, 1.0, 0.63, linear_rgba_f([255, 150, 60], fade, 1.0));
    add.blast_ring(
        [x, floor],
        22.0 + 96.0 * (1.0 - (1.0 - p).powi(3)),
        p,
        0.045,
        0.21,
        linear_rgba_f(pal.glow, 0.6, 1.0),
    );
    for k in 0..4 {
        let born = 0.18 + 0.06 * k as f32;
        let life = ((p - born) / (1.0 - born)).clamp(0.0, 1.0);
        if life > 0.0 {
            let a = k as f32 * 1.9;
            alpha.smoke(
                [x + a.cos() * 24.0 * life, y + a.sin() * 12.0 + 30.0 * life],
                16.0 + 22.0 * life,
                life,
                k as f32 * 0.23,
                linear_rgba_f([58, 50, 62], 0.85, 1.0),
            );
        }
    }
    for (k, (dx, dy, r, born, color)) in [
        (0.0_f32, 0.0_f32, 44.0_f32, 0.0_f32, [255, 165, 60]),
        (-24.0, 12.0, 24.0, 0.14, pal.glow),
        (22.0, -5.0, 27.0, 0.28, [255, 120, 45]),
    ]
    .into_iter()
    .enumerate()
    {
        let life = (p - born) / (0.92 - born);
        if (0.0..1.0).contains(&life) && life + born > 0.0 {
            alpha.fireball(
                [x + dx, y + dy],
                r,
                life,
                0.17 + 0.3 * k as f32,
                linear_rgba_f(color, 1.0, 1.1),
            );
        }
    }
    let out = 1.0 - (1.0 - p) * (1.0 - p);
    for k in 0..9 {
        let a = k as f32 * TAU / 9.0 + 0.4;
        let reach = (38.0 + 13.0 * (k % 4) as f32) * out;
        let at = |q: f32| {
            [
                x + a.cos() * reach * q,
                y + a.sin() * reach * 0.6 * q - 30.0 * p * p * q,
            ]
        };
        alpha.comet(
            at(1.0),
            at(0.6),
            if k % 3 == 0 { 4.6 } else { 3.0 },
            CometStyle::Spark,
            p,
            k as f32 * 0.11,
            linear_rgba_f(if k % 2 == 0 { pal.body } else { [255, 190, 90] }, fade, 1.2),
        );
    }
    if !reduce_motion && p < 0.35 {
        add.star_flash(
            [x, y],
            92.0,
            p / 0.35,
            0.2,
            0.8,
            linear_rgba_f([255, 205, 120], 1.0, 1.1),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_legacy_ship(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    sx: f32,
    sy: f32,
    aim: Vec2,
    is_boosting: bool,
    flame_t: f32,
    shield: i32,
    laser_active: bool,
    damage_flash: f32,
    invinc_timer: f32,
    t: f32,
    fade: f32,
    pal: &Palette,
) {
    let f = if invinc_timer > 0.0 && ((t * 22.0) as i32) % 2 == 0 {
        0.52 * fade
    } else {
        fade
    };
    let fwd = crate::sim::math::to_iso_vec(aim);
    let perp = Vec2::new(-fwd.y, fwd.x);
    let hover = (t * 4.0).sin() * 1.5;
    let cx = sx;
    let cy = sy + hover;

    alpha_batch.ellipse(
        sx,
        sy - 17.0,
        17.0 * fade,
        6.0 * fade,
        0.0,
        linear_rgba_f([4, 6, 12], 0.45 * fade, 1.0),
    );
    let length = if is_boosting { 34.0 } else { 18.0 };
    alpha_batch.comet(
        [cx - fwd.x * 10.0, cy - fwd.y * 10.0],
        [cx - fwd.x * (10.0 + length), cy - fwd.y * (10.0 + length)],
        if is_boosting { 5.5 } else { 3.5 },
        CometStyle::Plasma,
        flame_t,
        0.5,
        linear_rgba_f(
            if is_boosting {
                [255, 140, 55]
            } else {
                LEGACY_GLOW2
            },
            0.9 * f,
            1.1,
        ),
    );

    let hull_col = if damage_flash > 0.0 {
        mix_rgb(pal.body, [255, 255, 255], 0.75)
    } else {
        pal.body
    };
    let nose = [cx + fwd.x * 17.0, cy + fwd.y * 17.0];
    let left_w = [
        cx - fwd.x * 12.0 + perp.x * 12.5,
        cy - fwd.y * 12.0 + perp.y * 12.5,
    ];
    let right_w = [
        cx - fwd.x * 12.0 - perp.x * 12.5,
        cy - fwd.y * 12.0 - perp.y * 12.5,
    ];
    let tail = [cx - fwd.x * 7.5, cy - fwd.y * 7.5];

    alpha_batch.triangle(nose, left_w, tail, linear_rgba_f(hull_col, f, 1.05));
    alpha_batch.triangle(
        nose,
        tail,
        right_w,
        linear_rgba_f(mix_rgb(hull_col, pal.accent, 0.25), f, 1.05),
    );
    add_batch.circle(
        cx + fwd.x * 3.0,
        cy + fwd.y * 3.0,
        3.6,
        linear_rgba_f(pal.eye, f, 1.5),
    );

    if laser_active {
        for k in 0..2 {
            let a = flame_t * 5.0 + k as f32 * std::f32::consts::PI;
            add_batch.lightning(
                [cx + a.cos() * 20.0, cy + a.sin() * 20.0],
                [cx + (a + 1.9).cos() * 20.0, cy + (a + 1.9).sin() * 20.0],
                1.3,
                0.15,
                flame_t,
                k as f32 * 0.5,
                linear_rgba_f([255, 110, 255], f, 1.1),
            );
        }
    }
    if shield > 0 {
        add_batch.bubble(
            [cx, cy],
            26.0,
            (shield as f32 / SHIELD_MAX as f32).min(1.0),
            0.0,
            0.0,
            flame_t,
            linear_rgba_f(SHIELD_CYAN, 0.8 * f, 1.0),
        );
    }
}

/// Live animated ship preview used by the hangar cards and menus.
pub fn draw_ship_preview(
    look: Look,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    cx: f32,
    cy: f32,
    scale: f32,
    t: f32,
    selected: bool,
    locked: bool,
    pal: &Palette,
) {
    let hull = ship_anchors(look.hull);
    let scale = scale * hull.preview;
    let bob = (t * 2.8).sin() * 2.2 * hull.bob * scale;
    let py = cy + bob;
    let tint = |c: [u8; 3]| -> [u8; 3] {
        if locked {
            mix_rgb(c, [24, 30, 44], 0.62)
        } else {
            c
        }
    };

    alpha_batch.ellipse(
        cx,
        cy - 17.5 * scale,
        15.0 * scale,
        5.0 * scale,
        0.0,
        linear_rgba([4, 8, 16], if locked { 65 } else { 110 }, 1.0),
    );

    // A turning pad under the ship, with a shaft of light on the chosen one.
    let floor = [cx, cy - 17.5 * scale];
    // Painted on the floor, under the hull rather than added over it.
    alpha_batch.sigil(
        floor,
        27.0 * scale,
        if selected { 1.0 } else { 0.0 },
        selected,
        if locked { 0.0 } else { t },
        linear_rgba(tint(pal.glow), if locked { 35 } else if selected { 105 } else { 70 }, 1.0),
    );
    if selected && !locked {
        add_batch.light_pillar(
            floor,
            24.0 * scale,
            56.0 * scale,
            t,
            0.4,
            linear_rgba(pal.glow, 42, 1.0),
        );
    }

    let mut preview_palette = *pal;
    if locked {
        preview_palette.body = tint(pal.body);
        preview_palette.accent = tint(pal.accent);
        preview_palette.eye = tint(pal.eye);
        preview_palette.glow = tint(pal.glow);
        preview_palette.trail = tint(pal.trail);
        preview_palette.bullet = tint(pal.bullet);
        preview_palette.cheek = tint(pal.cheek);
    }
    let spin = if locked { 0.0 } else { (t * 0.42).sin() * 0.14 };
    // Nose down and to the right, so the face and the outline both read.
    let heading = -std::f32::consts::PI * 0.56 + spin;
    let blink = !locked && (t + cx * 0.01).rem_euclid(BLINK_PERIOD) > BLINK_PERIOD - BLINK_CLOSED_S;
    draw_player_ship(
        look,
        alpha_batch,
        add_batch,
        [cx, py],
        Vec2::new(heading.cos(), heading.sin()),
        Vec2::ZERO,
        scale,
        if locked { 0.0 } else { (t * 1.6).sin() * 0.035 },
        -0.12,
        t,
        if locked { 0.52 } else { 1.0 },
        blink,
        false,
        false,
        0,
        false,
        locked,
        &preview_palette,
    );
}

/// The vanguard preview, for callers with no ship to show.
#[allow(clippy::too_many_arguments)]
pub fn draw_character_preview(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    cx: f32,
    cy: f32,
    scale: f32,
    t: f32,
    selected: bool,
    locked: bool,
    pal: &Palette,
) {
    draw_ship_preview(Look::default(), alpha_batch, add_batch, cx, cy, scale, t, selected, locked, pal);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Leftmost, rightmost, lowest and highest corner of the hull's mesh triangles.
    fn hull_bounds(art: &mut PlayerVisualState, frame: usize, fps: f32, flash: f32) -> [f32; 4] {
        let (mut alpha, mut add) = (SdfBatch::default(), SdfBatch::default());
        let t = frame as f32 / fps;
        let pal = crate::sim::state::SimState::new(Default::default()).run_skin.palette;
        art.draw(
            &mut alpha, &mut add, 640.0, 360.0, t, t, Vec2::new(200.0, 0.0), Vec2::new(1.0, 0.0), 0.8,
            true, 0, false, Vec2::ZERO, false, false, flash, flash, true, true, false, &pal, &pal,
        );
        let mut b = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
        for i in alpha.instances.iter().filter(|i| i.kind == 4) {
            for p in [i.p0, i.p1, [i.params[0], i.params[1]]] {
                assert!(p[0].is_finite() && p[1].is_finite(), "ship corner is not a number at {fps} FPS");
                b = [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])];
            }
        }
        b
    }

    #[test]
    fn ship_stays_in_place_when_hit_repeatedly_at_any_frame_rate() {
        for fps in [10.0, 20.0, 25.0, 30.0, 60.0, 144.0] {
            let mut art = PlayerVisualState::new();
            for frame in 1..(fps * 6.0) as usize {
                // Several enemies in contact: a fresh hit every quarter second.
                let flash = if (frame as f32 / fps * 4.0).fract() < 0.5 { 0.1 } else { 0.0 };
                let [x0, x1, y0, y1] = hull_bounds(&mut art, frame, fps, flash);
                assert!(
                    x0 > 540.0 && x1 < 740.0 && y0 > 260.0 && y1 < 460.0,
                    "ship left its spot at {fps} FPS, frame {frame}: x {x0}..{x1}, y {y0}..{y1}"
                );
            }
        }
    }
}
