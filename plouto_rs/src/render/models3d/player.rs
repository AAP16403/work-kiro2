//! Player pod model: mesh construction, pod orientation helpers and `draw_player_pod`.
use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::vfx::CometStyle;
use crate::sim::config::{ISO_SCALE_Y, SHIELD_MAX};
use crate::sim::math::Vec2;
use crate::sim::skins::Palette;

use super::geom::*;
use super::project::*;
use super::ships::{anchors, moving_parts, ship_mesh, Anchors, Hull, Look, GOLD_TRIM};

pub(crate) struct PodMesh {
    pub(crate) mesh: Mesh,
    /// Low-poly outline of the same ship for dash afterimages.
    pub(crate) ghost: Mesh,
}

const NOZZLE_X: f32 = -21.0;
const NOZZLE_Y: f32 = 7.2;
const NOZZLE_Z: f32 = -2.6;
const BEACON_R: f32 = 2.4;
const BEACON: V3 = V3::new(-21.0, 0.0, 23.0);

/// Swept wings, chin prow and tail fin: what gives the ship a clear heading.
fn add_airframe(mesh: &mut Mesh) {
    for side in [-1.0_f32, 1.0] {
        extruded_plate(
            mesh,
            &[
                (6.0, side * 14.0),
                (-9.0, side * 23.5),
                (-19.0, side * 23.5),
                (-13.0, side * 12.0),
            ],
            -4.0,
            -0.8,
            Material::ShellLight,
            Material::Dark,
        );
        // Accent wingtip blade, canted up.
        extruded_xz_plate(
            mesh,
            &[(-8.0, -2.0), (-17.0, 9.0), (-22.0, 9.0), (-19.0, -3.0)],
            side * 22.4,
            side * 24.4,
            Material::Accent,
            Material::Accent,
            Material::Accent,
        );
    }
    extruded_plate(
        mesh,
        &[(29.0, 0.0), (13.0, 9.5), (8.0, 0.0), (13.0, -9.5)],
        -9.0,
        -5.0,
        Material::Accent,
        Material::ShellLight,
    );
    extruded_xz_plate(
        mesh,
        &[(-7.0, 11.0), (-18.0, 23.0), (-24.0, 22.0), (-18.0, 6.0)],
        -1.3,
        1.3,
        Material::Accent,
        Material::Accent,
        Material::ShellLight,
    );
}

pub(crate) fn build_pod_mesh() -> PodMesh {
    let mut hull = Mesh::default();
    let mut visor = Mesh::default();
    let mut features = Mesh::default();
    // Rounded spherical flight pod matching `player-classic-pod.png`:
    // upright dome, dark recessed visor window with cyan rim, two cyan oval eyes,
    // pink cheek blushes, side thruster pods with cyan rings, and top gold antenna.
    let body_r = V3::new(17.2, 18.2, 14.8);
    hull.ellipsoid(V3::ZERO, body_r, 24, 14, Material::Shell);
    // Subtle lower chin & upper crown reinforcement
    hull.ellipsoid(
        V3::new(5.8, 0.0, -5.8),
        V3::new(12.6, 13.0, 9.5),
        18,
        10,
        Material::ShellLight,
    );

    // Raised, closed 3D visor shell cleanly proud of the forward sphere to prevent Z-fighting.
    let visor_center = V3::new(10.8, 0.0, 2.8);
    let visor_radii = V3::new(8.2, 13.6, 10.0);
    append_ellipsoid_cap_x(&mut visor, visor_center, visor_radii, 24, 8, Material::Dark);
    append_elliptical_torus_x(
        &mut visor,
        visor_center + V3::new(0.8, 0.0, 0.0),
        13.8,
        10.2,
        1.0,
        24,
        8,
        Material::Accent,
    );
    visor.with_bias(0, -3.5);

    // Upper brow ridge & two glowing cyan oval eyes on the curved visor surface.
    features.ellipsoid(
        V3::new(17.4, 0.0, 11.0),
        V3::new(1.1, 9.0, 1.2),
        12,
        7,
        Material::ShellLight,
    );

    for side in [-1.0_f32, 1.0] {
        let visor_ey = side * 4.2;
        let visor_ez = 4.0_f32;
        let visor_ex = visor_center.x
            + visor_radii.x
                * (1.0
                    - (visor_ey / visor_radii.y).powi(2)
                    - ((visor_ez - visor_center.z) / visor_radii.z).powi(2))
                .max(0.05)
                .sqrt();
        features.ellipsoid(
            V3::new(visor_ex + 0.55, visor_ey, visor_ez),
            V3::new(1.35, 1.85, 3.0),
            12,
            8,
            Material::Eye,
        );

        // Pink/coral cheek blushes on the lower outer corners of the face.
        features.ellipsoid(
            V3::new(14.8, side * 8.6, -1.8),
            V3::new(1.6, 2.3, 1.25),
            10,
            7,
            Material::Bone,
        );

        // Twin thruster nozzles under the tail.
        let back = V3::new(NOZZLE_X, side * NOZZLE_Y, NOZZLE_Z);
        let mouth = back + V3::new(1.0, 0.0, 0.0);
        tapered_rod(
            &mut hull,
            back + V3::new(10.0, 0.0, 0.0),
            mouth,
            3.6,
            4.6,
            10,
            Material::Dark,
        );
        hull.torus_x(mouth, 4.4, 0.9, Material::Accent);
        hull.ellipsoid(back, V3::new(1.4, 3.0, 3.0), 8, 5, Material::Glow);
    }
    add_airframe(&mut hull);

    // Three recessed vent slits on the lower chin plate.
    for side in [-1.0_f32, 0.0, 1.0] {
        features.ellipsoid(
            V3::new(15.6, side * 2.1, -6.2),
            V3::new(0.65, 0.48, 1.25),
            8,
            6,
            Material::Dark,
        );
    }
    features.with_bias(0, -6.5);

    hull.ellipsoid(BEACON, V3::new(BEACON_R, BEACON_R, BEACON_R), 10, 6, Material::Core);

    let mut mesh = Mesh::default();
    mesh.faces
        .reserve(hull.faces.len() + visor.faces.len() + features.faces.len());
    mesh.faces.extend(hull.faces);
    mesh.faces.extend(visor.faces);
    mesh.faces.extend(features.faces);
    let mut ghost = Mesh::default();
    ghost.ellipsoid(V3::ZERO, body_r, 12, 7, Material::Shell);
    add_airframe(&mut ghost);
    PodMesh { mesh, ghost }
}

/// One dash afterimage: the ship's outline in a single skin colour.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_pod_ghost(
    hull: Hull,
    alpha: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    scale: f32,
    roll: f32,
    color: [u8; 3],
    opacity: f32,
) {
    draw_world_mesh_culled(
        &ship_mesh(Look { hull, ..Look::default() }).ghost,
        alpha,
        center,
        facing,
        scale,
        0.0,
        roll,
        player_yaw(facing),
        &[color; 8],
        opacity,
    );
}

/// Plasma jets from both nozzles: longer with thrust; on boost a blue-white core inside an
/// orange sheath, trailing heat smoke.
#[allow(clippy::too_many_arguments)]
fn draw_flames(
    batch: &mut SdfBatch,
    center: [f32; 2],
    scale: f32,
    (pitch, roll, yaw): (f32, f32, f32),
    thrust: f32,
    boosting: bool,
    time: f32,
    glow: [u8; 3],
    opacity: f32,
    hull: &Anchors,
) {
    let (wide, long) = hull.flame;
    let point = |v: V3| project_player_point(v, center, scale, pitch, roll, yaw);
    let flicker = 0.9 + 0.1 * (time * if boosting { 41.0 } else { 27.0 }).sin();
    for nozzle in hull.nozzles {
        let side = if nozzle[1] < 0.0 { -1.0_f32 } else { 1.0 };
        let root = V3::new(nozzle[0] - 1.5, nozzle[1], nozzle[2]);
        let tip = |length: f32| point(root - V3::new(length * long * flicker, 0.0, 0.0));
        let seed = 0.5 + side * 0.21;
        if boosting {
            for k in 0..2 {
                let life = (time * 2.2 + k as f32 * 0.5 + side * 0.2).rem_euclid(1.0);
                batch.smoke(
                    tip(40.0 + life * 30.0),
                    (5.0 + life * 8.0) * wide * scale,
                    life,
                    seed + k as f32 * 0.3,
                    linear_rgba_f([92, 66, 66], 0.55 * opacity, 1.0),
                );
            }
            // Orange sheath, blue-white core, and a small hot spot in the nozzle mouth.
            for (length, radius, style, color) in [
                (66.0, 6.4, CometStyle::Spark, [255, 138, 26]),
                (52.0, 3.6, CometStyle::Spark, [70, 165, 255]),
                (22.0, 2.7, CometStyle::Friendly, [110, 190, 255]),
            ] {
                batch.comet(
                    point(root),
                    tip(length),
                    radius * wide * scale,
                    style,
                    time,
                    seed,
                    linear_rgba_f(color, opacity, 1.2),
                );
            }
        } else {
            batch.comet(
                point(root),
                tip(10.0 + thrust * 17.0),
                (2.7 + thrust * 1.1) * wide * scale,
                CometStyle::Friendly,
                time,
                seed,
                linear_rgba_f(glow, opacity, 1.15),
            );
        }
    }
}

pub(crate) fn player_yaw(facing: Vec2) -> f32 {
    if facing.length_squared() > 1e-5 {
        facing.y.atan2(facing.x)
    } else {
        0.0
    }
}

pub(crate) fn project_player_point(
    local: V3,
    center: [f32; 2],
    scale: f32,
    pitch: f32,
    roll: f32,
    yaw: f32,
) -> [f32; 2] {
    project_world_iso(
        rotate_world_model(local, pitch, roll, yaw) * scale,
        center[0],
        center[1],
        1.0,
    )
}

/// The vanguard pod; other ships go through `draw_player_ship`.
#[allow(clippy::too_many_arguments)]
pub fn draw_player_pod(
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    gaze: Vec2,
    scale: f32,
    roll: f32,
    pitch: f32,
    time: f32,
    opacity: f32,
    blinking: bool,
    worried: bool,
    boosting: bool,
    shield: i32,
    laser_active: bool,
    reduce_motion: bool,
    palette: &Palette,
) {
    draw_player_ship(
        Look::default(), alpha, add, center, facing, gaze, scale, roll, pitch, time, opacity,
        blinking, worried, boosting, shield, laser_active, reduce_motion, palette,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_player_ship(
    look: Look,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    facing: Vec2,
    gaze: Vec2,
    scale: f32,
    roll: f32,
    pitch: f32,
    time: f32,
    opacity: f32,
    blinking: bool,
    worried: bool,
    boosting: bool,
    shield: i32,
    laser_active: bool,
    reduce_motion: bool,
    palette: &Palette,
) {
    let cap_material = |rgb: [u8; 3], max: u8| [rgb[0].min(max), rgb[1].min(max), rgb[2].min(max)];
    let hull = mix_rgb(palette.body, [12, 24, 38], 0.12);
    let colors = [
        cap_material(hull, 206),
        cap_material(mix_rgb(palette.body, [245, 253, 255], 0.28), 214),
        [7, 15, 28],
        cap_material(mix_rgb(palette.accent, [20, 25, 38], 0.08), 232),
        cap_material(mix_rgb(palette.glow, [12, 22, 35], 0.24), 232),
        cap_material(mix_rgb(palette.eye, [240, 255, 255], 0.18), 248),
        mix_rgb(palette.accent, [255, 255, 220], 0.18),
        cap_material(palette.cheek, 236),
    ];
    let mut colors = colors;
    if look.gold {
        colors[Material::Accent as usize] = GOLD_TRIM;
    }
    let hull_at = anchors(look.hull);
    let yaw = player_yaw(facing);
    let pod = ship_mesh(look);
    // Movement pitches the pod forward, which doubles as the throttle reading.
    let thrust = (pitch / 0.09).clamp(0.0, 1.0);
    let flame_t = if reduce_motion { 0.0 } else { time };
    let view_to_camera = V3::new(-1.0, -1.0, 2.0 * ISO_SCALE_Y / 0.82).normalized();
    let nose_toward_camera =
        rotate_world_model(V3::new(1.0, 0.0, 0.0), pitch, roll, yaw).dot(view_to_camera);
    // Flames sit behind the hull unless the tail faces the camera.
    let tail_visible = nose_toward_camera < 0.0;
    if !tail_visible {
        draw_flames(
            alpha, center, scale, (pitch, roll, yaw), thrust, boosting, flame_t, palette.glow,
            opacity, hull_at,
        );
    }
    // Rotate the real mesh in world space, then project it through the fixed
    // isometric camera. The camera no longer follows the heading, so the face
    // naturally narrows at side angles and disappears when the pod turns away.
    let moving = moving_parts(look.hull, flame_t);
    let mut parts = vec![&pod.mesh];
    parts.extend(moving.as_ref());
    draw_meshes_combined(
        &parts, alpha, center, facing, scale, pitch, roll, yaw, &colors, opacity, true, true,
    );

    if tail_visible {
        draw_flames(
            alpha, center, scale, (pitch, roll, yaw), thrust, boosting, flame_t, palette.glow,
            opacity, hull_at,
        );
    }
    let face_visible = nose_toward_camera > 0.10;
    // The eye domes and visor are part of the 3D mesh. Tiny highlights and
    // expression marks use the same 3D transform and disappear with the face.
    let [eye_x, eye_y, eye_z] = hull_at.eye;
    let size = hull_at.eye_size;
    for side in [-1.0_f32, 1.0].into_iter().filter(|_| face_visible) {
        let eye_local = V3::new(eye_x, side * eye_y, eye_z);
        if blinking {
            let mut a = project_player_point(
                eye_local + V3::new(0.0, -2.4 * size, 0.0),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            let mut b = project_player_point(
                eye_local + V3::new(0.0, 2.4 * size, 0.0),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            a[0] += gaze.x;
            a[1] += gaze.y;
            b[0] += gaze.x;
            b[1] += gaze.y;
            alpha.line(
                a[0],
                a[1],
                b[0],
                b[1],
                2.3 * size * scale,
                linear_rgba_f([7, 15, 28], opacity * 0.92, 1.0),
            );
        } else {
            let glint = project_player_point(
                eye_local + V3::new(0.55, -0.45, 0.85),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            alpha.circle(
                glint[0] + gaze.x,
                glint[1] + gaze.y,
                0.72 * size * scale,
                linear_rgba_f([235, 252, 255], opacity * 0.82, 1.0),
            );
        }
    }
    if !blinking && worried && face_visible {
        for side in [-1.0_f32, 1.0] {
            let mut a = project_player_point(
                V3::new(eye_x - 0.2, side * eye_y - 2.2 * size, eye_z + 2.6 * size),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            let mut b = project_player_point(
                V3::new(eye_x - 0.2, side * eye_y + 2.2 * size, eye_z + 2.6 * size),
                center,
                scale,
                pitch,
                roll,
                yaw,
            );
            a[0] += gaze.x;
            a[1] += gaze.y;
            b[0] += gaze.x;
            b[1] += gaze.y;
            alpha.line(
                a[0],
                a[1],
                b[0],
                b[1],
                1.5 * scale,
                linear_rgba_f(palette.eye, opacity * 0.95, 1.0),
            );
        }
    }

    let pulse = if reduce_motion {
        1.0
    } else {
        0.86 + 0.14 * (time * if boosting { 17.0 } else { 10.0 }).sin()
    };
    let [bx, by, bz] = hull_at.beacon;
    let beacon = project_player_point(V3::new(bx, by, bz), center, scale, pitch, roll, yaw);
    // Keep the beacon legible as a model detail without blooming over the hull.
    add.glow(
        beacon[0],
        beacon[1],
        2.8 * scale * pulse,
        1.2,
        linear_rgba_f(palette.accent, opacity * 0.12, 1.15),
    );
    // Each hull's own light: the lancer's rail charge and the prospector's lamp.
    let lamp = match look.hull {
        Hull::Lancer => Some((V3::new(37.0, 0.0, -10.0), 7.0 * pulse, palette.glow, 0.45)),
        Hull::Prospector if face_visible => Some((V3::new(18.0, 0.0, 16.0), 13.0, [255, 226, 150], 0.34)),
        _ => None,
    };
    if let Some((at, radius, color, strength)) = lamp {
        let p = project_player_point(at, center, scale, pitch, roll, yaw);
        add.glow(p[0], p[1], radius * scale, 1.6, linear_rgba_f(color, opacity * strength, 1.2));
    }
    if laser_active {
        // Two arcs chase each other round the hull while the beam is powered.
        for k in 0..2 {
            let start = flame_t * 5.0 + k as f32 * std::f32::consts::PI;
            let point = |a: f32| {
                [
                    center[0] + a.cos() * 27.0 * scale,
                    center[1] + a.sin() * 22.0 * scale,
                ]
            };
            // Short chords follow the hull's curve and keep the arc wiry.
            for link in 0..3 {
                let a = start + link as f32 * 0.62;
                add.lightning(
                    point(a),
                    point(a + 0.62),
                    0.7 * scale,
                    0.2 + link as f32 * 0.18,
                    flame_t,
                    k as f32 * 0.5 + link as f32 * 0.13,
                    linear_rgba_f([255, 90, 250], opacity, 1.0),
                );
            }
        }
    }
    if shield > 0 {
        add.bubble(
            center,
            27.0 * scale,
            (shield as f32 / SHIELD_MAX as f32).min(1.0),
            0.0,
            0.0,
            flame_t,
            linear_rgba_f([90, 205, 255], opacity * 0.8, 1.0),
        );
    }
}
