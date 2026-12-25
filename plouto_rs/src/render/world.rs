use std::collections::{HashMap, VecDeque};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, SQRT_2, TAU};

use rayon::prelude::*;

use crate::render::family_fx::{self, FamilyFx};
use crate::render::floor::{FloorGeometryCache, ParallaxStarfield};
use crate::render::models3d::{
    boss_model_scale, boss_model_visual_scale, enemy_model_scale, ENEMY_MODEL_VISUAL_SCALE,
};
use crate::render::particles::ParticleSystem;
use crate::render::models3d::{player_look, ship_anchors};
use crate::render::player_art::PlayerVisualState;
use crate::render::power_fx::{self, PowerFx};
use crate::render::readability;
use crate::render::powerup_art::{draw_powerup_emblem, draw_powerup_pickup};
use crate::render::sdf::{linear_rgba, linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::text::TextBatch;
use crate::render::vfx::CometStyle;
use crate::sim::behaviors::{SwarmMode, BOMBER_WINDUP_SECONDS, SWARM_SURGE_TELEGRAPH_SECONDS};
use crate::sim::bosses::{
    abyss_fan_half_angle, brute_charge_lane, brute_charge_windup_time, brute_leap_progress,
    brute_leap_radius, brute_pound_ramp, eclipse_safe_angle, is_raged, thunder_cage_fan, thunder_cage_lanes, thunder_tripwire_segments,
    trapmaster_sculpted_spike_position, ECLIPSE_GAP_HALF_WIDTH, TRAPMASTER_SPIKE_RADIUS,
    BRUTE_LEAP_TIME, BRUTE_LEAP_WINDUP, BRUTE_STOMP_WINDUP, FAULT_RADIUS,
};
use crate::sim::config::{
    elite_affix_color, enemy_color, powerup_color, AFTERBURN_COLOR, AFTERBURN_CORE_OPACITY,
    AFTERBURN_CORE_RADIUS, AFTERBURN_FLICKER_DEPTH, AFTERBURN_FLICKER_HZ,
    AFTERBURN_GLOW_OPACITY, BOSS_LASER_SWEEP_BASE_DEG, BOSS_LASER_SWEEP_PER_PHASE_DEG, BOSS_RADIUS,
    CHAIN_COLOR, ECHO_COLOR, ELITE_MENDER_RADIUS,
    ELITE_VOLATILE_BLAST_RADIUS, ELITE_WARD_RADIUS, EVENT_FLARE_SECTOR_DEG, EVENT_FLARE_SWEEP,
    EVENT_FLARE_THICKNESS, EVENT_FLARE_WARN, EVENT_METEOR_LIVE, EVENT_METEOR_RADIUS, ISO_SCALE_X, ISO_SCALE_Y,
    REPULSOR_COLOR, SHARD_SHIMMER_DEPTH, SHARD_SHIMMER_RATE, SHARD_STREAK_PX, SHARD_WIDTH_PX,
    SIG_BOMBER_COLOR, SIG_BOSS_COLOR, SIG_BOSS_CORE, SIG_RANGED_COLOR, SIG_SPITTER_COLOR,
    SIG_SPITTER_RADIUS, SNIPER_AIM_SECONDS, SNIPER_LOCK_SECONDS, TANK_DEATH_BLAST_RADIUS,
    ULTRA_BEAM_COLOR, ULTRA_HOLD_SECONDS,
};
use crate::sim::drone::{DroneState, DRONE_RANGE};
use crate::sim::enemy::{
    swarm_formation_key, AttackPhase, Enemy, EnemySubState, ABYSS_GAZE_TELEGRAPH,
    SWARMQUEEN_TELEGRAPH, TRAPMASTER_TELEGRAPH, WOMB_PULSE_TELEGRAPH,
};
use crate::sim::events::ArenaEvent;
use crate::sim::hazards::{GravityField, SHOCK_RING_START};
use crate::sim::signature::worldbreaker_raise;
use crate::sim::math::{iso_to_world_cam, mortar_landing_target, to_iso_cam, Vec2};
use crate::sim::powerup::{is_rare_powerup, timed_active};
use crate::sim::projectile::Projectile;
use crate::sim::skins::Palette;
use crate::sim::state::SimState;
use crate::sim::steer::safe_dir;
use crate::sim::weapons::get_weapon_color;
use crate::ui::theme::{ui_density, ui_world_scale};

const FLAK_LIFT_PX: f32 = 16.0;
/// Screen height of the Juggernaut's leap at the top of its arc.
const BRUTE_LEAP_HEIGHT: f32 = 150.0;
/// Seconds the cracks under a slam take to fade.
const CRACK_SECONDS: f32 = 1.2;
const FOCUS_TRAIL_STEPS: usize = 20;
/// Share of the way the camera leans toward a boss that is entering or broken.
const BOSS_CAMERA_DRIFT: f32 = 0.18;
const ENEMY_HEAD: [u8; 3] = [255, 85, 45];
const GOLD_TRAIL: [u8; 3] = [255, 212, 64];
#[derive(Clone)]
struct TrackedEnemy {
    pos: Vec2,
    color: [u8; 3],
    radius: f32,
    is_boss: bool,
}

/// Scratch output of one enemy, filled on a worker thread and appended in depth order.
#[derive(Default)]
struct ActorScratch {
    alpha: SdfBatch,
    add: SdfBatch,
    facing: HashMap<u64, Vec2>,
    windup: HashMap<u64, f32>,
}

pub struct WorldRenderer {
    /// Running Stormcaller, Absolute Zero and Nova Bomb blasts.
    power_fx: Vec<PowerFx>,
    /// Running family effects, and the paths of seeking shots.
    family_fx: Vec<FamilyFx>,
    trails: family_fx::Trails,
    actor_scratch: Vec<ActorScratch>,
    pub stars: ParallaxStarfield,
    pub floor: FloorGeometryCache,
    pub player_art: PlayerVisualState,
    pub particles: ParticleSystem,
    pub cam_world: Vec2,
    prev_player_pos: Vec2,
    prev_drone_pos: Vec2,
    prev_enemy_map: HashMap<u64, TrackedEnemy>,
    last_model_trail_at: HashMap<u64, f32>,
    model_facing: HashMap<u64, Vec2>,
    // Eased windup strength per enemy id, so the windup tell fades in and out
    // instead of snapping. Same keying and lifetime as model_facing.
    model_windup: HashMap<u64, f32>,
    warden_positions_scratch: Vec<(u64, Vec2)>,
    draw_order_scratch: Vec<(f32, usize)>,
    last_model_turn_at: f32,
    last_player_engine_trail_at: f32,
    rim_pulse: f32,
    last_layout_segment: Option<i32>,
    real_time: f32,
    /// Recent player positions while Focus is active, newest last.
    focus_trail: VecDeque<Vec2>,
    /// Screen-space camera kick from heavy shots, decaying to zero.
    recoil_kick: Vec2,
    /// Broken ground under recent Juggernaut slams: centre and sim time of the blow.
    slam_cracks: Vec<(Vec2, f32)>,
    /// Burn marks of eruptions: centre, sim time of the blow, world radius and tint.
    ground_scars: Vec<(Vec2, f32, f32, [u8; 3])>,
    /// Enemy the touch aim assist is tracking.
    pub aim_lock: Option<u64>,
    /// Eased crowding round the ship, for its marker.
    crowd_level: f32,
    /// Opacity of each enemy's offscreen arrow, so arrows fade in and out.
    arrow_fade: HashMap<u64, f32>,
}

impl Default for WorldRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldRenderer {
    pub fn new() -> Self {
        Self {
            power_fx: Vec::new(),
            family_fx: Vec::new(),
            trails: Default::default(),
            stars: ParallaxStarfield::new(),
            floor: FloorGeometryCache::new(),
            player_art: PlayerVisualState::new(),
            particles: ParticleSystem::new(),
            cam_world: Vec2::ZERO,
            prev_player_pos: Vec2::ZERO,
            prev_drone_pos: Vec2::ZERO,
            prev_enemy_map: HashMap::new(),
            last_model_trail_at: HashMap::new(),
            actor_scratch: Vec::new(),
            model_facing: HashMap::new(),
            model_windup: HashMap::new(),
            warden_positions_scratch: Vec::with_capacity(16),
            draw_order_scratch: Vec::with_capacity(128),
            last_model_turn_at: 0.0,
            last_player_engine_trail_at: -1.0,
            rim_pulse: 0.0,
            last_layout_segment: None,
            real_time: 0.0,
            focus_trail: VecDeque::with_capacity(FOCUS_TRAIL_STEPS),
            recoil_kick: Vec2::ZERO,
            slam_cracks: Vec::new(),
            ground_scars: Vec::new(),
            aim_lock: None,
            crowd_level: 0.0,
            arrow_fade: HashMap::new(),
        }
    }

    pub fn reset(&mut self, state: &SimState) {
        self.power_fx.clear();
        self.family_fx.clear();
        self.trails.clear();
        self.particles.clear();
        self.player_art.reset();
        self.cam_world = state.player.pos * 0.62;
        self.prev_player_pos = state.player.pos;
        self.prev_drone_pos = state.drone.pos;
        self.prev_enemy_map.clear();
        self.last_model_trail_at.clear();
        self.model_facing.clear();
        self.model_windup.clear();
        self.warden_positions_scratch.clear();
        self.draw_order_scratch.clear();
        self.last_model_turn_at = self.real_time;
        self.last_player_engine_trail_at = -1.0;
        self.rim_pulse = 0.0;
        self.focus_trail.clear();
        self.recoil_kick = Vec2::ZERO;
        self.slam_cracks.clear();
        self.ground_scars.clear();
        self.crowd_level = 0.0;
        self.arrow_fade.clear();
        self.last_layout_segment = Some(state.layout_segment);
    }

    pub fn update_camera(
        &mut self,
        state: &SimState,
        view_w: f32,
        view_h: f32,
        cursor_screen: Option<[f32; 2]>,
        dt: f32,
    ) {
        let look = cursor_screen
            .map(|[mx, my]| {
                let w = iso_to_world_cam(mx, my, self.cam_world, view_w, view_h);
                let d = w - state.player.pos;
                if d.length_squared() > 1e-4 {
                    d.normalized()
                } else {
                    Vec2::ZERO
                }
            })
            .unwrap_or(Vec2::ZERO);

        let (move_dir, move_speed) = if state.player.is_dashing {
            (state.player.dash_direction, state.player.dash_speed)
        } else {
            (
                state.player.move_vel.normalized(),
                state.player.move_vel.length(),
            )
        };
        let movement_gain = if cursor_screen.is_some() { 0.55 } else { 1.0 };
        let movement_look = if state.runtime.reduce_motion {
            Vec2::ZERO
        } else {
            move_dir * (move_speed * 0.22).clamp(0.0, 58.0) * movement_gain
        };
        // Boosting pushes the frame further ahead so the burst has room to read.
        let boost_look = if state.player.is_boosting && !state.runtime.reduce_motion {
            move_dir * 26.0
        } else {
            Vec2::ZERO
        };
        // Zoomed in, the frame follows the ship closer so it keeps its place on screen.
        let zoom = if cfg!(target_os = "android") {
            1.0
        } else {
            ui_world_scale(view_w, view_h).max(1.0)
        };
        let mut target =
            state.player.pos * (1.0 - 0.38 / zoom) + look * 48.0 + movement_look + boost_look;
        if !state.runtime.reduce_motion {
            let spotlight = state.enemies.iter().find(|e| {
                !e.is_dead
                    && e.is_boss()
                    && (e.t < BOSS_ENTRY_SECONDS || e.ai.break_gauge.is_broken(state.time))
            });
            if let Some(boss) = spotlight {
                target = target + (boss.pos - target) * BOSS_CAMERA_DRIFT;
            }
        }
        let max_cam = (state.room_radius * (1.0 - 0.44 / zoom)).max(80.0);
        let len_sq = target.length_squared();
        if len_sq > max_cam * max_cam {
            target = target * (max_cam / len_sq.sqrt());
        }

        let k = if state.runtime.reduce_motion {
            1.0
        } else {
            1.0 - (-8.5 * dt.clamp(0.0, 0.05)).exp()
        };
        self.cam_world += (target - self.cam_world) * k;
    }

    pub fn capture_prev(&mut self, state: &SimState) {
        self.prev_player_pos = state.player.pos;
        self.prev_drone_pos = state.drone.pos;
    }

    pub fn on_step_post(
        &mut self,
        state: &SimState,
        events: &[crate::sim::state::SimEvent],
        _view_w: f32,
        _view_h: f32,
    ) {
        let rm = state.runtime.reduce_motion;
        let events = power_fx::absorb(events, state.time, &mut self.power_fx);
        let events = family_fx::absorb(events, state.time, &mut self.family_fx);
        self.trails.record(state);
        // Long guns flash at their own tip.
        self.particles.muzzle_reach = (ship_anchors(player_look(state).hull).muzzle - 29.0).max(0.0);
        self.particles.handle_sim_events(&events, rm);
        if state.focus.is_active(state.time) {
            if self.focus_trail.len() == FOCUS_TRAIL_STEPS {
                self.focus_trail.pop_front();
            }
            self.focus_trail.push_back(state.player.pos);
        } else {
            self.focus_trail.clear();
        }
        // A heavy shot that left the barrel this step shoves the view backwards.
        let shot = state.projectiles.iter().rev().find_map(|p| {
            let strength = match p.weapon_name.as_str() {
                "Heavy Cannon" => 4.0,
                "Hyper Railgun" => 7.0,
                "Siege Mortar" => 5.5,
                _ => return None,
            };
            (p.owner == "player" && p.flight_duration - p.ttl < 0.025)
                .then(|| (p.vel.normalized(), strength))
        });
        if let Some((dir, strength)) = shot.filter(|_| !rm) {
            let back = screen_dir(-dir);
            self.recoil_kick = Vec2::new(back[0], back[1]) * strength;
        }

        self.track_slam_cracks(state);

        // Add restrained engine and ability motes. Reduced-motion mode uses a sparse, slower plume.
        for enemy in state.enemies.iter().filter(|enemy| {
            let b = enemy.behavior.as_str();
            (matches!(b, "chaser" | "bomber") && enemy.vel.length_squared() > 25.0)
                || (b == "charger"
                    && (enemy.ai.sub_state == EnemySubState::ChargerCharging
                        || enemy.ai.charge_brake_t > 0.0))
                || (b == "flyer" && enemy.ai.sub_state == EnemySubState::FlyerDashing)
                || (enemy.is_elite
                    && enemy.elite_affix == "swift"
                    && enemy.ai.dodge_active_left > 0.0)
        }) {
            let b = enemy.behavior.as_str();
            let is_braking = b == "charger" && enemy.ai.charge_brake_t > 0.0;
            let is_swift_dodge =
                enemy.is_elite && enemy.elite_affix == "swift" && enemy.ai.dodge_active_left > 0.0;
            let cadence = if rm {
                0.24
            } else if is_braking || is_swift_dodge {
                0.045
            } else {
                0.085
            };
            if state.time
                - self
                    .last_model_trail_at
                    .get(&enemy.id)
                    .copied()
                    .unwrap_or(-1.0)
                < cadence
            {
                continue;
            }
            self.last_model_trail_at.insert(enemy.id, state.time);
            let direction = if is_swift_dodge && enemy.ai.dodge_direction.length_squared() > 1e-4 {
                enemy.ai.dodge_direction.normalized()
            } else if enemy.vel.length_squared() > 1e-4 {
                enemy.vel.normalized()
            } else {
                Vec2::new(1.0, 0.0)
            };
            if is_braking {
                let perp = direction.perp();
                for side in [-1.0_f32, 1.0] {
                    self.particles.emit_sparks(
                        enemy.pos + perp * (side * 12.0),
                        [255, 192, 92],
                        if rm { 1 } else { 2 },
                        if rm { 24.0 } else { 58.0 },
                        0.20,
                        1.8,
                        Some((-direction + perp * (side * 0.55)).normalized()),
                        0.32,
                    );
                }
                continue;
            }
            let back_off = match b {
                "chaser" => 16.0,
                "charger" => 22.0,
                "flyer" => 18.0,
                _ => 13.0,
            };
            let rear = enemy.pos - direction * back_off;
            let color = match b {
                "chaser" => [80, 210, 255],
                "flyer" => [130, 240, 255],
                "charger" => [255, 152, 56],
                _ if is_swift_dodge => [155, 245, 255],
                _ => [255, 142, 58],
            };
            self.particles.emit(
                rear,
                color,
                if rm { 1 } else { 2 },
                if rm {
                    14.0
                } else if is_swift_dodge || b == "flyer" {
                    46.0
                } else {
                    34.0
                },
                if rm { 0.16 } else { 0.24 },
                if rm { 1.4 } else { 2.0 },
                Some(-direction),
                if rm { 0.12 } else { 0.32 },
                true,
            );
        }
        let player_speed = state.player.move_vel.length();
        let player_trail_cadence = if rm {
            0.24
        } else if state.player.is_boosting {
            0.045
        } else {
            0.12
        };
        if !state.player.is_dashing
            && (state.player.is_boosting || player_speed > 70.0)
            && state.time - self.last_player_engine_trail_at >= player_trail_cadence
        {
            self.last_player_engine_trail_at = state.time;
            let aim = state.player.move_vel.normalized();
            let rear = state.player.pos - aim * 15.0;
            let palette = state.run_skin.ship_palette();
            // A running surge tints the engine: speed first, then damage, then fire.
            let surge_tint = [
                ("speed", state.player.surge_speed),
                ("damage", state.player.surge_damage),
                ("firerate", state.player.surge_fire),
            ]
            .iter()
            .find(|(_, surge)| surge.tier_at(state.time) > 0)
            .map(|(kind, _)| powerup_color(kind));
            self.particles.emit(
                rear,
                if state.player.is_boosting {
                    [255, 150, 58]
                } else {
                    surge_tint.unwrap_or(palette.trail)
                },
                if rm { 1 } else { 2 },
                if rm {
                    16.0
                } else if state.player.is_boosting {
                    52.0
                } else {
                    30.0
                },
                if rm { 0.18 } else { 0.28 },
                if rm { 1.6 } else { 2.2 },
                Some(-aim),
                if rm { 0.14 } else { 0.42 },
                true,
            );
        }

        if let Some(previous) = self.last_layout_segment {
            if previous != state.layout_segment && state.runtime.enable_rim_pulse && !rm {
                self.rim_pulse = self.rim_pulse.max(0.9);
            }
        }
        self.last_layout_segment = Some(state.layout_segment);

        // Emit enemy dissolve bursts for any tracked enemy missing in the new frame
        let live_ids: std::collections::HashSet<u64> = state.enemies.iter().map(|e| e.id).collect();
        self.last_model_trail_at
            .retain(|id, _| live_ids.contains(id));
        self.model_facing.retain(|id, _| live_ids.contains(id));
        self.model_windup.retain(|id, _| live_ids.contains(id));
        let mut dropped = Vec::new();
        for (&id, tr) in &self.prev_enemy_map {
            if !live_ids.contains(&id) {
                dropped.push((id, tr.clone()));
            }
        }
        for (id, tr) in dropped {
            self.prev_enemy_map.remove(&id);
            if !rm {
                self.particles.burst_dissolve(
                    tr.pos,
                    tr.color,
                    if tr.is_boss { 16 } else { 9 },
                    tr.radius,
                    if tr.is_boss { 1.35 } else { 1.0 },
                );
            }
        }

        // Update tracked enemy positions for dissolve bursts next frame
        for e in &state.enemies {
            let col = enemy_color(&e.behavior, state.runtime.colorblind_palette);
            self.prev_enemy_map.insert(
                e.id,
                TrackedEnemy {
                    pos: e.pos,
                    color: col,
                    radius: e.radius,
                    is_boss: e.behavior.starts_with("boss_"),
                },
            );
        }

        // Trigger rim pulse when arena shake impulses occur
        if state.runtime.enable_rim_pulse && state.shake > 2.0 {
            self.rim_pulse = self.rim_pulse.max((state.shake / 10.0).clamp(0.25, 1.0));
        }

        // Track player dash afterimages
        let trail_col = state
            .run_skin
            .dash_color()
            .unwrap_or_else(|| state.run_skin.ship_palette().trail);
        self.player_art.reset_hold_check(state);
        self.particles.track_dash(
            state.time,
            state.player.is_dashing,
            state.player.pos,
            state.player.dash_direction,
            trail_col,
            state.runtime.enable_dash_afterimage,
            rm,
        );
    }

    /// A damaging ring that has just left the Juggernaut's blow cracks the floor and kicks up dust.
    fn track_slam_cracks(&mut self, state: &SimState) {
        let now = state.time;
        self.slam_cracks
            .retain(|&(_, at)| now >= at && now - at < CRACK_SECONDS);
        self.ground_scars
            .retain(|&(_, at, _, _)| now >= at && now - at < SCAR_SECONDS);
        for tr in &state.traps {
            let tint = match tr.kind.as_str() {
                "slam" => [255, 96, 44],
                "womb_pulse" => [206, 84, 232],
                _ => continue,
            };
            let at = now - (tr.t - tr.armed_delay);
            if tr.t >= tr.armed_delay
                && !self.ground_scars.iter().any(|&(pos, born, _, _)| {
                    (pos - tr.pos).length_squared() < 25.0 && (born - at).abs() < 0.3
                })
            {
                self.ground_scars.push((tr.pos, at, tr.radius, tint));
            }
        }
        let fresh = SHOCK_RING_START + 10.0;
        for ring in state.shock_rings.iter().filter(|r| {
            r.source == "boss_brute"
                && r.damage > 0
                && r.delay <= 0.0
                && r.radius > SHOCK_RING_START
                && r.radius <= fresh
        }) {
            // Twin rings and slow time report one blow several times.
            if self.slam_cracks.iter().any(|&(at_pos, at)| {
                (at_pos - ring.center).length_squared() < 25.0 && now - at < 0.5
            }) {
                continue;
            }
            self.slam_cracks.push((ring.center, now));
            if !state.runtime.reduce_motion {
                for (color, count, speed, size) in
                    [([168, 132, 102], 30, 170.0, 4.0), ([255, 150, 60], 14, 250.0, 2.2)]
                {
                    self.particles.emit_sparks(
                        ring.center,
                        color,
                        count,
                        speed,
                        0.5,
                        size,
                        None,
                        TAU,
                    );
                }
            }
        }
    }

    pub fn tick_visual_dt(&mut self, dt: f32) {
        self.recoil_kick = self.recoil_kick * (-14.0 * dt).exp();
        self.real_time += dt;
        self.particles.tick(dt);
        self.rim_pulse = (self.rim_pulse - dt * 2.4).max(0.0);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_menu_backdrop(
        &mut self,
        alpha_batch: &mut SdfBatch,
        add_batch: &mut SdfBatch,
        view_w: f32,
        view_h: f32,
        dt: f32,
        reduce_motion: bool,
    ) {
        self.real_time += dt;
        let t = if reduce_motion { 0.0 } else { self.real_time };
        self.stars.mood = None;
        self.stars.sector = 0;
        self.stars
            .draw(alpha_batch, add_batch, view_w, view_h, t, None, 0.25, true);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_world(
        &mut self,
        state: &SimState,
        alpha: f32,
        view_w: f32,
        view_h: f32,
        aim_dir: Vec2,
        cursor_screen: Option<[f32; 2]>,
        show_reticle: bool,
        world_alpha: &mut SdfBatch,
        world_add: &mut SdfBatch,
        ui_alpha: &mut SdfBatch,
        ui_text: &mut TextBatch,
        ui_scale: f32,
    ) -> WorldPostState {
        // Desktop view zoom: the scene is laid out for a smaller view, then scaled up to fill
        // the screen, so culling and backgrounds follow what is really visible.
        let zoom = if cfg!(target_os = "android") {
            1.0
        } else {
            ui_world_scale(view_w, view_h)
        };
        let (screen_w, screen_h) = (view_w, view_h);
        let (view_w, view_h) = (view_w / zoom, view_h / zoom);
        let rm = state.runtime.reduce_motion;
        let motion_t = if rm { 0.0 } else { state.time };
        let interp = alpha.clamp(0.0, 1.0);
        let model_turn_dt = (self.real_time - self.last_model_turn_at).clamp(0.0, 0.05);
        self.last_model_turn_at = self.real_time;

        // Compute deterministic shake offset for this render instant
        let shake_amp = state.shake * state.runtime.shake_scale;
        // Decaying value noise rather than a sine: impacts read as rattle, not a metronome.
        let shake = if shake_amp > 0.05 && !rm {
            let t = self.real_time * 31.0;
            let sx = (value_noise_1d(t, 0x51) * 2.0 - 1.0) * shake_amp;
            let sy = (value_noise_1d(t, 0xA3) * 2.0 - 1.0) * shake_amp * 0.7;
            Vec2::new(sx, sy)
        } else {
            Vec2::ZERO
        };

        let shake = if rm { shake } else { shake + self.recoil_kick };
        let player_pos = lerp_v2(self.prev_player_pos, state.player.pos, interp);
        let boss_alive = state
            .enemies
            .iter()
            .any(|e| e.behavior.starts_with("boss_") && !e.is_dead);
        let combat_intensity = ((state.enemies.len() as f32 / 14.0)
            + if boss_alive { 0.35 } else { 0.0 })
        .clamp(0.0, 1.0);

        let cam = self.cam_world;
        // 1. Background & Starfield
        self.stars.sector = state.layout_segment;
        // Each sector brings its colours; they cross over during the warp.
        let warp = sector_warp(state);
        let (floor_mood, sky_mood) = sector_mood(state, warp);
        self.stars.mood = sky_mood;
        self.floor.mood = floor_mood;
        self.stars.round_floor = (state.map_type == crate::sim::config::MAP_CIRCLE).then(|| {
            let (x, y) = to_iso_cam(Vec2::ZERO, cam, view_w, view_h, shake);
            ([x, y], state.room_radius * SQRT_2 * ISO_SCALE_X)
        });
        self.stars.draw(
            world_alpha,
            world_add,
            view_w,
            view_h,
            motion_t,
            Some(cam),
            combat_intensity,
            state.runtime.enable_parallax_stars,
        );

        // 2. Arena Floor
        let floor_segment_seed = state.layout_seed
            ^ (state.layout_segment.max(0) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.floor.draw_cam(
            world_alpha,
            world_add,
            &state.map_type,
            state.layout_segment,
            state.room_radius,
            floor_segment_seed,
            cam,
            view_w,
            view_h,
            shake,
            motion_t,
            self.rim_pulse,
        );

        // 3. Arena Event Visuals (`NebulaCloud` / `MeteorShower` / `SolarFlare`)
        if let Some(ev) = &state.arena_event {
            draw_arena_event(
                ev,
                state.room_radius,
                cam,
                view_w,
                view_h,
                shake,
                motion_t,
                rm,
                world_alpha,
                world_add,
            );
        }

        // 3b. Arena-shape signature mechanic overlays
        match state.map_type.as_str() {
            crate::sim::config::MAP_DONUT => {
                let phase = state
                    .arena_mechanic_timer
                    .rem_euclid(crate::sim::objectives::DONUT_PULSE_INTERVAL);
                let warn_at = crate::sim::objectives::DONUT_PULSE_INTERVAL
                    - crate::sim::objectives::DONUT_PULSE_WARN;
                if phase >= warn_at {
                    let frac = ((phase - warn_at) / crate::sim::objectives::DONUT_PULSE_WARN)
                        .clamp(0.0, 1.0);
                    let (ox, oy) = to_iso_cam(Vec2::ZERO, cam, view_w, view_h, shake);
                    let pr = state.room_radius
                        * (crate::sim::config::DONUT_INNER_RATIO + frac * 0.42)
                        * SQRT_2
                        * ISO_SCALE_X;
                    // The core gathers energy, then the front rolls out.
                    let core = ground_px(state.room_radius * crate::sim::config::DONUT_INNER_RATIO);
                    world_alpha.vortex([ox, oy], core, 2.4, motion_t, linear_rgba_f([92, 214, 255], 0.55 * frac, 1.0));
                    world_add.blast_ring([ox, oy], pr, 0.45 - 0.4 * frac, 0.018 + 0.02 * frac, 0.4, linear_rgba_f([110, 232, 255], 0.3 + 0.4 * frac, 1.0));
                }
            }
            crate::sim::config::MAP_CROSS => {
                let active_arm =
                    crate::sim::objectives::cross_surge_active_arm(state.arena_mechanic_timer);
                let half_w = state.room_radius * crate::sim::config::CROSS_ARM_RATIO * 0.72;
                let span = state.room_radius * 0.94;
                let (along, across) = if active_arm == 0 {
                    (Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0))
                } else {
                    (Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0))
                };
                let at = |u: f32, v: f32| {
                    let (x, y) = to_iso_cam(along * u + across * v, cam, view_w, view_h, shake);
                    [x, y]
                };
                world_alpha.quad(
                    at(-span, half_w),
                    at(span, half_w),
                    at(span, -half_w),
                    at(-span, -half_w),
                    linear_rgba_f([60, 170, 220], 0.05, 1.0),
                );
                // Energy runs along both edges of the lane, with sparks streaming between.
                let cyan = [96, 224, 255];
                for side in [-1.0_f32, 1.0] {
                    world_add.energy_beam(at(-span, half_w * side), at(span, half_w * side), 5.0, 0.5, motion_t, 0.2 + 0.3 * side, linear_rgba_f(cyan, 0.8, 1.0));
                }
                for i in 0..16 {
                    let h = hash_u32(i * 2741 + 5);
                    let u = (h * 7.0 + motion_t * (0.22 + 0.12 * h)).fract() * 2.0 - 1.0;
                    let v = (hash_u32(i * 911 + 3) * 2.0 - 1.0) * half_w * 0.85;
                    let fade = 1.0 - u * u;
                    world_add.comet(
                        at(u * span, v),
                        at(u * span - 70.0, v),
                        2.2,
                        CometStyle::Spark,
                        motion_t,
                        h,
                        linear_rgba_f(cyan, 0.65 * fade, 1.0),
                    );
                }
            }
            _ => {}
        }

        // 3c. Mid-wave interactive risk/reward objective (Overcharge Ring / Loot Drone)
        if let Some(obj) = &state.objective {
            match obj {
                crate::sim::objectives::ArenaObjective::CaptureRing(c) => {
                    let (cx, cy) = to_iso_cam(c.pos, cam, view_w, view_h, shake);
                    let r = c.radius * SQRT_2 * ISO_SCALE_X;
                    let tone = if c.progress > 0.02 {
                        [115, 255, 210]
                    } else {
                        [255, 216, 108]
                    };
                    // Rune circle whose outer band lights up with the capture.
                    world_alpha.ellipse_glow(cx, cy, r, r * GROUND_SQUASH, 0.9, linear_rgba_f([4, 10, 14], 0.45, 1.0));
                    world_add.sigil([cx, cy], r / 0.94, c.progress, true, motion_t, linear_rgba_f(tone, 0.55 + 0.3 * c.progress, 1.0));
                    world_add.light_pillar([cx, cy], r * 0.34, 46.0 + 90.0 * c.progress, motion_t, 0.6, linear_rgba_f(tone, 0.45 + 0.55 * c.progress, 1.0));
                }
                crate::sim::objectives::ArenaObjective::LootDrone(d) => {
                    let (dx, dy) = to_iso_cam(d.pos, cam, view_w, view_h, shake);
                    let r = d.radius * SQRT_2 * ISO_SCALE_X * 0.8;
                    let col = if d.hit_flash > 0.0 {
                        [255, 255, 255]
                    } else {
                        [255, 216, 88]
                    };
                    let gold = [255, 200, 60];
                    world_add.sigil([dx, dy - r * 0.9], r * 1.8, 1.0, false, motion_t * 2.0, linear_rgba_f(gold, 0.6, 1.0));
                    world_add.light_pillar([dx, dy - r * 0.9], r * 0.9, r * 4.2, motion_t, 0.3, linear_rgba_f(gold, 0.85, 1.1));
                    world_add.glow(dx, dy, r * 2.0, 1.8, linear_rgba_f(gold, 0.35, 1.0));
                    let a = motion_t * 3.2;
                    let pts = [
                        [dx + a.cos() * r, dy + a.sin() * r * 0.72],
                        [dx - a.sin() * r, dy + a.cos() * r * 0.72],
                        [dx - a.cos() * r, dy - a.sin() * r * 0.72],
                        [dx + a.sin() * r, dy - a.cos() * r * 0.72],
                    ];
                    world_alpha.quad(
                        pts[0],
                        pts[1],
                        pts[2],
                        pts[3],
                        linear_rgba_f(col, 0.96, 1.0),
                    );
                    let hp_frac = (d.hp as f32 / d.max_hp.max(1) as f32).clamp(0.0, 1.0);
                    let bw = 38.0;
                    world_alpha.rect(
                        dx - bw * 0.5,
                        dy + r + 8.0,
                        bw,
                        4.0,
                        linear_rgba_f([12, 16, 24], 0.85, 1.0),
                    );
                    world_alpha.rect(
                        dx - bw * 0.5,
                        dy + r + 8.0,
                        bw * hp_frac,
                        4.0,
                        linear_rgba_f([255, 224, 96], 0.95, 1.0),
                    );
                }
            }
        }

        // Show the exact locked Mortar landing point and blast radius while
        // aiming. The simulation uses the same target resolver on fire.
        if show_reticle && state.player.current_weapon.projectile_type == "mortar" {
            let aim_target = cursor_screen
                .map(|[mx, my]| iso_to_world_cam(mx, my, cam, screen_w, screen_h))
                .unwrap_or_else(|| player_pos + aim_dir.normalized() * 360.0);
            let landing = mortar_landing_target(
                player_pos,
                aim_target,
                aim_dir,
                state.room_radius,
                &state.map_type,
            );
            let (lx, ly) = to_iso_cam(landing, cam, view_w, view_h, shake);
            let radius = crate::sim::config::PLAYER_MORTAR_BLAST_RADIUS * SQRT_2 * ISO_SCALE_X;
            // The player's own landing marker: empty and cool so it never reads as danger.
            let own = get_weapon_color("mortar");
            let aspect = ISO_SCALE_Y / ISO_SCALE_X;
            world_alpha.ring(lx, ly, radius, radius * aspect, 1.6, linear_rgba_f(own, 0.6, 1.0));
            for (dx, dy) in [(1.0_f32, 0.0_f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                world_alpha.line(
                    lx + dx * 5.0,
                    ly + dy * 5.0 * aspect,
                    lx + dx * 11.0,
                    ly + dy * 11.0 * aspect,
                    1.8,
                    linear_rgba_f([255, 236, 200], 0.85, 1.0),
                );
            }
        }

        // 3d. Burn marks left by explosions
        self.particles.draw_floor(world_alpha, cam, view_w, view_h, shake);

        // 4. Afterburn Fire Trail
        if (state.runtime.enable_afterburn || crate::sim::ships::leaves_fire(state))
            && !state.afterburn.segments.is_empty()
        {
            let trail_col = state.run_skin.dash_color().unwrap_or(AFTERBURN_COLOR);
            let flicker = if rm {
                1.0
            } else {
                1.0 - AFTERBURN_FLICKER_DEPTH
                    * (0.5 + 0.5 * (motion_t * TAU * AFTERBURN_FLICKER_HZ).sin())
            };
            let rx = ground_px(AFTERBURN_CORE_RADIUS);
            let life = |born: f32, ttl: f32| (1.0 - (state.time - born) / ttl.max(0.01)).clamp(0.0, 1.0);
            // Scorch under every segment first, so the flames merge into one trail.
            for seg in &state.afterburn.segments {
                let left = life(seg.born_at, seg.ttl);
                if left <= 0.01 {
                    continue;
                }
                let (sx, sy) = to_iso_cam(seg.pos, cam, view_w, view_h, shake);
                world_alpha.scorch([sx, sy], rx * 1.5, 1.0 - left, 1.0, seed_at(seg.pos), linear_rgba_f(trail_col, 0.8 * left.sqrt(), 1.0));
                world_add.ellipse_glow(sx, sy + 4.0, rx * 2.0, rx * 1.3, 1.8, linear_rgba_f(trail_col, (AFTERBURN_GLOW_OPACITY as f32 / 255.0) * 0.35 * left * flicker, 1.0));
            }
            for seg in &state.afterburn.segments {
                let left = life(seg.born_at, seg.ttl);
                if left <= 0.01 {
                    continue;
                }
                let (sx, sy) = to_iso_cam(seg.pos, cam, view_w, view_h, shake);
                let seed = seed_at(seg.pos);
                let grown = left.sqrt();
                let tint = linear_rgba_f(trail_col, AFTERBURN_CORE_OPACITY as f32 / 255.0, 1.05);
                for (dx, s) in [(-0.35, 0.75), (0.3, 1.0)] {
                    world_alpha.flame([sx + dx * rx, sy - 5.0], rx * 0.95 * s, rx * (2.0 + seed) * s * grown, grown * flicker, motion_t, (seed + dx).fract(), tint);
                }
            }
        }

        // 5. Repulsor & Echo Expanding Shockwave Rings
        for rr in &state.repulsor.rings {
            let p = ((state.time - rr.started_at) / rr.ttl.max(0.01)).clamp(0.0, 1.0);
            let (sx, sy) = to_iso_cam(rr.pos, cam, view_w, view_h, shake);
            let rx = ground_px(220.0 * (0.15 + 0.85 * p));
            let seed = seed_at(rr.pos);
            // A pressure wave: heavy front, a thinner echo behind it and a little lifted dust.
            world_add.blast_ring([sx, sy], rx, 0.2 + 0.65 * p, 0.035, seed, linear_rgba_f(REPULSOR_COLOR, 0.8, 1.0));
            world_add.blast_ring([sx, sy], rx * 0.76, 0.35 + 0.65 * p, 0.022, seed + 0.5, linear_rgba_f([96, 170, 255], 0.7, 1.0));
            for i in 0..10 {
                let at = on_ground([sx, sy], rx * 0.86, i as f32 * (TAU / 10.0) + seed * TAU);
                world_alpha.smoke(at, 10.0 + 10.0 * p, 0.2 + 0.7 * p, (seed + i as f32 * 0.13).fract(), linear_rgba_f([92, 118, 146], 0.55, 1.0));
            }
            if !rm && p < 0.3 {
                world_add.star_flash([sx, sy + 10.0], 46.0, p / 0.3, 0.3, 0.5, linear_rgba_f(REPULSOR_COLOR, 0.8, 1.0));
            }
        }
        for er in &state.echo_rings {
            let p = ((state.time - er.started_at) / er.ttl.max(0.01)).clamp(0.0, 1.0);
            let (sx, sy) = to_iso_cam(er.pos, cam, view_w, view_h, shake);
            let rx = ground_px(34.0 * (0.25 + 0.75 * p));
            world_add.blast_ring([sx, sy], rx, 0.6 * p, 0.07, seed_at(er.pos), linear_rgba_f(ECHO_COLOR, 0.95, 1.1));
            if !rm && p < 0.6 {
                world_add.star_flash([sx, sy + 6.0], rx * 0.8, p / 0.6, 0.8, 0.3, linear_rgba_f(ECHO_COLOR, 0.8, 1.0));
            }
        }

        // Burn marks that outlive an eruption.
        for &(pos, at, radius, tint) in &self.ground_scars {
            let age = state.time - at;
            if age < ERUPTION_SECONDS {
                continue;
            }
            let u = (age / SCAR_SECONDS).clamp(0.0, 1.0);
            let (sx, sy) = to_iso_cam(pos, cam, view_w, view_h, shake);
            let rx = ground_px(radius);
            let seed = seed_at(pos);
            world_alpha.scorch([sx, sy], rx * 1.08, u, 1.0, seed, linear_rgba_f(tint, 0.9, 1.0));
            for i in 0..4 {
                let p = on_ground([sx, sy], rx * 0.5, i as f32 * FRAC_PI_2 + seed * TAU);
                world_alpha.smoke([p[0], p[1] + 30.0 * u], rx * 0.25, 0.3 + 0.7 * u, (seed + 0.21 * i as f32).fract(), linear_rgba_f(SMOKE_DARK, 0.55, 1.0));
            }
        }

        // Cracked floor under slams: jagged dark splits with an ember core.
        for &(pos, at) in &self.slam_cracks {
            let fade = (1.0 - (state.time - at) / CRACK_SECONDS).clamp(0.0, 1.0);
            // The blow itself: a burst of fire and dust over in a quarter second.
            let burst = ((state.time - at) / 0.25).clamp(0.0, 1.0);
            draw_slam_cracks(world_alpha, pos, fade, |p| {
                to_iso_cam(p, cam, view_w, view_h, shake)
            });
            if burst < 1.0 {
                let (bx, by) = to_iso_cam(pos, cam, view_w, view_h, shake);
                world_alpha.fireball([bx, by + 8.0], ground_px(46.0), 0.15 + 0.8 * burst, seed_at(pos), linear_rgba_f([255, 132, 54], 0.9, 1.0));
                if !rm {
                    world_add.blast_ring([bx, by], ground_px(40.0 + 70.0 * burst), burst, 0.09, seed_at(pos), linear_rgba_f([255, 176, 104], 0.8, 1.1));
                }
            }
        }

        // Ground shockwaves: a rolling wall of dust with a hot leading edge.
        for ring in state.shock_rings.iter().filter(|r| r.delay <= 0.0) {
            let (cx, cy) = to_iso_cam(ring.center, cam, view_w, view_h, shake);
            let life = 1.0 - (ring.radius / ring.max_radius.max(1.0)).clamp(0.0, 1.0);
            let spent = if ring.hit_done { 0.45 } else { 1.0 };
            draw_shock_ring(world_alpha, world_add, [cx, cy], ring.radius, ring.band, life, spent, ring.color);
        }

        // 6. Traps
        let fire_road: Vec<([f32; 2], f32, f32, f32)> = state
            .traps
            .iter()
            .filter(|tr| tr.kind == "fire_trail")
            .map(|tr| {
                let (sx, sy) = to_iso_cam(tr.pos, cam, view_w, view_h, shake);
                let rx = ground_px(tr.radius) * (tr.t / 0.18).clamp(0.0, 1.0);
                ([sx, sy], rx, (tr.ttl / 0.6).clamp(0.0, 1.0), seed_at(tr.pos))
            })
            .collect();
        draw_fire_road(world_alpha, world_add, &fire_road, motion_t);
        for (tr_i, tr) in state.traps.iter().enumerate() {
            let (sx, sy) = to_iso_cam(tr.pos, cam, view_w, view_h, shake);
            let at = [sx, sy];
            let tr_clock = if rm { 0.0 } else { tr.t };
            let rx = ground_px(tr.radius);
            let seed = seed_at(tr.pos);
            let armed = tr.t >= tr.armed_delay;
            let prog = (tr.t / tr.armed_delay.max(0.01)).clamp(0.0, 1.0);
            // Stakes show who they are chained to while they count down.
            if tr.kind == "nexus_stake" {
                for other in state.traps.iter().skip(tr_i + 1) {
                    if other.kind == "nexus_stake" && (other.pos - tr.pos).length_squared() <= 180.0 * 180.0 {
                        let (ox, oy) = to_iso_cam(other.pos, cam, view_w, view_h, shake);
                        world_add.lightning([sx, sy + 18.0], [ox, oy + 18.0], 1.4, 0.0, motion_t, seed, linear_rgba_f([255, 78, 125], 0.6, 1.1));
                    }
                }
            }
            if !armed
                && matches!(
                    tr.kind.as_str(),
                    "mine" | "molten_pool" | "acid_pool" | "spore_pod" | "nexus_stake" | "spike"
                )
            {
                let tint = match tr.kind.as_str() {
                    "mine" => [255, 150, 70],
                    "molten_pool" => [255, 120, 40],
                    "acid_pool" => [150, 230, 70],
                    "spore_pod" => [180, 235, 90],
                    "nexus_stake" => [255, 90, 140],
                    _ => [235, 170, 90],
                };
                draw_ground_warning(
                    world_alpha,
                    at,
                    rx,
                    prog,
                    tint,
                    tr.armed_delay - tr.t,
                    motion_t,
                    rm,
                );
                draw_trap_device(&tr.kind, world_alpha, world_add, at, rx, prog, false, seed, tr_clock);
                continue;
            }
            match tr.kind.as_str() {
                "slam" | "slam_warn" | "womb_pulse" | "womb_warn" | "meteor" => {
                    let is_warn = matches!(tr.kind.as_str(), "slam_warn" | "womb_warn");
                    let is_hit = matches!(tr.kind.as_str(), "slam" | "womb_pulse");
                    if (is_hit && !armed) || (is_warn && armed) {
                        continue;
                    }
                    let tint = match tr.kind.as_str() {
                        "womb_warn" => [150, 110, 255],
                        "womb_pulse" => [206, 84, 232],
                        "meteor" => [255, 140, 50],
                        "slam_warn" => [255, 80, 64],
                        _ => [255, 96, 44],
                    };
                    if !armed {
                        draw_ground_warning(
                            world_alpha,
                            at,
                            rx,
                            prog,
                            tint,
                            tr.armed_delay - tr.t,
                            motion_t,
                            rm,
                        );
                        continue;
                    }
                    let age = tr.t - tr.armed_delay;
                    let u = (age / (age + tr.ttl).max(0.01)).clamp(0.0, 1.0);
                    draw_eruption(world_alpha, world_add, at, rx, u, seed, tint, tr.kind == "womb_pulse", tr_clock, rm);
                }
                "mine" | "spike" | "spore_pod" | "nexus_stake" => {
                    draw_trap_device(&tr.kind, world_alpha, world_add, at, rx, prog, armed, seed, tr_clock);
                }
                // Drawn together before this loop.
                "fire_trail" => {}
                "acid_pool" => {
                    let fade = (tr.ttl / 0.6).clamp(0.0, 1.0);
                    let grow = (tr.t / 0.18).clamp(0.0, 1.0);
                    world_alpha.acid_pool(at, rx / 0.92, grow, tr_clock, seed, linear_rgba_f([140, 236, 56], fade, 1.05));
                    for i in 0..3 {
                        let cycle = (tr_clock * 0.55 + i as f32 / 3.0 + seed).fract();
                        let p = on_ground(at, rx * 0.5, i as f32 * 2.3 + seed * TAU);
                        world_alpha.smoke([p[0], p[1] + 8.0 + 26.0 * cycle], rx * 0.22, 0.1 + 0.85 * cycle, (seed + i as f32 * 0.29).fract(), linear_rgba_f([102, 164, 52], 0.5 * fade * grow, 1.0));
                    }
                }
                "molten_pool" => {
                    let fade = (tr.ttl / 0.6).clamp(0.0, 1.0);
                    let grow = ((tr.t - tr.armed_delay) / 0.2 + 0.4).clamp(0.0, 1.0);
                    world_alpha.scorch(at, rx * 1.25, 0.1, 0.8, seed, linear_rgba_f([255, 100, 30], fade, 1.0));
                    world_alpha.molten_pool(at, rx / 0.9, grow, tr_clock, seed, linear_rgba_f([255, 100, 32], fade, 1.1));
                    for i in 0..3 {
                        let h = (seed + i as f32 * 0.31).fract();
                        let p = on_ground(at, rx * (0.25 + 0.4 * h), i as f32 * 2.2 + seed * TAU);
                        world_alpha.flame(p, rx * 0.14, rx * (0.35 + 0.3 * h), 0.85 * fade * grow, tr_clock, h, linear_rgba_f([255, 120, 32], 0.9, 1.05));
                    }
                }
                _ => {
                    world_alpha.danger_zone(at, rx / 0.965, prog, 0.0, motion_t, linear_rgba_f([236, 128, 58], if armed { 0.9 } else { 0.6 }, 1.0));
                }
            }
        }

        // 6b. Floor Tactical Links, Boss Cages, Gravity Fields, Meteors, Refraction Prisms & Pending Splits
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        for &(aid, bid, link_col) in &state.squad_tactics.link_pairs {
            let a = state
                .enemies
                .iter()
                .find(|e| e.id == aid && !e.is_dead && e.hp > 0);
            let b = state
                .enemies
                .iter()
                .find(|e| e.id == bid && !e.is_dead && e.hp > 0);
            if let (Some(ea), Some(eb)) = (a, b) {
                let pa = lerp_v2(ea.prev_pos, ea.pos, interp);
                let pb = lerp_v2(eb.prev_pos, eb.pos, interp);
                let (ax, ay) = to_iso_cam(pa, cam, view_w, view_h, shake);
                let (bx, by) = to_iso_cam(pb, cam, view_w, view_h, shake);
                let seed = hash_u32(aid.wrapping_mul(31).wrapping_add(bid) as u32);
                world_add.lightning(
                    [ax, ay - 3.0],
                    [bx, by - 3.0],
                    0.7,
                    0.0,
                    motion_t * 0.5,
                    seed,
                    // A faint link: it must never pass for an attack.
                    linear_rgba_f(link_col, 0.22, 1.0),
                );
            }
        }

        // A cage the player has left no longer matters, so it is not drawn.
        for cage in state.arena_cages.iter().filter(|c| !c.escaped) {
            let (cx, cy) = to_iso_cam(cage.center, cam, view_w, view_h, shake);
            let rx = cage.current_radius * SQRT_2 * ISO_SCALE_X;
            let warning = (cage.warn_left > 0.0)
                .then(|| (1.0 - cage.warn_left / cage.warn_total.max(0.01)).clamp(0.0, 1.0));
            draw_cage(world_alpha, world_add, [cx, cy], rx, warning, motion_t);
        }

        for gf in &state.gravity_fields {
            let project = |p: Vec2| to_iso_cam(p, cam, view_w, view_h, shake);
            draw_gravity_field(world_alpha, world_add, gf, state.room_radius, project, motion_t, rm);
        }

        for m in &state.boss_meteors {
            let (mx, my) = to_iso_cam(m.pos, cam, view_w, view_h, shake);
            let prog = (1.0 - m.warn_left / m.warn_total.max(0.01)).clamp(0.0, 1.0);
            let rx = m.radius * SQRT_2 * ISO_SCALE_X;
            let tint = if state.runtime.colorblind_palette {
                m.color
            } else {
                mix_rgb(m.color, TELEGRAPH_RED, 0.35)
            };
            if m.source == "boss_brute" && m.radius <= FAULT_RADIUS {
                // Fault chains overlap, so each link is drawn lighter to keep the chain legible.
                let hot = warn_flash(m.warn_left, motion_t, rm);
                world_alpha.danger_zone([mx, my], rx / 0.965, prog, if hot { 0.6 } else { 0.0 }, motion_t, linear_rgba_f(tint, 0.55, 1.0));
            } else {
                draw_ground_warning(
                    world_alpha,
                    [mx, my],
                    rx,
                    prog,
                    tint,
                    m.warn_left,
                    motion_t,
                    rm,
                );
            }
            if m.source == "boss_brute" {
                draw_rubble(world_alpha, world_add, [mx, my], rx, m.radius, prog);
                continue;
            }
            // A burning rock of the boss's element falls onto a growing shadow.
            let shade = rx * (0.2 + 0.5 * prog);
            world_alpha.ellipse_glow(mx, my, shade, shade * GROUND_SQUASH, 1.3, linear_rgba_f([0, 0, 0], 0.8 * prog, 1.0));
            let rem = 1.0 - prog;
            let head = [mx + rem * 110.0, my + rem * 220.0 + 6.0];
            let size = 8.0 + 6.0 * prog;
            let seed = seed_at(m.pos);
            for i in 1..=3 {
                let back = i as f32 * 0.09;
                world_alpha.smoke(
                    [head[0] + back * 110.0, head[1] + back * 220.0],
                    size * (1.0 + 0.35 * i as f32),
                    0.18 * i as f32 + 0.1,
                    (seed + 0.3 * i as f32).fract(),
                    linear_rgba_f(mix_rgb(m.color, [40, 30, 50], 0.7), 0.75, 1.0),
                );
            }
            world_alpha.comet(head, [head[0] + 40.0, head[1] + 80.0], size, CometStyle::Plasma, motion_t, seed, linear_rgba_f(m.color, 1.0, 1.15));
            world_add.glow(head[0], head[1], size * 2.6, 1.8, linear_rgba_f(m.color, 0.45, 1.1));
        }

        for node in &state.refraction_nodes {
            let (nx, ny) = to_iso_cam(node.pos, cam, view_w, view_h, shake);
            if let Some(owner) = state
                .enemies
                .iter()
                .find(|e| e.id == node.owner_id && !e.is_dead && e.hp > 0)
            {
                let (ox, oy) = to_iso_cam(owner.pos, cam, view_w, view_h, shake);
                world_add.lightning(
                    [ox, oy + 6.0],
                    [nx, ny + 6.0],
                    1.3,
                    0.0,
                    motion_t,
                    hash_u32(node.id as u32),
                    linear_rgba_f([255, 115, 225], 0.6, 1.0),
                );
            }
            let rot = if rm { 0.0 } else { motion_t * 2.4 };
            let r_c = node.radius * 0.88;
            let mut pts = [[0.0_f32; 2]; 4];
            let mut inner_pts = [[0.0_f32; 2]; 4];
            for i in 0..4 {
                let a = rot + i as f32 * FRAC_PI_2;
                pts[i] = [nx + a.cos() * r_c, ny + 8.0 + a.sin() * r_c * 0.72];
                let ia = -rot * 1.4 + FRAC_PI_4 + i as f32 * FRAC_PI_2;
                inner_pts[i] = [
                    nx + ia.cos() * (r_c * 0.56),
                    ny + 8.0 + ia.sin() * (r_c * 0.42),
                ];
            }
            world_add.glow(
                nx,
                ny + 8.0,
                r_c * 1.9,
                1.7,
                linear_rgba_f([115, 235, 255], 0.42, 1.8),
            );
            // Floating vertical crystal spire facet + counter-rotating diamond rings.
            world_add.line(
                nx,
                ny - 2.0,
                nx,
                ny + 22.0,
                3.4,
                linear_rgba_f([135, 245, 255], 0.65, 1.95),
            );
            world_add.polyline_closed(&pts, 2.6, linear_rgba_f([135, 245, 255], 0.95, 2.2));
            world_add.polyline_closed(&inner_pts, 1.8, linear_rgba_f([255, 130, 235], 0.85, 2.0));
            world_add.circle(nx, ny + 8.0, 4.5, linear_rgba_f([255, 185, 248], 0.96, 2.3));
            // Exact 3-direction refraction sightline ticks predicting split beams.
            for &deg in &node.active_angles_deg {
                let rad = deg.to_radians();
                let td = Vec2::new(rad.cos(), rad.sin());
                let (t0x, t0y) = to_iso_cam(node.pos + td * (node.radius + 6.0), cam, view_w, view_h, shake);
                let (t1x, t1y) = to_iso_cam(node.pos + td * (node.radius + 26.0), cam, view_w, view_h, shake);
                world_add.comet(
                    [t1x, t1y + 6.0],
                    [t0x, t0y + 6.0],
                    3.2,
                    CometStyle::Spark,
                    motion_t,
                    0.0,
                    linear_rgba_f([145, 245, 255], 0.7, 1.0),
                );
            }
            // Destructible HP arc under the prism
            let hp_f = (node.hp as f32 / node.max_hp.max(1) as f32).clamp(0.0, 1.0);
            let rx = node.radius * 1.35 * SQRT_2 * ISO_SCALE_X;
            world_add.arc_aspect(
                nx,
                ny,
                rx,
                2.2,
                -FRAC_PI_2,
                TAU * hp_f,
                iso_aspect,
                linear_rgba_f([125, 240, 255], 0.75, 1.6),
            );
        }

        for ps in &state.pending_splits {
            let (px, py) = to_iso_cam(ps.pos, cam, view_w, view_h, shake);
            let prog = (1.0 - ps.delay_left / ps.total_delay.max(0.01)).clamp(0.0, 1.0);
            let rx = (18.0 + prog * 14.0) * SQRT_2 * ISO_SCALE_X;
            let ry = rx * iso_aspect;
            world_add.ring(
                px,
                py,
                rx,
                ry,
                2.4,
                linear_rgba_f([255, 200, 95], 0.45 + 0.45 * prog, 1.85),
            );
            for offset in ps.offsets {
                let dpos = ps.pos + offset * (0.35 + 0.65 * prog);
                let (dx, dy) = to_iso_cam(dpos, cam, view_w, view_h, shake);
                world_add.circle(
                    dx,
                    dy + 4.0,
                    3.8 + prog * 2.0,
                    linear_rgba_f([255, 235, 165], 0.9, 2.0),
                );
            }
        }

        // 7. Player Vortex Swirl ring
        if timed_active(state.player.vortex_until, state.time) {
            let (px, py) = to_iso_cam(player_pos, cam, view_w, view_h, shake);
            let rx = ground_px(state.player.vortex_radius);
            world_alpha.vortex([px, py], rx / 0.93, 3.4, motion_t, linear_rgba_f([166, 112, 255], 0.5, 1.0));
            for i in 0..3 {
                let a = motion_t * 3.8 + i as f32 * (TAU / 3.0);
                world_add.comet(
                    on_ground([px, py], rx * 0.82, a),
                    on_ground([px, py], rx * 0.82, a - 0.7),
                    3.2,
                    CometStyle::Friendly,
                    motion_t,
                    0.3 * i as f32,
                    linear_rgba_f([200, 160, 255], 0.75, 1.0),
                );
            }
        }

        // 7b. Player Hold-Charge Ultra Overdrive Ring (3-4 charges held)
        if state.player.ultra_hold_armed && state.player.ultra_charges >= 3 {
            let (px, py) = to_iso_cam(player_pos, cam, view_w, view_h, shake);
            let prog = (state.player.ultra_charge_t / ULTRA_HOLD_SECONDS).clamp(0.0, 1.0);
            let cataclysm = state.player.ultra_charges >= 4;
            let ring_col = if cataclysm {
                [255, 224, 112]
            } else {
                [98, 244, 255]
            };
            let rx = (34.0 + prog * 18.0) * SQRT_2 * ISO_SCALE_X;
            let aspect = ISO_SCALE_Y / ISO_SCALE_X;
            world_add.ring(
                px,
                py,
                rx,
                rx * aspect,
                1.8,
                linear_rgba_f(ring_col, 0.35 + prog * 0.35, 1.6),
            );
            world_add.arc_aspect(
                px,
                py,
                rx,
                4.2,
                -FRAC_PI_2,
                TAU * prog,
                aspect,
                linear_rgba_f(ring_col, 0.92, 2.2),
            );
            world_add.glow(
                px,
                py + 6.0,
                24.0 + prog * 26.0,
                1.8,
                linear_rgba_f(ring_col, 0.28 + prog * 0.42, 1.9),
            );
        }

        // 7c. Telegraph lanes lie on the floor, under every actor.
        let colorblind = state.runtime.colorblind_palette;
        for lb in &state.lasers {
            if lb.damage > 0 && lb.t >= lb.warn {
                continue;
            }
            // Spitter fans are drawn by their owner, one lane per shot.
            let owner = state.enemies.iter().find(|e| {
                !e.is_dead && e.hp > 0 && e.ai.telegraph_beam_id == Some(lb.id)
            });
            if lb.owner == "telegraph"
                && owner.is_some_and(|e| {
                    e.behavior == "spitter" && e.ai.sub_state == EnemySubState::SpitterWindup
                })
            {
                continue;
            }
            let (x1, y1) = to_iso_cam(lb.start, cam, view_w, view_h, shake);
            let (x2, y2) = to_iso_cam(lb.end, cam, view_w, view_h, shake);
            let locked = owner.is_some_and(|e| {
                e.behavior == "sniper"
                    && e.ai.sub_state == EnemySubState::SniperWindup
                    && e.ai.sub_timer <= SNIPER_LOCK_SECONDS
            });
            if locked && lb.owner == "telegraph" {
                let red = if colorblind { lb.color } else { SNIPER_LOCK_RED };
                world_alpha.line(x1, y1, x2, y2, 3.0, linear_rgba_f(red, 0.95, 1.0));
                continue;
            }
            draw_aim_lane(
                world_alpha,
                [x1, y1],
                [x2, y2],
                lb.thickness * 1.1,
                telegraph_color(lb.color, colorblind),
                lb.t / lb.warn.max(0.01),
                lb.warn - lb.t,
                motion_t,
                rm,
            );
        }
        for th in &state.thunders {
            // The second perpendicular cut only lights up for its own warning.
            if th.t < th.warning_start || th.t >= th.warn {
                continue;
            }
            let (x1, y1) = to_iso_cam(th.start, cam, view_w, view_h, shake);
            let (x2, y2) = to_iso_cam(th.end, cam, view_w, view_h, shake);
            draw_aim_lane(
                world_alpha,
                [x1, y1],
                [x2, y2],
                th.thickness,
                telegraph_color(th.color, colorblind),
                (th.t - th.warning_start) / (th.warn - th.warning_start).max(0.01),
                th.warn - th.t,
                motion_t,
                rm,
            );
        }

        // 7d. Overdrive aura: flames of energy rising around the ship, taller each tier.
        let tier = state.score.overdrive_tier();
        if tier != crate::sim::score::OverdriveTier::None {
            let (px, py) = to_iso_cam(player_pos, cam, view_w, view_h, shake);
            let level = tier as u8 as f32;
            let tc = tier.color();
            let rx = 26.0 + level * 5.0;
            world_add.sigil([px, py - 4.0], rx * 1.35, 1.0, false, motion_t * (1.0 + level * 0.5), linear_rgba_f(tc, 0.12 + 0.06 * level, 0.9));
            world_alpha.ellipse_glow(px, py - 4.0, rx * 2.0, rx * 1.3, 1.8, linear_rgba_f(tc, 0.08 + 0.04 * level, 1.0));
            let tongues = 6 + tier as usize * 2;
            for i in 0..tongues {
                let h = hash_u32(i as u32 * 577 + 9);
                let p = on_ground([px, py - 4.0], rx, i as f32 * (TAU / tongues as f32) + motion_t * 0.9);
                world_alpha.flame(
                    p,
                    6.0 + level * 1.4,
                    (20.0 + level * 11.0) * (0.75 + 0.5 * h),
                    0.4 + 0.1 * level,
                    motion_t,
                    h,
                    linear_rgba_f(tc, 0.7, 0.9),
                );
            }
        }

        family_fx::draw_images(state, aim_dir, motion_t, cam, view_w, view_h, shake, world_alpha, world_add);

        // 8. Depth-sorted Actors: Enemies + Player + Drone
        let mut warden_positions = std::mem::take(&mut self.warden_positions_scratch);
        warden_positions.clear();
        for e in &state.enemies {
            if !e.is_dead && e.hp > 0 && e.is_elite && e.elite_affix == "warden" {
                warden_positions.push((e.id, lerp_v2(e.prev_pos, e.pos, interp)));
            }
        }
        let mut draw_order = std::mem::take(&mut self.draw_order_scratch);
        draw_order.clear();
        for (i, e) in state.enemies.iter().enumerate() {
            if !e.is_dead {
                let p = lerp_v2(e.prev_pos, e.pos, interp);
                let (_, sy) = to_iso_cam(p, cam, view_w, view_h, Vec2::ZERO);
                draw_order.push((sy, i));
            }
        }
        // Top of screen (larger sy) draws first -> bottom (smaller sy) draws on top!
        draw_order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        let (_, player_raw_sy) = to_iso_cam(player_pos, cam, view_w, view_h, Vec2::ZERO);
        let mut player_drawn = false;

        // Screen offsets of the Focus ghosts, oldest first.
        let ghosts: Vec<[f32; 2]> = {
            let (px, py) = to_iso_cam(player_pos, cam, view_w, view_h, shake);
            self.focus_trail
                .iter()
                .step_by(4)
                .map(|&at| {
                    let (x, y) = to_iso_cam(at, cam, view_w, view_h, shake);
                    [x - px, y - py]
                })
                .filter(|off| off[0].hypot(off[1]) > 8.0)
                .collect()
        };
        let pal = state.run_skin.palette;
        let ship_pal = state.run_skin.ship_palette();
        let hp_frac = state.player.hp as f32 / state.player.max_hp.max(1) as f32;
        let player_alive = state.player.hp > 0 && !state.game_over;
        self.player_art.look = player_look(state);
        self.player_art.recoil = state.player.recoil;

        // Building the meshes is the heaviest CPU work of a frame, so enemies are built in parallel.
        let mut scratch = std::mem::take(&mut self.actor_scratch);
        if scratch.len() < draw_order.len() {
            scratch.resize_with(draw_order.len(), ActorScratch::default);
        }
        for (slot, &(_, idx)) in scratch.iter_mut().zip(&draw_order) {
            let id = state.enemies[idx].id;
            slot.alpha.clear();
            slot.add.clear();
            slot.facing.clear();
            slot.windup.clear();
            slot.facing.extend(self.model_facing.get(&id).map(|v| (id, *v)));
            slot.windup.extend(self.model_windup.get(&id).map(|v| (id, *v)));
        }
        scratch
            .par_iter_mut()
            .zip(draw_order.par_iter())
            .for_each(|(slot, &(_, idx))| {
                draw_enemy(
                    &state.enemies[idx],
                    state,
                    &warden_positions,
                    interp,
                    player_pos,
                    cam,
                    view_w,
                    view_h,
                    shake,
                    rm,
                    &mut slot.facing,
                    &mut slot.windup,
                    model_turn_dt,
                    &mut slot.alpha,
                    &mut slot.add,
                );
            });

        for (slot, &(esy, _)) in scratch.iter().zip(&draw_order) {
            if !player_drawn && player_raw_sy >= esy {
                let (psx, psy) = to_iso_cam(player_pos, cam, view_w, view_h, shake);
                family_fx::draw_aura(state, [psx, psy], world_alpha);
                power_fx::draw_surge_aura(state, [psx, psy], motion_t, world_alpha, world_add);
                power_fx::draw_ward(state, [psx, psy], motion_t, false, world_alpha, world_add);
                let ghost_from = (world_alpha.instances.len(), world_add.instances.len());
                self.player_art.draw(
                    world_alpha,
                    world_add,
                    psx,
                    psy,
                    self.real_time,
                    motion_t,
                    state.player.move_vel,
                    aim_dir,
                    hp_frac,
                    player_alive,
                    state.player.shield,
                    state.player.is_dashing,
                    state.player.dash_direction,
                    state.player.is_boosting,
                    timed_active(state.player.laser_until, state.time),
                    state.player.damage_flash_timer,
                    state.player.invincibility_timer,
                    state.runtime.use_player_art,
                    state.runtime.enable_death_fade,
                    rm,
                    &pal,
                    &ship_pal,
                );
                add_focus_ghosts(world_alpha, world_add, ghost_from, &ghosts);
                power_fx::draw_ward(state, [psx, psy], motion_t, true, world_alpha, world_add);
                family_fx::draw_ship_marks(state, [psx, psy], aim_dir, motion_t, cam, view_w, view_h, shake, world_alpha, world_add);
                if state.drone.active {
                    draw_drone(
                        &state.drone,
                        self.prev_drone_pos,
                        interp,
                        motion_t,
                        cam,
                        view_w,
                        view_h,
                        shake,
                        world_alpha,
                        world_add,
                    );
                }
                player_drawn = true;
            }
            world_alpha.instances.extend_from_slice(&slot.alpha.instances);
            world_add.instances.extend_from_slice(&slot.add.instances);
            self.model_facing.extend(&slot.facing);
            self.model_windup.extend(&slot.windup);
        }
        self.actor_scratch = scratch;
        self.warden_positions_scratch = warden_positions;
        self.draw_order_scratch = draw_order;

        // Orbital blades and the wingman pod circle above the ship.
        {
            for (i, bp) in state.mutations.orbit_blade_positions(player_pos).into_iter().enumerate() {
                let (bx, by) = to_iso_cam(bp, cam, view_w, view_h, shake);
                // Trail along the orbit just travelled.
                let arm = bp - player_pos;
                let past = |angle: f32| {
                    let (s, c) = angle.sin_cos();
                    let p = player_pos + Vec2::new(arm.x * c + arm.y * s, arm.y * c - arm.x * s);
                    let (x, y) = to_iso_cam(p, cam, view_w, view_h, shake);
                    [x, y]
                };
                let mut from = [bx, by];
                for k in 1..=6 {
                    let to = past(k as f32 * 0.14);
                    let fade = 1.0 - k as f32 / 7.0;
                    world_add.line(from[0], from[1], to[0], to[1], 11.0 * fade, linear_rgba_f([96, 240, 160], 0.5 * fade, 1.0));
                    from = to;
                }
                world_add.glow(bx, by, 22.0, 1.8, linear_rgba_f([120, 255, 160], 0.4, 1.0));
                draw_crescent(world_alpha, world_add, [bx, by], 13.0, motion_t * 13.0 + i as f32 * 2.1);
            }
            if let Some(wp) = state.mutations.wingman_world_pos(player_pos) {
                let (wx, wy) = to_iso_cam(wp, cam, view_w, view_h, shake);
                let violet = [206, 140, 255];
                let arm = wp - player_pos;
                let (s, c) = 0.5_f32.sin_cos();
                let behind = player_pos + Vec2::new(arm.x * c + arm.y * s, arm.y * c - arm.x * s);
                let (tx, ty) = to_iso_cam(behind, cam, view_w, view_h, shake);
                world_add.comet([wx, wy], [tx, ty], 5.0, CometStyle::Friendly, motion_t, 0.7, linear_rgba_f(violet, 0.75, 1.0));
                world_add.glow(wx, wy, 19.0, 1.8, linear_rgba_f(violet, 0.45, 1.0));
                world_alpha.quad([wx, wy + 9.5], [wx + 8.5, wy], [wx, wy - 9.5], [wx - 8.5, wy], linear_rgba_f([28, 16, 48], 1.0, 1.0));
                world_alpha.quad([wx, wy + 8.0], [wx + 7.0, wy], [wx, wy], [wx - 7.0, wy], linear_rgba_f([206, 162, 250], 1.0, 1.0));
                world_alpha.quad([wx, wy], [wx + 7.0, wy], [wx, wy - 8.0], [wx - 7.0, wy], linear_rgba_f([118, 72, 180], 1.0, 1.0));
                world_add.circle(wx, wy, 2.6, linear_rgba_f([238, 220, 255], 1.0, 1.25));
            }
        }
        if !player_drawn {
            let (psx, psy) = to_iso_cam(player_pos, cam, view_w, view_h, shake);
            family_fx::draw_aura(state, [psx, psy], world_alpha);
            power_fx::draw_surge_aura(state, [psx, psy], motion_t, world_alpha, world_add);
            power_fx::draw_ward(state, [psx, psy], motion_t, false, world_alpha, world_add);
            let ghost_from = (world_alpha.instances.len(), world_add.instances.len());
            self.player_art.draw(
                world_alpha,
                world_add,
                psx,
                psy,
                self.real_time,
                motion_t,
                state.player.move_vel,
                aim_dir,
                hp_frac,
                player_alive,
                state.player.shield,
                state.player.is_dashing,
                state.player.dash_direction,
                state.player.is_boosting,
                timed_active(state.player.laser_until, state.time),
                state.player.damage_flash_timer,
                state.player.invincibility_timer,
                state.runtime.use_player_art,
                state.runtime.enable_death_fade,
                rm,
                &pal,
                &ship_pal,
            );
            add_focus_ghosts(world_alpha, world_add, ghost_from, &ghosts);
            power_fx::draw_ward(state, [psx, psy], motion_t, true, world_alpha, world_add);
            family_fx::draw_ship_marks(state, [psx, psy], aim_dir, motion_t, cam, view_w, view_h, shake, world_alpha, world_add);
            if state.drone.active {
                draw_drone(
                    &state.drone,
                    self.prev_drone_pos,
                    interp,
                    motion_t,
                    cam,
                    view_w,
                    view_h,
                    shake,
                    world_alpha,
                    world_add,
                );
            }
        }

        // 9. PowerUps (17 kinds + bespoke geometric art)
        for pu in &state.powerups {
            draw_powerup(
                pu,
                player_pos,
                cam,
                state.runtime.enable_powerup_edges,
                state.runtime.enable_glow,
                motion_t,
                view_w,
                view_h,
                shake,
                world_alpha,
                world_add,
                ui_text,
                ui_scale,
            );
        }

        // 9b. Power blasts stay above the actors and below every shot.
        power_fx::draw_power_fx(
            &self.power_fx,
            state.time,
            rm,
            cam,
            view_w,
            view_h,
            shake,
            world_alpha,
            world_add,
        );

        family_fx::draw_fx(
            &self.family_fx,
            state.time,
            rm,
            state.runtime.colorblind_palette,
            cam,
            view_w,
            view_h,
            shake,
            world_alpha,
            world_add,
        );

        // 10. Projectiles & Shards
        self.trails.draw(state, interp, cam, view_w, view_h, shake, world_alpha, world_add);
        let shot_pal = state.run_skin.shot_palette();
        for proj in &state.projectiles {
            draw_projectile(
                proj,
                interp,
                motion_t,
                state.runtime.enable_bullet_signatures,
                state.runtime.enable_glow,
                shot_pal.as_ref(),
                player_pos,
                cam,
                view_w,
                view_h,
                shake,
                world_alpha,
                world_add,
            );
        }

        for sh in &state.shards.shards {
            let frac = (sh.ttl / sh.max_ttl.max(0.01)).clamp(0.0, 1.0);
            let shim = if rm {
                1.0
            } else {
                1.0 - SHARD_SHIMMER_DEPTH
                    * (0.5 + 0.5 * (motion_t * SHARD_SHIMMER_RATE + sh.pos.x * 0.1).sin())
            };
            let (sx, sy) = to_iso_cam(sh.pos, cam, view_w, view_h, shake);
            let dir = if sh.vel.length_squared() > 1e-6 {
                sh.vel.normalized()
            } else {
                Vec2::new(1.0, 0.0)
            };
            let tail = Vec2::new(
                sx - dir.x * SHARD_STREAK_PX * frac,
                sy - dir.y * SHARD_STREAK_PX * 0.5 * frac,
            );
            world_add.line(
                tail.x,
                tail.y,
                sx,
                sy,
                SHARD_WIDTH_PX * 0.5 * frac.max(0.35),
                linear_rgba_f(sh.color, frac * shim, 2.0),
            );
            world_add.circle(sx, sy, 2.2, linear_rgba_f([255, 255, 255], frac, 2.2));
        }

        // 11. Chain Lightning Arcs, Lasers & Thunder
        for arc in &state.chain.arcs {
            let age = state.time - arc.started_at;
            let frac = (1.0 - age / arc.ttl.max(0.01)).clamp(0.0, 1.0);
            if frac <= 0.0 {
                continue;
            }
            let (x0, y0) = to_iso_cam(arc.a, cam, view_w, view_h, shake);
            let (x1, y1) = to_iso_cam(arc.b, cam, view_w, view_h, shake);
            let seed = hash_u32(arc.seed);
            let progress = (1.0 - frac) * 0.8;
            world_add.lightning(
                [x0, y0],
                [x1, y1],
                2.4,
                progress,
                motion_t,
                seed,
                linear_rgba_f(CHAIN_COLOR, 1.0, 1.2),
            );
            // The jump lands: a small burst on the struck target.
            if rm {
                world_add.glow(x1, y1, 16.0, 1.8, linear_rgba_f(CHAIN_COLOR, frac * 0.7, 1.0));
            } else {
                world_add.star_flash(
                    [x1, y1],
                    24.0,
                    progress,
                    seed * TAU,
                    0.1,
                    linear_rgba_f(CHAIN_COLOR, 1.0, 1.1),
                );
            }
        }

        for lb in &state.lasers {
            if lb.damage <= 0 || lb.t < lb.warn {
                continue;
            }
            let (x1, y1) = to_iso_cam(lb.start, cam, view_w, view_h, shake);
            let (x2, y2) = to_iso_cam(lb.end, cam, view_w, view_h, shake);
            let age = ((lb.t - lb.warn) / lb.ttl.max(0.01)).clamp(0.0, 1.0);
            draw_live_beam(
                world_alpha,
                world_add,
                [x1, y1],
                [x2, y2],
                lb.thickness,
                lb.color,
                // The player's own beam stays softer so it never hides hostile fire.
                (1.0 - age * age) * if lb.owner == "player" { 0.6 } else { 1.0 },
                motion_t,
            );
        }

        for th in &state.thunders {
            if th.damage <= 0 || th.t < th.warn {
                continue;
            }
            let (x1, y1) = to_iso_cam(th.start, cam, view_w, view_h, shake);
            let (x2, y2) = to_iso_cam(th.end, cam, view_w, view_h, shake);
            draw_thunder_strike(
                world_alpha,
                world_add,
                [x1, y1],
                [x2, y2],
                [view_w, view_h],
                th.thickness,
                th.color,
                ((th.t - th.warn) / th.ttl.max(0.01)).clamp(0.0, 1.0),
                motion_t,
            );
        }

        // 11b. Origin Nexus Phalanx Spears & Tier-3 Ultra Glintstone Crescent Waves
        for sp in &state.phalanx_spears {
            let (sx, sy) = to_iso_cam(sp.pos, cam, view_w, view_h, shake);
            let lift = if sp.launched { 8.0 } else { 18.0 };
            let dir = if sp.dir.length_squared() > 1e-6 {
                sp.dir.normalized()
            } else {
                Vec2::new(1.0, 0.0)
            };
            // Targeting lane while locking on right before launch.
            if !sp.launched && sp.stage_delay <= 0.0 {
                let lock_p = (1.0 - sp.lock_left / sp.lock_total.max(0.01)).clamp(0.0, 1.0);
                let end = sp.pos + dir * (state.room_radius * 1.6);
                let (ex, ey) = to_iso_cam(end, cam, view_w, view_h, shake);
                draw_aim_lane(
                    world_alpha,
                    [sx, sy + lift],
                    [ex, ey],
                    12.0,
                    [255, 92, 148],
                    lock_p,
                    sp.lock_left,
                    motion_t,
                    rm,
                );
            }
            let tail = sp.pos - dir * if sp.launched { 34.0 } else { 20.0 };
            let (tx, ty) = to_iso_cam(tail, cam, view_w, view_h, shake);
            let (hx, hy) = to_iso_cam(sp.pos + dir * 18.0, cam, view_w, view_h, shake);
            draw_crystal_spear(
                world_alpha,
                world_add,
                [tx, ty + lift],
                [hx, hy + lift],
                6.5,
                if sp.embed_as_stake {
                    [255, 132, 72]
                } else {
                    [255, 72, 130]
                },
                motion_t,
                hash_u32(sp.id as u32),
            );
        }

        for wave in &state.ultra_waves {
            let frac = (wave.ttl / wave.max_ttl.max(0.01)).clamp(0.0, 1.0);
            // Unfurls in its first moments and thins out at the end.
            let open = ((1.0 - frac) * 7.0 + 0.35).min(1.0);
            let fade = (frac * 3.0).min(1.0);
            let perp = Vec2::new(-wave.dir.y, wave.dir.x);
            // The crescent straddles the segment that deals the damage.
            let point = |u: f32, back: f32| {
                let at = wave.pos
                    + perp * (u * wave.half_width * open)
                    + wave.dir * (44.0 * (1.0 - u * u) - 18.0 - back);
                let (x, y) = to_iso_cam(at, cam, view_w, view_h, shake);
                [x, y + 6.0]
            };
            let cyan = |a: f32| linear_rgba_f([70, 200, 255], a * fade, 1.0);
            let mid = point(0.0, 10.0);
            let span = wave.half_width * SQRT_2 * ISO_SCALE_X;
            world_add.ellipse_glow(mid[0], mid[1], span * 1.1, span * 0.75, 1.7, cyan(0.13));
            // Wake: ragged streaks torn off behind the blade, long and short.
            for i in 0..8 {
                let u = -0.90 + i as f32 * 0.255;
                let seed = hash_u32(i as u32 + 71);
                let flow = (motion_t * 2.6 + seed * 3.0).fract();
                let start = 16.0 + 46.0 * flow;
                let reach = start + (30.0 + 120.0 * hash_u32(i as u32 * 13 + 3)) * open;
                world_add.comet(
                    point(u, start),
                    point(u * 1.08, reach),
                    3.0 + 4.5 * hash_u32(i as u32 + 9),
                    CometStyle::Spark,
                    motion_t,
                    seed,
                    cyan(0.75 * (1.0 - flow * 0.7)),
                );
            }
            // Blade: overlapping plasma strokes from the apex out to both tips, a gold edge
            // over a cyan body.
            for side in [-1.0_f32, 1.0] {
                for (from, to, r) in [(0.0, 0.62, 13.0), (0.30, 0.86, 10.0), (0.56, 1.12, 7.0)] {
                    let seed = hash_u32((r as u32) * 3 + (side > 0.0) as u32);
                    world_alpha.comet(
                        point(side * from, 12.0),
                        point(side * to, 8.0),
                        r * 1.15,
                        CometStyle::Plasma,
                        motion_t,
                        seed,
                        linear_rgba_f([60, 170, 255], fade * 0.85, 1.0),
                    );
                }
            }
            // The cutting edge: an unbroken gold blade that thins to the tips.
            const EDGE: usize = 14;
            for (back, width, col) in [(0.0, 9.0, [255, 190, 70]), (-2.0, 3.6, [255, 244, 205])] {
                for i in 0..EDGE {
                    let u = |i: usize| i as f32 / EDGE as f32 * 2.2 - 1.1;
                    let mid = (u(i) + u(i + 1)) * 0.5;
                    let (a, b) = (point(u(i), back), point(u(i + 1), back));
                    let taper = (1.0 - mid * mid * 0.8).max(0.12);
                    world_alpha.line(a[0], a[1], b[0], b[1], width * taper, linear_rgba_f(col, fade, 1.15));
                }
            }
            // Live arcs crackle along the leading edge.
            for (i, (from, to)) in [(-1.0, -0.3), (-0.4, 0.4), (0.3, 1.0)].into_iter().enumerate() {
                world_add.lightning(
                    point(from, -13.0),
                    point(to, -13.0),
                    1.3,
                    0.0,
                    motion_t,
                    i as f32 * 0.31,
                    cyan(1.0),
                );
            }
            if !rm {
                for u in [-1.0_f32, 1.0] {
                    world_add.star_flash(point(u, 0.0), 24.0, 0.3, motion_t * 4.0 * u, 0.2, linear_rgba_f(ULTRA_BEAM_COLOR, fade, 1.0));
                }
            }
        }

        // 12. Particles, Motes, Dash Afterimages
        self.particles.hero = Some(player_pos);
        self.particles
            .draw_world(world_alpha, world_add, state.time, cam, view_w, view_h, shake);

        // 13. Damage Popups (on crisp non-bloomed overlay pass!)
        self.particles
            .draw_popups(ui_text, ui_scale, cam, view_w, view_h, shake);

        #[cfg(target_os = "android")]
        {
            let world_scale = ui_world_scale(view_w, view_h);
            let center = [view_w * 0.5, view_h * 0.5];
            world_alpha.scale_about_center(center, world_scale);
            world_add.scale_about_center(center, world_scale);
            ui_text.scale_positions_about_center(center, world_scale);
        }

        world_alpha.scale_about_center([0.0, 0.0], zoom);
        world_add.scale_about_center([0.0, 0.0], zoom);
        ui_text.scale_positions_about_center([0.0, 0.0], zoom);

        // 13a. Above every effect: nearby hostile shots and zone rims, then the ship's marker.
        {
            let mut over = SdfBatch::default();
            readability::threats(&mut over, state, interp, player_pos, cam, view_w, view_h, shake);
            let crowd = readability::crowding(state, player_pos);
            // Stronger at once when a crowd closes in, easing back as it opens.
            self.crowd_level = if crowd >= self.crowd_level {
                crowd
            } else {
                (self.crowd_level - model_turn_dt * 2.0).max(crowd)
            };
            if player_alive {
                let (px, py) = to_iso_cam(player_pos, cam, view_w, view_h, shake);
                readability::player_marker(&mut over, [px, py], self.crowd_level);
                // Point blank it needs no pointing out, and it would tangle with the ship's marker.
                let locked = |e: &&Enemy| {
                    Some(e.id) == self.aim_lock
                        && !e.is_dead
                        && (e.pos - player_pos).length_squared() > 90.0 * 90.0
                };
                if let Some(e) = state.enemies.iter().find(locked) {
                    let (x, y) = to_iso_cam(e.pos, cam, view_w, view_h, shake);
                    readability::aim_lock(&mut over, [x, y], SimState::enemy_radius_of(&e.behavior));
                }
            }
            #[cfg(target_os = "android")]
            over.scale_about_center([view_w * 0.5, view_h * 0.5], ui_world_scale(view_w, view_h));
            over.scale_about_center([0.0, 0.0], zoom);
            ui_alpha.instances.append(&mut over.instances);
        }

        // 13b. Offscreen Threat & Rare Pickup Chevrons
        draw_offscreen_indicators(
            state, &mut self.arrow_fade, model_turn_dt, interp, cam, screen_w, screen_h, shake,
            motion_t, ui_alpha, ui_text, ui_scale,
        );

        // 14. Custom Aim Reticle (only during live gameplay!)
        if show_reticle {
            if let Some([mx, my]) = cursor_screen {
                let r_col = get_weapon_color(&state.player.current_weapon.projectile_type);
                let bloom_pad =
                    state.player.recoil * 0.45 + if state.auto_shoot { 0.0 } else { 2.5 };
                let density = ui_density();
                let reticle_scale = ui_world_scale(screen_w, screen_h).max(density * 0.65);
                let mut reticle_add = SdfBatch::default();
                let reticle_id = crate::render::icons::IconId::reticle_from_weapon(
                    &state.player.current_weapon.key,
                    &state.player.current_weapon.projectile_type,
                );
                crate::render::icons::draw_icon(
                    reticle_id,
                    mx,
                    my,
                    (12.5 + bloom_pad) * reticle_scale,
                    r_col,
                    0.95,
                    motion_t,
                    state.runtime.reduce_motion,
                    ui_alpha,
                    &mut reticle_add,
                );
            }
        }

        // Low-HP danger metric
        let danger = if hp_frac < 0.35 && player_alive {
            let pulse = 0.65 + 0.35 * (motion_t * 6.0).sin();
            ((0.35 - hp_frac) / 0.35).clamp(0.0, 1.0) * pulse
        } else {
            0.0
        };

        let mut shocks = [[0.0f32; 4]; 4];
        for (slot, s) in self
            .particles
            .shocks
            .iter()
            .filter(|s| s.age < s.ttl)
            .take(shocks.len())
            .enumerate()
        {
            shocks[slot] = if rm {
                [0.0; 4]
            } else {
                let mut shock = screen_shock_uniform(s, cam, view_w, view_h, shake);
                shock[2] *= zoom;
                shock
            };
        }

        if state.sector.rules.darkness {
            let (x, y) = to_iso_cam(Vec2::ZERO, cam, view_w, view_h, shake);
            // Added after the scene was scaled up, so it takes the same scale here.
            let scale = ui_world_scale(screen_w, screen_h);
            let (sx, sy) = (x * zoom, y * zoom);
            let (x, y) = if cfg!(target_os = "android") {
                let (cx, cy) = (screen_w * 0.5, screen_h * 0.5);
                (cx + (sx - cx) * scale, cy + (sy - cy) * scale)
            } else {
                (sx, sy)
            };
            let rx = state.room_radius * SQRT_2 * ISO_SCALE_X * scale;
            world_alpha.darkness([x, y], [rx, rx * ISO_SCALE_Y / ISO_SCALE_X], 0.9);
        }
        if warp < 1.0 {
            let color = state.sector.def().accent;
            crate::ui::sector_choice::draw_warp(warp, color, screen_w, screen_h, rm, world_alpha, world_add);
        }

        WorldPostState {
            combat_intensity,
            low_hp_danger: danger,
            boss_active: if boss_alive { 1.0 } else { 0.0 },
            focus: state.focus.strength(state.time),
            shocks,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WorldPostState {
    pub combat_intensity: f32,
    pub low_hp_danger: f32,
    pub boss_active: f32,
    /// Perfect-dodge Focus strength, 0..1.
    pub focus: f32,
    /// Screen-space shockwaves: center uv (y down), radius in px, strength 0..1.
    pub shocks: [[f32; 4]; 4],
}

impl PlayerVisualState {
    fn reset_hold_check(&mut self, _state: &SimState) {
        // Nothing needed; dead clock resets when alive in draw()
    }
}

#[inline]
fn lerp_v2(a: Vec2, b: Vec2, t: f32) -> Vec2 {
    Vec2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Seconds before an attack lands during which its warning flashes.
const WARN_FLASH_SECONDS: f32 = 0.12;
const TELEGRAPH_RED: [u8; 3] = [255, 92, 48];
const SNIPER_LOCK_RED: [u8; 3] = [255, 44, 60];

/// Danger colour of a telegraph. Colorblind mode keeps the colour the sim chose.
fn telegraph_color(own: [u8; 3], colorblind: bool) -> [u8; 3] {
    if colorblind {
        own
    } else {
        TELEGRAPH_RED
    }
}

/// True for the lit half of the last-moment flash; steady when motion is reduced.
fn warn_flash(time_left: f32, clock: f32, reduce_motion: bool) -> bool {
    time_left <= WARN_FLASH_SECONDS && (reduce_motion || (clock * 40.0).sin() > -0.2)
}

/// Aim lane for a shot that cannot hurt yet: soft edges, a fill that grows from the shooter to
/// the target and chevrons sliding the way the shot will go. No bloom, so it never reads as a
/// beam.
#[allow(clippy::too_many_arguments)]
fn draw_aim_lane(
    batch: &mut SdfBatch,
    a: [f32; 2],
    b: [f32; 2],
    width: f32,
    color: [u8; 3],
    progress: f32,
    time_left: f32,
    clock: f32,
    reduce_motion: bool,
) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy);
    if len < 1e-3 {
        return;
    }
    let hot = warn_flash(time_left, clock, reduce_motion);
    let half = width.max(12.0) * 0.5;
    let d = [dx / len, dy / len];
    let at = |s: f32, lat: f32| [a[0] + d[0] * s - d[1] * lat, a[1] + d[1] * s + d[0] * lat];
    let mut band = |reach: f32, side: f32, alpha: f32| {
        batch.quad(
            at(0.0, side),
            at(reach, side),
            at(reach, -side),
            at(0.0, -side),
            linear_rgba_f(color, alpha, 1.0),
        );
    };
    let reach = len * progress.clamp(0.0, 1.0);
    // Linear blending reads much stronger than the raw alpha, so these stay low. Two nested
    // bands give the lane a soft cross section.
    band(len, half, if hot { 0.06 } else { 0.012 });
    band(len, half * 0.5, if hot { 0.07 } else { 0.014 });
    band(reach, half, if hot { 0.14 } else { 0.032 });
    band(reach, half * 0.5, if hot { 0.12 } else { 0.028 });
    let mut stroke = |p: [f32; 2], q: [f32; 2], w: f32, alpha: f32| {
        batch.line(p[0], p[1], q[0], q[1], w, linear_rgba_f(color, alpha, 1.0));
    };
    for side in [-half, half] {
        stroke(at(0.0, side), at(len, side), 1.2, if hot { 0.7 } else { 0.16 });
    }
    stroke(a, b, 1.6, if hot { 1.0 } else { 0.40 });
    const GAP: f32 = 68.0;
    let slide = (clock * 90.0).rem_euclid(GAP);
    let wing = (half * 0.72).min(11.0);
    for i in 0..((len / GAP).ceil() as usize).min(28) {
        let s = slide + i as f32 * GAP;
        if s > len {
            break;
        }
        let alpha = if hot {
            0.95
        } else if s <= reach {
            0.72
        } else {
            0.34
        };
        for lat in [-wing, wing] {
            stroke(at(s - 8.0, lat), at(s, 0.0), 2.2, alpha);
        }
    }
}

/// A beam that deals damage right now: flowing energy as wide as the hit area, with a burst
/// where it ends.
#[allow(clippy::too_many_arguments)]
fn draw_live_beam(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    a: [f32; 2],
    b: [f32; 2],
    thickness: f32,
    color: [u8; 3],
    fade: f32,
    time: f32,
) {
    let seed = hash_u32(a[0].to_bits() ^ b[1].to_bits().rotate_left(7));
    let col = linear_rgba_f(color, 1.0, 1.1);
    alpha_batch.energy_beam(a, b, thickness * 0.5, fade, time, seed, col);
    let burst = linear_rgba_f(color, fade, 1.2);
    if time == 0.0 {
        add_batch.glow(b[0], b[1], thickness * 1.5, 1.8, burst);
    } else {
        add_batch.star_flash(b, thickness * 2.6 + 8.0, 0.15, time * 2.5, 0.2, burst);
    }
}

/// Vertical squash of a circle lying on the ground.
const GROUND_SQUASH: f32 = ISO_SCALE_Y / ISO_SCALE_X;
/// Seconds the burn mark of an eruption stays after its damage ends.
const SCAR_SECONDS: f32 = 1.8;
/// Life of an eruption's damage window, used to age the scar it leaves.
const ERUPTION_SECONDS: f32 = 0.4;
const SMOKE_DARK: [u8; 3] = [92, 78, 76];
const STEEL_DARK: [u8; 3] = [30, 30, 40];
const STEEL: [u8; 3] = [92, 96, 116];

/// Screen-space horizontal radius of a world-space circle on the ground.
fn ground_px(radius: f32) -> f32 {
    radius * SQRT_2 * ISO_SCALE_X
}

/// Stable material seed of an effect that stays where it was born.
fn seed_at(p: Vec2) -> f32 {
    hash_u32(p.x.to_bits() ^ p.y.to_bits().rotate_left(13))
}

/// Screen point on a ground ellipse.
fn on_ground([x, y]: [f32; 2], rx: f32, angle: f32) -> [f32; 2] {
    let (s, c) = angle.sin_cos();
    [x + c * rx, y + s * rx * GROUND_SQUASH]
}

/// Filled ground wedge between two screen angles, built as a fan so nothing outside it is tinted
/// (`SdfBatch::sector` half-covers the rest of its disc). Few, long slices keep seams unseen.
fn ground_wedge(batch: &mut SdfBatch, at: [f32; 2], radius: f32, from: f32, sweep: f32, color: [f32; 4]) {
    let slices = (sweep.abs() / 1.6).ceil().max(1.0) as usize;
    for i in 0..slices {
        let a = from + sweep * i as f32 / slices as f32;
        let step = sweep / slices as f32;
        // The middle point bulges the slice out to the arc.
        let mid = on_ground(at, radius, a + step * 0.5);
        batch.triangle(at, on_ground(at, radius, a), mid, color);
        batch.triangle(at, mid, on_ground(at, radius, a + step), color);
    }
}

/// A ground blow that is hurting now: flash, rolling front at the real radius, then fire or
/// void energy with dust at the rim.
#[allow(clippy::too_many_arguments)]
fn draw_eruption(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    rx: f32,
    u: f32,
    seed: f32,
    tint: [u8; 3],
    womb: bool,
    t: f32,
    reduce_motion: bool,
) {
    let left = 1.0 - u;
    let ease = 1.0 - left * left * left;
    let [x, y] = at;
    // The whole damage area stays tinted for as long as it hurts.
    alpha.danger_zone(at, rx / 0.965, 0.0, 0.35 * left, t, linear_rgba_f(tint, 0.85, 1.0));
    alpha.scorch(at, rx * 1.08, 0.0, 1.0, seed, linear_rgba_f(tint, 0.9, 1.0));
    let puffs = ((rx / 12.0) as usize).clamp(6, 10);
    for i in 0..puffs {
        let h = hash_u32(i as u32 * 977 + (seed * 9973.0) as u32);
        let a = (i as f32 + h * 0.6) * (TAU / puffs as f32);
        let p = on_ground(at, rx * (0.55 + 0.42 * ease), a);
        alpha.smoke(
            [p[0], p[1] + 4.0 + 10.0 * u],
            (rx * 0.17).clamp(9.0, 30.0) * (0.7 + 0.6 * h),
            0.14 + 0.42 * u,
            h,
            linear_rgba_f(if womb { [82, 60, 104] } else { SMOKE_DARK }, 0.85, 1.0),
        );
    }
    if womb {
        alpha.vortex(at, rx * 0.82, 3.2, t, linear_rgba_f(tint, 0.62 * (0.4 + 0.6 * left), 0.9));
        add.light_pillar([x, y], rx * 0.28, rx * 1.25, t, seed, linear_rgba_f(tint, left.sqrt(), 1.2));
    } else {
        let flames = ((rx / 14.0) as usize).clamp(5, 8);
        for i in 0..flames {
            let h = hash_u32(i as u32 * 131 + (seed * 7919.0) as u32);
            let a = (i as f32 + 0.5 * h) * (TAU / flames as f32) + 0.4;
            let p = on_ground(at, rx * (0.32 + 0.48 * h), a);
            alpha.flame(
                p,
                rx * 0.12,
                rx * (0.36 + 0.3 * h) * (0.45 + 0.55 * left),
                (0.45 + left).min(1.0),
                t,
                h,
                linear_rgba_f(tint, 0.95, 1.05),
            );
        }
        alpha.fireball(
            [x, y + rx * 0.10],
            rx * 0.52,
            0.08 + 0.8 * u,
            seed,
            linear_rgba_f(tint, 0.95, 1.05),
        );
    }
    add.blast_ring(
        at,
        rx * (0.45 + 0.55 * ease),
        0.25 + 0.6 * u,
        0.045,
        seed,
        linear_rgba_f(mix_rgb(tint, [255, 210, 140], 0.2), 0.8, 1.0),
    );
    add.blast_ring(at, rx, 0.45 + 0.4 * u, 0.014, seed + 0.37, linear_rgba_f(tint, 0.85, 1.0));
    if !reduce_motion && u < 0.45 {
        add.star_flash(
            [x, y + rx * 0.12],
            rx * 0.5,
            u / 0.45,
            seed * TAU,
            0.6,
            linear_rgba_f(tint, 0.55, 1.0),
        );
    }
}

/// The mine: a squat steel disc with four prongs and a core that beats faster once armed.
fn draw_mine(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    rx: f32,
    armed: bool,
    t: f32,
) {
    let [x, y] = at;
    let col = if armed { [255, 62, 78] } else { [255, 151, 78] };
    let beat = 0.5 + 0.5 * (t * if armed { 11.0 } else { 5.0 }).sin();
    if armed {
        // A slow sonar sweep keeps the trigger area readable without a solid disc.
        alpha.danger_zone(at, rx / 0.965, (t * 0.9).fract(), 0.0, t, linear_rgba_f(col, 0.72, 1.0));
    }
    let k = (rx * 0.48).clamp(10.0, 19.0);
    alpha.ellipse_glow(x, y - 3.0, k * 1.7, k * 0.9, 1.6, linear_rgba_f([0, 0, 0], 0.7, 1.0));
    for i in 0..4 {
        let a = i as f32 * FRAC_PI_2 + FRAC_PI_4;
        let foot = on_ground([x, y - 1.0], k * 1.55, a);
        alpha.line(x, y + 1.0, foot[0], foot[1], 3.6, linear_rgba_f(STEEL_DARK, 1.0, 1.0));
        add.circle(foot[0], foot[1], 1.7, linear_rgba_f(col, 0.55 + 0.4 * beat, 1.2));
    }
    alpha.ellipse(x, y, k * 1.12, k * 0.74, 0.0, linear_rgba_f(STEEL_DARK, 1.0, 1.0));
    alpha.ellipse(x, y + 3.0, k, k * 0.64, 0.0, linear_rgba_f(STEEL, 1.0, 1.0));
    alpha.ellipse(x - k * 0.22, y + 4.6, k * 0.55, k * 0.3, 0.0, linear_rgba_f([150, 156, 178], 0.9, 1.0));
    alpha.ellipse(x, y + 4.0, k * 0.46, k * 0.32, 0.0, linear_rgba_f(STEEL_DARK, 1.0, 1.0));
    alpha.ellipse(x, y + 4.6, k * 0.32, k * 0.23, 0.0, linear_rgba_f(col, 1.0, 1.25));
    add.glow(x, y + 5.0, k * (1.1 + 0.7 * beat), 1.8, linear_rgba_f(col, 0.3 + 0.45 * beat, 1.2));
    add.circle(x, y + 5.0, 1.8 + beat, linear_rgba_f([255, 232, 214], 0.95, 1.2));
}

/// Forged blades bursting out of a hub; they rise while the trap arms.
fn draw_spike(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    rx: f32,
    rise: f32,
    armed: bool,
    t: f32,
) {
    let [x, y] = at;
    let heat = [255, 128, 44];
    let beat = 0.5 + 0.5 * (t * 7.0).sin();
    if armed {
        alpha.scorch(at, rx * 1.1, 0.2, 0.9, 0.31, linear_rgba_f(heat, 0.9, 1.0));
        alpha.danger_zone(at, rx / 0.965, 0.0, 0.0, t, linear_rgba_f(heat, 0.75, 1.0));
    }
    let k = rx * 0.30;
    alpha.ellipse(x, y, k * 1.3, k * 0.82, 0.0, linear_rgba_f(STEEL_DARK, 1.0, 1.0));
    // Back blades first so the front ones overlap them.
    for i in [1, 2, 0, 3, 4] {
        let (dir, len, up) = if i == 4 {
            (0.0, 0.0, rx * 1.15 * rise)
        } else {
            let a = i as f32 * FRAC_PI_2 + FRAC_PI_4;
            (a, rx * 0.9 * rise, rx * 0.45 * rise)
        };
        let base = if i == 4 { [x, y] } else { on_ground(at, k * 0.5, dir) };
        let end = on_ground(at, len, dir);
        let tip = [end[0], end[1] + up];
        let (dx, dy) = (tip[0] - base[0], tip[1] - base[1]);
        let d = dx.hypot(dy).max(1.0);
        let n = [-dy / d * k * 0.55, dx / d * k * 0.55];
        let left = [base[0] + n[0], base[1] + n[1]];
        let right = [base[0] - n[0], base[1] - n[1]];
        alpha.triangle(left, tip, base, linear_rgba_f(STEEL, 1.0, 1.0));
        alpha.triangle(base, tip, right, linear_rgba_f(STEEL_DARK, 1.0, 1.0));
        add.line(
            base[0] + dx * 0.45,
            base[1] + dy * 0.45,
            tip[0],
            tip[1],
            2.0,
            linear_rgba_f(heat, if armed { 0.95 } else { 0.6 }, 1.2),
        );
        add.glow(tip[0], tip[1], 6.0, 1.8, linear_rgba_f(heat, 0.7, 1.2));
    }
    add.glow(x, y + 3.0, k * (1.8 + 0.6 * beat), 1.8, linear_rgba_f(heat, 0.55, 1.2));
}

/// A lance of crimson crystal driven into the floor.
#[allow(clippy::too_many_arguments)]
fn draw_stake(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    rise: f32,
    seed: f32,
    t: f32,
) {
    let [x, y] = at;
    let col = [255, 72, 128];
    let h = 20.0 + 18.0 * rise;
    add.light_pillar([x, y], 13.0, h * 2.4, t, seed, linear_rgba_f(col, 0.45 + 0.45 * rise, 1.15));
    alpha.ellipse(x, y, 11.0, 6.0, 0.0, linear_rgba_f([22, 6, 14], 0.9, 1.0));
    let top = [x, y + h];
    let waist = y + h * 0.62;
    alpha.quad(top, [x - 7.0, waist], [x - 2.5, y], [x, waist], linear_rgba_f([214, 44, 100], 1.0, 1.1));
    alpha.quad(top, [x, waist], [x - 2.5, y], [x + 1.0, y], linear_rgba_f([160, 26, 74], 1.0, 1.0));
    alpha.quad(top, [x + 7.0, waist], [x + 2.5, y], [x + 1.0, y], linear_rgba_f([92, 12, 46], 1.0, 1.0));
    add.line(x - 1.0, y + h * 0.2, x, y + h, 1.6, linear_rgba_f([255, 205, 225], 0.95, 1.25));
    add.glow(x, y + h, 11.0, 1.8, linear_rgba_f(col, 0.75, 1.25));
}

/// A swollen spore pod that glows from inside as it ripens.
fn draw_spore(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    ripe: f32,
    seed: f32,
    t: f32,
) {
    let [x, y] = at;
    let col = [190, 235, 80];
    let beat = 0.5 + 0.5 * (t * (5.0 + 9.0 * ripe)).sin();
    let k = 9.0 + 4.0 * ripe + beat;
    alpha.smoke([x, y + 8.0], 26.0, 0.25 + 0.2 * beat, seed, linear_rgba_f([96, 130, 50], 0.55, 1.0));
    for (dx, dy, s) in [(-0.8, 0.0, 0.72), (0.85, -0.1, 0.65), (0.0, 0.45, 1.0)] {
        let (cx, cy) = (x + dx * k, y + dy * k + 2.0);
        alpha.circle(cx, cy, k * s + 1.4, linear_rgba_f([20, 30, 12], 1.0, 1.0));
        alpha.circle(cx, cy, k * s, linear_rgba_f([74, 108, 40], 1.0, 1.0));
        alpha.circle(cx - k * s * 0.3, cy + k * s * 0.32, k * s * 0.34, linear_rgba_f([150, 190, 90], 0.9, 1.0));
        add.glow(cx, cy - 1.0, k * s * 1.1, 1.7, linear_rgba_f(col, 0.25 + 0.55 * ripe * beat, 1.2));
    }
}

/// The body of a placed trap, shown both while it arms and once it is live.
#[allow(clippy::too_many_arguments)]
fn draw_trap_device(
    kind: &str,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    rx: f32,
    prog: f32,
    armed: bool,
    seed: f32,
    t: f32,
) {
    match kind {
        "mine" => draw_mine(alpha, add, at, rx, armed, t),
        "spike" => draw_spike(alpha, add, at, rx, 0.35 + 0.65 * prog * prog, armed, t),
        "nexus_stake" => draw_stake(alpha, add, at, prog, seed, t),
        "spore_pod" => draw_spore(alpha, add, at, prog, seed, t),
        _ => {}
    }
}

/// Burning ground left by chargers. Every mark and scorch goes down before any flame, so
/// neighbouring pieces run together into one road of fire.
fn draw_fire_road(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    pieces: &[([f32; 2], f32, f32, f32)],
    t: f32,
) {
    for &(at, rx, fade, seed) in pieces {
        alpha.scorch(at, rx * 1.4, 0.15, 1.0, seed, linear_rgba_f([255, 110, 30], fade, 1.0));
    }
    for &(at, rx, fade, seed) in pieces {
        alpha.molten_pool(at, rx / 0.9, 1.0, t, seed, linear_rgba_f([190, 66, 22], 0.55 * fade, 1.0));
        add.ellipse_glow(at[0], at[1] + 6.0, rx * 1.6, rx * 1.1, 1.8, linear_rgba_f([255, 120, 30], 0.16 * fade, 1.0));
    }
    let tongues: &[(f32, f32, f32)] = if pieces.len() > 14 {
        &[(0.0, -0.1, 1.15)]
    } else {
        &[(-0.6, 0.18, 0.85), (0.55, 0.05, 1.0), (-0.02, -0.28, 0.9)]
    };
    for &([x, y], rx, fade, seed) in pieces {
        for (i, &(dx, dy, s)) in tongues.iter().enumerate() {
            let h = (seed + i as f32 * 0.37).fract();
            alpha.flame(
                [x + dx * rx, y + dy * rx * GROUND_SQUASH - 2.0],
                rx * 0.74 * s,
                rx * (1.35 + 0.8 * h) * s * (0.4 + 0.6 * fade),
                fade,
                t,
                h,
                linear_rgba_f([255, 126, 34], 0.95, 1.05),
            );
        }
    }
}

/// A ground shockwave: a heavy wall of light and dust whose bright line is the hit radius.
fn draw_shock_ring(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    radius: f32,
    band: f32,
    life: f32,
    spent: f32,
    color: [u8; 3],
) {
    let (rx, band) = (ground_px(radius), ground_px(band) * 0.5);
    let strength = (0.45 + 0.55 * life.sqrt()) * spent;
    let seed = hash_u32(color[0] as u32 + color[1] as u32 * 251);
    // Scorched wake behind the front
    for k in 1..=2 {
        let back = (rx - k as f32 * band * 1.1).max(1.0);
        alpha.ring(at[0], at[1], back, back * GROUND_SQUASH, band * 1.3, linear_rgba_f([20, 12, 12], 0.22 * strength / k as f32, 1.0));
    }
    let puffs = ((rx / 20.0) as usize).clamp(9, 22);
    let dust = mix_rgb(color, [118, 94, 82], 0.66);
    for i in 0..puffs {
        let h = hash_u32(i as u32 * 7411 + 17);
        let a = (i as f32 + h * 0.5) * (TAU / puffs as f32);
        let p = on_ground(at, (rx - band * (0.5 + h)).max(1.0), a);
        alpha.smoke(
            [p[0], p[1] + 5.0 + 6.0 * h],
            (10.0 + 13.0 * h) * (0.6 + 0.4 * strength),
            0.24 + 0.34 * (1.0 - life),
            h,
            linear_rgba_f(dust, 0.8 * spent, 1.0),
        );
    }
    let quad = rx / 0.9;
    // Wide rings cover a lot of floor, so their glow eases off as they grow.
    let glow = 1.0 - 0.4 * ((rx - 200.0) / 400.0).clamp(0.0, 1.0);
    add.blast_ring(
        at,
        rx,
        0.05 + 0.3 * (1.0 - life),
        (band * 0.75 / quad).clamp(0.018, 0.11),
        seed,
        linear_rgba_f(color, 0.75 * strength * glow, 1.0),
    );
    alpha.ring(
        at[0],
        at[1],
        rx,
        rx * GROUND_SQUASH,
        3.0,
        linear_rgba_f(mix_rgb(color, [255, 232, 196], 0.55), 0.95 * spent, 1.2),
    );
}

/// The Ocular Abyss's cage: a rune circle that closes in, then a wall of light and arcs.
fn draw_cage(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    rx: f32,
    warning: Option<f32>,
    t: f32,
) {
    let violet = [142, 104, 255];
    let cyan = [130, 232, 255];
    let posts = 16;
    if let Some(prog) = warning {
        let r = rx * (1.22 - 0.22 * prog);
        add.sigil(at, r / 0.94, prog, false, t, linear_rgba_f(violet, 0.35 + 0.5 * prog, 1.1));
        for i in 0..posts {
            let p = on_ground(at, r, i as f32 * (TAU / posts as f32) + t * 0.65);
            add.light_pillar(p, 7.0, 16.0 + 40.0 * prog, t, i as f32 * 0.137, linear_rgba_f(violet, 0.4 + 0.5 * prog, 1.1));
        }
        return;
    }
    alpha.sigil(at, rx / 0.94, 1.0, false, t, linear_rgba_f([104, 70, 214], 0.45, 1.0));
    let mut prev = on_ground(at, rx, 0.0);
    let segments = posts * 2;
    for i in 1..=segments {
        let p = on_ground(at, rx, i as f32 * (TAU / segments as f32));
        let seed = hash_u32(i as u32 * 313);
        // The rear of the wall is dimmer than the front.
        let near = if p[1] < at[1] { 1.0 } else { 0.65 };
        add.energy_beam([prev[0], prev[1] + 4.0], [p[0], p[1] + 4.0], 3.2, 0.42 * near, t, seed, linear_rgba_f(violet, 1.0, 1.0));
        if i % 2 == 0 {
            add.lightning([prev[0], prev[1] + 27.0], [p[0], p[1] + 27.0], 1.3, 0.0, t, seed, linear_rgba_f(cyan, 0.8 * near, 1.1));
            add.light_pillar(p, 8.0, 56.0, t, seed, linear_rgba_f(cyan, 0.75 * near, 1.0));
            add.glow(p[0], p[1] + 3.0, 7.0, 1.8, linear_rgba_f(cyan, 0.6 * near, 1.0));
        }
        prev = p;
    }
}

/// Eclipse Archon's Totality: a black hole, darkness everywhere except the lit safe wedge.
#[allow(clippy::too_many_arguments)]
fn draw_gravity_field(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    gf: &GravityField,
    room_radius: f32,
    project: impl Fn(Vec2) -> (f32, f32),
    t: f32,
    reduce_motion: bool,
) {
    let (gx, gy) = project(gf.center);
    let outer = ground_px(room_radius * 1.45);
    let live = gf.warn_left <= 0.0;
    let warn = (1.0 - gf.warn_left / gf.warn_total.max(0.01)).clamp(0.0, 1.0);
    let power = if live { 1.0 } else { 0.35 + 0.65 * warn };
    let half = gf.safe_half_arc_rad;
    // Screen sectors are turned 45 degrees from world angles.
    let edge = gf.safe_angle_rad + half + FRAC_PI_4;
    // Far past the screen, so only the straight edges of the wedge are ever seen.
    ground_wedge(alpha, [gx, gy], outer * 1.4, edge, TAU - half * 2.0, linear_rgba_f([6, 0, 18], 0.68 * power, 1.0));
    let teal = [96, 255, 214];
    // Arcs of calm light drift inwards along the safe wedge.
    for i in 0..5 {
        let phase = if reduce_motion { 0.5 } else { (t * 0.55).fract() };
        let reach = 90.0 + (i as f32 + 1.0 - phase) * room_radius * 0.2;
        add.arc_aspect(gx, gy, ground_px(reach), 3.0, edge - half * 1.7, half * 1.4, GROUND_SQUASH, linear_rgba_f(teal, 0.5 * power, 1.1));
    }
    let along = |angle: f32, r: f32| {
        let (x, y) = project(gf.center + Vec2::new(angle.cos(), angle.sin()) * r);
        [x, y]
    };
    for i in 0..3 {
        let p = along(gf.safe_angle_rad, room_radius * (0.3 + 0.2 * i as f32));
        add.light_pillar(p, 20.0, 74.0, t, 0.21 * i as f32, linear_rgba_f(teal, 0.8 * power, 1.15));
    }
    for (i, sign) in [-1.0_f32, 1.0].into_iter().enumerate() {
        let a = gf.safe_angle_rad + sign * half;
        add.energy_beam(
            along(a, 28.0),
            along(a, room_radius * 1.4),
            3.6,
            0.85 * power,
            t,
            0.3 + 0.4 * i as f32,
            linear_rgba_f(teal, 0.85, 1.0),
        );
    }
    alpha.black_hole([gx, gy], ground_px(112.0), 1.7, t, linear_rgba_f([166, 92, 255], 0.55 + 0.45 * power, 1.1));
    // Matter being pulled in
    for i in 0..14 {
        let angle = i as f32 * (TAU / 14.0) + t * 0.4;
        // The wedge stays clean so it reads as the way out.
        let off = (angle - gf.safe_angle_rad + PI).rem_euclid(TAU) - PI;
        if off.abs() < half {
            continue;
        }
        let phase = if reduce_motion { 0.5 } else { (t * 1.1 + i as f32 * 0.19).fract() };
        let r = 90.0 + (1.0 - phase) * 230.0;
        add.comet(
            along(angle, r),
            along(angle - 0.12, r + 55.0),
            2.6,
            CometStyle::Spark,
            t,
            i as f32 * 0.071,
            linear_rgba_f([180, 126, 255], power * (0.35 + 0.65 * phase), 1.1),
        );
    }
}

/// A spinning crescent blade centred on `at`, its cutting edge facing `angle`.
fn draw_crescent(alpha: &mut SdfBatch, add: &mut SdfBatch, at: [f32; 2], radius: f32, angle: f32) {
    const STEPS: usize = 7;
    let rim = |k: f32, r: f32| {
        let (s, c) = (angle + k).sin_cos();
        [at[0] + c * r, at[1] + s * r * 0.8]
    };
    let mut prev: Option<([f32; 2], [f32; 2])> = None;
    for i in 0..=STEPS {
        let u = i as f32 / STEPS as f32;
        let k = (u - 0.5) * 4.2;
        let thick = (u * PI).sin();
        let outer = rim(k, radius);
        let inner = rim(k * 0.86, radius * (0.92 - 0.55 * thick));
        if let Some((o, n)) = prev {
            alpha.quad(o, outer, inner, n, linear_rgba_f([64, 190, 132], 1.0, 1.1));
            add.line(o[0], o[1], outer[0], outer[1], 2.2, linear_rgba_f([190, 255, 214], 0.95, 1.2));
        }
        prev = Some((outer, inner));
    }
}

/// Ground warning shared by every area attack: a zone whose fill grows from the centre to the
/// rim and blinks just before the hit. `radius` is the screen-space horizontal radius.
#[allow(clippy::too_many_arguments)]
fn draw_ground_warning(
    batch: &mut SdfBatch,
    center: [f32; 2],
    radius: f32,
    progress: f32,
    color: [u8; 3],
    time_left: f32,
    clock: f32,
    reduce_motion: bool,
) {
    let hot = warn_flash(time_left, clock, reduce_motion);
    // The material draws its rim a little inside the quad.
    batch.danger_zone(
        center,
        radius / 0.965,
        progress,
        if hot { 1.0 } else { 0.0 },
        if reduce_motion { 0.0 } else { clock },
        linear_rgba_f(color, 0.92, 1.0),
    );
}

/// Jagged splits radiating from a slam. `project` maps the floor to the screen.
fn draw_slam_cracks(
    batch: &mut SdfBatch,
    center: Vec2,
    fade: f32,
    project: impl Fn(Vec2) -> (f32, f32),
) {
    for arm in 0..7 {
        let seed = center.x * 0.071 + center.y * 0.113 + arm as f32 * 2.3;
        let mut angle = arm as f32 * (TAU / 7.0) + seed.sin() * 0.3;
        let mut point = center;
        for seg in 0..3 {
            let next = point + Vec2::new(angle.cos(), angle.sin()) * (52.0 - seg as f32 * 9.0);
            angle += (seed * (seg as f32 + 1.7)).sin() * 0.8;
            let (a, b) = (project(point), project(next));
            let width = 9.0 - seg as f32 * 2.4;
            batch.line(a.0, a.1, b.0, b.1, width, linear_rgba_f([8, 4, 6], 0.95 * fade, 1.0));
            batch.line(
                a.0,
                a.1,
                b.0,
                b.1,
                width * 0.36,
                linear_rgba_f([255, 128, 40], 0.9 * fade * fade, 1.5),
            );
            point = next;
        }
    }
}

/// The Juggernaut's meteors: embers split the floor as a fault nears, or a rock drops on it.
fn draw_rubble(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    [x, y]: [f32; 2],
    screen_radius: f32,
    radius: f32,
    progress: f32,
) {
    let seed = hash_u32(x.to_bits() ^ 0x5A5A);
    let ember = [255, 128, 40];
    let chunk = |alpha: &mut SdfBatch, add: &mut SdfBatch, cx: f32, cy: f32, size: f32, turn: f32| {
        // A faceted boulder: dark body, lit upper face, glowing crack.
        let corner = |i: usize, k: f32| {
            let h = hash_u32(i as u32 * 911 + (seed * 997.0) as u32);
            let (s, c) = (turn + i as f32 * (TAU / 7.0)).sin_cos();
            [cx + c * size * k * (0.8 + 0.4 * h), cy + s * size * k * (0.8 + 0.4 * h)]
        };
        let outline: [[f32; 2]; 7] = std::array::from_fn(|i| corner(i, 1.15));
        let body: [[f32; 2]; 7] = std::array::from_fn(|i| corner(i, 1.0));
        alpha.polygon(&outline, linear_rgba_f([26, 16, 14], 1.0, 1.0));
        alpha.polygon(&body, linear_rgba_f([98, 72, 60], 1.0, 1.0));
        let top = [cx - size * 0.15, cy + size * 0.2];
        for i in 0..7 {
            let (a, b) = (body[i], body[(i + 1) % 7]);
            if a[1] + b[1] > cy * 2.0 {
                alpha.triangle(top, a, b, linear_rgba_f([176, 134, 104], 0.9, 1.0));
            }
        }
        add.line(cx - size * 0.6, cy - size * 0.35, cx + size * 0.05, cy - size * 0.1, 1.8, linear_rgba_f(ember, 0.9, 1.3));
        add.line(cx + size * 0.05, cy - size * 0.1, cx + size * 0.55, cy - size * 0.55, 1.4, linear_rgba_f(ember, 0.8, 1.3));
    };
    // The wider meteors are rock shaken from above; the narrow ones burst up from below.
    let at = [x, y];
    if radius > FAULT_RADIUS {
        alpha.ellipse_glow(x, y, screen_radius * (0.25 + 0.5 * progress), screen_radius * (0.25 + 0.5 * progress) * GROUND_SQUASH, 1.4, linear_rgba_f([0, 0, 0], 0.75 * progress, 1.0));
        let height = (1.0 - progress) * 230.0 + 6.0;
        let size = 10.0 + 9.0 * progress;
        alpha.flame([x, y + height], size * 1.1, size * 4.2, 0.95, progress * 3.0, seed, linear_rgba_f(ember, 1.0, 1.1));
        chunk(alpha, add, x, y + height, size, seed * TAU + progress * 2.0);
    } else {
        alpha.scorch(at, screen_radius, 0.0, progress, seed, linear_rgba_f(ember, 0.5 + 0.5 * progress, 1.0));
        if progress > 0.6 {
            let rise = (progress - 0.6) / 0.4;
            for (i, side) in [-1.0_f32, 0.0, 1.0].into_iter().enumerate() {
                let p = [x + side * screen_radius * 0.34, y + rise * (18.0 - 6.0 * side.abs())];
                alpha.smoke([p[0], p[1] - 6.0], 12.0 + 8.0 * rise, 0.3, seed + side, linear_rgba_f(SMOKE_DARK, 0.9, 1.0));
                chunk(alpha, add, p[0], p[1], 3.5 + 4.0 * rise, seed * TAU + i as f32);
            }
            add.ellipse_glow(x, y, screen_radius * 0.7, screen_radius * 0.7 * GROUND_SQUASH, 1.6, linear_rgba_f(ember, 0.5 * rise, 1.4));
        }
    }
}

/// Seconds of boss entrance: a descent, then the impact ring.
const BOSS_ENTRY_SECONDS: f32 = 1.6;
const BOSS_DESCENT_SECONDS: f32 = 1.1;
const BOSS_DROP_HEIGHT: f32 = 240.0;

/// How a boss's body is displaced by its current state. Purely visual.
struct BossPose {
    lift: f32,
    tilt: f32,
    shadow: f32,
    broken: bool,
}

fn boss_pose(e: &Enemy, now: f32, reduce_motion: bool) -> BossPose {
    let broken = e.ai.break_gauge.is_broken(now);
    let mut pose = BossPose {
        lift: 0.0,
        tilt: 0.0,
        shadow: 1.0,
        broken,
    };
    if broken {
        pose.lift = -8.0;
        pose.tilt = 0.17;
    } else if let Some(cast) = e.ai.signature {
        pose.lift = 10.0 * (cast.t / 0.3).clamp(0.0, 1.0);
    } else if e.ai.sub_state == EnemySubState::BruteLeap {
        let u = brute_leap_progress(e);
        let arc = 4.0 * u * (1.0 - u);
        pose.lift = BRUTE_LEAP_HEIGHT * arc;
        pose.shadow = 1.0 - 0.55 * arc;
    }
    if e.t < BOSS_DESCENT_SECONDS && !reduce_motion {
        let u = (e.t / BOSS_DESCENT_SECONDS).clamp(0.0, 1.0);
        pose.lift += BOSS_DROP_HEIGHT * (1.0 - u * u);
        pose.shadow = 0.3 + 0.7 * u;
    }
    pose
}

/// Accent colour for a boss's ground effects.
fn boss_accent(behavior: &str) -> [u8; 3] {
    match behavior {
        "boss_brute" | "boss_trapmaster" => [255, 149, 54],
        "boss_laser" => [255, 82, 226],
        "boss_abyss_gaze" => [65, 218, 255],
        "boss_swarmqueen" => [255, 105, 205],
        "boss_thunder" => [110, 218, 255],
        "boss_womb_core" => [255, 105, 168],
        _ => [60, 255, 204],
    }
}

/// Cyan afterimages of the ship, copied from the small shapes it just emitted. They are
/// inserted underneath it, fading toward the oldest.
fn add_focus_ghosts(
    alpha_batch: &mut SdfBatch,
    _add_batch: &mut SdfBatch,
    start: (usize, usize),
    offsets: &[[f32; 2]],
) {
    if offsets.is_empty() {
        return;
    }
    // Hull triangles only: a silhouette, without engines, shield or ground effects.
    let body: Vec<_> = alpha_batch.instances[start.0..]
        .iter()
        .filter(|i| i.kind == 4 && (i.p1[0] - i.p0[0]).hypot(i.p1[1] - i.p0[1]) < 48.0)
        .cloned()
        .collect();
    if body.is_empty() {
        return;
    }
    let mut trail = SdfBatch::default();
    // A soft ribbon from the ship back to the oldest ghost ties the silhouettes together.
    let sum = body
        .iter()
        .fold([0.0, 0.0], |s, i| [s[0] + i.p0[0], s[1] + i.p0[1]]);
    let ship = [sum[0] / body.len() as f32, sum[1] / body.len() as f32];
    let oldest = [ship[0] + offsets[0][0], ship[1] + offsets[0][1]];
    trail.comet(
        ship,
        oldest,
        12.0,
        crate::render::vfx::CometStyle::Friendly,
        0.0,
        0.5,
        linear_rgba_f([80, 235, 255], 0.30, 1.0),
    );
    // Ghosts that would pile on one another burn into a solid block; keep them spaced.
    let mut last = [0.0_f32, 0.0];
    let mut spaced: Vec<[f32; 2]> = offsets
        .iter()
        .rev()
        .filter(|off| {
            let keep = (off[0] - last[0]).hypot(off[1] - last[1]) >= 22.0;
            if keep {
                last = **off;
            }
            keep
        })
        .copied()
        .collect();
    spaced.reverse();
    for (n, off) in spaced.iter().enumerate() {
        let at = trail.instances.len();
        trail.instances.extend(body.iter().cloned());
        // Hull layers stack, so each copy stays very faint.
        let alpha = 0.015 + 0.055 * (n + 1) as f32 / spaced.len() as f32;
        for instance in &mut trail.instances[at..] {
            let covered = instance.color[3];
            instance.color = linear_rgba_f([80, 235, 255], alpha * covered, 1.2);
        }
        pose_instances(&mut trail, at, [0.0, 0.0], [1.0, 1.0], 0.0, *off);
    }
    alpha_batch.instances.splice(start.0..start.0, trail.instances);
}

/// World direction as a unit screen direction under the iso projection.
fn screen_dir(dir: Vec2) -> [f32; 2] {
    iso_dir(dir).0
}

/// Affine transform of everything a batch gained since `start`: scale and rotate about
/// `pivot`, then shift. Lets a finished model tilt, squash or recoil as one piece.
fn pose_instances(
    batch: &mut SdfBatch,
    start: usize,
    pivot: [f32; 2],
    scale: [f32; 2],
    rot: f32,
    shift: [f32; 2],
) {
    let (sin, cos) = rot.sin_cos();
    let map = |p: [f32; 2]| {
        let x = (p[0] - pivot[0]) * scale[0];
        let y = (p[1] - pivot[1]) * scale[1];
        [
            pivot[0] + x * cos - y * sin + shift[0],
            pivot[1] + x * sin + y * cos + shift[1],
        ]
    };
    for instance in batch.instances.iter_mut().skip(start) {
        instance.p0 = map(instance.p0);
        match instance.kind {
            1 | 12..=14 => instance.p1 = map(instance.p1),
            4 => {
                instance.p1 = map(instance.p1);
                let third = map([instance.params[0], instance.params[1]]);
                instance.params[0] = third[0];
                instance.params[1] = third[1];
            }
            0 | 2 => {
                instance.p1 = [instance.p1[0] * scale[0], instance.p1[1] * scale[1]];
                instance.params[0] += rot;
            }
            3 => instance.params[0] += rot,
            _ => {}
        }
    }
}

/// Smooth 1D value noise in 0..1, one lattice value per unit of `t`.
fn value_noise_1d(t: f32, seed: u32) -> f32 {
    let cell = t.floor();
    let f = t - cell;
    let u = f * f * (3.0 - 2.0 * f);
    let i = cell as i32 as u32;
    let a = hash_u32(i.wrapping_mul(0x9E37_79B9) ^ seed);
    let b = hash_u32(i.wrapping_add(1).wrapping_mul(0x9E37_79B9) ^ seed);
    a + (b - a) * u
}

/// Ring radius eases out and strength fades, for a screen-space shock.
fn screen_shock_uniform(
    s: &crate::render::particles::ScreenShock,
    cam: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
) -> [f32; 4] {
    let t = (s.age / s.ttl.max(1e-3)).clamp(0.0, 1.0);
    let (sx, sy) = to_iso_cam(s.pos, cam, view_w, view_h, shake);
    let ease = 1.0 - (1.0 - t).powi(3);
    [
        sx / view_w.max(1.0),
        1.0 - sy / view_h.max(1.0),
        s.max_radius * ease,
        s.strength * (1.0 - t),
    ]
}

#[allow(clippy::too_many_arguments)]
fn draw_arena_event(
    ev: &ArenaEvent,
    room_radius: f32,
    cam_world: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    t: f32,
    reduce_motion: bool,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    match ev {
        ArenaEvent::MeteorShower(ms) => {
            for z in &ms.zones {
                if z.hit_done && z.live_left <= 0.0 {
                    continue;
                }
                if ms.elapsed < z.delay {
                    continue;
                }
                let (sx, sy) = to_iso_cam(z.pos, cam_world, view_w, view_h, shake);
                let rx = ground_px(EVENT_METEOR_RADIUS);
                let seed = seed_at(z.pos);
                if z.hit_done {
                    let u = (1.0 - z.live_left / EVENT_METEOR_LIVE).clamp(0.0, 1.0);
                    draw_eruption(alpha_batch, add_batch, [sx, sy], rx, u, seed, [255, 134, 46], false, t, reduce_motion);
                } else {
                    let prog = (z.elapsed / 1.5).clamp(0.0, 1.0);
                    draw_ground_warning(
                        alpha_batch,
                        [sx, sy],
                        rx,
                        prog,
                        [255, 145, 55],
                        1.5 - z.elapsed,
                        t,
                        reduce_motion,
                    );
                    let rem = 1.0 - prog;
                    let head = [sx - rem * 90.0, sy + rem * 260.0 + 6.0];
                    alpha_batch.comet(head, [head[0] - 30.0, head[1] + 86.0], 7.0 + 5.0 * prog, CometStyle::Plasma, t, seed, linear_rgba_f([255, 128, 40], 1.0, 1.15));
                }
            }
        }
        ArenaEvent::SolarFlare(sf) => {
            let (cx, cy) = to_iso_cam(Vec2::ZERO, cam_world, view_w, view_h, shake);
            let r_scr = ground_px(room_radius.min(sf.beam_length));
            let sweep_rad = (sf.sector_rad).max(EVENT_FLARE_SECTOR_DEG.to_radians());
            // Screen sectors are turned 45 degrees from world angles.
            let sector = |a: f32, b: f32| (a.min(b) + FRAC_PI_4, (b - a).abs());
            let at = [cx, cy];
            let edge = |angle: f32| {
                let (x, y) = to_iso_cam(Vec2::new(angle.cos(), angle.sin()) * sf.beam_length, cam_world, view_w, view_h, shake);
                [x, y]
            };
            let end_angle = sf.start_angle + sf.sweep_dir * sweep_rad;
            if sf.elapsed < EVENT_FLARE_WARN {
                let prog = (sf.elapsed / EVENT_FLARE_WARN).clamp(0.0, 1.0);
                let pulse = if reduce_motion { 0.5 } else { 0.5 + 0.5 * (t * 10.0).sin() };
                let (start, sweep) = sector(sf.start_angle, end_angle);
                ground_wedge(alpha_batch, at, r_scr, start, sweep, linear_rgba_f([255, 140, 40], 0.08 + 0.10 * prog, 1.0));
                add_batch.arc_aspect(cx, cy, r_scr, 3.0, start, sweep, GROUND_SQUASH, linear_rgba_f([255, 190, 90], 0.45 + 0.35 * pulse, 1.3));
                // The side it starts from burns brightest.
                add_batch.energy_beam([cx, cy], edge(sf.start_angle), 6.0, 0.6 + 0.4 * prog, t, 0.2, linear_rgba_f([255, 170, 60], 1.0, 1.1));
                add_batch.energy_beam([cx, cy], edge(end_angle), 3.0, 0.45, t, 0.6, linear_rgba_f([255, 120, 40], 0.8, 1.0));
                for i in 0..7 {
                    let angle = sf.start_angle + sf.sweep_dir * sweep_rad * (i as f32 + 0.5) / 7.0;
                    let (x, y) = to_iso_cam(Vec2::new(angle.cos(), angle.sin()) * room_radius.min(sf.beam_length) * 0.62, cam_world, view_w, view_h, shake);
                    alpha_batch.flame([x, y], 8.0, 14.0 + 22.0 * prog, 0.5 + 0.4 * prog, t, i as f32 * 0.17, linear_rgba_f([255, 130, 36], 0.85, 1.0));
                }
            } else if sf.elapsed < EVENT_FLARE_WARN + EVENT_FLARE_SWEEP {
                let u = ((sf.elapsed - EVENT_FLARE_WARN) / EVENT_FLARE_SWEEP).clamp(0.0, 1.0);
                let ang = sf.start_angle + sf.sweep_dir * sweep_rad * u;
                // Heat left behind the sweep
                for k in 1..=4 {
                    let back = sf.start_angle + sf.sweep_dir * sweep_rad * (u - 0.07 * k as f32).max(0.0);
                    let (start, sweep) = sector(back, ang);
                    ground_wedge(alpha_batch, at, r_scr, start, sweep, linear_rgba_f([255, 96, 24], 0.055, 1.0));
                }
                let end = edge(ang);
                add_batch.energy_beam([cx, cy], end, EVENT_FLARE_THICKNESS * 0.8, 1.0, t, 0.35, linear_rgba_f([255, 128, 34], 1.0, 1.2));
                for i in 1..=6 {
                    let k = i as f32 / 7.0;
                    let p = [cx + (end[0] - cx) * k, cy + (end[1] - cy) * k];
                    alpha_batch.flame(p, 9.0, 30.0, 0.85, t, i as f32 * 0.23, linear_rgba_f([255, 128, 34], 0.9, 1.0));
                }
            }
        }
        ArenaEvent::NebulaCloud(nc) => {
            let (sx, sy) = to_iso_cam(nc.pos, cam_world, view_w, view_h, shake);
            let rx = ground_px(nc.radius);
            let pulse = if reduce_motion { 0.85 } else { 0.85 + 0.15 * (t * 2.4).sin() };
            let power = if nc.active { pulse } else { 0.55 * pulse };
            alpha_batch.vortex([sx, sy], rx / 0.93, 0.6, t, linear_rgba_f([122, 92, 236], 0.55 * power, 1.0));
            for i in 0..7 {
                let h = hash_u32(i * 3571 + 11);
                let a = i as f32 * (TAU / 7.0) + t * 0.18;
                let p = on_ground([sx, sy], rx * (0.25 + 0.45 * h), a);
                alpha_batch.smoke([p[0], p[1] + 8.0], rx * (0.30 + 0.16 * h), 0.3, h, linear_rgba_f([108, 82, 196], 0.45 * power, 1.0));
            }
            if nc.active {
                add_batch.sigil([sx, sy], rx / 0.94, 1.0, false, t, linear_rgba_f([150, 122, 255], 0.6 * pulse, 1.0));
                for i in 0..2 {
                    let a = t * 0.7 + i as f32 * PI;
                    add_batch.lightning(on_ground([sx, sy], rx * 0.6, a), on_ground([sx, sy], rx * 0.5, a + 2.2), 1.2, 0.2, t, 0.4 * i as f32, linear_rgba_f([180, 160, 255], 0.8, 1.0));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_drone(
    drone: &DroneState,
    prev_pos: Vec2,
    interp: f32,
    motion_t: f32,
    cam_world: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    let pos = lerp_v2(prev_pos, drone.pos, interp);
    let (sx, sy) = to_iso_cam(pos, cam_world, view_w, view_h, shake);
    let alt = 16.0 + 2.5 * (motion_t * 5.0).sin();
    let dx = sx;
    let dy = sy + alt;

    // Ground shadow
    alpha_batch.ellipse(
        sx,
        sy - 6.0,
        11.0,
        4.0,
        0.0,
        linear_rgba([4, 8, 16], 110, 1.0),
    );
    add_batch.glow(dx, dy, 18.0, 1.8, linear_rgba_f([90, 255, 225], 0.34, 1.6));

    // Rotating stabilizer rotor behind/around hull
    let r_ang = motion_t * 11.0;
    let rx = r_ang.cos() * 11.5;
    let ry = r_ang.sin() * 5.0;
    alpha_batch.line(
        dx - rx,
        dy - ry,
        dx + rx,
        dy + ry,
        2.0,
        linear_rgba([160, 250, 240], 170, 1.2),
    );
    alpha_batch.line(
        dx - ry,
        dy + rx * 0.4,
        dx + ry,
        dy - rx * 0.4,
        2.0,
        linear_rgba([160, 250, 240], 170, 1.2),
    );

    // Pentagon-like diamond scout hull
    let fwd = if drone.heading.length_squared() > 1e-6 {
        drone.heading.normalized()
    } else {
        Vec2::new(1.0, 0.0)
    };
    let perp = fwd.perp();
    let p_front = [dx + fwd.x * 10.5, dy + fwd.y * 6.5];
    let p_l = [
        dx - fwd.x * 4.0 + perp.x * 8.5,
        dy - fwd.y * 2.5 + perp.y * 5.5,
    ];
    let p_r = [
        dx - fwd.x * 4.0 - perp.x * 8.5,
        dy - fwd.y * 2.5 - perp.y * 5.5,
    ];
    let p_back = [dx - fwd.x * 9.0, dy - fwd.y * 5.5];
    alpha_batch.quad(
        p_front,
        p_l,
        p_back,
        p_r,
        linear_rgba([214, 248, 255], 245, 1.1),
    );
    alpha_batch.circle(
        dx + fwd.x * 2.5,
        dy + fwd.y * 1.8,
        3.0,
        linear_rgba([18, 32, 48], 255, 1.0),
    );
    add_batch.circle(
        dx + fwd.x * 3.0,
        dy + fwd.y * 2.0,
        1.5,
        linear_rgba([90, 255, 225], 255, 2.0),
    );

    if drone.flash > 0.0 {
        if motion_t == 0.0 {
            add_batch.glow(p_front[0], p_front[1], 8.0, 1.8, linear_rgba([255, 240, 170], 200, 1.2));
        } else {
            let age = 1.0 - (drone.flash / crate::sim::drone::DRONE_FLASH_TIME).clamp(0.0, 1.0);
            add_batch.star_flash(p_front, 13.0, age * 0.7, 0.4, 0.7, linear_rgba([255, 225, 140], 245, 1.2));
        }
    }
    let _ = DRONE_RANGE;
}

/// The part of a long line that can be seen, with a margin for its glow.
fn clip_to_view(a: [f32; 2], b: [f32; 2], view: [f32; 2]) -> Option<([f32; 2], [f32; 2])> {
    const MARGIN: f32 = 60.0;
    let mut enter: f32 = 0.0;
    let mut exit: f32 = 1.0;
    for axis in 0..2 {
        let step = b[axis] - a[axis];
        if step.abs() < 1e-4 {
            if a[axis] < -MARGIN || a[axis] > view[axis] + MARGIN {
                return None;
            }
        } else {
            let t0 = (-MARGIN - a[axis]) / step;
            let t1 = (view[axis] + MARGIN - a[axis]) / step;
            enter = enter.max(t0.min(t1));
            exit = exit.min(t0.max(t1));
        }
    }
    let at = |t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    (enter < exit).then(|| (at(enter), at(exit)))
}

/// A thunder line that is striking: a charged band at the true hit width with two arcs
/// wrestling inside it.
#[allow(clippy::too_many_arguments)]
fn draw_thunder_strike(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    a: [f32; 2],
    b: [f32; 2],
    view: [f32; 2],
    thickness: f32,
    color: [u8; 3],
    age: f32,
    time: f32,
) {
    let Some((a, b)) = clip_to_view(a, b, view) else {
        return;
    };
    let fade = 1.0 - age * age;
    let seed = hash_u32(a[0].to_bits() ^ b[1].to_bits().rotate_left(11));
    alpha_batch.energy_beam(a, b, thickness * 0.5, fade * 0.30, time, seed, linear_rgba_f(color, 1.0, 1.0));
    let core = (thickness * 0.13).clamp(1.6, 3.6);
    let col = linear_rgba_f(color, fade, 1.2);
    add_batch.lightning(a, b, core, age * 0.5, time, seed, col);
    add_batch.lightning(a, b, core * 0.6, age * 0.5, time, seed + 0.43, col);
    for end in [a, b] {
        add_batch.glow(end[0], end[1], thickness * 1.6, 1.8, linear_rgba_f(color, 0.45 * fade, 1.0));
    }
}

fn swarm_surge_warning_strength(state: &SimState, e: &Enemy) -> f32 {
    let Some(brain) = state.swarm_brain.as_ref() else {
        return 0.0;
    };
    let (subgroup, _) = swarm_formation_key(e);
    if brain.subgroup_modes[subgroup] != SwarmMode::SurgeTelegraph {
        return 0.0;
    }
    (1.0 - brain.subgroup_timers[subgroup] / SWARM_SURGE_TELEGRAPH_SECONDS).clamp(0.0, 1.0)
}

/// Time constant (seconds) for easing the windup tell in and out.
const WINDUP_SMOOTH_SECONDS: f32 = 0.08;

/// Windup strength in 0..=1 that drives the pose, scale and tint swell.
///
/// Non-boss roles take their windup fraction from `Enemy::attack_phase()`, so
/// the renderer shares the sim's windup durations instead of copying them.
/// Boss windups keep their own per-state durations below.
fn enemy_windup_strength(e: &Enemy) -> f32 {
    if !e.behavior.starts_with("boss_") {
        return match e.attack_phase() {
            AttackPhase::Windup { frac } => frac,
            AttackPhase::Idle => attack_cd_windup_tell(e),
            // Charging, dashing and recovering are not windups.
            AttackPhase::Active | AttackPhase::Recover => 0.0,
        };
    }
    let ramp = |rem: f32, dur: f32| -> f32 {
        if dur <= 0.0 {
            1.0
        } else {
            (1.0 - rem / dur).clamp(0.0, 1.0)
        }
    };
    match e.behavior.as_str() {
        "boss_thunder" if e.ai.sub_state == EnemySubState::ThunderWindup => {
            ramp(e.ai.sub_timer, 0.60)
        }
        "boss_thunder" if e.ai.sub_state == EnemySubState::ThunderCageWindup => {
            ramp(e.ai.sub_timer, 0.72)
        }
        "boss_thunder" if e.ai.sub_state == EnemySubState::ThunderSpiralAttack => 0.85,
        "boss_brute" if e.ai.sub_state == EnemySubState::BruteTelegraph => {
            ramp(e.ai.sub_timer, brute_charge_windup_time(e))
        }
        "boss_brute" if e.ai.sub_state == EnemySubState::BruteSeismicWindup => {
            ramp(e.ai.sub_timer, BRUTE_STOMP_WINDUP)
        }
        "boss_brute" if e.ai.sub_state == EnemySubState::BrutePoundWindup => brute_pound_ramp(e),
        "boss_brute" if e.ai.sub_state == EnemySubState::BruteLeapWindup => {
            ramp(e.ai.sub_timer, BRUTE_LEAP_WINDUP)
        }
        "boss_brute" if e.ai.signature.is_some() => {
            e.ai.signature.map_or(0.0, |cast| worldbreaker_raise(&cast))
        }
        "boss_brute" if e.ai.sub_state == EnemySubState::BruteBoulderWindup => {
            ramp(e.ai.sub_timer, 0.62)
        }
        "boss_laser" if e.ai.sub_state == EnemySubState::LaserCharge => ramp(e.ai.sub_timer, 0.75),
        "boss_laser" if e.ai.sub_state == EnemySubState::LaserWingWindup => {
            ramp(e.ai.sub_timer, 0.46)
        }
        "boss_laser" if e.ai.sub_state == EnemySubState::LaserRefractDeploy => {
            ramp(e.ai.sub_timer, 1.45)
        }
        "boss_eclipse_archon" if e.ai.sub_state == EnemySubState::EclipseCharge => {
            ramp(e.ai.sub_timer, if e.ai.rage { 0.65 } else { 0.88 })
        }
        "boss_eclipse_archon" if e.ai.sub_state == EnemySubState::EclipseLanceWindup => {
            ramp(e.ai.sub_timer, 0.58)
        }
        "boss_eclipse_archon" if e.ai.sub_state == EnemySubState::EclipseTotalityWindup => {
            ramp(e.ai.sub_timer, 0.72)
        }
        "boss_eclipse_archon" if e.ai.sub_state == EnemySubState::EclipseTotalityActive => 0.75,
        "boss_womb_core" if e.ai.sub_state == EnemySubState::WombPulseTelegraph => {
            ramp(e.ai.sub_timer, WOMB_PULSE_TELEGRAPH)
        }
        "boss_womb_core" if e.ai.sub_state == EnemySubState::NexusPhalanxWindup => {
            ramp(e.ai.sub_timer, 0.55)
        }
        "boss_womb_core" if e.ai.sub_state == EnemySubState::NexusPhalanxCascade => 0.75,
        "boss_womb_core" if e.ai.sub_state == EnemySubState::NexusStakesWindup => {
            ramp(e.ai.sub_timer, 0.62)
        }
        "boss_swarmqueen"
            if matches!(
                e.ai.sub_state,
                EnemySubState::QueenBroodTelegraph
                    | EnemySubState::QueenSwarmTelegraph
                    | EnemySubState::QueenVolleyTelegraph
            ) =>
        {
            ramp(e.ai.sub_timer, SWARMQUEEN_TELEGRAPH)
        }
        "boss_swarmqueen" if e.ai.sub_state == EnemySubState::QueenEggArtilleryWindup => {
            ramp(e.ai.sub_timer, 0.72)
        }
        "boss_swarmqueen" if e.ai.sub_state == EnemySubState::QueenRallyWindup => {
            ramp(e.ai.sub_timer, 0.65)
        }
        "boss_swarmqueen" if e.ai.sub_state == EnemySubState::QueenSwoopWindup => {
            ramp(e.ai.sub_timer, 0.60)
        }
        "boss_trapmaster" if e.ai.sub_state == EnemySubState::TrapmasterTelegraph => {
            ramp(e.ai.sub_timer, TRAPMASTER_TELEGRAPH)
        }
        "boss_trapmaster" if e.ai.sub_state == EnemySubState::TrapmasterSlagWindup => {
            ramp(e.ai.sub_timer, 0.58)
        }
        "boss_trapmaster" if e.ai.sub_state == EnemySubState::TrapmasterSummonTelegraph => {
            ramp(e.ai.sub_timer, 0.75)
        }
        "boss_abyss_gaze" if e.ai.sub_state == EnemySubState::AbyssTelegraph => {
            ramp(e.ai.sub_timer, ABYSS_GAZE_TELEGRAPH)
        }
        "boss_abyss_gaze" if e.ai.sub_state == EnemySubState::AbyssCageWindup => {
            ramp(e.ai.sub_timer, 0.68)
        }
        "boss_abyss_gaze" if e.ai.sub_state == EnemySubState::AbyssScissorWindup => {
            ramp(e.ai.sub_timer, 0.72)
        }
        "boss_abyss_gaze" if e.ai.sub_state == EnemySubState::AbyssMeteorRain => 0.65,
        _ => attack_cd_windup_tell(e),
    }
}

/// Fallback windup tell taken from the attack cooldown, used for an enemy the
/// sim reports as Idle and for boss states without a dedicated windup duration.
fn attack_cd_windup_tell(e: &Enemy) -> f32 {
    if e.attack_cd > 0.0 && e.attack_cd <= 0.35 {
        1.0 - e.attack_cd / 0.35
    } else {
        0.0
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_enemy(
    e: &Enemy,
    state: &SimState,
    warden_positions: &[(u64, Vec2)],
    interp: f32,
    player_pos: Vec2,
    cam_world: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    rm: bool,
    model_facing: &mut HashMap<u64, Vec2>,
    model_windup: &mut HashMap<u64, f32>,
    model_turn_dt: f32,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    let pos = lerp_v2(e.prev_pos, e.pos, interp);
    let (sx, sy) = to_iso_cam(pos, cam_world, view_w, view_h, shake);
    let et = if rm { 0.0 } else { e.t };
    let b = e.behavior.as_str();
    let is_boss = b.starts_with("boss_");
    let warded_by_other = !is_boss
        && warden_positions.iter().any(|&(warden_id, warden_pos)| {
            warden_id != e.id
                && (warden_pos - pos).length_squared()
                    <= crate::sim::config::ELITE_WARD_RADIUS.powi(2)
        });
    let base = enemy_color(b, state.runtime.colorblind_palette);

    let (freq, amp, lift_extra) = match b {
        "tank" => (1.6, 0.55, 0.4),
        "egg_sac" => (2.4, 0.6, 0.0),
        "charger" => (4.6, 1.25, 1.4),
        "spitter" => (3.8, 1.9, 2.8),
        "chaser" => (6.2, 1.7, 3.2),
        "ranged" => (3.4, 1.5, 4.0),
        "bomber" => (2.1, 2.3, 4.2),
        "sniper" => (
            1.5,
            if e.ai.sub_state == EnemySubState::SniperWindup {
                0.25
            } else {
                1.1
            },
            4.6,
        ),
        "engineer" => (2.8, 1.6, 5.0),
        "sentinel" => (2.2, 0.9, 4.0),
        "splitter" => (2.0, 0.8, 2.4),
        "shard" => (7.5, 2.0, 5.0),
        "tether" => (3.6, 1.6, 6.0),
        "burrower" => (2.6, 0.8, 1.0),
        "harvester" => (4.2, 2.0, 8.0),
        "conductor" => (1.8, 1.2, 7.0),
        "swarm" => (9.2, 2.4, 5.8),
        "flyer" => (5.4, 3.4, 13.5),
        _ if is_boss => (2.3, 2.8, 8.0),
        _ => (3.2, 1.8, 2.5),
    };
    let bob = lift_extra + (et * freq + e.seed).sin() * amp;
    let pose = is_boss.then(|| boss_pose(e, state.time, rm));

    // Spawn scale ease
    let k_spawn = if e.t < 0.28 && !rm {
        let p = (e.t / 0.28).clamp(0.0, 1.0);
        let t = p - 1.0;
        let s = 1.70158_f32;
        0.55 + 0.45 * (1.0 + t * t * ((s + 1.0) * t + s))
    } else {
        1.0
    };

    // Windup swell & tint ramp. A whole stable swarm subgroup gets a short
    // visible tell before its coordinated dive, using the same brain state as
    // the simulation transition rather than a separately timed visual guess.
    let swarm_surge_warning = if b == "swarm" {
        swarm_surge_warning_strength(state, e)
    } else {
        0.0
    };
    let windup_target = enemy_windup_strength(e).max(swarm_surge_warning);
    // Ease toward the target with a 0.08 s time constant on the same clamped
    // real-time dt as the facing blend, so the tell does not drop to zero in a
    // single frame when a windup ends. Reduced motion keeps the instant value.
    let windup = {
        let smoothed = model_windup.entry(e.id).or_insert(0.0);
        let next = if rm {
            windup_target
        } else {
            let k = 1.0 - (-model_turn_dt / WINDUP_SMOOTH_SECONDS).exp();
            *smoothed + (windup_target - *smoothed) * k
        };
        *smoothed = next;
        next
    };
    let wpulse = 0.5 + 0.5 * (et * 18.0).sin();
    let k_wind = if windup > 0.0 {
        1.0 + 0.14 * windup + 0.06 * windup * wpulse
    } else {
        1.0
    };

    let render_col = if e.hit_flash_timer > 0.0 {
        [255, 255, 255]
    } else if windup > 0.0 {
        mix_rgb(base, [255, 235, 195], windup * (0.45 + 0.25 * wpulse))
    } else if e.is_chilled(state.time) {
        mix_rgb(base, [150, 220, 255], if is_boss { 0.42 } else { 0.68 })
    } else if e.is_elite {
        mix_rgb(base, [255, 215, 75], 0.55)
    } else {
        base
    };

    let nominal_r = if is_boss {
        BOSS_RADIUS * 1.05
    } else if b == "egg_sac" {
        let ep = if e.ai.hatch_timer < 1.0 {
            0.88 + 0.26 * (et * 18.0).sin()
        } else {
            0.90 + 0.15 * (et * 7.0).sin()
        };
        16.0 * ep
    } else {
        e.radius.max(11.0)
    };

    let r_vis = nominal_r * k_spawn * k_wind;
    let model_r = r_vis * ENEMY_MODEL_VISUAL_SCALE;
    let cy = sy + bob + pose.as_ref().map_or(0.0, |p| p.lift);
    let cull_m = model_r * 4.0 + 96.0;
    let body_on_screen = is_boss
        || (sx >= -cull_m && sx <= view_w + cull_m && cy >= -cull_m && cy <= view_h + cull_m);

    // Grounded elliptical shadow
    let shad_rx = if is_boss {
        r_vis * 1.15 * boss_model_visual_scale(b) * pose.as_ref().map_or(1.0, |p| p.shadow)
    } else if b == "tank" {
        model_r * 1.05
    } else {
        model_r * 0.85
    };
    let shad_ry = shad_rx * (ISO_SCALE_Y / ISO_SCALE_X).clamp(0.32, 0.55);
    if body_on_screen && !e.is_buried() {
        alpha_batch.ellipse(
            sx,
            sy - 6.0,
            shad_rx,
            shad_ry,
            0.0,
            linear_rgba([0, 0, 0], 118, 1.0),
        );
    }

    if body_on_screen {
        let to_screen = |p: Vec2| {
            let (x, y) = to_iso_cam(p, cam_world, view_w, view_h, shake);
            [x, y]
        };
        let mut fx = crate::render::threat_fx::Fx {
            state,
            time: et,
            still: rm,
            to_screen: &to_screen,
            alpha: &mut *alpha_batch,
            add: &mut *add_batch,
        };
        crate::render::threat_fx::draw(&mut fx, e);
    }
    if e.is_buried() {
        return;
    }

    // A shield wall on the far side goes down before the model, a near one after it.
    let shield_colors = state.runtime.colorblind_palette;
    if body_on_screen && crate::render::bulwark_fx::behind_carrier(e) {
        crate::render::bulwark_fx::draw(e, [sx, sy - 6.0], et, shield_colors, alpha_batch, add_batch);
    }

    // Facing vectors in screen coordinates
    let to_player = if (player_pos - e.pos).length_squared() > 1e-4 {
        (player_pos - e.pos).normalized()
    } else {
        Vec2::new(1.0, 0.0)
    };
    let world_move_dir = match b {
        "chaser" if e.ai.lunge_windup > 0.0 || e.ai.lunge_t > 0.0 => {
            if e.ai.lunge_dir.length_squared() > 1e-4 {
                e.ai.lunge_dir.normalized()
            } else {
                to_player
            }
        }
        "boss_brute"
            if matches!(
                e.ai.sub_state,
                EnemySubState::BruteTelegraph
                    | EnemySubState::BruteCharge
                    | EnemySubState::BruteSeismicWindup
                    | EnemySubState::BruteBoulderWindup
                    | EnemySubState::BruteLeapWindup
                    | EnemySubState::BruteLeap
            ) =>
        {
            if e.ai.charge_dir.length_squared() > 1e-4 {
                e.ai.charge_dir.normalized()
            } else {
                to_player
            }
        }
        "boss_laser"
            if matches!(
                e.ai.sub_state,
                EnemySubState::LaserCharge
                    | EnemySubState::LaserAttack
                    | EnemySubState::LaserWingWindup
                    | EnemySubState::LaserRefractDeploy
            ) =>
        {
            safe_dir(e.ai.charge_dir, to_player)
        }
        "boss_abyss_gaze"
            if matches!(
                e.ai.sub_state,
                EnemySubState::AbyssTelegraph
                    | EnemySubState::AbyssScissorWindup
                    | EnemySubState::AbyssCageWindup
            ) =>
        {
            safe_dir(e.ai.charge_dir, to_player)
        }
        "boss_swarmqueen"
            if matches!(
                e.ai.sub_state,
                EnemySubState::QueenSwoopWindup
                    | EnemySubState::QueenSwoopDash
                    | EnemySubState::QueenRallyWindup
            ) =>
        {
            safe_dir(e.ai.charge_dir, to_player)
        }
        "tank" if e.ai.turret_dir.length_squared() > 0.25 => e.ai.turret_dir.normalized(),
        "charger"
            if matches!(
                e.ai.sub_state,
                EnemySubState::ChargerWindup | EnemySubState::ChargerCharging
            ) =>
        {
            if e.ai.charge_dir.length_squared() > 1e-4 {
                e.ai.charge_dir.normalized()
            } else {
                to_player
            }
        }
        // Sniper turns to face its locked shot during the aim and lock phases
        // (the lock is the tail of SniperWindup), not the player's current spot.
        "sniper" if e.ai.sub_state == EnemySubState::SniperWindup => {
            safe_dir(e.ai.sniper_aim - e.pos, to_player)
        }
        "ranged" | "spitter" | "sniper" => to_player,
        // The craft always squares up behind its shield.
        "sentinel" => crate::sim::bulwark::facing_dir(e),
        _ if e.vel.length_squared() > 9.0 => e.vel.normalized(),
        _ => to_player,
    };
    let mut model_dir = world_move_dir;
    if b != "egg_sac" {
        let turn_blend = if rm {
            1.0
        } else {
            1.0 - (-12.0 * model_turn_dt).exp()
        };
        let facing = model_facing.entry(e.id).or_insert(world_move_dir);
        if rm {
            *facing = world_move_dir;
        } else if turn_blend > 0.0 {
            let cur_a = facing.y.atan2(facing.x);
            let tgt_a = world_move_dir.y.atan2(world_move_dir.x);
            let diff = (tgt_a - cur_a + PI).rem_euclid(TAU) - PI;
            let next_a = cur_a + diff * turn_blend;
            *facing = Vec2::new(next_a.cos(), next_a.sin());
        }
        model_dir = *facing;
    }
    let (fwd, right) = iso_dir(world_move_dir);
    let (aim_f, aim_r) = iso_dir(to_player);

    // Role-coded ground footprint cues & spawn-in arrival warp ring for non-boss enemies.
    if !is_boss && body_on_screen {
        let foot_col = if state.runtime.colorblind_palette {
            base
        } else {
            match b {
                "chaser" => [255, 92, 76],
                "bomber" => [255, 196, 48],
                "ranged" => [72, 188, 255],
                "sniper" => [238, 92, 255],
                "tank" => [76, 228, 224],
                "charger" => [255, 124, 38],
                "spitter" => [178, 255, 48],
                "flyer" => [110, 232, 255],
                "engineer" => [68, 246, 194],
                "sentinel" => [60, 232, 255],
                "splitter" | "shard" => [255, 120, 184],
                "tether" => [160, 134, 255],
                "burrower" => [232, 160, 92],
                "harvester" => [206, 255, 90],
                "conductor" => [255, 222, 140],
                "swarm" => [236, 108, 212],
                "egg_sac" => [255, 108, 138],
                _ => base,
            }
        };
        let gy = sy - 6.0;
        let aspect = (shad_ry / shad_rx.max(1.0)).clamp(0.32, 0.58);
        // One ring per enemy so models read first: affix colour for elites, role colour otherwise.
        let (ring_col, stroke, ring_alpha, grow) = if e.is_elite {
            (elite_affix_color(&e.elite_affix), 2.4, 0.9, 1.24)
        } else {
            (foot_col, 1.3, 0.45, 1.12)
        };
        alpha_batch.ring(
            sx,
            gy,
            shad_rx * grow,
            shad_ry * grow,
            stroke,
            linear_rgba_f(ring_col, ring_alpha, 1.0),
        );
        if warded_by_other {
            alpha_batch.ring(
                sx,
                gy,
                shad_rx * (grow + 0.24),
                shad_ry * (grow + 0.24),
                1.2,
                linear_rgba_f([145, 205, 255], 0.6, 1.0),
            );
        }
        if e.t < 0.28 && !rm {
            let p = (e.t / 0.28).clamp(0.0, 1.0);
            let wr = shad_rx * (0.65 + p * 1.45);
            add_batch.ring(
                sx,
                gy,
                wr,
                wr * aspect,
                2.0 * (1.0 - p * 0.5),
                linear_rgba_f(foot_col, (1.0 - p) * 0.65, 1.5),
            );
        }
    }

    if b == "bomber" && e.ai.sub_state == EnemySubState::BomberWindup {
        let (tx, ty) = to_iso_cam(e.ai.move_target, cam_world, view_w, view_h, shake);
        draw_ground_warning(
            alpha_batch,
            [tx, ty],
            crate::sim::config::BOMB_BLAST_RADIUS * SQRT_2 * ISO_SCALE_X,
            1.0 - e.ai.sub_timer / BOMBER_WINDUP_SECONDS,
            TELEGRAPH_RED,
            e.ai.sub_timer,
            et,
            rm,
        );
    }

    if b == "swarm" && swarm_surge_warning > 0.0 {
        if let Some(brain) = &state.swarm_brain {
            let target = brain.surge_target(e, state.room_radius, &state.map_type);
            let waypoint = crate::sim::locomotion::route_point(
                pos,
                target,
                &state.map_type,
                state.room_radius,
                e.radius + 6.0,
                e.spawn_index,
            );
            let (tx, ty) = to_iso_cam(waypoint, cam_world, view_w, view_h, shake);
            // A second dive is warned in white-hot.
            let rebound = brain.rebound[swarm_formation_key(e).0];
            let warning = mix_rgb(base, if rebound { [255, 255, 255] } else { [255, 238, 198] }, if rebound { 0.92 } else { 0.65 });
            add_batch.line(
                sx,
                sy,
                tx,
                ty,
                1.6,
                linear_rgba_f(warning, 0.28 + swarm_surge_warning * 0.45, 1.3),
            );
            add_batch.circle(tx, ty, 2.4, linear_rgba_f(warning, 0.72, 1.3));
        }
        let radius = (model_r * 1.45).max(12.0);
        let aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let ground_y = sy - 6.0;
        alpha_batch.ellipse(
            sx,
            ground_y,
            radius,
            radius * aspect,
            0.0,
            linear_rgba_f(base, 0.035 + swarm_surge_warning * 0.035, 1.0),
        );
        add_batch.ring(
            sx,
            ground_y,
            radius,
            radius * aspect,
            1.5,
            linear_rgba_f(base, 0.34 + swarm_surge_warning * 0.35, 1.25),
        );
        add_batch.arc_aspect(
            sx,
            ground_y,
            radius * 0.72,
            1.8,
            -FRAC_PI_2,
            TAU * swarm_surge_warning,
            aspect,
            linear_rgba_f(mix_rgb(base, [255, 248, 226], 0.55), 0.78, 1.35),
        );
    }

    if is_boss {
        draw_boss(
            e,
            state,
            sx,
            sy,
            cy,
            r_vis,
            et,
            windup,
            k_spawn,
            model_dir,
            rm,
            render_col,
            base,
            fwd,
            right,
            aim_f,
            aim_r,
            cam_world,
            view_w,
            view_h,
            shake,
            alpha_batch,
            add_batch,
        );
    } else if body_on_screen {
        let is_stunned = state.time < e.stun_until;
        let swarm_surging = b == "swarm"
            && state.swarm_brain.as_ref().is_some_and(|brain| {
                let (subgroup, _) = swarm_formation_key(e);
                brain.subgroup_modes[subgroup] == SwarmMode::Surge
            });
        let turn = world_move_dir.x * to_player.y - world_move_dir.y * to_player.x;
        let lat_accel = (-world_move_dir.y * e.ai.accel_vec.x + world_move_dir.x * e.ai.accel_vec.y)
            / 420.0;
        let accel_bank = lat_accel.clamp(-0.22, 0.22);
        let dodge_bank = if e.ai.dodge_active_left > 0.0 {
            let dodge_side = (world_move_dir.x * e.ai.dodge_direction.y
                - world_move_dir.y * e.ai.dodge_direction.x)
                .clamp(-1.0, 1.0);
            dodge_side * 0.30
        } else {
            0.0
        };
        let attack_pitch = if (b == "chaser" && e.ai.lunge_t > 0.0)
            || (b == "flyer" && e.ai.sub_state == EnemySubState::FlyerDashing)
            || (b == "charger" && e.ai.sub_state == EnemySubState::ChargerCharging)
        {
            0.14
        } else if (b == "charger" && e.ai.charge_brake_t > 0.0)
            || (b == "sniper" && e.ai.sub_state == EnemySubState::SniperRecover)
        {
            -0.16
        } else {
            0.0
        };
        let speed_n = (e.vel.length() / 160.0).clamp(0.0, 1.0);
        let (role_pitch, role_roll, idle_pitch_amp, idle_roll_amp, roll_scale) = match b {
            "chaser" => (
                0.0,
                (et * 4.6 + e.seed).sin() * 0.14 * speed_n,
                0.035,
                0.025,
                1.0,
            ),
            "charger" => (
                0.07,
                (et * 4.6 + e.seed).sin() * 0.06,
                0.028,
                0.02,
                0.85,
            ),
            "tank" => (
                (et * 14.0 + e.seed).sin() * 0.018 * speed_n,
                0.0,
                0.012,
                0.01,
                0.5,
            ),
            "sniper" if e.ai.sub_state == EnemySubState::SniperWindup => (0.0, 0.0, 0.0, 0.0, 0.4),
            "flyer" => (
                0.0,
                (et * 2.8 + e.seed).sin() * 0.12,
                0.04,
                0.03,
                1.1,
            ),
            "swarm" => (
                0.0,
                (et * 7.8 + e.seed).sin() * 0.16,
                0.04,
                0.035,
                1.15,
            ),
            _ => (0.0, 0.0, 0.035, 0.025, 1.0),
        };
        let model_pitch = if rm {
            0.0
        } else if is_stunned {
            0.18
        } else {
            (et * 2.7 + e.seed).sin() * idle_pitch_amp - windup * 0.08 + attack_pitch + role_pitch
        };
        let model_roll = if rm {
            0.0
        } else if is_stunned {
            ((et * 34.0 + e.seed).sin() * 0.12).clamp(-0.24, 0.24)
        } else {
            ((turn * 0.17 + accel_bank + dodge_bank) * roll_scale
                + (et * 3.4 + e.seed).sin() * idle_roll_amp
                + role_roll)
                .clamp(-0.34, 0.34)
        };
        let model_scale = enemy_model_scale(b, r_vis);
        let (alpha_start, add_start) = (alpha_batch.instances.len(), add_batch.instances.len());
        let modeled = crate::render::models3d::draw_enemy_model_posed(
            e,
            alpha_batch,
            add_batch,
            [sx, cy],
            model_dir,
            model_scale,
            model_pitch,
            model_roll,
            et,
            windup,
            k_spawn,
            render_col,
            rm,
            is_stunned,
            swarm_surging,
            state.runtime.colorblind_palette,
        );
        if !modeled {
            draw_non_boss_enemy(
                e,
                sx,
                sy,
                cy,
                r_vis,
                et,
                windup,
                render_col,
                base,
                fwd,
                right,
                aim_f,
                aim_r,
                alpha_batch,
                add_batch,
            );
        }
        // The model layer hangs a gold halo over elites; the affix ground ring already says it.
        if e.is_elite && modeled {
            let halo = linear_rgba_f([255, 218, 86], 1.0, 1.35);
            let mut index = 0;
            add_batch.instances.retain(|i| {
                index += 1;
                !(index > add_start && i.kind == 0 && i.color[..3] == halo[..3])
            });
        }
        // Squash and recoil away from the player while the hit flash lasts.
        if e.hit_flash_timer > 0.0 && !rm {
            let k = (e.hit_flash_timer / 0.12).clamp(0.0, 1.0);
            let away = screen_dir(-to_player);
            let shift = [away[0] * 4.5 * k, away[1] * 4.5 * k];
            let scale = [1.0 + 0.08 * k, 1.0 - 0.08 * k];
            let pivot = [sx, sy - 4.0];
            pose_instances(alpha_batch, alpha_start, pivot, scale, 0.0, shift);
            pose_instances(add_batch, add_start, pivot, scale, 0.0, shift);
        }
    }

    if b == "sniper" && e.ai.sub_state == EnemySubState::SniperWindup {
        let (tx, ty) = to_iso_cam(e.ai.sniper_aim, cam_world, view_w, view_h, shake);
        let locked = e.ai.sub_timer <= SNIPER_LOCK_SECONDS;
        let progress = (1.0 - e.ai.sub_timer / SNIPER_AIM_SECONDS).clamp(0.0, 1.0);
        let pulse = if rm { 0.0 } else { (et * 17.0).sin().abs() };
        let radius = 10.0
            + if rm {
                0.0
            } else {
                progress * 3.0 + pulse * 1.5
            };
        let reticle_col = if locked {
            [255, 112, 165]
        } else {
            [190, 150, 255]
        };
        let alpha = if locked { 235 } else { 185 };
        add_batch.ring(
            tx,
            ty,
            radius,
            radius * 0.58,
            if locked { 2.3 } else { 1.8 },
            linear_rgba(reticle_col, alpha, 1.8),
        );
        let arm = 5.0 + if locked { 2.0 } else { 0.0 };
        for side in [-1.0_f32, 1.0] {
            add_batch.line(
                tx + side * (radius + 2.0),
                ty,
                tx + side * (radius + arm),
                ty,
                1.7,
                linear_rgba(reticle_col, alpha, 1.7),
            );
            add_batch.line(
                tx,
                ty + side * (radius * 0.58 + 2.0),
                tx,
                ty + side * (radius * 0.58 + arm),
                1.7,
                linear_rgba(reticle_col, alpha, 1.7),
            );
        }
        add_batch.circle(
            tx,
            ty,
            if locked { 2.3 } else { 1.5 },
            linear_rgba(reticle_col, 225, 2.0),
        );
        if locked {
            add_batch.ellipse_glow(
                tx,
                ty,
                radius * 1.7,
                radius,
                2.0,
                linear_rgba(reticle_col, 48, 1.2),
            );
        }
    }

    if b == "tank" && e.ai.push_t > 0.0 {
        let surge = (e.ai.push_t / 0.65).clamp(0.0, 1.0);
        let aim_ang = model_dir.y.atan2(model_dir.x) + FRAC_PI_4;
        let shield_r = (model_r + 12.0) * SQRT_2 * ISO_SCALE_X;
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        add_batch.arc_aspect(
            sx,
            cy,
            shield_r,
            4.2,
            aim_ang - 0.85,
            1.70,
            iso_aspect,
            linear_rgba_f([255, 178, 72], 0.58 + surge * 0.34, 1.85),
        );
        add_batch.arc_aspect(
            sx,
            cy,
            shield_r * 1.06,
            1.9,
            aim_ang - 0.78,
            1.56,
            iso_aspect,
            linear_rgba_f([135, 245, 255], 0.75 + surge * 0.2, 2.1),
        );
    }

    if b == "charger" && e.ai.charge_brake_t > 0.0 {
        let brake = (e.ai.charge_brake_t / 0.25).clamp(0.0, 1.0);
        let perp = world_move_dir.perp();
        for side in [-1.0_f32, 1.0] {
            let p0 = e.pos - world_move_dir * 12.0 + perp * (side * 12.0);
            let p1 = p0 - world_move_dir * (18.0 * brake + 6.0);
            let (x0, y0) = to_iso_cam(p0, cam_world, view_w, view_h, shake);
            let (x1, y1) = to_iso_cam(p1, cam_world, view_w, view_h, shake);
            add_batch.line(
                x0,
                y0 - 4.0,
                x1,
                y1 - 4.0,
                2.4,
                linear_rgba_f([255, 195, 92], 0.45 + brake * 0.45, 1.75),
            );
        }
    }

    if b == "tank" && e.max_hp > 0 {
        let hp_frac = e.hp as f32 / e.max_hp as f32;
        if hp_frac <= 0.40 {
            let rx = TANK_DEATH_BLAST_RADIUS * SQRT_2 * ISO_SCALE_X;
            let ry = rx * (ISO_SCALE_Y / ISO_SCALE_X);
            let freq = if hp_frac <= 0.25 { 14.0 } else { 7.0 };
            let pulse = if rm {
                0.7
            } else {
                0.5 + 0.5 * (et * freq).sin()
            };
            add_batch.ring(
                sx,
                sy - 6.0,
                rx,
                ry,
                2.0 + pulse * 0.8,
                linear_rgba_f([120, 255, 155], 0.38 + pulse * 0.42, 1.55),
            );
        }
    }

    if b == "engineer" && e.ai.support_pulse > 0.0 {
        let pulse = (e.ai.support_pulse / 0.8).clamp(0.0, 1.0);
        let rx = 165.0 * SQRT_2 * ISO_SCALE_X;
        let ry = rx * (ISO_SCALE_Y / ISO_SCALE_X);
        add_batch.ring(
            sx,
            sy - 6.0,
            rx,
            ry,
            1.8 + pulse * 0.8,
            linear_rgba_f([95, 245, 195], 0.28 + 0.35 * pulse, 1.45),
        );
    }

    if b == "spitter" && e.ai.sub_state == EnemySubState::SpitterWindup {
        let aim = if (e.ai.sniper_aim - e.pos).length_squared() > 1e-6 {
            (e.ai.sniper_aim - e.pos).normalized()
        } else {
            to_player
        };
        let (angles, range): (&[f32], f32) = if e.ai.volley_mode == 0 {
            (&[-22.0, 0.0, 22.0], 525.0)
        } else {
            (&[-40.0, -14.0, 14.0, 40.0], 487.5)
        };
        for &deg in angles {
            let end = e.pos + aim.rotated_deg(deg) * range;
            let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [sx, sy],
                [ex, ey],
                12.0,
                telegraph_color(SIG_SPITTER_COLOR, state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                rm,
            );
        }
    }

    if b == "engineer" && e.ai.sub_state == EnemySubState::EngineerWindup {
        let (tx, ty) = to_iso_cam(e.ai.move_target, cam_world, view_w, view_h, shake);
        let progress = (1.0 - e.ai.sub_timer / 0.54).clamp(0.0, 1.0);
        add_batch.line(
            sx,
            cy,
            tx,
            ty,
            1.3,
            linear_rgba_f([125, 255, 210], 0.65 + progress * 0.25, 1.8),
        );
        draw_ground_warning(
            alpha_batch,
            [tx, ty],
            28.0 * SQRT_2 * ISO_SCALE_X,
            progress,
            [255, 142, 74],
            e.ai.sub_timer,
            et,
            rm,
        );
    }

    if body_on_screen && !crate::render::bulwark_fx::behind_carrier(e) {
        crate::render::bulwark_fx::draw(e, [sx, sy - 6.0], et, shield_colors, alpha_batch, add_batch);
    }

    if body_on_screen {
        draw_enemy_status_overlays(
            e,
            state.time,
            sx,
            sy,
            cy,
            model_r,
            et,
            state.runtime.reduce_motion,
            alpha_batch,
            add_batch,
        );
        if e.is_chilled(state.time) {
            power_fx::draw_frost(
                e.id,
                [sx, sy - 6.0],
                cy,
                model_r,
                e.chill_until - state.time,
                et,
                alpha_batch,
                add_batch,
            );
        }

        // Slim capsule health tell above damaged enemies.
        if !is_boss {
            draw_enemy_health_bar(e.hp, e.max_hp, sx, cy, model_r, base, alpha_batch);
        }
    }
}

fn draw_enemy_health_bar(
    hp: i32,
    max_hp: i32,
    sx: f32,
    cy: f32,
    visual_radius: f32,
    color: [u8; 3],
    alpha_batch: &mut SdfBatch,
) {
    if hp >= max_hp || max_hp <= 0 {
        return;
    }

    let width = (visual_radius * 1.45).clamp(15.0, 28.0);
    let y = cy + visual_radius + 6.0;
    let left = sx - width * 0.5;
    let right = sx + width * 0.5;
    let fill_right = left + width * (hp as f32 / max_hp as f32).clamp(0.0, 1.0);

    alpha_batch.line(left, y, right, y, 2.7, linear_rgba([8, 13, 22], 185, 1.0));
    if fill_right > left {
        alpha_batch.line(left, y, fill_right, y, 1.5, linear_rgba(color, 230, 1.0));
    }
}

#[inline]
fn iso_dir(dir: Vec2) -> ([f32; 2], [f32; 2]) {
    let sx = (dir.x - dir.y) * ISO_SCALE_X;
    let sy = (dir.x + dir.y) * ISO_SCALE_Y;
    let len = sx.hypot(sy);
    let f = if len > 1e-4 {
        [sx / len, sy / len]
    } else {
        [1.0, 0.0]
    };
    let r = [f[1], -f[0]];
    (f, r)
}

#[inline]
fn pt_local(cx: f32, cy: f32, f: [f32; 2], r: [f32; 2], fwd: f32, side: f32) -> [f32; 2] {
    [cx + f[0] * fwd + r[0] * side, cy + f[1] * fwd + r[1] * side]
}

fn reg_poly(cx: f32, cy: f32, r: f32, sides: usize, rot: f32, aspect_y: f32) -> Vec<[f32; 2]> {
    let mut pts = Vec::with_capacity(sides);
    for i in 0..sides {
        let a = rot + (i as f32 / sides as f32) * TAU;
        pts.push([cx + a.cos() * r, cy + a.sin() * r * aspect_y]);
    }
    pts
}

fn draw_hull(
    alpha_batch: &mut SdfBatch,
    pts: &[[f32; 2]],
    fill: [f32; 4],
    rim: [f32; 4],
    rim_w: f32,
) {
    alpha_batch.polyline_closed(pts, rim_w + 2.0, linear_rgba([8, 12, 22], 235, 1.0));
    alpha_batch.polygon(pts, fill);
    alpha_batch.polyline_closed(pts, rim_w, rim);
}

#[allow(clippy::too_many_arguments)]
fn draw_thruster(
    add_batch: &mut SdfBatch,
    cx: f32,
    cy: f32,
    f: [f32; 2],
    r: [f32; 2],
    back_off: f32,
    side_off: f32,
    len: f32,
    thick: f32,
    col: [u8; 3],
    et: f32,
) {
    let flk = 0.78 + 0.22 * (et * 34.0 + side_off).sin().abs();
    let p0 = pt_local(cx, cy, f, r, -back_off, side_off);
    let p1 = pt_local(cx, cy, f, r, -(back_off + len * flk * 1.25), side_off);
    add_batch.comet(
        p0,
        p1,
        thick * 0.85,
        crate::render::vfx::CometStyle::Plasma,
        et,
        (side_off * 0.13).rem_euclid(1.0),
        linear_rgba_f(col, 0.9, 1.1),
    );
}

/// State that the ground ring cannot say: affix ranges, timed channels, shields and stuns.
#[allow(clippy::too_many_arguments)]
/// The idle reach of a support or elite: a thin plain ring, so it never reads as a danger zone.
fn idle_radius_ring(alpha: &mut SdfBatch, [x, y]: [f32; 2], rx: f32, color: [u8; 3]) {
    alpha.ring(x, y, rx, rx * GROUND_SQUASH, 1.1, linear_rgba_f(color, 0.17, 1.0));
}

fn draw_enemy_status_overlays(
    e: &Enemy,
    now: f32,
    sx: f32,
    sy: f32,
    cy: f32,
    r_vis: f32,
    et: f32,
    reduce_motion: bool,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    let seed = (e.id % 89) as f32 / 89.0;
    let clock = if reduce_motion { 0.0 } else { et };
    let feet = [sx, sy - 6.0];
    if e.is_elite {
        let affix_col = elite_affix_color(&e.elite_affix);
        // Every elite stands on a small turning rune of its affix colour.
        add_batch.sigil(feet, ground_px(r_vis + 9.0), 1.0, false, clock * 1.5, linear_rgba_f(affix_col, 0.28, 1.0));
        match e.elite_affix.as_str() {
            "volatile" => {
                let rx = ground_px(ELITE_VOLATILE_BLAST_RADIUS);
                let hp_frac = e.hp as f32 / e.max_hp.max(1) as f32;
                if hp_frac <= 0.40 {
                    let swell = if reduce_motion { 0.6 } else { (et * 1.6).fract() };
                    alpha_batch.danger_zone(feet, rx / 0.965, swell, 0.0, clock, linear_rgba_f(affix_col, 0.6, 1.0));
                    for side in [-1.0_f32, 1.0] {
                        alpha_batch.flame([sx + side * r_vis * 0.6, cy - r_vis * 0.3], 6.0, r_vis * 1.3, 0.8, clock, seed + 0.2 * side, linear_rgba_f(affix_col, 0.9, 1.05));
                    }
                } else {
                    idle_radius_ring(alpha_batch, feet, rx, affix_col);
                }
            }
            "swift" => {
                if e.ai.dodge_active_left > 0.0 && e.ai.dodge_direction.length_squared() > 1e-4 {
                    let away = screen_dir(-e.ai.dodge_direction.normalized());
                    for k in -1..=1 {
                        let off = k as f32 * r_vis * 0.55;
                        let head = [sx - away[1] * off + away[0] * r_vis * 0.5, cy + away[0] * off + away[1] * r_vis * 0.5];
                        add_batch.comet(head, [head[0] + away[0] * 34.0, head[1] + away[1] * 34.0], 3.0, CometStyle::Spark, clock, seed, linear_rgba_f([165, 248, 255], 0.85, 1.2));
                    }
                }
            }
            "shielded" => {
                if e.ai.shield_channel_left > 0.0 {
                    // Visible interruptible Aegis Recharge channeling ring
                    let prog = (1.0 - e.ai.shield_channel_left / 0.80).clamp(0.0, 1.0);
                    add_batch.sigil(feet, ground_px(r_vis + 17.0), prog, true, clock * 3.0, linear_rgba_f([185, 245, 255], 0.95, 1.2));
                    add_batch.light_pillar(feet, r_vis * 0.9, r_vis * 3.4, clock, seed, linear_rgba_f([150, 230, 255], 0.4 + 0.5 * prog, 1.1));
                }
            }
            "reflector" => {
                // A short facing plate while the reflect is ready.
                if e.ai.reflect_cd_left <= 0.0 {
                    let spin = if reduce_motion { 0.0 } else { et * 1.6 };
                    let rim = |a: f32| [sx + a.cos() * (r_vis + 8.0), cy + a.sin() * (r_vis + 8.0)];
                    for k in 0..3 {
                        let a = spin + k as f32 * 0.4;
                        add_batch.energy_beam(rim(a), rim(a + 0.4), 2.2, 0.85, clock, seed, linear_rgba_f(affix_col, 1.0, 1.0));
                    }
                }
            }
            "mender" => {
                let pulse = e.ai.mender_pulse.clamp(0.0, 1.0);
                let rx = ground_px(ELITE_MENDER_RADIUS);
                idle_radius_ring(alpha_batch, feet, rx, affix_col);
                if pulse > 0.01 {
                    add_batch.sigil(feet, rx / 0.94, pulse, false, clock * 0.5, linear_rgba_f(affix_col, 0.5 * pulse, 1.0));
                    add_batch.blast_ring(feet, rx, 1.0 - pulse, 0.035, seed, linear_rgba_f(affix_col, 0.85, 1.1));
                }
            }
            "warden" => {
                let rx = ground_px(ELITE_WARD_RADIUS);
                idle_radius_ring(alpha_batch, feet, rx, affix_col);
                // Expanding Bulwark Pulse ripple right after the pulse fires (cd resets near 4.5s).
                if e.ai.elite_action_cd > 3.7 {
                    let rp = (1.0 - (e.ai.elite_action_cd - 3.7) / 0.8).clamp(0.0, 1.0);
                    add_batch.blast_ring(feet, rx * (0.25 + 0.75 * rp), rp * 0.8, 0.045, seed, linear_rgba_f([180, 232, 255], 0.9, 1.15));
                }
            }
            _ => {}
        }
    }

    // A faint hex bubble: the shield reads without covering the model.
    if e.shield > 0 {
        // Only the Aegis elite gets a strong one; packs of shielded grunts stay readable.
        let strong = e.is_elite && e.elite_affix == "shielded";
        add_batch.bubble(
            [sx, cy],
            r_vis + 7.0,
            if strong { 1.0 } else { 0.3 },
            0.0,
            0.0,
            clock + seed * 9.0,
            linear_rgba([70, 196, 255], if strong { 210 } else { 115 }, 1.0),
        );
    }

    if now < e.stun_until {
        let y = cy + r_vis + 9.0;
        let a = if reduce_motion { 0.0 } else { et * 7.5 };
        let orbit = |a: f32| [sx + a.cos() * 11.0, y + a.sin() * 3.6];
        for k in [0.0, PI] {
            add_batch.comet(orbit(a + k), orbit(a + k - 1.1), 2.8, CometStyle::Friendly, clock, seed, linear_rgba([170, 225, 255], 240, 1.3));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_non_boss_enemy(
    e: &Enemy,
    sx: f32,
    sy: f32,
    cy: f32,
    r: f32,
    et: f32,
    windup: f32,
    col: [u8; 3],
    base: [u8; 3],
    f: [f32; 2],
    rt: [f32; 2],
    af: [f32; 2],
    ar: [f32; 2],
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    let rim = linear_rgba(mix_rgb(col, [255, 255, 255], 0.42), 235, 1.25);
    let fill = linear_rgba(col, 250, 1.05);
    let dark_trim = linear_rgba(mix_rgb(col, [12, 16, 28], 0.65), 245, 1.0);

    match e.behavior.as_str() {
        "chaser" => {
            // Dart Interceptor: swept delta wings, thruster flare, glowing nose fangs
            draw_thruster(
                add_batch,
                sx,
                cy,
                f,
                rt,
                r * 0.72,
                0.0,
                r * 0.85,
                3.2,
                col,
                et,
            );
            let hull = [
                pt_local(sx, cy, f, rt, r * 1.15, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.65, r * 0.92),
                pt_local(sx, cy, f, rt, -r * 0.38, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.65, -r * 0.92),
            ];
            draw_hull(alpha_batch, &hull, fill, rim, 1.5);
            let visor = pt_local(sx, cy, f, rt, r * 0.35, 0.0);
            alpha_batch.circle(
                visor[0],
                visor[1],
                r * 0.25,
                linear_rgba([16, 22, 34], 245, 1.0),
            );
            add_batch.circle(
                visor[0],
                visor[1],
                r * 0.14,
                linear_rgba([255, 120, 95], 235, 1.9),
            );
            if e.ai.lunge_windup > 0.0 || e.ai.lunge_t > 0.0 {
                let nose = pt_local(sx, cy, f, rt, r * 1.25, 0.0);
                add_batch.circle(
                    nose[0],
                    nose[1],
                    3.8 + windup * 3.0,
                    linear_rgba([255, 220, 140], 240, 2.0),
                );
            }
        }
        "ranged" => {
            // Catamaran Rail-Marksman tracking player directly
            let chassis = [
                pt_local(sx, cy, af, ar, r * 0.78, r * 0.58),
                pt_local(sx, cy, af, ar, -r * 0.75, r * 0.78),
                pt_local(sx, cy, af, ar, -r * 0.52, 0.0),
                pt_local(sx, cy, af, ar, -r * 0.75, -r * 0.78),
                pt_local(sx, cy, af, ar, r * 0.78, -r * 0.58),
            ];
            draw_hull(alpha_batch, &chassis, fill, rim, 1.5);
            for side in [-r * 0.34, r * 0.34] {
                let b0 = pt_local(sx, cy, af, ar, r * 0.15, side);
                let b1 = pt_local(sx, cy, af, ar, r * 1.32, side * 0.7);
                alpha_batch.line(
                    b0[0],
                    b0[1],
                    b1[0],
                    b1[1],
                    3.4,
                    linear_rgba([26, 36, 52], 245, 1.0),
                );
                add_batch.line(
                    b0[0],
                    b0[1],
                    b1[0],
                    b1[1],
                    1.4,
                    linear_rgba([255, 120, 175], 210, 1.65),
                );
            }
            let tip = pt_local(sx, cy, af, ar, r * 1.35, 0.0);
            let charge = (1.0 - (e.attack_cd / 0.45).clamp(0.0, 1.0)).max(windup);
            add_batch.circle(
                tip[0],
                tip[1],
                2.2 + charge * 3.2,
                linear_rgba([255, 220, 240], 210, 2.0),
            );
            alpha_batch.circle(sx, cy, r * 0.30, linear_rgba([16, 20, 32], 245, 1.0));
            add_batch.circle(
                sx,
                cy,
                r * 0.16,
                linear_rgba(mix_rgb(base, [255, 255, 255], 0.5), 240, 1.8),
            );
        }
        "sniper" => {
            // Longline Interceptor: narrow scope chassis and a charged, forward rail cannon.
            let chassis = [
                pt_local(sx, cy, af, ar, r * 1.02, 0.0),
                pt_local(sx, cy, af, ar, r * 0.24, r * 0.52),
                pt_local(sx, cy, af, ar, -r * 0.82, r * 0.48),
                pt_local(sx, cy, af, ar, -r * 1.08, 0.0),
                pt_local(sx, cy, af, ar, -r * 0.82, -r * 0.48),
                pt_local(sx, cy, af, ar, r * 0.24, -r * 0.52),
            ];
            draw_hull(alpha_batch, &chassis, fill, rim, 1.55);
            let barrel_a = pt_local(sx, cy, af, ar, r * 0.12, 0.0);
            let barrel_b = pt_local(sx, cy, af, ar, r * 1.62, 0.0);
            alpha_batch.line(
                barrel_a[0],
                barrel_a[1],
                barrel_b[0],
                barrel_b[1],
                5.4,
                dark_trim,
            );
            alpha_batch.line(barrel_a[0], barrel_a[1], barrel_b[0], barrel_b[1], 2.1, rim);
            for side in [-1.0_f32, 1.0] {
                let coil_a = pt_local(sx, cy, af, ar, -r * 0.18, side * r * 0.32);
                let coil_b = pt_local(sx, cy, af, ar, r * 0.82, side * r * 0.32);
                alpha_batch.line(
                    coil_a[0],
                    coil_a[1],
                    coil_b[0],
                    coil_b[1],
                    2.2,
                    linear_rgba([36, 24, 58], 240, 1.0),
                );
                add_batch.line(
                    coil_a[0],
                    coil_a[1],
                    coil_b[0],
                    coil_b[1],
                    1.1,
                    linear_rgba([220, 170, 255], 190, 1.6),
                );
            }
            let charge = windup.max((1.0 - (e.attack_cd / 0.6).clamp(0.0, 1.0)) * 0.35);
            let muzzle = pt_local(sx, cy, af, ar, r * 1.66, 0.0);
            add_batch.circle(
                muzzle[0],
                muzzle[1],
                2.3 + charge * 4.0,
                linear_rgba([255, 215, 255], 230, 1.8 + charge),
            );
            alpha_batch.circle(sx, cy, r * 0.24, linear_rgba([18, 14, 34], 248, 1.0));
            add_batch.circle(sx, cy, r * 0.12, linear_rgba([240, 205, 255], 245, 2.0));
        }
        "bomber" => {
            // Hex Ordinance Carrier with flickering exposed volatile core
            let hex = reg_poly(sx, cy, r * 1.02, 6, et * 0.5, 0.85);
            draw_hull(alpha_batch, &hex, fill, rim, 1.7);
            for s in [-1.0_f32, 1.0] {
                let p0 = pt_local(sx, cy, f, rt, -r * 0.1, s * r * 0.85);
                let p1 = pt_local(sx, cy, f, rt, -r * 0.55, s * r * 1.25);
                alpha_batch.line(p0[0], p0[1], p1[0], p1[1], 4.0, dark_trim);
            }
            let fuse_spd = if e.ai.sub_timer > 0.0 || e.attack_cd < 0.7 {
                22.0
            } else {
                5.5
            };
            let strobe = 0.5 + 0.5 * (et * fuse_spd).sin();
            add_batch.glow(
                sx,
                cy,
                r * 1.5,
                1.8,
                linear_rgba_f([255, 165, 50], 0.28 + 0.35 * strobe, 1.65),
            );
            alpha_batch.circle(sx, cy, r * 0.46, linear_rgba([28, 18, 18], 245, 1.0));
            add_batch.circle(
                sx,
                cy,
                r * (0.28 + 0.14 * strobe),
                linear_rgba([255, 225, 110], 245, 2.1),
            );
        }
        "tank" => {
            // Siege Juggernaut with heavy shoulder armor & rotating turret toward player
            let oct = reg_poly(sx, cy, r * 1.10, 8, PI / 8.0, 0.86);
            draw_hull(alpha_batch, &oct, fill, rim, 2.1);
            alpha_batch.ring(sx, cy, r * 0.76, r * 0.65, 3.0, dark_trim);
            let m0 = [sx, cy + 2.0];
            let m1 = pt_local(sx, cy + 2.0, af, ar, r * 1.32, 0.0);
            alpha_batch.line(
                m0[0],
                m0[1],
                m1[0],
                m1[1],
                6.0,
                linear_rgba([26, 36, 48], 245, 1.0),
            );
            alpha_batch.line(m0[0], m0[1], m1[0], m1[1], 3.2, rim);
            alpha_batch.circle(sx, cy + 2.0, r * 0.40, dark_trim);
            add_batch.circle(
                sx,
                cy + 2.0,
                r * 0.18,
                linear_rgba([135, 255, 165], 235, 1.9),
            );
            if e.ai.push_t > 0.0 {
                add_batch.ring(
                    sx,
                    cy,
                    r * 1.34,
                    r * 1.15,
                    2.6,
                    linear_rgba([255, 175, 80], 190, 1.7),
                );
            }
        }
        "charger" => {
            // Wedge Rammer with twin serrated horns & supersonic charge cone
            let rushing = e.ai.charger_dashing || e.ai.sub_state == EnemySubState::ChargerCharging;
            draw_thruster(
                add_batch,
                sx,
                cy,
                f,
                rt,
                r * 0.78,
                -r * 0.34,
                r * if rushing { 1.45 } else { 0.8 },
                3.4,
                [255, 175, 70],
                et,
            );
            draw_thruster(
                add_batch,
                sx,
                cy,
                f,
                rt,
                r * 0.78,
                r * 0.34,
                r * if rushing { 1.45 } else { 0.8 },
                3.4,
                [255, 175, 70],
                et,
            );
            let wedge = [
                pt_local(sx, cy, f, rt, r * 1.12, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.72, r * 0.88),
                pt_local(sx, cy, f, rt, -r * 0.55, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.72, -r * 0.88),
            ];
            draw_hull(alpha_batch, &wedge, fill, rim, 1.7);
            for side in [-1.0_f32, 1.0] {
                let h0 = pt_local(sx, cy, f, rt, r * 0.50, side * r * 0.38);
                let h1 = pt_local(sx, cy, f, rt, r * 1.46, side * r * 0.56);
                let h2 = pt_local(sx, cy, f, rt, r * 0.25, side * r * 0.68);
                alpha_batch.triangle(h0, h1, h2, linear_rgba([250, 240, 225], 240, 1.2));
            }
            if rushing {
                let cone = pt_local(sx, cy, f, rt, r * 1.50, 0.0);
                add_batch.glow(
                    cone[0],
                    cone[1],
                    18.0,
                    1.7,
                    linear_rgba([255, 155, 75], 165, 1.9),
                );
            }
        }
        "spitter" => {
            // Venom Bio-Artillery with 3 glowing acid sacs & forward mandibles
            let body = [
                pt_local(sx, cy, af, ar, r * 0.90, 0.0),
                pt_local(sx, cy, af, ar, r * 0.25, r * 0.88),
                pt_local(sx, cy, af, ar, -r * 0.85, r * 0.62),
                pt_local(sx, cy, af, ar, -r * 0.85, -r * 0.62),
                pt_local(sx, cy, af, ar, r * 0.25, -r * 0.88),
            ];
            draw_hull(alpha_batch, &body, fill, rim, 1.6);
            let sac_pulse = 0.85 + 0.15 * (et * 5.2 + e.seed).sin();
            for (fs, ss) in [(-0.28, 0.62), (-0.28, -0.62), (-0.52, 0.0)] {
                let sp = pt_local(sx, cy, af, ar, r * fs, r * ss);
                alpha_batch.circle(
                    sp[0],
                    sp[1],
                    r * 0.34 * sac_pulse,
                    linear_rgba([195, 255, 90], 235, 1.35),
                );
                add_batch.circle(
                    sp[0],
                    sp[1],
                    r * 0.16,
                    linear_rgba([235, 255, 180], 220, 1.8),
                );
            }
            for s in [-1.0_f32, 1.0] {
                let m0 = pt_local(sx, cy, af, ar, r * 0.72, s * r * 0.34);
                let m1 = pt_local(sx, cy, af, ar, r * 1.32, s * r * 0.16);
                alpha_batch.line(
                    m0[0],
                    m0[1],
                    m1[0],
                    m1[1],
                    2.6,
                    linear_rgba([30, 38, 22], 240, 1.0),
                );
            }
        }
        "flyer" => {
            // Swept-forward crescent wing falcon with animated bank & windup trail
            let flap = 0.85 + 0.22 * (et * 12.0 + e.seed).sin();
            let wings = [
                pt_local(sx, cy, f, rt, r * 1.15, 0.0),
                pt_local(sx, cy, f, rt, r * 0.55, r * 1.48 * flap),
                pt_local(sx, cy, f, rt, -r * 0.52, r * 0.92 * flap),
                pt_local(sx, cy, f, rt, -r * 0.88, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.52, -r * 0.92 * flap),
                pt_local(sx, cy, f, rt, r * 0.55, -r * 1.48 * flap),
            ];
            draw_hull(alpha_batch, &wings, fill, rim, 1.5);
            draw_thruster(
                add_batch,
                sx,
                cy,
                f,
                rt,
                r * 0.86,
                0.0,
                r * 0.95,
                2.8,
                [145, 225, 255],
                et,
            );
            let visor = pt_local(sx, cy, f, rt, r * 0.42, 0.0);
            add_batch.circle(
                visor[0],
                visor[1],
                r * 0.18,
                linear_rgba([210, 245, 255], 240, 1.9),
            );
        }
        "engineer" => {
            // Fabricator Hex-Rig with welding claw & forward scanner arc
            let rig = reg_poly(sx, cy, r * 0.96, 6, 0.0, 0.88);
            draw_hull(alpha_batch, &rig, fill, rim, 1.6);
            alpha_batch.circle(sx, cy, r * 0.34, dark_trim);
            add_batch.circle(sx, cy, r * 0.15, linear_rgba([120, 255, 210], 235, 1.85));
            let c0 = pt_local(sx, cy, f, rt, r * 0.65, r * 0.42);
            let c1 = pt_local(sx, cy, f, rt, r * 1.24, r * 0.62);
            let c2 = pt_local(sx, cy, f, rt, r * 1.24, r * 0.12);
            alpha_batch.line(
                c0[0],
                c0[1],
                c1[0],
                c1[1],
                2.4,
                linear_rgba([235, 245, 250], 235, 1.1),
            );
            alpha_batch.line(
                c0[0],
                c0[1],
                c2[0],
                c2[1],
                2.4,
                linear_rgba([235, 245, 250], 235, 1.1),
            );
            if e.ai.support_pulse > 0.0 {
                add_batch.arc(
                    sx,
                    cy,
                    r * 1.38,
                    1.8,
                    et * 2.8,
                    2.3,
                    linear_rgba([95, 245, 195], 165, 1.5),
                );
            }
        }
        "swarm" => {
            // Razor Stinger with fluttering wings & venom barb
            let jit = (et * 24.0 + e.seed).sin() * 0.25;
            let stinger = [
                pt_local(sx, cy, f, rt, r * 1.22, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.30, r * (1.05 + jit)),
                pt_local(sx, cy, f, rt, -r * 0.92, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.30, -r * (1.05 + jit)),
            ];
            draw_hull(alpha_batch, &stinger, fill, rim, 1.3);
            add_batch.circle(sx, cy, r * 0.22, linear_rgba([255, 220, 255], 235, 1.9));
        }
        "egg_sac" => {
            // Rooted Chrysalis Cocoon with pulsing bio-ribs & urgent hatch glow
            for i in 0..5 {
                let a = (i as f32 / 5.0) * TAU + e.seed;
                alpha_batch.line(
                    sx,
                    sy - 4.0,
                    sx + a.cos() * (r * 1.18),
                    sy - 5.0 + a.sin() * (r * 0.56),
                    2.5,
                    dark_trim,
                );
            }
            alpha_batch.ellipse(
                sx,
                cy,
                r * 0.95,
                r * 1.08,
                0.0,
                linear_rgba([8, 12, 22], 235, 1.0),
            );
            alpha_batch.ellipse(
                sx,
                cy,
                r * 0.84,
                r * 0.96,
                0.0,
                linear_rgba(mix_rgb(col, [185, 150, 175], 0.35), 245, 1.05),
            );
            let ur = (1.0 - (e.ai.hatch_timer / e.ai.max_hatch_timer.max(0.1)).clamp(0.0, 1.0))
                .max(0.15);
            let h_col = mix_rgb([255, 95, 125], [255, 220, 140], ur);
            add_batch.glow(
                sx,
                cy,
                r * 1.4,
                1.7,
                linear_rgba_f(h_col, 0.30 + 0.35 * ur, 1.65),
            );
            add_batch.circle(
                sx,
                cy,
                r * (0.34 + 0.16 * (et * 10.0).sin().abs()),
                linear_rgba(h_col, 240, 2.0),
            );
        }
        _ => {
            let hull = [
                pt_local(sx, cy, f, rt, r * 1.05, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.65, r * 0.85),
                pt_local(sx, cy, f, rt, -r * 0.65, -r * 0.85),
            ];
            draw_hull(alpha_batch, &hull, fill, rim, 1.5);
        }
    }
}

/// Entrance impact ring and the signature-cast rune circle, all on the floor.
#[allow(clippy::too_many_arguments)]
fn draw_boss_state_ground(
    e: &Enemy,
    sx: f32,
    sy: f32,
    r: f32,
    spin: f32,
    broken: bool,
    reduce_motion: bool,
    batch: &mut SdfBatch,
) {
    let (x, y) = (sx, sy - 6.0);
    let accent = boss_accent(&e.behavior);
    let seed = (e.id % 97) as f32 / 97.0;

    if e.t >= BOSS_DESCENT_SECONDS && e.t < BOSS_ENTRY_SECONDS {
        let u = (e.t - BOSS_DESCENT_SECONDS) / (BOSS_ENTRY_SECONDS - BOSS_DESCENT_SECONDS);
        let ease = if reduce_motion { 0.7 } else { 1.0 - (1.0 - u).powi(3) };
        let rx = r * (1.4 + 3.4 * ease);
        batch.scorch([x, y], r * 3.2, u * 0.5, 1.0, seed, linear_rgba_f(accent, 0.9, 1.0));
        batch.blast_ring([x, y], rx, 0.2 + u * 0.7, 0.05, seed, linear_rgba_f(mix_rgb(accent, [255, 236, 210], 0.2), 0.9, 1.05));
        for i in 0..10 {
            let p = on_ground([x, y], rx * 0.8, i as f32 * (TAU / 10.0) + seed * TAU);
            batch.smoke(p, r * 0.5, 0.2 + 0.7 * u, (seed + 0.1 * i as f32).fract(), linear_rgba_f(SMOKE_DARK, 0.8, 1.0));
        }
    }

    let Some(cast) = e.ai.signature.filter(|_| !broken) else {
        return;
    };
    let grow = (cast.t / 0.4).clamp(0.0, 1.0);
    let turn = if reduce_motion { 0.0 } else { spin };
    let outer = r * 2.7 * (0.6 + 0.4 * grow);
    batch.vortex([x, y], outer * 0.9, 1.6, turn, linear_rgba_f(accent, 0.45 * grow, 1.0));
    batch.sigil([x, y], outer / 0.94, grow, true, turn, linear_rgba_f(accent, 0.95 * grow, 1.25));
    // Energy streams converging on the body.
    for i in 0..8 {
        let a = -turn * 0.35 + i as f32 * (TAU / 8.0);
        let phase = if reduce_motion {
            0.5
        } else {
            (cast.t * 1.6 + i as f32 * 0.37).fract()
        };
        let far = r * (3.9 - 2.6 * phase);
        batch.comet(
            on_ground([x, y], far, a),
            on_ground([x, y], far + r * 1.4, a - 0.25),
            3.4,
            CometStyle::Spark,
            turn,
            i as f32 * 0.12,
            linear_rgba_f(mix_rgb(accent, [255, 255, 255], 0.25), grow * (0.35 + 0.65 * phase), 1.3),
        );
    }
}

/// Gold shards and stars circling above a broken boss.
fn draw_stun_shards(
    sx: f32,
    cy: f32,
    r: f32,
    now: f32,
    reduce_motion: bool,
    batch: &mut SdfBatch,
) {
    let turn = if reduce_motion { 0.4 } else { now * 3.4 };
    let gold = [255, 196, 64];
    let orbit = |a: f32| [sx + a.cos() * r * 1.15, cy + r * 1.25 + a.sin() * r * 0.34];
    for i in 0..6 {
        let a = turn + i as f32 * (TAU / 6.0);
        let at = orbit(a);
        batch.comet(at, orbit(a - 0.75), 4.2, CometStyle::Friendly, turn, i as f32 * 0.16, linear_rgba_f(gold, 0.95, 1.2));
        if i % 2 == 0 {
            if reduce_motion {
                batch.glow(at[0], at[1], 10.0, 1.8, linear_rgba_f(gold, 0.6, 1.2));
            } else {
                batch.star_flash(at, 17.0, 0.2, a * 0.5, 0.2, linear_rgba_f(gold, 0.95, 1.1));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_boss(
    e: &Enemy,
    state: &SimState,
    sx: f32,
    sy: f32,
    cy: f32,
    r: f32,
    et: f32,
    windup: f32,
    k_spawn: f32,
    model_facing: Vec2,
    reduce_motion: bool,
    render_col: [u8; 3],
    base: [u8; 3],
    f: [f32; 2],
    rt: [f32; 2],
    af: [f32; 2],
    _ar: [f32; 2],
    cam_world: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    let raged = is_raged(e);
    let phase = e.ai.phase.clamp(0, 2) as f32;
    let rage_col = if raged {
        [255, 75, 95]
    } else {
        mix_rgb(base, [255, 218, 170], phase * 0.14)
    };
    // A boss under sustained fire would sit permanently white; keep its colours readable.
    let render_col = if e.hit_flash_timer > 0.0 {
        mix_rgb(base, [255, 255, 255], 0.35)
    } else {
        render_col
    };
    let pose = boss_pose(e, state.time, reduce_motion);
    let hull_fill = linear_rgba(render_col, 250, 1.1);
    let hull_rim = linear_rgba(
        mix_rgb(render_col, [255, 255, 255], if raged { 0.62 } else { 0.42 }),
        245,
        1.4,
    );
    let dark_plate = linear_rgba([16, 22, 36], 245, 1.0);

    // 1. Floor ring and a soft ground light, both under the model.
    let aspect = (ISO_SCALE_Y / ISO_SCALE_X).clamp(0.4, 0.6);
    let ring_r = r * 1.55 * k_spawn * (1.0 + phase * 0.025);
    let ring_rot = et
        * if raged {
            1.9 + phase * 0.18
        } else {
            0.85 + phase * 0.18
        };
    alpha_batch.ellipse_glow(
        sx,
        sy - 6.0,
        r * 2.0,
        r * 2.0 * aspect,
        1.6,
        linear_rgba_f(rage_col, 40.0 / 255.0, 1.0),
    );
    for s in 0..3 {
        let a = ring_rot + s as f32 * (TAU / 3.0);
        alpha_batch.arc_aspect(
            sx,
            sy - 4.0,
            ring_r,
            2.6 + phase * 0.35,
            a,
            1.35,
            aspect,
            linear_rgba_f(rage_col, if raged { 0.8 } else { 0.45 + phase * 0.11 }, 1.1),
        );
    }
    draw_boss_state_ground(e, sx, sy, r, ring_rot, pose.broken, reduce_motion, alpha_batch);
    // Rage embers rise off the armour; they carry the heat without flooding the body in colour.
    if raged && !reduce_motion {
        for i in 0..6 {
            let seed = i as f32 * 0.37;
            let t = (et * 0.45 + seed).fract();
            let ex = sx + ((i as f32) * 2.9).sin() * r * 0.7;
            let ey = cy + r * 0.1 + t * r * 1.6;
            let fade = (1.0 - t) * (t * 6.0).min(1.0);
            add_batch.circle(ex, ey, 1.4, linear_rgba_f([255, 170, 110], fade * 0.9, 2.0));
        }
    }
    // Brute charge lane, leap landing marker and boulder landing cues
    if e.behavior == "boss_brute" {
        if let Some((dir, len)) = brute_charge_lane(e, state.room_radius, &state.map_type) {
            let (lx, ly) = to_iso_cam(e.pos + dir * len, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [sx, sy],
                [lx, ly],
                e.radius,
                telegraph_color([255, 65, 65], state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                reduce_motion,
            );
        } else if matches!(
            e.ai.sub_state,
            EnemySubState::BruteLeapWindup | EnemySubState::BruteLeap
        ) {
            if e.ai.sub_state == EnemySubState::BruteLeap {
                // A tight dark shadow under the body shows where it is over the floor.
                let u = brute_leap_progress(e);
                let rx = r * (1.5 - 2.4 * u * (1.0 - u));
                let ry = rx * (ISO_SCALE_Y / ISO_SCALE_X);
                alpha_batch.ellipse(sx, sy - 6.0, rx, ry, 0.0, linear_rgba_f([0, 0, 0], 0.6, 1.0));
            }
            let left = e.ai.sub_timer
                + if e.ai.sub_state == EnemySubState::BruteLeapWindup {
                    BRUTE_LEAP_TIME
                } else {
                    0.0
                };
            let (lx, ly) = to_iso_cam(e.ai.move_target, cam_world, view_w, view_h, shake);
            draw_ground_warning(
                alpha_batch,
                [lx, ly],
                brute_leap_radius(e) * SQRT_2 * ISO_SCALE_X,
                1.0 - left / (BRUTE_LEAP_WINDUP + BRUTE_LEAP_TIME),
                telegraph_color([255, 96, 40], state.runtime.colorblind_palette),
                left,
                et,
                reduce_motion,
            );
        } else if e.ai.sub_state == EnemySubState::BruteBoulderWindup {
            for pos in
                e.ai.summon_targets
                    .iter()
                    .take(e.ai.summon_target_count as usize)
            {
                let (bx, by) = to_iso_cam(*pos, cam_world, view_w, view_h, shake);
                draw_ground_warning(
                    alpha_batch,
                    [bx, by],
                    54.0 * SQRT_2 * ISO_SCALE_X,
                    windup,
                    [255, 132, 60],
                    e.ai.sub_timer,
                    et,
                    reduce_motion,
                );
            }
        }
    }

    if e.behavior == "boss_laser" && e.ai.sub_state == EnemySubState::LaserCharge {
        let locked_dir = if e.ai.charge_dir.length_squared() > 1e-6 {
            e.ai.charge_dir.normalized()
        } else {
            Vec2::new(1.0, 0.0)
        };
        let sweep = (BOSS_LASER_SWEEP_BASE_DEG
            + e.ai.phase.clamp(0, 2) as f32 * BOSS_LASER_SWEEP_PER_PHASE_DEG)
            .to_radians();
        let reach = state.room_radius * 2.2;
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let r_scr = reach * SQRT_2 * ISO_SCALE_X;
        let center_rad = locked_dir.y.atan2(locked_dir.x);
        let sector_start = center_rad - sweep + FRAC_PI_4;
        alpha_batch.sector(
            sx,
            sy,
            r_scr,
            sector_start,
            sweep * 2.0,
            iso_aspect,
            linear_rgba_f([255, 85, 210], 0.018 + windup * 0.022, 1.0),
        );
        add_batch.arc_aspect(
            sx,
            sy,
            (r * 3.0).min(r_scr),
            2.0,
            sector_start,
            sweep * 2.0,
            iso_aspect,
            linear_rgba_f([255, 130, 235], 0.35 + windup * 0.35, 1.5),
        );
        for offset in [-sweep, 0.0, sweep] {
            let end = e.pos + locked_dir.rotated_rad(offset) * reach;
            let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [sx, sy],
                [ex, ey],
                if offset == 0.0 { 16.0 } else { 12.0 },
                telegraph_color([255, 95, 190], state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                reduce_motion,
            );
        }
    }

    if e.behavior == "boss_laser" && e.ai.sub_state == EnemySubState::LaserWingWindup {
        let aim = if e.ai.charge_dir.length_squared() > 1e-6 {
            e.ai.charge_dir.normalized()
        } else {
            Vec2::new(1.0, 0.0)
        };
        let reach = state.room_radius * 1.8;
        for offset in [-24.0_f32, 0.0, 24.0] {
            let end = e.pos + aim.rotated_deg(offset) * reach;
            let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [sx, sy],
                [ex, ey],
                12.0,
                telegraph_color([255, 125, 230], state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                reduce_motion,
            );
        }
    }

    if e.behavior == "boss_swarmqueen" {
        let is_spawn_warning = matches!(
            e.ai.sub_state,
            EnemySubState::QueenBroodTelegraph | EnemySubState::QueenSwarmTelegraph
        );
        if is_spawn_warning {
            // Mark the committed arrival positions, not an approximate band.
            let color = if e.ai.sub_state == EnemySubState::QueenBroodTelegraph {
                [255, 120, 230]
            } else {
                [160, 240, 255]
            };
            for pos in
                e.ai.summon_targets
                    .iter()
                    .take(e.ai.summon_target_count as usize)
            {
                let (mx, my) = to_iso_cam(*pos, cam_world, view_w, view_h, shake);
                let radius = if e.ai.sub_state == EnemySubState::QueenBroodTelegraph {
                    25.0
                } else {
                    18.0
                };
                let mut ring = [[0.0_f32; 2]; 20];
                let ring_count = ring.len() as f32;
                for (i, point) in ring.iter_mut().enumerate() {
                    let angle = i as f32 * (TAU / ring_count);
                    *point = [
                        mx + angle.cos() * radius * ISO_SCALE_X,
                        my + angle.sin() * radius * ISO_SCALE_Y,
                    ];
                }
                add_batch.polyline_closed(
                    &ring,
                    2.1,
                    linear_rgba_f(color, 0.5 + windup * 0.45, 1.8),
                );
                add_batch.circle(mx, my, 3.0 + windup * 2.0, linear_rgba_f(color, 0.68, 1.6));
            }
        } else if e.ai.sub_state == EnemySubState::QueenEggArtilleryWindup {
            for pos in
                e.ai.summon_targets
                    .iter()
                    .take(e.ai.summon_target_count as usize)
            {
                let (mx, my) = to_iso_cam(*pos, cam_world, view_w, view_h, shake);
                draw_ground_warning(
                    alpha_batch,
                    [mx, my],
                    28.0 * SQRT_2 * ISO_SCALE_X,
                    windup,
                    [255, 100, 190],
                    e.ai.sub_timer,
                    et,
                    reduce_motion,
                );
            }
        } else if e.ai.sub_state == EnemySubState::QueenRallyWindup {
            let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
            let rally_r = (65.0 + windup * 165.0) * SQRT_2 * ISO_SCALE_X;
            add_batch.ring(
                sx,
                sy,
                rally_r,
                rally_r * iso_aspect,
                3.2,
                linear_rgba_f([255, 82, 165], 0.45 + (1.0 - windup) * 0.45, 1.95),
            );
        } else if e.ai.sub_state == EnemySubState::QueenSwoopWindup {
            let (tx, ty) = to_iso_cam(e.ai.dash_target, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [sx, sy],
                [tx, ty],
                e.radius,
                telegraph_color([235, 92, 245], state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                reduce_motion,
            );
        } else if e.ai.sub_state == EnemySubState::QueenVolleyTelegraph {
            // The fan has a locked aim direction. Its outer rails match the shot spread,
            // leaving a clear view of the area the player can dodge outside.
            let aim = if e.ai.charge_dir.length_squared() > 1e-6 {
                e.ai.charge_dir.normalized()
            } else {
                Vec2::new(1.0, 0.0)
            };
            let reach = state.room_radius * 1.8;
            for offset in [-28.0_f32, 0.0, 28.0] {
                let end = e.pos + aim.rotated_deg(offset) * reach;
                let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
                draw_aim_lane(
                    alpha_batch,
                    [sx, sy],
                    [ex, ey],
                    12.0,
                    telegraph_color([255, 105, 220], state.runtime.colorblind_palette),
                    windup,
                    e.ai.sub_timer,
                    et,
                    reduce_motion,
                );
            }
        }
    }

    if e.behavior == "boss_trapmaster" && e.ai.sub_state == EnemySubState::TrapmasterTelegraph {
        // Lock-on marks sit on the exact sculpted spike-trap positions the Warden committed to.
        let count = e.ai.summon_target_count as usize;
        let radius = if e.ai.phase < 2 { 82.0 } else { 92.0 };
        let base_ang = e.ai.sniper_aim.y.atan2(e.ai.sniper_aim.x);
        let alpha = 0.42 + windup * 0.52;
        for i in 0..count {
            let marker = trapmaster_sculpted_spike_position(
                e.ai.move_target,
                base_ang,
                e.ai.volley_mode,
                i,
                count,
                radius,
                state.room_radius,
                &state.map_type,
            );
            let (mx, my) = to_iso_cam(marker, cam_world, view_w, view_h, shake);
            let mut points = [[0.0_f32; 2]; 12];
            for (j, point) in points.iter_mut().enumerate() {
                let a = j as f32 * (TAU / 12.0);
                let (x, y) = to_iso_cam(
                    marker + Vec2::new(a.cos(), a.sin()) * TRAPMASTER_SPIKE_RADIUS,
                    cam_world,
                    view_w,
                    view_h,
                    shake,
                );
                *point = [x, y];
            }
            add_batch.polyline_closed(&points, 2.2, linear_rgba_f([255, 155, 85], alpha, 1.9));
            add_batch.circle(mx, my, 2.5, linear_rgba_f([255, 240, 205], alpha, 1.8));
        }

        // All personas fire a Forge Fan in P1..P3
        {
            let aim = safe_dir(e.ai.charge_dir, Vec2::new(1.0, 0.0));
            let half_spread = match e.ai.phase {
                0 => 28.0,
                1 => 38.0,
                _ => 44.0,
            };
            for offset in [-half_spread, 0.0, half_spread] {
                let end = e.pos + aim.rotated_deg(offset) * (state.room_radius * 1.6);
                let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
                let center = offset == 0.0;
                add_batch.line(
                    sx,
                    sy,
                    ex,
                    ey,
                    if center { 2.8 } else { 1.7 },
                    linear_rgba(
                        if center {
                            [255, 220, 170]
                        } else {
                            [255, 145, 95]
                        },
                        if center {
                            (90.0 + windup * 145.0) as u8
                        } else {
                            82
                        },
                        if center { 1.8 } else { 1.3 },
                    ),
                );
            }
            if e.ai.phase >= 2
                && matches!(
                    e.ai.persona,
                    crate::sim::enemy::BossPersona::Aggressive
                        | crate::sim::enemy::BossPersona::Trickster
                )
            {
                let side_aim = aim.perp();
                for offset in [-19.0_f32, 0.0, 19.0] {
                    let end = e.pos + side_aim.rotated_deg(offset) * (state.room_radius * 1.45);
                    let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
                    let center = offset == 0.0;
                    add_batch.line(
                        sx,
                        sy,
                        ex,
                        ey,
                        if center { 2.5 } else { 1.6 },
                        linear_rgba(
                            if center {
                                [255, 220, 170]
                            } else {
                                [255, 145, 95]
                            },
                            if center {
                                (85.0 + windup * 135.0) as u8
                            } else {
                                78
                            },
                            if center { 1.75 } else { 1.3 },
                        ),
                    );
                }
            }
        }
    } else if e.behavior == "boss_trapmaster"
        && matches!(
            e.ai.sub_state,
            EnemySubState::TrapmasterSlagWindup | EnemySubState::TrapmasterSummonTelegraph
        )
    {
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let is_slag = e.ai.sub_state == EnemySubState::TrapmasterSlagWindup;
        let col = if is_slag {
            [255, 118, 48]
        } else {
            [118, 232, 255]
        };
        let rr = (if is_slag { 68.0 } else { 26.0 }) * SQRT_2 * ISO_SCALE_X;
        for pos in
            e.ai.summon_targets
                .iter()
                .take(e.ai.summon_target_count as usize)
        {
            let (mx, my) = to_iso_cam(*pos, cam_world, view_w, view_h, shake);
            add_batch.ring(
                mx,
                my,
                rr,
                rr * iso_aspect,
                2.4,
                linear_rgba_f(col, 0.45 + windup * 0.45, 1.85),
            );
            add_batch.circle(mx, my, 3.0 + windup * 2.0, linear_rgba_f(col, 0.78, 1.8));
        }
    }

    if e.behavior == "boss_abyss_gaze" && e.ai.sub_state == EnemySubState::AbyssTelegraph {
        // Show the locked fan rails before the salvo. Every line matches the released fan.
        let aim = if e.ai.charge_dir.length_squared() > 1e-6 {
            e.ai.charge_dir.normalized()
        } else {
            Vec2::new(1.0, 0.0)
        };
        let half_spread = abyss_fan_half_angle(e);
        let reach = state.room_radius * 1.8;
        for offset in [-half_spread, 0.0, half_spread] {
            let end = e.pos + aim.rotated_deg(offset) * reach;
            let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
            let center = offset == 0.0;
            add_batch.line(
                sx,
                sy,
                ex,
                ey,
                if center { 3.2 } else { 2.0 },
                linear_rgba(
                    if center {
                        [205, 235, 255]
                    } else {
                        [145, 110, 255]
                    },
                    if center {
                        (95.0 + windup * 145.0) as u8
                    } else {
                        88
                    },
                    if center { 1.9 } else { 1.35 },
                ),
            );
        }
        if e.ai.phase >= 1 {
            let start_angle = e.ai.sniper_aim.y.atan2(e.ai.sniper_aim.x);
            let ring_reach = state.room_radius * 1.18;
            for i in 0..8 {
                let angle = start_angle + i as f32 * (TAU / 8.0);
                let end = to_iso_cam(
                    e.pos + Vec2::new(angle.cos(), angle.sin()) * ring_reach,
                    cam_world,
                    view_w,
                    view_h,
                    shake,
                );
                add_batch.line(
                    sx,
                    sy,
                    end.0,
                    end.1,
                    1.1 + windup * 0.75,
                    linear_rgba_f([165, 195, 255], 0.10 + windup * 0.24, 1.45),
                );
            }
            let rx = r * (1.85 + 0.25 * windup);
            let ry = rx * aspect;
            add_batch.ring(
                sx,
                sy - 4.0,
                rx,
                ry,
                1.8 + windup * 1.1,
                linear_rgba_f([165, 200, 255], 0.28 + windup * 0.42, 1.6),
            );
        }
    } else if e.behavior == "boss_abyss_gaze" && e.ai.sub_state == EnemySubState::AbyssCageWindup {
        let (cx, cy) = to_iso_cam(e.ai.move_target, cam_world, view_w, view_h, shake);
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let rx = e.ai.laser_tick.max(120.0) * SQRT_2 * ISO_SCALE_X;
        let ry = rx * iso_aspect;
        add_batch.ring(
            cx,
            cy,
            rx * (1.18 - 0.18 * windup),
            ry * (1.18 - 0.18 * windup),
            2.6 + windup * 1.6,
            linear_rgba_f([145, 112, 255], 0.42 + windup * 0.48, 1.9),
        );
    } else if e.behavior == "boss_abyss_gaze" && e.ai.sub_state == EnemySubState::AbyssScissorWindup
    {
        let aim = safe_dir(e.ai.charge_dir, Vec2::new(1.0, 0.0));
        let reach = state.room_radius * 1.9;
        for deg in [-42.0_f32, 42.0] {
            let dir = aim.rotated_deg(deg);
            let (ex, ey) = to_iso_cam(e.pos + dir * reach, cam_world, view_w, view_h, shake);
            add_batch.line(
                sx,
                sy,
                ex,
                ey,
                3.6 + windup * 2.2,
                linear_rgba_f([165, 118, 255], 0.45 + windup * 0.45, 1.95),
            );
            add_batch.line(
                sx,
                sy,
                ex,
                ey,
                1.6,
                linear_rgba_f([175, 250, 255], 0.65 + windup * 0.3, 2.2),
            );
        }
    }

    if e.behavior == "boss_womb_core" && e.ai.sub_state == EnemySubState::WombPulseTelegraph {
        let aim = safe_dir(e.ai.charge_dir, Vec2::new(1.0, 0.0));
        let half_spread = match e.ai.phase {
            0 => 34.0,
            1 => 41.0,
            _ => 43.0,
        };
        let reach = state.room_radius * 1.75;
        for offset in [-half_spread, 0.0, half_spread] {
            let end = e.pos + aim.rotated_deg(offset) * reach;
            let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
            let center = offset == 0.0;
            add_batch.line(
                sx,
                sy,
                ex,
                ey,
                if center { 3.1 } else { 1.9 },
                linear_rgba(
                    if center {
                        [255, 215, 245]
                    } else {
                        [215, 110, 255]
                    },
                    if center {
                        (95.0 + windup * 140.0) as u8
                    } else {
                        88
                    },
                    if center { 1.9 } else { 1.35 },
                ),
            );
        }
        if e.ai.phase >= 2 {
            let side_aim = aim.perp();
            for offset in [-17.0_f32, 0.0, 17.0] {
                let end = e.pos + side_aim.rotated_deg(offset) * (state.room_radius * 1.5);
                let (ex, ey) = to_iso_cam(end, cam_world, view_w, view_h, shake);
                let center = offset == 0.0;
                add_batch.line(
                    sx,
                    sy,
                    ex,
                    ey,
                    if center { 2.6 } else { 1.7 },
                    linear_rgba(
                        if center {
                            [255, 215, 245]
                        } else {
                            [215, 110, 255]
                        },
                        if center {
                            (88.0 + windup * 130.0) as u8
                        } else {
                            80
                        },
                        if center { 1.75 } else { 1.3 },
                    ),
                );
            }
        }
        if e.ai.phase >= 1 {
            let ring_count: usize = if e.ai.phase == 1 { 7 } else { 6 };
            let start_angle = e.ai.sniper_aim.y.atan2(e.ai.sniper_aim.x);
            let ring_reach = state.room_radius * 1.18;
            for i in 0..ring_count {
                let angle = start_angle + i as f32 * (TAU / ring_count as f32);
                let end = to_iso_cam(
                    e.pos + Vec2::new(angle.cos(), angle.sin()) * ring_reach,
                    cam_world,
                    view_w,
                    view_h,
                    shake,
                );
                add_batch.line(
                    sx,
                    sy,
                    end.0,
                    end.1,
                    1.1 + windup * 0.75,
                    linear_rgba_f([235, 130, 255], 0.10 + windup * 0.25, 1.45),
                );
            }
        }
    } else if e.behavior == "boss_womb_core" && e.ai.sub_state == EnemySubState::NexusPhalanxWindup
    {
        let aim_ang = e.ai.charge_dir.y.atan2(e.ai.charge_dir.x);
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let arc_r = (e.radius + 54.0) * SQRT_2 * ISO_SCALE_X;
        add_batch.arc_aspect(
            sx,
            sy + 14.0,
            arc_r,
            3.4,
            aim_ang - 1.3 + FRAC_PI_4,
            2.6,
            iso_aspect,
            linear_rgba_f([255, 92, 148], 0.45 + windup * 0.5, 2.1),
        );
    } else if e.behavior == "boss_womb_core" && e.ai.sub_state == EnemySubState::NexusStakesWindup {
        let aim = safe_dir(e.ai.charge_dir, Vec2::new(1.0, 0.0));
        let lat = aim.perp();
        let count = (3 + e.ai.phase).min(5) as usize;
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let sr = 60.0 * SQRT_2 * ISO_SCALE_X;
        for i in 0..count {
            let centered = i as f32 - (count - 1) as f32 * 0.5;
            let pt = e.ai.move_target + lat * (centered * 68.0);
            let (px, py) = to_iso_cam(pt, cam_world, view_w, view_h, shake);
            add_batch.ring(
                px,
                py,
                sr,
                sr * iso_aspect,
                2.0,
                linear_rgba_f([255, 110, 140], 0.35 + windup * 0.45, 1.85),
            );
            add_batch.line(
                sx,
                sy,
                px,
                py,
                1.4,
                linear_rgba_f([255, 185, 210], 0.25 + windup * 0.35, 1.5),
            );
        }
    }

    if e.behavior == "boss_thunder" && e.ai.sub_state == EnemySubState::ThunderTeleportOut {
        let prog = (1.0 - e.ai.sub_timer / 0.4).clamp(0.0, 1.0);
        let rx = r * (2.1 - 1.65 * prog) * k_spawn;
        let ry = rx * aspect;
        add_batch.ring(
            sx,
            sy - 4.0,
            rx,
            ry,
            2.8 + (1.0 - prog) * 1.4,
            linear_rgba_f([110, 235, 255], 0.45 + 0.45 * prog, 1.9),
        );
    }

    if e.behavior == "boss_thunder" && e.ai.sub_state == EnemySubState::ThunderTeleportIn {
        let prog = (1.0 - e.ai.sub_timer / 0.25).clamp(0.0, 1.0);
        let rx = r * (0.55 + 1.65 * prog) * k_spawn;
        let ry = rx * aspect;
        add_batch.ring(
            sx,
            sy - 4.0,
            rx,
            ry,
            3.6 * (1.0 - prog * 0.6),
            linear_rgba_f([150, 245, 255], (1.0 - prog) * 0.85 + 0.15, 2.1),
        );
        add_batch.glow(
            sx,
            cy,
            r * (1.4 + 0.9 * prog),
            1.8,
            linear_rgba_f([130, 235, 255], (1.0 - prog) * 0.55, 1.8),
        );
    }

    if e.behavior == "boss_eclipse_archon"
        && matches!(
            e.ai.sub_state,
            EnemySubState::EclipseCharge | EnemySubState::EclipseBurst
        )
    {
        let reach = state.room_radius * 1.85;
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let r_scr = reach * SQRT_2 * ISO_SCALE_X;
        let volley = if e.ai.sub_state == EnemySubState::EclipseBurst {
            e.ai.burst_left.min(e.ai.phase.max(0) + 1)
        } else {
            0
        };
        let safe_angle = eclipse_safe_angle(e, volley);
        let half_w = ECLIPSE_GAP_HALF_WIDTH;
        let wedge_alpha = if e.ai.sub_state == EnemySubState::EclipseCharge {
            0.055 + windup * 0.055
        } else {
            0.09
        };
        alpha_batch.sector(
            sx,
            sy,
            r_scr,
            safe_angle - half_w + FRAC_PI_4,
            half_w * 2.0,
            iso_aspect,
            linear_rgba_f([60, 255, 204], wedge_alpha, 1.1),
        );
        for sign in [-1.0_f32, 1.0] {
            let edge_ang = safe_angle + sign * half_w;
            let dir = Vec2::new(edge_ang.cos(), edge_ang.sin());
            let (sx0, sy0) = to_iso_cam(e.pos + dir * 24.0, cam_world, view_w, view_h, shake);
            let (ex, ey) = to_iso_cam(e.pos + dir * reach, cam_world, view_w, view_h, shake);
            add_batch.line(
                sx0,
                sy0,
                ex,
                ey,
                6.5,
                linear_rgba_f([75, 255, 224], 0.24 + windup * 0.14, 1.65),
            );
            add_batch.line(
                sx0,
                sy0,
                ex,
                ey,
                2.0,
                linear_rgba_f([198, 255, 244], 0.72 + windup * 0.2, 1.85),
            );
        }
        if e.ai.sub_state == EnemySubState::EclipseCharge && e.ai.phase >= 1 {
            for preview_volley in 1..=e.ai.phase.min(2) {
                let next_angle = eclipse_safe_angle(e, preview_volley);
                let fade = if preview_volley == 1 { 0.45 } else { 0.28 };
                for sign in [-1.0_f32, 1.0] {
                    let edge_ang = next_angle + sign * half_w;
                    let dir = Vec2::new(edge_ang.cos(), edge_ang.sin());
                    let (sx0, sy0) =
                        to_iso_cam(e.pos + dir * 26.0, cam_world, view_w, view_h, shake);
                    let (ex, ey) = to_iso_cam(
                        e.pos + dir * (reach * 0.7),
                        cam_world,
                        view_w,
                        view_h,
                        shake,
                    );
                    add_batch.line(
                        sx0,
                        sy0,
                        ex,
                        ey,
                        1.5,
                        linear_rgba_f([135, 230, 255], (0.22 + windup * 0.25) * fade, 1.4),
                    );
                }
                let center_dir = Vec2::new(next_angle.cos(), next_angle.sin());
                let (cx0, cy0) =
                    to_iso_cam(e.pos + center_dir * 26.0, cam_world, view_w, view_h, shake);
                let (cx1, cy1) = to_iso_cam(
                    e.pos + center_dir * (reach * 0.5),
                    cam_world,
                    view_w,
                    view_h,
                    shake,
                );
                add_batch.line(
                    cx0,
                    cy0,
                    cx1,
                    cy1,
                    1.6,
                    linear_rgba_f([165, 255, 235], (0.28 + windup * 0.3) * fade, 1.5),
                );
            }
        }
    } else if e.behavior == "boss_eclipse_archon"
        && e.ai.sub_state == EnemySubState::EclipseLanceWindup
    {
        let base_ang = e.ai.charge_dir.y.atan2(e.ai.charge_dir.x);
        let reach = 260.0;
        for i in 0..8 {
            let ang = base_ang + (i as f32) * (TAU / 8.0);
            let dir = Vec2::new(ang.cos(), ang.sin());
            let (ex, ey) = to_iso_cam(e.pos + dir * reach, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [sx, sy],
                [ex, ey],
                14.0,
                telegraph_color([195, 128, 255], state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                reduce_motion,
            );
        }
    } else if e.behavior == "boss_eclipse_archon"
        && e.ai.sub_state == EnemySubState::EclipseTotalityWindup
    {
        let iso_aspect = ISO_SCALE_Y / ISO_SCALE_X;
        let rx = (180.0 - windup * 95.0) * SQRT_2 * ISO_SCALE_X;
        add_batch.ring(
            sx,
            sy,
            rx,
            rx * iso_aspect,
            3.5,
            linear_rgba_f([125, 245, 225], 0.45 + windup * 0.5, 2.0),
        );
    }

    if e.behavior == "boss_thunder" && e.ai.sub_state == EnemySubState::ThunderCageWindup {
        for lane in thunder_cage_lanes(e, state.room_radius).filter(|lane| !lane.crosscut) {
            let (x0, y0) = to_iso_cam(lane.start, cam_world, view_w, view_h, shake);
            let (x1, y1) = to_iso_cam(lane.end, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [x0, y0],
                [x1, y1],
                14.0,
                telegraph_color([255, 235, 110], state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                reduce_motion,
            );
        }
        let (count, spread, speed, ttl) = thunder_cage_fan(e, state.room_radius, state.wave);
        let start = to_iso_cam(e.pos, cam_world, view_w, view_h, shake);
        for shot in 0..count {
            let angle = spread * (shot as f32 / (count - 1) as f32 - 0.5);
            let end = to_iso_cam(
                e.pos + e.ai.charge_dir.rotated_deg(angle) * (speed * ttl),
                cam_world,
                view_w,
                view_h,
                shake,
            );
            add_batch.line(
                start.0,
                start.1,
                end.0,
                end.1,
                1.25 + windup,
                linear_rgba_f([155, 232, 255], 0.18 + windup * 0.32, 1.55),
            );
        }
    }

    if e.behavior == "boss_thunder" && e.ai.sub_state == EnemySubState::ThunderWindup {
        for (a, b) in thunder_tripwire_segments(e) {
            let (x0, y0) = to_iso_cam(a, cam_world, view_w, view_h, shake);
            let (x1, y1) = to_iso_cam(b, cam_world, view_w, view_h, shake);
            draw_aim_lane(
                alpha_batch,
                [x0, y0],
                [x1, y1],
                14.0,
                telegraph_color([255, 235, 110], state.runtime.colorblind_palette),
                windup,
                e.ai.sub_timer,
                et,
                reduce_motion,
            );
            // Glowing Tesla anchor pylons at both endpoints of each tripwire.
            for (px, py) in [(x0, y0), (x1, y1)] {
                add_batch.ring(
                    px,
                    py,
                    11.0,
                    11.0 * aspect,
                    2.0,
                    linear_rgba_f([115, 238, 255], 0.55 + windup * 0.35, 1.9),
                );
                add_batch.line(
                    px,
                    py,
                    px,
                    py + 16.0,
                    2.4,
                    linear_rgba_f([255, 238, 138], 0.78, 2.0),
                );
                add_batch.circle(
                    px,
                    py + 16.0,
                    3.2,
                    linear_rgba_f([210, 250, 255], 0.92, 2.2),
                );
            }
        }
        let count = e.ai.laser_tick.round().max(3.0) as usize;
        let start_angle = e.ai.charge_dir.y.atan2(e.ai.charge_dir.x);
        let start = to_iso_cam(e.pos, cam_world, view_w, view_h, shake);
        let speed = 212.0 + state.wave as f32 * 2.0;
        let rings = [
            (count, start_angle, 0.90, [255, 224, 126]),
            (
                (count / 2).max(4),
                start_angle + PI / count as f32,
                0.74,
                [255, 154, 105],
            ),
        ];
        for (count, offset, speed_factor, color) in
            rings.into_iter().take(if e.ai.phase >= 2 { 2 } else { 1 })
        {
            for shot in 0..count {
                let angle = offset + shot as f32 * (TAU / count as f32);
                let end = to_iso_cam(
                    e.pos + Vec2::new(angle.cos(), angle.sin()) * (speed * speed_factor * 2.8),
                    cam_world,
                    view_w,
                    view_h,
                    shake,
                );
                add_batch.line(
                    start.0,
                    start.1,
                    end.0,
                    end.1,
                    1.15 + windup * 0.9,
                    linear_rgba_f(color, 0.09 + windup * 0.25, 1.45),
                );
            }
        }
    }

    // Stunned bosses flicker between their colour and gold.
    let model_col = if pose.broken && !reduce_motion && (state.time * 9.0).sin() > 0.35 {
        mix_rgb(render_col, [255, 214, 100], 0.5)
    } else {
        render_col
    };
    let (alpha_start, add_start) = (alpha_batch.instances.len(), add_batch.instances.len());
    let modeled = crate::render::models3d::draw_boss_model_posed(
        e,
        alpha_batch,
        add_batch,
        [sx, cy],
        model_facing,
        boss_model_scale(&e.behavior, r),
        et,
        windup,
        model_col,
        reduce_motion,
        state.runtime.colorblind_palette,
    );
    if pose.tilt != 0.0 {
        let none = [0.0, 0.0];
        pose_instances(alpha_batch, alpha_start, [sx, cy], [1.0, 1.0], pose.tilt, none);
        pose_instances(add_batch, add_start, [sx, cy], [1.0, 1.0], pose.tilt, none);
    }
    if pose.broken {
        draw_stun_shards(sx, cy, r, state.time, reduce_motion, add_batch);
    }
    if modeled {
        return;
    }

    // 2. Boss-Specific Multi-Part Architecture fallback for any unmodeled boss.
    match e.behavior.as_str() {
        "boss_thunder" => {
            // Storm Sovereign: Cruciform citadel + 4 orbiting Tesla pylons + live crackling arcs
            let cruciform = [
                [sx, cy + r * 1.25],
                [sx + r * 0.48, cy + r * 0.45],
                [sx + r * 1.25, cy],
                [sx + r * 0.48, cy - r * 0.45],
                [sx, cy - r * 1.25],
                [sx - r * 0.48, cy - r * 0.45],
                [sx - r * 1.25, cy],
                [sx - r * 0.48, cy + r * 0.45],
            ];
            draw_hull(alpha_batch, &cruciform, hull_fill, hull_rim, 2.2);
            alpha_batch.circle(sx, cy, r * 0.48, dark_plate);
            let storm_core = mix_rgb([200, 240, 255], [255, 232, 142], windup * 0.8);
            add_batch.circle(
                sx,
                cy,
                r * (0.28 + windup * 0.1),
                linear_rgba(storm_core, 245, 2.3 + windup * 0.8),
            );

            let mut pylons = [[0.0_f32; 2]; 4];
            let p_rot = et * if raged { 2.2 } else { 1.15 };
            for i in 0..4 {
                let a = p_rot + i as f32 * FRAC_PI_2;
                let px = sx + a.cos() * (r * 1.48);
                let py = cy + a.sin() * (r * 1.12);
                pylons[i] = [px, py];
                let d_poly = reg_poly(px, py, r * 0.28, 4, a, 1.0);
                draw_hull(
                    alpha_batch,
                    &d_poly,
                    linear_rgba([30, 50, 85], 245, 1.0),
                    hull_rim,
                    1.5,
                );
                let pylon_core = mix_rgb([215, 248, 255], [255, 230, 145], windup * 0.78);
                add_batch.circle(
                    px,
                    py,
                    r * (0.14 + windup * 0.045),
                    linear_rgba(pylon_core, 250, 2.2 + windup * 0.6),
                );
            }
            let flick = (et * 18.0) as u32;
            for i in 0..4 {
                let a = pylons[i];
                let b = pylons[(i + 1) % 4];
                let mid = [
                    (a[0] + b[0]) * 0.5 + (hash_u32(flick ^ (i as u32 * 97)) - 0.5) * 14.0,
                    (a[1] + b[1]) * 0.5 + (hash_u32(flick ^ (i as u32 * 193)) - 0.5) * 14.0,
                ];
                add_batch.line(
                    a[0],
                    a[1],
                    mid[0],
                    mid[1],
                    2.4 + windup,
                    linear_rgba([150, 225, 255], 210, 2.0 + windup * 0.6),
                );
                add_batch.line(
                    mid[0],
                    mid[1],
                    b[0],
                    b[1],
                    2.4 + windup,
                    linear_rgba([235, 250, 255], 235, 2.2 + windup * 0.6),
                );
            }
        }
        "boss_laser" => {
            // Prisma Overlord: 3 orbiting collimator blades squeezing inward on charge + central lens
            let hex = reg_poly(sx, cy, r * 0.92, 6, et * 0.4, 0.92);
            draw_hull(alpha_batch, &hex, hull_fill, hull_rim, 2.2);
            let squeeze = 1.38 - 0.34 * windup;
            let spin = et
                * if e.ai.sub_state == EnemySubState::LaserAttack {
                    2.6
                } else {
                    0.9
                };
            for i in 0..3 {
                let a = spin + i as f32 * (TAU / 3.0);
                let cx_b = sx + a.cos() * (r * squeeze);
                let cy_b = cy + a.sin() * (r * squeeze * 0.82);
                let perp = [-a.sin(), a.cos()];
                let petal = [
                    [cx_b + a.cos() * r * 0.45, cy_b + a.sin() * r * 0.45],
                    [cx_b + perp[0] * r * 0.34, cy_b + perp[1] * r * 0.34],
                    [cx_b - perp[0] * r * 0.34, cy_b - perp[1] * r * 0.34],
                ];
                draw_hull(
                    alpha_batch,
                    &petal,
                    linear_rgba([210, 85, 240], 240, 1.3),
                    hull_rim,
                    1.6,
                );
            }
            alpha_batch.circle(sx, cy, r * 0.46, dark_plate);
            add_batch.circle(
                sx,
                cy,
                r * (0.26 + 0.14 * windup),
                linear_rgba([255, 165, 255], 245, 2.2),
            );
            add_batch.circle(sx, cy, r * 0.12, linear_rgba([255, 255, 255], 255, 2.5));
        }
        "boss_trapmaster" => {
            // Forge Warden: Notched rotating cogwheel armor + twin hydraulic launcher claws
            let oct = reg_poly(sx, cy, r * 1.12, 8, et * 0.55, 0.88);
            draw_hull(alpha_batch, &oct, hull_fill, hull_rim, 2.4);
            let gear_r = r * 1.32;
            for i in 0..8 {
                let a = et * 0.55 + i as f32 * (PI / 4.0);
                let gx = sx + a.cos() * gear_r;
                let gy = cy + a.sin() * gear_r * 0.88;
                alpha_batch.circle(gx, gy, r * 0.18, linear_rgba([255, 185, 85], 235, 1.25));
            }
            for s in [-1.0_f32, 1.0] {
                let jaw_open = 0.12 * windup;
                let jaw = [
                    pt_local(sx, cy, f, rt, r * 0.45, s * r * 0.65),
                    pt_local(sx, cy, f, rt, r * (1.35 + jaw_open), s * r * 0.42),
                    pt_local(
                        sx,
                        cy,
                        f,
                        rt,
                        r * (1.15 + jaw_open),
                        s * r * (0.95 + windup * 0.08),
                    ),
                    pt_local(sx, cy, f, rt, r * 0.15, s * r * 1.05),
                ];
                draw_hull(
                    alpha_batch,
                    &jaw,
                    linear_rgba([55, 42, 32], 245, 1.0),
                    linear_rgba([255, 195, 95], 235, 1.5),
                    1.6,
                );
            }
            alpha_batch.circle(sx, cy, r * 0.45, dark_plate);
            add_batch.circle(
                sx,
                cy,
                r * (0.25 + 0.13 * windup),
                linear_rgba([255, 195, 70], 245, 2.1 + windup * 0.8),
            );
        }
        "boss_brute" => {
            // Gorgon Juggernaut: Huge directional battering-ram hull + twin massive curved tusks
            draw_thruster(
                add_batch,
                sx,
                cy,
                f,
                rt,
                r * 0.92,
                -r * 0.52,
                r * 1.15,
                5.2,
                [255, 130, 65],
                et,
            );
            draw_thruster(
                add_batch,
                sx,
                cy,
                f,
                rt,
                r * 0.92,
                r * 0.52,
                r * 1.15,
                5.2,
                [255, 130, 65],
                et,
            );
            let chassis = [
                pt_local(sx, cy, f, rt, r * 1.18, r * 0.42),
                pt_local(sx, cy, f, rt, r * 1.18, -r * 0.42),
                pt_local(sx, cy, f, rt, -r * 0.65, -r * 1.15),
                pt_local(sx, cy, f, rt, -r * 0.98, 0.0),
                pt_local(sx, cy, f, rt, -r * 0.65, r * 1.15),
            ];
            draw_hull(alpha_batch, &chassis, hull_fill, hull_rim, 2.4);
            for s in [-1.0_f32, 1.0] {
                let t0 = pt_local(sx, cy, f, rt, r * 0.72, s * r * 0.55);
                let t1 = pt_local(sx, cy, f, rt, r * 1.65, s * r * 0.78);
                let t2 = pt_local(sx, cy, f, rt, r * 0.42, s * r * 0.96);
                alpha_batch.triangle(t0, t1, t2, linear_rgba([255, 245, 230], 245, 1.25));
                alpha_batch.line(
                    t0[0],
                    t0[1],
                    t1[0],
                    t1[1],
                    2.2,
                    linear_rgba([255, 255, 255], 235, 1.4),
                );
            }
            let visor = pt_local(sx, cy, f, rt, r * 0.35, 0.0);
            add_batch.circle(
                visor[0],
                visor[1],
                r * (0.28 + 0.14 * windup),
                linear_rgba([255, 145, 85], 245, 2.1),
            );
        }
        "boss_abyss_gaze" => {
            // Ocular Abyss: 6 undulating eldritch tentacles + player-tracking pupil
            for ti in 0..6 {
                let base_a = et * 0.45 + ti as f32 * (TAU / 6.0);
                let mut prev = [sx + base_a.cos() * r * 0.72, cy + base_a.sin() * r * 0.62];
                for seg in 1..=3 {
                    let frac = seg as f32 / 3.0;
                    let sw = (et * 3.8 + ti as f32 * 1.1 + seg as f32 * 0.8).sin() * 0.28 * frac;
                    let a = base_a + sw;
                    let rad = r * (0.72 + frac * (0.95 - windup * 0.24));
                    let cur = [sx + a.cos() * rad, cy + a.sin() * rad * 0.85];
                    alpha_batch.line(
                        prev[0],
                        prev[1],
                        cur[0],
                        cur[1],
                        (5.8 - frac * 3.2).max(2.0),
                        linear_rgba([55, 32, 115], 235, 1.1),
                    );
                    add_batch.line(
                        prev[0],
                        prev[1],
                        cur[0],
                        cur[1],
                        (2.2 - frac).max(1.0),
                        linear_rgba([135, 115, 255], 175, 1.6),
                    );
                    prev = cur;
                }
            }
            let dome = reg_poly(sx, cy, r * 0.98, 12, 0.0, 0.96);
            draw_hull(alpha_batch, &dome, hull_fill, hull_rim, 2.2);
            alpha_batch.circle(sx, cy, r * 0.64, linear_rgba([10, 14, 30], 250, 1.0));
            let px = sx + af[0] * (r * 0.24);
            let py = cy + af[1] * (r * 0.24);
            add_batch.circle(
                px,
                py,
                r * (0.28 + 0.13 * windup),
                linear_rgba([165, 220, 255], 245, 2.2 + windup * 0.7),
            );
            add_batch.line(
                px - af[1] * 2.0,
                py + af[0] * 2.0 - 6.0,
                px + af[1] * 2.0,
                py - af[0] * 2.0 + 6.0,
                2.6,
                linear_rgba([255, 255, 255], 250, 2.4),
            );
        }
        "boss_womb_core" => {
            // Origin Nexus: 3 nested counter-rotating gyroscopes + beating cosmic heart
            let hex = reg_poly(sx, cy, r * 0.78, 6, et * 0.5, 0.94);
            draw_hull(alpha_batch, &hex, hull_fill, hull_rim, 2.0);
            for gi in 0..3 {
                let speed = if gi % 2 == 0 { 1.4 } else { -1.8 } + gi as f32 * 0.4;
                let g_pts = reg_poly(
                    sx,
                    cy,
                    r * (1.06 + gi as f32 * 0.20),
                    16,
                    et * speed,
                    if gi == 1 { 0.56 } else { 0.84 },
                );
                let gcol = if raged {
                    [255, 120, 155]
                } else {
                    [255, 175, 215]
                };
                add_batch.polyline_closed(
                    &g_pts,
                    2.2,
                    linear_rgba_f(gcol, 0.78 - gi as f32 * 0.14, 1.8),
                );
            }
            let beat = 1.0 + 0.18 * (et * 5.2).sin().abs();
            add_batch.circle(
                sx,
                cy,
                r * 0.36 * beat,
                linear_rgba([255, 135, 185], 240, 2.0),
            );
            add_batch.circle(
                sx,
                cy,
                r * 0.18 * beat,
                linear_rgba([255, 240, 250], 255, 2.4),
            );
        }
        "boss_eclipse_archon" => {
            // Eclipse Archon: a black sun held inside a rotating, eight-point stellar crown.
            let spin = et * if raged { 1.35 } else { 0.62 };
            for ring in 0..3 {
                let radius = r * (1.08 + ring as f32 * 0.24);
                let tilt = if ring == 1 { -spin * 0.72 } else { spin };
                let orbit = reg_poly(
                    sx,
                    cy,
                    radius,
                    18,
                    tilt,
                    if ring == 1 { 0.55 } else { 0.82 },
                );
                let color = if ring == 1 {
                    [157, 135, 255]
                } else {
                    [105, 235, 220]
                };
                add_batch.polyline_closed(
                    &orbit,
                    2.0,
                    linear_rgba_f(color, if ring == 2 { 0.38 } else { 0.7 }, 1.65),
                );
            }

            for i in 0..8 {
                let a = spin + i as f32 * (TAU / 8.0);
                let inner = [sx + a.cos() * r * 0.72, cy + a.sin() * r * 0.58];
                let length = if i % 2 == 0 { 1.42 } else { 1.14 };
                let tip = [sx + a.cos() * r * length, cy + a.sin() * r * length * 0.78];
                alpha_batch.line(inner[0], inner[1], tip[0], tip[1], 5.0, dark_plate);
                alpha_batch.line(inner[0], inner[1], tip[0], tip[1], 2.4, hull_rim);
                add_batch.circle(tip[0], tip[1], r * 0.075, linear_rgba(rage_col, 225, 1.7));
            }

            let hull = reg_poly(sx, cy, r * 0.82, 8, spin * -0.28, 0.9);
            draw_hull(alpha_batch, &hull, hull_fill, hull_rim, 2.4);
            alpha_batch.circle(sx, cy, r * 0.58, linear_rgba([5, 13, 24], 255, 1.0));
            add_batch.circle(
                sx,
                cy,
                r * (0.39 + windup * 0.12),
                linear_rgba(rage_col, 235, 1.9),
            );
            add_batch.circle(sx, cy, r * 0.21, linear_rgba([225, 255, 249], 248, 2.3));

            for i in 0..4 {
                let a = -spin * 1.4 + i as f32 * FRAC_PI_2;
                let px = sx + a.cos() * r * 1.53;
                let py = cy + a.sin() * r * 1.03;
                let satellite = reg_poly(px, py, r * 0.19, 4, a + PI * 0.25, 0.9);
                draw_hull(
                    alpha_batch,
                    &satellite,
                    linear_rgba([13, 28, 44], 246, 1.0),
                    linear_rgba([170, 255, 237], 230, 1.35),
                    1.5,
                );
                add_batch.circle(px, py, r * 0.07, linear_rgba([190, 255, 242], 240, 1.8));
            }
        }
        _ => {
            let hull = reg_poly(sx, cy, r, 6, et * 0.5, 0.9);
            draw_hull(alpha_batch, &hull, hull_fill, hull_rim, 2.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
/// Whether an enemy is winding up an attack that can reach the player. A drawing heuristic only.
fn winding_up_at_player(e: &Enemy, state: &SimState) -> bool {
    if enemy_windup_strength(e) <= 0.0 {
        return false;
    }
    if let Some(lane) = e.ai.telegraph_beam_id.and_then(|id| state.lasers.iter().find(|l| l.id == id)) {
        let along = lane.end - lane.start;
        let rel = state.player.pos - lane.start;
        let t = ((rel.x * along.x + rel.y * along.y) / along.length_squared().max(1e-3)).clamp(0.0, 1.0);
        return (rel - along * t).length() <= lane.thickness + 60.0;
    }
    let reach = match e.behavior.as_str() {
        "sniper" | "ranged" | "tether" => 1400.0,
        "spitter" | "charger" | "bomber" => 650.0,
        _ => 320.0,
    };
    (e.pos - state.player.pos).length_squared() <= reach * reach
}

/// Seconds left under which a rare pickup's arrow counts down.
const RARE_EXPIRY_WARN: f32 = 5.0;
/// With this many enemies left or fewer, each one is pointed out.
const FEW_ENEMIES: usize = 3;

fn draw_offscreen_indicators(
    state: &SimState,
    fade: &mut HashMap<u64, f32>,
    dt: f32,
    interp: f32,
    cam_world: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    motion_t: f32,
    ui_alpha: &mut SdfBatch,
    ui_text: &mut TextBatch,
    ui_scale: f32,
) {
    let density = ui_density();
    let world_scale = ui_world_scale(view_w, view_h);
    let pad = 26.0 * ui_scale.clamp(0.60 * density, 1.4 * density);
    let min_x = pad;
    let max_x = (view_w - pad).max(pad + 1.0);
    let min_y = pad;
    let max_y = (view_h - pad).max(pad + 1.0);
    let cx = view_w * 0.5;
    let cy = view_h * 0.5;

    let project = |pos| {
        let (x, y) = to_iso_cam(pos, cam_world, view_w, view_h, shake);
        (cx + (x - cx) * world_scale, cy + (y - cy) * world_scale)
    };

    let draw_chevron =
        |ui_alpha: &mut SdfBatch, sx: f32, sy: f32, size: f32, col: [u8; 3], bright: bool, alpha: f32| {
            let dx = sx - cx;
            let dy = sy - cy;
            let dist_len = dx.hypot(dy).max(1.0);
            let dir = [dx / dist_len, dy / dist_len];
            let perp = [-dir[1], dir[0]];
            let tx = if dir[0].abs() > 1e-4 {
                if dir[0] > 0.0 {
                    (max_x - cx) / dir[0]
                } else {
                    (min_x - cx) / dir[0]
                }
            } else {
                1e9
            };
            let ty = if dir[1].abs() > 1e-4 {
                if dir[1] > 0.0 {
                    (max_y - cy) / dir[1]
                } else {
                    (min_y - cy) / dir[1]
                }
            } else {
                1e9
            };
            let t_edge = tx.min(ty);
            let ex = (cx + dir[0] * t_edge).clamp(min_x, max_x);
            let mut ey = (cy + dir[1] * t_edge).clamp(min_y, max_y);
            // Desktop HUD panels sit in three corners; an arrow under one would be hidden.
            if !cfg!(target_os = "android") {
                let s = crate::ui::theme::ui_scale(view_w as u32, view_h as u32);
                if (ex < 275.0 * s || ex > view_w - 240.0 * s) && ey < 140.0 * s {
                    ey = 140.0 * s;
                }
                if ex > view_w - 225.0 * s && ey > view_h - 90.0 * s {
                    ey = view_h - 90.0 * s;
                }
            }

            let tip = [ex + dir[0] * size * 0.7, ey + dir[1] * size * 0.7];
            let b1 = [
                ex - dir[0] * size * 0.6 + perp[0] * size * 0.65,
                ey - dir[1] * size * 0.6 + perp[1] * size * 0.65,
            ];
            let b2 = [
                ex - dir[0] * size * 0.6 - perp[0] * size * 0.65,
                ey - dir[1] * size * 0.6 - perp[1] * size * 0.65,
            ];
            ui_alpha.triangle(tip, b1, b2, linear_rgba([8, 12, 22], (235.0 * alpha) as u8, 1.0));
            let in_tip = [ex + dir[0] * size * 0.5, ey + dir[1] * size * 0.5];
            let in_b1 = [
                ex - dir[0] * size * 0.45 + perp[0] * size * 0.46,
                ey - dir[1] * size * 0.45 + perp[1] * size * 0.46,
            ];
            let in_b2 = [
                ex - dir[0] * size * 0.45 - perp[0] * size * 0.46,
                ey - dir[1] * size * 0.45 - perp[1] * size * 0.46,
            ];
            ui_alpha.triangle(
                in_tip,
                in_b1,
                in_b2,
                linear_rgba(col, (if bright { 255.0 } else { 185.0 } * alpha) as u8, 1.25),
            );
            (ex, ey, dir)
        };

    // Offscreen enemies (always show bosses + up to 8 closest offscreen threats)
    let mut normals: Vec<(f32, f32, f32, [u8; 3], bool, f32)> = Vec::new();
    let alive = state.enemies.iter().filter(|e| !e.is_dead && e.hp > 0).count();
    let few = state.wave_active && alive <= FEW_ENEMIES && state.pending_splits.is_empty();
    let calm = state.runtime.reduce_motion;
    fade.retain(|id, _| state.enemies.iter().any(|e| e.id == *id && !e.is_dead && e.hp > 0));
    for e in &state.enemies {
        if e.is_dead || e.hp <= 0 {
            continue;
        }
        let p = lerp_v2(e.prev_pos, e.pos, interp);
        let (sx, sy) = project(p);
        let outside = !(sx >= 0.0 && sx <= view_w && sy >= 0.0 && sy <= view_h);
        let col = enemy_color(&e.behavior, state.runtime.colorblind_palette);
        // A new arrow starts part-way in; then it eases toward shown or hidden.
        let shown = fade.entry(e.id).or_insert(if outside { 0.35 } else { 0.0 });
        *shown = if calm {
            f32::from(u8::from(outside))
        } else {
            (*shown + if outside { dt * 4.0 } else { -dt * 4.0 }).clamp(0.0, 1.0)
        };
        let shown = *shown;
        if !outside {
            if few && !e.is_boss() {
                // The last few are pointed out on screen too.
                let bob = if calm { 0.0 } else { 3.0 * (motion_t * 5.0).sin() };
                let top = sy + (e.radius * 1.6 + 26.0) * world_scale + bob;
                let k = 9.0 * ui_scale;
                ui_alpha.triangle([sx, top - 3.0], [sx - k * 1.35, top + k * 1.3], [sx + k * 1.35, top + k * 1.3], linear_rgba([8, 12, 22], 230, 1.0));
                ui_alpha.triangle([sx, top], [sx - k, top + k], [sx + k, top + k], linear_rgba(col, 250, 1.25));
            }
            if shown <= 0.01 {
                continue;
            }
        }
        if !outside && e.is_boss() {
            continue;
        }
        if e.is_boss() {
            let pulse = 1.0 + 0.14 * (motion_t * 6.0).sin();
            let (ex, ey, dir) = draw_chevron(ui_alpha, sx, sy, 14.0 * ui_scale * pulse, col, true, 1.0);
            let mut off_add = SdfBatch::default();
            crate::render::icons::draw_icon(
                crate::render::icons::IconId::OffscreenBoss,
                ex - dir[0] * 17.0 * ui_scale,
                ey - dir[1] * 17.0 * ui_scale,
                9.5 * ui_scale,
                [255, 110, 168],
                0.96,
                motion_t,
                state.runtime.reduce_motion,
                ui_alpha,
                &mut off_add,
            );
        } else if outside && e.behavior == "sniper" && e.ai.sub_state == EnemySubState::SniperWindup {
            let pulse = if state.runtime.reduce_motion {
                1.0
            } else {
                1.0 + 0.16 * (motion_t * 10.0).sin()
            };
            let (ex, ey, dir) = draw_chevron(
                ui_alpha,
                sx,
                sy,
                12.0 * ui_scale * pulse,
                [255, 112, 165],
                true,
                1.0,
            );
            let mut off_add = SdfBatch::default();
            crate::render::icons::draw_icon(
                crate::render::icons::IconId::OffscreenSniper,
                ex - dir[0] * 15.0 * ui_scale,
                ey - dir[1] * 15.0 * ui_scale,
                8.5 * ui_scale,
                [255, 112, 165],
                0.96,
                motion_t,
                state.runtime.reduce_motion,
                ui_alpha,
                &mut off_add,
            );
        } else {
            let d2 = (sx - cx).powi(2) + (sy - cy).powi(2);
            normals.push((d2, sx, sy, col, winding_up_at_player(e, state), shown));
        }
    }
    normals.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    // Attackers that can reach the player are never dropped for being farther than eight others.
    normals.sort_by_key(|n| !n.4);
    for (_, sx, sy, col, danger, shown) in normals.into_iter().take(8) {
        let pulse = if calm || !(danger || few) { 1.0 } else { 1.0 + 0.14 * (motion_t * 9.0).sin() };
        let size = if few { 15.0 } else if danger { 13.0 } else { 11.0 } * ui_scale * pulse;
        let tone = if danger { mix_rgb(col, [255, 255, 255], 0.35) } else { col };
        let (ex, ey, _) = draw_chevron(ui_alpha, sx, sy, size, tone, danger || few, shown);
        if danger || few {
            let ring = size * 1.25;
            ui_alpha.ring(ex, ey, ring, ring, 1.8 * ui_scale, linear_rgba(tone, (230.0 * shown) as u8, 1.2));
        }
    }

    // Offscreen rare pickups
    for pu in &state.powerups {
        if !is_rare_powerup(&pu.kind) {
            continue;
        }
        let (sx, sy) = project(pu.pos);
        if sx >= 0.0 && sx <= view_w && sy >= 0.0 && sy <= view_h {
            continue;
        }
        let col = powerup_color(&pu.kind);
        let expiring = pu.ttl < RARE_EXPIRY_WARN;
        let dim = if expiring && !calm && (pu.ttl * 3.0).fract() < 0.35 { 0.4 } else { 1.0 };
        let (ex, ey, dir) = draw_chevron(ui_alpha, sx, sy, 11.5 * ui_scale, col, true, dim);
        if expiring {
            ui_text.draw(
                format!("{}s", pu.ttl.max(0.0).ceil() as i32),
                crate::render::text::FontId::Bold,
                (15.0 * ui_scale).max(12.0),
                ex - dir[0] * 34.0 * ui_scale,
                ey - dir[1] * 34.0 * ui_scale,
                crate::render::text::AlignX::Center,
                crate::render::text::AlignY::Center,
                col,
                255,
                true,
            );
        }
        let mut rare_add = SdfBatch::default();
        if matches!(pu.kind.as_str(), "nova" | "aegis" | "datacore" | "apex") {
            draw_powerup_emblem(
                &pu.kind,
                ex - dir[0] * 16.0 * ui_scale,
                ey - dir[1] * 16.0 * ui_scale,
                8.0 * ui_scale,
                col,
                0.96,
                motion_t,
                ui_alpha,
                &mut rare_add,
            );
            continue;
        }
        crate::render::icons::draw_icon(
            crate::render::icons::IconId::from_powerup(&pu.kind),
            ex - dir[0] * 16.0 * ui_scale,
            ey - dir[1] * 16.0 * ui_scale,
            9.5 * ui_scale,
            col,
            0.96,
            motion_t,
            state.runtime.reduce_motion,
            ui_alpha,
            &mut rare_add,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_powerup(
    pu: &crate::sim::powerup::PowerUp,
    player_pos: Vec2,
    cam_world: Vec2,
    enable_edges: bool,
    enable_glow: bool,
    motion_t: f32,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    ui_text: &mut TextBatch,
    ui_scale: f32,
) {
    // Weapon pods wear the colour of the shots they give.
    let col = match pu.weapon_key.as_deref() {
        Some("spread") => [255, 200, 100],
        Some("rapid") => [255, 238, 120],
        Some("heavy") => [255, 104, 92],
        Some("plasma") => [170, 120, 255],
        Some("railgun") => [120, 245, 255],
        Some("flak") => [255, 150, 60],
        Some("mortar") => [255, 118, 58],
        _ => powerup_color(&pu.kind),
    };
    // Hard blink through the last two seconds; a steady dim state when motion is reduced.
    let expiring = pu.ttl < 2.0;
    let calm = motion_t == 0.0;
    if expiring && !calm && (pu.ttl * 7.0).fract() < 0.4 {
        return;
    }
    let strength = if expiring && calm { 0.55 } else { 1.0 };
    draw_powerup_pickup(
        pu.pos,
        &pu.kind,
        pu.weapon_key.as_deref(),
        strength,
        col,
        player_pos,
        cam_world,
        view_w,
        view_h,
        shake,
        motion_t,
        enable_edges,
        enable_glow,
        alpha_batch,
        add_batch,
        ui_text,
        ui_scale,
    );
}

/// Seed that stays fixed for one shot: its damage, speed and (unless it homes) its heading.
fn shot_seed(p: &Projectile) -> f32 {
    let heading = if p.homing_left > 0.0 {
        0
    } else {
        (p.vel.y.atan2(p.vel.x) * 40.0).round() as i32
    };
    hash_u32((p.damage as u32) ^ ((p.vel.length().round() as u32) << 10) ^ ((heading as u32) << 20))
}

/// Screen point `len` px behind `head` when travelling along `dir`.
fn behind([x, y]: [f32; 2], dir: [f32; 2], len: f32) -> [f32; 2] {
    [x - dir[0] * len, y - dir[1] * len]
}

/// Enemy shot: white-hot core, tinted shell and the dark rim no player shot has.
#[allow(clippy::too_many_arguments)]
fn draw_enemy_orb(
    batch: &mut SdfBatch,
    head: [f32; 2],
    dir: [f32; 2],
    r: f32,
    tail: f32,
    color: [u8; 3],
    time: f32,
    seed: f32,
) {
    // A solid backing keeps the rim dark even where bloom piles up around it.
    batch.circle(head[0], head[1], r * 1.34, linear_rgba([16, 3, 12], 215, 1.0));
    batch.comet(
        head,
        behind(head, dir, tail),
        r,
        CometStyle::Hostile,
        time,
        seed,
        linear_rgba_f(color, 1.0, 1.0),
    );
}

/// Long faceted crystal with a dark outline and an energy wake; the boss spear.
#[allow(clippy::too_many_arguments)]
fn draw_crystal_spear(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    tail: [f32; 2],
    tip: [f32; 2],
    half: f32,
    color: [u8; 3],
    time: f32,
    seed: f32,
) {
    let (dx, dy) = (tip[0] - tail[0], tip[1] - tail[1]);
    let len = dx.hypot(dy).max(1.0);
    let d = [dx / len, dy / len];
    let at = |back: f32, lat: f32| [tip[0] - d[0] * back - d[1] * lat, tip[1] - d[1] * back + d[0] * lat];
    let shoulder = len * 0.34;
    alpha_batch.comet(
        at(len * 0.45, 0.0),
        at(len * 1.7, 0.0),
        half * 1.1,
        CometStyle::Spark,
        time,
        seed,
        linear_rgba_f(color, 0.9, 1.1),
    );
    add_batch.glow(at(shoulder, 0.0)[0], at(shoulder, 0.0)[1], half * 3.2, 1.8, linear_rgba_f(color, 0.34, 1.0));
    alpha_batch.polygon(
        &[at(-4.0, 0.0), at(shoulder, half + 2.2), at(len + 4.0, 0.0), at(shoulder, -half - 2.2)],
        linear_rgba([20, 4, 14], 240, 1.0),
    );
    let lit = mix_rgb(color, [255, 225, 235], 0.45);
    let shade = mix_rgb(color, [70, 8, 46], 0.45);
    alpha_batch.triangle(tip, at(shoulder, half), at(shoulder, 0.0), linear_rgba_f(lit, 1.0, 1.15));
    alpha_batch.triangle(tip, at(shoulder, 0.0), at(shoulder, -half), linear_rgba_f(color, 1.0, 1.1));
    alpha_batch.triangle(at(shoulder, half), at(len, 0.0), at(shoulder, 0.0), linear_rgba_f(color, 1.0, 1.05));
    alpha_batch.triangle(at(shoulder, 0.0), at(len, 0.0), at(shoulder, -half), linear_rgba_f(shade, 1.0, 1.0));
    add_batch.comet(
        at(1.0, 0.0),
        at(len * 0.8, 0.0),
        half * 0.45,
        CometStyle::Spark,
        time,
        seed,
        linear_rgba_f(lit, 0.9, 1.2),
    );
}

/// Spinning blade ring with a live energy rim, lying flat over the floor.
#[allow(clippy::too_many_arguments)]
fn draw_blade_disc(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    center: [f32; 2],
    dir: [f32; 2],
    color: [u8; 3],
    time: f32,
    seed: f32,
) {
    const R: f32 = 17.0;
    let aspect = 0.62;
    let [x, y] = center;
    let spin = time * 13.0 + seed * TAU;
    let at = |a: f32, r: f32| [x + a.cos() * r, y + a.sin() * r * aspect];
    alpha_batch.comet(
        center,
        behind(center, dir, 44.0),
        8.0,
        CometStyle::Spark,
        time,
        seed,
        linear_rgba_f(color, 0.6, 1.0),
    );
    alpha_batch.ellipse(x, y, R * 0.9, R * 0.9 * aspect, 0.0, linear_rgba([16, 6, 28], 235, 1.0));
    let steel = mix_rgb(color, [26, 10, 48], 0.45);
    for i in 0..5 {
        let a = spin + i as f32 * (TAU / 5.0);
        // Hooked blade: the tip trails the root so the spin direction reads.
        let (root, tip, heel) = (at(a - 0.14, R * 0.62), at(a + 0.14, R + 6.0), at(a + 0.82, R * 0.70));
        alpha_batch.triangle(at(a - 0.36, R * 0.50), at(a + 0.12, R + 9.5), at(a + 1.04, R * 0.68), linear_rgba([18, 4, 30], 250, 1.0));
        alpha_batch.triangle(root, tip, heel, linear_rgba_f(steel, 1.0, 1.0));
        add_batch.line(root[0], root[1], tip[0], tip[1], 1.5, linear_rgba_f(mix_rgb(color, [255, 245, 255], 0.5), 0.95, 1.1));
    }
    add_batch.blast_ring(center, R * 0.72, 0.0, 0.07, seed, linear_rgba_f(color, 0.85, 1.0));
    draw_enemy_orb(alpha_batch, center, dir, 4.6, 5.0, color, time, seed);
}

/// Dark rock with glowing seams over a burning wake.
#[allow(clippy::too_many_arguments)]
fn draw_boulder(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    [x, y]: [f32; 2],
    dir: [f32; 2],
    time: f32,
    seed: f32,
) {
    // Burning wake behind the rock; its dark outline is the hostile rim.
    alpha_batch.comet([x, y], behind([x, y], dir, 52.0), 9.0, CometStyle::Friendly, time, seed, linear_rgba([255, 100, 30], 255, 1.1));
    let spin = time * 4.5 + seed * TAU;
    let vertex = |i: usize, scale: f32| {
        let a = spin + i as f32 * (TAU / 9.0);
        let r = (7.6 + 5.0 * hash_u32(i as u32 * 97 + 5)) * scale;
        [x + a.cos() * r, y + a.sin() * r * 0.92]
    };
    for (scale, col) in [(1.34, [18, 6, 8]), (1.12, [255, 118, 34]), (0.94, [44, 27, 27])] {
        let outline: [[f32; 2]; 9] = std::array::from_fn(|i| vertex(i, scale));
        alpha_batch.polygon(&outline, linear_rgba(col, 255, 1.0));
    }
    // Facets catch the light from above; they turn with the rock.
    for i in [0, 3, 6] {
        let face = [vertex(i, 0.90), vertex(i + 1, 0.90), [x - 1.5, y + 2.0]];
        let top = face[0][1] + face[1][1] > 2.0 * y;
        alpha_batch.polygon(&face, linear_rgba(if top { [98, 66, 54] } else { [66, 41, 37] }, 255, 1.0));
    }
    // One crooked molten crack splits it.
    let crack = [vertex(1, 0.95), vertex(3, 0.30), vertex(8, 0.22), vertex(6, 0.95)];
    for pair in crack.windows(2) {
        add_batch.line(pair[0][0], pair[0][1], pair[1][0], pair[1][1], 2.0, linear_rgba([255, 150, 50], 240, 1.2));
    }
    add_batch.glow(x, y, 9.0, 1.8, linear_rgba([255, 140, 50], 120, 1.0));
}

/// Translucent sac with a curled embryo, pulsing as it flies.
#[allow(clippy::too_many_arguments)]
fn draw_egg_pod(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    [x, y]: [f32; 2],
    dir: [f32; 2],
    time: f32,
    seed: f32,
) {
    let beat = (time * 9.0 + seed * TAU).sin();
    draw_enemy_orb(alpha_batch, [x, y], dir, 10.5 + beat * 0.5, 30.0, [225, 70, 205], time, seed);
    alpha_batch.ellipse(x, y, 7.4 - beat * 0.5, 9.0 + beat * 0.6, 0.0, linear_rgba([120, 24, 122], 235, 1.0));
    // Curled embryo: a head and a tail wrapping under it, rocking with the pulse.
    let curl = beat * 0.25 + time * 2.0 + seed * TAU;
    for (i, size) in [3.3_f32, 2.7, 2.1, 1.6, 1.1].into_iter().enumerate() {
        let a = curl + i as f32 * 0.85;
        alpha_batch.circle(x + a.cos() * 3.2, y + a.sin() * 3.8, size, linear_rgba([38, 4, 48], 235, 1.0));
    }
    add_batch.glow(x + curl.cos() * 3.2, y + curl.sin() * 3.8, 3.4, 1.8, linear_rgba([175, 255, 100], 230, 1.1));
    add_batch.line(x - 6.0, y - 3.0, x - 3.0, y - 6.0, 1.1, linear_rgba([175, 255, 100], 170, 1.0));
    add_batch.line(x + 5.5, y + 1.0, x + 4.0, y + 6.0, 1.1, linear_rgba([175, 255, 100], 170, 1.0));
    alpha_batch.ellipse(x - 3.0, y + 4.8, 2.2, 1.3, 0.7, linear_rgba([255, 205, 250], 220, 1.1));
}

/// Iron shell with a hot seam and a sputtering fuse.
#[allow(clippy::too_many_arguments)]
fn draw_bomb_shell(
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
    [x, y]: [f32; 2],
    dir: [f32; 2],
    urgency: f32,
    color: [u8; 3],
    time: f32,
    seed: f32,
) {
    let beat = 0.5 + 0.5 * (time * (10.0 + 22.0 * urgency)).sin();
    add_batch.glow(x, y, 20.0 + 6.0 * urgency, 1.8, linear_rgba_f(color, 0.20 + 0.18 * beat * urgency, 1.0));
    draw_enemy_orb(alpha_batch, [x, y], dir, 9.6, 30.0, color, time, seed);
    alpha_batch.circle(x, y, 7.8, linear_rgba([38, 26, 32], 255, 1.0));
    add_batch.glow(x + 0.5, y - 2.5, 7.0, 1.8, linear_rgba_f(color, 0.45 + 0.5 * beat, 1.1));
    alpha_batch.ellipse(x + 2.0, y + 6.6, 3.6, 2.2, -0.45, linear_rgba([104, 82, 78], 255, 1.0));
    alpha_batch.ellipse(x - 2.6, y + 3.6, 2.6, 1.6, 0.6, linear_rgba([170, 140, 150], 200, 1.0));
    let tip = [x + 8.0, y + 12.0];
    alpha_batch.line(x + 2.0, y + 6.0, x + 4.0, y + 10.5, 2.0, linear_rgba([190, 150, 96], 255, 1.0));
    alpha_batch.line(x + 4.0, y + 10.5, tip[0], tip[1], 2.0, linear_rgba([190, 150, 96], 255, 1.0));
    alpha_batch.flame([tip[0], tip[1] - 3.0], 5.0, 15.0, 1.0, time, seed, linear_rgba([255, 140, 40], 255, 1.0));
    if time > 0.0 {
        add_batch.star_flash(tip, 9.0 + 3.0 * beat, 0.25, time * 7.0, 0.1, linear_rgba([255, 200, 90], 235, 1.2));
    }
}

/// Armour-piercing shell: dark jacket, hot nose, long exhaust.
#[allow(clippy::too_many_arguments)]
fn draw_tank_shell(
    alpha_batch: &mut SdfBatch,
    head: [f32; 2],
    dir: [f32; 2],
    color: [u8; 3],
    time: f32,
    seed: f32,
) {
    alpha_batch.comet(
        behind(head, dir, 8.0),
        behind(head, dir, 50.0),
        8.0,
        CometStyle::Spark,
        time,
        seed,
        linear_rgba_f(color, 1.0, 1.15),
    );
    let back = behind(head, dir, 13.0);
    alpha_batch.line(back[0], back[1], head[0], head[1], 13.0, linear_rgba([20, 8, 8], 245, 1.0));
    alpha_batch.line(back[0], back[1], head[0], head[1], 8.0, linear_rgba([110, 74, 62], 255, 1.0));
    let band = behind(head, dir, 9.0);
    let side = [-dir[1] * 4.0, dir[0] * 4.0];
    alpha_batch.line(band[0] - side[0], band[1] - side[1], band[0] + side[0], band[1] + side[1], 2.6, linear_rgba_f(color, 1.0, 1.15));
    draw_enemy_orb(alpha_batch, head, dir, 5.6, 8.0, color, time, seed);
}

#[allow(clippy::too_many_arguments)]
fn draw_projectile(
    p: &Projectile,
    interp: f32,
    motion_t: f32,
    signatures_on: bool,
    glow_on: bool,
    shot_pal: Option<&Palette>,
    player_pos: Vec2,
    cam_world: Vec2,
    view_w: f32,
    view_h: f32,
    shake: Vec2,
    alpha_batch: &mut SdfBatch,
    add_batch: &mut SdfBatch,
) {
    let prev = p.prev_pos.unwrap_or(p.pos);
    let pos = lerp_v2(prev, p.pos, interp);
    let (sx, sy) = to_iso_cam(pos, cam_world, view_w, view_h, shake);
    let head = [sx, sy];
    let seed = shot_seed(p);
    let sd = if p.vel.length_squared() > 1e-6 {
        screen_dir(p.vel.normalized())
    } else {
        [1.0, 0.0]
    };
    // Direction of a lobbed shell on screen: ground motion plus the climb or fall of its arc.
    let arc_dir = |lift_rate: f32| {
        let v = p.vel;
        let (x, y) = ((v.x - v.y) * ISO_SCALE_X, (v.x + v.y) * ISO_SCALE_Y + lift_rate);
        let len = x.hypot(y).max(1e-3);
        [x / len, y / len]
    };

    // Flak lobbed parabolic cluster grenade
    if p.cluster_on_death && p.owner == "player" {
        let total = 0.55_f32;
        let u = (1.0 - (p.ttl / total).clamp(0.0, 1.0)).clamp(0.0, 1.0);
        let lift = 4.0 * u * (1.0 - u) * FLAK_LIFT_PX;
        alpha_batch.ellipse(sx, sy - 6.0, 8.0, 3.0, 0.0, linear_rgba([0, 0, 0], 110, 1.0));
        if p.ttl < 0.22 {
            let near = 1.0 - p.ttl / 0.22;
            add_batch.blast_ring(head, (22.0 * near).max(4.0), 0.0, 0.08, seed, linear_rgba([255, 175, 70], 190, 1.1));
        }
        let col = if p.is_crit {
            [255, 225, 95]
        } else {
            [255, 155, 55]
        };
        let at = [sx, sy + lift];
        let dir = arc_dir(4.0 * (1.0 - 2.0 * u) * FLAK_LIFT_PX / total);
        alpha_batch.comet(at, behind(at, dir, 30.0), 8.0, CometStyle::Friendly, motion_t, seed, linear_rgba(col, 255, 1.1));
        // A tumbling square slug, unlike any enemy orb.
        let shell = reg_poly(at[0], at[1], 5.0, 4, motion_t * 9.0, 1.0);
        alpha_batch.polygon(&shell, linear_rgba([120, 58, 24], 255, 1.0));
        alpha_batch.circle(at[0], at[1], 2.2, linear_rgba([255, 232, 170], 255, 1.3));
        return;
    }

    // Enemy projectiles & signature shapes (`spitter`, `ranged`, `bomber`, `boss`)
    if p.owner == "enemy" {
        match p.projectile_type.as_str() {
            "egg_pod" | "slag_boulder" => {
                let is_egg = p.projectile_type == "egg_pod";
                let flight_duration = p.flight_duration.max(0.001);
                let u = (1.0 - p.ttl.max(0.0) / flight_duration).clamp(0.0, 1.0);
                let lift = 4.0 * u * (1.0 - u) * 58.0;
                let landing = pos + p.vel * p.ttl.max(0.0);
                let (lx, ly) = to_iso_cam(landing, cam_world, view_w, view_h, shake);
                let col = if is_egg {
                    [245, 110, 225]
                } else {
                    [255, 128, 52]
                };
                draw_ground_warning(
                    alpha_batch,
                    [lx, ly],
                    (if is_egg { 26.0 } else { 52.0 }) * SQRT_2 * ISO_SCALE_X,
                    u,
                    col,
                    p.ttl,
                    motion_t,
                    motion_t == 0.0,
                );
                alpha_batch.ellipse(sx, sy - 6.0, 8.5, 3.8, 0.0, linear_rgba([0, 0, 0], 115, 1.0));
                let at = [sx, sy + lift];
                let dir = arc_dir(4.0 * (1.0 - 2.0 * u) * 58.0 / flight_duration);
                if is_egg {
                    draw_egg_pod(alpha_batch, add_batch, at, dir, motion_t, seed);
                } else {
                    draw_boulder(alpha_batch, add_batch, at, dir, motion_t, seed);
                }
                return;
            }
            "boomerang_lance" => {
                let col = if p.boomerang_stage == 2 {
                    [115, 248, 225]
                } else if p.boomerang_stage == 1 {
                    [255, 225, 118]
                } else {
                    [198, 128, 255]
                };
                draw_blade_disc(alpha_batch, add_batch, [sx, sy + 6.0], sd, col, motion_t, seed);
                return;
            }
            "spear" => {
                let dir = if p.vel.length_squared() > 1e-4 {
                    p.vel.normalized()
                } else {
                    Vec2::new(1.0, 0.0)
                };
                let (tx, ty) = to_iso_cam(pos - dir * 30.0, cam_world, view_w, view_h, shake);
                let (hx, hy) = to_iso_cam(pos + dir * 16.0, cam_world, view_w, view_h, shake);
                draw_crystal_spear(
                    alpha_batch,
                    add_batch,
                    [tx, ty + 6.0],
                    [hx, hy + 6.0],
                    6.0,
                    [255, 72, 130],
                    motion_t,
                    seed,
                );
                return;
            }
            _ => {}
        }
        let source = if signatures_on { p.source.as_str() } else { "" };
        let boss = source == "boss" || source.starts_with("boss_");
        let (color, r) = match source {
            "spitter" => (SIG_SPITTER_COLOR, SIG_SPITTER_RADIUS.clamp(4.5, 6.0)),
            "ranged" => (SIG_RANGED_COLOR, 5.2),
            "bomber" => (SIG_BOMBER_COLOR, 7.5),
            "reflector" => ([255, 205, 70], 5.6),
            "tank" => ([255, 138, 40], 6.8),
            "engineer" => ([60, 225, 190], 5.4),
            _ if boss => (SIG_BOSS_COLOR, 7.4),
            _ => (ENEMY_HEAD, 6.0),
        };
        if p.projectile_type == "bomb" {
            // Lobbed bomb: warn where it will burst and lift the shell along its arc.
            let flight = p.flight_duration.max(0.001);
            let u = (1.0 - p.ttl.max(0.0) / flight).clamp(0.0, 1.0);
            let burst = pos + p.vel * p.ttl.max(0.0);
            let (bx, by) = to_iso_cam(burst, cam_world, view_w, view_h, shake);
            let blast = crate::sim::config::BOMB_BLAST_RADIUS * SQRT_2 * ISO_SCALE_X;
            draw_ground_warning(alpha_batch, [bx, by], blast, u, TELEGRAPH_RED, p.ttl, motion_t, motion_t == 0.0);
            add_batch.ring(bx, by, blast, blast * (ISO_SCALE_Y / ISO_SCALE_X), 1.2, linear_rgba_f(TELEGRAPH_RED, 0.3, 1.0));
            alpha_batch.ellipse(sx, sy - 6.0, 8.0, 3.5, 0.0, linear_rgba([0, 0, 0], 115, 1.0));
            let at = [sx, sy + 4.0 * u * (1.0 - u) * 48.0];
            let dir = arc_dir(4.0 * (1.0 - 2.0 * u) * 48.0 / flight);
            let shell_col = if source == "bomber" || source.is_empty() { SIG_BOMBER_COLOR } else { color };
            draw_bomb_shell(alpha_batch, add_batch, at, dir, u, shell_col, motion_t, seed);
            return;
        }
        if p.projectile_type == crate::sim::conductor::NOTE {
            // A slow golden note, bobbing as it follows: head, stem and flag, in a soft halo.
            let gold = [255, 208, 96];
            let bob = if motion_t > 0.0 { (motion_t * 6.0 + seed * TAU).sin() * 2.5 } else { 0.0 };
            let at = [head[0], head[1] + bob];
            let top = [at[0] + 5.0, at[1] + 20.0];
            add_batch.bubble(at, 14.0, 0.7, 0.0, 0.0, motion_t, linear_rgba(gold, 210, 1.2));
            draw_enemy_orb(alpha_batch, at, sd, 6.6, 18.0, gold, motion_t, seed);
            add_batch.energy_beam([at[0] + 5.0, at[1]], top, 1.8, 1.0, motion_t, seed, linear_rgba([255, 240, 190], 235, 1.3));
            add_batch.energy_beam(top, [top[0] + 8.0, top[1] - 8.0], 1.6, 0.9, motion_t, seed, linear_rgba([255, 240, 190], 220, 1.2));
            return;
        }
        match source {
            "spitter" => {
                // An acid drop shedding smaller drops.
                draw_enemy_orb(alpha_batch, head, sd, r + 1.2, r * 4.0, color, motion_t, seed);
                let wob = (motion_t * 13.0 + seed * TAU).sin() * 3.0;
                for (back, lat, size) in [(19.0, wob, 3.9), (31.0, -wob, 3.0)] {
                    let at = behind(head, sd, back);
                    let at = [at[0] - sd[1] * lat, at[1] + sd[0] * lat];
                    draw_enemy_orb(alpha_batch, at, sd, size, size * 2.5, color, motion_t, seed);
                }
            }
            "tank" => draw_tank_shell(alpha_batch, head, sd, color, motion_t, seed),
            "engineer" => {
                add_batch.lightning(behind(head, sd, 34.0), head, 1.3, 0.0, motion_t, seed, linear_rgba(color, 255, 1.2));
                draw_enemy_orb(alpha_batch, head, sd, r + 1.0, r * 2.5, color, motion_t, seed);
            }
            _ => {
                let plasma = p.projectile_type == "plasma";
                let tail = if plasma { r * 5.2 } else { r * 3.8 };
                if glow_on && (plasma || boss) {
                    add_batch.glow(sx, sy, r * 2.8, 1.8, linear_rgba_f(color, 0.26, 1.0));
                }
                draw_enemy_orb(alpha_batch, head, sd, r + if plasma { 1.4 } else { 0.8 }, tail, color, motion_t, seed);
                if boss && motion_t > 0.0 {
                    add_batch.star_flash(head, r * 2.6, 0.3, motion_t * 6.0, 0.0, linear_rgba(SIG_BOSS_CORE, 170, 1.0));
                }
            }
        }
        return;
    }

    // Echo homing bolt: a bolt chased by its own ghost.
    if p.is_echo {
        let col = linear_rgba(ECHO_COLOR, 255, 1.1);
        alpha_batch.comet(head, behind(head, sd, 24.0), 4.4, CometStyle::Friendly, motion_t, seed, col);
        let ghost = behind(head, sd, 15.0);
        alpha_batch.comet(ghost, behind(ghost, sd, 18.0), 3.4, CometStyle::Friendly, motion_t, seed + 0.3, linear_rgba(ECHO_COLOR, 120, 1.0));
        return;
    }

    // Ground-targeted mortar: keep the landing cue on the floor while the
    // shell follows a compact ballistic arc above its moving ground shadow.
    if p.owner == "player" && p.projectile_type == "mortar" {
        let flight_duration = p.flight_duration.max(0.001);
        let flight_progress = (1.0 - p.ttl.max(0.0) / flight_duration).clamp(0.0, 1.0);
        let height = crate::sim::config::PLAYER_MORTAR_ARC_HEIGHT_PX;
        let arc = |u: f32| (u * PI).sin().max(0.0) * height;
        let landing = pos + p.vel * p.ttl.max(0.0);
        let (lx, ly) = to_iso_cam(landing, cam_world, view_w, view_h, shake);
        draw_ground_warning(
            alpha_batch,
            [lx, ly],
            crate::sim::config::PLAYER_MORTAR_BLAST_RADIUS * SQRT_2 * ISO_SCALE_X,
            flight_progress,
            [176, 138, 82],
            p.ttl,
            motion_t,
            motion_t == 0.0,
        );
        // Where the shell was a fraction of its flight ago.
        let past = |du: f32| {
            let u = (flight_progress - du).max(0.0);
            let at = pos - p.vel * ((flight_progress - u) * flight_duration);
            let (x, y) = to_iso_cam(at, cam_world, view_w, view_h, shake);
            [x, y + arc(u)]
        };
        let shell = [sx, sy + arc(flight_progress)];
        alpha_batch.ellipse(sx, sy + 1.5, 9.0, 4.0, 0.0, linear_rgba([4, 8, 14], 135, 1.0));
        for (du, size, age) in [(0.13, 9.0, 0.62), (0.07, 7.5, 0.38)] {
            if flight_progress > du {
                alpha_batch.smoke(past(du), size, age, seed + du, linear_rgba([120, 96, 88], 170, 1.0));
            }
        }
        let dir = arc_dir(height * PI * (flight_progress * PI).cos() / flight_duration);
        alpha_batch.comet(shell, behind(shell, dir, 40.0), 8.5, CometStyle::Friendly, motion_t, seed, linear_rgba([255, 128, 46], 255, 1.15));
        let angle = dir[1].atan2(dir[0]);
        alpha_batch.ellipse(shell[0], shell[1], 6.4, 4.0, angle, linear_rgba([86, 42, 30], 255, 1.0));
        alpha_batch.ellipse(shell[0] + dir[0] * 2.8, shell[1] + dir[1] * 2.8, 3.2, 2.6, angle, linear_rgba([255, 214, 130], 255, 1.25));
        return;
    }

    // Player weapons (with skin `shot_palette` override if present, or crit gold glow!)
    let mut head_col = get_weapon_color(&p.projectile_type);
    if let Some(pal) = shot_pal {
        head_col = pal.bullet;
    }
    if p.weapon_name == "wingman" {
        head_col = [215, 150, 255];
    } else if p.weapon_name == "phase_missile" {
        head_col = [110, 245, 215];
    } else if p.weapon_name == "singularity_lance" {
        head_col = [168, 96, 255];
    } else if p.weapon_name == "jackpot" {
        head_col = family_fx::JACKPOT_GOLD;
    } else if p.weapon_name == "afterimage" {
        head_col = family_fx::IMAGE_TEAL;
    }
    if p.is_crit {
        head_col = mix_rgb(head_col, GOLD_TRAIL, 0.85);
    }

    let is_frag = p.weapon_name.is_empty() && p.projectile_type == "bullet" && shot_pal.is_none();
    let kind = match (p.weapon_name.as_str(), p.projectile_type.as_str()) {
        ("wingman", _) => ShotKind::Wingman,
        ("phase_missile", _) => ShotKind::Homing,
        ("Rapid Fire", _) => ShotKind::Rapid,
        ("singularity_lance", _) => ShotKind::Lance,
        (_, "railgun") => ShotKind::Railgun,
        (_, "spread") => ShotKind::Spread,
        (_, "missile") => ShotKind::Heavy,
        (_, "plasma") => ShotKind::Plasma,
        (_, "flak") => ShotKind::Flak,
        _ if is_frag => ShotKind::Frag,
        _ => ShotKind::Basic,
    };
    // Tail length and head radius.
    let (length, radius): (f32, f32) = match kind {
        ShotKind::Basic => (34.0, 4.8),
        ShotKind::Rapid => (38.0, 2.9),
        ShotKind::Spread => (21.0, 6.2),
        ShotKind::Heavy => (44.0, 6.4),
        ShotKind::Railgun => (104.0, 4.2),
        ShotKind::Plasma => (28.0, 8.6),
        ShotKind::Flak => (18.0, 7.0),
        ShotKind::Lance => (58.0, 12.0),
        ShotKind::Homing => (34.0, 5.0),
        ShotKind::Wingman => (22.0, 2.8),
        ShotKind::Frag => (15.0, 2.6),
    };
    // Grow the trail from the muzzle as the shot travels, so its first frames
    // never draw backward through the player hull.
    let lifespan = match p.projectile_type.as_str() {
        "bullet" | "spread" => 3.0,
        "plasma" => 3.2,
        "missile" => 3.8,
        "railgun" => 1.8,
        "laser" => 0.05,
        _ => p.ttl.max(0.0),
    };
    let step_distance = p
        .prev_pos
        .map_or(0.0, |previous| (p.pos - previous).length());
    let step_duration = step_distance / p.vel.length().max(1.0);
    let render_age = (lifespan - p.ttl).max(0.0) - (1.0 - interp.clamp(0.0, 1.0)) * step_duration;
    let traveled = if p.prev_pos.is_some() {
        render_age.max(0.0) * p.vel.length()
    } else {
        0.0
    };
    let tail_room = ((pos - player_pos).length() - 32.0).max(0.0);
    let len = length.min(traveled).min(tail_room).max(radius);
    let side = [-sd[1], sd[0]];
    let at = |fwd: f32, lat: f32| {
        [
            sx + sd[0] * fwd + side[0] * lat,
            sy + sd[1] * fwd + side[1] * lat,
        ]
    };
    let radius = if p.is_crit { radius * 1.18 } else { radius };
    let col = linear_rgba(head_col, 255, 1.1);

    if glow_on && p.is_crit {
        add_batch.glow(sx, sy, radius * 3.4, 1.8, linear_rgba(GOLD_TRAIL, 80, 1.0));
    }
    match kind {
        ShotKind::Basic => {
            alpha_batch.comet(head, at(-len, 0.0), radius, CometStyle::Friendly, motion_t, seed, col);
        }
        ShotKind::Flak => {
            // Glowing slug: a blunt, forward-pointing lump of hot metal in its own heat.
            alpha_batch.comet(head, at(-len, 0.0), radius, CometStyle::Friendly, motion_t, seed, col);
            let r = radius;
            let slug = [at(r * 1.25, 0.0), at(r * 0.75, r * 0.68), at(-r * 0.75, r * 0.68), at(-r * 0.75, -r * 0.68), at(r * 0.75, -r * 0.68)];
            alpha_batch.polygon(&slug, linear_rgba(mix_rgb(head_col, [120, 40, 16], 0.55), 255, 1.0));
            // White-hot band around the casing, lit along its upper side.
            alpha_batch.line(at(r * 0.15, -r * 0.6)[0], at(r * 0.15, -r * 0.6)[1], at(r * 0.15, r * 0.6)[0], at(r * 0.15, r * 0.6)[1], r * 0.42, linear_rgba([255, 236, 180], 255, 1.3));
        }
        ShotKind::Rapid | ShotKind::Frag => {
            // A needle: all streak, no ball.
            add_batch.comet(at(radius, 0.0), at(-len, 0.0), radius, CometStyle::Spark, motion_t, seed, col);
            add_batch.comet(at(radius, 0.0), at(-len * 0.45, 0.0), radius * 0.55, CometStyle::Spark, motion_t, seed, linear_rgba([255, 250, 235], 230, 1.2));
        }
        ShotKind::Spread => {
            alpha_batch.comet(at(4.0, 0.0), at(-len, 0.0), radius, CometStyle::Spark, motion_t, seed, col);
            if motion_t > 0.0 {
                let across = sd[1].atan2(sd[0]) + FRAC_PI_2;
                add_batch.star_flash(head, radius * 2.3, 0.2, across, 0.0, linear_rgba(head_col, 190, 1.0));
            }
        }
        ShotKind::Heavy => {
            // Missile: casing and fins ahead of its own flame and smoke.
            if len > 24.0 {
                for (back, size, age) in [(44.0, 9.5, 0.66), (31.0, 8.0, 0.42)] {
                    alpha_batch.smoke(at(-back, 0.0), size, age, seed + age, linear_rgba([112, 104, 112], 175, 1.0));
                }
            }
            alpha_batch.comet(at(-11.0, 0.0), at(-len.max(18.0), 0.0), radius * 0.82, CometStyle::Friendly, motion_t, seed, linear_rgba(mix_rgb(head_col, [255, 176, 60], 0.75), 255, 1.15));
            for s in [-1.0_f32, 1.0] {
                alpha_batch.triangle(at(-3.0, s * 3.0), at(-10.0, s * 8.5), at(-9.0, s * 2.0), linear_rgba(head_col, 255, 1.1));
            }
            let (back, nose) = (at(-8.0, 0.0), at(5.0, 0.0));
            alpha_batch.line(back[0], back[1], nose[0], nose[1], 8.6, linear_rgba(mix_rgb(head_col, [40, 24, 40], 0.45), 255, 1.0));
            let (hb, hn) = (at(-6.0, 0.0), at(5.0, 0.0));
            let lift = [side[0] * 1.6, side[1] * 1.6];
            alpha_batch.line(hb[0] + lift[0], hb[1] + lift[1], hn[0] + lift[0], hn[1] + lift[1], 2.4, linear_rgba(mix_rgb(head_col, [255, 235, 220], 0.6), 255, 1.05));
            alpha_batch.circle(nose[0], nose[1], 2.8, linear_rgba([255, 226, 160], 255, 1.3));
        }
        ShotKind::Railgun => {
            alpha_batch.comet(at(8.0, 0.0), at(-len, 0.0), radius, CometStyle::Spark, motion_t, seed, col);
            add_batch.comet(at(10.0, 0.0), at(-len * 0.6, 0.0), radius * 0.5, CometStyle::Spark, motion_t, seed, linear_rgba([240, 252, 255], 245, 1.2));
            add_batch.lightning(at(-len, 0.0), at(8.0, 0.0), 0.9, 0.0, motion_t, seed, linear_rgba(head_col, 230, 1.1));
        }
        ShotKind::Plasma => {
            alpha_batch.comet(head, at(-len, 0.0), radius, CometStyle::Plasma, motion_t, seed, col);
            // Two motes orbit the orb, one half a turn behind the other.
            for half in [0.0, PI] {
                let a = motion_t * 17.0 + seed * TAU + half;
                let (s, c) = a.sin_cos();
                let mote = at(c * radius * 0.5, s * radius * 1.5);
                add_batch.comet(mote, [mote[0] - sd[0] * 11.0, mote[1] - sd[1] * 11.0], 2.3, CometStyle::Spark, motion_t, seed, linear_rgba(head_col, 255, 1.25));
            }
        }
        ShotKind::Lance => {
            // A spear of bent space: violet plasma around a dark core.
            alpha_batch.comet(head, at(-len, 0.0), radius, CometStyle::Plasma, motion_t, seed, col);
            alpha_batch.black_hole(head, radius * 1.7, 3.0, motion_t, col);
            add_batch.lightning(at(-len, 0.0), at(radius, 0.0), 1.1, 0.0, motion_t, seed, col);
        }
        ShotKind::Homing => {
            alpha_batch.comet(head, at(-len, 0.0), radius, CometStyle::Friendly, motion_t, seed, col);
            for s in [-1.0_f32, 1.0] {
                add_batch.comet(at(-2.0, s * 4.0), at(-len * 0.7, s * 11.0), 2.4, CometStyle::Spark, motion_t, seed, col);
            }
        }
        ShotKind::Wingman => {
            // Twin pod needles.
            for s in [-1.0_f32, 1.0] {
                alpha_batch.comet(at(1.0, s * 4.6), at(-len, s * 4.6), radius, CometStyle::Friendly, motion_t, seed, col);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum ShotKind {
    Basic,
    Rapid,
    Spread,
    Heavy,
    Railgun,
    Plasma,
    Flak,
    Lance,
    Homing,
    Wingman,
    Frag,
}

#[cfg(test)]
mod enemy_health_bar_tests {
    use super::draw_enemy_health_bar;
    use crate::render::sdf::SdfBatch;

    #[test]
    fn damaged_enemy_health_indicator_uses_thin_capsule_lines() {
        let mut batch = SdfBatch::default();
        draw_enemy_health_bar(45, 100, 120.0, 80.0, 20.0, [72, 205, 241], &mut batch);

        assert_eq!(batch.instances.len(), 2);
        assert!(batch.instances.iter().all(|instance| instance.kind == 1));
        assert!(batch
            .instances
            .iter()
            .all(|instance| { (instance.p0[1] - instance.p1[1]).abs() < f32::EPSILON }));
    }

    #[test]
    fn full_health_enemy_has_no_floating_indicator() {
        let mut batch = SdfBatch::default();
        draw_enemy_health_bar(100, 100, 120.0, 80.0, 20.0, [72, 205, 241], &mut batch);
        draw_enemy_health_bar(10, 0, 120.0, 80.0, 20.0, [72, 205, 241], &mut batch);

        assert!(batch.instances.is_empty());
    }
}

/// 0 on arrival in a new sector, 1 once the warp is over.
fn sector_warp(state: &SimState) -> f32 {
    if state.sector.kind == 0 {
        return 1.0;
    }
    ((state.time - state.sector.entered_at) / crate::sim::sectors::WARP_S).clamp(0.0, 1.0)
}

/// Floor and sky colours of the sector, blended from the last one during the warp.
fn sector_mood(state: &SimState, warp: f32) -> (Option<[u8; 3]>, Option<[u8; 3]>) {
    if state.sector.kind == 0 {
        return (None, None);
    }
    let now = state.sector.def();
    let before = crate::sim::sectors::def(state.sector.done.last().copied().unwrap_or(0));
    let mix = |a, b| Some(crate::render::sdf::mix_rgb(a, b, warp));
    (mix(before.accent, now.accent), mix(before.sky, now.sky))
}
