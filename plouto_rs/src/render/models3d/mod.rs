//! Small, shaded 3D meshes modeled from the character artwork in
//! `assets/artwork/characters`. The arena stays isometric, while these meshes
//! rotate and bank in world space and are projected through the same camera.
//!
//! Layout: `geom` holds the mesh primitives, `project` the camera and shading,
//! `player` the pod, `enemies` and `bosses` one module per role or boss.
mod bosses;
mod enemies;
mod geom;
mod icons;
mod player;
mod project;
mod ships;

use std::sync::Mutex;
use std::f32::consts::FRAC_PI_2;
use std::sync::OnceLock;

use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::vfx::CometStyle;
use crate::sim::config::{enemy_color, ISO_SCALE_Y, SNIPER_AIM_SECONDS, SNIPER_LOCK_SECONDS};
use crate::sim::enemy::{AttackPhase, Enemy, EnemySubState};
use crate::sim::math::Vec2;

use self::geom::*;
use self::player::{player_yaw, project_player_point, PodMesh};
use self::project::*;

pub use self::icons::{draw_3d_icon, draw_title_crest_3d};
pub use self::player::{draw_player_pod, draw_player_ship};
pub use self::ships::{anchors as ship_anchors, player_look, Anchors, Hull, Look};
pub(crate) use self::player::draw_pod_ghost;

/// Presentation scale above the simulation radius for regular 3D enemy models.
pub const ENEMY_MODEL_VISUAL_SCALE: f32 = 1.57;
/// Small presence increase for most modeled boss silhouettes; collision stays simulation-owned.
pub const BOSS_MODEL_VISUAL_SCALE: f32 = 1.08;

/// Storm Sovereign already fills its 40-unit collision envelope, so keep its
/// art at the fitted scale while the other boss models receive the 8% increase.
pub fn boss_model_visual_scale(behavior: &str) -> f32 {
    if behavior == "boss_thunder" {
        1.0
    } else {
        BOSS_MODEL_VISUAL_SCALE
    }
}

/// Reference dimensions used by the in-world regular-enemy renderer.
/// Kept here so world rendering and model previews can share the same fit.
pub fn enemy_model_reference_radius(behavior: &str) -> f32 {
    match behavior {
        "chaser" => 22.0,
        "bomber" => 17.0,
        "ranged" => 20.0,
        "sniper" => 27.0,
        "tank" => 28.0,
        "charger" => 26.6,
        "spitter" => 32.0,
        "flyer" => 21.3,
        "engineer" => 22.0,
        "sentinel" => 20.0,
        "splitter" => 20.0,
        "shard" => 12.0,
        "tether" => 20.0,
        "burrower" => 20.0,
        "harvester" => 19.0,
        "conductor" => 18.0,
        "swarm" => 15.3,
        "egg_sac" => 14.0,
        _ => 20.0,
    }
}

/// Resolve the model scale used at a given regular enemy world-space radius.
pub fn enemy_model_scale(behavior: &str, visual_radius: f32) -> f32 {
    ENEMY_MODEL_VISUAL_SCALE * visual_radius / enemy_model_reference_radius(behavior)
}

/// Resolve the model scale used by a boss at its nominal visual radius.
pub fn boss_model_scale(behavior: &str, visual_radius: f32) -> f32 {
    visual_radius / 34.0 * boss_model_visual_scale(behavior)
}

/// Fit an enemy model's full rotated silhouette inside a UI preview radius.
/// Extents include the idle articulated geometry at eight headings and are cached.
pub fn enemy_model_preview_fit_scale(behavior: &str, target_radius: f32) -> Option<f32> {
    model_preview_fit_scale(behavior, target_radius)
}

/// Boss counterpart to [`enemy_model_preview_fit_scale`].
pub fn boss_model_preview_fit_scale(behavior: &str, target_radius: f32) -> Option<f32> {
    model_preview_fit_scale(behavior, target_radius)
}

/// Player pod counterpart to [`enemy_model_preview_fit_scale`].
pub fn player_model_preview_fit_scale(target_radius: f32) -> Option<f32> {
    model_preview_fit_scale("player", target_radius)
}

fn model_preview_fit_scale(behavior: &str, target_radius: f32) -> Option<f32> {
    if !target_radius.is_finite() || target_radius <= 0.0 {
        return None;
    }
    MODEL_PREVIEW_EXTENTS
        .get_or_init(build_model_preview_extents)
        .iter()
        .find_map(|(key, extent)| (*key == behavior).then_some(target_radius / extent.max(1e-3)))
}

/// Inputs for one regular enemy's articulated pose derived from live sim state.
#[derive(Clone, Copy)]
pub(crate) struct EnemyAnim<'a> {
    pub(crate) behavior: &'a str,
    pub(crate) time: f32,
    pub(crate) seed: f32,
    pub(crate) windup: f32,
    pub(crate) reduce_motion: bool,
    pub(crate) tank_push: f32,
    pub(crate) move_speed: f32,
    pub(crate) tank_attack: f32,
    pub(crate) charger_dashing: bool,
    pub(crate) is_active: bool,
    pub(crate) is_recovering: bool,
    pub(crate) is_dodging: bool,
    pub(crate) dodge_side: f32,
    pub(crate) is_stunned: bool,
    pub(crate) engineer_bolt_mode: bool,
    pub(crate) support_pulse: f32,
    pub(crate) spitter_wide: bool,
    pub(crate) tank_burst_active: bool,
    pub(crate) swarm_surging: bool,
}

static POD_MESH: OnceLock<PodMesh> = OnceLock::new();
static CHASER_MESH: OnceLock<Mesh> = OnceLock::new();
static BOMBER_MESH: OnceLock<Mesh> = OnceLock::new();
static RANGED_MESH: OnceLock<Mesh> = OnceLock::new();
static SNIPER_MESH: OnceLock<Mesh> = OnceLock::new();
static TANK_MESH: OnceLock<Mesh> = OnceLock::new();
static CHARGER_MESH: OnceLock<Mesh> = OnceLock::new();
static SPITTER_MESH: OnceLock<Mesh> = OnceLock::new();
static SPLITTER_MESH: OnceLock<Mesh> = OnceLock::new();
static SHARD_MESH: OnceLock<Mesh> = OnceLock::new();
static BURROWER_MESH: OnceLock<Mesh> = OnceLock::new();
static HARVESTER_MESH: OnceLock<Mesh> = OnceLock::new();
static CONDUCTOR_MESH: OnceLock<Mesh> = OnceLock::new();
static TETHER_MESH: OnceLock<Mesh> = OnceLock::new();
static FLYER_MESH: OnceLock<Mesh> = OnceLock::new();
static ENGINEER_MESH: OnceLock<Mesh> = OnceLock::new();
static SENTINEL_MESH: OnceLock<Mesh> = OnceLock::new();
static SWARM_MESH: OnceLock<Mesh> = OnceLock::new();
static EGG_SAC_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_BRUTE_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_LASER_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_TRAPMASTER_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_SWARMQUEEN_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_THUNDER_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_ABYSS_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_WOMB_MESH: OnceLock<Mesh> = OnceLock::new();
static BOSS_ECLIPSE_MESH: OnceLock<Mesh> = OnceLock::new();
static MODEL_PREVIEW_EXTENTS: OnceLock<Vec<(&'static str, f32)>> = OnceLock::new();

fn pod_mesh() -> &'static PodMesh {
    POD_MESH.get_or_init(player::build_pod_mesh)
}
fn chaser_mesh() -> &'static Mesh {
    CHASER_MESH.get_or_init(enemies::chaser::build_mesh)
}
fn bomber_mesh() -> &'static Mesh {
    BOMBER_MESH.get_or_init(enemies::bomber::build_mesh)
}
fn ranged_mesh() -> &'static Mesh {
    RANGED_MESH.get_or_init(enemies::ranged::build_mesh)
}
fn sniper_mesh() -> &'static Mesh {
    SNIPER_MESH.get_or_init(enemies::sniper::build_mesh)
}
fn tank_mesh() -> &'static Mesh {
    TANK_MESH.get_or_init(enemies::tank::build_mesh)
}
fn charger_mesh() -> &'static Mesh {
    CHARGER_MESH.get_or_init(enemies::charger::build_mesh)
}
fn spitter_mesh() -> &'static Mesh {
    SPITTER_MESH.get_or_init(enemies::spitter::build_mesh)
}
fn flyer_mesh() -> &'static Mesh {
    FLYER_MESH.get_or_init(enemies::flyer::build_mesh)
}
fn engineer_mesh() -> &'static Mesh {
    ENGINEER_MESH.get_or_init(enemies::engineer::build_mesh)
}
fn splitter_mesh() -> &'static Mesh {
    SPLITTER_MESH.get_or_init(enemies::splitter::build_mesh)
}
fn shard_mesh() -> &'static Mesh {
    SHARD_MESH.get_or_init(enemies::splitter::build_shard_mesh)
}
fn tether_mesh() -> &'static Mesh {
    TETHER_MESH.get_or_init(enemies::tether::build_mesh)
}
fn burrower_mesh() -> &'static Mesh {
    BURROWER_MESH.get_or_init(enemies::burrower::build_mesh)
}
fn harvester_mesh() -> &'static Mesh {
    HARVESTER_MESH.get_or_init(enemies::harvester::build_mesh)
}
fn conductor_mesh() -> &'static Mesh {
    CONDUCTOR_MESH.get_or_init(enemies::conductor::build_mesh)
}
fn sentinel_mesh() -> &'static Mesh {
    SENTINEL_MESH.get_or_init(enemies::sentinel::build_mesh)
}
fn swarm_mesh() -> &'static Mesh {
    SWARM_MESH.get_or_init(enemies::swarm::build_mesh)
}
fn egg_sac_mesh() -> &'static Mesh {
    EGG_SAC_MESH.get_or_init(enemies::egg_sac::build_mesh)
}
fn boss_mesh(behavior: &str) -> Option<&'static Mesh> {
    Some(match behavior {
        "boss_brute" => BOSS_BRUTE_MESH.get_or_init(bosses::brute::build_mesh),
        "boss_laser" => BOSS_LASER_MESH.get_or_init(bosses::laser::build_mesh),
        "boss_trapmaster" => BOSS_TRAPMASTER_MESH.get_or_init(bosses::trapmaster::build_mesh),
        "boss_swarmqueen" => BOSS_SWARMQUEEN_MESH.get_or_init(bosses::swarmqueen::build_mesh),
        "boss_thunder" => BOSS_THUNDER_MESH.get_or_init(bosses::thunder::build_mesh),
        "boss_abyss_gaze" => BOSS_ABYSS_MESH.get_or_init(bosses::abyss::build_mesh),
        "boss_womb_core" => BOSS_WOMB_MESH.get_or_init(bosses::womb::build_mesh),
        "boss_eclipse_archon" => BOSS_ECLIPSE_MESH.get_or_init(bosses::eclipse::build_mesh),
        _ => return None,
    })
}

/// Articulated parts for a regular enemy role; each role owns its branch in `enemies`.
fn animated_enemy_parts(a: &EnemyAnim<'_>) -> Mesh {
    match a.behavior {
        "chaser" => enemies::chaser::animated_parts(a),
        "bomber" => enemies::bomber::animated_parts(a),
        "ranged" => enemies::ranged::animated_parts(a),
        "sniper" => enemies::sniper::animated_parts(a),
        "tank" => enemies::tank::animated_parts(a),
        "charger" => enemies::charger::animated_parts(a),
        "spitter" => enemies::spitter::animated_parts(a),
        "flyer" => enemies::flyer::animated_parts(a),
        "engineer" => enemies::engineer::animated_parts(a),
        "swarm" => enemies::swarm::animated_parts(a),
        "sentinel" => enemies::sentinel::animated_parts(a),
        "splitter" => enemies::splitter::animated_parts(a),
        "shard" => enemies::splitter::shard_parts(a),
        "tether" => enemies::tether::animated_parts(a),
        "burrower" => enemies::burrower::animated_parts(a),
        "harvester" => enemies::harvester::animated_parts(a),
        "conductor" => enemies::conductor::animated_parts(a),
        "egg_sac" => enemies::egg_sac::animated_parts(a),
        _ => Mesh::default(),
    }
}

/// Articulated parts for a boss; each boss owns its branch in `bosses`.
fn animated_boss_parts(e: &Enemy, time: f32, windup: f32, reduce_motion: bool) -> Mesh {
    match e.behavior.as_str() {
        "boss_brute" => bosses::brute::animated_parts(e, time, windup, reduce_motion),
        "boss_laser" => bosses::laser::animated_parts(e, time, windup, reduce_motion),
        "boss_trapmaster" => bosses::trapmaster::animated_parts(e, time, windup, reduce_motion),
        "boss_swarmqueen" => bosses::swarmqueen::animated_parts(e, time, windup, reduce_motion),
        "boss_thunder" => bosses::thunder::animated_parts(e, time, windup, reduce_motion),
        "boss_abyss_gaze" => bosses::abyss::animated_parts(e, time, windup, reduce_motion),
        "boss_womb_core" => bosses::womb::animated_parts(e, time, windup, reduce_motion),
        "boss_eclipse_archon" => bosses::eclipse::animated_parts(e, time, windup, reduce_motion),
        _ => Mesh::default(),
    }
}

fn build_model_preview_extents() -> Vec<(&'static str, f32)> {
    let mut result = Vec::with_capacity(20);
    result.push(("player", mesh_projected_extent(&pod_mesh().mesh)));

    for behavior in [
        "chaser", "bomber", "ranged", "sniper", "tank", "charger", "spitter", "flyer", "engineer",
        "swarm", "egg_sac", "sentinel", "splitter", "shard",
        "tether", "burrower", "harvester", "conductor",
    ] {
        let Some(source) = enemy_mesh_for_preview(behavior) else {
            continue;
        };
        let mut mesh = Mesh {
            faces: source.faces.clone(),
        };
        let articulated = animated_enemy_parts(&EnemyAnim {
            behavior,
            time: 0.0,
            seed: 0.0,
            windup: 0.0,
            reduce_motion: true,
            tank_push: 0.0,
            move_speed: 0.0,
            tank_attack: 0.0,
            charger_dashing: false,
            is_active: false,
            is_recovering: false,
            is_dodging: false,
            dodge_side: 0.0,
            is_stunned: false,
            engineer_bolt_mode: false,
            support_pulse: 0.0,
            spitter_wide: false,
            tank_burst_active: false,
            swarm_surging: false,
        });
        mesh.faces.extend(articulated.faces);
        result.push((behavior, mesh_projected_extent(&mesh)));
    }

    for behavior in [
        "boss_thunder",
        "boss_laser",
        "boss_trapmaster",
        "boss_swarmqueen",
        "boss_brute",
        "boss_abyss_gaze",
        "boss_womb_core",
        "boss_eclipse_archon",
    ] {
        let Some(source) = boss_mesh(behavior) else {
            continue;
        };
        let mut mesh = Mesh {
            faces: source.faces.clone(),
        };
        let enemy = Enemy::new(0, Vec2::ZERO, 100, 80.0, behavior);
        let articulated = animated_boss_parts(&enemy, 0.0, 0.0, true);
        mesh.faces.extend(articulated.faces);
        result.push((behavior, mesh_projected_extent(&mesh)));
    }
    result
}

fn enemy_mesh_for_preview(behavior: &str) -> Option<&'static Mesh> {
    Some(match behavior {
        "chaser" => chaser_mesh(),
        "bomber" => bomber_mesh(),
        "ranged" => ranged_mesh(),
        "sniper" => sniper_mesh(),
        "tank" => tank_mesh(),
        "charger" => charger_mesh(),
        "spitter" => spitter_mesh(),
        "flyer" => flyer_mesh(),
        "engineer" => engineer_mesh(),
        "swarm" => swarm_mesh(),
        "egg_sac" => egg_sac_mesh(),
        "sentinel" => sentinel_mesh(),
        "splitter" => splitter_mesh(),
        "shard" => shard_mesh(),
        "tether" => tether_mesh(),
        "burrower" => burrower_mesh(),
        "harvester" => harvester_mesh(),
        "conductor" => conductor_mesh(),
        _ => return None,
    })
}

fn mesh_projected_extent(mesh: &Mesh) -> f32 {
    let mut extent = 0.0_f32;
    for heading in 0..8 {
        let yaw = heading as f32 * (FRAC_PI_2 / 2.0);
        for pitch in [-0.08_f32, 0.0, 0.08] {
            for roll in [-0.2_f32, 0.0, 0.2] {
                for face in &mesh.faces {
                    for vertex in [face.a, face.b, face.c] {
                        let projected = project_world_iso(
                            rotate_world_model(vertex, pitch, roll, yaw),
                            0.0,
                            0.0,
                            1.0,
                        );
                        extent = extent.max(projected[0].hypot(projected[1]));
                    }
                }
            }
        }
    }
    extent.max(1e-3)
}

/// The arena passes plain white while an enemy is flashing; recover its own
/// colour so the flash is applied once, by the slot rules here.
fn unflashed_color(e: &Enemy, color: [u8; 3], colorblind: bool) -> [u8; 3] {
    if e.hit_flash_timer > 0.0 {
        enemy_color(&e.behavior, colorblind)
    } else {
        color
    }
}

/// Bosses are under constant fire, so their armour only glints; trim and
/// emitters carry most of the flash and the livery stays readable.
fn apply_hit_flash(colors: &mut [[u8; 3]; 8], hit_flash: f32) {
    if hit_flash <= 0.0 {
        return;
    }
    // Squared, so the white is gone well before the next round lands.
    let hit_flash = hit_flash * hit_flash;
    for (idx, slot) in colors.iter_mut().enumerate() {
        let amount = match idx {
            0..=2 => 0.28,
            3 | 4 | 6 => 0.6,
            _ => 0.4,
        };
        *slot = mix_rgb(*slot, [255, 252, 244], hit_flash * amount);
    }
}

/// Seconds without a draw after which a boss's spring starts over.
const SPRING_STALE_S: f32 = 0.25;

/// Presentation only: id -> (position, velocity, last draw time). Shared, because actors are
/// drawn on worker threads and a boss may land on a different one each frame.
static WINDUP_SPRINGS: Mutex<Vec<(u64, f32, f32, f32)>> = Mutex::new(Vec::new());

/// An underdamped follower of the windup level. A first or repeated frame
/// returns the level itself, so still previews are exact.
fn windup_spring(id: u64, target: f32, time: f32) -> f32 {
    {
        let mut springs = WINDUP_SPRINGS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        springs.retain(|s| s.0 == id || (time - s.3).abs() < SPRING_STALE_S);
        let Some(s) = springs.iter_mut().find(|s| s.0 == id) else {
            springs.push((id, target, 0.0, time));
            return target;
        };
        let dt = time - s.3;
        s.3 = time;
        if !(dt > 0.0 && dt < SPRING_STALE_S) {
            (s.1, s.2) = (target, 0.0);
            return target;
        }
        // Small fixed steps keep the spring stable on slow frames.
        let steps = (dt / 0.008).ceil().max(1.0);
        for _ in 0..steps as usize {
            let h = dt / steps;
            s.2 += ((target - s.1) * 60.0 - s.2 * 6.5) * h;
            s.1 += s.2 * h;
        }
        s.1
    }
}

/// Hot point of light; a calm soft spot when motion is reduced.
fn spark(add: &mut SdfBatch, at: [f32; 2], radius: f32, color: [f32; 4], time: f32, calm: bool) {
    if calm {
        add.glow(at[0], at[1], radius * 1.3, 1.6, color);
    } else {
        let shimmer = 0.9 + 0.1 * (time * 23.0 + at[0]).sin();
        add.star_flash(at, radius * 2.3 * shimmer, 0.12, time * 1.3, 0.25, color);
    }
}

/// Exhaust from `root` to `tip`. It goes under the hull (at `under`) when it trails away
/// from the camera.
#[allow(clippy::too_many_arguments)]
fn jet(
    alpha: &mut SdfBatch,
    under: usize,
    root: [f32; 2],
    tip: [f32; 2],
    radius: f32,
    color: [f32; 4],
    time: f32,
    seed: f32,
) {
    alpha.comet(root, tip, radius, CometStyle::Plasma, time, seed, color);
    if tip[1] > root[1] + 1.0 {
        if let Some(flame) = alpha.instances.pop() {
            let at = under.min(alpha.instances.len());
            alpha.instances.insert(at, flame);
        }
    }
}

/// A weapon gathering power: arcs pull in from around it into a churning orb.
#[allow(clippy::too_many_arguments)]
fn charge_up(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    at: [f32; 2],
    radius: f32,
    charge: f32,
    color: [u8; 3],
    time: f32,
    calm: bool,
) {
    let k = charge.clamp(0.0, 1.0);
    if k <= 0.02 {
        return;
    }
    alpha.comet(
        at,
        [at[0], at[1] - 0.5],
        radius * (0.45 + 0.75 * k),
        CometStyle::Plasma,
        time,
        0.3,
        linear_rgba_f(color, 0.5 + 0.5 * k, 1.2),
    );
    if calm {
        return;
    }
    add.star_flash(at, radius * (1.2 + 2.0 * k), 0.3, 0.35, 0.8, linear_rgba_f(color, k * 0.75, 1.0));
    // Arcs only join once the charge is well under way, so idle weapons stay quiet.
    if k < 0.45 {
        return;
    }
    let reach = radius * (4.6 - 1.6 * k);
    for i in 0..3 {
        let a = i as f32 * 2.0944 + time * 2.6;
        add.lightning(
            [at[0] + a.cos() * reach, at[1] + a.sin() * reach * 0.75],
            at,
            0.8 + k,
            0.55 - 0.45 * k,
            time,
            i as f32 * 0.19,
            linear_rgba_f(color, 0.35 + 0.65 * k, 1.1),
        );
    }
}

pub fn draw_boss_model(
    e: &Enemy,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    time: f32,
    windup: f32,
    color: [u8; 3],
    reduce_motion: bool,
) -> bool {
    draw_boss_model_posed(
        e,
        alpha,
        add,
        center,
        facing,
        scale,
        time,
        windup,
        color,
        reduce_motion,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_boss_model_posed(
    e: &Enemy,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    time: f32,
    windup: f32,
    color: [u8; 3],
    reduce_motion: bool,
    colorblind: bool,
) -> bool {
    let Some(mesh) = boss_mesh(e.behavior.as_str()) else {
        return false;
    };
    let color = unflashed_color(e, color, colorblind);
    let facing = if e.behavior == "boss_eclipse_archon"
        && matches!(
            e.ai.sub_state,
            EnemySubState::EclipseCharge | EnemySubState::EclipseBurst
        ) {
        let volley = if e.ai.sub_state == EnemySubState::EclipseBurst {
            (e.ai.gun_idx as i32).min(e.ai.phase.max(0))
        } else {
            0
        };
        let safe_ang = crate::sim::bosses::eclipse_safe_angle(e, volley);
        Vec2::new(safe_ang.cos(), safe_ang.sin())
    } else {
        facing
    };
    let signature = match e.behavior.as_str() {
        "boss_brute" | "boss_trapmaster" => [255, 149, 54],
        "boss_laser" => [255, 82, 226],
        "boss_abyss_gaze" => [65, 218, 255],
        "boss_swarmqueen" => [255, 105, 205],
        "boss_thunder" => [110, 218, 255],
        "boss_womb_core" => [255, 105, 168],
        "boss_eclipse_archon" => [60, 255, 204],
        _ => [120, 244, 219],
    };
    let rage = e.ai.rage;
    let signature = if rage {
        mix_rgb(signature, [255, 54, 78], 0.46)
    } else {
        signature
    };
    let phase_mix = e.ai.phase.clamp(0, 2) as f32 * 0.055;
    let mut colors = [
        mix_rgb(mix_rgb(color, [24, 29, 45], 0.5), signature, phase_mix),
        mix_rgb(
            mix_rgb(color, [198, 209, 225], 0.42),
            signature,
            phase_mix * 0.35,
        ),
        [7, 11, 22],
        mix_rgb(color, signature, 0.62),
        signature,
        mix_rgb(signature, [245, 255, 255], 0.42),
        mix_rgb(signature, [255, 247, 216], 0.28),
        if e.behavior == "boss_brute" {
            [231, 207, 167]
        } else {
            mix_rgb(color, signature, 0.38)
        },
    ];
    if e.behavior == "boss_laser" {
        colors = [
            [42, 22, 76],
            [159, 104, 217],
            [13, 8, 29],
            [199, 63, 244],
            [58, 224, 255],
            [255, 227, 255],
            [255, 56, 221],
            [147, 249, 255],
        ];
    } else if e.behavior == "boss_brute" {
        // Keep the Juggernaut's armor gunmetal and its warning color amber,
        // matching the character concept even under alternate color palettes.
        colors[0] = mix_rgb([62, 66, 77], color, 0.14);
        colors[1] = mix_rgb([158, 156, 153], color, 0.12);
        colors[2] = [22, 21, 24];
        colors[3] = [138, 83, 50];
        colors[4] = [255, 134, 40];
        colors[5] = [255, 190, 88];
        colors[6] = [242, 190, 106];
        colors[7] = [190, 160, 116];
    } else if e.behavior == "boss_trapmaster" {
        colors[0] = [108, 76, 45];
        colors[1] = [178, 137, 83];
        colors[2] = [28, 23, 20];
        colors[3] = [167, 94, 35];
        colors[4] = [255, 119, 39];
        colors[5] = [255, 210, 125];
        colors[6] = [255, 177, 71];
        colors[7] = [231, 184, 116];
    } else if e.behavior == "boss_abyss_gaze" {
        colors = [
            [39, 26, 65],
            [123, 96, 153],
            [10, 8, 25],
            [163, 48, 221],
            [243, 57, 248],
            [225, 241, 255],
            [45, 205, 255],
            [195, 143, 245],
        ];
    } else if e.behavior == "boss_thunder" {
        let storm_glow = if rage {
            mix_rgb([48, 211, 255], [255, 87, 99], 0.36)
        } else {
            [48, 211, 255]
        };
        colors = [
            [31, 45, 68],
            [117, 139, 167],
            [9, 16, 31],
            [194, 147, 61],
            storm_glow,
            [225, 250, 255],
            mix_rgb(storm_glow, [192, 245, 255], 0.18),
            [242, 202, 112],
        ];
    } else if e.behavior == "boss_swarmqueen" {
        let brood_glow = if rage {
            mix_rgb([255, 55, 190], [255, 72, 80], 0.35)
        } else {
            [255, 55, 190]
        };
        colors = [
            [66, 39, 85],
            [177, 112, 159],
            [22, 14, 31],
            [232, 167, 75],
            brood_glow,
            [255, 218, 244],
            [255, 122, 222],
            [248, 218, 239],
        ];
    } else if e.behavior == "boss_womb_core" {
        let heart_glow = if rage {
            mix_rgb([255, 48, 163], [255, 74, 102], 0.38)
        } else {
            [255, 48, 163]
        };
        colors = [
            [47, 37, 61],
            [128, 91, 132],
            [18, 13, 28],
            [194, 76, 151],
            heart_glow,
            [255, 177, 225],
            [255, 105, 186],
            [91, 212, 226],
        ];
    } else if e.behavior == "boss_eclipse_archon" {
        let eclipse_glow = if rage {
            mix_rgb([60, 255, 204], [255, 65, 198], 0.34)
        } else {
            [60, 255, 204]
        };
        colors = [
            [25, 28, 48],
            [104, 105, 143],
            [5, 7, 17],
            [139, 44, 221],
            eclipse_glow,
            [223, 255, 249],
            [255, 76, 225],
            [156, 229, 255],
        ];
    }
    if colorblind {
        colors[0] = mix_rgb(colors[0], color, 0.38);
        colors[1] = mix_rgb(colors[1], color, 0.32);
        colors[3] = mix_rgb(colors[3], color, 0.68);
        colors[4] = mix_rgb(colors[4], color, 0.65);
        colors[6] = mix_rgb(colors[6], color, 0.55);
    }
    let hit_flash = (e.hit_flash_timer / 0.12).clamp(0.0, 1.0);
    // Rage and later phases heat only the trim and emitters; armour keeps its
    // livery at full contrast and splits along hot seams instead.
    if rage {
        for slot in [3, 4, 6] {
            colors[slot] = mix_rgb(colors[slot], [255, 84, 56], 0.5);
        }
    } else if e.ai.phase > 0 {
        let p_boost = e.ai.phase.clamp(0, 2) as f32 * 0.12;
        for slot in [3, 4] {
            colors[slot] = mix_rgb(colors[slot], [255, 150, 70], p_boost);
        }
    }
    apply_hit_flash(&mut colors, hit_flash);
    let crack = if rage {
        1.0
    } else if e.ai.phase >= 2 {
        0.65
    } else {
        0.0
    };
    let bob = if reduce_motion {
        0.0
    } else {
        (time * 1.8 + e.seed).sin() * 0.035
    };
    let pitch = if e.behavior == "boss_brute" {
        let attack_lean = match e.ai.sub_state {
            EnemySubState::BruteCharge => 0.18,
            EnemySubState::BruteTelegraph => windup * 0.14,
            EnemySubState::BruteSeismicWindup => -windup * 0.20,
            EnemySubState::BruteBoulderWindup => -windup * 0.12,
            // Rear back with the fists, then pitch forward into the blow.
            EnemySubState::BrutePoundWindup => -windup * 0.22,
            EnemySubState::BruteLeapWindup => 0.16 * windup,
            EnemySubState::BruteLeap => -0.12,
            EnemySubState::BruteRecover => 0.14,
            EnemySubState::BruteStun => 0.14,
            _ => 0.0,
        };
        bob + attack_lean
    } else if e.behavior == "boss_thunder" {
        bob + if reduce_motion { 0.0 } else { time * 0.12 } - windup * 0.025
    } else if reduce_motion {
        0.0
    } else {
        bob - windup * 0.018
    };
    let roll = if reduce_motion {
        0.0
    } else if matches!(
        e.behavior.as_str(),
        "boss_womb_core" | "boss_eclipse_archon"
    ) {
        (time * 0.72 + e.seed).sin() * 0.13
    } else {
        (time * 1.2 + e.seed).sin() * 0.045
    };
    let yaw = player_yaw(facing)
        + if reduce_motion {
            0.0
        } else {
            match e.behavior.as_str() {
                "boss_trapmaster" => time * 0.55 + FRAC_PI_2,
                "boss_womb_core" => time * 0.48,
                "boss_eclipse_archon" => -time * if rage { 1.1 } else { 0.62 },
                _ => 0.0,
            }
        };
    let mut articulated = animated_boss_parts(e, time, windup, reduce_motion);
    let (mut center, mut scale) = (center, scale);
    // The hull sinks onto folded legs as the leap is wound up.
    if e.ai.sub_state == EnemySubState::BruteLeapWindup {
        center[1] -= windup * 9.0 * scale;
    }
    if !reduce_motion {
        // The body trails its windup, drawing back as an attack builds, and is
        // thrown forward as follow-through once it releases.
        let swing = windup_spring(e.id, windup, time) - windup;
        let tremble = (time * 37.0).sin() * windup * windup * 0.9;
        let shift = ((swing * 16.0).clamp(-6.0, 10.0) + tremble) * scale;
        let forward = screen_basis(facing).0;
        center[0] += forward[0] * shift;
        center[1] += forward[1] * shift;
        let breath = (time * 1.9 + e.seed).sin();
        scale *= 1.0 + breath * 0.017;
        // Plates, limbs and wings trail the hull: late on the bob, late on the
        // attack, and dragged back by movement.
        let drag = (e.vel.length() / e.speed.max(1.0)).clamp(0.0, 1.0);
        let late = |phase: f32| (phase - 1.1).sin() - phase.sin();
        let lag = V3::new(
            (swing * 6.0).clamp(-3.0, 3.0) - drag * 2.6,
            0.0,
            (late(time * 1.9 + e.seed) - late(e.seed)) * 1.5,
        );
        for face in &mut articulated.faces {
            face.a = face.a + lag;
            face.b = face.b + lag;
            face.c = face.c + lag;
        }
    }
    draw_meshes_cracked(
        &[mesh, &articulated],
        alpha,
        center,
        facing,
        scale,
        pitch,
        roll,
        yaw,
        &colors,
        1.0,
        false,
        true,
        crack,
    );

    let pulse = if reduce_motion {
        1.0
    } else {
        0.84 + 0.16 * (time * 4.8 + e.seed).sin()
    };
    let core_local = match e.behavior.as_str() {
        "boss_brute" => V3::new(27.5, 0.0, 11.5),
        "boss_laser" => V3::new(20.1, 0.0, 3.5),
        "boss_trapmaster" => V3::new(0.0, -16.0, 5.0),
        "boss_swarmqueen" => V3::new(18.4, 0.0, 12.3),
        "boss_thunder" => V3::ZERO,
        "boss_abyss_gaze" => V3::new(0.0, -13.8, 0.0),
        "boss_womb_core" => V3::new(0.0, 0.0, 6.5),
        "boss_eclipse_archon" => V3::ZERO,
        _ => V3::new(0.0, 0.0, 14.5),
    };
    let core = project_player_point(core_local, center, scale, pitch, roll, yaw);
    let core_radius = match e.behavior.as_str() {
        "boss_brute" => 3.2,
        "boss_laser" => 6.0,
        "boss_trapmaster" => 4.8,
        "boss_swarmqueen" => 5.6,
        "boss_thunder" => 5.0,
        "boss_abyss_gaze" => 9.2,
        "boss_womb_core" => 6.0,
        "boss_eclipse_archon" => 0.0,
        _ => 5.0,
    } * scale;
    let eye_visibility = if e.behavior == "boss_abyss_gaze" {
        let camera_view = V3::new(-1.0, -1.0, (2.0 * ISO_SCALE_Y) / 0.82).normalized();
        rotate_world_model(V3::new(0.0, -1.0, 0.0), pitch, roll, yaw)
            .normalized()
            .dot(camera_view)
            .clamp(0.0, 1.0)
    } else {
        1.0
    };
    let rage_glow_boost = if rage { 0.25 } else { 0.0 };
    if e.behavior == "boss_brute" {
        for side in [-1.0_f32, 1.0] {
            let eye = project_player_point(
                V3::new(28.1, side * 4.1, 12.2),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            spark(
                add,
                eye,
                2.2 * scale * pulse,
                linear_rgba_f(signature, 0.95, 1.1 + windup * 0.15 + rage_glow_boost * 0.5),
                time,
                reduce_motion,
            );
        }
        // Exhaust stack flames flare on Charge, Seismic Windup, and Rage.
        let exhaust_hot = match e.ai.sub_state {
            EnemySubState::BruteCharge => 1.0,
            EnemySubState::BruteSeismicWindup | EnemySubState::BrutePoundWindup => {
                0.65 + windup * 0.35
            }
            EnemySubState::BruteLeapWindup | EnemySubState::BruteLeap => 1.0,
            EnemySubState::BruteBoulderWindup => 0.55 + windup * 0.3,
            _ if rage => 0.72,
            _ => 0.25,
        };
        if exhaust_hot > 0.3 || rage {
            for side in [-1.0_f32, 1.0] {
                let stack = project_player_point(
                    V3::new(-20.5, side * 12.0, 22.0),
                    center,
                    scale,
                    pitch,
                    roll,
                    yaw,
                );
                alpha.flame(
                    stack,
                    (2.0 + exhaust_hot * 2.6) * scale,
                    (7.0 + exhaust_hot * 17.0) * scale,
                    0.95,
                    time,
                    0.5 + side * 0.23,
                    linear_rgba_f(
                        if rage { [255, 86, 62] } else { [255, 148, 52] },
                        0.55 + exhaust_hot * 0.45,
                        1.1,
                    ),
                );
            }
        }
    } else if e.behavior != "boss_eclipse_archon" && eye_visibility > 0.035 {
        alpha.comet(
            core,
            [core[0], core[1] - 0.5],
            core_radius * 0.85 * pulse * (1.0 + windup * 0.15),
            CometStyle::Plasma,
            time,
            0.7,
            linear_rgba_f(signature, eye_visibility, 1.1 + rage_glow_boost * 0.4),
        );
        charge_up(
            alpha,
            add,
            core,
            core_radius,
            windup * eye_visibility,
            signature,
            time,
            reduce_motion,
        );
    }
    if e.behavior == "boss_thunder"
        && (rage
            || matches!(
                e.ai.sub_state,
                EnemySubState::ThunderWindup
                    | EnemySubState::ThunderCageWindup
                    | EnemySubState::ThunderSpiralAttack
            ))
    {
        let c_pts = bosses::thunder::crystal_world_anchors(e, time, windup, reduce_motion);
        let proj: [[f32; 2]; 4] = c_pts.map(|p| project_player_point(p, center, scale, pitch, roll, yaw));
        let arc_col = if rage { [255, 118, 128] } else { [125, 232, 255] };
        for i in 0..4 {
            add.lightning(
                proj[i],
                proj[(i + 1) % 4],
                1.0 * scale,
                0.2,
                time,
                i as f32 * 0.23,
                linear_rgba_f(arc_col, 0.85, 1.0),
            );
        }
    }
    if e.behavior == "boss_laser" {
        if e.ai.sub_state == EnemySubState::LaserAttack {
            let eye_top = project_player_point(V3::new(20.6, 0.0, 12.0), center, scale, pitch, roll, yaw);
            let eye_bot = project_player_point(V3::new(20.6, 0.0, -5.0), center, scale, pitch, roll, yaw);
            add.energy_beam(
                eye_top,
                eye_bot,
                2.6 * scale,
                1.0,
                time,
                0.4,
                linear_rgba_f([255, 90, 235], 1.0, 1.25),
            );
            spark(
                add,
                core,
                7.0 * scale,
                linear_rgba_f([255, 130, 240], 1.0, 1.25),
                time,
                reduce_motion,
            );
        } else if e.ai.sub_state == EnemySubState::LaserRefractDeploy {
            for side in [-1.0_f32, 1.0] {
                let tip = project_player_point(
                    V3::new(17.2, side * 37.5, 4.0),
                    center,
                    scale,
                    pitch,
                    roll,
                    yaw,
                );
                charge_up(
                    alpha,
                    add,
                    tip,
                    4.0 * scale,
                    0.35 + windup * 0.65,
                    [115, 245, 255],
                    time,
                    reduce_motion,
                );
            }
        }
    }
    if e.behavior == "boss_abyss_gaze" && eye_visibility > 0.08 {
        let is_scissor = e.ai.sub_state == EnemySubState::AbyssScissorWindup;
        let pupil = project_player_point(V3::new(0.0, -13.8, 0.0), center, scale, pitch, roll, yaw);
        let pupil_rx = if is_scissor { 0.85 } else { 1.5 } * scale;
        let pupil_ry = if is_scissor { 7.6 } else { 6.2 } * scale;
        add.ellipse(
            pupil[0],
            pupil[1],
            pupil_rx,
            pupil_ry,
            0.0,
            linear_rgba_f([8, 13, 31], 0.96 * eye_visibility, 1.0),
        );
        if is_scissor {
            for side in [-1.0_f32, 1.0] {
                let flare = project_player_point(
                    V3::new(side * 10.5, -13.0, 0.0),
                    center,
                    scale,
                    pitch,
                    roll,
                    yaw,
                );
                charge_up(
                    alpha,
                    add,
                    flare,
                    3.4 * scale,
                    (0.4 + windup * 0.6) * eye_visibility,
                    [95, 248, 255],
                    time,
                    reduce_motion,
                );
            }
        }
        if !reduce_motion {
            let glint =
                project_player_point(V3::new(-3.2, -13.2, 3.4), center, scale, pitch, roll, yaw);
            add.circle(
                glint[0],
                glint[1],
                1.15 * scale,
                linear_rgba_f([245, 255, 255], 0.9 * eye_visibility, 1.2),
            );
        }
    }
    if e.behavior == "boss_eclipse_archon"
        && matches!(
            e.ai.sub_state,
            EnemySubState::EclipseTotalityWindup | EnemySubState::EclipseTotalityActive
        )
    {
        let active = e.ai.sub_state == EnemySubState::EclipseTotalityActive;
        let horizon = project_player_point(V3::ZERO, center, scale, pitch, roll, yaw);
        let halo_r = (if active { 23.0 } else { 19.0 + windup * 5.0 }) * scale * pulse;
        let strength = if active { 1.0 } else { 0.7 };
        for (grow, color) in [(1.05, [120, 245, 255]), (1.32, [200, 90, 255])] {
            add.bubble(
                horizon,
                halo_r * grow,
                0.3,
                0.0,
                0.0,
                if reduce_motion { 0.0 } else { time * grow },
                linear_rgba_f(color, strength * 0.85, 1.1),
            );
        }
        if !reduce_motion {
            // Corona arcs crawl round the rim.
            for i in 0..4 {
                let a = time * 1.7 + i as f32 * std::f32::consts::FRAC_PI_2;
                let rim = |a: f32| [horizon[0] + a.cos() * halo_r * 1.15, horizon[1] + a.sin() * halo_r];
                add.lightning(
                    rim(a),
                    rim(a + 0.9),
                    1.2 * scale,
                    0.15,
                    time,
                    i as f32 * 0.27,
                    linear_rgba_f([170, 220, 255], strength, 1.15),
                );
            }
        }
    }
    if e.ai.sub_state == EnemySubState::EclipseCharge {
        let f_yaw = player_yaw(facing);
        for side in [-1.0_f32, 1.0] {
            // Local rails are the +/-0.42 rad edges of the same fixed sector
            // omitted by the radial projectile pattern.
            let start = project_player_point(
                V3::new(17.0, side * 7.6, 2.0),
                center,
                scale,
                pitch,
                roll,
                f_yaw,
            );
            let end = project_player_point(
                V3::new(48.0, side * 20.2, 0.0),
                center,
                scale,
                pitch,
                roll,
                f_yaw,
            );
            add.energy_beam(
                start,
                end,
                2.6,
                0.8,
                time,
                0.5 + side * 0.2,
                linear_rgba_f([90, 255, 225], 1.0, 1.1),
            );
        }
    }
    true
}

pub fn draw_enemy_model(
    e: &Enemy,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    pitch: f32,
    roll: f32,
    time: f32,
    windup: f32,
    opacity: f32,
    color: [u8; 3],
    reduce_motion: bool,
) -> bool {
    draw_enemy_model_posed(
        e,
        alpha,
        add,
        center,
        facing,
        scale,
        pitch,
        roll,
        time,
        windup,
        opacity,
        color,
        reduce_motion,
        false,
        false,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_enemy_model_posed(
    e: &Enemy,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    pitch: f32,
    roll: f32,
    time: f32,
    windup: f32,
    opacity: f32,
    color: [u8; 3],
    reduce_motion: bool,
    is_stunned: bool,
    swarm_surging: bool,
    colorblind: bool,
) -> bool {
    let mesh_start = alpha.instances.len();
    let color = unflashed_color(e, color, colorblind);
    let behavior = e.behavior.as_str();
    let mesh = match behavior {
        "chaser" => chaser_mesh(),
        "bomber" => bomber_mesh(),
        "ranged" => ranged_mesh(),
        "sniper" => sniper_mesh(),
        "tank" => tank_mesh(),
        "charger" => charger_mesh(),
        "spitter" => spitter_mesh(),
        "flyer" => flyer_mesh(),
        "engineer" => engineer_mesh(),
        "swarm" => swarm_mesh(),
        "egg_sac" => egg_sac_mesh(),
        "sentinel" => sentinel_mesh(),
        "splitter" => splitter_mesh(),
        "shard" => shard_mesh(),
        "tether" => tether_mesh(),
        "burrower" => burrower_mesh(),
        "harvester" => harvester_mesh(),
        "conductor" => conductor_mesh(),
        _ => return false,
    };
    let signature = match behavior {
        "chaser" => [255, 98, 72],
        "sniper" => [236, 95, 255],
        "spitter" => [181, 255, 76],
        "flyer" => [110, 220, 255],
        "engineer" => [91, 255, 191],
        "swarm" => [232, 108, 226],
        "egg_sac" => [255, 113, 131],
        "tank" => [56, 226, 244],
        "bomber" => [255, 192, 48],
        "charger" => [255, 132, 42],
        "ranged" => [76, 206, 255],
        "sentinel" => [60, 232, 255],
        "splitter" | "shard" => [255, 120, 184],
        "tether" => [160, 134, 255],
        "burrower" => [232, 160, 92],
        "harvester" => [206, 255, 90],
        "conductor" => [255, 222, 140],
        _ => [90, 225, 255],
    };
    let mut colors = if behavior == "tank" {
        // Armored olive-steel dreadnought
        [
            [52, 74, 68],
            [120, 154, 142],
            [11, 18, 24],
            [255, 152, 48],
            [44, 236, 246],
            [198, 255, 255],
            [110, 255, 248],
            [255, 210, 112],
        ]
    } else if behavior == "chaser" {
        // Crimson-charcoal hunter
        [
            [78, 34, 44],
            [162, 80, 92],
            [10, 12, 20],
            [255, 104, 46],
            [58, 212, 244],
            [214, 250, 255],
            [255, 122, 62],
            [255, 118, 86],
        ]
    } else if behavior == "bomber" {
        // Industrial hazard bronze/ochre mine-layer
        [
            [78, 56, 30],
            [170, 130, 64],
            [10, 13, 20],
            [255, 168, 34],
            [255, 198, 46],
            [255, 232, 146],
            [255, 240, 174],
            [64, 214, 236],
        ]
    } else if behavior == "ranged" {
        // Cobalt navy gunship
        [
            [34, 58, 98],
            [94, 140, 204],
            [8, 14, 24],
            [255, 144, 48],
            [56, 212, 255],
            [212, 250, 255],
            [86, 232, 255],
            [255, 198, 108],
        ]
    } else if behavior == "sniper" {
        // Deep royal indigo rail craft
        [
            [48, 34, 80],
            [128, 98, 182],
            [9, 10, 22],
            [242, 78, 255],
            [70, 214, 244],
            [248, 206, 255],
            [232, 58, 248],
            [255, 152, 255],
        ]
    } else if behavior == "charger" {
        // Scorched rust-iron bull
        [
            [86, 38, 28],
            [178, 98, 66],
            [10, 12, 20],
            [255, 126, 34],
            [58, 214, 240],
            [255, 236, 196],
            [255, 162, 46],
            [255, 214, 138],
        ]
    } else if behavior == "spitter" {
        // Toxic moss-olive bio-craft
        [
            [36, 62, 42],
            [98, 144, 94],
            [8, 15, 20],
            [186, 255, 36],
            [62, 218, 238],
            [229, 255, 151],
            [168, 255, 24],
            [235, 255, 92],
        ]
    } else if behavior == "flyer" {
        // Bright silver-ice titanium interceptor
        [
            [58, 84, 112],
            [162, 198, 228],
            [8, 14, 24],
            [255, 138, 52],
            [80, 232, 255],
            [255, 234, 198],
            [255, 148, 64],
            [255, 196, 132],
        ]
    } else if behavior == "engineer" {
        // Teal-mint utility mech
        [
            [38, 78, 76],
            [106, 176, 164],
            [10, 18, 26],
            [255, 162, 46],
            [52, 244, 192],
            [224, 255, 240],
            [255, 184, 58],
            [255, 216, 132],
        ]
    } else if behavior == "sentinel" {
        // Deep sapphire escort with ivory plate and electric cyan projector
        [
            [34, 46, 108],
            [176, 188, 222],
            [9, 12, 30],
            [255, 196, 84],
            [40, 225, 255],
            [224, 252, 255],
            [120, 240, 255],
            [255, 226, 160],
        ]
    } else if behavior == "swarm" {
        // Plum-magenta dart fighter
        [
            [64, 36, 68],
            [144, 88, 150],
            [9, 12, 22],
            [255, 106, 62],
            [62, 218, 244],
            [255, 224, 182],
            [255, 98, 56],
            [255, 180, 142],
        ]
    } else if behavior == "splitter" || behavior == "shard" {
        // Raspberry cells on a near-black clamp
        [
            [116, 34, 82],
            [226, 122, 172],
            [24, 8, 22],
            [255, 190, 90],
            [255, 108, 184],
            [255, 224, 240],
            [255, 146, 200],
            [255, 210, 170],
        ]
    } else if behavior == "tether" {
        // Indigo interceptor with white-gold edges
        [
            [52, 40, 122],
            [156, 148, 232],
            [12, 8, 30],
            [255, 214, 120],
            [152, 124, 255],
            [232, 228, 255],
            [184, 164, 255],
            [255, 220, 150],
        ]
    } else if behavior == "burrower" {
        // Rust and sandstone plate with a hot drill
        [
            [112, 68, 40],
            [206, 162, 112],
            [26, 14, 10],
            [255, 190, 90],
            [255, 150, 70],
            [255, 236, 206],
            [255, 176, 96],
            [232, 196, 150],
        ]
    } else if behavior == "harvester" {
        // Olive salvage frame with acid-lime claws
        [
            [66, 84, 34],
            [168, 190, 104],
            [14, 20, 8],
            [214, 255, 92],
            [190, 255, 80],
            [240, 255, 208],
            [120, 240, 255],
            [220, 240, 160],
        ]
    } else if behavior == "conductor" {
        // Black lacquer and ivory with gold light
        [
            [44, 36, 58],
            [232, 222, 194],
            [12, 9, 18],
            [255, 206, 96],
            [255, 224, 132],
            [255, 250, 226],
            [255, 238, 180],
            [236, 208, 150],
        ]
    } else if behavior == "egg_sac" {
        // Bio-plum chitin
        [
            [58, 36, 62],
            [146, 102, 126],
            [16, 12, 24],
            [255, 98, 134],
            [246, 88, 122],
            [255, 228, 190],
            [255, 136, 112],
            [204, 172, 160],
        ]
    } else {
        [
            mix_rgb(color, [29, 36, 49], 0.48),
            mix_rgb(color, [215, 226, 237], 0.34),
            [9, 14, 24],
            mix_rgb(signature, color, 0.22),
            signature,
            mix_rgb(signature, [255, 255, 255], 0.48),
            mix_rgb(signature, [255, 245, 205], 0.34),
            mix_rgb(color, signature, 0.34),
        ]
    };
    let yaw = if behavior == "bomber" && !reduce_motion {
        player_yaw(facing) + time * (0.65 + windup * 2.4) + e.seed * 0.25
    } else {
        player_yaw(facing)
    };
    if colorblind {
        colors[0] = mix_rgb(colors[0], color, 0.38);
        colors[1] = mix_rgb(colors[1], color, 0.32);
        colors[3] = mix_rgb(colors[3], color, 0.68);
        colors[4] = mix_rgb(colors[4], color, 0.65);
        colors[6] = mix_rgb(colors[6], color, 0.55);
    }
    if e.is_elite {
        let affix_tint = match e.elite_affix.as_str() {
            "swift" => [92, 242, 255],
            "warden" => [116, 196, 255],
            "mender" => [82, 255, 168],
            "shielded" => [86, 224, 255],
            "splitter" => [255, 104, 232],
            _ => crate::sim::config::elite_affix_color(&e.elite_affix),
        };
        colors[1] = mix_rgb(colors[1], [255, 216, 82], 0.42);
        colors[3] = mix_rgb(colors[3], affix_tint, 0.48);
    }
    let hit_flash = (e.hit_flash_timer / 0.12).clamp(0.0, 1.0);
    if windup > 0.05 && hit_flash <= 0.0 {
        let boost = (windup * 0.22).clamp(0.0, 0.22);
        colors[3] = mix_rgb(colors[3], [255, 248, 224], boost);
        colors[4] = mix_rgb(colors[4], [255, 248, 224], boost);
        colors[5] = mix_rgb(colors[5], [255, 248, 224], boost);
    }
    if is_stunned {
        colors[1] = mix_rgb(colors[1], [165, 232, 255], 0.25);
        colors[4] = mix_rgb(colors[4], [165, 232, 255], 0.25);
    }
    if hit_flash > 0.0 {
        let f = hit_flash * 0.72;
        for (idx, slot) in colors.iter_mut().enumerate() {
            let amt = if idx == 5 || idx == 7 { f * 0.45 } else { f };
            *slot = mix_rgb(*slot, [255, 252, 244], amt);
        }
    }
    let pitch = if is_stunned && !reduce_motion {
        pitch + (time * 31.0 + e.seed).sin() * 0.04
    } else {
        pitch
    };
    let roll = if is_stunned && !reduce_motion {
        roll + (time * 37.0 + e.seed * 1.3).cos() * 0.05
    } else {
        roll
    };
    let attack_phase = e.attack_phase();
    let is_active = matches!(attack_phase, AttackPhase::Active)
        || e.ai.charger_dashing
        || e.ai.lunge_t > 0.0
        || swarm_surging;
    let is_recovering = matches!(attack_phase, AttackPhase::Recover)
        || e.ai.charge_brake_t > 0.0
        || e.ai.post_lunge_t > 0.0;
    let is_dodging = e.ai.dodge_active_left > 0.0;
    let dodge_side = if is_dodging {
        (facing.x * e.ai.dodge_direction.y - facing.y * e.ai.dodge_direction.x).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let tank_attack = if behavior == "tank" && e.ai.sub_state == EnemySubState::TankWindup {
        windup.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let egg_hatch = if behavior == "egg_sac" {
        (1.0 - (e.ai.hatch_timer / e.ai.max_hatch_timer.max(0.1)).clamp(0.0, 1.0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let pose_windup = if behavior == "egg_sac" {
        egg_hatch
    } else {
        windup
    };
    let articulated = animated_enemy_parts(&EnemyAnim {
        behavior,
        time,
        seed: e.seed,
        windup: pose_windup,
        reduce_motion,
        tank_push: if behavior == "sentinel" {
            (e.bulwark.plant * 3.0).min(1.0)
        } else {
            e.ai.push_t
        },
        move_speed: e.vel.length(),
        tank_attack,
        charger_dashing: e.ai.charger_dashing,
        is_active,
        is_recovering,
        is_dodging,
        dodge_side,
        is_stunned,
        engineer_bolt_mode: e.ai.engineer_bolt_mode,
        support_pulse: if behavior == "harvester" {
            e.haul.cargo.len() as f32 / crate::sim::harvester::HOLD as f32
        } else if behavior == "sentinel" {
            if crate::sim::bulwark::is_up(e) {
                e.bulwark.hp as f32 / e.bulwark.max.max(1) as f32
            } else {
                0.0
            }
        } else {
            e.ai.support_pulse
        },
        spitter_wide: e.ai.volley_mode != 0,
        tank_burst_active: e.ai.burst_shots_left > 0,
        swarm_surging,
    });
    if matches!(
        behavior,
        "chaser"
            | "bomber"
            | "flyer"
            | "swarm"
            | "egg_sac"
            | "engineer"
            | "tank"
            | "ranged"
            | "sniper"
            | "charger"
            | "spitter"
            | "sentinel"
            | "splitter"
            | "shard"
            | "tether"
            | "burrower"
            | "harvester"
            | "conductor"
    ) {
        draw_meshes_combined(
            &[mesh, &articulated],
            alpha,
            center,
            facing,
            scale,
            pitch,
            roll,
            yaw,
            &colors,
            opacity,
            false,
            true,
        );
    } else {
        draw_meshes_combined(
            &[mesh],
            alpha,
            center,
            facing,
            scale,
            pitch,
            roll,
            yaw,
            &colors,
            opacity,
            false,
            true,
        );
    }

    let pulse = if reduce_motion {
        1.0
    } else {
        0.84 + 0.16 * (time * 11.0 + e.seed).sin()
    };
    if e.is_elite {
        // Placed before the bomber branch so Bomber's central furnace circle remains last in `add`.
        let crown = project_player_point(V3::new(0.0, 0.0, 16.0), center, scale, pitch, roll, yaw);
        add.ring(
            crown[0],
            crown[1],
            (7.6 + 0.8 * pulse) * scale,
            (3.4 + 0.35 * pulse) * scale,
            1.15 * scale,
            linear_rgba_f([255, 218, 86], opacity * 0.58, 1.35),
        );
    }
    let exhaust_color = match behavior {
        "sniper" => [225, 82, 255],
        "flyer" => [94, 214, 255],
        _ => signature,
    };
    if behavior == "sentinel" {
        let at = |x: f32, y: f32| {
            project_player_point(V3::new(x, y, 0.0), center, scale, pitch, roll, yaw)
        };
        for side in [-1.0_f32, 1.0] {
            jet(
                alpha,
                mesh_start,
                at(-20.0, side * 7.5),
                at(-20.0 - 8.0 * pulse, side * 7.5),
                1.9 * scale,
                linear_rgba_f(exhaust_color, opacity * 0.85, 1.1),
                time,
                0.5 + side * 0.2,
            );
        }
    }
    // Rear drive light (model x of the nozzles) and a lit core for the newer craft.
    let drive = match behavior {
        "shard" => Some((-9.0, 0.0)),
        "tether" => Some((-15.0, 0.0)),
        "burrower" => Some((-17.0, 0.0)),
        "harvester" => Some((-21.0, 8.5)),
        "conductor" => Some((-11.0, 0.0)),
        _ => None,
    };
    if let Some((x, gap)) = drive {
        let at = |x: f32, y: f32| {
            project_player_point(V3::new(x, y, 0.0), center, scale, pitch, roll, yaw)
        };
        for side in [-1.0_f32, 1.0] {
            jet(
                alpha,
                mesh_start,
                at(x, side * gap),
                at(x - 8.0 * pulse, side * gap),
                1.7 * scale,
                linear_rgba_f(signature, opacity * 0.85, 1.1),
                time,
                0.4 + side * 0.2,
            );
            if gap == 0.0 {
                break;
            }
        }
    }
    let core = match behavior {
        "splitter" => Some(6.0),
        "shard" => Some(2.0),
        "conductor" => Some(13.5),
        _ => None,
    };
    if let Some(z) = core {
        let at = project_player_point(V3::new(0.0, 0.0, z), center, scale, pitch, roll, yaw);
        add.star_flash(at, 6.0 * scale * pulse, 0.3, 0.8, 0.0, linear_rgba_f(signature, opacity * 0.7, 1.2));
    }
    if matches!(behavior, "chaser" | "bomber" | "charger" | "flyer") {
        let rear_x = match behavior {
            "flyer" => -14.5,
            "charger" => -25.0,
            _ => -17.0,
        };
        let at = |x: f32, y: f32, z: f32| {
            project_player_point(V3::new(x, y, z), center, scale, pitch, roll, yaw)
        };
        if behavior == "flyer" {
            let thrust = (e.vel.length() / 145.0).clamp(0.0, 1.0);
            for side in [-1.0_f32, 1.0] {
                jet(
                    alpha,
                    mesh_start,
                    at(-15.4, side * 11.0, 1.5),
                    at(-21.0 - thrust * 12.0, side * 11.0, 1.5),
                    1.9 * scale * pulse,
                    linear_rgba_f([72, 215, 246], opacity * 0.9, 1.1),
                    time,
                    0.5 + side * 0.2,
                );
            }
        } else if behavior != "charger" {
            jet(
                alpha,
                mesh_start,
                at(rear_x, 0.0, 0.2),
                at(rear_x - 10.0 * pulse, 0.0, 0.2),
                2.4 * scale,
                linear_rgba_f(exhaust_color, opacity * 0.85, 1.1),
                time,
                (e.seed * 0.1).rem_euclid(1.0),
            );
        }
        if behavior == "charger" {
            let thrust = if e.ai.charger_dashing { 1.0 } else { 0.0 };
            for side in [-1.0_f32, 1.0] {
                jet(
                    alpha,
                    mesh_start,
                    at(-25.0, side * 12.5, 1.0),
                    at(-32.0 - thrust * 22.0, side * 12.5, 1.0),
                    (2.2 + thrust * 1.6) * scale * pulse,
                    linear_rgba_f([255, 135, 45], opacity * 0.95, 1.15),
                    time,
                    0.5 + side * 0.2,
                );
            }
            if e.ai.charger_dashing || e.ai.sub_state == EnemySubState::ChargerCharging {
                let tips = [-1.0_f32, 1.0].map(|side| at(35.5, side * 1.4, 21.0));
                if !reduce_motion {
                    add.lightning(
                        tips[0],
                        tips[1],
                        1.3 * scale,
                        0.1,
                        time,
                        0.3,
                        linear_rgba_f([255, 165, 70], opacity, 1.15),
                    );
                }
                for tip in tips {
                    spark(
                        add,
                        tip,
                        3.0 * scale * pulse,
                        linear_rgba_f([255, 190, 100], opacity, 1.2),
                        time,
                        reduce_motion,
                    );
                }
            } else if e.ai.charge_brake_t > 0.0 {
                let brake = (e.ai.charge_brake_t / 0.25).clamp(0.0, 1.0);
                for side in [-1.0_f32, 1.0] {
                    let retro = project_player_point(
                        V3::new(14.0, side * 15.5, 4.5),
                        center,
                        scale,
                        pitch,
                        roll,
                        yaw,
                    );
                    spark(
                        add,
                        retro,
                        (1.6 + brake * 1.8) * scale,
                        linear_rgba_f([255, 205, 140], opacity * (0.45 + brake * 0.5), 1.2),
                        time,
                        reduce_motion,
                    );
                }
            }
        }
    }
    if behavior == "flyer" && (e.ai.sub_state == EnemySubState::FlyerWindup || windup > 0.0) {
        let nose = project_player_point(V3::new(27.0, 0.0, 7.0), center, scale, pitch, roll, yaw);
        charge_up(
            alpha,
            add,
            nose,
            2.6 * scale,
            (0.35 + windup * 0.65) * opacity,
            [255, 180, 90],
            time,
            reduce_motion,
        );
    }
    if behavior == "bomber" {
        let b_wind = if e.ai.sub_state == EnemySubState::BomberWindup {
            windup.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if b_wind > 0.01 {
            for side in [-1.0_f32, 1.0] {
                for forward in [-1.0_f32, 1.0] {
                    let arm_tip = project_player_point(
                        V3::new(forward * 13.5, side * 13.5, 2.1),
                        center,
                        scale,
                        pitch,
                        roll,
                        yaw,
                    );
                    spark(
                        add,
                        arm_tip,
                        (1.4 + b_wind * 1.6) * scale,
                        linear_rgba_f([255, 180, 70], opacity * (0.45 + b_wind * 0.5), 1.2),
                        time,
                        reduce_motion,
                    );
                }
            }
        }
        let strobe_hz = if e.ai.sub_state == EnemySubState::BomberWindup {
            16.0
        } else {
            5.5
        };
        let strobe = if reduce_motion {
            0.72
        } else {
            0.48 + 0.52 * (time * strobe_hz).sin().abs()
        };
        let core = project_player_point(V3::new(0.0, 0.0, 7.7), center, scale, pitch, roll, yaw);
        charge_up(
            alpha,
            add,
            core,
            4.0 * scale,
            b_wind * opacity,
            [255, 140, 45],
            time,
            reduce_motion,
        );
        alpha.comet(
            core,
            [core[0], core[1] - 0.5],
            3.6 * scale * (0.9 + 0.1 * strobe),
            CometStyle::Plasma,
            time,
            0.2,
            linear_rgba_f([255, 150, 50], opacity * (0.6 + 0.4 * strobe), 1.2),
        );
    }
    if behavior == "chaser" && (e.ai.lunge_windup > 0.0 || e.ai.lunge_t > 0.0) {
        let nose = project_player_point(V3::new(20.0, 0.0, 2.5), center, scale, pitch, roll, yaw);
        charge_up(
            alpha,
            add,
            nose,
            2.8 * scale,
            (0.4 + windup * 0.6) * opacity,
            [255, 140, 80],
            time,
            reduce_motion,
        );
    }
    if behavior == "ranged" || behavior == "sniper" {
        let w = windup.clamp(0.0, 1.0);
        // Glow sits on the same fitted barrel mouth the mesh uses (ranged) or the rail tip (sniper).
        let muzzles: Vec<V3> = if behavior == "sniper" {
            vec![V3::new(33.0 + w * 4.0, 0.0, 7.3)]
        } else {
            vec![
                enemies::ranged::muzzle_point(-1.0, w),
                enemies::ranged::muzzle_point(1.0, w),
            ]
        };
        for muzzle in muzzles {
            let p = project_player_point(muzzle, center, scale, pitch, roll, yaw);
            let charge = windup.max(if behavior == "sniper" {
                (1.0 - (e.attack_cd / 0.6).clamp(0.0, 1.0)) * 0.35
            } else {
                (1.0 - (e.attack_cd / 0.45).clamp(0.0, 1.0)) * 0.3
            });
            // Idle muzzles smoulder; the charge-up builds as the shot comes due.
            alpha.comet(
                p,
                [p[0], p[1] - 0.5],
                (1.6 + charge * 2.0) * scale,
                CometStyle::Plasma,
                time,
                (muzzle.y * 0.07).rem_euclid(1.0),
                linear_rgba_f(signature, opacity * (0.55 + 0.45 * charge), 1.1),
            );
            if windup > 0.05 {
                charge_up(
                    alpha,
                    add,
                    p,
                    2.8 * scale,
                    charge * opacity,
                    signature,
                    time,
                    reduce_motion,
                );
            }
            if behavior == "sniper" && windup >= (1.0 - SNIPER_LOCK_SECONDS / SNIPER_AIM_SECONDS) {
                spark(
                    add,
                    p,
                    (3.4 + charge * 1.8) * scale,
                    linear_rgba_f([255, 145, 215], opacity, 1.3),
                    time,
                    reduce_motion,
                );
            }
        }
        if behavior == "sniper" {
            let eng = project_player_point(V3::new(-30.0, 0.0, 1.4), center, scale, pitch, roll, yaw);
            let tip = project_player_point(V3::new(-41.0, 0.0, 1.4), center, scale, pitch, roll, yaw);
            jet(
                alpha,
                mesh_start,
                eng,
                tip,
                2.6 * scale * pulse,
                linear_rgba_f([200, 95, 255], opacity * 0.9, 1.15),
                time,
                0.6,
            );
        }
    }
    if behavior == "tank" {
        let core = project_player_point(V3::new(-0.3, 0.0, 14.5), center, scale, pitch, roll, yaw);
        alpha.comet(
            core,
            [core[0], core[1] - 0.5],
            4.2 * scale * pulse,
            CometStyle::Plasma,
            time,
            0.8,
            linear_rgba_f([74, 238, 250], opacity * 0.95, 1.1),
        );
        let recoil = tank_attack * 4.2;
        for side in [-1.0_f32, 1.0] {
            let muzzle = project_player_point(
                V3::new(31.0 - recoil, side * 11.3, 15.6 + tank_attack * 0.75),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            if tank_attack > 0.02 {
                spark(
                    add,
                    muzzle,
                    (2.0 + tank_attack * 3.2) * scale,
                    linear_rgba_f([255, 170, 70], opacity * (0.3 + 0.7 * tank_attack), 1.2),
                    time,
                    reduce_motion,
                );
            } else {
                add.glow(
                    muzzle[0],
                    muzzle[1],
                    3.0 * scale,
                    1.5,
                    linear_rgba_f([255, 157, 61], opacity * 0.3, 1.1),
                );
            }
        }
        if e.ai.push_t > 0.0 {
            let surge = (e.ai.push_t / 0.65).clamp(0.0, 1.0);
            let ring_alpha = if reduce_motion {
                0.24
            } else {
                0.18 + 0.16 * (time * 18.0).sin().abs()
            };
            alpha.ring(
                center[0],
                center[1],
                40.0 * scale,
                29.0 * scale,
                1.4 * scale,
                linear_rgba_f([255, 159, 67], opacity * ring_alpha * surge, 1.0),
            );
            add.arc(
                center[0],
                center[1],
                40.0 * scale,
                2.0 * scale,
                if reduce_motion { 0.0 } else { time * 2.4 },
                1.6 + surge * 2.6,
                linear_rgba_f([255, 211, 133], opacity * 0.68 * surge, 1.2),
            );
            for side in [-1.0_f32, 1.0] {
                let vent = project_player_point(
                    V3::new(-25.0, side * 9.0, 5.2),
                    center,
                    scale,
                    pitch,
                    roll,
                    yaw,
                );
                alpha.flame(
                    vent,
                    (2.0 + surge * 1.8) * scale,
                    (8.0 + surge * 12.0) * scale,
                    surge,
                    time,
                    0.5 + side * 0.2,
                    linear_rgba_f([255, 140, 50], opacity, 1.1),
                );
            }
        }
    }
    if behavior == "spitter" {
        let sac_pulse = if reduce_motion {
            1.0
        } else {
            0.86 + 0.14 * (time * 5.2 + e.seed).sin()
        };
        let charge = windup.clamp(0.0, 1.0);
        let splay = charge * if e.ai.volley_mode != 0 { 3.6 } else { 1.0 };
        for side in [-1.0_f32, 1.0] {
            let sac = project_player_point(
                V3::new(-4.5, side * 13.8, 8.2 + charge * 1.2),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            alpha.comet(
                sac,
                [sac[0], sac[1] - 0.5],
                (2.2 + charge * 0.8) * scale * sac_pulse,
                CometStyle::Plasma,
                time,
                0.5 + side * 0.2,
                linear_rgba_f([165, 255, 40], opacity * (0.75 + charge * 0.25), 1.1),
            );
            if charge > 0.05 {
                let tip = project_player_point(
                    V3::new(18.0 + charge * 1.8, side * (6.0 + splay), 16.0 + charge * 2.2),
                    center,
                    scale,
                    pitch,
                    roll,
                    yaw,
                );
                charge_up(
                    alpha,
                    add,
                    tip,
                    2.4 * scale,
                    charge * opacity,
                    [180, 255, 60],
                    time,
                    reduce_motion,
                );
            }
        }
    }
    if behavior == "engineer" {
        if e.ai.support_pulse > 0.0 {
            let spulse = (e.ai.support_pulse / 0.8).clamp(0.0, 1.0);
            add.arc(
                center[0],
                center[1],
                17.0 * scale,
                1.5 * scale,
                if reduce_motion { 0.0 } else { time * 2.8 },
                2.3,
                linear_rgba_f([95, 245, 195], opacity * (0.35 + 0.45 * spulse), 1.35),
            );
            let beacon =
                project_player_point(V3::new(0.0, 0.0, 19.8), center, scale, pitch, roll, yaw);
            spark(
                add,
                beacon,
                (3.0 + spulse * 2.8) * scale,
                linear_rgba_f([125, 255, 210], opacity * (0.45 + spulse * 0.5), 1.2),
                time,
                reduce_motion,
            );
        }
        if e.ai.sub_state == EnemySubState::EngineerWindup || windup > 0.0 {
            let core =
                project_player_point(V3::new(10.8, 0.0, 2.1), center, scale, pitch, roll, yaw);
            charge_up(
                alpha,
                add,
                core,
                3.4 * scale,
                (0.35 + windup * 0.65) * opacity,
                [120, 255, 215],
                time,
                reduce_motion,
            );
            if e.ai.engineer_bolt_mode {
                let w = windup.clamp(0.0, 1.0);
                let reach = 4.5 * w;
                let lift = 3.8 * w;
                let left = project_player_point(
                    V3::new(14.5 + reach, -16.5 - 2.2 * w, -5.0 + lift),
                    center,
                    scale,
                    pitch,
                    roll,
                    yaw,
                );
                let right = project_player_point(
                    V3::new(14.5 + reach, 16.5 + 2.2 * w, -5.0 + lift),
                    center,
                    scale,
                    pitch,
                    roll,
                    yaw,
                );
                add.lightning(
                    left,
                    right,
                    (1.0 + w) * scale,
                    0.1,
                    time,
                    0.6,
                    linear_rgba_f([125, 255, 232], opacity, 1.2),
                );
            }
        }
    }
    if behavior == "swarm" {
        let pulse = if reduce_motion {
            1.0
        } else {
            0.86 + 0.14 * (time * 8.0 + e.seed).sin().abs()
        };
        let eye = project_player_point(V3::new(19.4, 0.0, 8.0), center, scale, pitch, roll, yaw);
        spark(
            add,
            eye,
            1.9 * scale * pulse,
            linear_rgba_f([255, 140, 90], opacity * 0.9, 1.15),
            time,
            reduce_motion,
        );
        let rear = project_player_point(V3::new(-19.5, 0.0, 0.8), center, scale, pitch, roll, yaw);
        let surge_boost = if swarm_surging { 1.0 } else { windup * 0.65 };
        let tip = project_player_point(
            V3::new(-25.0 - surge_boost * 14.0, 0.0, 0.8),
            center,
            scale,
            pitch,
            roll,
            yaw,
        );
        jet(
            alpha,
            mesh_start,
            rear,
            tip,
            (1.8 + surge_boost * 1.4) * scale * pulse,
            linear_rgba_f([90, 232, 255], opacity * 0.9, 1.15),
            time,
            (e.seed * 0.1).rem_euclid(1.0),
        );
    }
    if behavior == "egg_sac" {
        let urgency =
            (1.0 - (e.ai.hatch_timer / e.ai.max_hatch_timer.max(0.1)).clamp(0.0, 1.0)).max(0.15);
        let egg_col = mix_rgb([255, 95, 125], [255, 220, 140], urgency);
        let core = project_player_point(V3::new(13.0, 0.0, 4.0), center, scale, pitch, roll, yaw);
        alpha.comet(
            core,
            [core[0], core[1] - 0.5],
            (2.4 + urgency * 1.6) * scale,
            CometStyle::Plasma,
            time,
            (e.seed * 0.1).rem_euclid(1.0),
            linear_rgba_f(egg_col, opacity * (0.65 + urgency * 0.35), 1.15),
        );
    }
    true
}
